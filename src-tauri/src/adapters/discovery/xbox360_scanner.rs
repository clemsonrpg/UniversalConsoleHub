use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::domain::error::DomainError;
use crate::domain::scanner::{
    DiscoveredGameCandidate, DiscoveryBatch, GameDiscoveryPort, ScanProgressEvent,
};
use crate::infrastructure::system::security::SecurityManager;

use super::xex_stfs::{
    has_stfs_magic, is_launchable_stfs_content_type, parse_stfs_metadata, parse_xex2_metadata,
    probe_file_header, MAX_HEADER_PROBE_BYTES,
};

const MAX_SCAN_DEPTH: usize = 16;

#[derive(Debug, Default, Clone)]
pub struct Xbox360GameDiscovery;

impl Xbox360GameDiscovery {
    pub fn new() -> Self {
        Self
    }

    fn is_god_data_directory(path: &Path) -> bool {
        path.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.to_ascii_lowercase().ends_with(".data"))
    }

    fn is_dash_xex(path: &Path) -> bool {
        path.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("dash.xex"))
    }

    fn is_default_xex(path: &Path) -> bool {
        path.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("default.xex"))
    }

    fn folder_display_name(file_path: &Path) -> String {
        file_path
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Untitled Xbox 360")
            .to_string()
    }

    fn stem_display_name(file_path: &Path) -> String {
        file_path
            .file_stem()
            .and_then(|s| s.to_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Untitled Xbox 360")
            .to_string()
    }

    #[allow(clippy::too_many_arguments)]
    fn walk_dir(
        &self,
        dir: &Path,
        recursive: bool,
        depth: usize,
        files_checked: &mut usize,
        seen: &mut BTreeSet<PathBuf>,
        candidates: &mut Vec<DiscoveredGameCandidate>,
        diagnostics: &mut Vec<String>,
        on_progress: &mut dyn FnMut(ScanProgressEvent),
    ) {
        if depth > MAX_SCAN_DEPTH {
            return;
        }

        on_progress(ScanProgressEvent::ScanningDirectory {
            directory_path: dir.to_string_lossy().to_string(),
            files_checked: *files_checked,
        });

        let read_dir = match fs::read_dir(dir) {
            Ok(iter) => iter,
            Err(err) => {
                diagnostics.push(format!("Diretório inacessível '{}': {err}", dir.display()));
                return;
            }
        };

        let mut subdirs = Vec::new();
        let mut files = Vec::new();
        for entry_res in read_dir {
            let entry = match entry_res {
                Ok(e) => e,
                Err(err) => {
                    diagnostics.push(format!("Erro ao enumerar '{}': {err}", dir.display()));
                    continue;
                }
            };
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_symlink() {
                continue;
            }
            let path = entry.path();
            if file_type.is_dir() {
                if recursive && !Self::is_god_data_directory(&path) {
                    subdirs.push(path);
                }
                continue;
            }
            if file_type.is_file() {
                files.push(path);
            }
        }

        files.sort();
        let has_default_xex = files.iter().any(|p| Self::is_default_xex(p));

        for path in files {
            *files_checked += 1;

            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(str::to_ascii_lowercase);

            match ext.as_deref() {
                Some("xex") => {
                    if Self::is_dash_xex(&path) {
                        continue;
                    }
                    // When an extracted game folder contains `default.xex`, skip auxiliary `.xex`
                    // binaries in the same folder to avoid duplicate game entries.
                    if has_default_xex && !Self::is_default_xex(&path) {
                        continue;
                    }
                    let canonical = match SecurityManager::validate_existing_file(&path) {
                        Ok(p) => p,
                        Err(err) => {
                            diagnostics
                                .push(format!("Arquivo inacessível '{}': {err}", path.display()));
                            continue;
                        }
                    };
                    if !seen.insert(canonical.clone()) {
                        continue;
                    }

                    let parsed = probe_file_header(&canonical, MAX_HEADER_PROBE_BYTES)
                        .and_then(|b| parse_xex2_metadata(&b));
                    let title = if Self::is_default_xex(&canonical) {
                        Self::folder_display_name(&canonical)
                    } else {
                        Self::stem_display_name(&canonical)
                    };
                    let serial_code = parsed.as_ref().and_then(|m| m.title_id.clone());
                    let metadata_source = if parsed.is_some() {
                        "xbox360_xex2".to_string()
                    } else {
                        "filesystem_filename_scan".to_string()
                    };

                    on_progress(ScanProgressEvent::GameDiscovered {
                        title: title.clone(),
                        serial_code: serial_code.clone(),
                        file_path: canonical.to_string_lossy().to_string(),
                    });
                    candidates.push(DiscoveredGameCandidate {
                        console_slug: "xbox360".to_string(),
                        title,
                        serial_code,
                        region: "UNKNOWN".to_string(),
                        version_label: "XEX".to_string(),
                        file_path: canonical,
                        metadata_source,
                    });
                }
                Some("iso" | "zar") => {
                    let canonical = match SecurityManager::validate_existing_file(&path) {
                        Ok(p) => p,
                        Err(err) => {
                            diagnostics
                                .push(format!("Arquivo inacessível '{}': {err}", path.display()));
                            continue;
                        }
                    };
                    if !seen.insert(canonical.clone()) {
                        continue;
                    }
                    let title = Self::stem_display_name(&canonical);
                    let version_label = ext.as_deref().unwrap_or("default").to_ascii_uppercase();
                    on_progress(ScanProgressEvent::GameDiscovered {
                        title: title.clone(),
                        serial_code: None,
                        file_path: canonical.to_string_lossy().to_string(),
                    });
                    candidates.push(DiscoveredGameCandidate {
                        console_slug: "xbox360".to_string(),
                        title,
                        serial_code: None,
                        region: "UNKNOWN".to_string(),
                        version_label,
                        file_path: canonical,
                        metadata_source: "filesystem_filename_scan".to_string(),
                    });
                }
                None => {
                    // Check 4-byte STFS magic first before reading the full 64 KB header
                    if !has_stfs_magic(&path) {
                        continue;
                    }
                    let Some(header) = probe_file_header(&path, MAX_HEADER_PROBE_BYTES) else {
                        continue;
                    };
                    let Some(stfs) = parse_stfs_metadata(&header) else {
                        continue;
                    };
                    if !is_launchable_stfs_content_type(stfs.content_type) {
                        continue;
                    }
                    let canonical = match SecurityManager::validate_existing_file(&path) {
                        Ok(p) => p,
                        Err(err) => {
                            diagnostics
                                .push(format!("Arquivo inacessível '{}': {err}", path.display()));
                            continue;
                        }
                    };
                    if !seen.insert(canonical.clone()) {
                        continue;
                    }
                    let title = stfs
                        .display_name
                        .or(stfs.title_name)
                        .unwrap_or_else(|| Self::stem_display_name(&canonical));
                    let serial_code = stfs.title_id;

                    on_progress(ScanProgressEvent::GameDiscovered {
                        title: title.clone(),
                        serial_code: serial_code.clone(),
                        file_path: canonical.to_string_lossy().to_string(),
                    });
                    candidates.push(DiscoveredGameCandidate {
                        console_slug: "xbox360".to_string(),
                        title,
                        serial_code,
                        region: "UNKNOWN".to_string(),
                        version_label: "GOD/STFS".to_string(),
                        file_path: canonical,
                        metadata_source: "xbox360_stfs".to_string(),
                    });
                }
                _ => {}
            }
        }

        subdirs.sort();
        for sub in subdirs {
            self.walk_dir(
                &sub,
                recursive,
                depth + 1,
                files_checked,
                seen,
                candidates,
                diagnostics,
                on_progress,
            );
        }
    }
}

impl GameDiscoveryPort for Xbox360GameDiscovery {
    fn console_slug(&self) -> &'static str {
        "xbox360"
    }

    fn discover_in_directory(
        &self,
        root_dir: &Path,
        recursive: bool,
        on_progress: &mut dyn FnMut(ScanProgressEvent),
    ) -> Result<DiscoveryBatch, DomainError> {
        if !root_dir.is_dir() {
            return Err(DomainError::NotFound(format!(
                "scan directory not found: '{}'",
                root_dir.display()
            )));
        }

        let mut files_checked = 0usize;
        let mut seen = BTreeSet::new();
        let mut candidates = Vec::new();
        let mut diagnostics = Vec::new();

        self.walk_dir(
            root_dir,
            recursive,
            0,
            &mut files_checked,
            &mut seen,
            &mut candidates,
            &mut diagnostics,
            on_progress,
        );

        candidates.sort_by(|a, b| a.title.cmp(&b.title).then(a.file_path.cmp(&b.file_path)));

        Ok(DiscoveryBatch {
            files_checked,
            candidates,
            diagnostics,
        })
    }
}

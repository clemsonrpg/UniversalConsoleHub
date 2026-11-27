use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;

use crate::adapters::discovery::xex_stfs::{
    parse_stfs_metadata, probe_file_header, MAX_HEADER_PROBE_BYTES,
};
use crate::adapters::xenia_canary::XeniaCanaryAdapter;
use crate::domain::console_profile::{
    ConsoleProfileProvider, DetectedLocalUser, EmulatorStatus, NativeConsoleArtworkCandidate,
    NativeConsoleProfileSnapshot, TrophySyncReadiness,
};
use crate::infrastructure::system::security::SecurityManager;

#[derive(Debug, Default, Clone)]
pub struct XeniaCanaryProfileProvider;

impl XeniaCanaryProfileProvider {
    pub fn new() -> Self {
        Self
    }

    fn is_hex_of_len(raw: &str, expected_len: usize) -> bool {
        raw.len() == expected_len && raw.chars().all(|c| c.is_ascii_hexdigit())
    }

    /// Extracts an uppercase 16-hex-char Xbox 360 profile XUID (`E000...` or valid 16-hex key)
    /// from a profile file or `.dir`/`.stfs` folder name.
    fn extract_profile_xuid(name: &str) -> Option<String> {
        let stripped = name
            .strip_suffix(".dir")
            .or_else(|| name.strip_suffix(".DIR"))
            .or_else(|| name.strip_suffix(".stfs"))
            .or_else(|| name.strip_suffix(".STFS"))
            .unwrap_or(name);
        if Self::is_hex_of_len(stripped, 16) && !stripped.eq_ignore_ascii_case("0000000000000000") {
            Some(stripped.to_ascii_uppercase())
        } else {
            None
        }
    }

    /// Reads an unencrypted STFS `CON ` profile display name ONLY if present.
    /// NEVER embeds or uses proprietary Xbox 360 decryption keys (e.g. retail Account RC4 key).
    fn read_unencrypted_profile_display_name(path: &Path) -> Option<String> {
        if !path.is_file() {
            return None;
        }
        let header = probe_file_header(path, MAX_HEADER_PROBE_BYTES)?;
        let stfs = parse_stfs_metadata(&header)?;
        stfs.display_name.or(stfs.title_name)
    }

    fn scan_profile_folder(
        dir: &Path,
        profiles: &mut BTreeMap<String, DetectedLocalUser>,
        gpd_count: &mut usize,
        log_gamertags: &BTreeMap<String, String>,
    ) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        let mut paths = Vec::new();
        for entry in entries.flatten() {
            if let Ok(ft) = entry.file_type() {
                if !ft.is_symlink() {
                    paths.push((entry.path(), ft.is_dir(), ft.is_file()));
                }
            }
        }
        paths.sort_by(|a, b| a.0.cmp(&b.0));

        for (path, is_dir, is_file) in paths {
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let matched_xuid = Self::extract_profile_xuid(name);
            if is_dir
                && (name.to_ascii_lowercase().ends_with(".dir")
                    || name.to_ascii_lowercase().ends_with(".stfs")
                    || matched_xuid.is_some())
            {
                *gpd_count += Self::count_gpd_files(&path);
            }
            let Some(xuid) = matched_xuid else {
                continue;
            };

            let readable_name = if is_file {
                Self::read_unencrypted_profile_display_name(&path)
                    .filter(|n| !n.eq_ignore_ascii_case(&xuid))
            } else {
                None
            }
            .or_else(|| log_gamertags.get(&xuid).cloned());
            let fallback_name = format!("Perfil Xbox 360 ({xuid})");

            match profiles.get_mut(&xuid) {
                Some(existing) => {
                    // Prefer an actual profile file & readable STFS/log gamertag over a bare `.dir` fallback
                    if let Some(better_name) = readable_name {
                        existing.display_name = better_name;
                        if is_file || existing.source_path.is_dir() {
                            existing.source_path = path;
                        }
                    } else if is_file && existing.source_path.is_dir() {
                        existing.source_path = path;
                    }
                }
                None => {
                    profiles.insert(
                        xuid.clone(),
                        DetectedLocalUser {
                            native_user_key: xuid,
                            display_name: readable_name.unwrap_or(fallback_name),
                            source_path: path,
                        },
                    );
                }
            }
        }
    }

    /// Locates the STFS profile `.header` file (or raw `CON ` profile) for `xuid` and extracts its
    /// embedded Gamerpic PNG bytes read-only (zero proprietary Microsoft decryption keys).
    pub fn extract_profile_gamerpic_png(content_dir: &Path, xuid: &str) -> Option<Vec<u8>> {
        let candidates = [
            content_dir
                .join(xuid)
                .join("FFFE07D1")
                .join("Headers")
                .join("00010000")
                .join(format!("{xuid}.header")),
            content_dir
                .join("FFFE07D1")
                .join("Headers")
                .join("00010000")
                .join(format!("{xuid}.header")),
            content_dir
                .join(xuid)
                .join("FFFE07D1")
                .join("00010000")
                .join(xuid),
            content_dir.join("FFFE07D1").join("00010000").join(xuid),
        ];
        for cand in candidates {
            if !cand.is_file() {
                continue;
            }
            if let Some(png) = probe_file_header(&cand, MAX_HEADER_PROBE_BYTES)
                .and_then(|bytes| parse_stfs_metadata(&bytes))
                .and_then(|meta| meta.icon_png)
            {
                return Some(png);
            }
        }
        None
    }

    fn count_gpd_files(dir: &Path) -> usize {
        let Ok(entries) = fs::read_dir(dir) else {
            return 0;
        };
        let mut count = 0usize;
        for entry in entries.flatten() {
            if let Ok(ft) = entry.file_type() {
                if !ft.is_symlink() && ft.is_file() {
                    let is_gpd = entry
                        .path()
                        .extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case("gpd"));
                    if is_gpd {
                        count += 1;
                    }
                }
            }
        }
        count
    }

    fn count_entries_in_save_dir(save_dir: &Path) -> i64 {
        let Ok(entries) = fs::read_dir(save_dir) else {
            return 0;
        };
        let mut count = 0i64;
        for entry in entries.flatten() {
            if let Ok(ft) = entry.file_type() {
                if !ft.is_symlink() && (ft.is_file() || ft.is_dir()) {
                    count += 1;
                }
            }
        }
        count
    }

    fn count_title_saves_under_parent(parent_dir: &Path) -> i64 {
        let Ok(entries) = fs::read_dir(parent_dir) else {
            return 0;
        };
        let mut count = 0i64;
        for entry in entries.flatten() {
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() || !ft.is_dir() {
                continue;
            }
            let Some(name) = entry.file_name().to_str().map(str::to_string) else {
                continue;
            };
            // Title IDs are 8 hex chars; exclude system container FFFE07D1
            if !Self::is_hex_of_len(&name, 8) || name.eq_ignore_ascii_case("FFFE07D1") {
                continue;
            }
            let save_slot = entry.path().join("00000001");
            if save_slot.is_dir() {
                count += Self::count_entries_in_save_dir(&save_slot);
            }
        }
        count
    }

    fn find_adjacent_cover(game_file_path: &Path) -> Option<PathBuf> {
        let parent = game_file_path.parent()?;
        for candidate in [
            "cover.png",
            "cover.jpg",
            "cover.jpeg",
            "cover.webp",
            "icon.png",
            "ICON.PNG",
        ] {
            let p = parent.join(candidate);
            if p.is_file() {
                return Some(p);
            }
        }
        None
    }
}

impl ConsoleProfileProvider for XeniaCanaryProfileProvider {
    fn console_slug(&self) -> &'static str {
        "xbox360"
    }

    fn collect_native_snapshot(
        &self,
        configured_exe: Option<&Path>,
    ) -> NativeConsoleProfileSnapshot {
        let Some(exe) = configured_exe else {
            return NativeConsoleProfileSnapshot {
                console_slug: "xbox360".to_string(),
                emulator_slug: Some("xenia-canary".to_string()),
                emulator_status: EmulatorStatus::Unconfigured,
                detected_emulator_version: None,
                detected_firmware_version: None,
                emulator_root_dir: None,
                vsh_or_system_boot_ready: false,
                local_users: Vec::new(),
                native_game_scan_dirs: Vec::new(),
                native_save_count: 0,
                native_trophy_dir_present: false,
                trophy_sync_readiness: TrophySyncReadiness::Unavailable,
                native_metadata_json: json!({
                    "portableMode": false,
                    "configPresent": false,
                    "contentDirPresent": false,
                    "gpdFilesDetected": 0
                })
                .to_string(),
                diagnostics: vec![
                    "Xenia Canary ainda não configurado. Configure o executável xenia_canary.exe para sincronizar perfis, saves e jogos do Xbox 360."
                        .to_string(),
                ],
            };
        };

        let valid_exe = match SecurityManager::validate_existing_file(exe) {
            Ok(path) => path,
            Err(_) => {
                return NativeConsoleProfileSnapshot {
                    console_slug: "xbox360".to_string(),
                    emulator_slug: Some("xenia-canary".to_string()),
                    emulator_status: EmulatorStatus::MissingOnDisk,
                    detected_emulator_version: None,
                    detected_firmware_version: None,
                    emulator_root_dir: exe.parent().map(Path::to_path_buf),
                    vsh_or_system_boot_ready: false,
                    local_users: Vec::new(),
                    native_game_scan_dirs: Vec::new(),
                    native_save_count: 0,
                    native_trophy_dir_present: false,
                    trophy_sync_readiness: TrophySyncReadiness::Unavailable,
                    native_metadata_json: json!({
                        "portableMode": false,
                        "configPresent": false,
                        "contentDirPresent": false,
                        "gpdFilesDetected": 0
                    })
                    .to_string(),
                    diagnostics: vec![format!(
                        "Executável Xenia Canary configurado não encontrado no disco: '{}'. Histórico do Hub preservado.",
                        exe.display()
                    )],
                };
            }
        };

        let Some(root_dir) = valid_exe.parent().map(Path::to_path_buf) else {
            return NativeConsoleProfileSnapshot {
                console_slug: "xbox360".to_string(),
                emulator_slug: Some("xenia-canary".to_string()),
                emulator_status: EmulatorStatus::MissingOnDisk,
                detected_emulator_version: None,
                detected_firmware_version: None,
                emulator_root_dir: None,
                vsh_or_system_boot_ready: false,
                local_users: Vec::new(),
                native_game_scan_dirs: Vec::new(),
                native_save_count: 0,
                native_trophy_dir_present: false,
                trophy_sync_readiness: TrophySyncReadiness::Unavailable,
                native_metadata_json: "{}".to_string(),
                diagnostics: vec![
                    "Não foi possível determinar o diretório raiz do Xenia Canary.".to_string(),
                ],
            };
        };

        let layout = XeniaCanaryAdapter::resolve_storage_layout(&root_dir);
        let detected_emulator_version = XeniaCanaryAdapter::read_xenia_log_version(&root_dir);
        let log_analysis = XeniaCanaryAdapter::inspect_xenia_log_analysis(&root_dir);
        let mut diagnostics = Vec::new();
        let mut profiles_map: BTreeMap<String, DetectedLocalUser> = BTreeMap::new();
        let mut native_save_count = 0i64;
        let mut gpd_files_detected = 0usize;
        let mut native_game_scan_dirs = Vec::new();

        let mut content_roots: Vec<PathBuf> = Vec::new();
        if layout.content_dir.is_dir() {
            content_roots.push(layout.content_dir.clone());
        }
        if let Some(hdd_content) = layout.virtual_hdd_content_dir.as_ref() {
            if hdd_content.is_dir() && !content_roots.iter().any(|p| p == hdd_content) {
                content_roots.push(hdd_content.clone());
            }
        }

        if !content_roots.is_empty() {
            for content_root in &content_roots {
                native_game_scan_dirs.push(content_root.clone());

                // 1. Flat upstream profile paths:
                //    <content>/FFFE07D1/00010000/ (kProfile) and <content>/FFFE07D1/00000001/
                let sys_dir = content_root.join("FFFE07D1");
                for sub in ["00010000", "00000001"] {
                    let p = sys_dir.join(sub);
                    if p.is_dir() {
                        Self::scan_profile_folder(
                            &p,
                            &mut profiles_map,
                            &mut gpd_files_detected,
                            &log_analysis.detected_gamertags,
                        );
                    }
                }

                // 2. Flat title saves: <content>/<8-hex-TitleID>/00000001/
                native_save_count += Self::count_title_saves_under_parent(content_root);

                // 3. Per-XUID nested layout:
                //    <content>/<16-hex-XUID>/FFFE07D1/00010000/ (profiles)
                //    <content>/<16-hex-XUID>/<8-hex-TitleID>/00000001/ (saves, including 0000000000000000)
                if let Ok(entries) = fs::read_dir(content_root) {
                    for entry in entries.flatten() {
                        let Ok(ft) = entry.file_type() else {
                            continue;
                        };
                        if ft.is_symlink() || !ft.is_dir() {
                            continue;
                        }
                        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
                            continue;
                        };
                        if !Self::is_hex_of_len(&name, 16) {
                            continue;
                        }
                        let xuid_dir = entry.path();
                        let nested_kprofile = xuid_dir.join("FFFE07D1").join("00010000");
                        if nested_kprofile.is_dir() {
                            Self::scan_profile_folder(
                                &nested_kprofile,
                                &mut profiles_map,
                                &mut gpd_files_detected,
                                &log_analysis.detected_gamertags,
                            );
                        }
                        native_save_count += Self::count_title_saves_under_parent(&xuid_dir);
                    }
                }
            }
        } else {
            diagnostics.push(format!(
                "Diretório content do Xenia Canary ainda não existe em '{}'. Execute um jogo ou ative portable.txt para inicializar.",
                layout.content_dir.display()
            ));
        }

        // Read optional configured profile slot strictly as metadata enrichment (NEVER fabricates users)
        let configured_slot_0 = layout
            .config_path
            .as_deref()
            .and_then(|cfg| XeniaCanaryAdapter::read_bounded_utf8(cfg, 262_144))
            .and_then(|raw| {
                XeniaCanaryAdapter::parse_toml_string_key(&raw, "logged_profile_slot_0_xuid")
            });

        let dash_present =
            XeniaCanaryAdapter::find_imported_system_dir(&layout.storage_root, &root_dir, None)
                .is_some()
                || [
                    layout
                        .storage_root
                        .join("system")
                        .join("flash")
                        .join("dash.xex"),
                    root_dir.join("system").join("flash").join("dash.xex"),
                    root_dir.join("dash.xex"),
                    layout.storage_root.join("dash.xex"),
                ]
                .iter()
                .any(|p| p.is_file() && XeniaCanaryAdapter::is_valid_xex2_file(p));

        let metadata = json!({
            "portableMode": layout.portable_mode,
            "storageRoot": layout.storage_root.to_string_lossy(),
            "contentDir": layout.content_dir.to_string_lossy(),
            "configPresent": layout.config_path.is_some(),
            "contentDirPresent": layout.content_dir.is_dir(),
            "configuredSlot0Xuid": configured_slot_0,
            "gpdFilesDetected": gpd_files_detected,
            "dashXexInRoot": dash_present
        });

        NativeConsoleProfileSnapshot {
            console_slug: "xbox360".to_string(),
            emulator_slug: Some("xenia-canary".to_string()),
            emulator_status: EmulatorStatus::Available,
            detected_emulator_version,
            detected_firmware_version: None,
            emulator_root_dir: Some(root_dir),
            vsh_or_system_boot_ready: dash_present,
            local_users: profiles_map.into_values().collect(),
            native_game_scan_dirs,
            native_save_count,
            native_trophy_dir_present: gpd_files_detected > 0,
            trophy_sync_readiness: if gpd_files_detected > 0 {
                TrophySyncReadiness::Ready
            } else {
                TrophySyncReadiness::Unavailable
            },
            native_metadata_json: metadata.to_string(),
            diagnostics,
        }
    }

    fn find_native_artwork_for_game(
        &self,
        game_file_path: &Path,
    ) -> Option<NativeConsoleArtworkCandidate> {
        if let Some(adj) = Self::find_adjacent_cover(game_file_path) {
            return Some(NativeConsoleArtworkCandidate {
                game_file_path: game_file_path.to_path_buf(),
                icon_path: Some(adj),
                background_path: None,
                embedded_icon_bytes: None,
            });
        }

        // For STFS / GOD / XBLA packages, extract verified embedded PNG thumbnail read-only
        let header = probe_file_header(game_file_path, MAX_HEADER_PROBE_BYTES)?;
        let stfs = parse_stfs_metadata(&header)?;
        let png = stfs.icon_png?;
        Some(NativeConsoleArtworkCandidate {
            game_file_path: game_file_path.to_path_buf(),
            icon_path: None,
            background_path: None,
            embedded_icon_bytes: Some(png),
        })
    }
}

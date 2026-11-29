use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::adapters::discovery::xex_stfs::{
    parse_xex2_metadata, probe_file_header, MAX_HEADER_PROBE_BYTES,
};
use crate::domain::console::{
    CapabilityState, ConsoleCapabilities, FeatureAvailability, FeatureCapability, FeatureKey,
    VerificationLevel,
};
use crate::domain::emulator::{
    DependencyReport, EmulatorAdapter, EmulatorInstallation, FirmwarePackageReport, LaunchCommand,
    SessionOutcome, SystemBootReadiness, SystemFilesReport,
};
use crate::domain::error::DomainError;
use crate::domain::xbox_live::{
    validate_xbox_gamertag, validate_xbox_xuid, XeniaNetplayCapabilityReport,
};
use crate::infrastructure::system::security::SecurityManager;

pub const XEX2_MAGIC: &[u8; 4] = b"XEX2";
const MAX_LOG_PROBE_BYTES: usize = 4096;
const MAX_LOG_HEAD_BYTES: usize = 65_536;
const MAX_LOG_TAIL_BYTES: usize = 98_304;
const MAX_CONFIG_PROBE_BYTES: usize = 262_144;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Xbox360DashboardDiagnostics {
    pub emulator_build_variant: String,
    pub emulator_version: Option<String>,
    pub config_path: Option<String>,
    pub dash_path: Option<String>,
    pub dash_version: Option<String>,
    pub dash_build_number: Option<u16>,
    pub dash_generation: Option<String>,
    pub has_xam_module: bool,
    pub has_hud_module: bool,
    pub found_xzp_files: Vec<String>,
    pub found_font_files: Vec<String>,
    pub missing_recommended_files: Vec<String>,
    pub config_kernel_build_version: Option<u32>,
    pub config_protect_zero: Option<bool>,
    pub config_guide_button: Option<bool>,
    pub config_mount_cache: Option<bool>,
    pub config_allow_avatar_initialization: Option<bool>,
    pub windows_gamebar_intercepting_guide: Option<bool>,
    pub last_crash_summary: Option<String>,
    pub last_exit_intent: Option<String>,
    pub warnings: Vec<String>,
    pub recommended_config_changes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XeniaConfigApplyReport {
    pub config_path: String,
    pub backup_path: String,
    pub updated_keys: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct XeniaLogAnalysis {
    pub last_crash_summary: Option<String>,
    pub missing_files: Vec<String>,
    pub last_exit_intent: Option<String>,
    pub detected_gamertags: BTreeMap<String, String>,
}

pub fn classify_xbox360_dashboard_generation(build: u16) -> &'static str {
    match build {
        0..=6717 => "Blades",
        6718..=12416 => "NXE",
        12417..=14698 => "Kinect",
        _ => "Metro",
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XeniaStorageLayout {
    pub portable_mode: bool,
    pub storage_root: PathBuf,
    pub content_dir: PathBuf,
    pub virtual_hdd_content_dir: Option<PathBuf>,
    pub config_path: Option<PathBuf>,
}

#[derive(Debug, Default, Clone)]
pub struct XeniaCanaryAdapter;

impl XeniaCanaryAdapter {
    pub fn new() -> Self {
        Self
    }

    /// Resolves Xenia Canary's active storage/content directory read-only without mutating user config.
    /// Supports Portable Mode (`portable.txt` or local `xenia-canary.config.toml` + `content/`),
    /// standard Windows Documents Mode (`%USERPROFILE%\Documents\Xenia`), and Xenia Guide LLE's
    /// virtual Xbox 360 HDD (`hdd\Partition1\Content` / `guide_hdd_path`).
    pub fn resolve_storage_layout(root_dir: &Path) -> XeniaStorageLayout {
        let local_portable = root_dir.join("portable.txt").is_file();
        let local_config = Self::find_config_in_dir(root_dir);
        let local_content = root_dir.join("content");
        let local_systems = root_dir.join("systems").is_dir();
        let portable_mode =
            local_portable || (local_config.is_some() && (local_content.is_dir() || local_systems));

        let storage_root = if portable_mode {
            root_dir.to_path_buf()
        } else {
            Self::default_documents_xenia_dir().unwrap_or_else(|| root_dir.to_path_buf())
        };

        let config_path = Self::find_config_in_dir(&storage_root).or(local_config);

        let mut content_dir = Self::find_case_tolerant_dir(&storage_root, &["content", "Content"])
            .unwrap_or_else(|| storage_root.join("content"));
        let mut virtual_hdd_content_dir: Option<PathBuf> = None;

        if let Some(cfg) = config_path.as_deref() {
            if let Some(raw_toml) = Self::read_bounded_utf8(cfg, MAX_CONFIG_PROBE_BYTES) {
                if let Some(custom_storage) = Self::parse_toml_string_key(&raw_toml, "storage_root")
                {
                    let resolved =
                        Self::resolve_config_relative_path(&storage_root, &custom_storage);
                    if resolved.is_dir() {
                        content_dir =
                            Self::find_case_tolerant_dir(&resolved, &["content", "Content"])
                                .unwrap_or_else(|| resolved.join("content"));
                    }
                }
                if let Some(custom_content) = Self::parse_toml_string_key(&raw_toml, "content_root")
                {
                    let resolved =
                        Self::resolve_config_relative_path(&storage_root, &custom_content);
                    content_dir = resolved;
                }
                if let Some(hdd_path) = Self::parse_toml_string_key(&raw_toml, "guide_hdd_path") {
                    let resolved_hdd = Self::resolve_config_relative_path(&storage_root, &hdd_path);
                    if let Some(hdd_content) =
                        Self::find_case_tolerant_dir(&resolved_hdd, &["Content", "content"])
                    {
                        virtual_hdd_content_dir = Some(hdd_content);
                    }
                }
            }
        }

        if virtual_hdd_content_dir.is_none() {
            for base in [&storage_root, &root_dir.to_path_buf()] {
                let default_hdd = base.join("hdd").join("Partition1");
                if let Some(hdd_content) =
                    Self::find_case_tolerant_dir(&default_hdd, &["Content", "content"])
                {
                    virtual_hdd_content_dir = Some(hdd_content);
                    break;
                }
            }
        }

        XeniaStorageLayout {
            portable_mode,
            storage_root,
            content_dir,
            virtual_hdd_content_dir,
            config_path,
        }
    }

    /// Detects whether an installation is a `xenia-guide-hud` (`xam-lle-dashboard`) build capable
    /// of executing real `xam.xex` + `hud.xex` LLE alongside `systems/<build>/dash.xex`.
    pub fn is_guide_lle_installation(root_dir: &Path, raw_toml: Option<&str>) -> bool {
        if let Some(toml) = raw_toml {
            if Self::parse_toml_bool_key(toml, "guide_system_updates_folder").is_some()
                || Self::parse_toml_bool_key(toml, "kernel_xinputd").is_some()
                || Self::parse_toml_bool_key(toml, "kernel_boot_via_xam").is_some()
            {
                return true;
            }
        }
        Self::find_imported_system_dir(root_dir, root_dir, None).is_some()
    }

    /// Locates an imported system folder under `<dir>/systems/<build>/` (used by `Xenia Guide LLE`).
    /// Prefers `preferred_build` when non-zero; otherwise chooses the highest numeric build containing
    /// a valid XEX2 `dash.xex`.
    pub fn find_imported_system_dir(
        storage_root: &Path,
        root_dir: &Path,
        preferred_build: Option<u32>,
    ) -> Option<PathBuf> {
        let mut bases = vec![storage_root.join("systems")];
        let alt = root_dir.join("systems");
        if alt != bases[0] {
            bases.push(alt);
        }
        let mut candidates: Vec<(u32, PathBuf)> = Vec::new();
        for base in bases {
            let Ok(entries) = fs::read_dir(&base) else {
                continue;
            };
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
                let Ok(build_num) = name.parse::<u32>() else {
                    continue;
                };
                let dir = entry.path();
                let dash = dir.join("dash.xex");
                if dash.is_file() && Self::is_valid_xex2_file(&dash) {
                    candidates.push((build_num, dir));
                }
            }
        }
        if let Some(pref) = preferred_build.filter(|&b| b > 0) {
            if let Some((_, dir)) = candidates.iter().find(|(b, _)| *b == pref) {
                return Some(dir.clone());
            }
        }
        candidates.sort_by_key(|(b, _)| *b);
        candidates.pop().map(|(_, dir)| dir)
    }

    /// Locates the user's legally supplied Xbox 360 native `AvatarEditor.xex` (validating XEX2 magic).
    pub fn find_native_avatar_editor(root_dir: &Path) -> Option<PathBuf> {
        let layout = Self::resolve_storage_layout(root_dir);
        let raw_toml = layout
            .config_path
            .as_deref()
            .and_then(|p| Self::read_bounded_utf8(p, MAX_CONFIG_PROBE_BYTES));
        let preferred_build = raw_toml
            .as_deref()
            .and_then(|r| Self::parse_toml_u32_key(r, "guide_system_build"));

        let mut dirs = Vec::new();
        if let Some(sys_dir) =
            Self::find_imported_system_dir(&layout.storage_root, root_dir, preferred_build)
        {
            dirs.push(sys_dir);
        }
        dirs.push(layout.storage_root.join("systems").join("17559"));
        dirs.push(root_dir.join("systems").join("17559"));

        for dir in dirs {
            for candidate in ["AvatarEditor.xex", "avatareditor.xex"] {
                let path = dir.join(candidate);
                if path.is_file() && Self::is_valid_xex2_file(&path) {
                    return Some(path);
                }
            }
        }
        None
    }

    /// Read-only snapshot of all `*.gpd` files under Xenia's profile content trees
    /// (`(path_string, len_bytes, modified_millis)`) used for live in-session achievement watching.
    pub fn discover_gpd_fingerprint(root_dir: &Path) -> Vec<(String, u64, u128)> {
        let layout = Self::resolve_storage_layout(root_dir);
        let mut roots = vec![layout.content_dir];
        if let Some(hdd) = layout.virtual_hdd_content_dir {
            if !roots.contains(&hdd) {
                roots.push(hdd);
            }
        }
        let mut results = Vec::new();
        for base in roots {
            if !base.is_dir() {
                continue;
            }
            let mut stack = vec![(base, 0usize)];
            while let Some((dir, depth)) = stack.pop() {
                if depth > 5 {
                    continue;
                }
                let Ok(entries) = fs::read_dir(&dir) else {
                    continue;
                };
                for entry in entries.flatten() {
                    let Ok(ft) = entry.file_type() else {
                        continue;
                    };
                    if ft.is_symlink() {
                        continue;
                    }
                    let path = entry.path();
                    if ft.is_dir() {
                        stack.push((path, depth + 1));
                    } else if ft.is_file()
                        && path
                            .extension()
                            .and_then(|e| e.to_str())
                            .is_some_and(|e| e.eq_ignore_ascii_case("gpd"))
                    {
                        if let Ok(meta) = fs::metadata(&path) {
                            let mtime = meta
                                .modified()
                                .ok()
                                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                                .map(|d| d.as_millis())
                                .unwrap_or(0);
                            results.push((path.to_string_lossy().to_string(), meta.len(), mtime));
                        }
                    }
                }
            }
        }
        results.sort();
        results
    }

    pub(crate) fn read_bounded_utf8(path: &Path, limit: usize) -> Option<String> {
        let file = File::open(path).ok()?;
        let mut buf = Vec::with_capacity(limit.min(4096));
        file.take(limit as u64).read_to_end(&mut buf).ok()?;
        if buf.is_empty() {
            return None;
        }
        Some(String::from_utf8_lossy(&buf).into_owned())
    }

    /// Reads a string key like `content_root = "..."` from `xenia-canary.config.toml` safely without mutating the file.
    pub fn parse_toml_string_key(raw: &str, key: &str) -> Option<String> {
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('[') {
                continue;
            }
            let Some((lhs, rhs)) = trimmed.split_once('=') else {
                continue;
            };
            if lhs.trim() != key {
                continue;
            }
            let value_part = rhs.trim();
            if let Some(quoted) = value_part.strip_prefix('"') {
                let mut out = String::new();
                let mut escaped = false;
                for ch in quoted.chars() {
                    if escaped {
                        match ch {
                            '\\' => out.push('\\'),
                            '"' => out.push('"'),
                            'n' => out.push('\n'),
                            't' => out.push('\t'),
                            other => out.push(other),
                        }
                        escaped = false;
                    } else if ch == '\\' {
                        escaped = true;
                    } else if ch == '"' {
                        break;
                    } else {
                        out.push(ch);
                    }
                }
                let trimmed_val = out.trim();
                if !trimmed_val.is_empty() {
                    return Some(trimmed_val.to_string());
                }
            } else if let Some(quoted) = value_part.strip_prefix('\'') {
                let val = quoted.split('\'').next().unwrap_or("").trim();
                if !val.is_empty() {
                    return Some(val.to_string());
                }
            }
        }
        None
    }

    pub fn is_valid_xex2_file(path: &Path) -> bool {
        let Ok(mut file) = File::open(path) else {
            return false;
        };
        let mut header = [0u8; 4];
        file.read_exact(&mut header).is_ok() && &header == XEX2_MAGIC
    }

    fn find_config_in_dir(dir: &Path) -> Option<PathBuf> {
        for name in [
            "xenia-canary.config.toml",
            "xenia-edge.config.toml",
            "xenia.config.toml",
        ] {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        None
    }

    pub fn parse_toml_bool_key(raw: &str, key: &str) -> Option<bool> {
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('[') {
                continue;
            }
            let Some((lhs, rhs)) = trimmed.split_once('=') else {
                continue;
            };
            if lhs.trim() != key {
                continue;
            }
            let val = rhs.split('#').next().unwrap_or("").trim();
            if val.eq_ignore_ascii_case("true") {
                return Some(true);
            }
            if val.eq_ignore_ascii_case("false") {
                return Some(false);
            }
        }
        None
    }

    pub fn parse_toml_u32_key(raw: &str, key: &str) -> Option<u32> {
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('[') {
                continue;
            }
            let Some((lhs, rhs)) = trimmed.split_once('=') else {
                continue;
            };
            if lhs.trim() != key {
                continue;
            }
            let val = rhs.split('#').next().unwrap_or("").trim();
            if let Ok(parsed) = val.parse::<u32>() {
                return Some(parsed);
            }
        }
        None
    }

    pub fn read_bounded_tail_utf8(path: &Path, max_bytes: usize) -> Option<String> {
        let mut file = File::open(path).ok()?;
        let len = file.metadata().ok()?.len();
        if len == 0 {
            return None;
        }
        let max_u64 = max_bytes as u64;
        if len > max_u64 {
            let _ = file.seek(SeekFrom::End(-(max_u64 as i64)));
        }
        let mut buf = Vec::with_capacity((len.min(max_u64)) as usize);
        file.take(max_u64).read_to_end(&mut buf).ok()?;
        if buf.is_empty() {
            None
        } else {
            Some(String::from_utf8_lossy(&buf).into_owned())
        }
    }

    /// Resolves candidate active log paths written by Xenia (`xenia-edge.log` for Edge builds,
    /// `xenia.log` for Canary / Guide LLE), deduplicated across `root_dir` and `storage_root`.
    pub fn resolve_candidate_log_paths(executable_path: &Path, root_dir: &Path) -> Vec<PathBuf> {
        let layout = Self::resolve_storage_layout(root_dir);
        let is_edge = executable_path
            .file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|n| n.to_ascii_lowercase().contains("edge"));
        let primary_name = if is_edge {
            "xenia-edge.log"
        } else {
            "xenia.log"
        };
        let mut paths = Vec::new();
        for cand in [
            root_dir.join(primary_name),
            layout.storage_root.join(primary_name),
            root_dir.join("xenia.log"),
            layout.storage_root.join("xenia.log"),
        ] {
            if !paths.contains(&cand) {
                paths.push(cand);
            }
        }
        paths
    }

    /// Detects a genuine runtime Xbox 360 console shutdown request emitted into `xenia.log`
    /// when the player selects "Turn Off Console" / "Desligar Console" inside either the real
    /// Xbox 360 Guide (`hud.xex`) or Dashboard Settings (`dash.xex`).
    ///
    /// Strictly ignores static XEX import-table dump lines (`F <va> <thunk> <ord> !! Hal...`)
    /// so booting `xam.xex` or `dash.xex` can NEVER trigger a false-positive shutdown.
    pub fn detect_xenia_shutdown_signal(chunk: &str) -> Option<&'static str> {
        for line in chunk.lines() {
            let trimmed = line.trim();
            if trimmed.contains("undefined extern call to")
                && trimmed.contains("HalPowerDownToBackgroundMode")
            {
                return Some("hal_power_down_to_background_mode");
            }
            if trimmed.contains("undefined extern call to") && trimmed.contains("HalShutDownSystem")
            {
                return Some("hal_shutdown_system");
            }
            if let Some(idx) = trimmed.find("Unimplemented SMC Command:") {
                let code = trimmed[idx + "Unimplemented SMC Command:".len()..].trim();
                let first_token = code.split_whitespace().next().unwrap_or("");
                if first_token.eq_ignore_ascii_case("82")
                    || first_token.eq_ignore_ascii_case("0x82")
                {
                    return Some("smc_power_off_command");
                }
            }
            if (trimmed.contains("Game requested") || trimmed.contains("undefined extern call to"))
                && trimmed.contains("HalReturnToFirmware")
            {
                return Some("hal_return_to_firmware");
            }
        }
        None
    }

    /// Detects when Xenia Guide LLE's GPU pipeline has actively begun presenting rendered console
    /// frames (`bootanim.xex` / dashboard / title) after completing shader preloading.
    pub fn detect_xenia_first_frame_ready(chunk: &str) -> bool {
        for line in chunk.lines() {
            let trimmed = line.trim();
            if trimmed.contains("SwapTex: #")
                || trimmed.contains("GuideSwapFront:")
                || trimmed.contains("SwapTick: #")
            {
                return true;
            }
        }
        false
    }

    pub fn read_xenia_log_version(root_dir: &Path) -> Option<String> {
        let layout = Self::resolve_storage_layout(root_dir);
        let candidates = [
            root_dir.join("xenia.log"),
            root_dir.join("xenia-edge.log"),
            layout.storage_root.join("xenia.log"),
            layout.storage_root.join("xenia-edge.log"),
        ];
        for log_path in candidates {
            if !log_path.is_file() {
                continue;
            }
            let Some(text) = Self::read_bounded_utf8(&log_path, MAX_LOG_PROBE_BYTES) else {
                continue;
            };
            for line in text.lines().take(32) {
                if let Some(idx) = line.find("Build:") {
                    let version = line[idx + "Build:".len()..].trim();
                    if !version.is_empty() {
                        return Some(version.to_string());
                    }
                }
            }
        }
        None
    }

    /// Parses real diagnostic signals from `xenia.log` (read-only): crash dumps, missing flash
    /// modules, exit-to-dashboard/launch-data intents, and real XUID->Gamertag mappings emitted
    /// by Xenia's own `ProfileManager` (zero proprietary decryption keys!).
    pub fn inspect_xenia_log_analysis(root_dir: &Path) -> XeniaLogAnalysis {
        let layout = Self::resolve_storage_layout(root_dir);
        let candidates = [
            root_dir.join("xenia.log"),
            root_dir.join("xenia-edge.log"),
            layout.storage_root.join("xenia.log"),
            layout.storage_root.join("xenia-edge.log"),
        ];
        let Some(log_path) = candidates.into_iter().find(|p| p.is_file()) else {
            return XeniaLogAnalysis::default();
        };
        let head = Self::read_bounded_utf8(&log_path, MAX_LOG_HEAD_BYTES).unwrap_or_default();
        let tail = Self::read_bounded_tail_utf8(&log_path, MAX_LOG_TAIL_BYTES).unwrap_or_default();
        if head.is_empty() && tail.is_empty() {
            return XeniaLogAnalysis::default();
        }

        let mut analysis = XeniaLogAnalysis::default();
        let mut crash_access: Option<String> = None;
        let mut crash_pc: Option<String> = None;
        let mut saw_crash_header = false;

        // ProfileManager logs `Loaded <gamertag> (GUID: ...)` near the start of `xenia.log`,
        // which can scroll past the 96KB tail during long sessions — scan the head first.
        for line in head.lines().chain(tail.lines()) {
            let trimmed = line.trim();

            // Extract real Gamertag emitted by Xenia ProfileManager:
            // "w> ... User clemson rpg (XUID: E03000007A951A6C) doesn't have profile GPD!"
            if let (Some(u_idx), Some(x_idx)) = (trimmed.find("User "), trimmed.find(" (XUID: ")) {
                let gamertag = trimmed[u_idx + "User ".len()..x_idx].trim();
                let after = &trimmed[x_idx + " (XUID: ".len()..];
                if let Some(end_paren) = after.find(')') {
                    let xuid = after[..end_paren].trim().to_ascii_uppercase();
                    if !gamertag.is_empty()
                        && xuid.len() == 16
                        && xuid.chars().all(|c| c.is_ascii_hexdigit())
                    {
                        analysis
                            .detected_gamertags
                            .insert(xuid, gamertag.to_string());
                    }
                }
            }
            // "i> ... Loaded clemson rpg (GUID: E03000007A951A6C) to slot 0"
            if let (Some(l_idx), Some(g_idx)) = (trimmed.find("Loaded "), trimmed.find(" (GUID: "))
            {
                let gamertag = trimmed[l_idx + "Loaded ".len()..g_idx].trim();
                let after = &trimmed[g_idx + " (GUID: ".len()..];
                if let Some(end_paren) = after.find(')') {
                    let xuid = after[..end_paren].trim().to_ascii_uppercase();
                    if !gamertag.is_empty()
                        && xuid.len() == 16
                        && xuid.chars().all(|c| c.is_ascii_hexdigit())
                    {
                        analysis
                            .detected_gamertags
                            .insert(xuid, gamertag.to_string());
                    }
                }
            }

            if let Some(idx) = trimmed.find("File not found:") {
                let missing = trimmed[idx + "File not found:".len()..].trim().to_string();
                if !missing.is_empty() && !analysis.missing_files.contains(&missing) {
                    analysis.missing_files.push(missing);
                }
            } else if trimmed.contains("ResolvePath(xam) failed") {
                let msg = "ResolvePath(xam) failed - device not found".to_string();
                if !analysis.missing_files.contains(&msg) {
                    analysis.missing_files.push(msg);
                }
            }

            if trimmed.contains("==== CRASH DUMP ====") {
                saw_crash_header = true;
                analysis.last_exit_intent = Some("crash_dump".to_string());
            } else if saw_crash_header && trimmed.contains("PC:") {
                if let Some(idx) = trimmed.find("PC:") {
                    crash_pc = Some(trimmed[idx..].trim().to_string());
                }
            } else if saw_crash_header && trimmed.contains("Access violation") {
                if let Some(idx) = trimmed.find("Access violation") {
                    crash_access = Some(trimmed[idx..].trim().to_string());
                }
            } else if trimmed.contains("Game requested exit to dashboard.") {
                analysis.last_exit_intent = Some("exit_to_dashboard".to_string());
            } else if trimmed.contains("Title closed with new launch data") {
                analysis.last_exit_intent = Some("launch_title_pending".to_string());
            }
        }

        if saw_crash_header {
            let detail = match (crash_access, crash_pc) {
                (Some(acc), Some(pc)) => format!("{acc} ({pc})"),
                (Some(acc), None) => acc,
                (None, Some(pc)) => format!("Crash no guest ({pc})"),
                (None, None) => "CRASH DUMP registrado no xenia.log".to_string(),
            };
            let suffix = if analysis.missing_files.is_empty() {
                String::new()
            } else {
                format!(
                    " · Arquivos ausentes no log: {}",
                    analysis.missing_files.join(", ")
                )
            };
            analysis.last_crash_summary = Some(format!("{detail}{suffix}"));
        }

        analysis
    }

    pub fn inspect_dashboard_diagnostics(
        installation: &EmulatorInstallation,
        registered_dash: Option<&Path>,
    ) -> Xbox360DashboardDiagnostics {
        let layout = Self::resolve_storage_layout(&installation.root_dir);
        let raw_toml = layout
            .config_path
            .as_deref()
            .and_then(|p| Self::read_bounded_utf8(p, MAX_CONFIG_PROBE_BYTES));
        let is_guide_lle =
            Self::is_guide_lle_installation(&installation.root_dir, raw_toml.as_deref());
        let exe_name = installation
            .executable_path
            .file_name()
            .and_then(|s| s.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        let emulator_build_variant = if is_guide_lle {
            "Xenia Guide LLE".to_string()
        } else if exe_name.contains("edge")
            || installation
                .detected_version
                .as_deref()
                .is_some_and(|v| v.to_ascii_lowercase().contains("edge"))
        {
            "Xenia Edge".to_string()
        } else if exe_name.contains("canary") {
            "Xenia Canary".to_string()
        } else {
            "Xenia (Fork Personalizado)".to_string()
        };

        let local_dash = Self::find_local_dash_xex(installation);
        let effective_dash = registered_dash
            .filter(|p| p.is_file() && Self::is_valid_xex2_file(p))
            .map(Path::to_path_buf)
            .or(local_dash);

        let mut dash_version = None;
        let mut dash_build_number = None;
        let mut dash_generation = None;
        if let Some(dp) = effective_dash.as_deref() {
            if let Some(meta) =
                probe_file_header(dp, MAX_HEADER_PROBE_BYTES).and_then(|b| parse_xex2_metadata(&b))
            {
                dash_version = meta.version;
                dash_build_number = meta.build_number;
                dash_generation = meta
                    .build_number
                    .map(|b| classify_xbox360_dashboard_generation(b).to_string());
            }
        }

        let mut has_xam_module = false;
        let mut has_hud_module = false;
        let mut found_xzp_files = Vec::new();
        let mut found_font_files = Vec::new();
        let mut scan_dirs = Vec::new();
        if let Some(dash_parent) = effective_dash.as_deref().and_then(|p| p.parent()) {
            scan_dirs.push(dash_parent.to_path_buf());
        }
        let preferred_build = raw_toml
            .as_deref()
            .and_then(|r| Self::parse_toml_u32_key(r, "guide_system_build"));
        if let Some(imported_sys) = Self::find_imported_system_dir(
            &layout.storage_root,
            &installation.root_dir,
            preferred_build,
        ) {
            if !scan_dirs.iter().any(|d| d == &imported_sys) {
                scan_dirs.push(imported_sys);
            }
        }
        for extra in [
            layout.storage_root.join("system").join("flash"),
            layout.storage_root.join("system").join("sysext"),
            layout.storage_root.join("support").join("fonts"),
            installation.root_dir.join("support").join("fonts"),
            installation.root_dir.clone(),
        ] {
            if extra.is_dir() && !scan_dirs.iter().any(|d| d == &extra) {
                scan_dirs.push(extra);
            }
        }
        // Include versioned sysext subfolders (e.g. `system/sysext/20449700` containing `L.*.xzp`)
        let sysext_dir = layout.storage_root.join("system").join("sysext");
        if let Ok(entries) = fs::read_dir(&sysext_dir) {
            for entry in entries.flatten() {
                if entry
                    .file_type()
                    .is_ok_and(|ft| !ft.is_symlink() && ft.is_dir())
                {
                    let p = entry.path();
                    if !scan_dirs.iter().any(|d| d == &p) {
                        scan_dirs.push(p);
                    }
                }
            }
        }
        for dir in scan_dirs {
            let Ok(entries) = fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let Ok(ft) = entry.file_type() else {
                    continue;
                };
                if ft.is_symlink() || !ft.is_file() {
                    continue;
                }
                let Some(name) = entry.file_name().to_str().map(str::to_string) else {
                    continue;
                };
                let lower = name.to_ascii_lowercase();
                if matches!(lower.as_str(), "xam.xex" | "$flash_xam.xex") {
                    has_xam_module = true;
                } else if matches!(lower.as_str(), "hud.xex" | "$flash_hud.xex") {
                    has_hud_module = true;
                } else if lower.ends_with(".xzp") && !found_xzp_files.contains(&name) {
                    found_xzp_files.push(name);
                } else if (lower.ends_with(".xtt") || lower.ends_with(".ttf"))
                    && !found_font_files.contains(&name)
                {
                    found_font_files.push(name);
                }
            }
        }
        found_xzp_files.sort();
        found_font_files.sort();

        let is_edge_with_system_flash = emulator_build_variant == "Xenia Edge"
            && has_xam_module
            && !found_font_files.is_empty();
        let is_guide_lle_ready = is_guide_lle && has_xam_module && has_hud_module;

        let mut missing_recommended_files = Vec::new();
        if effective_dash.is_none() {
            missing_recommended_files.push(
                "dash.xex (dump legal do console — ex.: Blades, NXE ou Metro 17559)".to_string(),
            );
        } else {
            if !has_xam_module
                && !found_xzp_files
                    .iter()
                    .any(|f| f.eq_ignore_ascii_case("xam.xzp"))
            {
                missing_recommended_files
                    .push("xam.xex / $flash_xam.xex (ou xam.xzp extraído via xextool)".to_string());
            }
            if !found_xzp_files
                .iter()
                .any(|f| f.to_ascii_lowercase().contains("shrdres.xzp"))
                && !is_guide_lle_ready
            {
                missing_recommended_files
                    .push("shrdres.xzp (recursos compartilhados da UI)".to_string());
            }
            if found_font_files.is_empty() {
                missing_recommended_files
                    .push("XenonJKLatin.xtt (fontes do sistema Xbox 360)".to_string());
            }
            if !has_hud_module {
                missing_recommended_files.push(
                    "hud.xex / $flash_hud.xex (opcional — necessário apenas em forks XAM LLE de Guide nativo)"
                        .to_string(),
                );
            }
        }

        let config_kernel_build_version = raw_toml
            .as_deref()
            .and_then(|r| Self::parse_toml_u32_key(r, "kernel_build_version"));
        let config_protect_zero = raw_toml
            .as_deref()
            .and_then(|r| Self::parse_toml_bool_key(r, "protect_zero"));
        let config_guide_button = raw_toml
            .as_deref()
            .and_then(|r| Self::parse_toml_bool_key(r, "guide_button"));
        let config_mount_cache = raw_toml
            .as_deref()
            .and_then(|r| Self::parse_toml_bool_key(r, "mount_cache"));
        let config_allow_avatar_initialization = raw_toml
            .as_deref()
            .and_then(|r| Self::parse_toml_bool_key(r, "allow_avatar_initialization"));
        let config_kernel_xinputd = raw_toml
            .as_deref()
            .and_then(|r| Self::parse_toml_bool_key(r, "kernel_xinputd"));
        let config_guide_system_updates_folder = raw_toml
            .as_deref()
            .and_then(|r| Self::parse_toml_bool_key(r, "guide_system_updates_folder"));

        let windows_gamebar_intercepting_guide = is_windows_gamebar_intercepting_guide();
        let log_analysis = Self::inspect_xenia_log_analysis(&installation.root_dir);

        let mut warnings = Vec::new();
        let mut recommended_config_changes = Vec::new();

        if let (Some(dash_b), Some(cfg_b)) = (dash_build_number, config_kernel_build_version) {
            if u32::from(dash_b) != cfg_b && config_guide_system_updates_folder != Some(true) {
                warnings.push(format!(
                    "kernel_build_version ({cfg_b}) diverge do build real do dash.xex ({dash_b} · {}).",
                    dash_generation.as_deref().unwrap_or("Xbox 360")
                ));
                recommended_config_changes.push(format!("kernel_build_version = {dash_b}"));
            }
        }

        if effective_dash.is_some()
            && config_protect_zero == Some(true)
            && !is_edge_with_system_flash
            && !is_guide_lle_ready
        {
            warnings.push(
                "protect_zero = true no arquivo .toml causa crash imediato (Access violation em 0x0000000100000008) em dashboards Xbox 360 (Blades/NXE/Metro)."
                    .to_string(),
            );
            recommended_config_changes.push("protect_zero = false".to_string());
        }

        if is_guide_lle && config_kernel_xinputd == Some(false) {
            warnings.push(
                "kernel_xinputd = false desativa o driver nativo de controle e o botão Xbox Guide (hud.xex) em builds retail do Xenia Guide LLE."
                    .to_string(),
            );
            recommended_config_changes.push("kernel_xinputd = true".to_string());
        }

        if config_guide_button == Some(false) {
            warnings.push(
                "guide_button = false impede o envio do botão Xbox do controle ao emulador."
                    .to_string(),
            );
            recommended_config_changes.push("guide_button = true".to_string());
        }

        if emulator_build_variant == "Xenia Edge" {
            warnings.push(
                "Xenia Edge utiliza diálogos HLE/ImGui para perfil e abre o menu de contexto do próprio emulador no botão Guide (não executa xam.xex/hud.xex LLE). Para o Xbox Guide autêntico dentro do console, utilize um build Xenia Guide LLE."
                    .to_string(),
            );
        }

        if config_mount_cache == Some(false) {
            warnings.push(
                "mount_cache = false pode impedir leitura de cache da dashboard e jogos."
                    .to_string(),
            );
            recommended_config_changes.push("mount_cache = true".to_string());
        }

        if dash_build_number.is_some_and(|b| b >= 6718)
            && config_allow_avatar_initialization == Some(false)
        {
            warnings.push(
                "Dashboard NXE/Kinect/Metro detectada com allow_avatar_initialization = false (ative somente se possuir o pacote legal de Avatares)."
                    .to_string(),
            );
        }

        if windows_gamebar_intercepting_guide == Some(true) {
            warnings.push(
                "Windows Xbox Game Bar está interceptando o botão Xbox do controle. Desative 'Abrir a Game Bar usando este botão em um controle' nas Configurações do Windows para o Guide ir direto ao console."
                    .to_string(),
            );
        }

        if let Some(crash) = log_analysis.last_crash_summary.as_ref() {
            warnings.push(format!("Último crash detectado no xenia.log: {crash}"));
        }

        Xbox360DashboardDiagnostics {
            emulator_build_variant,
            emulator_version: installation.detected_version.clone(),
            config_path: layout.config_path.map(|p| p.to_string_lossy().to_string()),
            dash_path: effective_dash.map(|p| p.to_string_lossy().to_string()),
            dash_version,
            dash_build_number,
            dash_generation,
            has_xam_module,
            has_hud_module,
            found_xzp_files,
            found_font_files,
            missing_recommended_files,
            config_kernel_build_version,
            config_protect_zero,
            config_guide_button,
            config_mount_cache,
            config_allow_avatar_initialization,
            windows_gamebar_intercepting_guide,
            last_crash_summary: log_analysis.last_crash_summary,
            last_exit_intent: log_analysis.last_exit_intent,
            warnings,
            recommended_config_changes,
        }
    }

    /// Explicitly applies user-confirmed dashboard settings to `xenia-*.config.toml`,
    /// ALWAYS creating a verified `.bak` backup alongside the file before writing.
    pub fn apply_dashboard_config_preset(
        config_path: &Path,
        target_build: Option<u16>,
        disable_protect_zero: bool,
        enable_avatars: bool,
    ) -> Result<XeniaConfigApplyReport, DomainError> {
        let valid_cfg = SecurityManager::validate_existing_file(config_path)?;
        let is_toml = valid_cfg
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("toml"));
        if !is_toml {
            return Err(DomainError::Validation(
                "o arquivo de configuração do Xenia precisa ter extensão .toml".to_string(),
            ));
        }

        let original_content = fs::read_to_string(&valid_cfg).map_err(|e| {
            DomainError::Io(format!(
                "falha ao ler '{}' para backup: {e}",
                valid_cfg.display()
            ))
        })?;

        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let orig_name = valid_cfg
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("xenia-canary.config.toml");
        let backup_path = valid_cfg
            .parent()
            .ok_or_else(|| DomainError::Io("diretório pai do .toml indisponível".to_string()))?
            .join(format!("{orig_name}.bak.{ts}"));

        fs::write(&backup_path, &original_content).map_err(|e| {
            DomainError::Io(format!(
                "falha ao criar backup obrigatório '{}': {e}",
                backup_path.display()
            ))
        })?;

        let mut desired: Vec<(&str, String)> = vec![
            ("guide_button", "true".to_string()),
            ("mount_cache", "true".to_string()),
        ];
        if let Some(build) = target_build {
            desired.push(("kernel_build_version", build.to_string()));
        }
        if disable_protect_zero {
            desired.push(("protect_zero", "false".to_string()));
        }
        if enable_avatars {
            desired.push(("allow_avatar_initialization", "true".to_string()));
        }

        let line_ending = if original_content.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let mut updated_keys = Vec::new();
        let mut out_lines: Vec<String> = Vec::new();

        for line in original_content.lines() {
            let trimmed = line.trim();
            let mut replaced_line: Option<String> = None;
            if !trimmed.is_empty() && !trimmed.starts_with('#') && !trimmed.starts_with('[') {
                if let Some((lhs, rhs)) = line.split_once('=') {
                    let key_name = lhs.trim();
                    if let Some((_, new_val)) = desired.iter().find(|(k, _)| *k == key_name) {
                        let comment_suffix = rhs
                            .find('#')
                            .map(|idx| format!(" {}", &rhs[idx..]))
                            .unwrap_or_default();
                        let current_val = rhs.split('#').next().unwrap_or("").trim();
                        if current_val != new_val {
                            updated_keys.push(format!("{key_name} = {new_val}"));
                        }
                        replaced_line = Some(format!("{key_name} = {new_val}{comment_suffix}"));
                    }
                }
            }
            out_lines.push(replaced_line.unwrap_or_else(|| line.to_string()));
        }

        let mut rebuilt = out_lines.join(line_ending);
        if original_content.ends_with('\n') {
            rebuilt.push_str(line_ending);
        }
        fs::write(&valid_cfg, rebuilt).map_err(|e| {
            DomainError::Io(format!(
                "falha ao gravar configuração atualizada '{}': {e}",
                valid_cfg.display()
            ))
        })?;

        Ok(XeniaConfigApplyReport {
            config_path: valid_cfg.to_string_lossy().to_string(),
            backup_path: backup_path.to_string_lossy().to_string(),
            updated_keys,
        })
    }

    /// Updates `[Profiles] logged_profile_slot_0_xuid` (and optionally `create_profile_gamertag`)
    /// in `xenia-*.config.toml`, ALWAYS creating a verified `.bak.<ts>` backup before writing.
    pub fn set_logged_profile_slot_0(
        config_path: &Path,
        xuid: Option<&str>,
        create_gamertag: Option<&str>,
    ) -> Result<XeniaConfigApplyReport, DomainError> {
        let valid_cfg = SecurityManager::validate_existing_file(config_path)?;
        let is_toml = valid_cfg
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("toml"));
        if !is_toml {
            return Err(DomainError::Validation(
                "o arquivo de configuração do Xenia precisa ter extensão .toml".to_string(),
            ));
        }

        let validated_xuid = match xuid {
            Some(raw) if !raw.trim().is_empty() => validate_xbox_xuid(raw)?,
            _ => String::new(),
        };
        let validated_gt = match create_gamertag {
            Some(raw) if !raw.trim().is_empty() => validate_xbox_gamertag(raw)?,
            _ => String::new(),
        };

        let original_content = fs::read_to_string(&valid_cfg).map_err(|e| {
            DomainError::Io(format!(
                "falha ao ler '{}' para backup de perfil: {e}",
                valid_cfg.display()
            ))
        })?;

        let desired_xuid_quoted = format!("\"{validated_xuid}\"");
        let desired_gt_quoted = format!("\"{validated_gt}\"");

        // Fast no-op check: avoid unnecessary `.bak` churn if values already match exactly
        let cur_xuid = Self::parse_toml_string_key(&original_content, "logged_profile_slot_0_xuid")
            .unwrap_or_default();
        let cur_gt = Self::parse_toml_string_key(&original_content, "create_profile_gamertag")
            .unwrap_or_default();
        let has_slot0_key = original_content
            .lines()
            .any(|l| l.trim_start().starts_with("logged_profile_slot_0_xuid"));
        if has_slot0_key && cur_xuid.eq_ignore_ascii_case(&validated_xuid) && cur_gt == validated_gt
        {
            return Ok(XeniaConfigApplyReport {
                config_path: valid_cfg.to_string_lossy().to_string(),
                backup_path: String::new(),
                updated_keys: Vec::new(),
            });
        }

        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let orig_name = valid_cfg
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("xenia-canary.config.toml");
        let backup_path = valid_cfg
            .parent()
            .ok_or_else(|| DomainError::Io("diretório pai do .toml indisponível".to_string()))?
            .join(format!("{orig_name}.bak.{ts}"));

        fs::write(&backup_path, &original_content).map_err(|e| {
            DomainError::Io(format!(
                "falha ao criar backup obrigatório '{}': {e}",
                backup_path.display()
            ))
        })?;

        let line_ending = if original_content.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let mut updated_keys = Vec::new();
        let mut out_lines: Vec<String> = Vec::new();
        let mut found_slot0 = false;
        let mut found_create_gt = false;

        for line in original_content.lines() {
            let trimmed = line.trim();
            let mut replaced_line: Option<String> = None;
            if !trimmed.is_empty() && !trimmed.starts_with('#') && !trimmed.starts_with('[') {
                if let Some((lhs, rhs)) = line.split_once('=') {
                    let key_name = lhs.trim();
                    if key_name == "logged_profile_slot_0_xuid" {
                        found_slot0 = true;
                        let comment_suffix = rhs
                            .find('#')
                            .map(|idx| format!(" {}", &rhs[idx..]))
                            .unwrap_or_default();
                        updated_keys.push(format!(
                            "logged_profile_slot_0_xuid = {desired_xuid_quoted}"
                        ));
                        replaced_line = Some(format!(
                            "logged_profile_slot_0_xuid = {desired_xuid_quoted}{comment_suffix}"
                        ));
                    } else if key_name == "create_profile_gamertag" {
                        found_create_gt = true;
                        let comment_suffix = rhs
                            .find('#')
                            .map(|idx| format!(" {}", &rhs[idx..]))
                            .unwrap_or_default();
                        updated_keys.push(format!("create_profile_gamertag = {desired_gt_quoted}"));
                        replaced_line = Some(format!(
                            "create_profile_gamertag = {desired_gt_quoted}{comment_suffix}"
                        ));
                    }
                }
            }
            out_lines.push(replaced_line.unwrap_or_else(|| line.to_string()));
        }

        if !found_slot0 || (!validated_gt.is_empty() && !found_create_gt) {
            if !original_content.contains("[Profiles]") {
                out_lines.push(String::new());
                out_lines.push("[Profiles]".to_string());
            }
            if !found_slot0 {
                out_lines.push(format!(
                    "logged_profile_slot_0_xuid = {desired_xuid_quoted}"
                ));
                updated_keys.push(format!(
                    "logged_profile_slot_0_xuid = {desired_xuid_quoted}"
                ));
            }
            if !validated_gt.is_empty() && !found_create_gt {
                out_lines.push(format!("create_profile_gamertag = {desired_gt_quoted}"));
                updated_keys.push(format!("create_profile_gamertag = {desired_gt_quoted}"));
            }
        }

        let mut rebuilt = out_lines.join(line_ending);
        if original_content.ends_with('\n') {
            rebuilt.push_str(line_ending);
        }
        fs::write(&valid_cfg, rebuilt).map_err(|e| {
            DomainError::Io(format!(
                "falha ao gravar configuração de perfil '{}': {e}",
                valid_cfg.display()
            ))
        })?;

        Ok(XeniaConfigApplyReport {
            config_path: valid_cfg.to_string_lossy().to_string(),
            backup_path: backup_path.to_string_lossy().to_string(),
            updated_keys,
        })
    }

    /// Detects whether the Xenia executable was compiled with the Universal Console Hub
    /// in-console Xbox Live bridge (`uch_live_api_url` cvar inside `uch_live_bridge`).
    /// Never assumes support on stock Xenia binaries so unknown CLI flags are never passed.
    pub fn detect_uch_live_bridge_support(exe_path: Option<&Path>) -> bool {
        let Some(path) = exe_path.filter(|p| p.is_file()) else {
            return false;
        };
        let Ok(mut file) = File::open(path) else {
            return false;
        };
        const NEEDLE: &[u8] = b"uch_live_api_url";
        const CHUNK_SIZE: usize = 256 * 1024;
        let mut buf = vec![0u8; CHUNK_SIZE + NEEDLE.len()];
        let mut carry = 0usize;
        let mut total_read = 0usize;
        const MAX_SCAN_BYTES: usize = 96 * 1024 * 1024;
        while total_read < MAX_SCAN_BYTES {
            let Ok(n) = file.read(&mut buf[carry..carry + CHUNK_SIZE]) else {
                break;
            };
            if n == 0 {
                break;
            }
            let valid_len = carry + n;
            if buf[..valid_len].windows(NEEDLE.len()).any(|w| w == NEEDLE) {
                return true;
            }
            total_read += n;
            let keep = NEEDLE.len().saturating_sub(1).min(valid_len);
            buf.copy_within(valid_len - keep..valid_len, 0);
            carry = keep;
        }
        false
    }

    /// Honestly detects Xenia Canary Netplay (`api_address` / System Link), Guide LLE (`xam.xex` /
    /// `hud.xex`), UCH In-Console Live Bridge (`uch_live_api_url`), Avatar Asset Pack (`FFFE07DF00000002`),
    /// and configured slot-0 XUID read-only.
    pub fn detect_netplay_and_avatar_capabilities(
        root_dir: Option<&Path>,
        exe_path: Option<&Path>,
    ) -> XeniaNetplayCapabilityReport {
        let Some(root) = root_dir.filter(|p| p.is_dir()) else {
            return XeniaNetplayCapabilityReport {
                xenia_configured: false,
                build_variant: "Não configurado".to_string(),
                config_path: None,
                supports_netplay_api: false,
                api_address: None,
                upnp_enabled: None,
                supports_system_link_lan: false,
                supports_native_guide_lle: false,
                supports_uch_live_bridge: false,
                avatar_asset_pack_detected: false,
                avatar_asset_pack_path: None,
                configured_slot_0_xuid: None,
                notes: vec![
                    "Xenia Canary ainda não configurado. O Universal Xbox Live continua funcionando offline para gerenciar perfis, conquistas locais, amigos e mensagens.".to_string(),
                ],
            };
        };

        let layout = Self::resolve_storage_layout(root);
        let raw_toml = layout
            .config_path
            .as_deref()
            .and_then(|p| Self::read_bounded_utf8(p, MAX_CONFIG_PROBE_BYTES));

        let is_guide_lle = Self::is_guide_lle_installation(root, raw_toml.as_deref());
        let has_api_address_key = raw_toml.as_deref().is_some_and(|raw| {
            raw.lines().any(|l| {
                let t = l.trim();
                !t.starts_with('#') && t.starts_with("api_address")
            })
        });
        let api_address = raw_toml
            .as_deref()
            .and_then(|r| Self::parse_toml_string_key(r, "api_address"));
        let upnp_enabled = raw_toml
            .as_deref()
            .and_then(|r| Self::parse_toml_bool_key(r, "upnp"));
        let has_network_guid_key = raw_toml.as_deref().is_some_and(|raw| {
            raw.lines().any(|l| {
                let t = l.trim();
                !t.starts_with('#') && t.starts_with("network_guid")
            })
        });
        let configured_slot_0_xuid = raw_toml
            .as_deref()
            .and_then(|r| Self::parse_toml_string_key(r, "logged_profile_slot_0_xuid"))
            .map(|s| s.to_ascii_uppercase());

        let supports_uch_live_bridge = Self::detect_uch_live_bridge_support(exe_path);
        let exe_lower = exe_path
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        let build_variant = if is_guide_lle && supports_uch_live_bridge {
            "Xenia Guide LLE + UCH Live Bridge".to_string()
        } else if is_guide_lle {
            "Xenia Guide LLE".to_string()
        } else if has_api_address_key {
            "Xenia Canary Netplay".to_string()
        } else if exe_lower.contains("edge") {
            "Xenia Edge".to_string()
        } else {
            "Xenia Canary".to_string()
        };

        let mut avatar_candidates: Vec<PathBuf> = Vec::new();
        if let Some(aux) = raw_toml
            .as_deref()
            .and_then(|r| Self::parse_toml_string_key(r, "kernel_system_aux_path"))
        {
            avatar_candidates.push(Self::resolve_config_relative_path(
                &layout.storage_root,
                &aux,
            ));
        }
        if let Some(sys_dir) = Self::find_imported_system_dir(&layout.storage_root, root, None) {
            avatar_candidates.push(sys_dir.join("_packages").join("FFFE07DF00000002"));
        }
        avatar_candidates.push(
            layout
                .storage_root
                .join("systems")
                .join("17559")
                .join("_packages")
                .join("FFFE07DF00000002"),
        );

        let avatar_pack_path = avatar_candidates.into_iter().find(|dir| {
            dir.join("AvatarAssetPack.toc").is_file()
                || dir.join("AvatarAssetPackLegacyV1.toc").is_file()
        });
        let avatar_asset_pack_detected = avatar_pack_path.is_some();

        let mut notes = Vec::new();
        if supports_uch_live_bridge {
            notes.push(
                "UCH Live Bridge detectado no binário Xenia: Dashboard Metro 17559 e Xbox Guide (hud.xex) consultam os serviços independentes do Universal Console Hub em 127.0.0.1 diretamente dentro do console.".to_string(),
            );
        }
        if is_guide_lle {
            notes.push(
                "Xenia Guide LLE detectado: Dashboard Metro/NXE e Xbox Guide (hud.xex) executam nativamente com perfis do slot 0 e arquivos .gpd.".to_string(),
            );
        }
        if has_api_address_key {
            notes.push(format!(
                "Fork Xenia Canary Netplay detectado (api_address = '{}'). Sessões System Link / XOnline Netplay compatíveis.",
                api_address.as_deref().unwrap_or("não definido")
            ));
        } else {
            notes.push(
                "O executável atual não expõe a cvar `api_address` do fork Xenia Canary Netplay. Partidas em grupo local (Hub Party) funcionam localmente; System Link/Netplay em rede requer um build Xenia Canary Netplay.".to_string(),
            );
        }
        if avatar_asset_pack_detected {
            notes.push(
                "Pacote legal de Avatares (AvatarAssetPack.toc) detectado no armazenamento local: a personalização 3D autêntica roda diretamente dentro da Dashboard Xbox 360.".to_string(),
            );
        } else {
            notes.push(
                "Pacote de Avatares 3D (FFFE07DF00000002) não detectado; utilize Gamerpics e Cartão de Jogador personalizados no Hub.".to_string(),
            );
        }

        XeniaNetplayCapabilityReport {
            xenia_configured: true,
            build_variant,
            config_path: layout.config_path.map(|p| p.to_string_lossy().to_string()),
            supports_netplay_api: has_api_address_key,
            api_address,
            upnp_enabled,
            supports_system_link_lan: has_api_address_key || has_network_guid_key,
            supports_native_guide_lle: is_guide_lle,
            supports_uch_live_bridge,
            avatar_asset_pack_detected,
            avatar_asset_pack_path: avatar_pack_path.map(|p| p.to_string_lossy().to_string()),
            configured_slot_0_xuid,
            notes,
        }
    }

    /// Counts real save slots on disk belonging strictly to a specific Xbox 360 XUID.
    pub fn count_profile_saves_on_disk(root_dir: &Path, xuid: &str) -> i64 {
        let layout = Self::resolve_storage_layout(root_dir);
        let mut roots = Vec::new();
        if let Some(hdd) = layout.virtual_hdd_content_dir {
            if hdd.is_dir() {
                roots.push(hdd);
            }
        }
        if layout.content_dir.is_dir() && !roots.iter().any(|p| p == &layout.content_dir) {
            roots.push(layout.content_dir);
        }
        let mut count = 0i64;
        for content_root in roots {
            let xuid_dir = content_root.join(xuid);
            let Ok(entries) = fs::read_dir(&xuid_dir) else {
                continue;
            };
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
                if name.len() != 8
                    || !name.chars().all(|c| c.is_ascii_hexdigit())
                    || name.eq_ignore_ascii_case("FFFE07D1")
                {
                    continue;
                }
                let save_dir = entry.path().join("00000001");
                if let Ok(saves) = fs::read_dir(&save_dir) {
                    count += saves
                        .flatten()
                        .filter(|s| s.file_type().is_ok_and(|t| !t.is_symlink()))
                        .count() as i64;
                }
            }
        }
        count
    }

    fn resolve_config_relative_path(base_dir: &Path, raw: &str) -> PathBuf {
        let candidate = PathBuf::from(raw);
        if candidate.is_absolute() {
            candidate
        } else {
            base_dir.join(candidate)
        }
    }

    fn find_case_tolerant_dir(parent: &Path, names: &[&str]) -> Option<PathBuf> {
        for name in names {
            let p = parent.join(name);
            if p.is_dir() {
                return Some(p);
            }
        }
        None
    }

    pub fn default_documents_xenia_dir() -> Option<PathBuf> {
        #[cfg(windows)]
        if let Some(known_docs) = resolve_windows_known_documents_dir() {
            return Some(known_docs.join("Xenia"));
        }
        std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .map(|home| home.join("Documents").join("Xenia"))
    }

    fn find_local_dash_xex(installation: &EmulatorInstallation) -> Option<PathBuf> {
        let layout = Self::resolve_storage_layout(&installation.root_dir);
        let preferred_build = layout
            .config_path
            .as_deref()
            .and_then(|p| Self::read_bounded_utf8(p, MAX_CONFIG_PROBE_BYTES))
            .and_then(|raw| Self::parse_toml_u32_key(&raw, "guide_system_build"));
        if let Some(sys_dir) = Self::find_imported_system_dir(
            &layout.storage_root,
            &installation.root_dir,
            preferred_build,
        ) {
            let sys_dash = sys_dir.join("dash.xex");
            if sys_dash.is_file() && Self::is_valid_xex2_file(&sys_dash) {
                return Some(sys_dash);
            }
        }
        let candidates = [
            layout
                .storage_root
                .join("system")
                .join("flash")
                .join("dash.xex"),
            installation
                .root_dir
                .join("system")
                .join("flash")
                .join("dash.xex"),
            installation.root_dir.join("dash.xex"),
            layout.storage_root.join("dash.xex"),
        ];
        candidates
            .into_iter()
            .find(|cand| cand.is_file() && Self::is_valid_xex2_file(cand))
    }
}

impl EmulatorAdapter for XeniaCanaryAdapter {
    fn slug(&self) -> &'static str {
        "xenia-canary"
    }

    fn display_name(&self) -> &'static str {
        "Xenia Canary"
    }

    fn console_slug(&self) -> &'static str {
        "xbox360"
    }

    fn capabilities(&self) -> ConsoleCapabilities {
        ConsoleCapabilities {
            supported_states: vec![
                CapabilityState::DirectGameOnly,
                CapabilityState::PartialDashboard,
            ],
            features: vec![
                FeatureCapability {
                    feature: FeatureKey::DirectGameBoot,
                    states: vec![CapabilityState::DirectGameOnly],
                    availability: FeatureAvailability::Available,
                    verification: VerificationLevel::DocumentedUpstream,
                    notes: "Execução direta de títulos Xbox 360 (.xex, .iso, .zar e pacotes STFS/GOD) via Xenia Canary sem shell.".to_string(),
                },
                FeatureCapability {
                    feature: FeatureKey::OriginalDashboard,
                    states: vec![CapabilityState::PartialDashboard],
                    availability: FeatureAvailability::Partial,
                    verification: VerificationLevel::DocumentedUpstream,
                    notes: "Suporte opcional e parcial a dash.xex fornecido legalmente pelo usuário; o modo primário estável é a execução direta de títulos.".to_string(),
                },
                FeatureCapability {
                    feature: FeatureKey::LocalTrophies,
                    states: vec![CapabilityState::Experimental],
                    availability: FeatureAvailability::Experimental,
                    verification: VerificationLevel::DocumentedUpstream,
                    notes: "Arquivos locais de conquistas Xbox 360 (.gpd) variam conforme a build Canary; decodificação local não ativa na Fase 5.1.".to_string(),
                },
                FeatureCapability {
                    feature: FeatureKey::OnlineServices,
                    states: vec![CapabilityState::Unsupported],
                    availability: FeatureAvailability::Unsupported,
                    verification: VerificationLevel::DocumentedUpstream,
                    notes: "Xbox Live oficial não é suportado.".to_string(),
                },
            ],
        }
    }

    fn detect_installation(
        &self,
        configured_exe: Option<&Path>,
    ) -> Result<EmulatorInstallation, DomainError> {
        let exe = configured_exe.ok_or_else(|| {
            DomainError::NotFound(
                "nenhum caminho de executável xenia_canary.exe foi configurado pelo usuário"
                    .to_string(),
            )
        })?;

        let valid_exe = SecurityManager::validate_existing_file(exe)?;
        let root_dir = valid_exe
            .parent()
            .ok_or_else(|| {
                DomainError::Validation(
                    "não foi possível determinar o diretório raiz do Xenia Canary".to_string(),
                )
            })?
            .to_path_buf();

        let mut issues = Vec::new();
        let file_name = valid_exe
            .file_name()
            .and_then(|s| s.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        if !matches!(
            file_name.as_str(),
            "xenia_canary.exe" | "xenia-canary.exe" | "xenia_edge.exe" | "xenia-edge.exe"
        ) {
            issues.push(format!(
                "Nome de executável incomum '{file_name}' (esperado 'xenia_canary.exe', 'xenia-canary.exe', 'xenia_edge.exe' ou 'xenia-edge.exe'). Verifique se apontou para o binário correto."
            ));
        }

        let detected_version = self.verify_version(&valid_exe)?;

        Ok(EmulatorInstallation {
            emulator_slug: self.slug().to_string(),
            executable_path: valid_exe,
            root_dir,
            detected_version,
            is_valid: true,
            issues,
        })
    }

    fn verify_version(&self, exe_path: &Path) -> Result<Option<String>, DomainError> {
        let valid = SecurityManager::validate_existing_file(exe_path)?;
        if let Some(root) = valid.parent() {
            return Ok(Self::read_xenia_log_version(root));
        }
        Ok(None)
    }

    fn check_dependencies(&self, installation: &EmulatorInstallation) -> DependencyReport {
        let mut missing = Vec::new();
        let mut notes = Vec::new();
        if !installation.executable_path.is_file() {
            missing.push("xenia_canary.exe".to_string());
        }
        let layout = Self::resolve_storage_layout(&installation.root_dir);
        notes.push(if layout.portable_mode {
            format!(
                "Modo portátil detectado ({}).",
                layout.storage_root.display()
            )
        } else {
            format!(
                "Modo padrão de armazenamento ({}).",
                layout.storage_root.display()
            )
        });
        if layout.config_path.is_some() {
            notes.push("xenia-canary.config.toml detectado (leitura não destrutiva).".to_string());
        }
        notes.push(
            "Boot direto de jogos (.xex, .iso, .zar, GOD/XBLA) não exige firmware/BIOS."
                .to_string(),
        );
        DependencyReport {
            all_satisfied: missing.is_empty(),
            missing,
            notes,
        }
    }

    fn validate_firmware_package(
        &self,
        package_path: &Path,
    ) -> Result<FirmwarePackageReport, DomainError> {
        let valid_path = SecurityManager::validate_existing_file(package_path)?;
        let (sha256, size_bytes) = SecurityManager::compute_sha256_streaming(&valid_path)?;
        if size_bytes == 0 {
            return Err(DomainError::Validation(format!(
                "arquivo '{}' está vazio (0 bytes)",
                valid_path.display()
            )));
        }

        let header_valid = Self::is_valid_xex2_file(&valid_path);
        let (validation_status, note) = if header_valid {
            (
                "xex2_header_and_hash_validated".to_string(),
                "Cabeçalho XEX2 e hash SHA-256 validados localmente para dashboard parcial (dash.xex). Isto NÃO confirma estabilidade em runtime; jogos podem ser iniciados diretamente sem dash.xex.".to_string(),
            )
        } else {
            (
                "unrecognized_xex2_header".to_string(),
                "Cabeçalho XEX2 não encontrado nos primeiros 4 bytes. Forneça um arquivo dash.xex legítimo obtido do seu console.".to_string(),
            )
        };

        Ok(FirmwarePackageReport {
            file_path: valid_path,
            file_size_bytes: size_bytes,
            sha256,
            header_valid,
            validation_status,
            notes: vec![note],
        })
    }

    fn validate_system_files(&self, installation: &EmulatorInstallation) -> SystemFilesReport {
        let layout = Self::resolve_storage_layout(&installation.root_dir);
        let mut found_paths = Vec::new();
        let mut missing_paths = Vec::new();
        let mut notes = Vec::new();

        if let Some(cfg) = layout.config_path {
            found_paths.push(cfg);
        }
        if layout.content_dir.is_dir() {
            found_paths.push(layout.content_dir);
        }

        let dash_present = if let Some(dash) = Self::find_local_dash_xex(installation) {
            found_paths.push(dash);
            true
        } else {
            missing_paths.push("dash.xex (opcional — apenas para Dashboard Parcial)".to_string());
            false
        };

        notes.push(
            "Execução direta de jogos Xbox 360 já funciona normalmente sem dash.xex.".to_string(),
        );

        SystemFilesReport {
            system_files_present: dash_present,
            found_paths,
            missing_paths,
            notes,
        }
    }

    fn evaluate_boot_readiness(
        &self,
        installation: &EmulatorInstallation,
        firmware_report: Option<&FirmwarePackageReport>,
    ) -> SystemBootReadiness {
        let firmware_package_validated = firmware_report.is_some_and(|r| r.header_valid);
        let firmware_sha256 = firmware_report.map(|r| r.sha256.clone());
        let registered_dash = firmware_report
            .filter(|r| {
                r.header_valid && r.file_path.is_file() && Self::is_valid_xex2_file(&r.file_path)
            })
            .map(|r| r.file_path.as_path());

        let local_dash = Self::find_local_dash_xex(installation);
        let effective_dash = registered_dash.or(local_dash.as_deref());
        let system_files_present = effective_dash.is_some();

        let cmd_result =
            self.build_system_boot_command_with_options(installation, effective_dash, true);

        let mut notes = Vec::new();
        if firmware_package_validated {
            notes.push(
                "Estágio 1/4: Arquivo opcional dash.xex validado localmente (cabeçalho XEX2 + SHA-256)."
                    .to_string(),
            );
        } else {
            notes.push(
                "Estágio 1/4: Nenhum dash.xex validado registrado (opcional — jogos diretos já funcionam sem dash.xex)."
                    .to_string(),
            );
        }

        if system_files_present {
            notes.push(
                "Estágio 2/4: Executável dash.xex presente e verificado para Dashboard Parcial (PARTIAL_DASHBOARD)."
                    .to_string(),
            );
        } else {
            notes.push(
                "Estágio 2/4: dash.xex não presente no disco (modo primário DIRECT_GAME_ONLY segue totalmente disponível)."
                    .to_string(),
            );
        }

        let (command_buildable, generated_command) = match cmd_result {
            Ok(cmd) => {
                notes.push(
                    "Estágio 3/4: Comando seguro de Dashboard Parcial (dash.xex) gerado sem shell."
                        .to_string(),
                );
                (true, Some(cmd))
            }
            Err(err) => {
                notes.push(format!(
                    "Estágio 3/4: Comando dash.xex indisponível ({err})."
                ));
                (false, None)
            }
        };

        notes.push(
            "Estágio 4/4: Confirmação em execução do Dashboard Parcial depende de teste real no seu hardware."
                .to_string(),
        );

        SystemBootReadiness {
            firmware_package_validated,
            firmware_sha256,
            system_files_present,
            command_buildable,
            xmb_runtime_confirmed: false,
            generated_command,
            notes,
        }
    }

    fn build_system_boot_command(
        &self,
        installation: &EmulatorInstallation,
    ) -> Result<LaunchCommand, DomainError> {
        self.build_system_boot_command_with_options(installation, None, true)
    }

    fn build_system_boot_command_with_options(
        &self,
        installation: &EmulatorInstallation,
        system_file: Option<&Path>,
        fullscreen: bool,
    ) -> Result<LaunchCommand, DomainError> {
        let layout = Self::resolve_storage_layout(&installation.root_dir);
        let raw_toml = layout
            .config_path
            .as_deref()
            .and_then(|p| Self::read_bounded_utf8(p, MAX_CONFIG_PROBE_BYTES));
        let is_guide_lle =
            Self::is_guide_lle_installation(&installation.root_dir, raw_toml.as_deref());
        let guide_lle_auto_boot = is_guide_lle
            && raw_toml
                .as_deref()
                .and_then(|r| Self::parse_toml_bool_key(r, "guide_system_updates_folder"))
                == Some(true)
            && raw_toml
                .as_deref()
                .and_then(|r| Self::parse_toml_bool_key(r, "kernel_boot_via_xam"))
                == Some(true);

        let dash_path = if let Some(explicit) = system_file {
            let valid = SecurityManager::validate_existing_file(explicit)?;
            if !Self::is_valid_xex2_file(&valid) {
                return Err(DomainError::Validation(format!(
                    "arquivo '{}' não possui cabeçalho XEX2 válido para dash.xex",
                    valid.display()
                )));
            }
            valid
        } else if let Some(local) = Self::find_local_dash_xex(installation) {
            local
        } else {
            return Err(DomainError::FirmwareMissing(
                "nenhum dash.xex (XEX2) validado encontrado para iniciar o Dashboard Parcial do Xbox 360 — jogos podem ser iniciados diretamente sem dash.xex".to_string(),
            ));
        };

        // On Xenia Guide LLE (`xam-lle-dashboard`) with `guide_system_updates_folder = true` and
        // `kernel_boot_via_xam = true`, launching without a positional target lets the emulator's
        // `SetUpSystemFromUpdatesFolder()` perform the authentic cold boot (`bootanim.xex` ->
        // `xam.xex` LLE -> `hud.xex` Guide -> `systems/<build>/dash.xex`).
        if guide_lle_auto_boot {
            let mut args = Vec::new();
            if fullscreen {
                args.push("--fullscreen=true".to_string());
            }
            return LaunchCommand::new(
                installation.executable_path.clone(),
                args,
                Some(installation.root_dir.clone()),
            );
        }

        let mut args = vec![dash_path.to_string_lossy().to_string()];
        if fullscreen {
            args.push("--fullscreen=true".to_string());
        }
        let is_edge = installation
            .executable_path
            .file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|n| n.to_ascii_lowercase().contains("edge"));
        let has_bootanim = dash_path
            .parent()
            .is_some_and(|p| p.join("bootanim.xex").is_file());
        if is_edge && has_bootanim {
            args.push("--boot_animation=true".to_string());
        }

        LaunchCommand::new(
            installation.executable_path.clone(),
            args,
            Some(installation.root_dir.clone()),
        )
    }

    fn build_game_boot_command(
        &self,
        installation: &EmulatorInstallation,
        game_path: &Path,
    ) -> Result<LaunchCommand, DomainError> {
        self.build_game_boot_command_with_options(installation, game_path, true)
    }

    fn build_game_boot_command_with_options(
        &self,
        installation: &EmulatorInstallation,
        game_path: &Path,
        fullscreen: bool,
    ) -> Result<LaunchCommand, DomainError> {
        let valid_game = SecurityManager::validate_existing_file(game_path)?;
        let mut args = vec![valid_game.to_string_lossy().to_string()];
        if fullscreen {
            args.push("--fullscreen=true".to_string());
        }
        LaunchCommand::new(
            installation.executable_path.clone(),
            args,
            Some(installation.root_dir.clone()),
        )
    }

    fn system_boot_display_title(&self) -> &'static str {
        "Dashboard Parcial Xbox 360 (dash.xex)"
    }

    fn parse_exit_status(&self, exit_code: Option<i32>, stderr_tail: &str) -> SessionOutcome {
        match exit_code {
            Some(0) => SessionOutcome {
                exit_code,
                clean_exit: true,
                diagnostic: "Xenia Canary encerrado normalmente (código 0).".to_string(),
            },
            Some(code) => SessionOutcome {
                exit_code,
                clean_exit: false,
                diagnostic: if stderr_tail.trim().is_empty() {
                    format!("Xenia Canary encerrou com código não-zero ({code}).")
                } else {
                    format!(
                        "Xenia Canary encerrou com código {code}: {}",
                        stderr_tail.trim()
                    )
                },
            },
            None => SessionOutcome {
                exit_code: None,
                clean_exit: false,
                diagnostic:
                    "Xenia Canary foi encerrado sem código de saída (sinal/término forçado)."
                        .to_string(),
            },
        }
    }
}

/// Queries Windows `SHGetKnownFolderPath(FOLDERID_Documents)` so redirected Documents folders
/// (such as OneDrive Known Folder Backup in localized Windows, e.g. `OneDrive\Documentos`)
/// resolve identically to Xenia Canary itself.
#[cfg(windows)]
fn resolve_windows_known_documents_dir() -> Option<PathBuf> {
    use std::ffi::{c_void, OsString};
    use std::os::windows::ffi::OsStringExt;

    #[repr(C)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    // FOLDERID_Documents = {FDD39AD0-238F-46AF-ADB4-6C85480369C7}
    const FOLDERID_DOCUMENTS: Guid = Guid {
        data1: 0xFDD3_9AD0,
        data2: 0x238F,
        data3: 0x46AF,
        data4: [0xAD, 0xB4, 0x6C, 0x85, 0x48, 0x03, 0x69, 0xC7],
    };

    #[link(name = "shell32")]
    extern "system" {
        fn SHGetKnownFolderPath(
            rfid: *const Guid,
            dw_flags: u32,
            h_token: *mut c_void,
            ppsz_path: *mut *mut u16,
        ) -> i32;
    }

    #[link(name = "ole32")]
    extern "system" {
        fn CoTaskMemFree(pv: *mut c_void);
    }

    let mut raw_ptr: *mut u16 = std::ptr::null_mut();
    // SAFETY: Standard Win32 Known Folder query with stack GUID & out-pointer; memory freed via CoTaskMemFree.
    let hr =
        unsafe { SHGetKnownFolderPath(&FOLDERID_DOCUMENTS, 0, std::ptr::null_mut(), &mut raw_ptr) };
    if hr != 0 || raw_ptr.is_null() {
        return None;
    }

    let path = unsafe {
        let mut len = 0usize;
        while *raw_ptr.add(len) != 0 {
            len += 1;
        }
        let slice = std::slice::from_raw_parts(raw_ptr, len);
        let os = OsString::from_wide(slice);
        CoTaskMemFree(raw_ptr as *mut c_void);
        PathBuf::from(os)
    };
    if path.as_os_str().is_empty() {
        None
    } else {
        Some(path)
    }
}

/// Read-only check on `HKCU\Software\Microsoft\GameBar\UseNexusForGameBarEnabled`.
/// Windows defaults to intercepting the Xbox Guide button (`true`) unless explicitly set to `0`.
#[cfg(windows)]
pub fn is_windows_gamebar_intercepting_guide() -> Option<bool> {
    use std::ffi::c_void;

    const HKEY_CURRENT_USER: isize = -2147483647; // 0x80000001
    const KEY_READ: u32 = 0x20019;
    const REG_DWORD: u32 = 4;

    #[link(name = "advapi32")]
    extern "system" {
        fn RegOpenKeyExW(
            h_key: isize,
            lp_sub_key: *const u16,
            ul_options: u32,
            sam_desired: u32,
            phk_result: *mut isize,
        ) -> i32;
        fn RegQueryValueExW(
            h_key: isize,
            lp_value_name: *const u16,
            lp_reserved: *mut u32,
            lp_type: *mut u32,
            lp_data: *mut c_void,
            lpcb_data: *mut u32,
        ) -> i32;
        fn RegCloseKey(h_key: isize) -> i32;
    }

    let subkey: Vec<u16> = "Software\\Microsoft\\GameBar"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let value_name: Vec<u16> = "UseNexusForGameBarEnabled"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();

    let mut hkey: isize = 0;
    // SAFETY: Standard read-only Win32 registry query with null-terminated UTF-16 strings.
    let open_res =
        unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) };
    if open_res != 0 {
        return Some(true);
    }

    let mut val_type: u32 = 0;
    let mut val_data: u32 = 1;
    let mut data_len: u32 = std::mem::size_of::<u32>() as u32;
    let query_res = unsafe {
        let res = RegQueryValueExW(
            hkey,
            value_name.as_ptr(),
            std::ptr::null_mut(),
            &mut val_type,
            (&mut val_data as *mut u32).cast::<c_void>(),
            &mut data_len,
        );
        let _ = RegCloseKey(hkey);
        res
    };

    if query_res == 0 && val_type == REG_DWORD {
        Some(val_data != 0)
    } else {
        // When unset on Windows 10/11, Game Bar intercepts the Guide button by default
        Some(true)
    }
}

#[cfg(not(windows))]
pub fn is_windows_gamebar_intercepting_guide() -> Option<bool> {
    None
}

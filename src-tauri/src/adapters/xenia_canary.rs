use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::domain::console::{
    CapabilityState, ConsoleCapabilities, FeatureAvailability, FeatureCapability, FeatureKey,
    VerificationLevel,
};
use crate::domain::emulator::{
    DependencyReport, EmulatorAdapter, EmulatorInstallation, FirmwarePackageReport, LaunchCommand,
    SessionOutcome, SystemBootReadiness, SystemFilesReport,
};
use crate::domain::error::DomainError;
use crate::infrastructure::system::security::SecurityManager;

pub const XEX2_MAGIC: &[u8; 4] = b"XEX2";
const MAX_LOG_PROBE_BYTES: usize = 4096;
const MAX_CONFIG_PROBE_BYTES: usize = 65536;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XeniaStorageLayout {
    pub portable_mode: bool,
    pub storage_root: PathBuf,
    pub content_dir: PathBuf,
    pub config_path: Option<PathBuf>,
}

#[derive(Debug, Default, Clone)]
pub struct XeniaCanaryAdapter;

impl XeniaCanaryAdapter {
    pub fn new() -> Self {
        Self
    }

    /// Resolves Xenia Canary's active storage/content directory read-only without mutating user config.
    /// Supports both Portable Mode (`portable.txt` or local `xenia-canary.config.toml` + `content/`)
    /// and standard Windows Documents Mode (`%USERPROFILE%\Documents\Xenia`).
    pub fn resolve_storage_layout(root_dir: &Path) -> XeniaStorageLayout {
        let local_portable = root_dir.join("portable.txt").is_file();
        let local_config = root_dir.join("xenia-canary.config.toml");
        let local_content = root_dir.join("content");
        let portable_mode = local_portable || (local_config.is_file() && local_content.is_dir());

        let storage_root = if portable_mode {
            root_dir.to_path_buf()
        } else {
            Self::default_documents_xenia_dir().unwrap_or_else(|| root_dir.to_path_buf())
        };

        let config_candidate = storage_root.join("xenia-canary.config.toml");
        let config_path = if config_candidate.is_file() {
            Some(config_candidate)
        } else if local_config.is_file() {
            Some(local_config)
        } else {
            None
        };

        let mut content_dir = Self::find_case_tolerant_dir(&storage_root, &["content", "Content"])
            .unwrap_or_else(|| storage_root.join("content"));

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
            }
        }

        XeniaStorageLayout {
            portable_mode,
            storage_root,
            content_dir,
            config_path,
        }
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

    pub fn read_xenia_log_version(root_dir: &Path) -> Option<String> {
        let layout = Self::resolve_storage_layout(root_dir);
        let candidates = [
            root_dir.join("xenia.log"),
            layout.storage_root.join("xenia.log"),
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
        let candidates = [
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
        if file_name != "xenia_canary.exe" && file_name != "xenia-canary.exe" {
            issues.push(format!(
                "Nome de executável incomum '{file_name}' (esperado 'xenia_canary.exe' ou 'xenia-canary.exe'). Verifique se apontou para o binário correto."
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

        let mut args = vec![dash_path.to_string_lossy().to_string()];
        if fullscreen {
            args.push("--fullscreen=true".to_string());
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

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rusqlite::params;
use serde::{Deserialize, Serialize};

use crate::adapters::registry::AdapterRegistry;
use crate::adapters::xenia_canary::{
    Xbox360DashboardDiagnostics, XeniaCanaryAdapter, XeniaConfigApplyReport,
};
use crate::domain::console::ConsoleRecord;
use crate::domain::console_profile::SyncTrigger;
use crate::domain::emulator::{
    EmulatorAdapter, EmulatorInstallation, EmulatorRecord, FirmwarePackageReport,
    SystemBootReadiness,
};
use crate::domain::environment::{RuntimeVerificationFeature, RuntimeVerificationStatus};
use crate::domain::error::DomainError;
use crate::domain::player::{GameRecord, GameVersionRecord, PlayerProfile, ProfileStatistics};
use crate::domain::trophy::{AchievementProviderRecord, TrophyRecord};
use crate::infrastructure::db::console_env_repo::ConsoleEnvRepository;
use crate::infrastructure::db::manager::{BackupReport, DatabaseManager};
use crate::infrastructure::db::repositories::{FirmwareRecordDto, SqliteRepositories};
use crate::infrastructure::system::cover_cache::CoverCache;
use crate::infrastructure::system::process_manager::ProcessManager;
use crate::infrastructure::system::security::SecurityManager;
use crate::infrastructure::system::windows_gamepad::WindowsGamepadMonitor;

use super::backup_service::BackupService;
use super::console_profile_sync_service::ConsoleProfileSyncService;
use super::environment_service::{ConsoleEnvironmentDto, EnvironmentService};
use super::live_session_orchestrator::LiveSessionOrchestrator;
use super::scanner_service::ScannerService;
use super::session_service::SessionService;
use super::statistics_service::StatisticsService;
use super::theme_service::ThemePackageService;
use super::trophy_sync_service::TrophySyncService;
use super::xbox_connected_service::XboxConnectedService;
use super::xbox_lan_service::XboxLanService;
use super::xbox_live_service::XboxLiveService;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityEntryDto {
    pub id: String,
    pub event_type: String,
    pub entity_type: String,
    pub entity_id: String,
    pub summary: String,
    pub occurred_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rpcs3InspectionDto {
    pub configured: bool,
    pub installation: Option<EmulatorInstallation>,
    pub readiness: Option<SystemBootReadiness>,
    pub diagnostic: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmulatorInspectionDto {
    pub emulator_slug: String,
    pub console_slug: String,
    pub configured: bool,
    pub installation: Option<EmulatorInstallation>,
    pub readiness: Option<SystemBootReadiness>,
    pub diagnostic: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsoleDetailsDto {
    pub console: ConsoleRecord,
    pub emulator: Option<EmulatorRecord>,
    pub firmware_records: Vec<FirmwareRecordDto>,
    pub rpcs3_inspection: Option<Rpcs3InspectionDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HubBootstrapDto {
    pub app_name: String,
    pub version: String,
    pub phase: u8,
    pub profile: PlayerProfile,
    pub statistics: ProfileStatistics,
    pub consoles: Vec<ConsoleRecord>,
    pub emulators: Vec<EmulatorRecord>,
    pub games: Vec<GameRecord>,
    pub achievement_providers: Vec<AchievementProviderRecord>,
    pub trophies: Vec<TrophyRecord>,
    pub firmware_records: Vec<FirmwareRecordDto>,
    pub recent_activity: Vec<ActivityEntryDto>,
    pub settings: BTreeMap<String, String>,
    pub rpcs3_inspection: Rpcs3InspectionDto,
    pub emulator_inspections: BTreeMap<String, EmulatorInspectionDto>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProfileRequest {
    pub username: String,
    pub display_name: String,
    pub bio: String,
    pub privacy_level: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisterGameRequest {
    pub console_slug: String,
    pub title: String,
    pub version_label: String,
    pub region: String,
    pub serial_code: Option<String>,
    pub file_path: String,
    pub metadata_source: String,
}

#[derive(Clone)]
pub struct AppServices {
    pub repos: SqliteRepositories,
    pub adapters: AdapterRegistry,
    pub process_manager: ProcessManager,
    pub backup_dir: PathBuf,
    pub cover_cache_dir: PathBuf,
    environment: EnvironmentService,
    console_profile_sync: ConsoleProfileSyncService,
    trophy_sync: TrophySyncService,
    live_sessions: LiveSessionOrchestrator,
    scanner: ScannerService,
    sessions: SessionService,
    statistics: StatisticsService,
    backups: BackupService,
    themes: ThemePackageService,
    xbox_live: XboxLiveService,
    xbox_connected: XboxConnectedService,
    xbox_lan: XboxLanService,
    gamepad_monitor: Arc<WindowsGamepadMonitor>,
}

impl AppServices {
    /// Preserved Phase 1 constructor signature for full backward compatibility.
    pub fn new(db: DatabaseManager, adapters: AdapterRegistry, backup_dir: PathBuf) -> Self {
        let cover_cache_dir = backup_dir
            .parent()
            .unwrap_or(&backup_dir)
            .join("cache")
            .join("covers");
        Self::with_dirs(db, adapters, backup_dir, cover_cache_dir)
    }

    pub fn with_dirs(
        db: DatabaseManager,
        adapters: AdapterRegistry,
        backup_dir: PathBuf,
        cover_cache_dir: PathBuf,
    ) -> Self {
        let themes_dir = backup_dir.parent().unwrap_or(&backup_dir).join("themes");
        let environment = EnvironmentService::new(db.clone(), cover_cache_dir.clone());
        let console_profile_sync =
            ConsoleProfileSyncService::new(db.clone(), cover_cache_dir.clone());
        let trophy_sync = TrophySyncService::new(db.clone(), cover_cache_dir.clone());
        let gamepad_monitor = Arc::new(WindowsGamepadMonitor::new());
        let live_sessions =
            LiveSessionOrchestrator::new(db.clone(), adapters.clone(), cover_cache_dir.clone());
        live_sessions.attach_gamepad_monitor(Arc::clone(&gamepad_monitor));
        {
            let sessions_for_chord = live_sessions.clone();
            gamepad_monitor.set_exit_chord_callback(Arc::new(move || {
                let _ = sessions_for_chord.stop_active_session();
            }));
            let sessions_for_guide = live_sessions.clone();
            gamepad_monitor.set_guide_button_callback(Arc::new(move || {
                let _ = sessions_for_guide.toggle_session_guide_overlay();
            }));
        }
        let scanner = ScannerService::new(db.clone());
        let sessions = SessionService::new(db.clone());
        let statistics = StatisticsService::new(db.clone());
        let backups = BackupService::new(db.clone(), backup_dir.clone());
        let themes = ThemePackageService::new(themes_dir);
        let downloads_dir = backup_dir
            .parent()
            .unwrap_or(&backup_dir)
            .join("downloads")
            .join("xbox360");
        let xbox_live =
            XboxLiveService::new(db.clone(), cover_cache_dir.clone(), backup_dir.clone());
        let xbox_lan = XboxLanService::new(db.clone());
        let xbox_connected = XboxConnectedService::new_with_lan(
            db.clone(),
            downloads_dir,
            themes.clone(),
            Some(Arc::new(xbox_lan.clone())),
        );
        live_sessions.set_xbox_live_api_base_url(xbox_connected.local_api_base_url());
        live_sessions.set_xbox_lan_system_link_port(Some(xbox_lan.system_link_port()));
        Self {
            repos: SqliteRepositories::new(db),
            adapters,
            process_manager: ProcessManager::new(),
            backup_dir,
            cover_cache_dir,
            environment,
            console_profile_sync,
            trophy_sync,
            live_sessions,
            scanner,
            sessions,
            statistics,
            backups,
            themes,
            xbox_live,
            xbox_connected,
            xbox_lan,
            gamepad_monitor,
        }
    }

    pub fn xbox_live_service(&self) -> &XboxLiveService {
        &self.xbox_live
    }

    pub fn xbox_connected_service(&self) -> &XboxConnectedService {
        &self.xbox_connected
    }

    pub fn xbox_lan_service(&self) -> &XboxLanService {
        &self.xbox_lan
    }

    pub fn theme_service(&self) -> &ThemePackageService {
        &self.themes
    }

    pub fn gamepad_monitor(&self) -> &Arc<WindowsGamepadMonitor> {
        &self.gamepad_monitor
    }

    pub fn environment_service(&self) -> &EnvironmentService {
        &self.environment
    }

    pub fn console_profile_sync_service(&self) -> &ConsoleProfileSyncService {
        &self.console_profile_sync
    }

    pub fn trophy_sync_service(&self) -> &TrophySyncService {
        &self.trophy_sync
    }

    pub fn live_session_orchestrator(&self) -> &LiveSessionOrchestrator {
        &self.live_sessions
    }

    pub fn scanner_service(&self) -> &ScannerService {
        &self.scanner
    }

    pub fn session_service(&self) -> &SessionService {
        &self.sessions
    }

    pub fn statistics_service(&self) -> &StatisticsService {
        &self.statistics
    }

    pub fn backup_service(&self) -> &BackupService {
        &self.backups
    }

    pub fn get_console_environment(
        &self,
        slug: &str,
    ) -> Result<ConsoleEnvironmentDto, DomainError> {
        let rpcs3_inspection = if slug == "ps3" {
            Some(self.inspect_rpcs3()?)
        } else {
            None
        };
        let emulator_inspection = self
            .repos
            .list_emulators()?
            .into_iter()
            .find(|e| e.console_slug == slug)
            .and_then(|e| self.inspect_emulator(&e.slug).ok());
        self.environment
            .get_console_environment(slug, rpcs3_inspection, emulator_inspection)
    }

    pub fn list_games_sanitized(&self) -> Result<Vec<GameRecord>, DomainError> {
        let profile = self.repos.get_active_profile()?;
        let mut games = self.repos.list_games(&profile.id)?;
        for game in &mut games {
            game.cover_path = CoverCache::sanitize_cover_for_frontend(
                game.cover_path.as_deref(),
                &self.cover_cache_dir,
            );
        }
        Ok(games)
    }

    pub fn list_recent_activity(
        &self,
        profile_id: &str,
        limit: i64,
    ) -> Result<Vec<ActivityEntryDto>, DomainError> {
        self.repos.db().with_connection(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, event_type, entity_type, entity_id, summary, occurred_at
                     FROM activity_history
                     WHERE profile_id = ?1
                     ORDER BY occurred_at DESC
                     LIMIT ?2",
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;

            let rows = stmt
                .query_map(params![profile_id, limit], |r| {
                    Ok(ActivityEntryDto {
                        id: r.get(0)?,
                        event_type: r.get(1)?,
                        entity_type: r.get(2)?,
                        entity_id: r.get(3)?,
                        summary: r.get(4)?,
                        occurred_at: r.get(5)?,
                    })
                })
                .map_err(|e| DomainError::Database(e.to_string()))?;

            let mut out = Vec::new();
            for row in rows {
                out.push(row.map_err(|e| DomainError::Database(e.to_string()))?);
            }
            Ok(out)
        })
    }

    pub fn get_bootstrap(&self) -> Result<HubBootstrapDto, DomainError> {
        let profile = self.repos.get_active_profile()?;
        let statistics = self.repos.get_profile_statistics(&profile.id)?;
        let consoles = self.repos.list_consoles()?;
        let emulators = self.repos.list_emulators()?;
        let games = self.list_games_sanitized()?;
        let achievement_providers = self.repos.list_achievement_providers()?;
        let trophies = self.repos.list_trophies(&profile.id)?;
        let firmware_records = self.repos.list_firmware_records()?;
        let recent_activity = self.list_recent_activity(&profile.id, 15)?;
        let settings = self.repos.get_all_settings()?;
        let rpcs3_inspection = self.inspect_rpcs3()?;
        let mut emulator_inspections = BTreeMap::new();
        for slug in self.adapters.list_slugs() {
            if let Ok(insp) = self.inspect_emulator(slug) {
                emulator_inspections.insert(slug.to_string(), insp);
            }
        }

        Ok(HubBootstrapDto {
            app_name: "Universal Console Hub".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            phase: 1,
            profile,
            statistics,
            consoles,
            emulators,
            games,
            achievement_providers,
            trophies,
            firmware_records,
            recent_activity,
            settings,
            rpcs3_inspection,
            emulator_inspections,
        })
    }

    pub fn get_console_details(&self, slug: &str) -> Result<ConsoleDetailsDto, DomainError> {
        let console = self.repos.get_console_by_slug(slug)?;
        let emulator = self
            .repos
            .list_emulators()?
            .into_iter()
            .find(|e| e.console_slug == slug);
        let firmware_records = self
            .repos
            .list_firmware_records()?
            .into_iter()
            .filter(|f| f.console_slug == slug)
            .collect();
        let rpcs3_inspection = if slug == "ps3" {
            Some(self.inspect_rpcs3()?)
        } else {
            None
        };

        Ok(ConsoleDetailsDto {
            console,
            emulator,
            firmware_records,
            rpcs3_inspection,
        })
    }

    pub fn configure_emulator_path(
        &self,
        slug: &str,
        exe_path: &str,
    ) -> Result<EmulatorRecord, DomainError> {
        let trimmed = exe_path.trim();
        if trimmed.is_empty() {
            return Err(DomainError::Validation(
                "caminho do executável não pode estar vazio".to_string(),
            ));
        }

        let detected_version = if let Some(adapter) = self.adapters.get(slug) {
            let install = adapter.detect_installation(Some(Path::new(trimmed)))?;
            install.detected_version
        } else {
            // For future Phase 5 emulators, still validate local executable file cleanly
            let _ = SecurityManager::validate_existing_file(Path::new(trimmed))?;
            None
        };

        let record =
            self.repos
                .update_emulator_executable(slug, trimmed, detected_version.as_deref())?;
        // Automatically synchronize real console profile after emulator configuration
        let _ = self
            .console_profile_sync
            .sync_console_profile(&record.console_slug, SyncTrigger::EmulatorConfigured);
        Ok(record)
    }

    pub fn inspect_rpcs3(&self) -> Result<Rpcs3InspectionDto, DomainError> {
        let insp = self.inspect_emulator("rpcs3")?;
        Ok(Rpcs3InspectionDto {
            configured: insp.configured,
            installation: insp.installation,
            readiness: insp.readiness,
            diagnostic: insp.diagnostic,
        })
    }

    pub fn inspect_emulator(
        &self,
        emulator_slug: &str,
    ) -> Result<EmulatorInspectionDto, DomainError> {
        let emu = self
            .repos
            .list_emulators()?
            .into_iter()
            .find(|e| e.slug == emulator_slug);

        let Some(adapter) = self.adapters.get(emulator_slug) else {
            let console_slug = emu
                .as_ref()
                .map(|e| e.console_slug.clone())
                .unwrap_or_else(|| "unknown".to_string());
            let configured = emu
                .as_ref()
                .and_then(|e| e.executable_path.as_ref())
                .is_some();
            return Ok(EmulatorInspectionDto {
                emulator_slug: emulator_slug.to_string(),
                console_slug,
                configured,
                installation: None,
                readiness: None,
                diagnostic: format!(
                    "Adaptador nativo de '{emulator_slug}' ainda planejado para etapas seguintes da Fase 5."
                ),
            });
        };

        let console_slug = adapter.console_slug().to_string();
        let Some(exe_str) = emu.and_then(|e| e.executable_path) else {
            let diagnostic = if emulator_slug == "rpcs3" {
                "RPCS3 ainda não configurado. Informe o caminho local do rpcs3.exe para inspecionar arquivos de sistema e firmware.".to_string()
            } else if emulator_slug == "xenia-canary" {
                "Xenia Canary ainda não configurado. Informe o caminho local do xenia_canary.exe para jogar títulos Xbox 360 (.xex, .iso, .zar e GOD/XBLA) diretamente.".to_string()
            } else {
                format!(
                    "{} ainda não configurado. Informe o caminho local do executável para inspecionar a instalação.",
                    adapter.display_name()
                )
            };
            return Ok(EmulatorInspectionDto {
                emulator_slug: emulator_slug.to_string(),
                console_slug,
                configured: false,
                installation: None,
                readiness: None,
                diagnostic,
            });
        };

        let install = match adapter.detect_installation(Some(Path::new(&exe_str))) {
            Ok(inst) => inst,
            Err(err) => {
                return Ok(EmulatorInspectionDto {
                    emulator_slug: emulator_slug.to_string(),
                    console_slug,
                    configured: true,
                    installation: None,
                    readiness: None,
                    diagnostic: format!(
                        "Caminho configurado '{exe_str}' não pôde ser validado: {err}"
                    ),
                });
            }
        };

        let latest_fw = self
            .repos
            .list_firmware_records()?
            .into_iter()
            .find(|f| f.console_slug == console_slug && f.emulator_slug == emulator_slug);

        let fw_report = latest_fw.map(|rec| FirmwarePackageReport {
            file_path: PathBuf::from(&rec.file_path),
            file_size_bytes: u64::try_from(rec.file_size_bytes).unwrap_or(0),
            sha256: rec.sha256,
            header_valid: matches!(
                rec.validation_status.as_str(),
                "package_header_and_hash_validated" | "xex2_header_and_hash_validated"
            ),
            validation_status: rec.validation_status,
            notes: vec![rec.notes],
        });

        let mut readiness = adapter.evaluate_boot_readiness(&install, fw_report.as_ref());
        let env_repo = ConsoleEnvRepository::new(self.repos.db().clone());
        if let Ok(verifications) = env_repo.list_runtime_verifications(&console_slug) {
            let confirmed = verifications.iter().any(|v| {
                v.emulator_slug == emulator_slug
                    && v.feature_key == RuntimeVerificationFeature::OriginalDashboard
                    && v.status == RuntimeVerificationStatus::RuntimeConfirmed
            });
            readiness.xmb_runtime_confirmed = confirmed;
        }

        let diagnostic = if emulator_slug == "rpcs3" {
            if readiness.xmb_runtime_confirmed {
                "RPCS3 configurado com arquivos de sistema presentes e execução real do XMB confirmada em runtime.".to_string()
            } else if readiness.system_files_present && readiness.command_buildable {
                "RPCS3 detectado com arquivos de sistema presentes e comando seguro pronto para iniciar o PS3 XMB; confirme a execução real após testar.".to_string()
            } else {
                "RPCS3 detectado, porém arquivos de sistema (dev_flash/vsh/module/vsh.self e dev_hdd0) ainda estão ausentes.".to_string()
            }
        } else if emulator_slug == "xenia-canary" {
            if readiness.system_files_present && readiness.command_buildable {
                "Xenia Canary configurado e pronto para execução direta de jogos Xbox 360 (.xex, .iso, .zar, GOD/XBLA) e Dashboard Parcial opcional (dash.xex).".to_string()
            } else {
                "Xenia Canary configurado e pronto para execução direta de jogos Xbox 360 (.xex, .iso, .zar e GOD/XBLA). O arquivo dash.xex é opcional (apenas para Dashboard Parcial).".to_string()
            }
        } else {
            format!(
                "{} configurado e validado localmente.",
                adapter.display_name()
            )
        };

        Ok(EmulatorInspectionDto {
            emulator_slug: emulator_slug.to_string(),
            console_slug,
            configured: true,
            installation: Some(install),
            readiness: Some(readiness),
            diagnostic,
        })
    }

    pub fn register_firmware_file(
        &self,
        console_slug: &str,
        emulator_slug: &str,
        file_path: &str,
    ) -> Result<FirmwareRecordDto, DomainError> {
        let trimmed = file_path.trim();
        if trimmed.is_empty() {
            return Err(DomainError::Validation(
                "caminho do arquivo de firmware não pode estar vazio".to_string(),
            ));
        }

        let record = if let Some(adapter) = self.adapters.get(emulator_slug) {
            let report = adapter.validate_firmware_package(Path::new(trimmed))?;
            let notes = report.notes.join(" ");
            self.repos.upsert_firmware_record(
                console_slug,
                emulator_slug,
                "system_firmware_package",
                &report.file_path.to_string_lossy(),
                report.file_size_bytes,
                &report.sha256,
                &report.validation_status,
                &notes,
            )?
        } else {
            let valid = SecurityManager::validate_existing_file(Path::new(trimmed))?;
            let (sha256, size_bytes) = SecurityManager::compute_sha256_streaming(&valid)?;
            self.repos.upsert_firmware_record(
                console_slug,
                emulator_slug,
                "user_system_file",
                &valid.to_string_lossy(),
                size_bytes,
                &sha256,
                "file_hash_recorded_phase_1",
                "Hash SHA-256 calculado localmente sem armazenar nem distribuir o arquivo proprietário.",
            )?
        };
        let _ = self
            .console_profile_sync
            .sync_console_profile(console_slug, SyncTrigger::EmulatorConfigured);
        Ok(record)
    }

    pub fn update_active_profile(
        &self,
        req: UpdateProfileRequest,
    ) -> Result<PlayerProfile, DomainError> {
        self.repos.update_active_profile(
            &req.username,
            &req.display_name,
            &req.bio,
            &req.privacy_level,
        )
    }

    pub fn register_game(
        &self,
        req: RegisterGameRequest,
    ) -> Result<(GameRecord, GameVersionRecord), DomainError> {
        self.repos.register_game_with_version(
            &req.console_slug,
            &req.title,
            &req.version_label,
            &req.region,
            req.serial_code.as_deref(),
            &req.file_path,
            &req.metadata_source,
        )
    }

    pub fn toggle_game_favorite(&self, game_id: &str) -> Result<bool, DomainError> {
        let profile = self.repos.get_active_profile()?;
        self.repos.toggle_favorite(&profile.id, game_id)
    }

    pub fn update_setting(
        &self,
        key: &str,
        value: &str,
    ) -> Result<BTreeMap<String, String>, DomainError> {
        self.repos.upsert_setting(key, value)?;
        self.repos.get_all_settings()
    }

    pub fn create_database_backup(
        &self,
        file_name: Option<String>,
    ) -> Result<BackupReport, DomainError> {
        self.backups.create_backup(file_name)
    }

    /// Runs a comprehensive read-only pre-boot audit of the user's Xbox 360 Xenia installation,
    /// registered `dash.xex` build generation, companion flash files, `.toml` settings, Windows
    /// Game Bar Guide-button interception, and last `xenia.log` crash dump.
    pub fn get_xbox360_dashboard_diagnostics(
        &self,
    ) -> Result<Xbox360DashboardDiagnostics, DomainError> {
        let emu = self
            .repos
            .list_emulators()?
            .into_iter()
            .find(|e| e.slug == "xenia-canary")
            .ok_or_else(|| {
                DomainError::NotFound("emulador 'xenia-canary' não encontrado".to_string())
            })?;
        let exe_str = emu.executable_path.as_deref().ok_or_else(|| {
            DomainError::Validation(
                "configure o executável xenia_canary.exe / xenia_edge.exe antes de auditar a dashboard"
                    .to_string(),
            )
        })?;
        let adapter = XeniaCanaryAdapter::new();
        let install = adapter.detect_installation(Some(Path::new(exe_str)))?;
        let registered_dash = self
            .repos
            .list_firmware_records()?
            .into_iter()
            .find(|f| {
                f.console_slug == "xbox360"
                    && f.emulator_slug == "xenia-canary"
                    && f.validation_status == "xex2_header_and_hash_validated"
            })
            .map(|f| PathBuf::from(f.file_path));
        Ok(XeniaCanaryAdapter::inspect_dashboard_diagnostics(
            &install,
            registered_dash.as_deref(),
        ))
    }

    /// Explicitly applies user-confirmed dashboard settings to the Xenia `.toml` file after
    /// creating a mandatory `.bak` backup copy alongside it.
    pub fn apply_xenia_dashboard_config(
        &self,
        disable_protect_zero: bool,
        enable_avatars: bool,
    ) -> Result<XeniaConfigApplyReport, DomainError> {
        let diag = self.get_xbox360_dashboard_diagnostics()?;
        let cfg_path = diag.config_path.as_deref().ok_or_else(|| {
            DomainError::NotFound(
                "nenhum arquivo xenia-canary.config.toml / xenia-edge.config.toml encontrado; execute o emulador uma vez primeiro"
                    .to_string(),
            )
        })?;
        let report = XeniaCanaryAdapter::apply_dashboard_config_preset(
            Path::new(cfg_path),
            diag.dash_build_number,
            disable_protect_zero,
            enable_avatars,
        )?;
        let _ = self
            .console_profile_sync
            .sync_console_profile("xbox360", SyncTrigger::EmulatorConfigured);
        Ok(report)
    }
}

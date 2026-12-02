use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, State};

use crate::adapters::xenia_canary::{Xbox360DashboardDiagnostics, XeniaConfigApplyReport};
use crate::application::backup_service::BackupFileEntry;
use crate::application::console_profile_sync_service::ConsoleProfileOverviewDto;
use crate::application::environment_service::ConsoleEnvironmentDto;
use crate::application::services::{
    ActivityEntryDto, AppServices, ConsoleDetailsDto, EmulatorInspectionDto, HubBootstrapDto,
    RegisterGameRequest, Rpcs3InspectionDto, UpdateProfileRequest,
};
use crate::application::trophy_sync_service::TrophyCenterOverviewDto;
use crate::application::xbox_connected_service::{
    RegisterMarketplaceItemRequest, SaveXboxAvatarRequest, SaveXboxPrivacyRequest,
};
use crate::application::xbox_live_service::{
    AddXboxFriendRequest, CreateXboxProfileRequest, CreateXboxSessionRequest,
    RecordManualXboxAchievementRequest, SendXboxMessageRequest, UpdateXboxProfileRequest,
};
use crate::domain::console::ConsoleRecord;
use crate::domain::console_profile::{ConsoleSyncReport, SyncTrigger};
use crate::domain::emulator::EmulatorRecord;
use crate::domain::environment::{
    ConsoleScanPath, ConsoleSetting, RuntimeVerificationFeature, RuntimeVerificationRecord,
    RuntimeVerificationStatus,
};
use crate::domain::error::DomainError;
use crate::domain::player::{GameRecord, PlayerProfile};
use crate::domain::scanner::{ScanProgressEvent, ScanSummaryDto};
use crate::domain::session::{ActiveSessionSnapshot, StatisticsOverview};
use crate::domain::theme::InstalledThemePackage;
use crate::domain::trophy::{AchievementProviderRecord, TrophyRecord, TrophySyncReport};
use crate::domain::xbox_connected::{
    IssuedXboxAuthTokenDto, MarketplaceItemRecord, XboxAchievementComparisonDto,
    XboxAvatarProfileRecord, XboxConnectedEcosystemDto, XboxDownloadRecord,
    XboxFriendRequestRecord, XboxNetworkStatusDto, XboxProfilePrivacyRecord,
};
use crate::domain::xbox_lan::{
    LanInstallationIdentity, LanPeerRecord, LanRemoteFriendRequestRecord, LanRemoteMessageRecord,
    LanSessionInviteRecord, LanSessionRecord, XboxLanNetworkOverviewDto,
};
use crate::domain::xbox_live::{
    XboxLiveAchievementRecord, XboxLiveFriendRecord, XboxLiveGroupRecord, XboxLiveMessageRecord,
    XboxLiveOverviewDto, XboxLiveProfile, XboxLiveProfileBackupReport, XboxLiveSessionRecord,
    XboxLiveSyncReport, XboxPresenceState, XboxSessionStatus, XboxSubscriptionState,
};
use crate::infrastructure::db::console_env_repo::{GameDetailsDto, UpdateGameMetadataInput};
use crate::infrastructure::db::manager::{BackupInspectionReport, BackupReport, LiveRestoreReport};
use crate::infrastructure::db::repositories::FirmwareRecordDto;
use crate::infrastructure::db::trophy_repo::DetailedTrophyRow;
use crate::infrastructure::system::universal_live_network_diag::{
    run_network_diagnostics, run_network_field_test, FieldTestReport, NetworkDiagnosticReport,
};
use crate::infrastructure::system::universal_live_udp_relay::DEFAULT_UDP_RELAY_PORT;
use crate::infrastructure::system::windows_gamepad::ConnectedGamepadInfo;
use crate::infrastructure::system::xbox_lan_network::{
    load_universal_live_network_config, save_universal_live_network_config,
    UniversalLiveNetworkConfig,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HubHealthDto {
    pub app_name: String,
    pub version: String,
    pub phase: u8,
}

#[tauri::command]
pub fn ping_hub() -> HubHealthDto {
    HubHealthDto {
        app_name: "Universal Console Hub".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        phase: 1,
    }
}

#[tauri::command]
pub fn get_hub_bootstrap(services: State<'_, AppServices>) -> Result<HubBootstrapDto, DomainError> {
    let dto = services.get_bootstrap()?;
    if let Some(cfg_json) = dto.settings.get("gamepad.config_json") {
        services.gamepad_monitor().apply_config_json(cfg_json);
    }
    Ok(dto)
}

#[tauri::command]
pub fn list_consoles(services: State<'_, AppServices>) -> Result<Vec<ConsoleRecord>, DomainError> {
    services.repos.list_consoles()
}

#[tauri::command]
pub fn get_console_details(
    slug: String,
    services: State<'_, AppServices>,
) -> Result<ConsoleDetailsDto, DomainError> {
    services.get_console_details(&slug)
}

#[tauri::command]
pub fn list_emulators(
    services: State<'_, AppServices>,
) -> Result<Vec<EmulatorRecord>, DomainError> {
    services.repos.list_emulators()
}

#[tauri::command]
pub fn configure_emulator_path(
    slug: String,
    exe_path: String,
    services: State<'_, AppServices>,
) -> Result<EmulatorRecord, DomainError> {
    services.configure_emulator_path(&slug, &exe_path)
}

#[tauri::command]
pub fn inspect_rpcs3(services: State<'_, AppServices>) -> Result<Rpcs3InspectionDto, DomainError> {
    services.inspect_rpcs3()
}

#[tauri::command]
pub fn inspect_emulator(
    slug: String,
    services: State<'_, AppServices>,
) -> Result<EmulatorInspectionDto, DomainError> {
    services.inspect_emulator(&slug)
}

#[tauri::command]
pub fn register_firmware_file(
    console_slug: String,
    emulator_slug: String,
    file_path: String,
    services: State<'_, AppServices>,
) -> Result<FirmwareRecordDto, DomainError> {
    services.register_firmware_file(&console_slug, &emulator_slug, &file_path)
}

#[tauri::command]
pub fn get_active_profile(services: State<'_, AppServices>) -> Result<PlayerProfile, DomainError> {
    services.repos.get_active_profile()
}

#[tauri::command]
pub fn update_active_profile(
    request: UpdateProfileRequest,
    services: State<'_, AppServices>,
) -> Result<PlayerProfile, DomainError> {
    services.update_active_profile(request)
}

#[tauri::command]
pub fn list_games(services: State<'_, AppServices>) -> Result<Vec<GameRecord>, DomainError> {
    services.list_games_sanitized()
}

#[tauri::command]
pub fn register_game(
    request: RegisterGameRequest,
    services: State<'_, AppServices>,
) -> Result<GameRecord, DomainError> {
    let (game, _) = services.register_game(request)?;
    Ok(game)
}

#[tauri::command]
pub fn toggle_game_favorite(
    game_id: String,
    services: State<'_, AppServices>,
) -> Result<bool, DomainError> {
    services.toggle_game_favorite(&game_id)
}

#[tauri::command]
pub fn list_achievement_providers(
    services: State<'_, AppServices>,
) -> Result<Vec<AchievementProviderRecord>, DomainError> {
    services.repos.list_achievement_providers()
}

#[tauri::command]
pub fn list_trophies(services: State<'_, AppServices>) -> Result<Vec<TrophyRecord>, DomainError> {
    let profile = services.repos.get_active_profile()?;
    services.repos.list_trophies(&profile.id)
}

#[tauri::command]
pub fn get_app_settings(
    services: State<'_, AppServices>,
) -> Result<BTreeMap<String, String>, DomainError> {
    services.repos.get_all_settings()
}

#[tauri::command]
pub fn update_app_setting(
    key: String,
    value: String,
    services: State<'_, AppServices>,
) -> Result<BTreeMap<String, String>, DomainError> {
    let updated = services.update_setting(&key, &value)?;
    if key == "gamepad.config_json" {
        services.gamepad_monitor().apply_config_json(&value);
    }
    Ok(updated)
}

#[tauri::command]
pub fn create_database_backup(
    file_name: Option<String>,
    services: State<'_, AppServices>,
) -> Result<BackupReport, DomainError> {
    services.create_database_backup(file_name)
}

// ===== Phase 2 Commands (13 new commands, total = 31) =====

#[tauri::command]
pub fn get_console_environment(
    slug: String,
    services: State<'_, AppServices>,
) -> Result<ConsoleEnvironmentDto, DomainError> {
    services.get_console_environment(&slug)
}

#[tauri::command]
pub fn add_console_scan_path(
    console_slug: String,
    directory_path: String,
    recursive: bool,
    app: AppHandle,
    services: State<'_, AppServices>,
) -> Result<ConsoleScanPath, DomainError> {
    let added =
        services
            .environment_service()
            .add_scan_path(&console_slug, &directory_path, recursive)?;
    if let Ok(report) = services
        .console_profile_sync_service()
        .sync_console_profile(&console_slug, SyncTrigger::DirectoryChanged)
    {
        let _ = app.emit("profile:synced", &report);
    }
    Ok(added)
}

#[tauri::command]
pub fn remove_console_scan_path(
    path_id: String,
    services: State<'_, AppServices>,
) -> Result<bool, DomainError> {
    services.environment_service().remove_scan_path(&path_id)
}

#[tauri::command]
pub async fn scan_console_library(
    console_slug: String,
    on_progress: Channel<ScanProgressEvent>,
    app: AppHandle,
    services: State<'_, AppServices>,
) -> Result<ScanSummaryDto, DomainError> {
    let scanner = services.scanner_service().clone();
    let sync = services.console_profile_sync_service().clone();
    let slug_for_sync = console_slug.clone();
    let (summary, sync_report) = tokio::task::spawn_blocking(move || {
        let summary = scanner.scan_console(&console_slug, |evt| {
            let _ = on_progress.send(evt);
        })?;
        let report = sync
            .sync_console_profile(&slug_for_sync, SyncTrigger::ScanCompleted)
            .ok();
        Ok::<_, DomainError>((summary, report))
    })
    .await
    .map_err(|e| DomainError::Io(format!("scanner task failed to join: {e}")))??;

    if let Some(report) = sync_report {
        let _ = app.emit("profile:synced", &report);
    }
    Ok(summary)
}

#[tauri::command]
pub fn update_console_setting(
    console_slug: String,
    key: String,
    value: String,
    services: State<'_, AppServices>,
) -> Result<ConsoleSetting, DomainError> {
    services
        .environment_service()
        .update_console_setting(&console_slug, &key, &value)
}

#[tauri::command]
pub fn get_game_details(
    game_id: String,
    services: State<'_, AppServices>,
) -> Result<GameDetailsDto, DomainError> {
    services.environment_service().get_game_details(&game_id)
}

#[tauri::command]
pub fn update_game_metadata(
    request: UpdateGameMetadataInput,
    services: State<'_, AppServices>,
) -> Result<GameRecord, DomainError> {
    services.environment_service().update_game_metadata(request)
}

#[tauri::command]
pub fn set_game_cover(
    game_id: String,
    source_image_path: String,
    services: State<'_, AppServices>,
) -> Result<GameRecord, DomainError> {
    services
        .environment_service()
        .set_game_cover(&game_id, &source_image_path)
}

#[tauri::command]
pub fn get_statistics_overview(
    services: State<'_, AppServices>,
) -> Result<StatisticsOverview, DomainError> {
    services.statistics_service().get_statistics_overview()
}

#[tauri::command]
pub fn list_activity_history(
    event_type_filter: Option<String>,
    limit: Option<i64>,
    services: State<'_, AppServices>,
) -> Result<Vec<ActivityEntryDto>, DomainError> {
    services
        .statistics_service()
        .list_activity_history(event_type_filter.as_deref(), limit.unwrap_or(100))
}

#[tauri::command]
pub fn list_database_backups(
    services: State<'_, AppServices>,
) -> Result<Vec<BackupFileEntry>, DomainError> {
    services.backup_service().list_backups()
}

#[tauri::command]
pub fn inspect_database_backup(
    backup_path: String,
    services: State<'_, AppServices>,
) -> Result<BackupInspectionReport, DomainError> {
    services
        .backup_service()
        .inspect_backup(Path::new(&backup_path))
}

#[tauri::command]
pub fn restore_database_backup(
    backup_path: String,
    services: State<'_, AppServices>,
) -> Result<LiveRestoreReport, DomainError> {
    services
        .backup_service()
        .restore_backup(Path::new(&backup_path))
}

// ===== Phase 3 Commands (7 new commands, total = 38) =====

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordRuntimeVerificationRequest {
    pub console_slug: String,
    pub emulator_slug: String,
    pub game_id: Option<String>,
    pub feature_key: RuntimeVerificationFeature,
    pub emulator_version: String,
    pub status: RuntimeVerificationStatus,
    pub evidence_notes: String,
}

#[tauri::command]
pub fn get_console_profile(
    console_slug: String,
    services: State<'_, AppServices>,
) -> Result<ConsoleProfileOverviewDto, DomainError> {
    services
        .console_profile_sync_service()
        .get_console_profile_overview(&console_slug)
}

#[tauri::command]
pub async fn sync_console_profile(
    console_slug: String,
    trigger: Option<String>,
    app: AppHandle,
    services: State<'_, AppServices>,
) -> Result<ConsoleSyncReport, DomainError> {
    let parsed_trigger = match trigger.as_deref() {
        Some(raw) => SyncTrigger::parse(raw)?,
        None => SyncTrigger::Manual,
    };
    let sync = services.console_profile_sync_service().clone();
    let report = tokio::task::spawn_blocking(move || {
        sync.sync_console_profile(&console_slug, parsed_trigger)
    })
    .await
    .map_err(|e| DomainError::Io(format!("profile sync task failed to join: {e}")))??;
    let _ = app.emit("profile:synced", &report);
    Ok(report)
}

#[tauri::command]
pub async fn launch_console_system(
    console_slug: String,
    services: State<'_, AppServices>,
) -> Result<ActiveSessionSnapshot, DomainError> {
    services
        .live_session_orchestrator()
        .launch_console_system(&console_slug)
        .await
}

#[tauri::command]
pub async fn launch_game(
    game_id: String,
    game_version_id: Option<String>,
    services: State<'_, AppServices>,
) -> Result<ActiveSessionSnapshot, DomainError> {
    services
        .live_session_orchestrator()
        .launch_game(&game_id, game_version_id.as_deref())
        .await
}

#[tauri::command]
pub fn get_active_session(services: State<'_, AppServices>) -> ActiveSessionSnapshot {
    services.live_session_orchestrator().get_active_session()
}

#[tauri::command]
pub fn stop_active_session(services: State<'_, AppServices>) -> Result<bool, DomainError> {
    services.live_session_orchestrator().stop_active_session()
}

#[tauri::command]
pub fn record_runtime_verification(
    request: RecordRuntimeVerificationRequest,
    services: State<'_, AppServices>,
) -> Result<RuntimeVerificationRecord, DomainError> {
    services
        .live_session_orchestrator()
        .record_runtime_verification(
            &request.console_slug,
            &request.emulator_slug,
            request.game_id.as_deref(),
            request.feature_key,
            &request.emulator_version,
            request.status,
            &request.evidence_notes,
        )
}

// ===== Phase 4 Commands (3 new — total 41) =====

#[tauri::command]
pub async fn sync_console_trophies(
    console_slug: String,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<TrophySyncReport, DomainError> {
    let trophy_sync = services.trophy_sync_service().clone();
    let report =
        tokio::task::spawn_blocking(move || trophy_sync.sync_console_trophies(&console_slug))
            .await
            .map_err(|e| DomainError::Process(format!("trophy sync task failed: {e}")))??;
    let _ = app_handle.emit("trophies:synced", &report);
    if !report.newly_unlocked.is_empty() {
        let _ = app_handle.emit("trophies:unlocked", &report.newly_unlocked);
    }
    Ok(report)
}

#[tauri::command]
pub fn get_trophy_center_overview(
    console_slug: Option<String>,
    services: State<'_, AppServices>,
) -> Result<TrophyCenterOverviewDto, DomainError> {
    services
        .trophy_sync_service()
        .get_trophy_center_overview(console_slug.as_deref())
}

#[tauri::command]
pub fn list_game_trophies(
    game_id: String,
    services: State<'_, AppServices>,
) -> Result<Vec<DetailedTrophyRow>, DomainError> {
    services.trophy_sync_service().list_game_trophies(&game_id)
}

// ===== Visual Redesign: Safe Theme Packages & Windows Gamepad IPC (4 new — total 45) =====

#[tauri::command]
pub fn list_installed_themes(
    services: State<'_, AppServices>,
) -> Result<Vec<InstalledThemePackage>, DomainError> {
    services.theme_service().list_installed_themes()
}

#[tauri::command]
pub fn import_theme_package(
    source_path: String,
    services: State<'_, AppServices>,
) -> Result<InstalledThemePackage, DomainError> {
    services
        .theme_service()
        .import_theme_package(Path::new(source_path.trim()))
}

#[tauri::command]
pub fn remove_installed_theme(
    theme_id: String,
    services: State<'_, AppServices>,
) -> Result<bool, DomainError> {
    services.theme_service().remove_installed_theme(&theme_id)
}

#[tauri::command]
pub fn list_connected_gamepads(services: State<'_, AppServices>) -> Vec<ConnectedGamepadInfo> {
    services.gamepad_monitor().list_connected_gamepads()
}

#[tauri::command]
pub fn focus_active_session_window(services: State<'_, AppServices>) -> bool {
    services
        .live_session_orchestrator()
        .focus_active_session_window()
}

#[tauri::command]
pub fn get_xbox360_dashboard_diagnostics(
    services: State<'_, AppServices>,
) -> Result<Xbox360DashboardDiagnostics, DomainError> {
    services.get_xbox360_dashboard_diagnostics()
}

#[tauri::command]
pub fn apply_xenia_dashboard_config(
    disable_protect_zero: bool,
    enable_avatars: bool,
    services: State<'_, AppServices>,
) -> Result<XeniaConfigApplyReport, DomainError> {
    services.apply_xenia_dashboard_config(disable_protect_zero, enable_avatars)
}

#[tauri::command]
pub fn toggle_session_guide_overlay(services: State<'_, AppServices>) -> bool {
    services
        .live_session_orchestrator()
        .toggle_session_guide_overlay()
}

#[tauri::command]
pub async fn switch_session_to_game(
    game_id: String,
    services: State<'_, AppServices>,
) -> Result<ActiveSessionSnapshot, DomainError> {
    services
        .live_session_orchestrator()
        .switch_session_to_game(&game_id)
        .await
}

#[tauri::command]
pub async fn switch_session_to_system(
    console_slug: String,
    services: State<'_, AppServices>,
) -> Result<ActiveSessionSnapshot, DomainError> {
    services
        .live_session_orchestrator()
        .switch_session_to_system(&console_slug)
        .await
}

// ===== Universal Xbox Live Ecosystem Commands =====

#[tauri::command]
pub fn get_xbox_live_overview(
    selected_profile_id: Option<String>,
    services: State<'_, AppServices>,
) -> Result<XboxLiveOverviewDto, DomainError> {
    let active_session = services.live_session_orchestrator().get_active_session();
    services
        .xbox_live_service()
        .get_overview(selected_profile_id.as_deref(), &active_session)
}

#[tauri::command]
pub async fn sync_xbox_live_from_xenia(
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<XboxLiveSyncReport, DomainError> {
    let svc = services.xbox_live_service().clone();
    let report = tokio::task::spawn_blocking(move || svc.sync_from_xenia())
        .await
        .map_err(|e| DomainError::Process(format!("xbox live sync task failed: {e}")))??;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(report)
}

#[tauri::command]
pub fn create_xbox_live_profile(
    request: CreateXboxProfileRequest,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<XboxLiveProfile, DomainError> {
    let profile = services.xbox_live_service().create_profile(request)?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(profile)
}

#[tauri::command]
pub fn update_xbox_live_profile(
    request: UpdateXboxProfileRequest,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<XboxLiveProfile, DomainError> {
    let profile = services.xbox_live_service().update_profile(request)?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(profile)
}

#[tauri::command]
pub fn set_xbox_live_profile_gamerpic(
    profile_id: String,
    image_path: String,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<XboxLiveProfile, DomainError> {
    let profile = services
        .xbox_live_service()
        .set_profile_gamerpic(&profile_id, &image_path)?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(profile)
}

#[tauri::command]
pub fn set_active_xbox_live_profile(
    profile_id: String,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<XboxLiveProfile, DomainError> {
    let profile = services
        .xbox_live_service()
        .set_active_profile(&profile_id)?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(profile)
}

#[tauri::command]
pub fn set_primary_xbox_live_profile(
    profile_id: String,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<XboxLiveProfile, DomainError> {
    let profile = services
        .xbox_live_service()
        .set_primary_profile(&profile_id)?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(profile)
}

#[tauri::command]
pub fn delete_xbox_live_profile(
    profile_id: String,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<(), DomainError> {
    services.xbox_live_service().delete_profile(&profile_id)?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(())
}

#[tauri::command]
pub fn set_xbox_live_subscription_state(
    profile_id: String,
    state: XboxSubscriptionState,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<XboxLiveProfile, DomainError> {
    let profile = services
        .xbox_live_service()
        .set_subscription_state(&profile_id, state)?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(profile)
}

#[tauri::command]
pub fn set_xbox_live_presence_state(
    profile_id: String,
    state: XboxPresenceState,
    activity_text: String,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<XboxLiveProfile, DomainError> {
    let profile =
        services
            .xbox_live_service()
            .set_presence_state(&profile_id, state, &activity_text)?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(profile)
}

#[tauri::command]
pub fn record_manual_xbox_achievement(
    request: RecordManualXboxAchievementRequest,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<XboxLiveAchievementRecord, DomainError> {
    let ach = services
        .xbox_live_service()
        .record_manual_achievement(request)?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(ach)
}

#[tauri::command]
pub fn add_xbox_live_friend(
    request: AddXboxFriendRequest,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<XboxLiveFriendRecord, DomainError> {
    let friend = services.xbox_live_service().add_friend(request)?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(friend)
}

#[tauri::command]
pub fn remove_xbox_live_friend(
    owner_profile_id: String,
    friend_id: String,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<(), DomainError> {
    services
        .xbox_live_service()
        .remove_friend(&owner_profile_id, &friend_id)?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(())
}

#[tauri::command]
pub fn create_xbox_live_group(
    owner_profile_id: String,
    name: String,
    description: String,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<XboxLiveGroupRecord, DomainError> {
    let group =
        services
            .xbox_live_service()
            .create_group(&owner_profile_id, &name, &description)?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(group)
}

#[tauri::command]
pub fn delete_xbox_live_group(
    owner_profile_id: String,
    group_id: String,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<(), DomainError> {
    services
        .xbox_live_service()
        .delete_group(&owner_profile_id, &group_id)?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(())
}

#[tauri::command]
pub fn set_xbox_live_group_membership(
    owner_profile_id: String,
    group_id: String,
    friend_id: String,
    is_member: bool,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<(), DomainError> {
    services.xbox_live_service().set_group_membership(
        &owner_profile_id,
        &group_id,
        &friend_id,
        is_member,
    )?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(())
}

#[tauri::command]
pub fn send_xbox_live_message(
    request: SendXboxMessageRequest,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<XboxLiveMessageRecord, DomainError> {
    let msg = services.xbox_live_service().send_message(request)?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(msg)
}

#[tauri::command]
pub fn mark_xbox_live_message_read(
    profile_id: String,
    message_id: String,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<(), DomainError> {
    services
        .xbox_live_service()
        .mark_message_read(&profile_id, &message_id)?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(())
}

#[tauri::command]
pub fn delete_xbox_live_message(
    profile_id: String,
    message_id: String,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<(), DomainError> {
    services
        .xbox_live_service()
        .delete_message(&profile_id, &message_id)?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(())
}

#[tauri::command]
pub fn create_xbox_live_session(
    request: CreateXboxSessionRequest,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<XboxLiveSessionRecord, DomainError> {
    let sess = services.xbox_live_service().create_session(request)?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(sess)
}

#[tauri::command]
pub fn join_xbox_live_session(
    session_id: String,
    profile_id: String,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<XboxLiveSessionRecord, DomainError> {
    let sess = services
        .xbox_live_service()
        .join_session(&session_id, &profile_id)?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(sess)
}

#[tauri::command]
pub fn update_xbox_live_session_status(
    session_id: String,
    status: XboxSessionStatus,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<XboxLiveSessionRecord, DomainError> {
    let sess = services
        .xbox_live_service()
        .update_session_status(&session_id, status)?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(sess)
}

#[tauri::command]
pub fn backup_xbox_live_profile(
    profile_id: String,
    services: State<'_, AppServices>,
) -> Result<XboxLiveProfileBackupReport, DomainError> {
    services.xbox_live_service().backup_profile(&profile_id)
}

#[tauri::command]
pub fn export_xbox_live_profile_json(
    profile_id: String,
    services: State<'_, AppServices>,
) -> Result<String, DomainError> {
    services
        .xbox_live_service()
        .export_profile_json(&profile_id)
}

#[tauri::command]
pub fn import_xbox_live_profile_json(
    raw_json: String,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<XboxLiveProfile, DomainError> {
    let profile = services
        .xbox_live_service()
        .import_profile_json(&raw_json)?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(profile)
}

// ===== Universal Xbox 360 Connected Ecosystem IPC Commands =====

#[tauri::command]
pub fn get_xbox_connected_ecosystem(
    selected_profile_id: Option<String>,
    run_live_probe: Option<bool>,
    services: State<'_, AppServices>,
) -> Result<XboxConnectedEcosystemDto, DomainError> {
    let live = services.live_session_orchestrator().get_active_session();
    services.xbox_connected_service().get_ecosystem_snapshot(
        selected_profile_id.as_deref(),
        Some(&live),
        run_live_probe.unwrap_or(false),
    )
}

#[tauri::command]
pub fn probe_xbox_network_status(
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<XboxNetworkStatusDto, DomainError> {
    let live = services.live_session_orchestrator().get_active_session();
    let status = services
        .xbox_connected_service()
        .probe_network_status(Some(&live))?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(status)
}

#[tauri::command]
pub fn issue_xbox_auth_token(
    profile_id: String,
    device_label: String,
    ttl_days: Option<i64>,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<IssuedXboxAuthTokenDto, DomainError> {
    let issued =
        services
            .xbox_connected_service()
            .issue_auth_token(&profile_id, &device_label, ttl_days)?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(issued)
}

#[tauri::command]
pub fn revoke_xbox_auth_token(
    session_id: String,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<bool, DomainError> {
    let revoked = services
        .xbox_connected_service()
        .revoke_auth_session(&session_id)?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(revoked)
}

#[tauri::command]
pub fn save_xbox_avatar_profile(
    request: SaveXboxAvatarRequest,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<XboxAvatarProfileRecord, DomainError> {
    let avatar = services.xbox_connected_service().save_avatar(request)?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(avatar)
}

#[tauri::command]
pub async fn launch_xbox360_avatar_editor(
    services: State<'_, AppServices>,
) -> Result<ActiveSessionSnapshot, DomainError> {
    services
        .live_session_orchestrator()
        .launch_xbox360_avatar_editor()
        .await
}

#[tauri::command]
pub fn update_xbox_profile_privacy(
    request: SaveXboxPrivacyRequest,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<XboxProfilePrivacyRecord, DomainError> {
    let privacy = services.xbox_connected_service().save_privacy(request)?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(privacy)
}

#[tauri::command]
pub fn toggle_xbox_favorite_title(
    profile_id: String,
    title_id_hex: String,
    game_id: Option<String>,
    title_name: String,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<bool, DomainError> {
    let is_fav = services.xbox_connected_service().toggle_favorite_title(
        &profile_id,
        &title_id_hex,
        game_id.as_deref(),
        &title_name,
    )?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(is_fav)
}

#[tauri::command]
pub fn send_xbox_friend_request(
    sender_profile_id: String,
    recipient_profile_id: String,
    message: String,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<XboxFriendRequestRecord, DomainError> {
    let req = services.xbox_connected_service().send_friend_request(
        &sender_profile_id,
        &recipient_profile_id,
        &message,
    )?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(req)
}

#[tauri::command]
pub fn respond_xbox_friend_request(
    request_id: String,
    actor_profile_id: String,
    action: String,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<XboxFriendRequestRecord, DomainError> {
    let req = services.xbox_connected_service().respond_friend_request(
        &request_id,
        &actor_profile_id,
        &action,
    )?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(req)
}

#[tauri::command]
pub fn compare_xbox_achievements(
    profile_a_id: String,
    profile_b_id: String,
    services: State<'_, AppServices>,
) -> Result<XboxAchievementComparisonDto, DomainError> {
    services
        .xbox_connected_service()
        .compare_achievements(&profile_a_id, &profile_b_id)
}

#[tauri::command]
pub fn register_marketplace_item(
    request: RegisterMarketplaceItemRequest,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<MarketplaceItemRecord, DomainError> {
    let item = services
        .xbox_connected_service()
        .register_marketplace_item(request)?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(item)
}

#[tauri::command]
pub fn acquire_marketplace_item(
    profile_id: String,
    marketplace_item_id: String,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<MarketplaceItemRecord, DomainError> {
    let item = services
        .xbox_connected_service()
        .acquire_marketplace_item(&profile_id, &marketplace_item_id)?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(item)
}

#[tauri::command]
pub async fn start_marketplace_download(
    profile_id: String,
    marketplace_item_id: String,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<XboxDownloadRecord, DomainError> {
    let svc = services.xbox_connected_service().clone();
    let rec =
        tokio::task::spawn_blocking(move || svc.start_download(&profile_id, &marketplace_item_id))
            .await
            .map_err(|e| DomainError::Process(format!("falha na tarefa de download: {e}")))??;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(rec)
}

#[tauri::command]
pub fn pause_marketplace_download(
    download_id: String,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<XboxDownloadRecord, DomainError> {
    let rec = services
        .xbox_connected_service()
        .pause_download(&download_id)?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(rec)
}

#[tauri::command]
pub async fn resume_marketplace_download(
    download_id: String,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<XboxDownloadRecord, DomainError> {
    let svc = services.xbox_connected_service().clone();
    let rec = tokio::task::spawn_blocking(move || svc.resume_download(&download_id))
        .await
        .map_err(|e| DomainError::Process(format!("falha ao retomar download: {e}")))??;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(rec)
}

#[tauri::command]
pub fn cancel_marketplace_download(
    download_id: String,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<XboxDownloadRecord, DomainError> {
    let rec = services
        .xbox_connected_service()
        .cancel_download(&download_id)?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(rec)
}

#[tauri::command]
pub fn install_marketplace_download(
    download_id: String,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<XboxDownloadRecord, DomainError> {
    let rec = services
        .xbox_connected_service()
        .install_download(&download_id)?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(rec)
}

// ===== Phase 5: Universal Xbox Live LAN Network & System Link IPC Commands =====

#[tauri::command]
pub fn get_xbox_lan_overview(
    profile_id: Option<String>,
    services: State<'_, AppServices>,
) -> Result<XboxLanNetworkOverviewDto, DomainError> {
    services
        .xbox_lan_service()
        .get_overview(profile_id.as_deref())
}

#[tauri::command]
pub fn rotate_xbox_lan_pairing_code(
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<LanInstallationIdentity, DomainError> {
    let id = services.xbox_lan_service().rotate_pairing_code()?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(id)
}

#[tauri::command]
pub fn pair_xbox_lan_peer(
    peer_installation_id: Option<String>,
    peer_ip: Option<String>,
    peer_port: Option<u16>,
    pairing_code: String,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<LanPeerRecord, DomainError> {
    let peer = services.xbox_lan_service().pair_with_peer(
        peer_installation_id.as_deref(),
        peer_ip.as_deref(),
        peer_port,
        &pairing_code,
    )?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(peer)
}

#[tauri::command]
pub fn revoke_xbox_lan_peer(
    peer_installation_id: String,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<LanPeerRecord, DomainError> {
    let peer = services
        .xbox_lan_service()
        .revoke_peer(&peer_installation_id)?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(peer)
}

#[tauri::command]
pub fn send_xbox_lan_friend_request(
    local_profile_id: Option<String>,
    peer_installation_id: String,
    message: String,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<LanRemoteFriendRequestRecord, DomainError> {
    let req = services.xbox_lan_service().send_friend_request_to_peer(
        local_profile_id.as_deref(),
        &peer_installation_id,
        &message,
    )?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(req)
}

#[tauri::command]
pub fn respond_xbox_lan_friend_request(
    request_id: String,
    action: String,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<LanRemoteFriendRequestRecord, DomainError> {
    let req = services
        .xbox_lan_service()
        .respond_remote_friend_request(&request_id, &action)?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(req)
}

#[tauri::command]
pub fn send_xbox_lan_message(
    local_profile_id: Option<String>,
    peer_installation_id: String,
    subject: String,
    body: String,
    message_type: Option<String>,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<LanRemoteMessageRecord, DomainError> {
    let msg = services.xbox_lan_service().send_message_to_peer(
        local_profile_id.as_deref(),
        &peer_installation_id,
        &subject,
        &body,
        message_type.as_deref().unwrap_or("text"),
    )?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(msg)
}

#[tauri::command]
pub fn create_xbox_lan_session(
    local_profile_id: Option<String>,
    title_id_hex: Option<String>,
    game_title: String,
    session_mode: Option<String>,
    max_players: Option<i64>,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<LanSessionRecord, DomainError> {
    let sess = services.xbox_lan_service().create_lan_session(
        local_profile_id.as_deref(),
        title_id_hex.as_deref(),
        &game_title,
        session_mode.as_deref().unwrap_or("system_link_lan"),
        max_players.unwrap_or(8),
        "",
        "",
        "",
    )?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(sess)
}

#[tauri::command]
pub fn join_xbox_lan_session(
    local_profile_id: Option<String>,
    session_id: String,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<LanSessionRecord, DomainError> {
    let sess = services
        .xbox_lan_service()
        .join_lan_session(local_profile_id.as_deref(), &session_id)?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(sess)
}

#[tauri::command]
pub fn leave_xbox_lan_session(
    local_profile_id: Option<String>,
    session_id: String,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<LanSessionRecord, DomainError> {
    let sess = services
        .xbox_lan_service()
        .leave_lan_session(local_profile_id.as_deref(), &session_id)?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(sess)
}

#[tauri::command]
pub fn invite_xbox_lan_peer_to_session(
    local_profile_id: Option<String>,
    session_id: String,
    peer_installation_id: String,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<LanSessionInviteRecord, DomainError> {
    let inv = services.xbox_lan_service().invite_peer_to_session(
        local_profile_id.as_deref(),
        &session_id,
        &peer_installation_id,
    )?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(inv)
}

#[tauri::command]
pub fn respond_xbox_lan_session_invite(
    invite_id: String,
    action: String,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<LanSessionInviteRecord, DomainError> {
    let inv = services
        .xbox_lan_service()
        .respond_session_invite(&invite_id, &action)?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(inv)
}

#[tauri::command]
pub fn reconcile_xbox_lan_peers(
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<usize, DomainError> {
    let synced = services.xbox_lan_service().reconcile_all_paired_peers()?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(synced)
}

// ===== Universal Live Cross-PC / Internet Network Config & Diagnostics IPC =====

fn probe_bound_local_relay_port(local_api_port: u16) -> Option<Option<u16>> {
    let addr = SocketAddr::from(([127, 0, 0, 1], local_api_port));
    let timeout = Duration::from_millis(350);
    let mut stream = TcpStream::connect_timeout(&addr, timeout).ok()?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    let req = format!(
        "GET /api/v1/console/status HTTP/1.1\r\nHost: 127.0.0.1:{local_api_port}\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(req.as_bytes()).ok()?;

    let mut raw = Vec::new();
    let _ = stream.take(65_536).read_to_end(&mut raw);
    let header_end = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
    let body = &raw[header_end + 4..];
    let parsed: serde_json::Value = serde_json::from_slice(body).ok()?;
    let relay = parsed.get("udpRelay")?;
    let running = relay.get("running").and_then(serde_json::Value::as_bool)?;
    if !running {
        return Some(None);
    }
    let port = relay
        .get("port")
        .and_then(serde_json::Value::as_u64)
        .and_then(|p| u16::try_from(p).ok())
        .filter(|&p| p > 0);
    Some(port)
}

fn resolve_active_local_relay_port(local_api_port: Option<u16>) -> Option<u16> {
    let api_port = local_api_port?;
    if let Some(detected) = probe_bound_local_relay_port(api_port) {
        return detected;
    }
    std::env::var("UCH_RELAY_PORT")
        .ok()
        .and_then(|v| v.trim().parse::<u16>().ok())
        .filter(|&p| p > 0)
        .or(Some(DEFAULT_UDP_RELAY_PORT))
}

#[tauri::command]
pub fn get_universal_live_network_config(
    services: State<'_, AppServices>,
) -> Result<UniversalLiveNetworkConfig, DomainError> {
    Ok(load_universal_live_network_config(services.repos.db()))
}

#[tauri::command]
pub fn update_universal_live_network_config(
    config: UniversalLiveNetworkConfig,
    app_handle: AppHandle,
    services: State<'_, AppServices>,
) -> Result<UniversalLiveNetworkConfig, DomainError> {
    let saved = save_universal_live_network_config(services.repos.db(), &config)?;
    let _ = app_handle.emit("xbox-live:updated", true);
    Ok(saved)
}

#[tauri::command]
pub async fn run_universal_live_network_diagnostics(
    services: State<'_, AppServices>,
) -> Result<NetworkDiagnosticReport, DomainError> {
    let db = services.repos.db().clone();
    let api_port = services.xbox_connected_service().local_api_port();
    tokio::task::spawn_blocking(move || {
        let relay_port = resolve_active_local_relay_port(api_port);
        run_network_diagnostics(&db, relay_port, None)
    })
    .await
    .map_err(|e| DomainError::Process(format!("falha ao executar diagnostico de rede: {e}")))
}

#[tauri::command]
pub async fn run_universal_live_network_field_test(
    services: State<'_, AppServices>,
) -> Result<FieldTestReport, DomainError> {
    let db = services.repos.db().clone();
    let api_port = services.xbox_connected_service().local_api_port();
    tokio::task::spawn_blocking(move || {
        let relay_port = resolve_active_local_relay_port(api_port);
        run_network_field_test(&db, relay_port, None)
    })
    .await
    .map_err(|e| DomainError::Process(format!("falha ao executar field test de rede: {e}")))
}

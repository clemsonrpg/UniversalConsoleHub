pub mod adapters;
pub mod application;
pub mod domain;
pub mod infrastructure;
pub mod ipc;

use std::sync::Arc;

use tauri::{Emitter, Manager};
use tracing::{info, warn};

use crate::adapters::registry::AdapterRegistry;
use crate::application::live_session_orchestrator::TauriSessionEventSink;
use crate::application::services::AppServices;
use crate::domain::console_profile::SyncTrigger;
use crate::infrastructure::db::manager::DatabaseManager;
use crate::infrastructure::system::logging::init_logging;
use crate::infrastructure::system::window_manager::TauriWindowManager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    init_logging();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let app_data_dir = std::env::var("UCH_DATA_DIR")
                .ok()
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
                .map(std::path::PathBuf::from)
                .map(Ok)
                .unwrap_or_else(|| {
                    app.path().app_local_data_dir().map_err(|e| {
                        std::io::Error::other(format!("app_local_data_dir failed: {e}"))
                    })
                })?;
            let db_path = app_data_dir.join("universal_console_hub.db");
            let backup_dir = app_data_dir.join("backups");
            let cover_cache_dir = app_data_dir.join("cache").join("covers");

            let db = DatabaseManager::open(&db_path)
                .map_err(|e| std::io::Error::other(format!("sqlite init failed: {e}")))?;
            let services = AppServices::with_dirs(
                db,
                AdapterRegistry::with_default_adapters(),
                backup_dir,
                cover_cache_dir,
            );
            services.live_session_orchestrator().attach_runtime_hooks(
                Arc::new(TauriWindowManager::new(app.handle().clone())),
                Arc::new(TauriSessionEventSink::new(app.handle().clone())),
            );
            services
                .gamepad_monitor()
                .start_with_tauri(app.handle().clone());

            match services.session_service().reconcile_orphaned_sessions() {
                Ok(report) if report.recovered_count > 0 => {
                    info!(
                        recovered = report.recovered_count,
                        seconds = report.total_recovered_seconds,
                        "reconciled orphaned game sessions on startup using last_heartbeat_at"
                    );
                }
                Ok(_) => {}
                Err(err) => {
                    warn!(error = %err, "failed to reconcile orphaned sessions on startup");
                }
            }

            // Refresh configured console profiles (Gamertag, STFS Gamerpics, firmware versions)
            // in a background thread on startup without delaying initial UI paint.
            let sync_svc = services.console_profile_sync_service().clone();
            let xbox_live_svc = services.xbox_live_service().clone();
            let configured_slugs: Vec<String> = services
                .repos
                .list_emulators()
                .unwrap_or_default()
                .into_iter()
                .filter(|e| e.executable_path.is_some())
                .map(|e| e.console_slug)
                .collect();
            let startup_handle = app.handle().clone();
            if !configured_slugs.is_empty() {
                std::thread::spawn(move || {
                    for slug in configured_slugs {
                        if let Ok(report) =
                            sync_svc.sync_console_profile(&slug, SyncTrigger::EmulatorConfigured)
                        {
                            let _ = startup_handle.emit("profile:synced", &report);
                        }
                        if slug == "xbox360" && xbox_live_svc.sync_from_xenia().is_ok() {
                            let _ = startup_handle.emit("xbox-live:updated", true);
                        }
                    }
                });
            }

            app.manage(services);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            // Phase 1 commands (18 — all preserved)
            ipc::commands::ping_hub,
            ipc::commands::get_hub_bootstrap,
            ipc::commands::list_consoles,
            ipc::commands::get_console_details,
            ipc::commands::list_emulators,
            ipc::commands::configure_emulator_path,
            ipc::commands::inspect_rpcs3,
            ipc::commands::register_firmware_file,
            ipc::commands::get_active_profile,
            ipc::commands::update_active_profile,
            ipc::commands::list_games,
            ipc::commands::register_game,
            ipc::commands::toggle_game_favorite,
            ipc::commands::list_achievement_providers,
            ipc::commands::list_trophies,
            ipc::commands::get_app_settings,
            ipc::commands::update_app_setting,
            ipc::commands::create_database_backup,
            // Phase 2 commands (13 — total 31)
            ipc::commands::get_console_environment,
            ipc::commands::add_console_scan_path,
            ipc::commands::remove_console_scan_path,
            ipc::commands::scan_console_library,
            ipc::commands::update_console_setting,
            ipc::commands::get_game_details,
            ipc::commands::update_game_metadata,
            ipc::commands::set_game_cover,
            ipc::commands::get_statistics_overview,
            ipc::commands::list_activity_history,
            ipc::commands::list_database_backups,
            ipc::commands::inspect_database_backup,
            ipc::commands::restore_database_backup,
            // Phase 3 commands (7 — total 38)
            ipc::commands::get_console_profile,
            ipc::commands::sync_console_profile,
            ipc::commands::launch_console_system,
            ipc::commands::launch_game,
            ipc::commands::get_active_session,
            ipc::commands::stop_active_session,
            ipc::commands::record_runtime_verification,
            // Phase 4 commands (3 — total 41)
            ipc::commands::sync_console_trophies,
            ipc::commands::get_trophy_center_overview,
            ipc::commands::list_game_trophies,
            // Theme Packages, Windows Gamepad & Phase 5 Multi-Emulator commands (6 — total 47)
            ipc::commands::list_installed_themes,
            ipc::commands::import_theme_package,
            ipc::commands::remove_installed_theme,
            ipc::commands::list_connected_gamepads,
            ipc::commands::focus_active_session_window,
            ipc::commands::inspect_emulator,
            ipc::commands::get_xbox360_dashboard_diagnostics,
            ipc::commands::apply_xenia_dashboard_config,
            ipc::commands::toggle_session_guide_overlay,
            ipc::commands::switch_session_to_game,
            ipc::commands::switch_session_to_system,
            // Universal Xbox Live commands
            ipc::commands::get_xbox_live_overview,
            ipc::commands::sync_xbox_live_from_xenia,
            ipc::commands::create_xbox_live_profile,
            ipc::commands::update_xbox_live_profile,
            ipc::commands::set_xbox_live_profile_gamerpic,
            ipc::commands::set_active_xbox_live_profile,
            ipc::commands::set_primary_xbox_live_profile,
            ipc::commands::delete_xbox_live_profile,
            ipc::commands::set_xbox_live_subscription_state,
            ipc::commands::set_xbox_live_presence_state,
            ipc::commands::record_manual_xbox_achievement,
            ipc::commands::add_xbox_live_friend,
            ipc::commands::remove_xbox_live_friend,
            ipc::commands::create_xbox_live_group,
            ipc::commands::delete_xbox_live_group,
            ipc::commands::set_xbox_live_group_membership,
            ipc::commands::send_xbox_live_message,
            ipc::commands::mark_xbox_live_message_read,
            ipc::commands::delete_xbox_live_message,
            ipc::commands::create_xbox_live_session,
            ipc::commands::join_xbox_live_session,
            ipc::commands::update_xbox_live_session_status,
            ipc::commands::backup_xbox_live_profile,
            ipc::commands::export_xbox_live_profile_json,
            ipc::commands::import_xbox_live_profile_json,
            // Universal Xbox 360 Connected Ecosystem commands
            ipc::commands::get_xbox_connected_ecosystem,
            ipc::commands::probe_xbox_network_status,
            ipc::commands::issue_xbox_auth_token,
            ipc::commands::revoke_xbox_auth_token,
            ipc::commands::save_xbox_avatar_profile,
            ipc::commands::launch_xbox360_avatar_editor,
            ipc::commands::update_xbox_profile_privacy,
            ipc::commands::toggle_xbox_favorite_title,
            ipc::commands::send_xbox_friend_request,
            ipc::commands::respond_xbox_friend_request,
            ipc::commands::compare_xbox_achievements,
            ipc::commands::register_marketplace_item,
            ipc::commands::acquire_marketplace_item,
            ipc::commands::start_marketplace_download,
            ipc::commands::pause_marketplace_download,
            ipc::commands::resume_marketplace_download,
            ipc::commands::cancel_marketplace_download,
            ipc::commands::install_marketplace_download,
            // Phase 5: Universal Xbox Live LAN Network & System Link commands
            ipc::commands::get_xbox_lan_overview,
            ipc::commands::rotate_xbox_lan_pairing_code,
            ipc::commands::pair_xbox_lan_peer,
            ipc::commands::revoke_xbox_lan_peer,
            ipc::commands::send_xbox_lan_friend_request,
            ipc::commands::respond_xbox_lan_friend_request,
            ipc::commands::send_xbox_lan_message,
            ipc::commands::create_xbox_lan_session,
            ipc::commands::join_xbox_lan_session,
            ipc::commands::leave_xbox_lan_session,
            ipc::commands::invite_xbox_lan_peer_to_session,
            ipc::commands::respond_xbox_lan_session_invite,
            ipc::commands::reconcile_xbox_lan_peers,
            // Universal Live Cross-PC / Internet Network Config & Diagnostics
            ipc::commands::get_universal_live_network_config,
            ipc::commands::update_universal_live_network_config,
            ipc::commands::run_universal_live_network_diagnostics,
            ipc::commands::run_universal_live_network_field_test,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Universal Console Hub");
}

#[cfg(test)]
mod tests {
    use crate::ipc::commands::ping_hub;

    #[test]
    fn ping_hub_returns_phase_one_health() {
        let health = ping_hub();
        assert_eq!(health.app_name, "Universal Console Hub");
        assert_eq!(health.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(health.phase, 1);
    }
}

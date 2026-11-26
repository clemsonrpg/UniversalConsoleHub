use std::fs;

use tempfile::TempDir;
use universal_console_hub_lib::adapters::registry::AdapterRegistry;
use universal_console_hub_lib::adapters::xenia_canary::XeniaCanaryAdapter;
use universal_console_hub_lib::domain::console::{
    CapabilityState, FeatureAvailability, FeatureKey, VerificationLevel,
};
use universal_console_hub_lib::domain::emulator::EmulatorAdapter;
use universal_console_hub_lib::domain::error::DomainError;
use universal_console_hub_lib::infrastructure::db::manager::DatabaseManager;
use universal_console_hub_lib::infrastructure::db::repositories::SqliteRepositories;

#[test]
fn default_registry_exposes_xenia_canary_with_honest_direct_game_and_partial_dashboard_capabilities(
) {
    let registry = AdapterRegistry::with_default_adapters();
    assert!(registry.get("rpcs3").is_some());
    let adapter = registry
        .get("xenia-canary")
        .expect("xenia-canary adapter registered");

    assert_eq!(adapter.slug(), "xenia-canary");
    assert_eq!(adapter.display_name(), "Xenia Canary");
    assert_eq!(adapter.console_slug(), "xbox360");
    assert_eq!(
        adapter.system_boot_display_title(),
        "Dashboard Parcial Xbox 360 (dash.xex)"
    );
    assert_eq!(
        registry
            .get("rpcs3")
            .expect("rpcs3")
            .system_boot_display_title(),
        "Sistema Original do Console (XMB)"
    );

    let caps = adapter.capabilities();
    assert!(caps.has_state(CapabilityState::DirectGameOnly));
    assert!(caps.has_state(CapabilityState::PartialDashboard));
    assert!(!caps.has_state(CapabilityState::FullSystemBoot));
    assert!(!caps.has_state(CapabilityState::OriginalDashboard));
    assert!(!caps.is_runtime_confirmed(FeatureKey::OriginalDashboard));
    assert_eq!(
        caps.feature(FeatureKey::DirectGameBoot)
            .expect("direct game boot feature")
            .availability,
        FeatureAvailability::Available
    );
    assert_eq!(
        caps.feature(FeatureKey::OriginalDashboard)
            .expect("partial dashboard feature")
            .verification,
        VerificationLevel::DocumentedUpstream
    );
}

#[test]
fn detects_portable_mode_toml_content_root_and_xenia_log_version_without_mutating_config() {
    let tmp = TempDir::new().expect("tempdir");
    let xenia_dir = tmp
        .path()
        .join("Área de Trabalho")
        .join("Xenia Canary Portable");
    let custom_content = xenia_dir.join("meu_conteudo_360");
    fs::create_dir_all(&custom_content).expect("mkdir custom content");

    let exe_path = xenia_dir.join("xenia_canary.exe");
    fs::write(&exe_path, b"synthetic-xenia-exe").expect("exe");
    fs::write(xenia_dir.join("portable.txt"), b"").expect("portable");
    fs::write(
        xenia_dir.join("xenia.log"),
        "i> F8000001 Build: canary_experimental@9f812a34 on Nov 20 2026\ni> GPU: D3D12\n",
    )
    .expect("log");

    let config_path = xenia_dir.join("xenia-canary.config.toml");
    let config_body = format!(
        "[Storage]\ncontent_root = \"{}\"\n[Profiles]\nlogged_profile_slot_0_xuid = \"E000000012345678\"\n",
        custom_content.to_string_lossy().replace('\\', "\\\\")
    );
    fs::write(&config_path, &config_body).expect("config");
    let original_config_bytes = fs::read(&config_path).expect("read config");

    let registry = AdapterRegistry::with_default_adapters();
    let adapter = registry.get("xenia-canary").expect("xenia-canary");
    let install = adapter
        .detect_installation(Some(&exe_path))
        .expect("detect installation");
    assert!(install.is_valid);
    assert!(install.issues.is_empty());
    assert_eq!(
        install.detected_version.as_deref(),
        Some("canary_experimental@9f812a34 on Nov 20 2026")
    );

    let layout = XeniaCanaryAdapter::resolve_storage_layout(&install.root_dir);
    assert!(layout.portable_mode);
    assert_eq!(layout.storage_root, install.root_dir);
    assert_eq!(layout.config_path, Some(config_path.clone()));
    assert_eq!(layout.content_dir, custom_content);

    // Non-destructive guarantee: user's TOML config MUST remain byte-identical
    assert_eq!(
        fs::read(&config_path).expect("re-read config"),
        original_config_bytes
    );
}

#[test]
fn builds_safe_direct_game_boot_commands_with_and_without_fullscreen_on_unicode_paths() {
    let tmp = TempDir::new().expect("tempdir");
    let xenia_dir = tmp.path().join("Emuladores").join("Xenia Canary");
    let game_dir = tmp
        .path()
        .join("Jogos Xbox 360")
        .join("Forza Horizon — Edição");
    fs::create_dir_all(&xenia_dir).expect("mkdir xenia");
    fs::create_dir_all(&game_dir).expect("mkdir game");

    let exe_path = xenia_dir.join("xenia_canary.exe");
    let game_path = game_dir.join("default.xex");
    fs::write(&exe_path, b"synthetic-exe").expect("exe");
    fs::write(&game_path, b"XEX2\x00\x00\x00\x00synthetic").expect("xex");

    let adapter = XeniaCanaryAdapter::new();
    let install = adapter
        .detect_installation(Some(&exe_path))
        .expect("install");

    let cmd_fs = adapter
        .build_game_boot_command_with_options(&install, &game_path, true)
        .expect("fullscreen command");
    assert_eq!(cmd_fs.executable, install.executable_path);
    assert_eq!(cmd_fs.working_dir, Some(install.root_dir.clone()));
    assert_eq!(cmd_fs.args.len(), 2);
    assert!(cmd_fs.args[0].contains("Forza Horizon — Edição"));
    assert_eq!(cmd_fs.args[1], "--fullscreen=true");

    let cmd_win = adapter
        .build_game_boot_command_with_options(&install, &game_path, false)
        .expect("windowed command");
    assert_eq!(cmd_win.args.len(), 1);
    assert!(cmd_win.args[0].ends_with("default.xex"));
}

#[test]
fn validates_optional_dash_xex_header_and_blocks_partial_dashboard_when_absent_or_invalid() {
    let tmp = TempDir::new().expect("tempdir");
    let xenia_dir = tmp.path().join("Área de Trabalho").join("Xenia");
    fs::create_dir_all(&xenia_dir).expect("mkdir");
    let exe_path = xenia_dir.join("xenia_canary.exe");
    fs::write(&exe_path, b"synthetic-exe").expect("exe");

    let adapter = XeniaCanaryAdapter::new();
    let install = adapter
        .detect_installation(Some(&exe_path))
        .expect("install");

    // Without dash.xex: partial dashboard blocked cleanly, direct game boot still available
    let boot_err = adapter.build_system_boot_command_with_options(&install, None, true);
    assert!(matches!(boot_err, Err(DomainError::FirmwareMissing(_))));

    let empty_readiness = adapter.evaluate_boot_readiness(&install, None);
    assert!(!empty_readiness.firmware_package_validated);
    assert!(!empty_readiness.system_files_present);
    assert!(!empty_readiness.command_buildable);
    assert!(!empty_readiness.xmb_runtime_confirmed);

    // Invalid non-XEX2 file
    let bad_dash = tmp.path().join("bad_dash.xex");
    fs::write(&bad_dash, b"NOT_AN_XEX2_HEADER").expect("write bad");
    let bad_report = adapter
        .validate_firmware_package(&bad_dash)
        .expect("returns honest invalid report");
    assert!(!bad_report.header_valid);
    assert_eq!(bad_report.validation_status, "unrecognized_xex2_header");

    // Synthetic XEX2 header only (zero proprietary firmware)
    let synthetic_dash = tmp.path().join("Dashboard").join("dash.xex");
    fs::create_dir_all(synthetic_dash.parent().unwrap()).expect("mkdir dash");
    fs::write(
        &synthetic_dash,
        b"XEX2\x00\x00\x00\x01synthetic-test-payload",
    )
    .expect("write dash");

    let ok_report = adapter
        .validate_firmware_package(&synthetic_dash)
        .expect("validate synthetic XEX2");
    assert!(ok_report.header_valid);
    assert_eq!(ok_report.sha256.len(), 64);
    assert_eq!(
        ok_report.validation_status,
        "xex2_header_and_hash_validated"
    );

    let readiness = adapter.evaluate_boot_readiness(&install, Some(&ok_report));
    assert!(readiness.firmware_package_validated);
    assert!(readiness.system_files_present);
    assert!(readiness.command_buildable);
    assert!(!readiness.xmb_runtime_confirmed);

    let cmd = adapter
        .build_system_boot_command_with_options(&install, Some(&synthetic_dash), true)
        .expect("build partial dashboard command");
    assert_eq!(cmd.args.len(), 2);
    assert!(cmd.args[0].ends_with("dash.xex"));
    assert_eq!(cmd.args[1], "--fullscreen=true");
}

#[test]
fn seed_defaults_idempotently_upgrades_xbox360_to_phase_5_live_preserving_v4_schema() {
    let tmp = TempDir::new().expect("tempdir");
    let db_path = tmp.path().join("phase5_seed.db");
    let db = DatabaseManager::open(&db_path).expect("open db");

    db.with_connection(|conn| {
        let ver: i64 = conn
            .query_row("PRAGMA user_version;", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ver, 4, "SQLite schema must remain at v4 (25 STRICT tables)");
        Ok(())
    })
    .unwrap();

    let repos = SqliteRepositories::new(db);
    let xbox360 = repos.get_console_by_slug("xbox360").expect("xbox360");
    assert_eq!(xbox360.phase_status, "phase_5_live");
    let emu = repos
        .list_emulators()
        .expect("emulators")
        .into_iter()
        .find(|e| e.slug == "xenia-canary")
        .expect("xenia-canary");
    assert_eq!(emu.integration_phase, "phase_5_live");
    assert_eq!(
        emu.capabilities
            .feature(FeatureKey::DirectGameBoot)
            .expect("direct boot")
            .availability,
        FeatureAvailability::Available
    );
}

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

#[test]
fn resolves_os_documents_xenia_dir_and_syncs_validated_dash_xex_version() {
    let docs_xenia = XeniaCanaryAdapter::default_documents_xenia_dir()
        .expect("Windows/OS Documents Xenia dir must resolve");
    assert_eq!(
        docs_xenia.file_name().and_then(|s| s.to_str()),
        Some("Xenia")
    );
    assert!(
        docs_xenia.parent().is_some_and(|p| p.is_dir()),
        "parent Documents dir should exist on host: {:?}",
        docs_xenia
    );

    let tmp = TempDir::new().expect("tempdir");
    let db = DatabaseManager::open(&tmp.path().join("dash_ver.db")).expect("open db");
    let services = universal_console_hub_lib::application::services::AppServices::with_dirs(
        db,
        AdapterRegistry::with_default_adapters(),
        tmp.path().join("backups"),
        tmp.path().join("covers"),
    );

    let xenia_dir = tmp.path().join("XENIA");
    let dash_dir = xenia_dir.join("dash");
    fs::create_dir_all(&dash_dir).unwrap();
    let exe_path = xenia_dir.join("xenia_canary.exe");
    fs::write(&exe_path, b"synthetic-xenia").unwrap();

    // Synthetic XEX2 header carrying ExecutionId version 2.0.1888.0 + TitleID FFFE07D1
    let mut dash_bytes = vec![0u8; 64];
    dash_bytes[0..4].copy_from_slice(b"XEX2");
    dash_bytes[20..24].copy_from_slice(&1u32.to_be_bytes());
    dash_bytes[24..28].copy_from_slice(&0x0004_0006u32.to_be_bytes());
    dash_bytes[28..32].copy_from_slice(&40u32.to_be_bytes());
    dash_bytes[44..48].copy_from_slice(&0x2007_6000u32.to_be_bytes());
    dash_bytes[52..56].copy_from_slice(&0xFFFE_07D1u32.to_be_bytes());
    let dash_path = dash_dir.join("dash.xex");
    fs::write(&dash_path, &dash_bytes).unwrap();

    services
        .configure_emulator_path("xenia-canary", &exe_path.to_string_lossy())
        .expect("configure xenia");
    services
        .register_firmware_file("xbox360", "xenia-canary", &dash_path.to_string_lossy())
        .expect("register dash.xex");

    let overview = services
        .console_profile_sync_service()
        .get_console_profile_overview("xbox360")
        .expect("overview");
    assert_eq!(
        overview.firmware_version.value.as_deref(),
        Some("dash.xex v2.0.1888.0 (PARTIAL_DASHBOARD)")
    );
}

#[test]
fn xenia_edge_detection_diagnostics_crash_parsing_and_backup_first_config_preset() {
    use universal_console_hub_lib::adapters::xenia_canary::classify_xbox360_dashboard_generation;

    assert_eq!(classify_xbox360_dashboard_generation(1888), "Blades");
    assert_eq!(classify_xbox360_dashboard_generation(9199), "NXE");
    assert_eq!(classify_xbox360_dashboard_generation(12611), "Kinect");
    assert_eq!(classify_xbox360_dashboard_generation(17559), "Metro");

    let tmp = TempDir::new().expect("tempdir");
    let xenia_dir = tmp.path().join("XeniaEdge");
    let dash_dir = xenia_dir.join("dash");
    fs::create_dir_all(&dash_dir).unwrap();
    let exe_path = xenia_dir.join("xenia_edge.exe");
    fs::write(&exe_path, b"synthetic-xenia-edge").unwrap();
    fs::write(xenia_dir.join("portable.txt"), b"").unwrap();

    // Synthetic XEX2 header carrying ExecutionId version 2.0.1888.0 + TitleID FFFE07D1
    let mut dash_bytes = vec![0u8; 64];
    dash_bytes[0..4].copy_from_slice(b"XEX2");
    dash_bytes[20..24].copy_from_slice(&1u32.to_be_bytes());
    dash_bytes[24..28].copy_from_slice(&0x0004_0006u32.to_be_bytes());
    dash_bytes[28..32].copy_from_slice(&40u32.to_be_bytes());
    dash_bytes[44..48].copy_from_slice(&0x2007_6000u32.to_be_bytes());
    dash_bytes[52..56].copy_from_slice(&0xFFFE_07D1u32.to_be_bytes());
    let dash_path = dash_dir.join("dash.xex");
    fs::write(&dash_path, &dash_bytes).unwrap();
    fs::write(dash_dir.join("shrdres.xzp"), b"xzp").unwrap();

    let orig_toml = "\
# Xenia Edge config comment preserved\n\
[General]\n\
mount_cache = false\n\
[HID]\n\
guide_button = false\n\
[Kernel]\n\
kernel_build_version = 17559\n\
[Memory]\n\
protect_zero = true\n\
[XConfig]\n\
allow_avatar_initialization = false\n";
    let cfg_path = xenia_dir.join("xenia-edge.config.toml");
    fs::write(&cfg_path, orig_toml).unwrap();

    fs::write(
        xenia_dir.join("xenia-edge.log"),
        "i> Build: edge_main@deadbeef\n\
         i> User clemson rpg (XUID: E03000007A951A6C) doesn't have profile GPD!\n\
         w> File not found: \\Device\\Harddisk0\\Partition1\\xam.xex\n\
         !> ==== CRASH DUMP ====\n\
         !> Access violation (read) at 0x0000000100000008\n\
         i> Game requested exit to dashboard.\n",
    )
    .unwrap();

    let adapter = XeniaCanaryAdapter::new();
    let inst = adapter
        .detect_installation(Some(&exe_path))
        .expect("detect xenia_edge");
    assert!(inst.is_valid);

    let log_info = XeniaCanaryAdapter::inspect_xenia_log_analysis(&xenia_dir);
    assert_eq!(
        log_info
            .detected_gamertags
            .get("E03000007A951A6C")
            .map(String::as_str),
        Some("clemson rpg")
    );
    assert_eq!(
        log_info.last_exit_intent.as_deref(),
        Some("exit_to_dashboard")
    );
    assert!(log_info
        .last_crash_summary
        .as_deref()
        .is_some_and(|s| s.contains("Access violation")));

    let diag = XeniaCanaryAdapter::inspect_dashboard_diagnostics(&inst, Some(&dash_path));
    assert_eq!(diag.emulator_build_variant, "Xenia Edge");
    assert_eq!(diag.dash_build_number, Some(1888));
    assert_eq!(diag.dash_generation.as_deref(), Some("Blades"));
    assert!(!diag.has_xam_module);
    assert_eq!(diag.found_xzp_files, vec!["shrdres.xzp".to_string()]);
    assert_eq!(diag.config_kernel_build_version, Some(17559));
    assert_eq!(diag.config_protect_zero, Some(true));
    assert_eq!(diag.config_guide_button, Some(false));
    assert!(diag.last_crash_summary.is_some());
    assert!(!diag.warnings.is_empty());
    assert!(!diag.recommended_config_changes.is_empty());

    // Backup-first explicit preset apply
    let report =
        XeniaCanaryAdapter::apply_dashboard_config_preset(&cfg_path, Some(1888), true, true)
            .expect("apply dashboard preset");
    assert!(std::path::Path::new(&report.backup_path).is_file());
    let backup_contents = fs::read_to_string(&report.backup_path).unwrap();
    assert_eq!(
        backup_contents, orig_toml,
        "backup MUST be byte-identical to original .toml"
    );

    let updated = fs::read_to_string(&cfg_path).unwrap();
    assert!(updated.contains("# Xenia Edge config comment preserved"));
    assert_eq!(
        XeniaCanaryAdapter::parse_toml_u32_key(&updated, "kernel_build_version"),
        Some(1888)
    );
    assert_eq!(
        XeniaCanaryAdapter::parse_toml_bool_key(&updated, "protect_zero"),
        Some(false)
    );
    assert_eq!(
        XeniaCanaryAdapter::parse_toml_bool_key(&updated, "guide_button"),
        Some(true)
    );
    assert_eq!(
        XeniaCanaryAdapter::parse_toml_bool_key(&updated, "mount_cache"),
        Some(true)
    );
    assert_eq!(
        XeniaCanaryAdapter::parse_toml_bool_key(&updated, "allow_avatar_initialization"),
        Some(true)
    );

    // Xenia Edge with installed system/flash/{dash.xex,xam.xex,hud.xex,bootanim.xex,xenonjklatin.xtt}
    let edge_flash = xenia_dir.join("system").join("flash");
    let edge_sysext = xenia_dir.join("system").join("sysext").join("20449700");
    fs::create_dir_all(&edge_flash).unwrap();
    fs::create_dir_all(&edge_sysext).unwrap();
    // Synthetic XEX2 header carrying ExecutionId version 2.0.17559.0 -> (2<<28)|(17559<<8) = 0x2044_9700
    let mut metro_bytes = vec![0u8; 64];
    metro_bytes[0..4].copy_from_slice(b"XEX2");
    metro_bytes[20..24].copy_from_slice(&1u32.to_be_bytes());
    metro_bytes[24..28].copy_from_slice(&0x0004_0006u32.to_be_bytes());
    metro_bytes[28..32].copy_from_slice(&40u32.to_be_bytes());
    metro_bytes[44..48].copy_from_slice(&0x2044_9700u32.to_be_bytes());
    metro_bytes[52..56].copy_from_slice(&0xFFFE_07D1u32.to_be_bytes());
    let edge_dash = edge_flash.join("dash.xex");
    fs::write(&edge_dash, &metro_bytes).unwrap();
    fs::write(edge_flash.join("xam.xex"), b"XEX2").unwrap();
    fs::write(edge_flash.join("hud.xex"), b"XEX2").unwrap();
    fs::write(edge_flash.join("bootanim.xex"), b"XEX2").unwrap();
    fs::write(edge_flash.join("xenonjklatin.xtt"), b"xttf").unwrap();
    fs::write(edge_sysext.join("L.xam.xex.shrdres.xzp"), b"xzp").unwrap();

    let boot_cmd = adapter
        .build_system_boot_command(&inst)
        .expect("build Xenia Edge system/flash boot cmd");
    assert_eq!(boot_cmd.args[0], edge_dash.to_string_lossy().to_string());
    assert!(boot_cmd.args.contains(&"--fullscreen=true".to_string()));
    assert!(boot_cmd.args.contains(&"--boot_animation=true".to_string()));

    let edge_diag = XeniaCanaryAdapter::inspect_dashboard_diagnostics(&inst, None);
    assert_eq!(edge_diag.dash_build_number, Some(17559));
    assert_eq!(edge_diag.dash_generation.as_deref(), Some("Metro"));
    assert!(edge_diag.has_xam_module);
    assert!(edge_diag.has_hud_module);
    assert!(edge_diag.missing_recommended_files.is_empty());
}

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

#[test]
fn detects_xenia_guide_lle_systems_folder_auto_cold_boot_and_virtual_hdd_profiles() {
    let tmp = TempDir::new().expect("tempdir");
    let root = tmp.path().join("XENIA_GUIDE_HUD");
    let sys_17559 = root.join("systems").join("17559");
    let fonts_dir = root.join("support").join("fonts");
    let hdd_profile_dir = root
        .join("hdd")
        .join("Partition1")
        .join("Content")
        .join("E030000077AD8650")
        .join("FFFE07D1")
        .join("00010000");
    let stfs_dir = hdd_profile_dir.join("E030000077AD8650.stfs");
    for d in [&sys_17559, &fonts_dir, &stfs_dir] {
        fs::create_dir_all(d).unwrap();
    }

    let exe_path = root.join("xenia_canary.exe");
    fs::write(&exe_path, b"synthetic-guide-lle").unwrap();
    fs::write(root.join("portable.txt"), b"").unwrap();
    fs::write(
        root.join("xenia-canary.config.toml"),
        "[Guide]\n\
         guide_system_updates_folder = true\n\
         guide_cold_boot = true\n\
         [HID]\n\
         guide_button = true\n\
         [Kernel]\n\
         kernel_boot_via_xam = true\n\
         kernel_xinputd = true\n\
         [Memory]\n\
         protect_zero = true\n\
         [Storage]\n\
         mount_cache = true\n",
    )
    .unwrap();
    fs::write(
        root.join("xenia.log"),
        "i> 00000001 Build: canary_experimental@9090088 on Sep 16 2026\n\
         i> 00000002 Loaded clemson rpg (GUID: E030000077AD8650) to slot 0\n",
    )
    .unwrap();

    // Synthetic XEX2 header carrying ExecutionId version 2.0.17559.0
    let mut metro_bytes = vec![0u8; 64];
    metro_bytes[0..4].copy_from_slice(b"XEX2");
    metro_bytes[20..24].copy_from_slice(&1u32.to_be_bytes());
    metro_bytes[24..28].copy_from_slice(&0x0004_0006u32.to_be_bytes());
    metro_bytes[28..32].copy_from_slice(&40u32.to_be_bytes());
    metro_bytes[44..48].copy_from_slice(&0x2044_9700u32.to_be_bytes());
    metro_bytes[52..56].copy_from_slice(&0xFFFE_07D1u32.to_be_bytes());
    fs::write(sys_17559.join("dash.xex"), &metro_bytes).unwrap();
    fs::write(sys_17559.join("xam.xex"), b"XEX2").unwrap();
    fs::write(sys_17559.join("hud.xex"), b"XEX2").unwrap();
    fs::write(fonts_dir.join("xenonjklatin.xtt"), b"xttf").unwrap();

    // Synthetic CON STFS profile file whose display name echoes XUID (must resolve to log gamertag!)
    let mut stfs = vec![0u8; 0x2000];
    stfs[0..4].copy_from_slice(b"CON ");
    stfs[0x344..0x348].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    stfs[0x360..0x364].copy_from_slice(&0xFFFE_07D1u32.to_be_bytes());
    let mut pos = 0x411usize;
    for unit in "E030000077AD8650".encode_utf16() {
        stfs[pos..pos + 2].copy_from_slice(&unit.to_be_bytes());
        pos += 2;
    }
    fs::write(hdd_profile_dir.join("E030000077AD8650"), &stfs).unwrap();
    fs::write(stfs_dir.join("FFFE07D1.gpd"), b"XDBF").unwrap();

    let adapter = XeniaCanaryAdapter::new();
    let inst = adapter.detect_installation(Some(&exe_path)).unwrap();

    let diag = XeniaCanaryAdapter::inspect_dashboard_diagnostics(&inst, None);
    assert_eq!(diag.emulator_build_variant, "Xenia Guide LLE");
    assert_eq!(diag.dash_build_number, Some(17559));
    assert_eq!(diag.dash_generation.as_deref(), Some("Metro"));
    assert!(diag.has_xam_module);
    assert!(diag.has_hud_module);
    assert!(!diag.found_font_files.is_empty());
    assert!(
        !diag
            .recommended_config_changes
            .iter()
            .any(|c| c.contains("protect_zero")),
        "Guide LLE 17559 runs cleanly with protect_zero=true and must not recommend disabling it"
    );

    // System boot on Xenia Guide LLE with guide_system_updates_folder+kernel_boot_via_xam
    // omits positional dash.xex so SetUpSystemFromUpdatesFolder performs full cold boot
    let cmd_fs = adapter
        .build_system_boot_command_with_options(&inst, None, true)
        .expect("guide lle auto cold boot command");
    assert_eq!(cmd_fs.args, vec!["--fullscreen=true".to_string()]);
    let cmd_win = adapter
        .build_system_boot_command_with_options(&inst, None, false)
        .expect("guide lle windowed command");
    assert!(cmd_win.args.is_empty());

    // Virtual HDD profile + .stfs GPD detection via ConsoleProfileSyncService
    let db = DatabaseManager::open(&tmp.path().join("guide_lle.db")).unwrap();
    let services = universal_console_hub_lib::application::services::AppServices::with_dirs(
        db.clone(),
        AdapterRegistry::with_default_adapters(),
        tmp.path().join("backups"),
        tmp.path().join("covers"),
    );
    services
        .configure_emulator_path("xenia-canary", &exe_path.to_string_lossy())
        .unwrap();
    let overview = services
        .console_profile_sync_service()
        .get_console_profile_overview("xbox360")
        .unwrap();
    assert_eq!(overview.local_users.len(), 1);
    assert_eq!(overview.local_users[0].native_user_key, "E030000077AD8650");
    assert_eq!(overview.local_users[0].display_name, "clemson rpg");

    // Guide button routing: defaults to native console passthrough (false) for Xbox 360,
    // respects explicit override to "hub_overlay" (true) and back to "native_console" (false).
    assert!(
        !services
            .live_session_orchestrator()
            .should_intercept_guide_button("xbox360"),
        "xbox360 must default to native console Guide passthrough"
    );
    assert!(
        services
            .live_session_orchestrator()
            .should_intercept_guide_button("ps2"),
        "consoles without native Guide default to Hub Session Overlay"
    );
    services
        .environment_service()
        .update_console_setting("xbox360", "guide_button_mode", "hub_overlay")
        .unwrap();
    assert!(services
        .live_session_orchestrator()
        .should_intercept_guide_button("xbox360"));
    services
        .environment_service()
        .update_console_setting("xbox360", "guide_button_mode", "native_console")
        .unwrap();
    assert!(!services
        .live_session_orchestrator()
        .should_intercept_guide_button("xbox360"));
}

#[test]
fn detects_xenia_runtime_shutdown_and_first_frame_signals_without_false_positives_on_import_tables()
{
    // Static XEX import-table dump rows printed during boot MUST NOT trigger shutdown
    let boot_import_dump = "\
        i> 00001468 Setup: Initializing Graphics...\n\
           F 815F05DC 81A728A4 2A8 ( 680) !! HalPowerDownToBackgroundMode\n\
           F 815F06B8 81A72BD4 028 (  40)    HalReturnToFirmware\n\
           F 92000DA8 9293C14C 2A8 ( 680) !! HalPowerDownToBackgroundMode\n\
        !> F8000124 undefined extern call to 81A72C04 HalRegisterXamPowerDownCallback\n\
        w> F8000124 Unimplemented SMC Command: 1E\n\
        w> F8000124 Unimplemented SMC Command: 820\n";
    assert_eq!(
        XeniaCanaryAdapter::detect_xenia_shutdown_signal(boot_import_dump),
        None,
        "import table dumps and unrelated HAL/SMC calls must never trigger shutdown"
    );
    assert!(
        !XeniaCanaryAdapter::detect_xenia_first_frame_ready(boot_import_dump),
        "setup lines before GPU swap must not report first frame ready"
    );

    // Real Dashboard Settings -> Turn Off Console
    assert_eq!(
        XeniaCanaryAdapter::detect_xenia_shutdown_signal(
            "!> F8000314 undefined extern call to 9293C14C HalPowerDownToBackgroundMode\n"
        ),
        Some("hal_power_down_to_background_mode")
    );

    // Real Xbox Guide (hud.xex) -> Turn Off Console
    assert_eq!(
        XeniaCanaryAdapter::detect_xenia_shutdown_signal(
            "!> F8000108 undefined extern call to 913FDE84 HalPowerDownToBackgroundMode\n"
        ),
        Some("hal_power_down_to_background_mode")
    );

    // Real SMC power-off command 0x82 and HalReturnToFirmware runtime call
    assert_eq!(
        XeniaCanaryAdapter::detect_xenia_shutdown_signal(
            "w> F8000124 Unimplemented SMC Command: 82\n"
        ),
        Some("smc_power_off_command")
    );
    assert_eq!(
        XeniaCanaryAdapter::detect_xenia_shutdown_signal(
            "i> F8000108 Game requested a hard power off via HalReturnToFirmware\n"
        ),
        Some("hal_return_to_firmware")
    );

    // Real Xenia Guide LLE first GPU presentation markers
    assert!(XeniaCanaryAdapter::detect_xenia_first_frame_ready(
        "i> 0100000C SwapTex: #0 resource=ok nulls=0 fmt=6\n"
    ));
    assert!(XeniaCanaryAdapter::detect_xenia_first_frame_ready(
        "i> 0100000C GuideSwapFront: frontbuffer=1F6F8000 1280x720\n"
    ));
    assert!(XeniaCanaryAdapter::detect_xenia_first_frame_ready(
        "i> 0100000C SwapTick: #0 at 0ms fb=1F6F8000 nonzero=0/4096 sum=0\n"
    ));
}

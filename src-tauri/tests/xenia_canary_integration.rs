use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tempfile::TempDir;
use universal_console_hub_lib::adapters::discovery::xex_stfs::{
    is_launchable_stfs_content_type, parse_stfs_metadata, parse_xex2_metadata,
};
use universal_console_hub_lib::adapters::registry::AdapterRegistry;
use universal_console_hub_lib::application::live_session_orchestrator::NoopSessionEventSink;
use universal_console_hub_lib::application::services::AppServices;
use universal_console_hub_lib::domain::console_profile::{DataOrigin, EmulatorStatus, SyncTrigger};
use universal_console_hub_lib::domain::environment::{
    RuntimeVerificationFeature, RuntimeVerificationStatus,
};
use universal_console_hub_lib::infrastructure::db::console_env_repo::ConsoleEnvRepository;
use universal_console_hub_lib::infrastructure::db::manager::DatabaseManager;
use universal_console_hub_lib::infrastructure::system::window_manager::RecordingWindowHook;

/// Builds a strictly synthetic XEX2 header carrying only Execution Info (0x00040006) with a Title ID.
/// Contains ZERO copyrighted binaries or firmware.
fn build_synthetic_xex2(title_id: u32) -> Vec<u8> {
    let mut buf = vec![0u8; 64];
    buf[0..4].copy_from_slice(b"XEX2");
    // header_count at offset 20 = 1
    buf[20..24].copy_from_slice(&1u32.to_be_bytes());
    // Optional header entry #0 at offset 24: key = 0x00040006 (Execution Info), offset = 40
    buf[24..28].copy_from_slice(&0x0004_0006u32.to_be_bytes());
    buf[28..32].copy_from_slice(&40u32.to_be_bytes());
    // Execution Info struct at offset 40: media_id(4), version(4), base_version(4), title_id(4) at +12
    buf[52..56].copy_from_slice(&title_id.to_be_bytes());
    buf
}

/// Minimal valid 1x1 PNG bytes for synthetic cover/icon tests.
fn minimal_valid_png() -> Vec<u8> {
    vec![
        0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, b'I', b'H', b'D',
        b'R', 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, b'I', b'D', b'A', b'T', 0x78, 0x9C, 0x63, 0x00,
        0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, b'I',
        b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82,
    ]
}

/// Builds a strictly synthetic STFS package header (`CON `/`LIVE`/`PIRS`) with zero proprietary content.
fn build_synthetic_stfs(
    magic: &[u8; 4],
    content_type: u32,
    title_id: u32,
    display_name: &str,
    icon_png: Option<&[u8]>,
) -> Vec<u8> {
    let mut buf = vec![0u8; 0x2000];
    buf[0..4].copy_from_slice(magic);
    buf[0x344..0x348].copy_from_slice(&content_type.to_be_bytes());
    buf[0x360..0x364].copy_from_slice(&title_id.to_be_bytes());

    let mut pos = 0x411usize;
    for unit in display_name.encode_utf16().take(63) {
        buf[pos..pos + 2].copy_from_slice(&unit.to_be_bytes());
        pos += 2;
    }

    if let Some(png) = icon_png {
        let len = png.len() as u32;
        buf[0x1712..0x1716].copy_from_slice(&len.to_be_bytes());
        buf[0x171A..0x171A + png.len()].copy_from_slice(png);
    }
    buf
}

#[test]
fn parses_synthetic_xex2_and_stfs_headers_and_rejects_corrupt_or_non_game_containers() {
    let xex = build_synthetic_xex2(0x4D53_07E6);
    let parsed_xex = parse_xex2_metadata(&xex).expect("parse synthetic XEX2");
    assert_eq!(parsed_xex.title_id.as_deref(), Some("4D5307E6"));

    // Malformed & hostile buffers MUST return None without panicking
    assert!(parse_xex2_metadata(&[]).is_none());
    assert!(parse_xex2_metadata(b"XEX2").is_none());
    let mut huge_count = vec![0u8; 48];
    huge_count[0..4].copy_from_slice(b"XEX2");
    huge_count[20..24].copy_from_slice(&u32::MAX.to_be_bytes());
    let _ = parse_xex2_metadata(&huge_count); // must not panic

    // Valid STFS GOD container with embedded PNG icon
    let png = minimal_valid_png();
    let stfs_god =
        build_synthetic_stfs(b"LIVE", 0x0000_7000, 0x4D53_085B, "Halo: Reach", Some(&png));
    let parsed_stfs = parse_stfs_metadata(&stfs_god).expect("parse synthetic STFS");
    assert!(is_launchable_stfs_content_type(parsed_stfs.content_type));
    assert_eq!(parsed_stfs.title_id.as_deref(), Some("4D53085B"));
    assert_eq!(parsed_stfs.display_name.as_deref(), Some("Halo: Reach"));
    assert_eq!(parsed_stfs.icon_png.as_deref(), Some(png.as_slice()));

    // Non-game STFS content types MUST be filtered out
    assert!(!is_launchable_stfs_content_type(0x0000_0001)); // Saved Game
    assert!(!is_launchable_stfs_content_type(0x0001_0000)); // Profile
    assert!(!is_launchable_stfs_content_type(0x0000_0002)); // DLC / Marketplace
    assert!(!is_launchable_stfs_content_type(0x000B_0000)); // Title Update
    assert!(is_launchable_stfs_content_type(0x000D_0000)); // XBLA
    assert!(parse_stfs_metadata(b"LIVEtruncated").is_none());
}

#[test]
fn xbox360_scanner_discovers_default_xex_iso_zar_and_god_skips_dash_data_and_saves_idempotently() {
    let tmp = TempDir::new().expect("tempdir");
    let db_path = tmp.path().join("xenia_scan.db");
    let backup_dir = tmp.path().join("backups");
    let cover_dir = tmp.path().join("covers");
    let db = DatabaseManager::open(&db_path).expect("open db");
    let services = AppServices::with_dirs(
        db,
        AdapterRegistry::with_default_adapters(),
        backup_dir,
        cover_dir,
    );

    let games_root = tmp.path().join("Área de Trabalho").join("Jogos Xbox 360");
    let halo3_dir = games_root.join("Halo 3 — Edição");
    let dash_dir = games_root.join("Dashboard");
    let god_dir = games_root.join("4D53085B").join("00007000");
    let god_data_dir = god_dir.join("1A2B3C4D.data");
    let save_dir = games_root.join("4D53085B").join("00000001");
    let broken_dir = games_root.join("BrokenTitle");

    fs::create_dir_all(&halo3_dir).unwrap();
    fs::create_dir_all(&dash_dir).unwrap();
    fs::create_dir_all(&god_data_dir).unwrap();
    fs::create_dir_all(&save_dir).unwrap();
    fs::create_dir_all(&broken_dir).unwrap();

    // 1. Extracted game folder with default.xex + auxiliary sibling .xex (must NOT duplicate or name "default")
    fs::write(
        halo3_dir.join("default.xex"),
        build_synthetic_xex2(0x4D53_07E6),
    )
    .unwrap();
    fs::write(
        halo3_dir.join("mp_helper.xex"),
        build_synthetic_xex2(0x4D53_07E6),
    )
    .unwrap();

    // 2. dash.xex (MUST be ignored by game library scanner)
    fs::write(dash_dir.join("dash.xex"), build_synthetic_xex2(0xFFFE_07D1)).unwrap();

    // 3. Disc images (.iso and .zar)
    fs::write(games_root.join("Gears of War 2.iso"), b"synthetic-iso").unwrap();
    fs::write(games_root.join("Lost Odyssey.zar"), b"synthetic-zar").unwrap();

    // 4. Extensionless GOD container + .data chunk folder (chunk MUST be skipped)
    fs::write(
        god_dir.join("1A2B3C4D"),
        build_synthetic_stfs(
            b"LIVE",
            0x0000_7000,
            0x4D53_085B,
            "Halo: Reach",
            Some(&minimal_valid_png()),
        ),
    )
    .unwrap();
    fs::write(god_data_dir.join("Data0000"), b"LIVE\x00raw-split-chunk").unwrap();

    // 5. STFS Save file (MUST be skipped)
    fs::write(
        save_dir.join("savegame01"),
        build_synthetic_stfs(b"CON ", 0x0000_0001, 0x4D53_085B, "Halo Reach Save", None),
    )
    .unwrap();

    // 6. Corrupt truncated .xex (must gracefully fall back without panicking)
    fs::write(broken_dir.join("TestFallback.xex"), b"XEX").unwrap();

    services
        .environment_service()
        .add_scan_path("xbox360", &games_root.to_string_lossy(), true)
        .expect("add xbox360 scan path");

    let first = services
        .scanner_service()
        .scan_console("xbox360", |_| {})
        .expect("first scan");
    assert_eq!(
        first.games_added, 5,
        "expected 5 valid Xbox 360 titles, got {:?}",
        first
    );
    assert_eq!(first.versions_added, 5);

    let games = services.list_games_sanitized().expect("list games");
    let titles: Vec<&str> = games.iter().map(|g| g.title.as_str()).collect();
    assert!(titles.contains(&"Halo 3 — Edição"), "titles={titles:?}");
    assert!(titles.contains(&"Halo: Reach"), "titles={titles:?}");
    assert!(titles.contains(&"Gears of War 2"), "titles={titles:?}");
    assert!(titles.contains(&"Lost Odyssey"), "titles={titles:?}");
    assert!(titles.contains(&"TestFallback"), "titles={titles:?}");
    assert!(
        !titles.contains(&"default"),
        "must never name default.xex as 'default'"
    );
    assert!(
        !titles.contains(&"mp_helper"),
        "must deduplicate sibling .xex when default.xex exists"
    );
    assert!(
        !titles.contains(&"dash"),
        "must never import dash.xex as a game"
    );
    assert!(
        !titles.contains(&"Data0000"),
        "must skip .data GOD chunk directory"
    );
    assert!(
        !titles.contains(&"Halo Reach Save"),
        "must skip STFS save files"
    );

    let halo3 = games.iter().find(|g| g.title == "Halo 3 — Edição").unwrap();
    assert_eq!(halo3.canonical_key, "serial:4D5307E6");
    assert_eq!(halo3.metadata_source, "xbox360_xex2");

    let reach = games.iter().find(|g| g.title == "Halo: Reach").unwrap();
    assert_eq!(reach.canonical_key, "serial:4D53085B");
    assert_eq!(reach.metadata_source, "xbox360_stfs");

    // 2nd scan MUST be 100% idempotent
    let second = services
        .scanner_service()
        .scan_console("xbox360", |_| {})
        .expect("second scan");
    assert_eq!(second.games_added, 0);
    assert_eq!(second.versions_added, 0);
    assert_eq!(second.skipped_existing, 5);
}

#[test]
fn syncs_xenia_canary_profiles_saves_stfs_covers_honestly_and_preserves_missing_history() {
    let tmp = TempDir::new().expect("tempdir");
    let db_path = tmp.path().join("xenia_profile.db");
    let backup_dir = tmp.path().join("backups");
    let cover_dir = tmp.path().join("covers");
    let db = DatabaseManager::open(&db_path).expect("open db");
    let services = AppServices::with_dirs(
        db,
        AdapterRegistry::with_default_adapters(),
        backup_dir,
        cover_dir.clone(),
    );

    let xenia_dir = tmp
        .path()
        .join("Área de Trabalho")
        .join("Xenia Canary Portable");
    let content_dir = xenia_dir.join("content");
    let kprofile_dir = content_dir.join("FFFE07D1").join("00010000");
    let alt_profile_dir = content_dir.join("FFFE07D1").join("00000001");
    let gpd_dir = kprofile_dir.join("E000000011223344.dir");
    let nested_save_1 = content_dir
        .join("E000000011223344")
        .join("4D5307E6")
        .join("00000001");
    let nested_save_2 = content_dir
        .join("0000000000000000")
        .join("4D53085B")
        .join("00000001");
    let flat_save_3 = content_dir.join("4D530877").join("00000001");
    let god_game_dir = content_dir
        .join("0000000000000000")
        .join("4D53085B")
        .join("00007000");

    for dir in [
        &kprofile_dir,
        &alt_profile_dir,
        &gpd_dir,
        &nested_save_1,
        &nested_save_2,
        &flat_save_3,
        &god_game_dir,
    ] {
        fs::create_dir_all(dir).unwrap();
    }

    let exe_path = xenia_dir.join("xenia_canary.exe");
    fs::write(&exe_path, b"synthetic-xenia-exe").unwrap();
    fs::write(xenia_dir.join("portable.txt"), b"").unwrap();
    fs::write(
        xenia_dir.join("xenia.log"),
        "i> F8000001 Build: canary_experimental@aabbcc11\n",
    )
    .unwrap();
    fs::write(
        xenia_dir.join("xenia-canary.config.toml"),
        "[Profiles]\nlogged_profile_slot_0_xuid = \"E000000011223344\"\n",
    )
    .unwrap();

    // Profile 1: opaque/encrypted retail Account bytes (NO decryption keys -> honest fallback label)
    let prof1_path = kprofile_dir.join("E000000011223344");
    fs::write(
        &prof1_path,
        b"\xDE\xAD\xBE\xEFencrypted-account-placeholder",
    )
    .unwrap();
    fs::write(gpd_dir.join("4D5307E6.gpd"), b"XDBF-synthetic-gpd").unwrap();

    // Profile 2: plaintext CON STFS header with readable display name
    let prof2_path = alt_profile_dir.join("E0000000AABBCCDD");
    fs::write(
        &prof2_path,
        build_synthetic_stfs(b"CON ", 0x0001_0000, 0xFFFE_07D1, "Spartan 117", None),
    )
    .unwrap();

    // 3 real title saves across upstream per-XUID and flat layouts
    fs::write(nested_save_1.join("checkpoint.sav"), b"save1").unwrap();
    fs::write(nested_save_2.join("campaign.sav"), b"save2").unwrap();
    fs::write(flat_save_3.join("slot1.sav"), b"save3").unwrap();

    // GOD package with embedded 1x1 PNG thumbnail inside content/
    let god_file = god_game_dir.join("1A2B3C4D");
    fs::write(
        &god_file,
        build_synthetic_stfs(
            b"LIVE",
            0x0000_7000,
            0x4D53_085B,
            "Halo: Reach",
            Some(&minimal_valid_png()),
        ),
    )
    .unwrap();

    // Configuring emulator automatically triggers sync_console_profile("xbox360", EmulatorConfigured)
    services
        .configure_emulator_path("xenia-canary", &exe_path.to_string_lossy())
        .expect("configure xenia-canary");

    let overview = services
        .console_profile_sync_service()
        .get_console_profile_overview("xbox360")
        .expect("xbox360 profile overview");
    assert_eq!(
        overview.emulator_status.value,
        Some(EmulatorStatus::Available)
    );
    assert_eq!(
        overview.emulator_version.value.as_deref(),
        Some("canary_experimental@aabbcc11")
    );
    assert_eq!(overview.native_save_count.value, Some(3));
    assert_eq!(overview.local_users.len(), 2);
    assert!(overview.local_users.iter().any(|u| {
        u.native_user_key == "E000000011223344"
            && u.display_name == "Perfil Xbox 360 (E000000011223344)"
    }));
    assert!(overview
        .local_users
        .iter()
        .any(|u| u.native_user_key == "E0000000AABBCCDD" && u.display_name == "Spartan 117"));

    // Trophy readiness MUST honestly describe experimental .gpd status (not claim Xbox 360 has no achievements)
    assert_eq!(overview.trophy_readiness.origin, DataOrigin::Unavailable);
    assert!(overview.trophy_readiness.value.is_none());
    let trophy_note = overview.trophy_readiness.notes.as_deref().unwrap_or("");
    assert!(
        trophy_note.contains(".gpd") && trophy_note.contains("Fase 5.1"),
        "unexpected xbox360 trophy note: {trophy_note}"
    );

    // Embedded STFS PNG cover MUST have been cached safely inside cover_dir
    let games = services.list_games_sanitized().expect("list games");
    assert_eq!(games.len(), 1);
    assert_eq!(games[0].title, "Halo: Reach");
    let cover_path = games[0]
        .cover_path
        .as_deref()
        .expect("embedded STFS PNG cover must be imported into CoverCache");
    assert!(
        cover_path.ends_with(".png"),
        "expected cached .png cover, got {cover_path}"
    );

    // 2nd sync MUST be 100% idempotent
    let second_sync = services
        .console_profile_sync_service()
        .sync_console_profile("xbox360", SyncTrigger::Manual)
        .expect("second sync");
    assert_eq!(second_sync.games_discovered, 0);
    assert_eq!(second_sync.covers_imported, 0);
    assert_eq!(second_sync.local_users_detected, 2);

    // Removing files on disk MUST preserve history as `missing_on_disk`
    fs::remove_file(&god_file).unwrap();
    fs::remove_file(&prof2_path).unwrap();
    let after_remove = services
        .console_profile_sync_service()
        .sync_console_profile("xbox360", SyncTrigger::Manual)
        .expect("sync after file removal");
    assert_eq!(after_remove.versions_marked_missing, 1);
    assert_eq!(after_remove.local_users_marked_missing, 1);

    let overview_after = services
        .console_profile_sync_service()
        .get_console_profile_overview("xbox360")
        .expect("overview after removal");
    assert_eq!(overview_after.local_users.len(), 2);
    assert!(overview_after
        .local_users
        .iter()
        .any(|u| u.native_user_key == "E0000000AABBCCDD"
            && u.availability_status == "missing_on_disk"));
}

#[test]
fn xenia_profile_provider_never_fabricates_users_when_content_dir_is_empty() {
    let tmp = TempDir::new().expect("tempdir");
    let db_path = tmp.path().join("xenia_empty.db");
    let db = DatabaseManager::open(&db_path).expect("open db");
    let services = AppServices::with_dirs(
        db,
        AdapterRegistry::with_default_adapters(),
        tmp.path().join("backups"),
        tmp.path().join("covers"),
    );

    let xenia_dir = tmp.path().join("XeniaEmpty");
    fs::create_dir_all(xenia_dir.join("content")).unwrap();
    let exe_path = xenia_dir.join("xenia_canary.exe");
    fs::write(&exe_path, b"synthetic-exe").unwrap();
    fs::write(xenia_dir.join("portable.txt"), b"").unwrap();

    services
        .configure_emulator_path("xenia-canary", &exe_path.to_string_lossy())
        .expect("configure");
    let overview = services
        .console_profile_sync_service()
        .get_console_profile_overview("xbox360")
        .expect("overview");
    assert!(
        overview.local_users.is_empty(),
        "must NEVER invent Xbox 360 users when content/ has no real profiles"
    );
    assert_eq!(overview.native_save_count.value, Some(0));
}

fn copy_windows_hostname_as_xenia(target_exe: &std::path::Path) {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
    let hostname = PathBuf::from(root).join("System32").join("hostname.exe");
    fs::copy(&hostname, target_exe)
        .expect("copy real Windows hostname.exe as test xenia_canary.exe");
}

#[test]
fn inspect_emulator_and_bootstrap_expose_xenia_canary_and_preserve_rpcs3_inspection() {
    let tmp = TempDir::new().expect("tempdir");
    let db_path = tmp.path().join("inspect_multi.db");
    let db = DatabaseManager::open(&db_path).expect("open db");
    let services = AppServices::with_dirs(
        db,
        AdapterRegistry::with_default_adapters(),
        tmp.path().join("backups"),
        tmp.path().join("covers"),
    );

    // Unconfigured state
    let before = services
        .inspect_emulator("xenia-canary")
        .expect("inspect unconfigured xenia");
    assert_eq!(before.emulator_slug, "xenia-canary");
    assert_eq!(before.console_slug, "xbox360");
    assert!(!before.configured);

    let xenia_dir = tmp.path().join("Xenia Canary");
    fs::create_dir_all(&xenia_dir).unwrap();
    let exe_path = xenia_dir.join("xenia_canary.exe");
    fs::write(&exe_path, b"synthetic-exe").unwrap();
    fs::write(xenia_dir.join("portable.txt"), b"").unwrap();
    services
        .configure_emulator_path("xenia-canary", &exe_path.to_string_lossy())
        .expect("configure xenia");

    // Configured without dash.xex
    let configured = services
        .inspect_emulator("xenia-canary")
        .expect("inspect configured xenia");
    assert!(configured.configured);
    assert!(configured.installation.as_ref().is_some_and(|i| i.is_valid));
    let readiness_no_dash = configured.readiness.expect("readiness");
    assert!(!readiness_no_dash.system_files_present);
    assert!(!readiness_no_dash.command_buildable);
    assert!(!readiness_no_dash.xmb_runtime_confirmed);

    // Register optional validated dash.xex
    let dash_path = tmp.path().join("dash.xex");
    fs::write(&dash_path, build_synthetic_xex2(0xFFFE_07D1)).unwrap();
    services
        .register_firmware_file("xbox360", "xenia-canary", &dash_path.to_string_lossy())
        .expect("register synthetic dash.xex");

    let with_dash = services
        .inspect_emulator("xenia-canary")
        .expect("inspect xenia with dash");
    let readiness_dash = with_dash.readiness.expect("readiness with dash");
    assert!(readiness_dash.firmware_package_validated);
    assert!(readiness_dash.system_files_present);
    assert!(readiness_dash.command_buildable);
    assert!(!readiness_dash.xmb_runtime_confirmed);

    // Bootstrap exposes both `emulator_inspections` and preserved `rpcs3_inspection`
    let boot = services.get_bootstrap().expect("bootstrap");
    assert!(!boot.rpcs3_inspection.configured);
    assert!(boot.emulator_inspections.contains_key("rpcs3"));
    let xenia_boot = boot
        .emulator_inspections
        .get("xenia-canary")
        .expect("xenia-canary in bootstrap emulator_inspections");
    assert!(xenia_boot.configured);

    let env = services
        .get_console_environment("xbox360")
        .expect("xbox360 environment");
    assert!(env.rpcs3_inspection.is_none());
    let env_insp = env
        .emulator_inspection
        .expect("xbox360 emulator_inspection");
    assert_eq!(env_insp.emulator_slug, "xenia-canary");
    assert!(env_insp.configured);
}

#[tokio::test]
async fn live_session_orchestrator_launches_real_xbox360_game_and_optional_dash_xex() {
    let tmp = TempDir::new().expect("tempdir");
    let db = DatabaseManager::open(&tmp.path().join("xenia_live.db")).expect("open db");
    let services = AppServices::with_dirs(
        db.clone(),
        AdapterRegistry::with_default_adapters(),
        tmp.path().join("backups"),
        tmp.path().join("covers"),
    );

    let xenia_root = tmp.path().join("Xenia Live");
    fs::create_dir_all(xenia_root.join("content")).unwrap();
    fs::write(xenia_root.join("portable.txt"), b"").unwrap();
    fs::write(xenia_root.join("xenia.log"), "i> Build: canary@live1234\n").unwrap();
    let exe_path = xenia_root.join("xenia_canary.exe");
    copy_windows_hostname_as_xenia(&exe_path);

    services
        .configure_emulator_path("xenia-canary", &exe_path.to_string_lossy())
        .expect("configure xenia");

    let game_dir = tmp.path().join("Jogos 360").join("Halo 3");
    fs::create_dir_all(&game_dir).unwrap();
    let xex_path = game_dir.join("default.xex");
    fs::write(&xex_path, build_synthetic_xex2(0x4D53_07E6)).unwrap();

    services
        .environment_service()
        .add_scan_path(
            "xbox360",
            &tmp.path().join("Jogos 360").to_string_lossy(),
            true,
        )
        .expect("add scan path");
    services
        .scanner_service()
        .scan_console("xbox360", |_| {})
        .expect("scan xbox360");

    let games = services.list_games_sanitized().expect("games");
    assert_eq!(games.len(), 1);
    let halo3 = &games[0];

    let window_hook = Arc::new(RecordingWindowHook::default());
    services
        .live_session_orchestrator()
        .attach_runtime_hooks(window_hook.clone(), Arc::new(NoopSessionEventSink));

    // 1. Direct game launch via XeniaCanaryAdapter
    let snap = services
        .live_session_orchestrator()
        .launch_game(&halo3.id, None)
        .await
        .expect("launch xbox360 game");
    assert_eq!(snap.console_slug.as_deref(), Some("xbox360"));
    assert_eq!(snap.emulator_slug.as_deref(), Some("xenia-canary"));

    services
        .live_session_orchestrator()
        .wait_until_idle(Duration::from_secs(10))
        .await
        .expect("return to idle after game exit");

    assert_eq!(window_hook.launched_count(), 1);
    assert_eq!(window_hook.exited_count(), 1);

    let env_repo = ConsoleEnvRepository::new(db.clone());
    let verifications = env_repo
        .list_runtime_verifications("xbox360")
        .expect("verifications");
    assert!(verifications.iter().any(|v| {
        v.emulator_slug == "xenia-canary"
            && v.feature_key == RuntimeVerificationFeature::GameBoot
            && v.status == RuntimeVerificationStatus::RuntimeConfirmed
    }));
    assert!(
        !verifications.iter().any(|v| {
            v.feature_key == RuntimeVerificationFeature::OriginalDashboard
                && v.status == RuntimeVerificationStatus::RuntimeConfirmed
        }),
        "direct game boot must NEVER confirm original_dashboard!"
    );

    // 2. Optional partial dashboard launch via registered dash.xex
    let dash_path = tmp.path().join("Dashboard").join("dash.xex");
    fs::create_dir_all(dash_path.parent().unwrap()).unwrap();
    fs::write(&dash_path, build_synthetic_xex2(0xFFFE_07D1)).unwrap();
    services
        .register_firmware_file("xbox360", "xenia-canary", &dash_path.to_string_lossy())
        .expect("register dash.xex");

    let sys_snap = services
        .live_session_orchestrator()
        .launch_console_system("xbox360")
        .await
        .expect("launch optional dash.xex");
    assert_eq!(
        sys_snap.game_title.as_deref(),
        Some("Dashboard Parcial Xbox 360 (dash.xex)")
    );
    services
        .live_session_orchestrator()
        .wait_until_idle(Duration::from_secs(10))
        .await
        .expect("return to idle after dash exit");
}

#[test]
fn xenia_profile_sync_extracts_log_gamertag_and_caches_real_stfs_header_gamerpic_png() {
    let tmp = TempDir::new().expect("tempdir");
    let db = DatabaseManager::open(&tmp.path().join("xenia_gamerpic.db")).expect("open db");
    let cover_dir = tmp.path().join("covers");
    let services = AppServices::with_dirs(
        db,
        AdapterRegistry::with_default_adapters(),
        tmp.path().join("backups"),
        cover_dir.clone(),
    );

    let xenia_root = tmp.path().join("XeniaGamerpic");
    let xuid = "E03000007A951A6C";
    let account_dir = xenia_root
        .join("content")
        .join(xuid)
        .join("FFFE07D1")
        .join("00010000")
        .join(xuid);
    let headers_dir = xenia_root
        .join("content")
        .join(xuid)
        .join("FFFE07D1")
        .join("Headers")
        .join("00010000");
    fs::create_dir_all(&account_dir).unwrap();
    fs::create_dir_all(&headers_dir).unwrap();

    let exe_path = xenia_root.join("xenia_canary.exe");
    fs::write(&exe_path, b"synthetic-xenia").unwrap();
    fs::write(xenia_root.join("portable.txt"), b"").unwrap();
    // Encrypted Account blob (no plaintext gamertag — must NOT attempt decryption)
    fs::write(account_dir.join("Account"), vec![0xA5u8; 404]).unwrap();
    // Real STFS CON header carrying valid embedded PNG Gamerpic
    let png_bytes = minimal_valid_png();
    fs::write(
        headers_dir.join(format!("{xuid}.header")),
        build_synthetic_stfs(
            b"CON ",
            0x0001_0000,
            0xFFFE_07D1,
            "clemson rpg",
            Some(&png_bytes),
        ),
    )
    .unwrap();
    // Real Xenia log line exposing Gamertag alongside XUID
    fs::write(
        xenia_root.join("xenia.log"),
        format!("i> Build: canary@2da251989\ni> User clemson rpg (XUID: {xuid}) doesn't have profile GPD!\n"),
    )
    .unwrap();

    services
        .configure_emulator_path("xenia-canary", &exe_path.to_string_lossy())
        .expect("configure xenia");

    let overview = services
        .console_profile_sync_service()
        .get_console_profile_overview("xbox360")
        .expect("overview");
    assert_eq!(overview.local_users.len(), 1);
    assert_eq!(overview.local_users[0].native_user_key, xuid);
    assert_eq!(overview.local_users[0].display_name, "clemson rpg");

    let meta_json = overview
        .profile
        .expect("console profile")
        .native_metadata_json;
    let parsed: serde_json::Value = serde_json::from_str(&meta_json).expect("valid metadata json");
    let cached_avatar = parsed["localUserAvatars"][xuid]
        .as_str()
        .expect("cached gamerpic path must be persisted in native_metadata_json.localUserAvatars");
    assert!(
        std::path::Path::new(cached_avatar).is_file() && cached_avatar.ends_with(".png"),
        "expected valid cached .png gamerpic file, got {cached_avatar}"
    );
}

#[tokio::test]
async fn live_session_orchestrator_supports_guide_overlay_and_seamless_switch_between_game_and_dash(
) {
    let tmp = TempDir::new().expect("tempdir");
    let db = DatabaseManager::open(&tmp.path().join("xenia_switch.db")).expect("open db");
    let services = AppServices::with_dirs(
        db,
        AdapterRegistry::with_default_adapters(),
        tmp.path().join("backups"),
        tmp.path().join("covers"),
    );

    let xenia_root = tmp.path().join("XeniaSwitch");
    fs::create_dir_all(xenia_root.join("content")).unwrap();
    fs::write(xenia_root.join("portable.txt"), b"").unwrap();
    let exe_path = xenia_root.join("xenia_canary.exe");
    copy_windows_hostname_as_xenia(&exe_path);
    services
        .configure_emulator_path("xenia-canary", &exe_path.to_string_lossy())
        .expect("configure");

    let dash_path = xenia_root.join("dash.xex");
    fs::write(&dash_path, build_synthetic_xex2(0xFFFE_07D1)).unwrap();
    services
        .register_firmware_file("xbox360", "xenia-canary", &dash_path.to_string_lossy())
        .expect("register dash");

    let game_dir = tmp.path().join("JogosSwitch").join("Forza Motorsport 4");
    fs::create_dir_all(&game_dir).unwrap();
    fs::write(
        game_dir.join("default.xex"),
        build_synthetic_xex2(0x4D53_0910),
    )
    .unwrap();
    services
        .environment_service()
        .add_scan_path(
            "xbox360",
            &tmp.path().join("JogosSwitch").to_string_lossy(),
            true,
        )
        .expect("scan path");
    services
        .scanner_service()
        .scan_console("xbox360", |_| {})
        .expect("scan");
    let game_id = services.list_games_sanitized().unwrap()[0].id.clone();

    let window_hook = Arc::new(RecordingWindowHook::default());
    services
        .live_session_orchestrator()
        .attach_runtime_hooks(window_hook.clone(), Arc::new(NoopSessionEventSink));

    // When idle, toggle_session_guide_overlay cleanly returns false
    assert!(!services
        .live_session_orchestrator()
        .toggle_session_guide_overlay());

    // Switch directly to system boot (dash.xex) then switch seamlessly to game
    let sys_snap = services
        .live_session_orchestrator()
        .switch_session_to_system("xbox360")
        .await
        .expect("switch to xbox360 system");
    assert_eq!(sys_snap.console_slug.as_deref(), Some("xbox360"));
    services
        .live_session_orchestrator()
        .wait_until_idle(Duration::from_secs(10))
        .await
        .expect("idle after dash");

    let game_snap = services
        .live_session_orchestrator()
        .switch_session_to_game(&game_id)
        .await
        .expect("switch to xbox360 game");
    assert_eq!(game_snap.game_id.as_deref(), Some(game_id.as_str()));
    services
        .live_session_orchestrator()
        .wait_until_idle(Duration::from_secs(10))
        .await
        .expect("idle after game");
}

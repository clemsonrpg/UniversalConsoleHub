use std::fs;

use tempfile::TempDir;
use universal_console_hub_lib::adapters::discovery::xex_stfs::{
    is_launchable_stfs_content_type, parse_stfs_metadata, parse_xex2_metadata,
};
use universal_console_hub_lib::adapters::registry::AdapterRegistry;
use universal_console_hub_lib::application::services::AppServices;
use universal_console_hub_lib::infrastructure::db::manager::DatabaseManager;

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

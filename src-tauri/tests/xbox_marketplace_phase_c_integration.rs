//! Phase C Real Backend Integration Tests — Authentic Xbox 360 Marketplace + Universal Live.
//!
//! Validates strictly against real SQLite v10 (61 STRICT tables), real local loopback HTTP/1.1,
//! real synthetic Xbox 360 STFS (`CON `, `LIVE`, `PIRS`) headers, real raw TCP flaky HTTP
//! connection-drop & HTTP Range (`206 Partial Content`) resumption, real SHA-256 verification,
//! real Xbox 360 virtual HDD installation (`00000002` DLC, `000B0000` TU, `00030000` Theme,
//! `00009000` Avatar), unified Avatar Store synchronization, and strict Bearer/ownership/path
//! security enforcement.

use std::collections::BTreeSet;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use tempfile::TempDir;
use universal_console_hub_lib::adapters::registry::AdapterRegistry;
use universal_console_hub_lib::application::services::AppServices;
use universal_console_hub_lib::application::xbox_connected_service::RegisterMarketplaceItemRequest;
use universal_console_hub_lib::application::xbox_live_service::CreateXboxProfileRequest;
use universal_console_hub_lib::domain::xbox_connected::{DownloadStatus, MarketplaceContentType};
use universal_console_hub_lib::domain::xbox_live::XboxSubscriptionState;
use universal_console_hub_lib::infrastructure::db::manager::DatabaseManager;
use universal_console_hub_lib::infrastructure::db::xbox_connected_repo::{
    sha256_hex, XboxConnectedRepository,
};
use universal_console_hub_lib::infrastructure::system::xbox_package_inspector::{
    inspect_xbox_package_file, XCONTENT_AVATAR_ITEM, XCONTENT_DLC, XCONTENT_THEME,
    XCONTENT_TITLE_UPDATE,
};

const SQL_0001: &str = include_str!("../src/infrastructure/db/sql/0001_initial_schema.sql");
const SQL_0002: &str = include_str!("../src/infrastructure/db/sql/0002_console_environments.sql");
const SQL_0003: &str =
    include_str!("../src/infrastructure/db/sql/0003_console_profiles_and_runtime.sql");
const SQL_0004: &str = include_str!("../src/infrastructure/db/sql/0004_trophy_sets_and_hidden.sql");
const SQL_0005: &str = include_str!("../src/infrastructure/db/sql/0005_universal_xbox_live.sql");
const SQL_0006: &str =
    include_str!("../src/infrastructure/db/sql/0006_xbox_connected_ecosystem.sql");
const SQL_0007: &str = include_str!("../src/infrastructure/db/sql/0007_xbox_lan_network.sql");
const SQL_0008: &str =
    include_str!("../src/infrastructure/db/sql/0008_phase7_avatar_party_beacons.sql");
const SQL_0009: &str =
    include_str!("../src/infrastructure/db/sql/0009_xbox_achievements_system.sql");

fn build_v9_database_with_phase_b_achievements(path: &Path) {
    let conn = rusqlite::Connection::open(path).expect("open raw v9 db");
    conn.pragma_update(None, "journal_mode", "WAL").unwrap();
    conn.pragma_update(None, "foreign_keys", "ON").unwrap();
    for sql in [
        SQL_0001, SQL_0002, SQL_0003, SQL_0004, SQL_0005, SQL_0006, SQL_0007, SQL_0008, SQL_0009,
    ] {
        conn.execute_batch(sql).unwrap();
    }
    let now = "2026-11-29T12:00:00Z";
    conn.execute(
        "INSERT INTO xbox_live_profiles (
            id, gamertag, xuid, motto, bio, gamer_zone, subscription_state,
            gamerscore, presence_state, presence_activity_text,
            is_active, is_primary, created_at, updated_at
         ) VALUES (
            'prof-v9', 'PhaseBVeteran', 'E030000011223344', 'Motto', 'Bio', 'pro',
            'virtual_gold_active', 10, 'in_dashboard', 'Dashboard', 1, 1, ?1, ?1
         )",
        rusqlite::params![now],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO xbox_live_profile_achievements (
            id, profile_id, title_id_hex, title_name, achievement_id, name, description,
            gamerscore, origin, is_unlocked, is_secret, unlocked_at, updated_at
         ) VALUES (
            'ach-v9-1', 'prof-v9', '584111F7', 'Minecraft', 1, 'Taking Inventory',
            'Open your inventory.', 10, 'emulator', 1, 0, ?1, ?1
         )",
        rusqlite::params![now],
    )
    .unwrap();
    conn.pragma_update(None, "user_version", 9).unwrap();
}

#[allow(clippy::too_many_arguments)]
fn build_synthetic_stfs_package(
    magic: &[u8; 4],
    content_type: u32,
    title_id: u32,
    media_id: u32,
    content_id_seed: u8,
    display_name: &str,
    publisher: &str,
    with_png_thumb: bool,
) -> Vec<u8> {
    // 0xC000 bytes (> padded header 0xA000) so it models a real single-file STFS package
    let mut buf = vec![0u8; 0xC000];
    buf[0..4].copy_from_slice(magic);
    buf[0x22C..0x234].copy_from_slice(&u64::MAX.to_be_bytes());
    buf[0x234..0x238].copy_from_slice(&1u32.to_be_bytes());
    for i in 0..20u8 {
        buf[0x32C + i as usize] = content_id_seed.wrapping_add(i);
    }
    buf[0x340..0x344].copy_from_slice(&0x971Au32.to_be_bytes());
    buf[0x344..0x348].copy_from_slice(&content_type.to_be_bytes());
    buf[0x348..0x34C].copy_from_slice(&2u32.to_be_bytes());
    buf[0x354..0x358].copy_from_slice(&media_id.to_be_bytes());
    let ver: u32 = (1 << 28) | (42 << 8);
    buf[0x358..0x35C].copy_from_slice(&ver.to_be_bytes());
    buf[0x360..0x364].copy_from_slice(&title_id.to_be_bytes());
    for (idx, cu) in display_name.encode_utf16().enumerate() {
        let off = 0x411 + idx * 2;
        buf[off..off + 2].copy_from_slice(&cu.to_be_bytes());
    }
    for (idx, cu) in publisher.encode_utf16().enumerate() {
        let off = 0x1611 + idx * 2;
        buf[off..off + 2].copy_from_slice(&cu.to_be_bytes());
    }
    if with_png_thumb {
        // Valid 32x32 RGB PNG (IHDR 32x32 + tEXt Comment="SYNTHETIC_STFS_THUMB_OK" + zlib IDAT + IEND)
        let valid_png: &[u8] = &[
            0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, // PNG signature
            0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, // IHDR len=13
            0x00, 0x00, 0x00, 0x20, 0x00, 0x00, 0x00, 0x20, // 32x32
            0x08, 0x02, 0x00, 0x00, 0x00, 0xfc, 0x18, 0xed, 0xa3, // 8-bit RGB + CRC
            0x00, 0x00, 0x00, 0x1f, 0x74, 0x45, 0x58, 0x74, // tEXt len=31
            0x43, 0x6f, 0x6d, 0x6d, 0x65, 0x6e, 0x74, 0x00, // "Comment\0"
            0x53, 0x59, 0x4e, 0x54, 0x48, 0x45, 0x54, 0x49, 0x43, 0x5f, 0x53, 0x54, 0x46, 0x53,
            0x5f, 0x54, 0x48, 0x55, 0x4d, 0x42, 0x5f, 0x4f, 0x4b, 0xe0, 0x1c, 0x67, 0xd8, // CRC
            0x00, 0x00, 0x00, 0x29, 0x49, 0x44, 0x41, 0x54, // IDAT len=41
            0x78, 0xda, 0xed, 0xcd, 0x31, 0x0d, 0x00, 0x00, 0x08, 0x03, 0xb0, 0x49, 0x98, 0x60,
            0xc4, 0xa3, 0x82, 0x83, 0xa4, 0x49, 0xff, 0xa6, 0xd3, 0x53, 0x11, 0x08, 0x04, 0x02,
            0x81, 0x40, 0x20, 0x10, 0x08, 0x04, 0x5f, 0x82, 0x05, 0xe9, 0xc9, 0x70, 0x1f, 0x54,
            0x37, 0x16, 0xdf,
            0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82, // IEND
        ];
        buf[0x1712..0x1716].copy_from_slice(&(valid_png.len() as u32).to_be_bytes());
        buf[0x171A..0x171A + valid_png.len()].copy_from_slice(valid_png);
    }
    // Fill payload data blocks past 0xA000 with deterministic non-zero bytes
    for (i, b) in buf[0xA000..].iter_mut().enumerate() {
        *b = ((i as u8).wrapping_mul(31)).wrapping_add(content_id_seed);
    }
    buf
}

fn http_call(
    port: u16,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: Option<&str>,
) -> (u16, String, Vec<u8>) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect loopback");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let payload = body.unwrap_or("");
    let mut req =
        format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n");
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    if !payload.is_empty() {
        req.push_str(&format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\n",
            payload.len()
        ));
    }
    req.push_str("\r\n");
    req.push_str(payload);
    stream.write_all(req.as_bytes()).expect("write request");

    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).expect("read response");
    let sep = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .unwrap_or(raw.len());
    let head = String::from_utf8_lossy(&raw[..sep]).into_owned();
    let body_bytes = if sep + 4 <= raw.len() {
        raw[sep + 4..].to_vec()
    } else {
        Vec::new()
    };
    let status = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    (status, head, body_bytes)
}

#[test]
fn upgrades_v9_to_v10_preserving_phase_b_achievements_and_enforcing_zero_price_schema() {
    let tmp = TempDir::new().expect("tempdir");
    let db_path = tmp.path().join("phase_c_v9_to_v10.db");
    build_v9_database_with_phase_b_achievements(&db_path);

    let db = DatabaseManager::open(&db_path).expect("upgrade v9 -> v10");
    assert!(db.verify_integrity().expect("integrity check"));

    db.with_connection(|conn| {
        let ver: i64 = conn
            .query_row("PRAGMA user_version;", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ver, 12, "schema must upgrade cleanly to v12");
        let mut stmt = conn
            .prepare(
                "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
            )
            .unwrap();
        let tables: BTreeSet<String> = stmt
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(tables.len(), 66, "expected 66 STRICT tables at v12");
        assert!(tables.contains("xbox_live_marketplace_acquisitions"));
        assert!(tables.contains("xbox_live_installed_packages"));

        // Phase B achievement preserved untouched
        let (ach_name, origin, gs): (String, String, i64) = conn
            .query_row(
                "SELECT name, origin, gamerscore FROM xbox_live_profile_achievements WHERE id = 'ach-v9-1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(ach_name, "Taking Inventory");
        assert_eq!(origin, "emulator");
        assert_eq!(gs, 10);

        // DB-level CHECK (price_points = 0) MUST reject any non-zero price attempt!
        let non_zero_err = conn.execute(
            "INSERT INTO xbox_live_marketplace_acquisitions (
                id, profile_id, item_key, title, content_type, category,
                price_points, price_label, acquisition_source, install_status, acquired_at, updated_at
             ) VALUES (
                'bad-price', 'prof-v9', 'k1', 'Paid', 'dlc', 'DLC',
                800, '800 MSP', 'universal_live_marketplace', 'acquired',
                '2026-11-29T12:00:00Z', '2026-11-29T12:00:00Z'
             )",
            [],
        );
        assert!(
            non_zero_err.is_err(),
            "SQLite CHECK(price_points = 0) must forbid any paid/MSP acquisition"
        );
        Ok(())
    })
    .unwrap();
}

#[test]
fn unified_catalog_epix_manifests_free_acquisition_avatar_sync_and_cold_restart_persistence() {
    let tmp = TempDir::new().expect("tempdir");
    let db_path = tmp.path().join("phase_c_catalog_avatar.db");

    // Create isolated synthetic Xenia root with virtual HDD + MarketplacePackages + AvatarAssetPack.toc
    let xenia_dir = tmp.path().join("xenia_root");
    let hdd_content = xenia_dir.join("hdd").join("Partition1").join("Content");
    let mkt_staging = xenia_dir
        .join("hdd")
        .join("Partition1")
        .join("MarketplacePackages");
    let avatar_toc_dir = xenia_dir
        .join("systems")
        .join("17559")
        .join("_packages")
        .join("FFFE07DF00000002");
    fs::create_dir_all(&hdd_content).unwrap();
    fs::create_dir_all(&mkt_staging).unwrap();
    fs::create_dir_all(&avatar_toc_dir).unwrap();
    fs::write(xenia_dir.join("portable.txt"), b"").unwrap();
    let fake_exe = xenia_dir.join("xenia_canary.exe");
    fs::write(&fake_exe, b"MZfake").unwrap();

    // Stage a real synthetic STFS DLC package for Minecraft (584111F7) WITH embedded PNG thumbnail
    let dlc_bytes = build_synthetic_stfs_package(
        b"LIVE",
        XCONTENT_DLC,
        0x5841_11F7,
        0xCAFE_BABE,
        0x11,
        "Pacote de Texturas Natural",
        "Estudio Legal Teste",
        true,
    );
    let dlc_path = mkt_staging.join("584111F7_NATURAL_PACK");
    fs::write(&dlc_path, &dlc_bytes).unwrap();

    // Also stage a synthetic STFS 0x00009000 Avatar Item package in AvatarStorePackages
    let av_stfs_dir = xenia_dir
        .join("hdd")
        .join("Partition1")
        .join("AvatarStorePackages")
        .join("584111F7");
    fs::create_dir_all(&av_stfs_dir).unwrap();
    let av_bytes = build_synthetic_stfs_package(
        b"LIVE",
        XCONTENT_AVATAR_ITEM,
        0x5841_11F7,
        0x0000_0001,
        0x55,
        "Capacete de Diamante",
        "Estudio Legal Teste",
        true,
    );
    fs::write(av_stfs_dir.join("584111F700009001"), &av_bytes).unwrap();

    let (profile_id, profile_xuid, dlc_item_id) = {
        let db = DatabaseManager::open(&db_path).expect("open db");
        let services = AppServices::with_dirs(
            db,
            AdapterRegistry::with_default_adapters(),
            tmp.path().join("backups"),
            tmp.path().join("covers"),
        );
        services
            .configure_emulator_path("xenia-canary", &fake_exe.to_string_lossy())
            .expect("configure xenia");

        let prof = services
            .xbox_live_service()
            .create_profile(CreateXboxProfileRequest {
                gamertag: "MarketMaster".to_string(),
                custom_xuid: None,
                motto: None,
                bio: None,
                gamer_zone: None,
                subscription_state: Some(XboxSubscriptionState::VirtualGoldActive),
                provision_in_xenia: Some(false),
                set_active: Some(true),
                set_primary: Some(true),
            })
            .unwrap();

        let synced = services
            .xbox_connected_service()
            .sync_local_xbox360_packages()
            .expect("sync staged STFS packages");
        assert_eq!(synced, 1, "must auto-index the staged STFS DLC package");

        let port = services
            .xbox_connected_service()
            .local_api_port()
            .expect("http server running");
        let issued = services
            .xbox_connected_service()
            .issue_auth_token(&prof.id, "Phase C Integration", Some(1))
            .expect("issue bearer token");
        let auth_hdr = format!("Bearer {}", issued.bearer_token);

        // 1. Authentic Retail 17559 EPIX Root Marketplace XML (zero Microsoft URLs, zero bare '&')
        let (st_root, _, body_root) = http_call(
            port,
            "GET",
            "/api/v1/universal-live/epix/marketplace.xml",
            &[],
            None,
        );
        assert_eq!(st_root, 200);
        let xml_root = String::from_utf8_lossy(&body_root);
        assert!(xml_root.contains("epix://Template8HD.xur"));
        assert!(xml_root.contains("cat-avatar.xml"));
        assert!(xml_root.contains("cat-dlc.xml"));
        assert!(xml_root.contains("active-downloads.xml"));
        assert!(xml_root.contains("purchase-history.xml"));
        assert!(!xml_root.contains("xboxlive.com"));
        assert!(!xml_root.contains("microsoft.com"));
        assert!(!xml_root.contains(" & "));

        // 2. Honest empty state for Games category (ZERO fabricated commercial games!)
        let (st_empty, _, body_empty) = http_call(
            port,
            "GET",
            "/api/v1/universal-live/epix/marketplace/cat-games.xml",
            &[],
            None,
        );
        assert_eq!(st_empty, 200);
        let xml_empty = String::from_utf8_lossy(&body_empty);
        assert!(xml_empty.contains("Nenhum conteúdo disponível"));

        // 3. Populated DLC category + real STFS Product Detail page + real embedded STFS PNG thumbnail
        let (st_cat, _, body_cat) = http_call(
            port,
            "GET",
            "/api/v1/universal-live/epix/marketplace/cat-dlc.xml",
            &[],
            None,
        );
        assert_eq!(st_cat, 200);
        let xml_cat = String::from_utf8_lossy(&body_cat);
        assert!(xml_cat.contains("Pacote de Texturas Natural"));

        // Fetch catalog JSON via console API and verify metadata (Title ID, Media ID, Content ID, $0)
        let (st_api, _, body_api) = http_call(
            port,
            "GET",
            &format!("/api/v1/console/marketplace?xuid={}", prof.xuid),
            &[],
            None,
        );
        assert_eq!(st_api, 200);
        let api_json: serde_json::Value = serde_json::from_slice(&body_api).unwrap();
        assert_eq!(api_json["allFree"], true);
        assert_eq!(api_json["pricePoints"], 0);
        let dlc_item = api_json["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["title"] == "Pacote de Texturas Natural")
            .expect("staged DLC must appear in console marketplace API");
        let dlc_id = dlc_item["id"].as_str().unwrap().to_string();
        assert_eq!(dlc_item["titleIdHex"], "584111F7");
        assert_eq!(dlc_item["mediaIdHex"], "CAFEBABE");
        assert_eq!(dlc_item["stfsContentTypeHex"], "00000002");
        assert_eq!(dlc_item["pricePoints"], 0);

        // Verify real embedded STFS PNG thumbnail served by local loopback endpoint
        let (st_thumb, _, body_thumb) = http_call(
            port,
            "GET",
            &format!("/api/v1/universal-live/marketplace/thumb/{dlc_id}.png"),
            &[],
            None,
        );
        assert_eq!(st_thumb, 200);
        assert!(body_thumb.starts_with(b"\x89PNG\r\n\x1A\n"));
        assert!(body_thumb.windows(22).any(|w| w == b"SYNTHETIC_STFS_THUMB_O"));

        // Verify EPIX Product Detail XML
        let (st_det, _, body_det) = http_call(
            port,
            "GET",
            &format!("/api/v1/universal-live/epix/marketplace/item/{dlc_id}.xml"),
            &[],
            None,
        );
        assert_eq!(st_det, 200);
        let xml_det = String::from_utf8_lossy(&body_det);
        assert!(xml_det.contains("Pacote de Texturas Natural"));
        assert!(xml_det.contains("TID 584111F7"));
        assert!(xml_det.contains("Grátis (0 MSP)"));

        // Verify X-UCH-Trigger-Blade header on active-downloads.xml
        let (st_ad, head_ad, _) = http_call(
            port,
            "GET",
            "/api/v1/universal-live/epix/marketplace/active-downloads.xml",
            &[],
            None,
        );
        assert_eq!(st_ad, 200);
        assert!(head_ad.contains("X-UCH-Trigger-Blade: active-downloads"));

        // 4. Free $0 acquisition of DLC via console API -> verify charged=false, pricePoints=0
        let acq_payload = serde_json::json!({
            "xuid": prof.xuid,
            "itemId": dlc_id,
        })
        .to_string();
        let (st_acq, _, body_acq) = http_call(
            port,
            "POST",
            "/api/v1/console/marketplace/acquire",
            &[("Authorization", auth_hdr.as_str())],
            Some(&acq_payload),
        );
        assert_eq!(st_acq, 200);
        let acq_json: serde_json::Value = serde_json::from_slice(&body_acq).unwrap();
        assert_eq!(acq_json["pricePoints"], 0);
        assert_eq!(acq_json["charged"], false);
        assert_eq!(acq_json["item"]["ownedByActiveProfile"], true);

        // 5. Acquire Avatar STFS item through Avatar Store API -> MUST unify into Marketplace Purchase History!
        let (st_avcat, _, body_avcat) = http_call(
            port,
            "GET",
            &format!("/api/v1/console/avatar/store/catalog?xuid={}", prof.xuid),
            &[],
            None,
        );
        assert_eq!(st_avcat, 200);
        let avcat_json: serde_json::Value = serde_json::from_slice(&body_avcat).unwrap();
        let av_item = avcat_json["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["namePtBr"] == "Capacete de Diamante")
            .expect("staged STFS 0x00009000 avatar item must be in Avatar Store catalog");
        let offer_hex = av_item["offerIdHex"].as_str().unwrap();

        let av_acq_body = serde_json::json!({
            "xuid": prof.xuid,
            "offerIdHex": offer_hex,
        })
        .to_string();
        let (st_avacq, _, body_avacq) = http_call(
            port,
            "POST",
            "/api/v1/console/avatar/store/acquire",
            &[("Authorization", auth_hdr.as_str())],
            Some(&av_acq_body),
        );
        assert_eq!(st_avacq, 200);
        let avacq_json: serde_json::Value = serde_json::from_slice(&body_avacq).unwrap();
        assert_eq!(avacq_json["pricePoints"], 0);
        // Verify console response sanitizes host path into HDD:\Content\...
        let inst_path = avacq_json["installedStfsPath"].as_str().unwrap_or("");
        assert!(
            inst_path.starts_with("HDD:\\Content\\"),
            "console API must not leak raw host Windows path, got: {inst_path}"
        );

        // 6. Verify BOTH DLC & Avatar item appear in unified Purchase History AND in /xbos/history.asmx/Query!
        let (st_hist, _, body_hist) = http_call(
            port,
            "GET",
            &format!("/api/v1/console/marketplace/history?xuid={}", prof.xuid),
            &[("Authorization", auth_hdr.as_str())],
            None,
        );
        assert_eq!(st_hist, 200);
        let hist_json: serde_json::Value = serde_json::from_slice(&body_hist).unwrap();
        let entries = hist_json["entries"].as_array().unwrap();
        assert_eq!(entries.len(), 2, "must contain both Marketplace DLC and Avatar Store item");
        assert!(entries.iter().all(|e| e["pricePoints"] == 0));

        let (st_xbos, _, body_xbos) =
            http_call(port, "GET", "/xbos/history.asmx/Query", &[], None);
        assert_eq!(st_xbos, 200);
        assert!(String::from_utf8_lossy(&body_xbos).contains("<numItems>1</numItems>"));

        services.xbox_connected_service().shutdown_local_api();
        (prof.id, prof.xuid, dlc_id)
    };

    // 7. Cold Restart Persistence Check — reopen SQLite fresh from disk!
    let db2 = DatabaseManager::open(&db_path).expect("cold reopen db");
    let repo2 = XboxConnectedRepository::new(db2);
    let item_after = repo2
        .get_marketplace_item(&dlc_item_id, Some(&profile_id))
        .expect("item still in DB");
    assert!(
        item_after.owned_by_active_profile,
        "free acquisition entitlement must survive cold restart"
    );
    let hist_after = repo2
        .list_acquisitions(&profile_id)
        .expect("history after restart");
    assert_eq!(hist_after.len(), 2);
    assert!(hist_after.iter().all(|a| a.price_points == 0));
    assert!(!profile_xuid.is_empty());
}

#[test]
fn flaky_connection_drop_range_recovery_dedup_non_destructive_stfs_install_and_security() {
    let tmp = TempDir::new().expect("tempdir");
    let db_path = tmp.path().join("phase_c_downloads_security.db");
    let db = DatabaseManager::open(&db_path).expect("open db");
    let services = AppServices::with_dirs(
        db.clone(),
        AdapterRegistry::with_default_adapters(),
        tmp.path().join("backups"),
        tmp.path().join("covers"),
    );

    // Configure isolated synthetic Xenia with virtual HDD (`hdd/Partition1/Content`)
    let xenia_dir = tmp.path().join("xenia_hdd");
    let hdd_content = xenia_dir.join("hdd").join("Partition1").join("Content");
    fs::create_dir_all(&hdd_content).unwrap();
    fs::write(xenia_dir.join("portable.txt"), b"").unwrap();
    let fake_exe = xenia_dir.join("xenia_canary.exe");
    fs::write(&fake_exe, b"MZfake").unwrap();
    services
        .configure_emulator_path("xenia-canary", &fake_exe.to_string_lossy())
        .expect("configure xenia");

    let prof_a = services
        .xbox_live_service()
        .create_profile(CreateXboxProfileRequest {
            gamertag: "OwnerAlpha".to_string(),
            custom_xuid: None,
            motto: None,
            bio: None,
            gamer_zone: None,
            subscription_state: Some(XboxSubscriptionState::VirtualGoldActive),
            provision_in_xenia: Some(false),
            set_active: Some(true),
            set_primary: Some(true),
        })
        .unwrap();
    let prof_b = services
        .xbox_live_service()
        .create_profile(CreateXboxProfileRequest {
            gamertag: "OtherBeta".to_string(),
            custom_xuid: None,
            motto: None,
            bio: None,
            gamer_zone: None,
            subscription_state: Some(XboxSubscriptionState::VirtualGoldActive),
            provision_in_xenia: Some(false),
            set_active: Some(false),
            set_primary: Some(false),
        })
        .unwrap();

    // 1. Spawn a real flaky HTTP/1.1 server that drops TCP after 256 bytes on request #1,
    //    then honors `Range: bytes=256-` with `206 Partial Content` on request #2!
    let dlc_payload = build_synthetic_stfs_package(
        b"PIRS",
        XCONTENT_DLC,
        0x5841_11F7,
        0xDEAD_BEEF,
        0x22,
        "Expansao Flaky Range DLC",
        "Universal Legal",
        false,
    );
    let dlc_sha = sha256_hex(&dlc_payload);
    let payload_shared = Arc::new(dlc_payload.clone());
    let attempts = Arc::new(AtomicUsize::new(0));
    let flaky_listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind flaky server");
    let flaky_port = flaky_listener.local_addr().unwrap().port();
    let p_srv = Arc::clone(&payload_shared);
    let a_srv = Arc::clone(&attempts);
    thread::spawn(move || {
        for stream_res in flaky_listener.incoming().take(2) {
            let Ok(mut s) = stream_res else { break };
            let mut req_buf = [0u8; 2048];
            let n = s.read(&mut req_buf).unwrap_or(0);
            let req_str = String::from_utf8_lossy(&req_buf[..n]);
            let attempt = a_srv.fetch_add(1, Ordering::SeqCst);
            let total = p_srv.len();
            if attempt == 0 {
                // Advertise full Content-Length, send only 256 bytes, and forcibly drop connection!
                let hdr = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n"
                );
                let _ = s.write_all(hdr.as_bytes());
                let _ = s.write_all(&p_srv[..256]);
                let _ = s.flush();
                drop(s);
            } else {
                // Parse Range: bytes=<start>-
                let start = req_str
                    .lines()
                    .find(|l| l.to_ascii_lowercase().starts_with("range:"))
                    .and_then(|l| l.split("bytes=").nth(1))
                    .and_then(|r| r.split('-').next())
                    .and_then(|n| n.trim().parse::<usize>().ok())
                    .unwrap_or(0);
                let slice = &p_srv[start..];
                let end_inc = total - 1;
                let hdr = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{end_inc}/{total}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                    slice.len()
                );
                let _ = s.write_all(hdr.as_bytes());
                let _ = s.write_all(slice);
                let _ = s.flush();
            }
        }
    });

    let flaky_item = services
        .xbox_connected_service()
        .register_marketplace_item(RegisterMarketplaceItemRequest {
            slug: "flaky-dlc-range".to_string(),
            title: "Expansao Flaky Range DLC".to_string(),
            subtitle: Some("Teste de recuperacao de queda TCP".to_string()),
            description: None,
            publisher: Some("Universal Legal".to_string()),
            content_type: MarketplaceContentType::Dlc,
            category: Some("Expansões & DLC".to_string()),
            title_id_hex: Some("584111F7".to_string()),
            version: Some("1.0.42.0".to_string()),
            sha256_expected: Some(dlc_sha.clone()),
            download_url: format!("http://127.0.0.1:{flaky_port}/flaky.pirs"),
            xenia_compatibility_note: None,
            install_target_kind: "xenia_content_package".to_string(),
        })
        .expect("register flaky http dlc");

    // Attempt 1 fails mid-stream after 256 bytes, preserving .part for recovery!
    let err = services
        .xbox_connected_service()
        .start_download(&prof_a.id, &flaky_item.id)
        .expect_err("mid-stream TCP drop must fail first pass");
    assert!(err.to_string().contains("conexão interrompida"));

    let dls_after_drop = services
        .xbox_connected_service()
        .list_downloads(Some(&prof_a.id))
        .unwrap();
    let dropped_dl = dls_after_drop
        .iter()
        .find(|d| d.marketplace_item_id == flaky_item.id)
        .expect("failed download record must exist");
    assert_eq!(dropped_dl.status, DownloadStatus::Failed);
    assert_eq!(dropped_dl.bytes_downloaded, 256);
    assert!(Path::new(&dropped_dl.local_temp_path).is_file());

    // Attempt 2: Resume recovers via HTTP Range 206, verifies SHA-256, and completes!
    let recovered = services
        .xbox_connected_service()
        .resume_download(&dropped_dl.id)
        .expect("resume after TCP drop must succeed via Range 206");
    assert_eq!(recovered.status, DownloadStatus::Completed);
    assert_eq!(recovered.attempt_count, 2);
    assert!(recovered.integrity_verified);
    assert_eq!(recovered.actual_sha256.as_deref(), Some(dlc_sha.as_str()));

    // Install verified STFS DLC onto virtual Xbox 360 HDD -> MUST land in
    // `hdd/Partition1/Content/0000000000000000/584111F7/00000002/<ContentID>` byte-for-byte!
    let installed_dlc = services
        .xbox_connected_service()
        .install_download(&recovered.id)
        .expect("install verified STFS DLC");
    assert_eq!(installed_dlc.status, DownloadStatus::Installed);
    let inst_path = Path::new(installed_dlc.installed_path.as_deref().unwrap());
    assert!(
        inst_path
            .to_string_lossy()
            .contains("0000000000000000\\584111F7\\00000002\\")
            || inst_path
                .to_string_lossy()
                .contains("0000000000000000/584111F7/00000002/"),
        "DLC must install into authentic Xbox 360 00000002 HDD folder, got: {}",
        inst_path.display()
    );
    assert_eq!(
        fs::read(inst_path).unwrap(),
        dlc_payload,
        "STFS package bytes must be preserved byte-for-byte without modification"
    );
    let re_inspected = inspect_xbox_package_file(inst_path).expect("valid installed STFS");
    assert_eq!(re_inspected.content_type_hex, "00000002");
    assert_eq!(re_inspected.title_id_hex.as_deref(), Some("584111F7"));
    assert_eq!(re_inspected.media_id_hex.as_deref(), Some("DEADBEEF"));
    // Verify filename preserved authentic 40-hex Content ID (not blindly renamed to .pkg!)
    assert_eq!(
        inst_path.file_name().unwrap().to_string_lossy(),
        re_inspected.content_id_hex
    );

    // 2. Also test authentic Xbox 360 Theme (00030000) & Title Update (000B0000) preservation of original filename
    let theme_bytes = build_synthetic_stfs_package(
        b"CON ",
        XCONTENT_THEME,
        0x5841_11F7,
        0,
        0x33,
        "Tema Minecraft Oficial Local",
        "Usuario Legal",
        false,
    );
    let theme_src = tmp.path().join("584111F7_THEME_ORIG");
    fs::write(&theme_src, &theme_bytes).unwrap();
    let theme_item = services
        .xbox_connected_service()
        .register_marketplace_item(RegisterMarketplaceItemRequest {
            slug: "mc-theme-stfs".to_string(),
            title: "Tema Minecraft Oficial Local".to_string(),
            subtitle: None,
            description: None,
            publisher: None,
            content_type: MarketplaceContentType::Theme,
            category: Some("Temas".to_string()),
            title_id_hex: None, // auto-extracted from STFS!
            version: None,
            sha256_expected: None,
            download_url: theme_src.to_string_lossy().to_string(),
            xenia_compatibility_note: None,
            install_target_kind: "xenia_content_package".to_string(),
        })
        .unwrap();
    assert_eq!(theme_item.title_id_hex.as_deref(), Some("584111F7"));
    assert_eq!(theme_item.stfs_content_type_hex.as_deref(), Some("00030000"));
    assert_eq!(
        theme_item.original_filename.as_deref(),
        Some("584111F7_THEME_ORIG")
    );
    let theme_dl = services
        .xbox_connected_service()
        .start_download(&prof_a.id, &theme_item.id)
        .unwrap();
    let theme_inst = services
        .xbox_connected_service()
        .install_download(&theme_dl.id)
        .unwrap();
    let theme_dest = Path::new(theme_inst.installed_path.as_deref().unwrap());
    assert!(
        theme_dest
            .to_string_lossy()
            .ends_with("00030000\\584111F7_THEME_ORIG")
            || theme_dest
                .to_string_lossy()
                .ends_with("00030000/584111F7_THEME_ORIG"),
        "Theme STFS must preserve original filename in 00030000 folder: {}",
        theme_dest.display()
    );

    // 3. Duplicate prevention + Cancel cleanup + Interrupted startup recovery
    let tu_bytes = build_synthetic_stfs_package(
        b"PIRS",
        XCONTENT_TITLE_UPDATE,
        0x5841_11F7,
        0x1111_2222,
        0x44,
        "TU_Test_Dedup",
        "Legal",
        false,
    );
    let tu_src = tmp.path().join("tu00000001_00000000");
    fs::write(&tu_src, &tu_bytes).unwrap();
    let tu_item = services
        .xbox_connected_service()
        .register_marketplace_item(RegisterMarketplaceItemRequest {
            slug: "tu-dedup-test".to_string(),
            title: "TU Dedup Test".to_string(),
            subtitle: None,
            description: None,
            publisher: None,
            content_type: MarketplaceContentType::TitleUpdate,
            category: Some("Title Updates".to_string()),
            title_id_hex: Some("584111F7".to_string()),
            version: None,
            sha256_expected: None,
            download_url: tu_src.to_string_lossy().to_string(),
            xenia_compatibility_note: None,
            install_target_kind: "xenia_title_update".to_string(),
        })
        .unwrap();
    let p1 = services
        .xbox_connected_service()
        .start_download_with_limit(&prof_a.id, &tu_item.id, Some(1024))
        .unwrap();
    assert_eq!(p1.status, DownloadStatus::Paused);
    // Starting again for same (profile, item) MUST reuse existing download ID (no duplicate!)
    let p2 = services
        .xbox_connected_service()
        .start_download_with_limit(&prof_a.id, &tu_item.id, Some(1024))
        .unwrap();
    assert_eq!(p1.id, p2.id, "duplicate download must reuse active download row");
    assert_eq!(p2.bytes_downloaded, 2048);

    // Simulate abrupt shutdown mid-download -> startup recovery transitions cleanly to Paused
    let repo = XboxConnectedRepository::new(db);
    repo.mark_download_status(&p2.id, DownloadStatus::Downloading, None)
        .unwrap();
    let recovered_count = repo.recover_interrupted_downloads().unwrap();
    assert_eq!(recovered_count, 1);
    let after_rec = repo.get_download(&p2.id).unwrap();
    assert_eq!(after_rec.status, DownloadStatus::Paused);

    // Cancel removes .part file cleanly
    let cancelled = services
        .xbox_connected_service()
        .cancel_download(&p2.id)
        .unwrap();
    assert_eq!(cancelled.status, DownloadStatus::Cancelled);
    assert!(!Path::new(&cancelled.local_temp_path).exists());

    // 4. Security & Access Control: Auth + Cross-profile 403 + Path Traversal rejection!
    let port = services
        .xbox_connected_service()
        .local_api_port()
        .expect("api port");
    let tok_a = services
        .xbox_connected_service()
        .issue_auth_token(&prof_a.id, "Console-A", Some(7))
        .unwrap();
    let auth_a = format!("Bearer {}", tok_a.bearer_token);

    // Cross-profile acquire (Token A trying to mutate Profile B) -> 403 Forbidden!
    let hijack_body = serde_json::json!({
        "xuid": prof_b.xuid,
        "itemId": theme_item.id,
    })
    .to_string();
    let (st_403, _, _) = http_call(
        port,
        "POST",
        "/api/v1/console/marketplace/acquire",
        &[("Authorization", &auth_a)],
        Some(&hijack_body),
    );
    assert_eq!(
        st_403, 403,
        "Bearer token for Profile A must receive 403 Forbidden when mutating Profile B"
    );

    // Invalid Bearer token -> 401 Unauthorized
    let (st_401, _, _) = http_call(
        port,
        "GET",
        "/api/v1/console/marketplace/history",
        &[("Authorization", "Bearer uch_xl_invalid_token")],
        None,
    );
    assert_eq!(st_401, 401);

    // Path traversal / arbitrary file read attempts -> strictly rejected (400/404)
    for evil in [
        "/api/v1/marketplace/files/..%2f..%2fCargo.toml",
        "/api/v1/marketplace/files/../../Windows/win.ini",
        "/api/v1/console/marketplace/item/..%5csecret",
    ] {
        let (st_evil, _, _) = http_call(port, "GET", evil, &[], None);
        assert!(
            st_evil == 400 || st_evil == 404,
            "path traversal '{evil}' must be rejected with 400/404, got {st_evil}"
        );
    }

    // Valid authorized local STFS file download over HTTP Range 206 via /api/v1/marketplace/files/<slug>
    let (st_206, head_206, body_206) = http_call(
        port,
        "GET",
        "/api/v1/marketplace/files/mc-theme-stfs",
        &[("Range", "bytes=0-63")],
        None,
    );
    assert_eq!(st_206, 206);
    assert!(head_206.contains("Content-Range: bytes 0-63/"));
    assert_eq!(body_206.len(), 64);
    assert_eq!(&body_206[0..4], b"CON ");

    services.xbox_connected_service().shutdown_local_api();
}

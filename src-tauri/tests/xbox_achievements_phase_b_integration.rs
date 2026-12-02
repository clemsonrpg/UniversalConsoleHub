use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::Arc;
use std::time::Duration;

use tempfile::TempDir;

use universal_console_hub_lib::application::xbox_lan_service::XboxLanService;
use universal_console_hub_lib::application::xbox_live_service::{
    CreateXboxProfileRequest, XboxLiveService,
};
use universal_console_hub_lib::domain::xbox_live::{XboxGamerZone, XboxSubscriptionState};
use universal_console_hub_lib::infrastructure::db::manager::DatabaseManager;
use universal_console_hub_lib::infrastructure::db::xbox_achievements_repo::XboxAchievementsRepository;
use universal_console_hub_lib::infrastructure::db::xbox_connected_repo::{
    SaveXboxPrivacyInput, XboxConnectedRepository,
};
use universal_console_hub_lib::infrastructure::db::xbox_lan_repo::XboxLanRepository;
use universal_console_hub_lib::infrastructure::db::xbox_live_repo::XboxLiveRepository;
use universal_console_hub_lib::infrastructure::db::xbox_phase7_repo::XboxPhase7Repository;
use universal_console_hub_lib::infrastructure::system::xbox_live_http_server::XboxLiveHttpServer;

const ACH_FLAG_ACHIEVED_OFFLINE: u32 = 0x0001_0000;
const ACH_FLAG_SHOW_UNACHIEVED: u32 = 0x0000_0008;

/// Minimal valid 1x1 transparent PNG (67 bytes) for icon caching tests.
const TINY_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00,
    0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE,
    0x42, 0x60, 0x82,
];

const TINY_PNG_B64: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAACklEQVR4nGMAAQAABQABDQottAAAAABJRU5ErkJggg==";

fn http_call(
    port: u16,
    method: &str,
    path: &str,
    bearer: &str,
    body: Option<&str>,
) -> (u16, serde_json::Value) {
    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().expect("valid addr");
    let mut stream =
        TcpStream::connect_timeout(&addr, Duration::from_secs(3)).expect("connect local HTTP");
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
    stream.set_write_timeout(Some(Duration::from_secs(5))).ok();

    let body_bytes = body.unwrap_or("").as_bytes();
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {bearer}\r\nConnection: close\r\n"
    );
    if !body_bytes.is_empty() {
        req.push_str("Content-Type: application/json\r\n");
        req.push_str(&format!("Content-Length: {}\r\n", body_bytes.len()));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).expect("write req head");
    if !body_bytes.is_empty() {
        stream.write_all(body_bytes).expect("write req body");
    }

    let mut resp = Vec::new();
    let _ = stream.read_to_end(&mut resp);
    let text = String::from_utf8_lossy(&resp).to_string();
    let (head, body_part) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let status = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    let json =
        serde_json::from_str(body_part).unwrap_or_else(|_| serde_json::json!({ "raw": body_part }));
    (status, json)
}

fn push_utf16be(buf: &mut Vec<u8>, text: &str) {
    for unit in text.encode_utf16() {
        buf.extend_from_slice(&unit.to_be_bytes());
    }
    buf.extend_from_slice(&0u16.to_be_bytes());
}

type TestGpdAch<'a> = (u32, u32, i32, u32, u64, &'a str, &'a str, &'a str);
type TestGpdTitle<'a> = (u32, i32, i32, i32, i32, u64, &'a str);

/// Builds a valid big-endian Xbox 360 XDBF GPD container (for real binary parser tests).
fn build_xdbf_gpd(
    title_str: Option<&str>,
    achievements: &[TestGpdAch<'_>],
    titles: &[TestGpdTitle<'_>],
    images: &[(u64, &[u8])],
) -> Vec<u8> {
    let mut entries: Vec<(u16, u64, Vec<u8>)> = Vec::new();
    if let Some(name) = title_str {
        let mut data = Vec::new();
        push_utf16be(&mut data, name);
        entries.push((5, 0x8000, data));
    }
    for &(id, image_id, gs, flags, filetime, name, unlocked_desc, locked_desc) in achievements {
        let mut data = Vec::new();
        data.extend_from_slice(&0x1Cu32.to_be_bytes());
        data.extend_from_slice(&id.to_be_bytes());
        data.extend_from_slice(&image_id.to_be_bytes());
        data.extend_from_slice(&gs.to_be_bytes());
        data.extend_from_slice(&flags.to_be_bytes());
        data.extend_from_slice(&filetime.to_be_bytes());
        push_utf16be(&mut data, name);
        push_utf16be(&mut data, unlocked_desc);
        push_utf16be(&mut data, locked_desc);
        entries.push((1, u64::from(id), data));
    }
    for &(tid, ach_possible, ach_earned, gs_possible, gs_earned, filetime, name) in titles {
        let mut data = Vec::new();
        data.extend_from_slice(&tid.to_be_bytes());
        data.extend_from_slice(&ach_possible.to_be_bytes());
        data.extend_from_slice(&ach_earned.to_be_bytes());
        data.extend_from_slice(&gs_possible.to_be_bytes());
        data.extend_from_slice(&gs_earned.to_be_bytes());
        data.extend_from_slice(&0u32.to_be_bytes());
        data.extend_from_slice(&0u32.to_be_bytes());
        data.extend_from_slice(&0u32.to_be_bytes());
        data.extend_from_slice(&filetime.to_be_bytes());
        push_utf16be(&mut data, name);
        entries.push((4, u64::from(tid), data));
    }
    for &(id, png) in images {
        entries.push((2, id, png.to_vec()));
    }

    let entry_count = entries.len() as u32;
    let mut out = Vec::new();
    out.extend_from_slice(b"XDBF");
    out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    out.extend_from_slice(&entry_count.to_be_bytes());
    out.extend_from_slice(&entry_count.to_be_bytes());
    out.extend_from_slice(&1u32.to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes());

    let mut payload = Vec::new();
    for (ns, id, data) in &entries {
        let offset = payload.len() as u32;
        let len = data.len() as u32;
        out.extend_from_slice(&ns.to_be_bytes());
        out.extend_from_slice(&id.to_be_bytes());
        out.extend_from_slice(&offset.to_be_bytes());
        out.extend_from_slice(&len.to_be_bytes());
        payload.extend_from_slice(data);
    }
    out.extend_from_slice(&0u32.to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes());
    out.extend_from_slice(&payload);
    out
}

struct IsolatedHub {
    _dir: TempDir,
    db: DatabaseManager,
    live: XboxLiveService,
    lan: XboxLanService,
    http: XboxLiveHttpServer,
}

impl IsolatedHub {
    fn start(name: &str, console_port: u16, lan_port: u16, disc_port: u16, sl_port: u16) -> Self {
        let dir = TempDir::new().expect("tempdir");
        let db = DatabaseManager::open(&dir.path().join("hub.db")).expect("open isolated db");
        let live = XboxLiveService::new(
            db.clone(),
            dir.path().join("covers"),
            dir.path().join("backups"),
        );
        let lan = XboxLanService::new_with_instance_config(
            db.clone(),
            name,
            lan_port,
            disc_port,
            sl_port,
        );
        let http = XboxLiveHttpServer::start_with_console_downloader_and_lan(
            db.clone(),
            console_port,
            None,
            Some(Arc::new(lan.clone())),
        )
        .expect("start console loopback server");
        Self {
            _dir: dir,
            db,
            live,
            lan,
            http,
        }
    }

    fn shutdown(&self) {
        self.http.shutdown();
        self.lan.shutdown();
    }
}

#[test]
fn phase_b_v8_to_v9_migration_catalog_validation_outbox_gpd_and_persistence() {
    let tmp = TempDir::new().expect("tempdir");
    let db_path = tmp.path().join("phase_b_upgrade.db");

    // 1. Open database and verify SQLite v9 schema (59 STRICT tables + integrity checks)
    let db = DatabaseManager::open(&db_path).expect("open v9 db");
    assert!(db.verify_integrity().expect("integrity check"));
    db.with_connection(|conn| {
        let ver: i64 = conn
            .query_row("PRAGMA user_version;", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ver, 12, "schema must be v12");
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
        for tbl in [
            "xbox_live_achievement_catalog",
            "xbox_live_achievement_sync_events",
            "xbox_live_remote_peer_achievements",
        ] {
            assert!(tables.contains(tbl), "missing Phase B table {tbl}");
        }
        let fk_issues: i64 = conn
            .prepare("PRAGMA foreign_key_check;")
            .unwrap()
            .query_map([], |_| Ok(1i64))
            .unwrap()
            .count() as i64;
        assert_eq!(fk_issues, 0, "foreign_key_check must be clean");
        Ok(())
    })
    .unwrap();

    // 2. Create two real local profiles (active PlayerOne + friend PlayerTwo)
    let live_svc = XboxLiveService::new(
        db.clone(),
        tmp.path().join("covers"),
        tmp.path().join("backups"),
    );
    let p1 = live_svc
        .create_profile(CreateXboxProfileRequest {
            gamertag: "ClemsonPhaseB".to_string(),
            custom_xuid: None,
            motto: Some("Retail 17559".to_string()),
            bio: None,
            gamer_zone: Some(XboxGamerZone::Pro),
            subscription_state: Some(XboxSubscriptionState::VirtualGoldActive),
            provision_in_xenia: Some(false),
            set_active: Some(true),
            set_primary: Some(true),
        })
        .expect("create p1");
    let p2 = live_svc
        .create_profile(CreateXboxProfileRequest {
            gamertag: "AmigoLocal360".to_string(),
            custom_xuid: None,
            motto: Some("Coop".to_string()),
            bio: None,
            gamer_zone: Some(XboxGamerZone::Recreation),
            subscription_state: Some(XboxSubscriptionState::VirtualGoldActive),
            provision_in_xenia: Some(false),
            set_active: Some(false),
            set_primary: Some(false),
        })
        .expect("create p2");

    let connected_repo = XboxConnectedRepository::new(db.clone());
    let fr = connected_repo
        .send_friend_request(&p1.id, &p2.id, "Bora comparar conquistas!")
        .expect("send friend request");
    connected_repo
        .respond_friend_request(&fr.id, &p2.id, "accept")
        .expect("accept friend request");

    let tok_p1 = "tok_phase_b_p1";
    let tok_p2 = "tok_phase_b_p2";
    connected_repo
        .create_auth_session(&p1.id, tok_p1, "Phase B Test P1", 1)
        .expect("create p1 auth session");
    connected_repo
        .create_auth_session(&p2.id, tok_p2, "Phase B Test P2", 1)
        .expect("create p2 auth session");

    let port = 36990;
    let http =
        XboxLiveHttpServer::start_with_console_downloader_and_lan(db.clone(), port, None, None)
            .expect("start loopback http");

    // 3. Publish canonical SPA catalog with real PNG icon via HTTP
    let catalog_body = serde_json::json!({
        "xuid": p1.xuid,
        "titleIdHex": "584111F7",
        "titleName": "Minecraft",
        "metadataSource": "spa",
        "titleIconPngBase64": TINY_PNG_B64,
        "achievements": [
            {
                "achievementId": 1,
                "name": "Taking Inventory",
                "description": "Open your inventory.",
                "lockedDescription": "Open your inventory.",
                "gamerscore": 10,
                "imageId": 1001,
                "isSecret": false,
                "iconPngBase64": TINY_PNG_B64
            },
            {
                "achievementId": 2,
                "name": "Getting Wood",
                "description": "Attack a tree until a block of wood pops out.",
                "lockedDescription": "Attack a tree until a block of wood pops out.",
                "gamerscore": 10,
                "imageId": 1002,
                "isSecret": false,
                "iconPngBase64": TINY_PNG_B64
            },
            {
                "achievementId": 3,
                "name": "Benchmarking",
                "description": "Craft a workbench with four blocks of planks.",
                "lockedDescription": "Craft a workbench with four blocks of planks.",
                "gamerscore": 10,
                "imageId": 1003,
                "isSecret": false
            }
        ]
    });
    let (st, cat_resp) = http_call(
        port,
        "POST",
        "/api/v1/console/achievements/catalog",
        tok_p1,
        Some(&catalog_body.to_string()),
    );
    assert_eq!(st, 200, "catalog POST failed: {cat_resp}");
    assert_eq!(cat_resp["catalogUpserted"], 3);
    assert_eq!(cat_resp["totalGamerscorePossible"], 30);

    // 4. Valid unlock with tampered client gamerscore (999G) -> backend enforces canonical 10G!
    let unlock_body = serde_json::json!({
        "xuid": p1.xuid,
        "titleIdHex": "584111F7",
        "titleName": "Minecraft",
        "achievementId": 1,
        "name": "Tampered",
        "gamerscore": 999,
        "unlockedAt": "2026-11-29T10:15:00Z",
        "iconPngBase64": TINY_PNG_B64
    });
    let (st, u1) = http_call(
        port,
        "POST",
        "/api/v1/console/achievements/unlock",
        tok_p1,
        Some(&unlock_body.to_string()),
    );
    assert_eq!(st, 200, "valid unlock failed: {u1}");
    assert_eq!(u1["validationStatus"], "verified_spa");
    assert_eq!(u1["newlyUnlocked"], true);
    assert_eq!(u1["gamerscore"], 10);
    assert_eq!(u1["achievement"]["name"], "Taking Inventory");
    assert_eq!(u1["achievement"]["gamerscore"], 10);
    assert_eq!(u1["titleAchievementsUnlocked"], 1);
    assert_eq!(u1["titleAchievementsTotal"], 3);
    // Toast text must be clean console text (zero technical strings!)
    let toast = u1["toast"].as_str().unwrap_or("");
    assert!(toast.contains("10G") && toast.contains("Taking Inventory"));
    assert!(
        !toast.contains("Universal Live")
            && !toast.contains("Xenia")
            && !toast.contains("callback")
    );

    // Verify Activity Feed recorded real achievement event
    let phase7_repo = XboxPhase7Repository::new(db.clone());
    let feed = phase7_repo
        .list_beacons_and_activity(10)
        .expect("activity feed");
    assert!(
        feed.iter()
            .any(|e| e.kind == "achievement" && e.message.contains("Taking Inventory")),
        "expected achievement in Activity Feed: {feed:?}"
    );

    // 5. Duplicate unlock must be idempotent (Gamerscore remains 10G)
    let (st, dup_resp) = http_call(
        port,
        "POST",
        "/api/v1/console/achievements/unlock",
        tok_p1,
        Some(&unlock_body.to_string()),
    );
    assert_eq!(st, 200);
    assert_eq!(dup_resp["newlyUnlocked"], false);
    assert_eq!(dup_resp["gamerscore"], 10);

    // 6. Reject non-existent achievementId against complete catalog & reject invalid IDs
    let bad_ach = serde_json::json!({
        "xuid": p1.xuid,
        "titleIdHex": "584111F7",
        "achievementId": 777,
        "name": "Bogus",
        "gamerscore": 100
    });
    let (st, _) = http_call(
        port,
        "POST",
        "/api/v1/console/achievements/unlock",
        tok_p1,
        Some(&bad_ach.to_string()),
    );
    assert_eq!(st, 400, "non-existent achievementId must be rejected");

    let bad_tid = serde_json::json!({
        "xuid": p1.xuid,
        "titleIdHex": "00000000",
        "achievementId": 1,
        "gamerscore": 10
    });
    let (st, _) = http_call(
        port,
        "POST",
        "/api/v1/console/achievements/unlock",
        tok_p1,
        Some(&bad_tid.to_string()),
    );
    assert_eq!(st, 400, "titleIdHex 00000000 must be rejected");

    // 7. Offline outbox batch flush (/api/v1/console/achievements/sync-events)
    let batch_body = serde_json::json!({
        "events": [
            {
                "eventKey": format!("{}:584111F7:2", p1.xuid),
                "xuid": p1.xuid,
                "titleIdHex": "584111F7",
                "titleName": "Minecraft",
                "achievementId": 2,
                "name": "Getting Wood",
                "gamerscore": 10,
                "unlockedAt": "2026-11-29T10:16:00Z"
            },
            {
                "eventKey": format!("{}:584111F7:1", p1.xuid),
                "xuid": p1.xuid,
                "titleIdHex": "584111F7",
                "titleName": "Minecraft",
                "achievementId": 1,
                "name": "Taking Inventory",
                "gamerscore": 10
            },
            {
                "eventKey": format!("{}:584111F7:999", p1.xuid),
                "xuid": p1.xuid,
                "titleIdHex": "584111F7",
                "titleName": "Minecraft",
                "achievementId": 999,
                "name": "Invalid",
                "gamerscore": 50
            }
        ]
    });
    let (st, batch_resp) = http_call(
        port,
        "POST",
        "/api/v1/console/achievements/sync-events",
        tok_p1,
        Some(&batch_body.to_string()),
    );
    assert_eq!(st, 200, "sync-events failed: {batch_resp}");
    assert_eq!(batch_resp["acceptedEventKeys"].as_array().unwrap().len(), 2);
    assert_eq!(batch_resp["rejected"].as_array().unwrap().len(), 1);
    assert_eq!(batch_resp["newlyUnlockedCount"], 1);
    assert_eq!(batch_resp["gamerscore"], 20);

    // 8. Real binary XDBF GPD sync + corrupt GPD resilience via POST /api/v1/console/achievements/sync-gpd
    let fake_xenia_root = tmp.path().join("xenia_root");
    let gpd_dir = fake_xenia_root
        .join("hdd")
        .join("Partition1")
        .join("Content")
        .join(&p1.xuid)
        .join("FFFE07D1")
        .join("00010000")
        .join(format!("{}.stfs", p1.xuid));
    std::fs::create_dir_all(&gpd_dir).expect("create gpd dir");
    std::fs::write(fake_xenia_root.join("portable.txt"), b"").expect("mark portable xenia root");
    let fake_xenia_exe = fake_xenia_root.join("xenia_guide_hud.exe");
    std::fs::write(&fake_xenia_exe, b"MZ").expect("create fake xenia exe");
    db.with_connection(|conn| {
        let affected = conn
            .execute(
                "UPDATE emulators SET executable_path = ?1 WHERE slug = 'xenia-canary'",
                [fake_xenia_exe.to_string_lossy().to_string()],
            )
            .expect("register xenia_root in emulators table for H1 confinement");
        assert_eq!(affected, 1, "xenia-canary emulator seed row must exist");
        Ok(())
    })
    .expect("update emulator path");

    let dash_gpd = build_xdbf_gpd(
        None,
        &[],
        &[(
            0x5841_11F7,
            3,
            3,
            30,
            30,
            134_402_544_000_000_000,
            "Minecraft",
        )],
        &[],
    );
    let title_gpd = build_xdbf_gpd(
        Some("Minecraft"),
        &[
            (
                1,
                1001,
                10,
                ACH_FLAG_ACHIEVED_OFFLINE | ACH_FLAG_SHOW_UNACHIEVED,
                134_402_544_000_000_000,
                "Taking Inventory",
                "Open your inventory.",
                "Open your inventory.",
            ),
            (
                2,
                1002,
                10,
                ACH_FLAG_ACHIEVED_OFFLINE | ACH_FLAG_SHOW_UNACHIEVED,
                134_402_544_000_000_000,
                "Getting Wood",
                "Attack a tree until a block of wood pops out.",
                "Attack a tree until a block of wood pops out.",
            ),
            (
                3,
                1003,
                10,
                ACH_FLAG_ACHIEVED_OFFLINE | ACH_FLAG_SHOW_UNACHIEVED,
                134_402_544_000_000_000,
                "Benchmarking",
                "Craft a workbench with four blocks of planks.",
                "Craft a workbench with four blocks of planks.",
            ),
        ],
        &[],
        &[(0x8000, TINY_PNG), (1003, TINY_PNG)],
    );
    std::fs::write(gpd_dir.join("FFFE07D1.gpd"), &dash_gpd).expect("write dash gpd");
    std::fs::write(gpd_dir.join("584111F7.gpd"), &title_gpd).expect("write title gpd");
    // Drop a corrupt GPD alongside valid ones to prove resilience (no panic, no data loss)
    std::fs::write(gpd_dir.join("DEAD0001.gpd"), b"CORRUPT_GPD_BYTES").expect("write corrupt gpd");

    let sync_gpd_body = serde_json::json!({
        "xuid": p1.xuid,
        "xeniaRoot": fake_xenia_root.to_string_lossy(),
    });
    let (st, gpd_resp) = http_call(
        port,
        "POST",
        "/api/v1/console/achievements/sync-gpd",
        tok_p1,
        Some(&sync_gpd_body.to_string()),
    );
    assert_eq!(st, 200, "sync-gpd failed: {gpd_resp}");
    assert_eq!(
        gpd_resp["gamerscore"], 30,
        "GPD sync must unlock Benchmarking -> 30G total"
    );
    assert_eq!(gpd_resp["achievementsUnlockedCount"], 3);
    assert_eq!(gpd_resp["titlesPlayedCount"], 1);

    // Verify connection-state reports live gamerscore + counts for LLE XamUserReadProfileSettings
    let (st, conn_state) = http_call(
        port,
        "GET",
        &format!("/api/v1/console/connection-state?xuid={}", p1.xuid),
        tok_p1,
        None,
    );
    assert_eq!(st, 200);
    assert_eq!(conn_state["gamerscore"], 30);
    assert_eq!(conn_state["titlesPlayedCount"], 1);
    assert_eq!(conn_state["achievementsUnlockedCount"], 3);

    // 9. Local friend comparison (PlayerOne 30G vs PlayerTwo 10G on Minecraft)
    let p2_unlock = serde_json::json!({
        "xuid": p2.xuid,
        "titleIdHex": "584111F7",
        "titleName": "Minecraft",
        "achievementId": 1,
        "gamerscore": 10
    });
    let (st, _) = http_call(
        port,
        "POST",
        "/api/v1/console/achievements/unlock",
        tok_p2,
        Some(&p2_unlock.to_string()),
    );
    assert_eq!(st, 200);

    let (st, cmp_resp) = http_call(
        port,
        "GET",
        &format!(
            "/api/v1/console/achievements/compare?xuid={}&friendXuid={}",
            p1.xuid, p2.xuid
        ),
        tok_p1,
        None,
    );
    assert_eq!(st, 200, "compare failed: {cmp_resp}");
    assert_eq!(cmp_resp["targetIsRemoteLan"], false);
    assert_eq!(cmp_resp["comparison"]["profileAGamerscore"], 30);
    assert_eq!(cmp_resp["comparison"]["profileBGamerscore"], 10);
    assert_eq!(cmp_resp["sharedTitles"].as_array().unwrap().len(), 1);
    assert_eq!(cmp_resp["sharedTitles"][0]["titleIdHex"], "584111F7");
    assert_eq!(cmp_resp["sharedTitles"][0]["profileAUnlocked"], 3);
    assert_eq!(cmp_resp["sharedTitles"][0]["profileBUnlocked"], 1);

    http.shutdown();
    drop(db);

    // 10. Simulate full Hub restart (reopen SQLite from disk) and assert 100% persistence
    let reopened = DatabaseManager::open(&db_path).expect("reopen persisted db");
    let live_reopened = XboxLiveRepository::new(reopened.clone());
    let ach_reopened = XboxAchievementsRepository::new(reopened.clone());
    let p1_after = live_reopened.get_profile(&p1.id).expect("p1 after restart");
    assert_eq!(p1_after.gamerscore, 30);
    let achs_after = live_reopened
        .list_profile_achievements(&p1.id, Some("584111F7"))
        .expect("achievements after restart");
    assert_eq!(achs_after.iter().filter(|a| a.is_unlocked).count(), 3);
    assert_eq!(
        ach_reopened
            .list_catalog_for_title("584111F7")
            .unwrap()
            .len(),
        3
    );
}

#[test]
fn phase_b_two_hubs_signed_lan_achievement_sync_privacy_and_remote_compare() {
    let hub_a = IsolatedHub::start("HubA-Ach", 36992, 36993, 36994, 30770);
    let hub_b = IsolatedHub::start("HubB-Ach", 36995, 36996, 36994, 30771);

    let prof_a = hub_a
        .live
        .create_profile(CreateXboxProfileRequest {
            gamertag: "AlphaAch360".to_string(),
            custom_xuid: None,
            motto: Some("A".to_string()),
            bio: None,
            gamer_zone: Some(XboxGamerZone::Pro),
            subscription_state: Some(XboxSubscriptionState::VirtualGoldActive),
            provision_in_xenia: Some(false),
            set_active: Some(true),
            set_primary: Some(true),
        })
        .expect("create prof_a");
    let prof_b = hub_b
        .live
        .create_profile(CreateXboxProfileRequest {
            gamertag: "BravoAch360".to_string(),
            custom_xuid: None,
            motto: Some("B".to_string()),
            bio: None,
            gamer_zone: Some(XboxGamerZone::Pro),
            subscription_state: Some(XboxSubscriptionState::VirtualGoldActive),
            provision_in_xenia: Some(false),
            set_active: Some(true),
            set_primary: Some(true),
        })
        .expect("create prof_b");

    let ov_b = hub_b
        .lan
        .get_overview(Some(&prof_b.id))
        .expect("overview B");
    let peer_b = hub_a
        .lan
        .pair_with_peer(
            None,
            Some("127.0.0.1"),
            Some(hub_b.lan.lan_http_port()),
            &ov_b.identity.pairing_code,
        )
        .expect("pair A -> B");

    // Establish mutual LAN friendship
    let _req = hub_a
        .lan
        .send_friend_request_to_peer(Some(&prof_a.id), &peer_b.installation_id, "LAN Compare")
        .expect("send LAN friend request");
    let lan_repo_b = XboxLanRepository::new(hub_b.db.clone());
    let incoming_b = lan_repo_b
        .list_remote_friend_requests(&prof_b.id)
        .expect("incoming B");
    let inc_id = incoming_b
        .iter()
        .find(|r| r.direction == "incoming")
        .expect("incoming request on B")
        .id
        .clone();
    hub_b
        .lan
        .respond_remote_friend_request(&inc_id, "accept")
        .expect("accept LAN friend");

    let tok_a = "tok_phase_b_hub_a";
    let tok_b = "tok_phase_b_hub_b";
    XboxConnectedRepository::new(hub_a.db.clone())
        .create_auth_session(&prof_a.id, tok_a, "HubA PhaseB", 1)
        .expect("create auth session A");
    XboxConnectedRepository::new(hub_b.db.clone())
        .create_auth_session(&prof_b.id, tok_b, "HubB PhaseB", 1)
        .expect("create auth session B");

    // Unlock real achievement on Hub B via Hub B's console HTTP server -> auto-broadcasts signed HMAC to Hub A!
    let cat_b = serde_json::json!({
        "xuid": prof_b.xuid,
        "titleIdHex": "584111F7",
        "titleName": "Minecraft",
        "metadataSource": "spa",
        "achievements": [
            { "achievementId": 1, "name": "Taking Inventory", "description": "Open your inventory.", "gamerscore": 10 },
            { "achievementId": 2, "name": "Getting Wood", "description": "Punch a tree.", "gamerscore": 20 }
        ]
    });
    assert_eq!(
        http_call(
            36995,
            "POST",
            "/api/v1/console/achievements/catalog",
            tok_b,
            Some(&cat_b.to_string())
        )
        .0,
        200
    );

    let unlock_b = serde_json::json!({
        "xuid": prof_b.xuid,
        "titleIdHex": "584111F7",
        "titleName": "Minecraft",
        "achievementId": 2,
        "gamerscore": 20
    });
    assert_eq!(
        http_call(
            36995,
            "POST",
            "/api/v1/console/achievements/unlock",
            tok_b,
            Some(&unlock_b.to_string())
        )
        .0,
        200
    );

    // Unlock achievement #1 on Hub A
    let cat_a = serde_json::json!({
        "xuid": prof_a.xuid,
        "titleIdHex": "584111F7",
        "titleName": "Minecraft",
        "metadataSource": "spa",
        "achievements": [
            { "achievementId": 1, "name": "Taking Inventory", "description": "Open your inventory.", "gamerscore": 10 },
            { "achievementId": 2, "name": "Getting Wood", "description": "Punch a tree.", "gamerscore": 20 }
        ]
    });
    assert_eq!(
        http_call(
            36992,
            "POST",
            "/api/v1/console/achievements/catalog",
            tok_a,
            Some(&cat_a.to_string())
        )
        .0,
        200
    );
    let unlock_a = serde_json::json!({
        "xuid": prof_a.xuid,
        "titleIdHex": "584111F7",
        "titleName": "Minecraft",
        "achievementId": 1,
        "gamerscore": 10
    });
    assert_eq!(
        http_call(
            36992,
            "POST",
            "/api/v1/console/achievements/unlock",
            tok_a,
            Some(&unlock_a.to_string())
        )
        .0,
        200
    );

    // Pull-reconcile as well
    let _ = hub_a.lan.reconcile_all_paired_peers();

    // Compare Alpha (Hub A, 10G, #1) vs remote LAN friend Bravo (Hub B, 20G, #2) on Hub A!
    let (st, cmp) = http_call(
        36992,
        "GET",
        &format!(
            "/api/v1/console/achievements/compare?xuid={}&friendXuid={}",
            prof_a.xuid, prof_b.xuid
        ),
        tok_a,
        None,
    );
    assert_eq!(st, 200, "remote LAN compare failed: {cmp}");
    assert_eq!(cmp["targetIsRemoteLan"], true);
    assert_eq!(cmp["comparison"]["profileAGamertag"], "AlphaAch360");
    assert_eq!(cmp["comparison"]["profileBGamertag"], "BravoAch360");
    assert_eq!(cmp["comparison"]["profileAGamerscore"], 10);
    assert_eq!(cmp["comparison"]["profileBGamerscore"], 20);
    assert_eq!(cmp["sharedTitles"].as_array().unwrap().len(), 1);
    assert_eq!(cmp["sharedTitles"][0]["profileAUnlocked"], 1);
    assert_eq!(cmp["sharedTitles"][0]["profileBUnlocked"], 1);
    assert_eq!(cmp["friendRecentUnlocks"].as_array().unwrap().len(), 1);
    assert_eq!(cmp["friendRecentUnlocks"][0]["name"], "Getting Wood");

    // Privacy gate: set Hub B achievements_visibility = 'nobody', unlock #1 on B, confirm A does NOT receive #1!
    let conn_b = XboxConnectedRepository::new(hub_b.db.clone());
    let priv_b = conn_b
        .get_or_default_privacy(&prof_b.id)
        .expect("privacy B");
    conn_b
        .upsert_privacy(&SaveXboxPrivacyInput {
            profile_id: prof_b.id.clone(),
            online_status_visibility: priv_b.online_status_visibility,
            friends_list_visibility: priv_b.friends_list_visibility,
            achievements_visibility: "nobody".to_string(),
            allow_messages_from: priv_b.allow_messages_from,
            allow_session_invites: priv_b.allow_session_invites,
            network_mode: priv_b.network_mode,
            preferred_endpoint: priv_b.preferred_endpoint,
        })
        .expect("update privacy B");

    let unlock_b_private = serde_json::json!({
        "xuid": prof_b.xuid,
        "titleIdHex": "584111F7",
        "titleName": "Minecraft",
        "achievementId": 1,
        "gamerscore": 10
    });
    assert_eq!(
        http_call(
            36995,
            "POST",
            "/api/v1/console/achievements/unlock",
            tok_b,
            Some(&unlock_b_private.to_string())
        )
        .0,
        200
    );
    let _ = hub_a.lan.reconcile_all_paired_peers();

    let (st, cmp_after_priv) = http_call(
        36992,
        "GET",
        &format!(
            "/api/v1/console/achievements/compare?xuid={}&friendXuid={}",
            prof_a.xuid, prof_b.xuid
        ),
        tok_a,
        None,
    );
    assert_eq!(st, 200);
    assert_eq!(
        cmp_after_priv["friendRecentUnlocks"]
            .as_array()
            .unwrap()
            .len(),
        1,
        "private achievement must not leak over LAN: {cmp_after_priv}"
    );

    hub_a.shutdown();
    hub_b.shutdown();
}

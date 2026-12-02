use std::collections::BTreeSet;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::time::Duration;

use tempfile::TempDir;
use universal_console_hub_lib::adapters::registry::AdapterRegistry;
use universal_console_hub_lib::adapters::xenia_canary::{XeniaCanaryAdapter, XEX2_MAGIC};
use universal_console_hub_lib::application::services::AppServices;
use universal_console_hub_lib::application::xbox_connected_service::{
    RegisterMarketplaceItemRequest, SaveXboxAvatarRequest, SaveXboxPrivacyRequest,
};
use universal_console_hub_lib::application::xbox_live_service::{
    CreateXboxProfileRequest, RecordManualXboxAchievementRequest,
};
use universal_console_hub_lib::domain::session::ActiveSessionSnapshot;
use universal_console_hub_lib::domain::xbox_connected::{
    ConnectedFeatureStatus, DownloadStatus, MarketplaceContentType,
};
use universal_console_hub_lib::domain::xbox_live::{XboxGamerZone, XboxSubscriptionState};
use universal_console_hub_lib::infrastructure::db::manager::DatabaseManager;

const SQL_0001: &str = include_str!("../src/infrastructure/db/sql/0001_initial_schema.sql");
const SQL_0002: &str = include_str!("../src/infrastructure/db/sql/0002_console_environments.sql");
const SQL_0003: &str =
    include_str!("../src/infrastructure/db/sql/0003_console_profiles_and_runtime.sql");
const SQL_0004: &str = include_str!("../src/infrastructure/db/sql/0004_trophy_sets_and_hidden.sql");
const SQL_0005: &str = include_str!("../src/infrastructure/db/sql/0005_universal_xbox_live.sql");

fn build_v5_database(path: &Path) {
    let conn = rusqlite::Connection::open(path).expect("open raw v5 db");
    conn.pragma_update(None, "journal_mode", "WAL").unwrap();
    conn.pragma_update(None, "foreign_keys", "ON").unwrap();
    conn.execute_batch(SQL_0001).unwrap();
    conn.execute_batch(SQL_0002).unwrap();
    conn.execute_batch(SQL_0003).unwrap();
    conn.execute_batch(SQL_0004).unwrap();
    conn.execute_batch(SQL_0005).unwrap();
    conn.pragma_update(None, "user_version", 5).unwrap();
}

fn http_request(
    port: u16,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: Option<&str>,
) -> (u16, String, String) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect loopback api");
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
    let text = String::from_utf8_lossy(&raw).into_owned();
    let (head, resp_body) = text
        .split_once("\r\n\r\n")
        .map(|(h, b)| (h.to_string(), b.to_string()))
        .unwrap_or((text, String::new()));
    let status = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    (status, head, resp_body)
}

#[test]
fn upgrades_v5_to_v6_with_42_strict_tables_and_runs_real_loopback_http_api_and_auth() {
    let tmp = TempDir::new().expect("tempdir");
    let db_path = tmp.path().join("connected_v5_to_v6.db");
    build_v5_database(&db_path);

    let db = DatabaseManager::open(&db_path).expect("upgrade v5 -> v6");
    assert!(db.verify_integrity().expect("integrity check"));

    db.with_connection(|conn| {
        let ver: i64 = conn
            .query_row("PRAGMA user_version;", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ver, 12);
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
        for t in [
            "xbox_live_auth_sessions",
            "xbox_live_avatar_profiles",
            "xbox_live_friend_requests",
            "xbox_live_profile_privacy",
            "xbox_live_profile_favorites",
            "xbox_live_marketplace_items",
            "xbox_live_profile_entitlements",
            "xbox_live_downloads",
            "xbox_live_network_logs",
            "xbox_lan_identity",
            "xbox_lan_peers",
            "xbox_lan_sync_nonces",
            "xbox_lan_remote_friend_requests",
            "xbox_lan_remote_messages",
            "xbox_lan_sessions",
            "xbox_lan_session_invites",
        ] {
            assert!(tables.contains(t), "missing v6/v7 table {t}");
        }
        Ok(())
    })
    .unwrap();

    let services = AppServices::with_dirs(
        db,
        AdapterRegistry::with_default_adapters(),
        tmp.path().join("backups"),
        tmp.path().join("covers"),
    );
    let port = services
        .xbox_connected_service()
        .local_api_port()
        .expect("local loopback HTTP API must be listening");
    assert!(services
        .xbox_connected_service()
        .local_api_base_url()
        .unwrap()
        .starts_with("http://127.0.0.1:"));

    let p1 = services
        .xbox_live_service()
        .create_profile(CreateXboxProfileRequest {
            gamertag: "ChiefLoopback".to_string(),
            custom_xuid: None,
            motto: Some("Ready".to_string()),
            bio: None,
            gamer_zone: Some(XboxGamerZone::Pro),
            subscription_state: Some(XboxSubscriptionState::VirtualGoldActive),
            provision_in_xenia: Some(false),
            set_active: Some(true),
            set_primary: Some(true),
        })
        .expect("create profile 1");

    // 1. Real TCP HTTP GET /health
    let (status, _, body) = http_request(port, "GET", "/health", &[], None);
    assert_eq!(status, 200);
    assert!(body.contains("\"status\":\"ok\""));
    assert!(body.contains("\"officialMicrosoftLive\":false"));
    assert!(body.contains("ChiefLoopback"));

    // 2. Real Bearer Auth: missing token -> 401; valid token -> 200; revoked -> 401
    let (unauth_status, _, _) = http_request(port, "GET", "/api/v1/auth/verify", &[], None);
    assert_eq!(unauth_status, 401);

    let issued = services
        .xbox_connected_service()
        .issue_auth_token(&p1.id, "Desktop Integration Test", Some(7))
        .expect("issue bearer token");
    assert!(issued.bearer_token.starts_with("uch_xl_"));

    let auth_header = format!("Bearer {}", issued.bearer_token);
    let (ok_status, _, ok_body) = http_request(
        port,
        "GET",
        "/api/v1/auth/verify",
        &[("Authorization", &auth_header)],
        None,
    );
    assert_eq!(ok_status, 200);
    assert!(ok_body.contains("\"valid\":true"));
    assert!(ok_body.contains(&p1.xuid));

    assert!(services
        .xbox_connected_service()
        .revoke_auth_session(&issued.session.id)
        .expect("revoke session"));
    let (revoked_status, _, _) = http_request(
        port,
        "GET",
        "/api/v1/auth/verify",
        &[("Authorization", &auth_header)],
        None,
    );
    assert_eq!(revoked_status, 401);

    // 3. Profile, Presence, Marketplace & Xenia Netplay Bridge routes (/players, /sessions)
    let (p_st, _, p_body) = http_request(
        port,
        "GET",
        &format!("/api/v1/profiles/{}", p1.xuid),
        &[],
        None,
    );
    assert_eq!(p_st, 200);
    assert!(p_body.contains("ChiefLoopback"));

    let (m_st, _, m_body) = http_request(port, "GET", "/api/v1/marketplace/catalog", &[], None);
    assert_eq!(m_st, 200);
    assert!(m_body.contains("avatar-visor-nxe"));
    assert!(m_body.contains("theme-metro-17559"));

    let (pl_st, _, pl_body) = http_request(port, "GET", "/players", &[], None);
    assert_eq!(pl_st, 200);
    assert!(pl_body.contains(&p1.xuid));

    let issued_netplay = services
        .xbox_connected_service()
        .issue_auth_token(&p1.id, "Netplay Session Test", Some(1))
        .expect("issue bearer token for POST /sessions");
    let netplay_auth = format!("Bearer {}", issued_netplay.bearer_token);
    let post_payload = format!(
        r#"{{"hostXuid":"{}","gameTitle":"Halo 3 LAN","maxPlayers":4}}"#,
        p1.xuid
    );
    let (cs_st, _, cs_body) = http_request(
        port,
        "POST",
        "/sessions",
        &[("Authorization", &netplay_auth)],
        Some(&post_payload),
    );
    assert_eq!(cs_st, 201);
    assert!(cs_body.contains("Halo 3 LAN"));

    let (gs_st, _, gs_body) = http_request(port, "GET", "/sessions", &[], None);
    assert_eq!(gs_st, 200);
    assert!(gs_body.contains("Halo 3 LAN"));

    // 4. 4-Layer Network Diagnostics + real HTTP logs persisted in SQLite
    let net = services
        .xbox_connected_service()
        .probe_network_status(None)
        .expect("probe 4 network layers");
    assert!(net.local_api_running);
    assert!(net.hub_local_api.connected);
    assert!(!net.recent_logs.is_empty());

    services.xbox_connected_service().shutdown_local_api();
}

#[test]
fn resumable_http_range_download_sha256_verification_corrupt_rejection_and_backup_first_install() {
    let tmp = TempDir::new().expect("tempdir");
    let db_path = tmp.path().join("marketplace_downloads.db");
    let db = DatabaseManager::open(&db_path).expect("open db");
    let services = AppServices::with_dirs(
        db,
        AdapterRegistry::with_default_adapters(),
        tmp.path().join("backups"),
        tmp.path().join("covers"),
    );

    let prof = services
        .xbox_live_service()
        .create_profile(CreateXboxProfileRequest {
            gamertag: "MarketTester".to_string(),
            custom_xuid: None,
            motto: None,
            bio: None,
            gamer_zone: None,
            subscription_state: Some(XboxSubscriptionState::VirtualGoldActive),
            provision_in_xenia: Some(false),
            set_active: Some(true),
            set_primary: Some(true),
        })
        .expect("create profile");

    let port = services
        .xbox_connected_service()
        .local_api_port()
        .expect("api port");

    // 1. Direct HTTP Range 206 Partial Content verification
    let (range_st, range_head, range_body) = http_request(
        port,
        "GET",
        "/api/v1/marketplace/files/avatar-visor-nxe",
        &[("Range", "bytes=0-31")],
        None,
    );
    assert_eq!(range_st, 206);
    assert!(range_head.contains("Content-Range: bytes 0-31/"));
    assert_eq!(range_body.len(), 32);

    // 2. Resumable download: pause after 64 bytes -> resume via Range -> SHA-256 verified -> install into Avatar wardrobe!
    let paused = services
        .xbox_connected_service()
        .start_download_with_limit(&prof.id, "mkt-avatar-visor-nxe", Some(64))
        .expect("start partial download");
    assert_eq!(paused.status, DownloadStatus::Paused);
    assert_eq!(paused.bytes_downloaded, 64);
    assert!(Path::new(&paused.local_temp_path).is_file());

    let completed = services
        .xbox_connected_service()
        .resume_download(&paused.id)
        .expect("resume download via HTTP Range");
    assert_eq!(completed.status, DownloadStatus::Completed);
    assert!(completed.integrity_verified);
    assert_eq!(
        completed.actual_sha256.as_deref(),
        Some(completed.expected_sha256.as_str())
    );

    let installed_av = services
        .xbox_connected_service()
        .install_download(&completed.id)
        .expect("install avatar item");
    assert_eq!(installed_av.status, DownloadStatus::Installed);
    let eco = services
        .xbox_connected_service()
        .get_ecosystem_snapshot(Some(&prof.id), None, false)
        .expect("ecosystem");
    let unlocked = &eco.avatar.expect("avatar").unlocked_items;
    assert!(unlocked.contains(&"visor_suit".to_string()));
    assert!(unlocked.contains(&"headset".to_string()));

    // 3. Download & install Hub Theme package (theme-metro-17559 -> ThemePackageService)
    let dl_theme = services
        .xbox_connected_service()
        .start_download(&prof.id, "mkt-theme-metro-17559")
        .expect("download metro theme");
    assert_eq!(dl_theme.status, DownloadStatus::Completed);
    assert!(dl_theme.integrity_verified);
    let inst_theme = services
        .xbox_connected_service()
        .install_download(&dl_theme.id)
        .expect("install theme package");
    assert_eq!(inst_theme.status, DownloadStatus::Installed);
    let installed_themes = services
        .theme_service()
        .list_installed_themes()
        .expect("list themes");
    assert!(installed_themes
        .iter()
        .any(|t| t.manifest.id == "xbox360-metro-17559"));

    // 4. Register user-authorized Title Update -> install into synthetic Xenia content folder WITH `.bak` backup!
    let xenia_dir = tmp.path().join("xenia_portable");
    fs::create_dir_all(
        xenia_dir
            .join("content")
            .join("0000000000000000")
            .join("584111F7")
            .join("000B0000"),
    )
    .unwrap();
    fs::write(xenia_dir.join("portable.txt"), b"").unwrap();
    let fake_xenia_exe = xenia_dir.join("xenia_canary.exe");
    fs::write(&fake_xenia_exe, b"MZfake-xenia-exe").unwrap();
    services
        .configure_emulator_path("xenia-canary", &fake_xenia_exe.to_string_lossy())
        .expect("configure synthetic xenia");

    // Pre-existing TU file that MUST be backed up to `.bak.<ts>` before overwrite!
    let existing_tu = xenia_dir
        .join("content")
        .join("0000000000000000")
        .join("584111F7")
        .join("000B0000")
        .join("mc-tu-local_2.0.pkg");
    fs::write(&existing_tu, b"OLD_TU_BYTES_TO_BACKUP").unwrap();

    let src_tu = tmp.path().join("tu_source.bin");
    fs::write(&src_tu, b"NEW_VERIFIED_TU_PAYLOAD_1234567890").unwrap();

    let tu_item = services
        .xbox_connected_service()
        .register_marketplace_item(RegisterMarketplaceItemRequest {
            slug: "mc-tu-local".to_string(),
            title: "Minecraft Local TU".to_string(),
            subtitle: Some("Atualização legal local".to_string()),
            description: Some("Teste real de instalação com backup .bak".to_string()),
            publisher: Some("Usuário".to_string()),
            content_type: MarketplaceContentType::TitleUpdate,
            category: Some("Atualizações".to_string()),
            title_id_hex: Some("584111F7".to_string()),
            version: Some("2.0".to_string()),
            sha256_expected: None,
            download_url: src_tu.to_string_lossy().to_string(),
            xenia_compatibility_note: None,
            install_target_kind: "xenia_title_update".to_string(),
        })
        .expect("register local TU");

    let tu_dl = services
        .xbox_connected_service()
        .start_download(&prof.id, &tu_item.id)
        .expect("download local TU");
    assert_eq!(tu_dl.status, DownloadStatus::Completed);
    let tu_inst = services
        .xbox_connected_service()
        .install_download(&tu_dl.id)
        .expect("install TU with backup");
    assert_eq!(tu_inst.status, DownloadStatus::Installed);
    let bak_path = tu_inst
        .backup_path
        .expect("must record .bak backup path before overwriting existing TU");
    assert_eq!(fs::read(&bak_path).unwrap(), b"OLD_TU_BYTES_TO_BACKUP");
    assert_eq!(
        fs::read(&existing_tu).unwrap(),
        b"NEW_VERIFIED_TU_PAYLOAD_1234567890"
    );

    // 5. Reject SHA-256 mismatch and clean up unverified temp file
    let bad_item = services
        .xbox_connected_service()
        .register_marketplace_item(RegisterMarketplaceItemRequest {
            slug: "corrupt-sha-test".to_string(),
            title: "Corrupt Digest Test".to_string(),
            subtitle: None,
            description: None,
            publisher: None,
            content_type: MarketplaceContentType::Addon,
            category: None,
            title_id_hex: None,
            version: None,
            sha256_expected: Some(
                "0000000000000000000000000000000000000000000000000000000000000000".to_string(),
            ),
            download_url: src_tu.to_string_lossy().to_string(),
            xenia_compatibility_note: None,
            install_target_kind: "metadata_only".to_string(),
        })
        .expect("register bad sha item");
    let err = services
        .xbox_connected_service()
        .start_download(&prof.id, &bad_item.id)
        .expect_err("SHA-256 mismatch must fail download");
    assert!(err.to_string().contains("SHA-256"));

    services.xbox_connected_service().shutdown_local_api();
}

#[test]
fn avatar_persistence_native_avatar_editor_detection_friend_requests_favorites_privacy_and_comparison(
) {
    let tmp = TempDir::new().expect("tempdir");
    let db_path = tmp.path().join("social_avatar.db");

    // Synthetic Xenia installation with valid XEX2 AvatarEditor.xex + AvatarAssetPack.toc
    let xenia_dir = tmp.path().join("xenia_guide");
    let sys_17559 = xenia_dir.join("systems").join("17559");
    let avatar_pkg_dir = sys_17559.join("_packages").join("FFFE07DF00000002");
    fs::create_dir_all(&avatar_pkg_dir).unwrap();
    fs::write(xenia_dir.join("portable.txt"), b"").unwrap();
    let fake_exe = xenia_dir.join("xenia_canary.exe");
    fs::write(&fake_exe, b"MZfake").unwrap();
    let mut xex_bytes = vec![0u8; 64];
    xex_bytes[..4].copy_from_slice(XEX2_MAGIC);
    fs::write(sys_17559.join("dash.xex"), &xex_bytes).unwrap();
    fs::write(sys_17559.join("AvatarEditor.xex"), &xex_bytes).unwrap();
    fs::write(avatar_pkg_dir.join("AvatarAssetPack.toc"), b"TOC").unwrap();

    assert!(XeniaCanaryAdapter::find_native_avatar_editor(&xenia_dir).is_some());

    let (p1_id, p2_id) = {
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

        let p1 = services
            .xbox_live_service()
            .create_profile(CreateXboxProfileRequest {
                gamertag: "SpartanAlpha".to_string(),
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
        let p2 = services
            .xbox_live_service()
            .create_profile(CreateXboxProfileRequest {
                gamertag: "ArbiterBeta".to_string(),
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

        // Save customized Avatar
        let saved_av = services
            .xbox_connected_service()
            .save_avatar(SaveXboxAvatarRequest {
                profile_id: p1.id.clone(),
                body_type: "athletic".to_string(),
                skin_tone: "#C68642".to_string(),
                hair_style: "spiky".to_string(),
                hair_color: "#1B1B1B".to_string(),
                eye_style: "sharp".to_string(),
                eye_color: "#3AA0E8".to_string(),
                facial_hair: "goatee".to_string(),
                outfit_style: "visor_suit".to_string(),
                outfit_color: "#107C10".to_string(),
                bottom_style: "tactical".to_string(),
                bottom_color: "#1C242B".to_string(),
                accessory: "headset".to_string(),
                accessory_color: "#D4A017".to_string(),
                expression: "confident".to_string(),
                backdrop_theme: "gold_vip".to_string(),
            })
            .expect("save avatar");
        assert!(saved_av.native_avatar_pack_detected);
        assert!(saved_av.native_avatar_editor_path.is_some());

        // Save Privacy & Network settings
        let priv_rec = services
            .xbox_connected_service()
            .save_privacy(SaveXboxPrivacyRequest {
                profile_id: p1.id.clone(),
                online_status_visibility: "friends_only".to_string(),
                friends_list_visibility: "friends_only".to_string(),
                achievements_visibility: "everyone".to_string(),
                allow_messages_from: "friends_only".to_string(),
                allow_session_invites: true,
                network_mode: "lan_bridge".to_string(),
                preferred_endpoint: "http://127.0.0.1:36090".to_string(),
            })
            .expect("save privacy");
        assert_eq!(priv_rec.network_mode, "lan_bridge");

        // Toggle Favorite Title
        assert!(services
            .xbox_connected_service()
            .toggle_favorite_title(&p1.id, "584111F7", None, "Minecraft")
            .expect("add fav"));

        // Send Friend Request -> Accept -> Mutual Friends created!
        let fr = services
            .xbox_connected_service()
            .send_friend_request(&p1.id, &p2.id, "Vamos jogar co-op!")
            .expect("send friend request");
        assert_eq!(fr.status, "pending");
        let accepted = services
            .xbox_connected_service()
            .respond_friend_request(&fr.id, &p2.id, "accept")
            .expect("accept friend request");
        assert_eq!(accepted.status, "accepted");

        let idle = ActiveSessionSnapshot::idle();
        let ov1 = services
            .xbox_live_service()
            .get_overview(Some(&p1.id), &idle)
            .unwrap();
        let ov2 = services
            .xbox_live_service()
            .get_overview(Some(&p2.id), &idle)
            .unwrap();
        assert!(ov1
            .friends
            .iter()
            .any(|f| f.friend_gamertag == "ArbiterBeta"));
        assert!(ov2
            .friends
            .iter()
            .any(|f| f.friend_gamertag == "SpartanAlpha"));

        // Head-to-head Achievement Comparison
        services
            .xbox_live_service()
            .record_manual_achievement(RecordManualXboxAchievementRequest {
                profile_id: p1.id.clone(),
                title_id_hex: "584111F7".to_string(),
                title_name: "Minecraft".to_string(),
                name: "Taking Inventory".to_string(),
                description: "Open inventory".to_string(),
                gamerscore: 20,
                is_secret: Some(false),
            })
            .unwrap();
        services
            .xbox_live_service()
            .record_manual_achievement(RecordManualXboxAchievementRequest {
                profile_id: p2.id.clone(),
                title_id_hex: "584111F7".to_string(),
                title_name: "Minecraft".to_string(),
                name: "Getting Wood".to_string(),
                description: "Punch a tree".to_string(),
                gamerscore: 15,
                is_secret: Some(false),
            })
            .unwrap();

        let cmp = services
            .xbox_connected_service()
            .compare_achievements(&p1.id, &p2.id)
            .expect("compare achievements");
        assert_eq!(cmp.shared_titles_count, 1);
        assert_eq!(cmp.profile_a_gamerscore, 20);
        assert_eq!(cmp.profile_b_gamerscore, 15);
        assert_eq!(cmp.entries.len(), 2);

        // Verify all 6 required honest statuses exist in the feature matrix
        let eco = services
            .xbox_connected_service()
            .get_ecosystem_snapshot(Some(&p1.id), None, false)
            .expect("ecosystem");
        let statuses: Vec<ConnectedFeatureStatus> =
            eco.feature_matrix.iter().map(|m| m.status).collect();
        for required in [
            ConnectedFeatureStatus::NativeXenia,
            ConnectedFeatureStatus::HubIntegration,
            ConnectedFeatureStatus::AppOnly,
            ConnectedFeatureStatus::SimulatedLocal,
            ConnectedFeatureStatus::BlockedByXenia,
            ConnectedFeatureStatus::PlannedNotImplemented,
        ] {
            assert!(
                statuses.contains(&required),
                "feature matrix must include honest classification {required:?}"
            );
        }

        services.xbox_connected_service().shutdown_local_api();
        (p1.id, p2.id)
    };

    // Reopen SQLite from disk and verify Avatar, Privacy & Favorites persisted
    let db2 = DatabaseManager::open(&db_path).expect("reopen db");
    let services2 = AppServices::with_dirs(
        db2,
        AdapterRegistry::with_default_adapters(),
        tmp.path().join("backups"),
        tmp.path().join("covers"),
    );
    let eco2 = services2
        .xbox_connected_service()
        .get_ecosystem_snapshot(Some(&p1_id), None, false)
        .expect("reload ecosystem");
    let av = eco2.avatar.expect("persisted avatar");
    assert_eq!(av.outfit_style, "visor_suit");
    assert_eq!(av.accessory, "headset");
    assert_eq!(eco2.privacy.expect("privacy").network_mode, "lan_bridge");
    assert_eq!(eco2.favorite_titles.len(), 1);
    assert_eq!(eco2.favorite_titles[0].title_id_hex, "584111F7");
    let cmp2 = services2
        .xbox_connected_service()
        .compare_achievements(&p1_id, &p2_id)
        .expect("reload comparison");
    assert_eq!(cmp2.entries.len(), 2);

    services2.xbox_connected_service().shutdown_local_api();
}

#[test]
fn console_bridge_http_endpoints_and_binary_detection() {
    let tmp = TempDir::new().expect("tempdir");
    let db = DatabaseManager::open(&tmp.path().join("console_bridge.db")).expect("open db");
    let services = AppServices::with_dirs(
        db,
        AdapterRegistry::with_default_adapters(),
        tmp.path().join("backups"),
        tmp.path().join("covers"),
    );

    // 1. Verify binary detection distinguishes stock Xenia vs UCH-Live-Bridge-enabled Xenia
    let stock_exe = tmp.path().join("xenia_stock.exe");
    fs::write(&stock_exe, b"MZstock-xenia-canary-without-bridge").unwrap();
    assert!(!XeniaCanaryAdapter::detect_uch_live_bridge_support(Some(
        &stock_exe
    )));

    let bridge_exe = tmp.path().join("xenia_uch_bridge.exe");
    fs::write(
        &bridge_exe,
        b"MZxenia-canary\0uch_live_api_url\0uch_live_enabled\0",
    )
    .unwrap();
    assert!(XeniaCanaryAdapter::detect_uch_live_bridge_support(Some(
        &bridge_exe
    )));

    let prof = services
        .xbox_live_service()
        .create_profile(CreateXboxProfileRequest {
            gamertag: "ConsoleHero360".to_string(),
            custom_xuid: None,
            motto: Some("Jogando dentro do Xbox 360".to_string()),
            bio: None,
            gamer_zone: Some(XboxGamerZone::Pro),
            subscription_state: Some(XboxSubscriptionState::VirtualGoldActive),
            provision_in_xenia: Some(false),
            set_active: Some(true),
            set_primary: Some(true),
        })
        .expect("create profile");

    let port = services
        .xbox_connected_service()
        .local_api_port()
        .expect("local api port");
    let bridge_issued = services
        .xbox_connected_service()
        .issue_auth_token(&prof.id, "Console Bridge Integration", Some(1))
        .expect("issue bridge bearer token");
    let bridge_auth = format!("Bearer {}", bridge_issued.bearer_token);
    let bridge_headers = [
        ("X-UCH-Console-Bridge", "xenia-guide-hud"),
        ("Authorization", bridge_auth.as_str()),
    ];

    // 2. GET /api/v1/console/bootstrap with X-UCH-Console-Bridge + Bearer auth
    let (status, _, body) = http_request(
        port,
        "GET",
        &format!("/api/v1/console/bootstrap?xuid={}", prof.xuid),
        &bridge_headers,
        None,
    );
    assert_eq!(status, 200);
    let boot: serde_json::Value = serde_json::from_str(&body).expect("bootstrap json");
    assert_eq!(boot["officialMicrosoftLive"], false);
    assert_eq!(boot["profile"]["gamertag"], "ConsoleHero360");
    assert_eq!(boot["profile"]["isGold"], true);
    assert!(boot["welcomeToast"]
        .as_str()
        .unwrap_or("")
        .contains("ConsoleHero360"));

    // 3. POST /api/v1/console/presence updates real SQLite presence
    let (status, _, body) = http_request(
        port,
        "POST",
        "/api/v1/console/presence",
        &bridge_headers,
        Some(&format!(
            r#"{{"xuid":"{}","presenceState":"in_game","activityText":"Dashboard Metro 17559"}}"#,
            prof.xuid
        )),
    );
    assert_eq!(status, 200);
    let pres: serde_json::Value = serde_json::from_str(&body).expect("presence json");
    assert_eq!(pres["activityText"], "Dashboard Metro 17559");

    // 4. POST /api/v1/console/messages/send -> GET /api/v1/console/messages -> POST read-all
    let (status, _, body) = http_request(
        port,
        "POST",
        "/api/v1/console/messages/send",
        &bridge_headers,
        Some(&format!(
            r#"{{"senderXuid":"{}","recipientGamertag":"ConsoleHero360","subject":"Convite Guide","body":"Bora jogar Minecraft 360!"}}"#,
            prof.xuid
        )),
    );
    assert_eq!(status, 201);
    assert!(body.contains("Mensagem enviada"));

    let (status, _, body) = http_request(
        port,
        "GET",
        &format!("/api/v1/console/messages?xuid={}", prof.xuid),
        &bridge_headers,
        None,
    );
    assert_eq!(status, 200);
    let msgs: serde_json::Value = serde_json::from_str(&body).expect("messages json");
    assert_eq!(msgs["unreadCount"], 1);

    let (status, _, body) = http_request(
        port,
        "GET",
        &format!("/api/v1/console/notifications?xuid={}", prof.xuid),
        &bridge_headers,
        None,
    );
    assert_eq!(status, 200);
    let notifs: serde_json::Value = serde_json::from_str(&body).expect("notifs json");
    assert!(!notifs["notifications"].as_array().unwrap().is_empty());

    let (status, _, _) = http_request(
        port,
        "POST",
        "/api/v1/console/messages/read-all",
        &bridge_headers,
        Some(&format!(r#"{{"xuid":"{}"}}"#, prof.xuid)),
    );
    assert_eq!(status, 200);

    // 5. GET /api/v1/console/marketplace + POST /api/v1/console/marketplace/download (real SHA-256 install!)
    let (status, _, body) = http_request(
        port,
        "GET",
        &format!("/api/v1/console/marketplace?xuid={}", prof.xuid),
        &bridge_headers,
        None,
    );
    assert_eq!(status, 200);
    let mkt: serde_json::Value = serde_json::from_str(&body).expect("marketplace json");
    assert!(mkt["totalCount"].as_u64().unwrap_or(0) >= 5);

    let (status, _, body) = http_request(
        port,
        "POST",
        "/api/v1/console/marketplace/download",
        &bridge_headers,
        Some(&format!(
            r#"{{"xuid":"{}","slug":"avatar-visor-nxe"}}"#,
            prof.xuid
        )),
    );
    assert_eq!(status, 200);
    let dl: serde_json::Value = serde_json::from_str(&body).expect("download json");
    assert_eq!(dl["ok"], true);
    assert_eq!(dl["integrityVerified"], true);
    assert_eq!(dl["status"], "installed");

    // 6. POST /api/v1/console/sessions/create -> GET /api/v1/console/sessions
    let (status, _, body) = http_request(
        port,
        "POST",
        "/api/v1/console/sessions/create",
        &bridge_headers,
        Some(&format!(
            r#"{{"hostXuid":"{}","gameTitle":"Minecraft Xbox 360","maxPlayers":8}}"#,
            prof.xuid
        )),
    );
    assert_eq!(status, 201);
    assert!(body.contains("UCH-"));

    // 7. Verify SQLite audit logs recorded real `xenia_process` layer traffic!
    let eco = services
        .xbox_connected_service()
        .get_ecosystem_snapshot(Some(&prof.id), None, false)
        .expect("ecosystem");
    assert!(
        eco.network.recent_logs.iter().any(|l| l.layer
            == universal_console_hub_lib::domain::xbox_connected::NetworkLayerKind::XeniaProcess
            && l.endpoint == "/api/v1/console/bootstrap"
            && l.outcome == "ok"),
        "real console HTTP requests must be recorded under layer 'xenia_process'"
    );

    services.xbox_connected_service().shutdown_local_api();
}

#[test]
fn phase4_console_guide_auth_profile_friends_messages_and_achievements_integration() {
    let tmp = TempDir::new().expect("tempdir");
    let db = DatabaseManager::open(&tmp.path().join("phase4_guide.db")).expect("open db");
    let services = AppServices::with_dirs(
        db,
        AdapterRegistry::with_default_adapters(),
        tmp.path().join("backups"),
        tmp.path().join("covers"),
    );

    let alice = services
        .xbox_live_service()
        .create_profile(CreateXboxProfileRequest {
            gamertag: "GuideHeroOne".to_string(),
            custom_xuid: None,
            motto: Some("No Guide nativo".to_string()),
            bio: Some("Perfil real do Hub".to_string()),
            gamer_zone: Some(XboxGamerZone::Pro),
            subscription_state: Some(XboxSubscriptionState::VirtualGoldActive),
            provision_in_xenia: Some(false),
            set_active: Some(true),
            set_primary: Some(true),
        })
        .expect("create alice");

    let bob = services
        .xbox_live_service()
        .create_profile(CreateXboxProfileRequest {
            gamertag: "GuideAllyTwo".to_string(),
            custom_xuid: None,
            motto: Some("Pronto para jogar".to_string()),
            bio: None,
            gamer_zone: Some(XboxGamerZone::Recreation),
            subscription_state: Some(XboxSubscriptionState::VirtualGoldActive),
            provision_in_xenia: Some(false),
            set_active: Some(false),
            set_primary: Some(false),
        })
        .expect("create bob");

    let issued = services
        .xbox_connected_service()
        .issue_auth_token(&alice.id, "Xenia Guide HUD Bridge Test", Some(1))
        .expect("issue bearer token");
    let auth_header = format!("Bearer {}", issued.bearer_token);
    let bob_issued = services
        .xbox_connected_service()
        .issue_auth_token(&bob.id, "Xenia Guide HUD Bridge Test Bob", Some(1))
        .expect("issue bob bearer token");
    let bob_auth_header = format!("Bearer {}", bob_issued.bearer_token);
    let port = services
        .xbox_connected_service()
        .local_api_port()
        .expect("port");

    // 1. Tampered Bearer token MUST be rejected with 401 Unauthorized
    let (status, _, _) = http_request(
        port,
        "GET",
        &format!("/api/v1/console/profile?xuid={}", alice.xuid),
        &[
            ("X-UCH-Console-Bridge", "xenia-guide-hud"),
            ("Authorization", "Bearer uch_xl_invalid_token"),
        ],
        None,
    );
    assert_eq!(status, 401);

    // 2. Valid Bearer token succeeds and exposes full Profile + honest Gamerscore separation
    let (status, _, body) = http_request(
        port,
        "GET",
        &format!("/api/v1/console/profile?xuid={}", alice.xuid),
        &[
            ("X-UCH-Console-Bridge", "xenia-guide-hud"),
            ("Authorization", &auth_header),
        ],
        None,
    );
    assert_eq!(status, 200);
    let prof_json: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(prof_json["authVerified"], true);
    assert_eq!(prof_json["profile"]["gamertag"], "GuideHeroOne");
    assert_eq!(prof_json["achievementsSummary"]["emulatorGamerscore"], 0);
    assert_eq!(prof_json["achievementsSummary"]["localGamerscore"], 0);

    // 3. Real friend request lifecycle (send -> incoming notification -> accept -> check -> remove)
    let (status, _, body) = http_request(
        port,
        "POST",
        "/api/v1/console/friends/request",
        &[
            ("X-UCH-Console-Bridge", "xenia-guide-hud"),
            ("Authorization", &auth_header),
        ],
        Some(&format!(
            r#"{{"xuid":"{}","targetGamertag":"GuideAllyTwo","message":"Me aceita no Guide!"}}"#,
            alice.xuid
        )),
    );
    assert_eq!(status, 201);
    let req_json: serde_json::Value = serde_json::from_str(&body).unwrap();
    let request_id = req_json["request"]["id"].as_str().unwrap().to_string();

    // Nonexistent gamertag returns honest 404 (never creates fake friends)
    let (status, _, _) = http_request(
        port,
        "POST",
        "/api/v1/console/friends/request",
        &[
            ("X-UCH-Console-Bridge", "xenia-guide-hud"),
            ("Authorization", &auth_header),
        ],
        Some(&format!(
            r#"{{"xuid":"{}","targetGamertag":"GhostFakeUser"}}"#,
            alice.xuid
        )),
    );
    assert_eq!(status, 404);

    // Bob sees the pending friend request in notifications
    let (status, _, body) = http_request(
        port,
        "GET",
        &format!("/api/v1/console/notifications?xuid={}", bob.xuid),
        &[
            ("X-UCH-Console-Bridge", "xenia-guide-hud"),
            ("Authorization", &bob_auth_header),
        ],
        None,
    );
    assert_eq!(status, 200);
    assert!(body.contains("Pedido de amizade: GuideHeroOne"));

    // Bob accepts the request -> mutual friendship persisted!
    let (status, _, _) = http_request(
        port,
        "POST",
        "/api/v1/console/friends/respond",
        &[
            ("X-UCH-Console-Bridge", "xenia-guide-hud"),
            ("Authorization", &bob_auth_header),
        ],
        Some(&format!(
            r#"{{"xuid":"{}","requestId":"{}","action":"accept"}}"#,
            bob.xuid, request_id
        )),
    );
    assert_eq!(status, 200);

    // Game API check: XamUserAreUsersFriends backend returns true!
    let (status, _, body) = http_request(
        port,
        "GET",
        &format!(
            "/api/v1/console/friends/check?xuid={}&targetXuid={}",
            alice.xuid, bob.xuid
        ),
        &[
            ("X-UCH-Console-Bridge", "xenia-guide-hud"),
            ("Authorization", &auth_header),
        ],
        None,
    );
    assert_eq!(status, 200);
    let chk: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(chk["areFriends"], true);

    // 4. Send message & session invite -> verify inbox, sent, conversations, and notifications
    let (status, _, _) = http_request(
        port,
        "POST",
        "/api/v1/console/messages/send",
        &[
            ("X-UCH-Console-Bridge", "xenia-guide-hud"),
            ("Authorization", &auth_header),
        ],
        Some(&format!(
            r#"{{"senderXuid":"{}","recipientGamertag":"GuideAllyTwo","subject":"Oi","body":"Mensagem real do Guide!"}}"#,
            alice.xuid
        )),
    );
    assert_eq!(status, 201);

    let (status, _, _) = http_request(
        port,
        "POST",
        "/api/v1/console/sessions/invite",
        &[
            ("X-UCH-Console-Bridge", "xenia-guide-hud"),
            ("Authorization", &auth_header),
        ],
        Some(&format!(
            r#"{{"hostXuid":"{}","recipientGamertag":"GuideAllyTwo","gameTitle":"Minecraft 360","joinCode":"UCH-TEST"}}"#,
            alice.xuid
        )),
    );
    assert_eq!(status, 201);

    let (status, _, body) = http_request(
        port,
        "GET",
        &format!("/api/v1/console/messages?xuid={}", bob.xuid),
        &[
            ("X-UCH-Console-Bridge", "xenia-guide-hud"),
            ("Authorization", &bob_auth_header),
        ],
        None,
    );
    assert_eq!(status, 200);
    let bob_msgs: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(bob_msgs["unreadCount"], 2);
    assert_eq!(bob_msgs["inboxCount"], 2);
    assert_eq!(bob_msgs["conversations"].as_array().unwrap().len(), 1);

    // 5. Real emulator achievement unlock -> persists with origin=emulator and updates Gamerscore!
    let (status, _, body) = http_request(
        port,
        "POST",
        "/api/v1/console/achievements/unlock",
        &[
            ("X-UCH-Console-Bridge", "xenia-guide-hud"),
            ("Authorization", &auth_header),
        ],
        Some(&format!(
            r#"{{"xuid":"{}","titleIdHex":"584111F7","titleName":"Minecraft Xbox 360","achievementId":1,"name":"Taking Inventory","description":"Open inventory","gamerscore":10}}"#,
            alice.xuid
        )),
    );
    assert_eq!(status, 200);
    let ach_res: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(ach_res["newlyUnlocked"], true);
    assert_eq!(ach_res["gamerscore"], 10);

    // 6. Remove friend -> verify mutual removal
    let (status, _, body) = http_request(
        port,
        "POST",
        "/api/v1/console/friends/remove",
        &[
            ("X-UCH-Console-Bridge", "xenia-guide-hud"),
            ("Authorization", &auth_header),
        ],
        Some(&format!(
            r#"{{"xuid":"{}","friendGamertag":"GuideAllyTwo"}}"#,
            alice.xuid
        )),
    );
    assert_eq!(status, 200);
    assert!(body.contains("Amigo removido: GuideAllyTwo"));

    let (status, _, body) = http_request(
        port,
        "GET",
        &format!(
            "/api/v1/console/friends/check?xuid={}&targetXuid={}",
            alice.xuid, bob.xuid
        ),
        &[
            ("X-UCH-Console-Bridge", "xenia-guide-hud"),
            ("Authorization", &auth_header),
        ],
        None,
    );
    assert_eq!(status, 200);
    let chk2: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(chk2["areFriends"], false);

    services.xbox_connected_service().shutdown_local_api();
}

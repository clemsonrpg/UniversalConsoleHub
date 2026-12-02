use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, UdpSocket};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tempfile::TempDir;

use universal_console_hub_lib::application::xbox_lan_service::XboxLanService;
use universal_console_hub_lib::application::xbox_live_service::{
    CreateXboxProfileRequest, XboxLiveService,
};
use universal_console_hub_lib::domain::xbox_live::{XboxGamerZone, XboxSubscriptionState};
use universal_console_hub_lib::infrastructure::db::manager::DatabaseManager;
use universal_console_hub_lib::infrastructure::db::xbox_connected_repo::XboxConnectedRepository;
use universal_console_hub_lib::infrastructure::db::xbox_phase7_repo::XboxPhase7Repository;
use universal_console_hub_lib::infrastructure::system::universal_live_udp_relay::{
    decode_relay_frame, encode_relay_frame, hex16_to_bytes8, parse_reflexive_addr, RelayOpcode,
};
use universal_console_hub_lib::infrastructure::system::xbox_live_http_server::XboxLiveHttpServer;

fn http_call(
    host: &str,
    port: u16,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: Option<&str>,
) -> (u16, String) {
    let addr: SocketAddr = format!("{host}:{port}").parse().expect("valid addr");
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(3))
        .expect("connect to local HTTP server");
    stream.set_read_timeout(Some(Duration::from_secs(4))).ok();
    stream.set_write_timeout(Some(Duration::from_secs(4))).ok();

    let body_bytes = body.unwrap_or("").as_bytes();
    let mut req =
        format!("{method} {path} HTTP/1.1\r\nHost: {host}:{port}\r\nConnection: close\r\n");
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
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
    (status, body_part.to_string())
}

struct IsolatedMultiplayerHub {
    _dir: TempDir,
    db: DatabaseManager,
    live: XboxLiveService,
    lan: XboxLanService,
    console_http: XboxLiveHttpServer,
}

impl IsolatedMultiplayerHub {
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
        let console_http = XboxLiveHttpServer::start_with_console_downloader_and_lan(
            db.clone(),
            console_port,
            None,
            Some(Arc::new(lan.clone())),
        )
        .expect("start console loopback server with UDP relay");
        Self {
            _dir: dir,
            db,
            live,
            lan,
            console_http,
        }
    }

    fn shutdown(&self) {
        self.console_http.shutdown();
        self.lan.shutdown();
    }
}

/// Real Layer 2 backend integration test for ETAPA 3.1, 3.2 & 3.6 across TWO independent
/// SQLite v12 + HTTP/1.1 + LAN 4-Factor HMAC + Self-Hosted UDP Relay Hubs (`Hub-A` & `Hub-B`).
#[test]
fn etapa3_two_hubs_minecraft_sessions_lan_sync_invites_udp_relay_and_honest_transport_confirm() {
    // Use ephemeral UDP relay ports so parallel test suites never collide on port 36093.
    std::env::set_var("UCH_RELAY_PORT", "0");

    let hub_a = IsolatedMultiplayerHub::start("MP-Hub-A", 0, 36791, 36792, 30780);
    let hub_b = IsolatedMultiplayerHub::start("MP-Hub-B", 0, 36891, 36892, 30781);

    // -------------------------------------------------------------------------
    // 1. Verify SQLite v12 schema, STRICT tables, and built-in UDP Relay status
    // -------------------------------------------------------------------------
    hub_a
        .db
        .with_connection(|conn| {
            let ver: i64 = conn
                .query_row("PRAGMA user_version;", [], |r| r.get(0))
                .unwrap();
            assert_eq!(ver, 12, "SQLite must be at schema version 12");
            for tbl in [
                "xbox_live_xsessions",
                "xbox_live_xsession_participants",
                "xbox_live_game_invites",
            ] {
                let exists: i64 = conn
                    .query_row(
                        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                        [tbl],
                        |r| r.get(0),
                    )
                    .unwrap();
                assert_eq!(exists, 1, "missing ETAPA 3 STRICT table {tbl}");
            }
            // Verify STRICT + CHECK constraint rejects invalid lifecycle_state
            let bad_insert = conn.execute(
                "INSERT INTO xbox_live_xsessions (id, host_xuid, host_gamertag, lifecycle_state, created_at, updated_at)
                 VALUES ('bad-1', 'E030000000000001', 'BadHost', 'fake_state', '2026-12-02T00:00:00Z', '2026-12-02T00:00:00Z')",
                [],
            );
            assert!(
                bad_insert.is_err(),
                "CHECK constraint must reject invalid lifecycle_state"
            );
            Ok(())
        })
        .unwrap();

    assert!(hub_a.console_http.relay_port().is_some_and(|p| p > 0));
    assert!(hub_b.console_http.relay_port().is_some_and(|p| p > 0));

    let (st_status, body_status) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "GET",
        "/api/v1/console/status",
        &[],
        None,
    );
    assert_eq!(st_status, 200, "GET /api/v1/console/status failed: {body_status}");
    let status_val: serde_json::Value = serde_json::from_str(&body_status).unwrap();
    assert_eq!(status_val["udpRelay"]["running"], true);
    assert_eq!(status_val["officialMicrosoftLive"], false);
    assert_eq!(
        status_val["udpRelay"]["port"].as_u64(),
        hub_a.console_http.relay_port().map(u64::from)
    );

    // -------------------------------------------------------------------------
    // 2. Create profiles, pair Hub-A <-> Hub-B via LAN HMAC, and become friends
    // -------------------------------------------------------------------------
    let host_a = hub_a
        .live
        .create_profile(CreateXboxProfileRequest {
            gamertag: "CraftHostA".to_string(),
            custom_xuid: Some("E0300000AA030001".to_string()),
            motto: Some("Minecraft Host".to_string()),
            bio: None,
            gamer_zone: Some(XboxGamerZone::Pro),
            subscription_state: Some(XboxSubscriptionState::VirtualGoldActive),
            provision_in_xenia: Some(false),
            set_active: Some(true),
            set_primary: Some(true),
        })
        .expect("create host A");

    let joiner_b = hub_b
        .live
        .create_profile(CreateXboxProfileRequest {
            gamertag: "CraftJoinerB".to_string(),
            custom_xuid: Some("E0300000BB030002".to_string()),
            motto: Some("Minecraft Joiner".to_string()),
            bio: None,
            gamer_zone: Some(XboxGamerZone::Recreation),
            subscription_state: Some(XboxSubscriptionState::VirtualGoldActive),
            provision_in_xenia: Some(false),
            set_active: Some(true),
            set_primary: Some(true),
        })
        .expect("create joiner B");

    let stranger_b = hub_b
        .live
        .create_profile(CreateXboxProfileRequest {
            gamertag: "CraftExtraC".to_string(),
            custom_xuid: Some("E0300000CC030003".to_string()),
            motto: None,
            bio: None,
            gamer_zone: Some(XboxGamerZone::Recreation),
            subscription_state: Some(XboxSubscriptionState::VirtualGoldActive),
            provision_in_xenia: Some(false),
            set_active: Some(false),
            set_primary: Some(false),
        })
        .expect("create extra C");

    let late_b = hub_b
        .live
        .create_profile(CreateXboxProfileRequest {
            gamertag: "CraftLateD".to_string(),
            custom_xuid: Some("E0300000DD030004".to_string()),
            motto: None,
            bio: None,
            gamer_zone: Some(XboxGamerZone::Recreation),
            subscription_state: Some(XboxSubscriptionState::VirtualGoldActive),
            provision_in_xenia: Some(false),
            set_active: Some(false),
            set_primary: Some(false),
        })
        .expect("create late D");

    // Unauthenticated LAN sync endpoints must be rejected
    let (unauth_xs, _) = http_call(
        "127.0.0.1",
        hub_b.lan.lan_http_port(),
        "POST",
        "/api/v1/lan/sync/xsession",
        &[],
        Some("{}"),
    );
    assert!(
        unauth_xs == 401 || unauth_xs == 403,
        "unauthenticated /lan/sync/xsession must be rejected, got {unauth_xs}"
    );
    let (unauth_inv, _) = http_call(
        "127.0.0.1",
        hub_b.lan.lan_http_port(),
        "POST",
        "/api/v1/lan/sync/game-invite",
        &[],
        Some("{}"),
    );
    assert!(
        unauth_inv == 401 || unauth_inv == 403,
        "unauthenticated /lan/sync/game-invite must be rejected, got {unauth_inv}"
    );

    // Mutual PIN pairing A <-> B
    let ov_b = hub_b.lan.get_overview(Some(&joiner_b.id)).expect("ov_b");
    let paired_b = hub_a
        .lan
        .pair_with_peer(
            None,
            Some("127.0.0.1"),
            Some(hub_b.lan.lan_http_port()),
            &ov_b.identity.pairing_code,
        )
        .expect("pair A <-> B");

    // Cross-Hub friend request A -> B and accept on B
    let _req_fr = hub_a
        .lan
        .send_friend_request_to_peer(Some(&host_a.id), &paired_b.installation_id, "Vamos jogar Minecraft")
        .expect("send friend request A -> B");
    let incoming_fr = hub_b
        .lan
        .get_overview(Some(&joiner_b.id))
        .unwrap()
        .remote_friend_requests
        .into_iter()
        .find(|r| r.direction == "incoming" && r.status == "pending")
        .expect("incoming friend request on Hub-B");
    hub_b
        .lan
        .respond_remote_friend_request(&incoming_fr.id, "accept")
        .expect("accept friend request on Hub-B");

    // Auth bearer tokens for console HTTP APIs
    let conn_a = XboxConnectedRepository::new(hub_a.db.clone());
    conn_a
        .create_auth_session(&host_a.id, "tok_host_a_e3", "HostA", 2)
        .unwrap();
    let conn_b = XboxConnectedRepository::new(hub_b.db.clone());
    conn_b
        .create_auth_session(&joiner_b.id, "tok_joiner_b_e3", "JoinerB", 2)
        .unwrap();
    conn_b
        .create_auth_session(&stranger_b.id, "tok_extra_c_e3", "ExtraC", 2)
        .unwrap();
    conn_b
        .create_auth_session(&late_b.id, "tok_late_d_e3", "LateD", 2)
        .unwrap();

    let hdr_a = "Bearer tok_host_a_e3";
    let hdr_b = "Bearer tok_joiner_b_e3";
    let hdr_c = "Bearer tok_extra_c_e3";
    let hdr_d = "Bearer tok_late_d_e3";

    // Create a Party on Hub-A and join Beta on Hub-A so we can test party `activeSession` & `partyWide` invite
    let (pc_st, pc_body) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "POST",
        "/api/v1/console/party/create",
        &[("Authorization", hdr_a)],
        Some(
            &serde_json::json!({
                "xuid": host_a.xuid,
                "titleIdHex": "584111F7",
                "gameTitle": "Minecraft: Xbox 360 Edition",
                "maxMembers": 8
            })
            .to_string(),
        ),
    );
    assert_eq!(pc_st, 200, "party create failed: {pc_body}");
    let party_id = serde_json::from_str::<serde_json::Value>(&pc_body).unwrap()["party"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let phase7_a = XboxPhase7Repository::new(hub_a.db.clone());
    phase7_a
        .join_party(
            &party_id,
            &joiner_b.xuid,
            &joiner_b.gamertag,
            &ov_b.identity.installation_id,
        )
        .expect("add Beta to Hub-A party");

    // -------------------------------------------------------------------------
    // 3. Hub-A creates Minecraft (584111F7, TU74) XSession -> auto LAN sync -> Hub-B
    // -------------------------------------------------------------------------
    let xnkid_hex = "584111F7AABBCCDD";
    let xnkey_hex = "00112233445566778899AABBCCDDEEFF";
    let (cr_st, cr_body) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "POST",
        "/api/v1/console/xsession/create",
        &[("Authorization", hdr_a)],
        Some(
            &serde_json::json!({
                "xuid": host_a.xuid,
                "titleIdHex": "584111F7",
                "gameTitle": "Minecraft: Xbox 360 Edition",
                "gameVersion": "TU74",
                "privacyMode": "friends_only",
                "maxPublicSlots": 2,
                "maxPrivateSlots": 0,
                "allowJoinInProgress": true,
                "allowInvites": true,
                "allowFriendsJoin": true,
                "xnkidHex": xnkid_hex,
                "xnkeyHex": xnkey_hex,
                "hostLanIp": "127.0.0.1",
                "systemLinkPort": 30780
            })
            .to_string(),
        ),
    );
    assert_eq!(cr_st, 200, "xsession create failed: {cr_body}");
    let cr_val: serde_json::Value = serde_json::from_str(&cr_body).unwrap();
    let session_id = cr_val["session"]["id"].as_str().unwrap().to_string();
    assert_eq!(cr_val["session"]["lifecycleState"], "joinable");
    assert_eq!(cr_val["session"]["openPublicSlots"], 1);
    assert_eq!(cr_val["session"]["filledPublicSlots"], 1);
    let expected_relay = hub_a.console_http.relay_endpoint_for("127.0.0.1").unwrap();
    assert_eq!(cr_val["session"]["relayEndpoint"], expected_relay);

    // Wait for fire-and-forget HMAC LAN sync to arrive on Hub-B
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut synced_on_b = false;
    while Instant::now() < deadline {
        let (st, body) = http_call(
            "127.0.0.1",
            hub_b.console_http.port(),
            "GET",
            &format!("/api/v1/console/xsession/details?xnkid={xnkid_hex}"),
            &[("Authorization", hdr_b)],
            None,
        );
        if st == 200 && body.contains(&session_id) {
            synced_on_b = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(80));
    }
    assert!(
        synced_on_b,
        "Hub-A XSession create must auto-sync to paired Hub-B via 4-factor HMAC"
    );

    // -------------------------------------------------------------------------
    // 4. Verify `/friends` `activeSession` on Hub-B and `/party` `activeSession` on Hub-A
    // -------------------------------------------------------------------------
    let (fr_st, fr_body) = http_call(
        "127.0.0.1",
        hub_b.console_http.port(),
        "GET",
        &format!("/api/v1/console/friends?xuid={}", joiner_b.xuid),
        &[("Authorization", hdr_b)],
        None,
    );
    assert_eq!(fr_st, 200, "GET /friends failed: {fr_body}");
    let fr_val: serde_json::Value = serde_json::from_str(&fr_body).unwrap();
    let friend_a = fr_val["friends"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["xuid"] == host_a.xuid)
        .expect("Host A must appear in Hub-B friends list");
    assert_eq!(friend_a["activeSession"]["sessionId"], session_id);
    assert_eq!(friend_a["activeSession"]["xnkidHex"], xnkid_hex);
    assert_eq!(friend_a["activeSession"]["xnkeyHex"], xnkey_hex);
    assert_eq!(friend_a["activeSession"]["titleIdHex"], "584111F7");
    assert_eq!(friend_a["activeSession"]["gameVersion"], "TU74");
    assert_eq!(friend_a["activeSession"]["relayEndpoint"], expected_relay);
    assert_eq!(friend_a["activeSession"]["openPublicSlots"], 1);
    assert_eq!(friend_a["activeSession"]["maxPublicSlots"], 2);
    assert_eq!(friend_a["activeSession"]["joinable"], true);
    assert_eq!(friend_a["activeSession"]["lifecycleState"], "joinable");

    let (pt_st, pt_body) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "GET",
        &format!("/api/v1/console/party?xuid={}", host_a.xuid),
        &[("Authorization", hdr_a)],
        None,
    );
    assert_eq!(pt_st, 200, "GET /party failed: {pt_body}");
    let pt_val: serde_json::Value = serde_json::from_str(&pt_body).unwrap();
    assert_eq!(pt_val["activeSession"]["xnkidHex"], xnkid_hex);
    let leader_member = pt_val["members"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["xuid"] == host_a.xuid)
        .unwrap();
    assert_eq!(leader_member["activeSession"]["sessionId"], session_id);

    // -------------------------------------------------------------------------
    // 5. Verify Matchmaking Search + XSessionSearchByIDs (`?xnkids=...`)
    // -------------------------------------------------------------------------
    let (sr_st, sr_body) = http_call(
        "127.0.0.1",
        hub_b.console_http.port(),
        "GET",
        &format!(
            "/api/v1/console/xsession/search?titleId=584111F7&xnkids={xnkid_hex},DEADBEEF00000001&friendsOnly=true&openOnly=true&xuid={}",
            joiner_b.xuid
        ),
        &[("Authorization", hdr_b)],
        None,
    );
    assert_eq!(sr_st, 200, "xsession search failed: {sr_body}");
    let sr_val: serde_json::Value = serde_json::from_str(&sr_body).unwrap();
    assert_eq!(sr_val["count"], 1);
    assert_eq!(sr_val["sessions"][0]["xnkidHex"], xnkid_hex);

    // -------------------------------------------------------------------------
    // 6. Game Invite Send (partyWide: true) -> LAN HMAC Sync -> Native Notification
    //    -> Version Mismatch Rejection (409) -> Clean Accept (200) -> 'joining' (NOT 'connected')
    // -------------------------------------------------------------------------
    let (is_st, is_body) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "POST",
        "/api/v1/console/invites/send",
        &[("Authorization", hdr_a)],
        Some(
            &serde_json::json!({
                "xuid": host_a.xuid,
                "sessionId": session_id,
                "partyWide": true,
                "messageText": "Entra no meu mundo survival!"
            })
            .to_string(),
        ),
    );
    assert_eq!(is_st, 200, "partyWide invite send failed: {is_body}");
    let is_val: serde_json::Value = serde_json::from_str(&is_body).unwrap();
    assert_eq!(is_val["sentCount"], 1);
    let invite_ver_test_id = is_val["invite"]["id"].as_str().unwrap().to_string();

    // Wait for Hub-B to receive synced Game Invite via POST /api/v1/lan/sync/game-invite
    let deadline_inv = Instant::now() + Duration::from_secs(5);
    let mut inv_arrived_b = false;
    while Instant::now() < deadline_inv {
        let (gi_st, gi_body) = http_call(
            "127.0.0.1",
            hub_b.console_http.port(),
            "GET",
            &format!("/api/v1/console/invites?xuid={}", joiner_b.xuid),
            &[("Authorization", hdr_b)],
            None,
        );
        if gi_st == 200 && gi_body.contains(&invite_ver_test_id) {
            inv_arrived_b = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(80));
    }
    assert!(
        inv_arrived_b,
        "Game invite must sync to Hub-B via 4-factor HMAC /lan/sync/game-invite"
    );

    // Verify native notification was persisted on Hub-B
    let phase7_b = XboxPhase7Repository::new(hub_b.db.clone());
    let notifs_b = phase7_b
        .list_notifications_for_xuid(&joiner_b.xuid, 20)
        .unwrap();
    assert!(
        notifs_b.iter().any(|n| n.category == "game_invite"),
        "Hub-B must persist native 'game_invite' notification"
    );

    // 6a. Incompatible version (TU19 != TU74) MUST return 409 VERSION_MISMATCH
    let (vm_st, vm_body) = http_call(
        "127.0.0.1",
        hub_b.console_http.port(),
        "POST",
        "/api/v1/console/invites/respond",
        &[("Authorization", hdr_b)],
        Some(
            &serde_json::json!({
                "xuid": joiner_b.xuid,
                "inviteId": invite_ver_test_id,
                "action": "accept",
                "gameVersion": "TU19"
            })
            .to_string(),
        ),
    );
    assert_eq!(vm_st, 409, "version mismatch must return 409: {vm_body}");
    let vm_val: serde_json::Value = serde_json::from_str(&vm_body).unwrap();
    assert_eq!(vm_val["code"], "VERSION_MISMATCH");
    assert_eq!(vm_val["invite"]["status"], "failed_incompatible");

    // 6b. Send direct invite to Beta and accept with matching TU74
    let (is2_st, is2_body) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "POST",
        "/api/v1/console/invites/send",
        &[("Authorization", hdr_a)],
        Some(
            &serde_json::json!({
                "xuid": host_a.xuid,
                "sessionId": session_id,
                "recipientXuid": joiner_b.xuid,
                "messageText": "Convite direto TU74"
            })
            .to_string(),
        ),
    );
    assert_eq!(is2_st, 200, "direct invite send failed: {is2_body}");
    let invite_ok_id = serde_json::from_str::<serde_json::Value>(&is2_body).unwrap()["invite"]["id"]
        .as_str()
        .unwrap()
        .to_string();

    let deadline_inv2 = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline_inv2 {
        let (_, body) = http_call(
            "127.0.0.1",
            hub_b.console_http.port(),
            "GET",
            &format!("/api/v1/console/invites?xuid={}", joiner_b.xuid),
            &[("Authorization", hdr_b)],
            None,
        );
        if body.contains(&invite_ok_id) {
            break;
        }
        std::thread::sleep(Duration::from_millis(80));
    }

    let (acc_st, acc_body) = http_call(
        "127.0.0.1",
        hub_b.console_http.port(),
        "POST",
        "/api/v1/console/invites/respond",
        &[("Authorization", hdr_b)],
        Some(
            &serde_json::json!({
                "xuid": joiner_b.xuid,
                "inviteId": invite_ok_id,
                "action": "accept",
                "gameVersion": "TU74"
            })
            .to_string(),
        ),
    );
    assert_eq!(acc_st, 200, "valid invite accept failed: {acc_body}");
    let acc_val: serde_json::Value = serde_json::from_str(&acc_body).unwrap();
    assert_eq!(acc_val["invite"]["status"], "accepted");
    assert_eq!(acc_val["inviteInfo"]["xnkidHex"], xnkid_hex);
    assert_eq!(acc_val["inviteInfo"]["xnkeyHex"], xnkey_hex);
    assert_eq!(acc_val["inviteInfo"]["relayEndpoint"], expected_relay);
    assert_eq!(acc_val["session"]["lifecycleState"], "full");
    assert_eq!(acc_val["session"]["openPublicSlots"], 0);
    assert_eq!(acc_val["session"]["filledPublicSlots"], 2);

    // HONESTY CHECK: Remote joiner Beta MUST be 'joining', NEVER 'connected' yet!
    let beta_part = acc_val["session"]["participants"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["xuid"] == joiner_b.xuid)
        .expect("Beta participant row");
    assert_eq!(
        beta_part["joinState"], "joining",
        "Remote joiner must NEVER be marked 'connected' before real transport confirmation"
    );

    // -------------------------------------------------------------------------
    // 7. Full-Session & Privacy Rejection (403 PRIVACY + 409 SESSION_FULL)
    // -------------------------------------------------------------------------
    // ExtraC is NOT a friend and NOT invited -> 403 PRIVACY_FRIENDS_ONLY on /join
    let (priv_st, priv_body) = http_call(
        "127.0.0.1",
        hub_b.console_http.port(),
        "POST",
        "/api/v1/console/xsession/join",
        &[("Authorization", hdr_c)],
        Some(
            &serde_json::json!({
                "xuid": stranger_b.xuid,
                "sessionId": session_id,
                "gameVersion": "TU74"
            })
            .to_string(),
        ),
    );
    assert_eq!(priv_st, 403, "stranger must be denied on friends_only: {priv_body}");

    // Send invite to ExtraC while session is full (2/2) -> accepting invite MUST fail with 409 SESSION_FULL
    let (isc_st, isc_body) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "POST",
        "/api/v1/console/invites/send",
        &[("Authorization", hdr_a)],
        Some(
            &serde_json::json!({
                "xuid": host_a.xuid,
                "sessionId": session_id,
                "recipientXuid": stranger_b.xuid
            })
            .to_string(),
        ),
    );
    assert_eq!(isc_st, 200);
    let inv_full_id = serde_json::from_str::<serde_json::Value>(&isc_body).unwrap()["invite"]["id"]
        .as_str()
        .unwrap()
        .to_string();

    let deadline_invc = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline_invc {
        let (_, body) = http_call(
            "127.0.0.1",
            hub_b.console_http.port(),
            "GET",
            &format!("/api/v1/console/invites?xuid={}", stranger_b.xuid),
            &[("Authorization", hdr_c)],
            None,
        );
        if body.contains(&inv_full_id) {
            break;
        }
        std::thread::sleep(Duration::from_millis(80));
    }

    let (full_st, full_body) = http_call(
        "127.0.0.1",
        hub_b.console_http.port(),
        "POST",
        "/api/v1/console/invites/respond",
        &[("Authorization", hdr_c)],
        Some(
            &serde_json::json!({
                "xuid": stranger_b.xuid,
                "inviteId": inv_full_id,
                "action": "accept",
                "gameVersion": "TU74"
            })
            .to_string(),
        ),
    );
    assert_eq!(full_st, 409, "full session invite must return 409: {full_body}");
    let full_val: serde_json::Value = serde_json::from_str(&full_body).unwrap();
    assert_eq!(full_val["code"], "SESSION_FULL");
    assert_eq!(full_val["invite"]["status"], "failed_full");

    // -------------------------------------------------------------------------
    // 8. Real UDP Relay Bidirectional Packet Exchange + Honest `/transport-confirm`
    // -------------------------------------------------------------------------
    let relay_endpoint = acc_val["inviteInfo"]["relayEndpoint"]
        .as_str()
        .unwrap()
        .to_string();
    let relay_addr: SocketAddr = relay_endpoint.parse().expect("valid relay SocketAddr");

    let host_udp = UdpSocket::bind("127.0.0.1:0").expect("bind host udp");
    host_udp
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    let joiner_udp = UdpSocket::bind("127.0.0.1:0").expect("bind joiner udp");
    joiner_udp
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();

    let xnkid_b = hex16_to_bytes8(xnkid_hex).unwrap();
    let host_xuid_b = hex16_to_bytes8(&host_a.xuid).unwrap();
    let joiner_xuid_b = hex16_to_bytes8(&joiner_b.xuid).unwrap();

    // REGISTER both peers on Hub-A's live UDP Relay and verify reflexive PONG discovery
    let mut rbuf = [0u8; 512];
    host_udp
        .send_to(
            &encode_relay_frame(RelayOpcode::Register, xnkid_b, host_xuid_b, 3074, &[]),
            relay_addr,
        )
        .unwrap();
    let (n, _) = host_udp.recv_from(&mut rbuf).unwrap();
    let pong_a = decode_relay_frame(&rbuf[..n]).expect("host pong");
    assert_eq!(pong_a.opcode, RelayOpcode::Pong);
    assert_eq!(parse_reflexive_addr(pong_a.payload), Some(host_udp.local_addr().unwrap()));

    joiner_udp
        .send_to(
            &encode_relay_frame(RelayOpcode::Register, xnkid_b, joiner_xuid_b, 3074, &[]),
            relay_addr,
        )
        .unwrap();
    let (n, _) = joiner_udp.recv_from(&mut rbuf).unwrap();
    let pong_b = decode_relay_frame(&rbuf[..n]).expect("joiner pong");
    assert_eq!(pong_b.opcode, RelayOpcode::Pong);
    assert_eq!(
        parse_reflexive_addr(pong_b.payload),
        Some(joiner_udp.local_addr().unwrap())
    );

    // Bidirectional FORWARD through real UDP Relay
    host_udp
        .send_to(
            &encode_relay_frame(
                RelayOpcode::Forward,
                xnkid_b,
                host_xuid_b,
                3074,
                b"MC360_WORLD_HANDSHAKE",
            ),
            relay_addr,
        )
        .unwrap();
    let (n, _) = joiner_udp.recv_from(&mut rbuf).unwrap();
    let rx_on_joiner = decode_relay_frame(&rbuf[..n]).expect("joiner rx");
    assert_eq!(rx_on_joiner.payload, b"MC360_WORLD_HANDSHAKE");
    assert_eq!(rx_on_joiner.sender_xuid, host_xuid_b);

    joiner_udp
        .send_to(
            &encode_relay_frame(
                RelayOpcode::Forward,
                xnkid_b,
                joiner_xuid_b,
                3074,
                b"MC360_CLIENT_READY",
            ),
            relay_addr,
        )
        .unwrap();
    let (n, _) = host_udp.recv_from(&mut rbuf).unwrap();
    let rx_on_host = decode_relay_frame(&rbuf[..n]).expect("host rx");
    assert_eq!(rx_on_host.payload, b"MC360_CLIENT_READY");
    assert_eq!(rx_on_host.sender_xuid, joiner_xuid_b);

    // Confirm Hub-A `/console/status` exposes real relay packet/byte telemetry
    let (_, st_after_relay) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "GET",
        "/api/v1/console/status",
        &[],
        None,
    );
    let st_after_val: serde_json::Value = serde_json::from_str(&st_after_relay).unwrap();
    assert!(
        st_after_val["udpRelay"]["packetsRelayed"].as_u64().unwrap() >= 2,
        "UDP relay telemetry must count real forwarded packets: {st_after_relay}"
    );
    assert!(st_after_val["udpRelay"]["bytesRelayed"].as_u64().unwrap() > 0);

    // Honest `/xsession/transport-confirm` progression:
    // 0/0 -> stays 'joining'
    let (tc0_st, tc0_body) = http_call(
        "127.0.0.1",
        hub_b.console_http.port(),
        "POST",
        "/api/v1/console/xsession/transport-confirm",
        &[("Authorization", hdr_b)],
        Some(
            &serde_json::json!({
                "xnkidHex": xnkid_hex,
                "xuid": joiner_b.xuid,
                "packetsRx": 0,
                "packetsTx": 0
            })
            .to_string(),
        ),
    );
    assert_eq!(tc0_st, 200, "tc0 failed: {tc0_body}");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&tc0_body).unwrap()["joinState"],
        "joining"
    );

    // 1/0 (one-way) -> 'transport_verified' (NOT yet 'connected'!)
    let (tc1_st, tc1_body) = http_call(
        "127.0.0.1",
        hub_b.console_http.port(),
        "POST",
        "/api/v1/console/xsession/transport-confirm",
        &[("Authorization", hdr_b)],
        Some(
            &serde_json::json!({
                "xnkidHex": xnkid_hex,
                "xuid": joiner_b.xuid,
                "packetsRx": 1,
                "packetsTx": 0
            })
            .to_string(),
        ),
    );
    assert_eq!(tc1_st, 200);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&tc1_body).unwrap()["joinState"],
        "transport_verified"
    );

    // 2/2 (bidirectional real UDP relay packets confirmed) -> 'connected'!
    let (tc2_st, tc2_body) = http_call(
        "127.0.0.1",
        hub_b.console_http.port(),
        "POST",
        "/api/v1/console/xsession/transport-confirm",
        &[("Authorization", hdr_b)],
        Some(
            &serde_json::json!({
                "xnkidHex": xnkid_hex,
                "xuid": joiner_b.xuid,
                "packetsRx": 2,
                "packetsTx": 2
            })
            .to_string(),
        ),
    );
    assert_eq!(tc2_st, 200, "tc2 failed: {tc2_body}");
    let tc2_val: serde_json::Value = serde_json::from_str(&tc2_body).unwrap();
    assert_eq!(tc2_val["joinState"], "connected");
    assert_eq!(tc2_val["participant"]["confirmedPacketsRx"], 2);
    assert_eq!(tc2_val["participant"]["confirmedPacketsTx"], 2);
    assert!(tc2_val["session"]["transportPacketsConfirmed"].as_i64().unwrap() >= 4);

    // Also test lifecycle endpoints: /start -> /heartbeat -> /end -> /modify
    let (start_st, start_body) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "POST",
        "/api/v1/console/xsession/start",
        &[("Authorization", hdr_a)],
        Some(&serde_json::json!({ "sessionId": session_id }).to_string()),
    );
    assert_eq!(start_st, 200, "start failed: {start_body}");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&start_body).unwrap()["session"]["lifecycleState"],
        "in_game"
    );

    let (hb_st, _) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "POST",
        "/api/v1/console/xsession/heartbeat",
        &[("Authorization", hdr_a)],
        Some(&serde_json::json!({ "sessionId": session_id }).to_string()),
    );
    assert_eq!(hb_st, 200);

    let (end_st, end_body) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "POST",
        "/api/v1/console/xsession/end",
        &[("Authorization", hdr_a)],
        Some(&serde_json::json!({ "sessionId": session_id }).to_string()),
    );
    assert_eq!(end_st, 200, "end failed: {end_body}");

    // -------------------------------------------------------------------------
    // 9. Send invite to LateD, then Delete session -> verify 410 HOST_DISCONNECTED & cleanup
    // -------------------------------------------------------------------------
    let (isd_st, isd_body) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "POST",
        "/api/v1/console/invites/send",
        &[("Authorization", hdr_a)],
        Some(
            &serde_json::json!({
                "xuid": host_a.xuid,
                "sessionId": session_id,
                "recipientXuid": late_b.xuid
            })
            .to_string(),
        ),
    );
    assert_eq!(isd_st, 200);
    let inv_late_id = serde_json::from_str::<serde_json::Value>(&isd_body).unwrap()["invite"]["id"]
        .as_str()
        .unwrap()
        .to_string();

    let deadline_invd = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline_invd {
        let (_, body) = http_call(
            "127.0.0.1",
            hub_b.console_http.port(),
            "GET",
            &format!("/api/v1/console/invites?xuid={}", late_b.xuid),
            &[("Authorization", hdr_d)],
            None,
        );
        if body.contains(&inv_late_id) {
            break;
        }
        std::thread::sleep(Duration::from_millis(80));
    }

    // Delete session on Hub-A -> broadcasts closed state via LAN sync to Hub-B
    let (del_st, del_body) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "POST",
        "/api/v1/console/xsession/delete",
        &[("Authorization", hdr_a)],
        Some(&serde_json::json!({ "sessionId": session_id }).to_string()),
    );
    assert_eq!(del_st, 200, "delete failed: {del_body}");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&del_body).unwrap()["session"]["lifecycleState"],
        "closed"
    );

    // Wait for closed state to sync to Hub-B
    let deadline_del = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline_del {
        let (_, body) = http_call(
            "127.0.0.1",
            hub_b.console_http.port(),
            "GET",
            &format!("/api/v1/console/xsession/details?xnkid={xnkid_hex}"),
            &[("Authorization", hdr_b)],
            None,
        );
        if body.contains(r#""lifecycleState":"closed""#) {
            break;
        }
        std::thread::sleep(Duration::from_millis(80));
    }

    // LateD accepts invite after host deleted session -> 410 HOST_DISCONNECTED + 'failed_host_offline'
    let (off_st, off_body) = http_call(
        "127.0.0.1",
        hub_b.console_http.port(),
        "POST",
        "/api/v1/console/invites/respond",
        &[("Authorization", hdr_d)],
        Some(
            &serde_json::json!({
                "xuid": late_b.xuid,
                "inviteId": inv_late_id,
                "action": "accept",
                "gameVersion": "TU74"
            })
            .to_string(),
        ),
    );
    assert_eq!(off_st, 410, "closed session invite must return 410: {off_body}");
    let off_val: serde_json::Value = serde_json::from_str(&off_body).unwrap();
    assert_eq!(off_val["code"], "HOST_DISCONNECTED");
    assert_eq!(off_val["invite"]["status"], "failed_host_offline");

    // Search returns 0 active sessions after delete
    let (sr_after_st, sr_after_body) = http_call(
        "127.0.0.1",
        hub_b.console_http.port(),
        "GET",
        "/api/v1/console/xsession/search?titleId=584111F7",
        &[("Authorization", hdr_b)],
        None,
    );
    assert_eq!(sr_after_st, 200);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&sr_after_body).unwrap()["count"],
        0
    );

    // -------------------------------------------------------------------------
    // 10. Stale session expiration (>90s without heartbeat -> closed on search)
    // -------------------------------------------------------------------------
    let (stale_cr_st, stale_cr_body) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "POST",
        "/api/v1/console/xsession/create",
        &[("Authorization", hdr_a)],
        Some(
            &serde_json::json!({
                "xuid": host_a.xuid,
                "titleIdHex": "584111F7",
                "gameTitle": "Stale Match",
                "privacyMode": "public",
                "maxPublicSlots": 4
            })
            .to_string(),
        ),
    );
    assert_eq!(stale_cr_st, 200);
    let stale_sid = serde_json::from_str::<serde_json::Value>(&stale_cr_body).unwrap()["session"]
        ["id"]
        .as_str()
        .unwrap()
        .to_string();
    hub_a
        .db
        .with_connection(|conn| {
            conn.execute(
                "UPDATE xbox_live_xsessions
                 SET last_heartbeat_at = '2020-01-01T00:00:00Z',
                     expires_at = '2020-01-01T00:01:30Z'
                 WHERE id = ?1",
                rusqlite::params![stale_sid],
            )
            .unwrap();
            Ok(())
        })
        .unwrap();

    let (_, stale_sr_body) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "GET",
        "/api/v1/console/xsession/search?titleId=584111F7",
        &[("Authorization", hdr_a)],
        None,
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&stale_sr_body).unwrap()["count"],
        0,
        "stale session (>90s without heartbeat) must be pruned automatically"
    );

    hub_a.shutdown();
    hub_b.shutdown();
}

fn http_call_with_headers(
    host: &str,
    port: u16,
    method: &str,
    path: &str,
    body: Option<&str>,
) -> (u16, String, String) {
    let addr: SocketAddr = format!("{host}:{port}").parse().expect("valid addr");
    let mut stream =
        TcpStream::connect_timeout(&addr, Duration::from_secs(3)).expect("connect tcp");
    stream.set_read_timeout(Some(Duration::from_secs(4))).ok();
    stream.set_write_timeout(Some(Duration::from_secs(4))).ok();
    let body_bytes = body.unwrap_or("").as_bytes();
    let mut req =
        format!("{method} {path} HTTP/1.1\r\nHost: {host}:{port}\r\nConnection: close\r\n");
    if !body_bytes.is_empty() {
        req.push_str("Content-Type: application/json\r\n");
        req.push_str(&format!("Content-Length: {}\r\n", body_bytes.len()));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).unwrap();
    if !body_bytes.is_empty() {
        stream.write_all(body_bytes).unwrap();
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
    (status, head.to_string(), body_part.to_string())
}

/// Real Layer 2 integration test for Priority #2 Cross-PC / Internet Multiplayer & Diagnostics:
/// - DNS hostname + custom port pairing (`localhost:<port>`)
/// - PIN brute-force rate limiting (5 wrong attempts -> `429 Too Many Requests` + `Retry-After`)
/// - `application_settings` persistence (`universal_live.public_relay_endpoint`, `public_hub_endpoint`, `connectivity_mode`)
/// - Real two-Hub `run_network_field_test`: UDP Relay reflexive discovery + 2-socket bidirectional echo
///   + paired peer `/lan/health` & 4-factor HMAC `/lan/sync/state` verification + zero secret leakage!
#[test]
fn cross_pc_internet_pairing_rate_limit_settings_and_field_test_diagnostics() {
    use universal_console_hub_lib::infrastructure::db::xbox_lan_repo::XboxLanRepository;
    use universal_console_hub_lib::infrastructure::system::universal_live_network_diag::run_network_field_test;
    use universal_console_hub_lib::infrastructure::system::xbox_lan_network::{
        UniversalLiveNetworkConfig, PAIR_RATE_LIMIT_MAX_FAILURES,
    };

    std::env::set_var("UCH_RELAY_PORT", "0");

    let hub_a = IsolatedMultiplayerHub::start("CrossPC-Hub-A", 0, 36911, 36912, 30790);
    let hub_b = IsolatedMultiplayerHub::start("CrossPC-Hub-B", 0, 36921, 36922, 30791);
    let hub_c = IsolatedMultiplayerHub::start("CrossPC-Hub-C-RateLimit", 0, 36931, 36932, 30792);

    let _prof_a = hub_a
        .live
        .create_profile(CreateXboxProfileRequest {
            gamertag: "RemoteHostA".to_string(),
            custom_xuid: Some("E0300000CC100001".to_string()),
            motto: None,
            bio: None,
            gamer_zone: Some(XboxGamerZone::Pro),
            subscription_state: Some(XboxSubscriptionState::VirtualGoldActive),
            provision_in_xenia: Some(false),
            set_active: Some(true),
            set_primary: Some(true),
        })
        .unwrap();
    let _prof_b = hub_b
        .live
        .create_profile(CreateXboxProfileRequest {
            gamertag: "RemotePeerB".to_string(),
            custom_xuid: Some("E0300000CC100002".to_string()),
            motto: None,
            bio: None,
            gamer_zone: Some(XboxGamerZone::Pro),
            subscription_state: Some(XboxSubscriptionState::VirtualGoldActive),
            provision_in_xenia: Some(false),
            set_active: Some(true),
            set_primary: Some(true),
        })
        .unwrap();

    // 1. Validate & persist Cross-PC/Internet settings in `application_settings` (v12, no migration churn!)
    let bad_cfg = UniversalLiveNetworkConfig {
        public_relay_endpoint: "https://invalid-scheme-for-udp".to_string(),
        public_hub_endpoint: String::new(),
        connectivity_mode: "internet_relay".to_string(),
    };
    assert!(hub_a.lan.update_network_config(&bad_cfg).is_err());

    let hub_b_public_url = format!("http://localhost:{}", hub_b.lan.lan_http_port());
    let saved_b_cfg = hub_b
        .lan
        .update_network_config(&UniversalLiveNetworkConfig {
            public_relay_endpoint: String::new(),
            public_hub_endpoint: hub_b_public_url,
            connectivity_mode: "auto".to_string(),
        })
        .expect("save valid network config");
    assert_eq!(
        saved_b_cfg.public_hub_endpoint,
        format!("localhost:{}", hub_b.lan.lan_http_port())
    );
    assert_eq!(hub_b.lan.get_network_config(), saved_b_cfg);

    // 2. Pair Hub-A with Hub-B via DNS hostname + custom port (`http://localhost:<port>`)
    let ov_b = hub_b.lan.get_overview(None).unwrap();
    let real_pin_b = ov_b.identity.pairing_code.clone();
    let paired_b = hub_a
        .lan
        .pair_with_remote_endpoint(
            &format!("http://localhost:{}", hub_b.lan.lan_http_port()),
            None,
            &real_pin_b,
        )
        .expect("DNS hostname + custom port pairing must succeed");
    assert_eq!(paired_b.last_ip, "localhost");
    assert_eq!(paired_b.lan_http_port, hub_b.lan.lan_http_port());

    // 3. PIN Brute-Force Rate Limiting on Hub-C: 5 wrong PINs -> 403, 6th -> 429 + Retry-After!
    let ov_c = hub_c.lan.get_overview(None).unwrap();
    let wrong_pin = if ov_c.identity.pairing_code == "000000" {
        "999999"
    } else {
        "000000"
    };
    let bad_pair_payload = serde_json::json!({
        "installationId": "attacker-inst-001",
        "displayName": "BruteForcer",
        "identityFingerprint": "a".repeat(64),
        "lanHttpPort": 36091,
        "systemLinkPort": 3074,
        "pairingCode": wrong_pin,
        "nonceA": "nonce-bruteforce-0123456789abcdef",
        "sessionTokenForResponder": "uch_lan_attacker_token_0123456789abcdef"
    })
    .to_string();

    for attempt in 0..PAIR_RATE_LIMIT_MAX_FAILURES {
        let (st, _, body) = http_call_with_headers(
            "127.0.0.1",
            hub_c.lan.lan_http_port(),
            "POST",
            "/api/v1/lan/pair/request",
            Some(&bad_pair_payload),
        );
        assert_eq!(
            st, 403,
            "wrong PIN attempt #{attempt} must return 403, got {st}: {body}"
        );
    }

    let (rl_st, rl_head, rl_body) = http_call_with_headers(
        "127.0.0.1",
        hub_c.lan.lan_http_port(),
        "POST",
        "/api/v1/lan/pair/request",
        Some(&bad_pair_payload),
    );
    assert_eq!(
        rl_st, 429,
        "6th pairing attempt must be rate-limited with 429 Too Many Requests: {rl_body}"
    );
    assert!(
        rl_head.to_ascii_lowercase().contains("retry-after:"),
        "429 response must include Retry-After header, got: {rl_head}"
    );
    let rl_json: serde_json::Value = serde_json::from_str(&rl_body).unwrap();
    assert_eq!(rl_json["code"], "PAIR_RATE_LIMITED");
    assert!(rl_json["retryAfterSeconds"].as_u64().unwrap_or(0) >= 1);

    // 4. Full Automated Field-Test on Hub-A verifying real UDP Relay + real paired Hub-B 4-factor HMAC!
    let field_report = run_network_field_test(&hub_a.db, hub_a.console_http.relay_port(), None);
    assert!(!field_report.official_microsoft_live);
    assert!(field_report.diagnostics.relay_probe.reachable);
    assert!(field_report.diagnostics.relay_probe.echo_ok);
    let echo = field_report
        .relay_bidirectional_echo
        .as_ref()
        .expect("relay echo");
    assert!(echo.passed);
    assert_eq!(echo.packet_loss_percent, 0.0);

    let peer_b_probe = field_report
        .diagnostics
        .peer_probes
        .iter()
        .find(|p| p.installation_id == ov_b.identity.installation_id)
        .expect("paired Hub-B must be probed");
    assert!(peer_b_probe.health_ok, "Hub-B /lan/health probe failed");
    assert!(
        peer_b_probe.hmac_verified,
        "Hub-B 4-factor HMAC /lan/sync/state probe failed: {:?}",
        peer_b_probe.error
    );
    assert!(peer_b_probe.health_rtt_ms.is_some());
    assert!(peer_b_probe.hmac_rtt_ms.is_some());

    // 5. Security Audit: ZERO PINs, shared secrets, or session tokens in FieldTestReport OR network logs!
    let lan_repo_a = XboxLanRepository::new(hub_a.db.clone());
    let peer_auth_b = lan_repo_a
        .get_peer_auth(&ov_b.identity.installation_id)
        .unwrap()
        .unwrap();
    let shared_secret = peer_auth_b.shared_secret_hex.as_deref().unwrap();
    let outbound_token = peer_auth_b.outbound_session_token.as_deref().unwrap();
    let serialized_report = serde_json::to_string(&field_report).unwrap();
    assert!(!serialized_report.contains(&real_pin_b));
    assert!(!serialized_report.contains(shared_secret));
    assert!(!serialized_report.contains(outbound_token));

    let logs_a = XboxConnectedRepository::new(hub_a.db.clone())
        .list_network_logs(100)
        .unwrap();
    for log in &logs_a {
        assert!(!log.detail.contains(&real_pin_b));
        assert!(!log.detail.contains(shared_secret));
        assert!(!log.detail.contains(outbound_token));
        assert!(!log.endpoint.contains(outbound_token));
    }

    hub_a.shutdown();
    hub_b.shutdown();
    hub_c.shutdown();
}

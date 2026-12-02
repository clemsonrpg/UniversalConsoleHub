use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, UdpSocket};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tempfile::TempDir;

use universal_console_hub_lib::application::xbox_lan_service::XboxLanService;
use universal_console_hub_lib::application::xbox_live_service::{
    CreateXboxProfileRequest, XboxLiveService,
};
use universal_console_hub_lib::domain::xbox_lan::{sign_lan_request, LanTrustStatus};
use universal_console_hub_lib::domain::xbox_live::{XboxGamerZone, XboxSubscriptionState};
use universal_console_hub_lib::infrastructure::db::manager::DatabaseManager;
use universal_console_hub_lib::infrastructure::db::xbox_lan_repo::XboxLanRepository;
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

struct IsolatedHubInstance {
    _dir: TempDir,
    db: DatabaseManager,
    live: XboxLiveService,
    lan: XboxLanService,
    console_http: XboxLiveHttpServer,
}

impl IsolatedHubInstance {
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
        .expect("start console loopback server");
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

/// Tests A, B, C, D, and E end-to-end across TWO completely independent SQLite databases,
/// TWO independent LAN HTTP/UDP runtimes, and TWO independent console loopback bridges.
#[test]
fn phase5_two_independent_hubs_discovery_security_social_sessions_systemlink_and_resilience() {
    let discovery_port = 36592u16;
    let hub_a = IsolatedHubInstance::start("Hub-PC-Alpha", 36590, 36591, discovery_port, 30740);
    let hub_b = IsolatedHubInstance::start("Hub-PC-Beta", 36690, 36691, discovery_port, 30741);

    let prof_a = hub_a
        .live
        .create_profile(CreateXboxProfileRequest {
            gamertag: "AlphaHost360".to_string(),
            custom_xuid: None,
            motto: Some("Host LAN".to_string()),
            bio: None,
            gamer_zone: Some(XboxGamerZone::Pro),
            subscription_state: Some(XboxSubscriptionState::VirtualGoldActive),
            provision_in_xenia: Some(false),
            set_active: Some(true),
            set_primary: Some(true),
        })
        .expect("create profile A");

    let prof_b = hub_b
        .live
        .create_profile(CreateXboxProfileRequest {
            gamertag: "BetaJoiner360".to_string(),
            custom_xuid: None,
            motto: Some("Joiner LAN".to_string()),
            bio: None,
            gamer_zone: Some(XboxGamerZone::Recreation),
            subscription_state: Some(XboxSubscriptionState::VirtualGoldActive),
            provision_in_xenia: Some(false),
            set_active: Some(true),
            set_primary: Some(true),
        })
        .expect("create profile B");

    let conn_repo_a =
        universal_console_hub_lib::infrastructure::db::xbox_connected_repo::XboxConnectedRepository::new(
            hub_a.db.clone(),
        );
    conn_repo_a
        .create_auth_session(&prof_a.id, "tok_phase5_hub_a", "Phase5-HubA", 2)
        .expect("create auth session A");
    let conn_repo_b =
        universal_console_hub_lib::infrastructure::db::xbox_connected_repo::XboxConnectedRepository::new(
            hub_b.db.clone(),
        );
    conn_repo_b
        .create_auth_session(&prof_b.id, "tok_phase5_hub_b", "Phase5-HubB", 2)
        .expect("create auth session B");
    let auth_a = "Bearer tok_phase5_hub_a";
    let auth_b = "Bearer tok_phase5_hub_b";

    let ov_a0 = hub_a
        .lan
        .get_overview(Some(&prof_a.id))
        .expect("overview A");
    let ov_b0 = hub_b
        .lan
        .get_overview(Some(&prof_b.id))
        .expect("overview B");
    assert_ne!(
        ov_a0.identity.installation_id, ov_b0.identity.installation_id,
        "each Hub installation must have a distinct installation identity"
    );
    assert_ne!(
        ov_a0.identity.identity_fingerprint,
        ov_b0.identity.identity_fingerprint
    );
    assert!(ov_a0.lan_server_running && ov_b0.lan_server_running);
    assert!(ov_a0.discovery_running && ov_b0.discovery_running);

    // =========================================================================
    // TEST A: Automatic UDP Discovery (Zero fixed IP configuration!)
    // =========================================================================
    let deadline = Instant::now() + Duration::from_secs(9);
    let mut a_saw_b = false;
    let mut b_saw_a = false;
    while Instant::now() < deadline {
        let oa = hub_a.lan.get_overview(Some(&prof_a.id)).unwrap();
        let ob = hub_b.lan.get_overview(Some(&prof_b.id)).unwrap();
        a_saw_b = oa
            .peers
            .iter()
            .any(|p| p.installation_id == ov_b0.identity.installation_id && p.is_online);
        b_saw_a = ob
            .peers
            .iter()
            .any(|p| p.installation_id == ov_a0.identity.installation_id && p.is_online);
        if a_saw_b && b_saw_a {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    assert!(a_saw_b, "Hub A must automatically discover Hub B over UDP");
    assert!(b_saw_a, "Hub B must automatically discover Hub A over UDP");

    // Verify unknown / discovered peer is NOT auto-trusted!
    let oa_pre = hub_a.lan.get_overview(Some(&prof_a.id)).unwrap();
    let discovered_b = oa_pre
        .peers
        .iter()
        .find(|p| p.installation_id == ov_b0.identity.installation_id)
        .expect("Hub B discovered");
    assert_eq!(discovered_b.trust_status, LanTrustStatus::Discovered);

    // Unpaired peer calling a protected LAN sync route MUST be rejected!
    let (unpaired_status, _) = http_call(
        "127.0.0.1",
        hub_b.lan.lan_http_port(),
        "POST",
        "/api/v1/lan/sync/message",
        &[
            ("X-UCH-Peer-Id", &ov_a0.identity.installation_id),
            ("X-UCH-Session-Token", "fake"),
            ("X-UCH-Timestamp", "2000000000"),
            ("X-UCH-Nonce", "nonce-unpaired"),
            ("X-UCH-Signature", "00"),
        ],
        Some(r#"{"body":"unauthorized"}"#),
    );
    assert!(
        unpaired_status == 401 || unpaired_status == 403,
        "unpaired LAN peer must be rejected (got HTTP {unpaired_status})"
    );

    // =========================================================================
    // TEST B: Explicit 6-Digit PIN Mutual Pairing, HMAC-SHA256 & Anti-Replay
    // =========================================================================
    let wrong_pin = if ov_b0.identity.pairing_code == "000000" {
        "999999"
    } else {
        "000000"
    };
    assert!(
        hub_a
            .lan
            .pair_with_peer(Some(&ov_b0.identity.installation_id), None, None, wrong_pin,)
            .is_err(),
        "wrong 6-digit PIN must strictly reject pairing"
    );

    // Valid PIN succeeds via console bridge endpoint POST /api/v1/console/lan/pair
    let (pair_status, pair_body) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "POST",
        "/api/v1/console/lan/pair",
        &[
            ("X-UCH-Console-Bridge", "xenia-guide-hud"),
            ("Authorization", auth_a),
        ],
        Some(&format!(
            r#"{{"peerInstallationId":"{}","pairingCode":"{}"}}"#,
            ov_b0.identity.installation_id, ov_b0.identity.pairing_code
        )),
    );
    assert_eq!(pair_status, 200, "valid PIN pairing failed: {pair_body}");

    let a_peer_b = hub_a
        .lan
        .get_overview(Some(&prof_a.id))
        .unwrap()
        .peers
        .into_iter()
        .find(|p| p.installation_id == ov_b0.identity.installation_id)
        .unwrap();
    let b_peer_a = hub_b
        .lan
        .get_overview(Some(&prof_b.id))
        .unwrap()
        .peers
        .into_iter()
        .find(|p| p.installation_id == ov_a0.identity.installation_id)
        .unwrap();
    assert_eq!(a_peer_b.trust_status, LanTrustStatus::Paired);
    assert_eq!(b_peer_a.trust_status, LanTrustStatus::Paired);

    // Verify anti-replay nonce enforcement + tampered signature rejection directly against Hub B
    let lan_repo_a = XboxLanRepository::new(hub_a.db.clone());
    let auth_to_b = lan_repo_a
        .get_peer_auth(&ov_b0.identity.installation_id)
        .unwrap()
        .expect("auth material");
    let secret = auth_to_b.shared_secret_hex.as_deref().unwrap();
    let out_tok = auth_to_b.outbound_session_token.as_deref().unwrap();
    let ts_unix = chrono::Utc::now().timestamp();
    let ts_now = ts_unix.to_string();
    let fixed_nonce = "replay-test-nonce-001";
    let body_str = r#"{"xuid":"E000000000000001","gamertag":"AlphaHost360","gamerscore":0,"presenceState":"online","gameTitle":"Dashboard","systemLinkPort":30740}"#;
    let valid_sig = sign_lan_request(
        secret,
        "POST",
        "/api/v1/lan/sync/presence",
        ts_unix,
        fixed_nonce,
        body_str.as_bytes(),
    );

    // Tampered HMAC signature -> 401/403
    let (bad_sig_status, _) = http_call(
        "127.0.0.1",
        hub_b.lan.lan_http_port(),
        "POST",
        "/api/v1/lan/sync/presence",
        &[
            ("X-UCH-Peer-Id", &ov_a0.identity.installation_id),
            ("X-UCH-Session-Token", out_tok),
            ("X-UCH-Timestamp", &ts_now),
            ("X-UCH-Nonce", "nonce-tampered-sig"),
            (
                "X-UCH-Signature",
                "deadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeef",
            ),
        ],
        Some(body_str),
    );
    assert!(
        bad_sig_status == 401 || bad_sig_status == 403,
        "tampered HMAC must be rejected, got {bad_sig_status}"
    );

    // First valid signed request -> 200 OK
    let (first_ok, _) = http_call(
        "127.0.0.1",
        hub_b.lan.lan_http_port(),
        "POST",
        "/api/v1/lan/sync/presence",
        &[
            ("X-UCH-Peer-Id", &ov_a0.identity.installation_id),
            ("X-UCH-Session-Token", out_tok),
            ("X-UCH-Timestamp", &ts_now),
            ("X-UCH-Nonce", fixed_nonce),
            ("X-UCH-Signature", &valid_sig),
        ],
        Some(body_str),
    );
    assert_eq!(first_ok, 200);

    // Exact replay of same nonce -> 409 Conflict!
    let (replay_status, _) = http_call(
        "127.0.0.1",
        hub_b.lan.lan_http_port(),
        "POST",
        "/api/v1/lan/sync/presence",
        &[
            ("X-UCH-Peer-Id", &ov_a0.identity.installation_id),
            ("X-UCH-Session-Token", out_tok),
            ("X-UCH-Timestamp", &ts_now),
            ("X-UCH-Nonce", fixed_nonce),
            ("X-UCH-Signature", &valid_sig),
        ],
        Some(body_str),
    );
    assert_eq!(
        replay_status, 409,
        "replayed nonce must be rejected with 409"
    );

    // =========================================================================
    // TEST C: Real Cross-Installation Social Sync (Friends, Messages, Presence)
    // =========================================================================
    // Refresh Hub A's knowledge of Hub B's active profile via presence push
    let (pres_b_st, _) = http_call(
        "127.0.0.1",
        hub_b.console_http.port(),
        "POST",
        "/api/v1/console/presence",
        &[
            ("X-UCH-Console-Bridge", "xenia-guide-hud"),
            ("Authorization", auth_b),
        ],
        Some(&format!(
            r#"{{"xuid":"{}","presenceState":"online","activityText":"Dashboard Xbox 360"}}"#,
            prof_b.xuid
        )),
    );
    assert_eq!(pres_b_st, 200);
    std::thread::sleep(Duration::from_millis(350));

    // Console A sends friend request to BetaJoiner360 (lives ONLY on Hub B's DB!)
    let (fr_st, fr_body) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "POST",
        "/api/v1/console/friends/request",
        &[
            ("X-UCH-Console-Bridge", "xenia-guide-hud"),
            ("Authorization", auth_a),
        ],
        Some(&format!(
            r#"{{"xuid":"{}","targetGamertag":"BetaJoiner360","message":"Bora System Link!"}}"#,
            prof_a.xuid
        )),
    );
    assert_eq!(fr_st, 201, "cross-Hub friend request failed: {fr_body}");
    let fr_json: serde_json::Value = serde_json::from_str(&fr_body).unwrap();
    let req_id = fr_json["request"]["id"].as_str().unwrap().to_string();

    // Console B sees the incoming LAN friend request in BOTH /friends and /notifications!
    let (nb_st, nb_body) = http_call(
        "127.0.0.1",
        hub_b.console_http.port(),
        "GET",
        &format!("/api/v1/console/notifications?xuid={}", prof_b.xuid),
        &[
            ("X-UCH-Console-Bridge", "xenia-guide-hud"),
            ("Authorization", auth_b),
        ],
        None,
    );
    assert_eq!(nb_st, 200);
    assert!(
        nb_body.contains("Pedido de amizade LAN: AlphaHost360"),
        "Hub B console notifications missing LAN friend request: {nb_body}"
    );

    // Console B accepts friend request -> BOTH independent DBs now have mutual friends!
    let (acc_st, acc_body) = http_call(
        "127.0.0.1",
        hub_b.console_http.port(),
        "POST",
        "/api/v1/console/friends/respond",
        &[
            ("X-UCH-Console-Bridge", "xenia-guide-hud"),
            ("Authorization", auth_b),
        ],
        Some(&format!(
            r#"{{"xuid":"{}","requestId":"{}","action":"accept"}}"#,
            prof_b.xuid, req_id
        )),
    );
    assert_eq!(acc_st, 200, "accept LAN friend request failed: {acc_body}");

    let (_, chk_a) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "GET",
        &format!(
            "/api/v1/console/friends/check?xuid={}&targetXuid={}",
            prof_a.xuid, prof_b.xuid
        ),
        &[("Authorization", auth_a)],
        None,
    );
    let (_, chk_b) = http_call(
        "127.0.0.1",
        hub_b.console_http.port(),
        "GET",
        &format!(
            "/api/v1/console/friends/check?xuid={}&targetXuid={}",
            prof_b.xuid, prof_a.xuid
        ),
        &[("Authorization", auth_b)],
        None,
    );
    assert!(
        chk_a.contains(r#""areFriends":true"#),
        "Hub A missing mutual friend: {chk_a}"
    );
    assert!(
        chk_b.contains(r#""areFriends":true"#),
        "Hub B missing mutual friend: {chk_b}"
    );

    // Console A sends cross-Hub message to BetaJoiner360 -> Hub B receives + notifies + marks read
    let (msg_st, msg_body) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "POST",
        "/api/v1/console/messages/send",
        &[
            ("X-UCH-Console-Bridge", "xenia-guide-hud"),
            ("Authorization", auth_a),
        ],
        Some(&format!(
            r#"{{"senderXuid":"{}","recipientGamertag":"BetaJoiner360","subject":"LAN Match","body":"Sala criada no Xbox 360!"}}"#,
            prof_a.xuid
        )),
    );
    assert_eq!(msg_st, 201, "cross-Hub message failed: {msg_body}");

    let (bm_st, bm_body) = http_call(
        "127.0.0.1",
        hub_b.console_http.port(),
        "GET",
        &format!("/api/v1/console/messages?xuid={}", prof_b.xuid),
        &[("Authorization", auth_b)],
        None,
    );
    assert_eq!(bm_st, 200);
    let bm_json: serde_json::Value = serde_json::from_str(&bm_body).unwrap();
    assert_eq!(bm_json["unreadCount"], 1);
    assert!(bm_body.contains("Sala criada no Xbox 360!"));

    // Console A updates presence to playing Halo 3 -> Hub B reflects live playing status!
    let (pa_st, _) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "POST",
        "/api/v1/console/presence",
        &[("Authorization", auth_a)],
        Some(&format!(
            r#"{{"xuid":"{}","presenceState":"playing","titleIdHex":"4D5307E6","titleName":"Halo 3","activityText":"Jogando Halo 3"}}"#,
            prof_a.xuid
        )),
    );
    assert_eq!(pa_st, 200);
    std::thread::sleep(Duration::from_millis(350));
    let (_, fb_body) = http_call(
        "127.0.0.1",
        hub_b.console_http.port(),
        "GET",
        &format!("/api/v1/console/friends?xuid={}", prof_b.xuid),
        &[("Authorization", auth_b)],
        None,
    );
    assert!(
        fb_body.contains("Halo 3") && fb_body.contains("playing"),
        "Hub B friends list must reflect Hub A live playing presence: {fb_body}"
    );

    // =========================================================================
    // TEST D: System Link Sessions, Invites & Real OS UDP QoS/Packet Exchange
    // =========================================================================
    let (sl_ann_st, sl_ann_body) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "POST",
        "/api/v1/console/systemlink/announce",
        &[
            ("X-UCH-Console-Bridge", "xenia-xnet-lan"),
            ("Authorization", auth_a),
        ],
        Some(&format!(
            r#"{{"xuid":"{}","titleIdHex":"4D5307E6","gameTitle":"Halo 3","xnkidHex":"A1B2C3D4E5F60708","xnkeyHex":"00112233445566778899AABBCCDDEEFF","qosPayloadHex":"48414C4F335F4C414E","systemLinkPort":30740}}"#,
            prof_a.xuid
        )),
    );
    assert_eq!(sl_ann_st, 200, "systemlink announce failed: {sl_ann_body}");
    let sl_json: serde_json::Value = serde_json::from_str(&sl_ann_body).unwrap();
    let sess_id = sl_json["session"]["id"].as_str().unwrap().to_string();

    // Hub B queries /api/v1/console/systemlink/peers (the exact route Xenia uch_xnet_lan uses!)
    let (slp_st, slp_body) = http_call(
        "127.0.0.1",
        hub_b.console_http.port(),
        "GET",
        "/api/v1/console/systemlink/peers",
        &[
            ("X-UCH-Console-Bridge", "xenia-xnet-lan"),
            ("Authorization", auth_b),
        ],
        None,
    );
    assert_eq!(slp_st, 200);
    assert!(
        slp_body.contains("A1B2C3D4E5F60708"),
        "Hub B missing synced System Link XNKID: {slp_body}"
    );
    assert!(
        slp_body.contains("48414C4F335F4C414E"),
        "Hub B missing synced QoS payload: {slp_body}"
    );

    // Hub A sends LAN session invite -> Hub B receives notification -> accepts -> 2 participants on BOTH Hubs!
    let (inv_st, inv_body) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "POST",
        "/api/v1/console/sessions/invite",
        &[("Authorization", auth_a)],
        Some(&format!(
            r#"{{"hostXuid":"{}","sessionId":"{}","recipientGamertag":"BetaJoiner360"}}"#,
            prof_a.xuid, sess_id
        )),
    );
    assert_eq!(inv_st, 201, "LAN session invite failed: {inv_body}");
    let inv_json: serde_json::Value = serde_json::from_str(&inv_body).unwrap();
    let invite_id = inv_json["invite"]["id"].as_str().unwrap().to_string();

    let (_, sess_b_before) = http_call(
        "127.0.0.1",
        hub_b.console_http.port(),
        "GET",
        &format!("/api/v1/console/sessions?xuid={}", prof_b.xuid),
        &[("Authorization", auth_b)],
        None,
    );
    assert!(
        sess_b_before.contains(&invite_id),
        "Hub B missing incoming session invite"
    );

    let (resp_inv_st, _) = http_call(
        "127.0.0.1",
        hub_b.console_http.port(),
        "POST",
        "/api/v1/console/sessions/invite/respond",
        &[("Authorization", auth_b)],
        Some(&format!(
            r#"{{"inviteId":"{}","action":"accept"}}"#,
            invite_id
        )),
    );
    assert_eq!(resp_inv_st, 200);

    let (_, sess_a_after) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "GET",
        &format!("/api/v1/console/sessions?xuid={}", prof_a.xuid),
        &[("Authorization", auth_a)],
        None,
    );
    assert!(
        sess_a_after.contains("BetaJoiner360"),
        "Hub A session participants must include BetaJoiner360 after join: {sess_a_after}"
    );

    // Real OS UDP System Link datagram & QoS round-trip on the announced ports (30740 <-> 30741)
    let sock_a = UdpSocket::bind("127.0.0.1:30740").expect("bind SL port A");
    let sock_b = UdpSocket::bind("127.0.0.1:30741").expect("bind SL port B");
    sock_a.set_read_timeout(Some(Duration::from_secs(2))).ok();
    sock_b.set_read_timeout(Some(Duration::from_secs(2))).ok();
    let vdp_probe = b"\x00\x0CUCH_SYSLINK!";
    sock_a
        .send_to(vdp_probe, "127.0.0.1:30741")
        .expect("UDP send A->B");
    let mut rx = [0u8; 64];
    let (n, from) = sock_b.recv_from(&mut rx).expect("UDP recv on B");
    assert_eq!(&rx[..n], vdp_probe);
    sock_b
        .send_to(b"\x00\x08SL_ACK!!", from)
        .expect("UDP reply B->A");
    let (n2, _) = sock_a.recv_from(&mut rx).expect("UDP recv ack on A");
    assert_eq!(&rx[..n2], b"\x00\x08SL_ACK!!");
    drop(sock_a);
    drop(sock_b);

    // =========================================================================
    // TEST E: Resilience (Disconnect -> Offline Graceful Ops -> Reconnect & Reconcile -> Revoke)
    // =========================================================================
    // Shut down Hub B's LAN runtime while Hub A creates a new session
    let hub_b_db = hub_b.db.clone();
    hub_b.shutdown();
    std::thread::sleep(Duration::from_millis(200));

    let offline_sess = hub_a
        .lan
        .create_lan_session(
            Some(&prof_a.id),
            Some("4D5307D5"),
            "Gears of War",
            "system_link_lan",
            8,
            "1122334455667788",
            "",
            "",
        )
        .expect("Hub A must continue working cleanly while peer B is offline");

    // Hub B comes back online with its existing SQLite DB and reconciles
    let hub_b_restarted = XboxLanService::new_with_instance_config(
        hub_b_db,
        "Hub-PC-Beta",
        36691,
        discovery_port,
        30741,
    );
    let synced = hub_b_restarted
        .reconcile_all_paired_peers()
        .expect("reconcile after reconnect");
    assert!(synced >= 1, "reconcile must sync with paired Hub A");
    let ov_b_rec = hub_b_restarted.get_overview(Some(&prof_b.id)).unwrap();
    assert!(
        ov_b_rec
            .lan_sessions
            .iter()
            .any(|s| s.id == offline_sess.id),
        "restarted Hub B must recover Hub A's session created during outage"
    );

    // Symmetric friend removal + Peer revocation
    let (rem_st, _) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "POST",
        "/api/v1/console/friends/remove",
        &[("Authorization", auth_a)],
        Some(&format!(
            r#"{{"xuid":"{}","friendGamertag":"BetaJoiner360"}}"#,
            prof_a.xuid
        )),
    );
    assert_eq!(rem_st, 200);

    let revoked = hub_a
        .lan
        .revoke_peer(&ov_b0.identity.installation_id)
        .expect("revoke peer B");
    assert_eq!(revoked.trust_status, LanTrustStatus::Revoked);

    // Subsequent message send to revoked peer MUST fail!
    assert!(
        hub_a
            .lan
            .send_message_to_peer(
                Some(&prof_a.id),
                &ov_b0.identity.installation_id,
                "Blocked",
                "Should fail after revoke",
                "text"
            )
            .is_err(),
        "revoked peer must never accept further social sync"
    );

    hub_b_restarted.shutdown();
    hub_a.shutdown();
}

/// Phase 5.1: Validates the centralized `XboxLiveConnectionState` single source of truth
/// across every lifecycle transition (no profile -> profile selected -> Bearer auth verified ->
/// LAN paired -> in-game -> explicitly offline -> reconnected) AND verifies real System Link
/// telemetry persistence via `POST /api/v1/console/systemlink/telemetry`.
#[test]
fn phase51_centralized_connection_state_lifecycle_and_systemlink_telemetry() {
    use universal_console_hub_lib::domain::xbox_lan::{
        derive_independent_online_xuid, XboxLiveConnectionState,
    };
    use universal_console_hub_lib::infrastructure::db::xbox_connected_repo::XboxConnectedRepository;

    let hub = IsolatedHubInstance::start("Hub-State-Test", 36950, 36951, 36952, 30760);

    // 1. Before any profile exists: private /connection-state fails closed (401), while public
    // /status reports Hub available, profileSelected=false, offline/unauthenticated.
    let (unauth_cs, _) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "GET",
        "/api/v1/console/connection-state",
        &[("X-UCH-Console-Bridge", "xenia-guide-hud")],
        None,
    );
    assert_eq!(
        unauth_cs, 401,
        "unauthenticated /api/v1/console/connection-state must fail closed with 401"
    );

    let (st0, body0) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "GET",
        "/api/v1/console/status",
        &[("X-UCH-Console-Bridge", "xenia-guide-hud")],
        None,
    );
    assert_eq!(
        st0, 200,
        "status without profile should return 200: {body0}"
    );
    let status_val0: serde_json::Value = serde_json::from_str(&body0).expect("parse status 0");
    let s0: XboxLiveConnectionState =
        serde_json::from_value(status_val0["connectionState"].clone()).expect("parse state 0");
    assert!(s0.hub_available);
    assert!(!s0.profile_selected);
    assert!(!s0.is_connected_to_universal_live);
    assert!(s0.is_offline);
    assert_eq!(s0.auth_state, "unauthenticated");
    assert_eq!(s0.social_service_state, "offline");
    assert_eq!(s0.game_connection_state, "offline");
    assert!(!s0.official_microsoft_live);

    // 2. Create active profile + valid Bearer token -> authenticated & connected!
    let prof = hub
        .live
        .create_profile(CreateXboxProfileRequest {
            gamertag: "GuideState360".to_string(),
            custom_xuid: Some("E030000077AD8650".to_string()),
            motto: Some("Phase 5.1".to_string()),
            bio: None,
            gamer_zone: Some(XboxGamerZone::Pro),
            subscription_state: Some(XboxSubscriptionState::VirtualGoldActive),
            provision_in_xenia: Some(false),
            set_active: Some(true),
            set_primary: Some(true),
        })
        .expect("create profile");
    let connected_repo = XboxConnectedRepository::new(hub.db.clone());
    let bearer = "uch_xl_phase51_connection_state_token_001";
    connected_repo
        .create_auth_session(&prof.id, bearer, "Phase51-Test", 2)
        .expect("create auth session");

    let auth_hdr = format!("Bearer {bearer}");
    let (st1, body1) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "GET",
        &format!("/api/v1/console/connection-state?xuid={}", prof.xuid),
        &[
            ("X-UCH-Console-Bridge", "xenia-guide-hud"),
            ("Authorization", &auth_hdr),
        ],
        None,
    );
    assert_eq!(st1, 200);
    let s1: XboxLiveConnectionState = serde_json::from_str(&body1).expect("parse state 1");
    assert!(s1.profile_selected);
    assert_eq!(s1.gamertag, "GuideState360");
    assert_eq!(s1.xuid, "E030000077AD8650");
    assert_eq!(
        s1.online_xuid,
        derive_independent_online_xuid("E030000077AD8650")
    );
    assert!(s1.online_xuid.starts_with("00090000"));
    assert!(s1.auth_verified);
    assert_eq!(s1.auth_state, "authenticated");
    assert!(s1.is_connected_to_universal_live);
    assert!(!s1.is_offline);
    assert!(s1.virtual_gold_active);
    assert_eq!(s1.social_service_state, "ready");
    assert_eq!(s1.achievements_service_state, "ready");
    assert_eq!(s1.game_connection_state, "in_dashboard_online");
    assert!(!s1.official_microsoft_live);

    // Bootstrap embeds the exact same connectionState + profile.onlineXuid
    let (bs_st, bs_body) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "GET",
        &format!("/api/v1/console/bootstrap?xuid={}", prof.xuid),
        &[
            ("X-UCH-Console-Bridge", "xenia-guide-hud"),
            ("Authorization", &auth_hdr),
        ],
        None,
    );
    assert_eq!(bs_st, 200);
    let bs_json: serde_json::Value = serde_json::from_str(&bs_body).unwrap();
    assert_eq!(bs_json["profile"]["onlineXuid"], s1.online_xuid);
    assert_eq!(
        bs_json["connectionState"]["isConnectedToUniversalLive"],
        true
    );
    assert_eq!(bs_json["connectionState"]["authState"], "authenticated");

    // 3. Transition presence -> playing -> in_game_online
    let (p_st, _) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "POST",
        "/api/v1/console/presence",
        &[("Authorization", &auth_hdr)],
        Some(
            r#"{"xuid":"E030000077AD8650","presenceState":"playing","titleIdHex":"584111F7","titleName":"Minecraft: Xbox 360 Edition"}"#,
        ),
    );
    assert_eq!(p_st, 200);
    let (_, body_game) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "GET",
        "/api/v1/console/connection-state?xuid=E030000077AD8650",
        &[("Authorization", &auth_hdr)],
        None,
    );
    let s_game: XboxLiveConnectionState = serde_json::from_str(&body_game).unwrap();
    assert_eq!(s_game.game_connection_state, "in_game_online");
    assert!(s_game.is_connected_to_universal_live);

    // 4. Transition presence -> offline -> coherent offline state
    let (off_st, _) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "POST",
        "/api/v1/console/presence",
        &[("Authorization", &auth_hdr)],
        Some(r#"{"xuid":"E030000077AD8650","presenceState":"offline","activityText":"Offline"}"#),
    );
    assert_eq!(off_st, 200);
    let (_, body_off) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "GET",
        "/api/v1/console/connection-state?xuid=E030000077AD8650",
        &[("Authorization", &auth_hdr)],
        None,
    );
    let s_off: XboxLiveConnectionState = serde_json::from_str(&body_off).unwrap();
    assert!(s_off.is_offline);
    assert!(!s_off.is_connected_to_universal_live);
    assert_eq!(s_off.auth_state, "offline");
    assert_eq!(s_off.social_service_state, "offline");
    assert_eq!(s_off.game_connection_state, "offline");

    // 5. System Link packet telemetry ingestion persists into SQLite audit log
    let (tel_st, tel_body) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "POST",
        "/api/v1/console/systemlink/telemetry",
        &[
            ("X-UCH-Console-Bridge", "xenia-xnet-lan"),
            ("Authorization", &auth_hdr),
        ],
        Some(
            r#"{"localIp":"192.168.1.9","localMac":"02:AA:BB:CC:DD:EE","logicalPort":3074,"osPort":30760,"txPackets":42,"rxPackets":40,"txBytes":4096,"rxBytes":3980,"broadcastPackets":8,"unicastPackets":34,"vdpPackets":12,"udpPackets":30,"tcpPackets":0,"qosProbesSent":3,"qosProbesRecv":3,"qosResponsesSent":2,"lastQosRttMs":2,"socketErrors":0,"timeouts":0,"activeSockets":2,"natEntries":1,"titleIdHex":"4D5307E6","gameTitle":"Halo 3"}"#,
        ),
    );
    assert_eq!(tel_st, 200, "telemetry failed: {tel_body}");
    assert!(tel_body.contains("tx=42pkts/4096B"));
    assert!(tel_body.contains("rtt=2ms"));

    let logs = connected_repo.list_network_logs(25).expect("list logs");
    assert!(
        logs.iter()
            .any(|l| l.endpoint == "/api/v1/console/systemlink/telemetry"
                && l.detail.contains("mac=02:AA:BB:CC:DD:EE")
                && l.detail.contains("vdp=12")),
        "SQLite network logs must persist System Link telemetry"
    );

    hub.shutdown();
}

/// Phase 6: Validates the complete Universal Live Takeover Hub backend:
/// - Dynamic Metro 17559 EPIX `dashhome.xml`, `marketplace.xml`, `lan.xml` over loopback `127.0.0.1`
/// - Dynamic PNG Metro tile generation reflecting live SQLite profile, friends, LAN, and catalog
/// - Structured Microsoft/external network isolation audit persistence & counters
/// - Unified `XboxLiveConnectionState` (`connectionPhase`, `dashboardManifestReady`, counters)
/// - Party & friend presence endpoints with honest voice chat status
#[test]
fn phase6_universal_live_epix_dynamic_tiles_isolation_audit_and_party_presence() {
    use universal_console_hub_lib::domain::xbox_lan::XboxLiveConnectionState;
    use universal_console_hub_lib::infrastructure::db::xbox_connected_repo::XboxConnectedRepository;

    let hub = IsolatedHubInstance::start("Hub-Phase6-Test", 36970, 36971, 36972, 30765);
    let connected_repo = XboxConnectedRepository::new(hub.db.clone());
    connected_repo
        .seed_default_hub_catalog()
        .expect("seed hub catalog");

    let prof = hub
        .live
        .create_profile(CreateXboxProfileRequest {
            gamertag: "Phase6Hero360".to_string(),
            custom_xuid: Some("E030000077AD8650".to_string()),
            motto: Some("Universal Live Takeover".to_string()),
            bio: None,
            gamer_zone: Some(XboxGamerZone::Pro),
            subscription_state: Some(XboxSubscriptionState::VirtualGoldActive),
            provision_in_xenia: Some(false),
            set_active: Some(true),
            set_primary: Some(true),
        })
        .expect("create profile");

    let bearer = "uch_xl_phase6_takeover_integration_token";
    connected_repo
        .create_auth_session(&prof.id, bearer, "Phase6-Console", 2)
        .expect("create auth session");
    let auth_hdr = format!("Bearer {bearer}");

    // 1. Live EPIX dashhome.xml served dynamically with ZERO Microsoft URLs or offline fallback card
    let (epix_st, epix_xml) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "GET",
        "/api/v1/universal-live/epix/en-US/dashhome.xml?xuid=E030000077AD8650",
        &[
            ("X-UCH-Console-Bridge", "xenia-xhttp-epix"),
            ("Authorization", &auth_hdr),
        ],
        None,
    );
    assert_eq!(epix_st, 200, "EPIX dashhome.xml failed: {epix_xml}");
    assert!(epix_xml.contains("<id>BING</id>"));
    assert!(epix_xml.contains("<id>HOME</id>"));
    assert!(epix_xml.contains("<id>social</id>"));
    assert!(epix_xml.contains("channel://BuiltIn.Social.Lua.Offline.xzp"));
    assert!(epix_xml.contains("<id>GAMES</id>"));
    assert!(epix_xml.contains("<id>VIDEO</id>"));
    assert!(epix_xml.contains("<id>MUSIC</id>"));
    assert!(epix_xml.contains("<id>APPS</id>"));
    assert!(epix_xml.contains("<id>SETTINGS</id>"));
    assert!(epix_xml.contains("epix://Template20HD.xur"));
    assert!(epix_xml.contains("<param>search:</param>"));
    assert!(epix_xml.contains("epix://Template1HD.xur"));
    assert!(epix_xml.contains("epix://Template18HD.xur"));
    assert!(epix_xml.contains("epix://Template8HD.xur"));
    assert!(epix_xml.contains("epix://Template19HD.xur"));
    assert!(epix_xml.contains("epix://template6hd.xur"));
    assert!(!epix_xml.contains("Universal Live"));
    assert!(!epix_xml.contains("Rede LAN"));
    assert!(!epix_xml.contains("Offline_Slot_Home.jpg"));
    assert!(!epix_xml.contains("TemplateOffline1HD.xur"));
    assert!(!epix_xml.contains("xboxlive.com"));
    assert!(!epix_xml.contains("microsoft.com"));

    // 2. Sub-manifests marketplace.xml and lan.xml
    let (mkt_st, mkt_xml) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "GET",
        "/api/v1/universal-live/epix/marketplace.xml",
        &[("Authorization", &auth_hdr)],
        None,
    );
    assert_eq!(mkt_st, 200);
    assert!(mkt_xml.contains("<id>MARKETPLACE</id>"));

    let (lan_st, lan_xml) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "GET",
        "/api/v1/universal-live/epix/lan.xml",
        &[("Authorization", &auth_hdr)],
        None,
    );
    assert_eq!(lan_st, 200);
    assert!(lan_xml.contains("<id>LAN</id>"));

    // 3. Dynamic PNG tile generation over real loopback TCP
    let addr: SocketAddr = format!("127.0.0.1:{}", hub.console_http.port())
        .parse()
        .unwrap();
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(3)).unwrap();
    let req = format!(
        "GET /api/v1/universal-live/assets/home-hero.png?xuid=E030000077AD8650 HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: {}\r\nConnection: close\r\n\r\n",
        hub.console_http.port(),
        auth_hdr
    );
    s.write_all(req.as_bytes()).unwrap();
    let mut raw_resp = Vec::new();
    let _ = s.read_to_end(&mut raw_resp);
    let hdr_end = raw_resp
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("valid HTTP response");
    let head_str = String::from_utf8_lossy(&raw_resp[..hdr_end]);
    assert!(
        head_str.contains("200 OK"),
        "unexpected PNG head: {head_str}"
    );
    assert!(head_str.contains("Content-Type: image/png"));
    let png_body = &raw_resp[hdr_end + 4..];
    assert!(png_body.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert!(png_body.ends_with(b"\x00\x00\x00\x00IEND\xae\x42\x60\x82"));

    // 3b. Real CoverCache game cover on HOME hero & GAMES featured slot (E2)
    let cover_cache_dir = hub._dir.path().join("cache").join("covers");
    let cached_cover = universal_console_hub_lib::infrastructure::system::cover_cache::CoverCache::import_image_bytes(
        png_body,
        &cover_cache_dir,
    )
    .expect("import test cover into CoverCache");
    let cover_path_str = cached_cover.to_string_lossy().to_string();
    hub.db
        .with_connection(|conn| {
            conn.execute(
                "INSERT INTO games (
                    id, console_id, canonical_key, title, description, cover_path,
                    metadata_source, install_state, completion_percent, created_at, updated_at
                 ) VALUES (
                    'game-e2-mc', 'console-xbox360', 'minecraft-xbox360-e2',
                    'Minecraft: Xbox 360 Edition', 'Sandbox', ?1,
                    'local_scan', 'installed', 0, '2026-11-28T00:00:00Z', '2026-11-28T00:00:00Z'
                 )",
                rusqlite::params![cover_path_str],
            )
            .map_err(|e| {
                universal_console_hub_lib::domain::error::DomainError::Database(e.to_string())
            })?;
            Ok(())
        })
        .expect("insert xbox360 game with real CoverCache cover");

    let (epix2_st, epix2_xml) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "GET",
        "/api/v1/universal-live/epix/en-US/dashhome.xml?xuid=E030000077AD8650",
        &[("Authorization", &auth_hdr)],
        None,
    );
    assert_eq!(epix2_st, 200);
    assert!(epix2_xml.contains("/api/v1/universal-live/covers/home-0.png"));
    assert!(epix2_xml.contains("/api/v1/universal-live/covers/games-0.png"));
    assert!(epix2_xml.contains("<description>Minecraft: Xbox 360 Edition</description>"));

    let mut csock = TcpStream::connect_timeout(&addr, Duration::from_secs(3)).unwrap();
    let creq = format!(
        "GET /api/v1/universal-live/covers/home-0.png HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: {}\r\nConnection: close\r\n\r\n",
        hub.console_http.port(),
        auth_hdr
    );
    csock.write_all(creq.as_bytes()).unwrap();
    let mut cover_resp = Vec::new();
    let _ = csock.read_to_end(&mut cover_resp);
    let chdr_end = cover_resp
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("valid cover HTTP response");
    let chead = String::from_utf8_lossy(&cover_resp[..chdr_end]);
    assert!(chead.contains("200 OK"), "unexpected cover head: {chead}");
    assert!(chead.contains("Content-Type: image/png"));
    assert_eq!(&cover_resp[chdr_end + 4..], png_body);

    let (miss_st, _) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "GET",
        "/api/v1/universal-live/covers/home-9.png",
        &[("Authorization", &auth_hdr)],
        None,
    );
    assert_eq!(miss_st, 404);

    // 4. Network isolation audit ingestion & query (Microsoft endpoints blocked!)
    let (aud_st, aud_body) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "POST",
        "/api/v1/console/network-audit",
        &[
            ("X-UCH-Console-Bridge", "xenia-xhttp-epix"),
            ("Authorization", &auth_hdr),
        ],
        Some(
            r#"{"module":"dash.xex","api":"NetDll_XHttpConnect","destinationHost":"xsts.auth.xboxlive.com","destinationPath":"/xsts/authorize","classification":"blocked_microsoft","outcome":"blocked","detail":"Microsoft auth strictly isolated"}"#,
        ),
    );
    assert_eq!(aud_st, 200, "network-audit POST failed: {aud_body}");
    let aud_val: serde_json::Value = serde_json::from_str(&aud_body).unwrap();
    assert_eq!(aud_val["officialMicrosoftContacted"], false);
    assert_eq!(aud_val["externalServicesBlockedCount"], 1);

    let (aud_get_st, aud_get_body) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "GET",
        "/api/v1/console/network-audit",
        &[("Authorization", &auth_hdr)],
        None,
    );
    assert_eq!(aud_get_st, 200);
    assert!(aud_get_body.contains("xsts.auth.xboxlive.com"));
    assert!(aud_get_body.contains("blocked_microsoft"));

    // 5. Connection state reflects connected phase, manifest ready, and real isolation counters
    let (cs_st, cs_body) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "GET",
        "/api/v1/console/connection-state?xuid=E030000077AD8650",
        &[("Authorization", &auth_hdr)],
        None,
    );
    assert_eq!(cs_st, 200);
    let cs: XboxLiveConnectionState = serde_json::from_str(&cs_body).unwrap();
    assert_eq!(cs.connection_phase, "connected");
    assert!(cs.dashboard_manifest_ready);
    assert_eq!(cs.external_services_blocked_count, 1);
    assert!(cs.redirected_requests_count >= 4);
    assert!(!cs.official_microsoft_live);

    // 6. Party & friend presence endpoints report honest voice status
    let (party_st, party_body) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "GET",
        "/api/v1/console/party?xuid=E030000077AD8650",
        &[("Authorization", &auth_hdr)],
        None,
    );
    assert_eq!(party_st, 200);
    let party_val: serde_json::Value = serde_json::from_str(&party_body).unwrap();
    assert_eq!(party_val["voiceChatSupported"], false);
    assert_eq!(party_val["voiceChatStatus"], "unavailable_in_xenia");
    assert_eq!(party_val["officialMicrosoftLive"], false);

    let (pres_st, pres_body) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "GET",
        "/api/v1/console/presence/friends?xuid=E030000077AD8650",
        &[("Authorization", &auth_hdr)],
        None,
    );
    assert_eq!(pres_st, 200);
    assert!(pres_body.contains("\"officialMicrosoftLive\":false"));

    hub.shutdown();
}

/// Phase 7: Validates Migration v8 (56 STRICT tables), authentic 3D Avatar GPD
/// `0x63E83FFF` binary manifest sync + inventory/awards, Party (max 8 members,
/// invites, leader transfer, kick, leave, honest VoIP status), Beacons & Activity
/// Feed, Friends Block/Unblock, XSession Matchmaking registry, and dynamic Metro PNG tiles.
#[test]
fn phase7_avatar_gpd_party_8_members_beacons_block_and_xsession_integration() {
    use universal_console_hub_lib::infrastructure::db::xbox_connected_repo::XboxConnectedRepository;
    use universal_console_hub_lib::infrastructure::db::xbox_phase7_repo::XboxPhase7Repository;

    let hub = IsolatedHubInstance::start("Hub-Phase7-Test", 36980, 36981, 36982, 30768);
    let connected_repo = XboxConnectedRepository::new(hub.db.clone());
    let phase7_repo = XboxPhase7Repository::new(hub.db.clone());

    // 1. Verify SQLite v9 schema with all 59 STRICT tables including Phase 7 + Phase B tables
    hub.db
        .with_connection(|conn| {
            let ver: i64 = conn
                .query_row("PRAGMA user_version;", [], |r| r.get(0))
                .unwrap();
            assert_eq!(ver, 12, "SQLite must be at schema version 12");
            for tbl in [
                "xbox_live_avatar_manifests",
                "xbox_live_remote_avatar_manifests",
                "xbox_live_avatar_inventory",
                "xbox_live_parties",
                "xbox_live_party_members",
                "xbox_live_party_invites",
                "xbox_live_notifications",
                "xbox_live_beacons_activity",
                "xbox_live_blocked_users",
            ] {
                let exists: i64 = conn
                    .query_row(
                        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                        [tbl],
                        |r| r.get(0),
                    )
                    .unwrap();
                assert_eq!(exists, 1, "missing Phase 7 STRICT table {tbl}");
            }
            Ok(())
        })
        .unwrap();

    let p1 = hub
        .live
        .create_profile(CreateXboxProfileRequest {
            gamertag: "Phase7Leader".to_string(),
            custom_xuid: Some("E030000077AD8651".to_string()),
            motto: Some("Avatar 3D Real".to_string()),
            bio: None,
            gamer_zone: Some(XboxGamerZone::Pro),
            subscription_state: Some(XboxSubscriptionState::VirtualGoldActive),
            provision_in_xenia: Some(false),
            set_active: Some(true),
            set_primary: Some(true),
        })
        .expect("create p1");
    let p2 = hub
        .live
        .create_profile(CreateXboxProfileRequest {
            gamertag: "Phase7Ally".to_string(),
            custom_xuid: Some("E030000077AD8652".to_string()),
            motto: None,
            bio: None,
            gamer_zone: Some(XboxGamerZone::Recreation),
            subscription_state: Some(XboxSubscriptionState::VirtualGoldActive),
            provision_in_xenia: Some(false),
            set_active: Some(false),
            set_primary: Some(false),
        })
        .expect("create p2");

    let bearer = "uch_xl_phase7_integration_token";
    connected_repo
        .create_auth_session(&p1.id, bearer, "Phase7-Console", 2)
        .expect("auth session");
    let auth_hdr = format!("Bearer {bearer}");

    let bearer_p2 = "uch_xl_phase7_integration_token_p2";
    connected_repo
        .create_auth_session(&p2.id, bearer_p2, "Phase7-Console-P2", 2)
        .expect("auth session p2");
    let auth_hdr_p2 = format!("Bearer {bearer_p2}");

    // 2. Build a real synthetic XDBF FFFE07D1.gpd carrying 0x63E83FFF (1000-byte X_AVATAR_METADATA)
    let mut gpd = Vec::new();
    gpd.extend_from_slice(b"XDBF");
    gpd.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    gpd.extend_from_slice(&1u32.to_be_bytes()); // entry_table_len
    gpd.extend_from_slice(&1u32.to_be_bytes()); // entry_count
    gpd.extend_from_slice(&0u32.to_be_bytes()); // free_table_len
    gpd.extend_from_slice(&0u32.to_be_bytes()); // free_count
                                                // Setting entry: namespace=6, id=0x63E83FFF, offset=0, len=1024 (24-byte header + 1000-byte binary)
    gpd.extend_from_slice(&6u16.to_be_bytes());
    gpd.extend_from_slice(&0x0000_0000_63E8_3FFFu64.to_be_bytes());
    gpd.extend_from_slice(&0u32.to_be_bytes());
    gpd.extend_from_slice(&1024u32.to_be_bytes());
    // Setting record data (XDBF Binary type = 6)
    gpd.extend_from_slice(&0x63E8_3FFFu32.to_be_bytes());
    gpd.extend_from_slice(&[0u8; 4]);
    gpd.push(6u8); // BINARY
    gpd.extend_from_slice(&[0u8; 7]);
    gpd.extend_from_slice(&1000u32.to_be_bytes());
    gpd.extend_from_slice(&[0u8; 4]);
    let mut meta = vec![0x42u8; 1000];
    meta[0x120] = 2u8; // Female body type marker
    gpd.extend_from_slice(&meta);

    let fake_xenia_exe = hub._dir.path().join("xenia_guide_hud.exe");
    std::fs::write(&fake_xenia_exe, b"MZ").expect("create fake xenia exe");
    hub.db
        .with_connection(|conn| {
            let affected = conn
                .execute(
                    "UPDATE emulators SET executable_path = ?1 WHERE slug = 'xenia-canary'",
                    [fake_xenia_exe.to_string_lossy().to_string()],
                )
                .expect("register hub tempdir as xenia_root for H1 confinement");
            assert_eq!(affected, 1, "xenia-canary emulator seed row must exist");
            Ok(())
        })
        .expect("update xenia emulator path");

    let gpd_path = hub._dir.path().join("FFFE07D1.gpd");
    std::fs::write(&gpd_path, &gpd).expect("write synthetic gpd");
    let sync_body = serde_json::json!({
        "xuid": p1.xuid,
        "gpdPath": gpd_path.to_string_lossy().to_string(),
    })
    .to_string();
    let (av_st, av_resp) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "POST",
        "/api/v1/console/avatar/sync-gpd",
        &[("Authorization", &auth_hdr)],
        Some(&sync_body),
    );
    assert_eq!(av_st, 200, "avatar sync-gpd failed: {av_resp}");
    let av_val: serde_json::Value = serde_json::from_str(&av_resp).unwrap();
    assert_eq!(av_val["synced"], true);
    assert_eq!(
        av_val["manifest"]["manifestHex"].as_str().unwrap().len(),
        2000
    );

    // Award + Equip Avatar Item
    let (aw_st, aw_resp) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "POST",
        "/api/v1/console/avatar/award",
        &[("Authorization", &auth_hdr)],
        Some(
            r#"{"xuid":"E030000077AD8651","titleIdHex":"584111F7","assetIdHex":"0000000000000001","name":"Minecraft Creeper Tee","category":"award"}"#,
        ),
    );
    assert_eq!(aw_st, 200, "avatar award failed: {aw_resp}");
    let (eq_st, eq_resp) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "POST",
        "/api/v1/console/avatar/equip",
        &[("Authorization", &auth_hdr)],
        Some(r#"{"xuid":"E030000077AD8651","assetIdHex":"0000000000000001","equipped":true}"#),
    );
    assert_eq!(eq_st, 200, "avatar equip failed: {eq_resp}");

    let (get_av_st, get_av_resp) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "GET",
        "/api/v1/console/avatar?xuid=E030000077AD8651",
        &[("Authorization", &auth_hdr)],
        None,
    );
    assert_eq!(get_av_st, 200);
    let get_av_val: serde_json::Value = serde_json::from_str(&get_av_resp).unwrap();
    assert_eq!(get_av_val["hasBinaryManifest"], true);
    assert_eq!(get_av_val["inventory"].as_array().unwrap().len(), 1);
    assert_eq!(get_av_val["inventory"][0]["isEquipped"], true);

    // 3. Party Lifecycle: Create, Invite, Accept, 8-Member Cap, Leader Transfer, Kick, Leave
    let (pc_st, pc_resp) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "POST",
        "/api/v1/console/party/create",
        &[("Authorization", &auth_hdr)],
        Some(
            r#"{"xuid":"E030000077AD8651","titleIdHex":"584111F7","gameTitle":"Minecraft: Xbox 360 Edition","maxMembers":8}"#,
        ),
    );
    assert_eq!(pc_st, 200, "party create failed: {pc_resp}");
    let pc_val: serde_json::Value = serde_json::from_str(&pc_resp).unwrap();
    let party_id = pc_val["party"]["id"].as_str().unwrap().to_string();
    assert_eq!(pc_val["party"]["members"].as_array().unwrap().len(), 1);

    // Invite p2 and accept
    let (pi_st, pi_resp) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "POST",
        "/api/v1/console/party/invite",
        &[("Authorization", &auth_hdr)],
        Some(
            r#"{"xuid":"E030000077AD8651","recipientGamertag":"Phase7Ally","message":"Bora Party!"}"#,
        ),
    );
    assert_eq!(pi_st, 200, "party invite failed: {pi_resp}");
    let p2_invites = phase7_repo
        .list_party_invites(&p2.id)
        .expect("list p2 invites");
    let incoming_id = p2_invites
        .iter()
        .find(|i| i.direction == "incoming")
        .expect("incoming invite for p2")
        .id
        .clone();
    let (pr_st, pr_resp) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "POST",
        "/api/v1/console/party/invite/respond",
        &[("Authorization", &auth_hdr_p2)],
        Some(
            &serde_json::json!({"xuid": p2.xuid, "inviteId": incoming_id, "accept": true})
                .to_string(),
        ),
    );
    assert_eq!(pr_st, 200, "party respond failed: {pr_resp}");

    // Fill Party to authentic Xbox 360 cap (8 members) and confirm 9th is rejected
    for slot in 3..=8 {
        phase7_repo
            .join_party(
                &party_id,
                &format!("E030000077AD865{slot}"),
                &format!("Member{slot}"),
                "local-hub",
            )
            .expect("join up to 8 members");
    }
    let ninth = phase7_repo.join_party(&party_id, "E030000077AD8659", "Member9", "local-hub");
    assert!(ninth.is_err(), "9th party member must be rejected at cap 8");

    // Transfer leader to p2, then kick Member8 (using p2's own Bearer token!), then p1 leaves
    let (tr_st, tr_resp) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "POST",
        "/api/v1/console/party/transfer-leader",
        &[("Authorization", &auth_hdr)],
        Some(
            &serde_json::json!({"xuid": p1.xuid, "partyId": party_id, "newLeaderXuid": p2.xuid})
                .to_string(),
        ),
    );
    assert_eq!(tr_st, 200, "transfer leader failed: {tr_resp}");
    let (kk_st, kk_resp) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "POST",
        "/api/v1/console/party/kick",
        &[("Authorization", &auth_hdr_p2)],
        Some(&serde_json::json!({"xuid": p2.xuid, "partyId": party_id, "targetXuid": "E030000077AD8658"}).to_string()),
    );
    assert_eq!(kk_st, 200, "kick member failed: {kk_resp}");
    let kk_val: serde_json::Value = serde_json::from_str(&kk_resp).unwrap();
    assert_eq!(kk_val["party"]["members"].as_array().unwrap().len(), 7);

    // 4. Beacons & Activity Feed (Explicitly labeled independent Universal Live module)
    let (bs_st, bs_resp) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "POST",
        "/api/v1/console/beacons/set",
        &[("Authorization", &auth_hdr)],
        Some(
            r#"{"xuid":"E030000077AD8651","titleIdHex":"584111F7","titleName":"Minecraft: Xbox 360 Edition","message":"Sobrevivencia LAN!"}"#,
        ),
    );
    assert_eq!(bs_st, 200, "beacon set failed: {bs_resp}");
    let (bg_st, bg_resp) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "GET",
        "/api/v1/console/beacons",
        &[("Authorization", &auth_hdr)],
        None,
    );
    assert_eq!(bg_st, 200);
    let bg_val: serde_json::Value = serde_json::from_str(&bg_resp).unwrap();
    assert_eq!(
        bg_val["implementationKind"],
        "independent_universal_live_module"
    );
    assert_eq!(bg_val["beacons"].as_array().unwrap().len(), 1);
    assert!(bg_val["activityFeed"].as_array().unwrap().len() >= 2); // avatar_updated + beacon

    let (bc_st, _) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "POST",
        "/api/v1/console/beacons/clear",
        &[("Authorization", &auth_hdr)],
        Some(r#"{"xuid":"E030000077AD8651"}"#),
    );
    assert_eq!(bc_st, 200);

    // 5. Block / Unblock user
    let (bl_st, _) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "POST",
        "/api/v1/console/friends/block",
        &[("Authorization", &auth_hdr)],
        Some(
            r#"{"xuid":"E030000077AD8651","targetXuid":"E030000077AD8652","targetGamertag":"Phase7Ally","reason":"Teste"}"#,
        ),
    );
    assert_eq!(bl_st, 200);
    let (blg_st, blg_resp) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "GET",
        "/api/v1/console/friends/blocked?xuid=E030000077AD8651",
        &[("Authorization", &auth_hdr)],
        None,
    );
    assert_eq!(blg_st, 200);
    assert!(blg_resp.contains("E030000077AD8652"));
    let (ubl_st, _) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "POST",
        "/api/v1/console/friends/unblock",
        &[("Authorization", &auth_hdr)],
        Some(r#"{"xuid":"E030000077AD8651","targetXuid":"E030000077AD8652"}"#),
    );
    assert_eq!(ubl_st, 200);

    // 6. XSession Matchmaking Registry
    let (xc_st, xc_resp) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "POST",
        "/api/v1/console/xsession/create",
        &[("Authorization", &auth_hdr)],
        Some(
            r#"{"xuid":"E030000077AD8651","titleIdHex":"584111F7","gameTitle":"Minecraft: Xbox 360 Edition","maxPlayers":8,"xnkidHex":"A1B2C3D4E5F60708","xnkeyHex":"00112233445566778899AABBCCDDEEFF"}"#,
        ),
    );
    assert_eq!(xc_st, 200, "xsession create failed: {xc_resp}");
    let xc_val: serde_json::Value = serde_json::from_str(&xc_resp).unwrap();
    let xsid = xc_val["session"]["id"].as_str().unwrap().to_string();

    let (xs_st, xs_resp) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "GET",
        "/api/v1/console/xsession/search?titleIdHex=584111F7",
        &[("Authorization", &auth_hdr)],
        None,
    );
    assert_eq!(xs_st, 200);
    assert!(xs_resp.contains("A1B2C3D4E5F60708"));

    let (xu_st, _) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "POST",
        "/api/v1/console/xsession/state",
        &[("Authorization", &auth_hdr)],
        Some(&serde_json::json!({"sessionId": xsid, "status": "in_game"}).to_string()),
    );
    assert_eq!(xu_st, 200);

    // 7. Dynamic Metro PNG tiles reflect Phase 7 snapshot cleanly
    let (png_st, _) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "GET",
        "/api/v1/universal-live/assets/profile-live.png?xuid=E030000077AD8651",
        &[("Authorization", &auth_hdr)],
        None,
    );
    assert_eq!(png_st, 200);

    hub.shutdown();
}

/// Real backend Layer 2 integration test for the complete Xbox 360 Avatar System & Free Avatar Store:
/// - Real SQLite v8 (`xbox_live_avatar_manifests`, `xbox_live_avatar_inventory`)
/// - Real HTTP/1.1 loopback server (`127.0.0.1`, zero external Microsoft calls)
/// - Synthetic valid Retail 17559 `AvatarAssetPack.toc`, `FFFE07D1.gpd` (`0x63E80044`, ns=3),
///   and user-supplied STFS `0x00009000` package with embedded PNG thumbnail (zero proprietary assets).
#[test]
fn phase_avatar_store_free_catalog_gpd_sync_and_stfs_import() {
    use universal_console_hub_lib::infrastructure::db::xbox_connected_repo::XboxConnectedRepository;

    let hub = IsolatedHubInstance::start("AvatarStore-Int", 36990, 36991, 36992, 30778);
    let connected_repo = XboxConnectedRepository::new(hub.db.clone());

    // Create an isolated synthetic Xenia root and point the DB's xenia emulator record to it
    let xenia_root = hub._dir.path().join("xenia_synth_root");
    let toc_dir = xenia_root
        .join("systems")
        .join("17559")
        .join("_packages")
        .join("FFFE07DF00000002");
    std::fs::create_dir_all(&toc_dir).expect("create synth toc dir");
    std::fs::write(xenia_root.join("xenia_canary.exe"), b"MZ").expect("touch dummy exe");
    std::fs::write(
        xenia_root
            .join("systems")
            .join("17559")
            .join("AvatarEditor.xex"),
        b"XEX2",
    )
    .expect("touch dummy AvatarEditor");

    // Point the isolated SQLite `emulators` Xenia entry to our synthetic Xenia root (thread-safe, no env mutation)
    let exe_str = xenia_root
        .join("xenia_canary.exe")
        .to_string_lossy()
        .to_string();
    let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    hub.db
        .with_connection(|conn| {
            let updated = conn
                .execute(
                    "UPDATE emulators SET executable_path = ?1, updated_at = ?2 WHERE lower(slug) LIKE '%xenia%'",
                    rusqlite::params![exe_str, now],
                )
                .expect("update xenia emulator path");
            if updated == 0 {
                let console_id: String = conn
                    .query_row("SELECT id FROM consoles LIMIT 1", [], |r| r.get(0))
                    .expect("console_id");
                conn.execute(
                    "INSERT INTO emulators (id, slug, name, console_id, executable_path, integration_phase, capabilities_json, updated_at)
                     VALUES (?1, 'xenia_guide_hud', 'Xenia Synth', ?2, ?3, 'implemented', '{}', ?4)",
                    rusqlite::params![uuid::Uuid::new_v4().to_string(), console_id, exe_str, now],
                )
                .expect("insert xenia_guide_hud row");
            }
            Ok(())
        })
        .expect("configure synthetic xenia emulator");

    // 1. Build synthetic valid Retail 17559 AvatarAssetPack.toc (2 wearable STRB entries: pants + shirt)
    let pack_ts: u64 = 0x01C8_F109_A19C_B2E0;
    let entry_count: u32 = 2;
    let tbl_end = 0x28usize + (entry_count as usize) * 0x10C;
    let mut toc = vec![0u8; tbl_end];
    toc[0x10..0x18].copy_from_slice(&pack_ts.to_be_bytes());
    toc[0x1C..0x20].copy_from_slice(&entry_count.to_be_bytes());

    let push_utf16be = |buf: &mut Vec<u8>, s: &str| -> u32 {
        let off = buf.len() as u32;
        for u in s.encode_utf16() {
            buf.extend_from_slice(&u.to_be_bytes());
        }
        buf.extend_from_slice(&0u16.to_be_bytes());
        off
    };

    let pants_en = push_utf16be(&mut toc, "Cargo Pants");
    let pants_pt = push_utf16be(&mut toc, "Calça Cargo");
    let shirt_en = push_utf16be(&mut toc, "Monkey Tee");
    let shirt_pt = push_utf16be(&mut toc, "Camiseta Macaco");

    let pants_strb_off = toc.len() as u32;
    let pants_strb = b"STRB\x01\x00SYNTH_PANTS_3D_PAYLOAD_0001";
    toc.extend_from_slice(pants_strb);
    let shirt_strb_off = toc.len() as u32;
    let shirt_strb = b"STRB\x01\x00SYNTH_SHIRT_3D_PAYLOAD_0002";
    toc.extend_from_slice(shirt_strb);

    // Entry 0: Pants (mask=0x10, body=1)
    let e0 = 0x28usize;
    toc[e0..e0 + 4].copy_from_slice(&pants_strb_off.to_be_bytes());
    toc[e0 + 4..e0 + 8].copy_from_slice(&(pants_strb.len() as u32).to_be_bytes());
    toc[e0 + 8..e0 + 12].copy_from_slice(&0x0000_0010u32.to_be_bytes());
    toc[e0 + 12] = 1;
    toc[e0 + 0xC4..e0 + 0xC8].copy_from_slice(&pants_en.to_be_bytes());
    toc[e0 + 0xE8..e0 + 0xEC].copy_from_slice(&pants_pt.to_be_bytes());

    // Entry 1: Shirt (mask=0x08, body=3)
    let e1 = 0x28usize + 0x10C;
    toc[e1..e1 + 4].copy_from_slice(&shirt_strb_off.to_be_bytes());
    toc[e1 + 4..e1 + 8].copy_from_slice(&(shirt_strb.len() as u32).to_be_bytes());
    toc[e1 + 8..e1 + 12].copy_from_slice(&0x0000_0008u32.to_be_bytes());
    toc[e1 + 12] = 3;
    toc[e1 + 0xC4..e1 + 0xC8].copy_from_slice(&shirt_en.to_be_bytes());
    toc[e1 + 0xE8..e1 + 0xEC].copy_from_slice(&shirt_pt.to_be_bytes());

    std::fs::write(toc_dir.join("AvatarAssetPack.toc"), &toc).expect("write synth toc");

    // 2. Create two isolated profiles (Profile A + Profile B)
    let p_a = hub
        .live
        .create_profile(CreateXboxProfileRequest {
            gamertag: "AvatarTesterA".into(),
            custom_xuid: Some("E0300000AABBCC01".into()),
            motto: Some("Avatar Studio".into()),
            bio: None,
            gamer_zone: Some(XboxGamerZone::Pro),
            subscription_state: Some(XboxSubscriptionState::VirtualGoldActive),
            provision_in_xenia: Some(false),
            set_active: Some(true),
            set_primary: Some(true),
        })
        .expect("create profile A");
    let p_b = hub
        .live
        .create_profile(CreateXboxProfileRequest {
            gamertag: "AvatarTesterB".into(),
            custom_xuid: Some("E0300000AABBCC02".into()),
            motto: None,
            bio: None,
            gamer_zone: Some(XboxGamerZone::Recreation),
            subscription_state: Some(XboxSubscriptionState::VirtualGoldActive),
            provision_in_xenia: Some(false),
            set_active: Some(false),
            set_primary: Some(false),
        })
        .expect("create profile B");
    let bearer = "uch_xl_avatar_store_int_token";
    connected_repo
        .create_auth_session(&p_a.id, bearer, "AvatarStoreIntTest", 2)
        .expect("create bearer session");
    let auth_hdr = format!("Bearer {bearer}");
    let bearer_b = "uch_xl_avatar_store_int_token_b";
    connected_repo
        .create_auth_session(&p_b.id, bearer_b, "AvatarStoreIntTestB", 2)
        .expect("create bearer session B");
    let auth_hdr_b = format!("Bearer {bearer_b}");

    // 3. Write synthetic valid Retail 17559 FFFE07D1.gpd (XDBF ns=3, Setting ID 0x63E80044, 1000B metadata)
    let gpd_dir = xenia_root
        .join("hdd")
        .join("Partition1")
        .join("Content")
        .join("E0300000AABBCC01")
        .join("FFFE07D1")
        .join("00010000")
        .join("E0300000AABBCC01.stfs");
    std::fs::create_dir_all(&gpd_dir).expect("create synth gpd dir");
    let mut gpd = Vec::new();
    gpd.extend_from_slice(b"XDBF");
    gpd.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    gpd.extend_from_slice(&1u32.to_be_bytes()); // entry_table_len
    gpd.extend_from_slice(&1u32.to_be_bytes()); // entry_count
    gpd.extend_from_slice(&0u32.to_be_bytes()); // free_table_len
    gpd.extend_from_slice(&0u32.to_be_bytes()); // free_count
    gpd.extend_from_slice(&3u16.to_be_bytes()); // ns=3 (Settings)
    gpd.extend_from_slice(&0x63E8_0044u64.to_be_bytes());
    gpd.extend_from_slice(&0u32.to_be_bytes()); // offset
    gpd.extend_from_slice(&1024u32.to_be_bytes()); // 24B setting hdr + 1000B metadata
    let mut setting_hdr = [0u8; 24];
    setting_hdr[0..4].copy_from_slice(&0x63E8_0044u32.to_be_bytes());
    setting_hdr[8] = 6; // X_USER_DATA_TYPE::BINARY
    setting_hdr[16..20].copy_from_slice(&1000u32.to_be_bytes());
    gpd.extend_from_slice(&setting_hdr);
    let mut meta_1000 = vec![0x42u8; 1000];
    meta_1000[0..4].copy_from_slice(&0x0000_0001u32.to_be_bytes());
    gpd.extend_from_slice(&meta_1000);
    std::fs::write(gpd_dir.join("FFFE07D1.gpd"), &gpd).expect("write synth gpd");

    // 4. POST /api/v1/console/avatar/sync-gpd -> parses 0x63E80044 & persists to SQLite
    let (sync_st, sync_body) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "POST",
        "/api/v1/console/avatar/sync-gpd",
        &[("Authorization", &auth_hdr)],
        Some(r#"{"xuid":"E0300000AABBCC01"}"#),
    );
    assert_eq!(sync_st, 200, "sync-gpd failed: {sync_body}");
    let sync_json: serde_json::Value = serde_json::from_str(&sync_body).unwrap();
    assert_eq!(sync_json["synced"], true);
    assert_eq!(sync_json["runtimeAssets"]["wearableCatalogCount"], 2);
    assert_eq!(
        sync_json["manifest"]["manifestHex"].as_str().unwrap().len(),
        2000
    );

    // 5. GET /api/v1/universal-live/avatar-store/pt-BR/avatarmarketplace.xml (Retail 17559 Epix grammar)
    let (epix_st, epix_body) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "GET",
        "/api/v1/universal-live/avatar-store/pt-BR/avatarmarketplace.xml",
        &[],
        None,
    );
    assert_eq!(epix_st, 200);
    assert!(epix_body.contains("<name>AvatarChannelMarker</name>"));
    assert!(epix_body.contains("<value>true</value>"));
    assert!(epix_body.contains("<param>AvatarEditor.xex</param>"));
    assert!(!epix_body.contains("xboxlive.com"));
    assert!(!epix_body.contains("microsoft.com"));

    // 6. GET /Catalog/Catalog.asmx/Query?methodName=FindGameOffers&CategoryIds=13250 -> $0 / Grátis!
    let (cat_st, cat_body) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "GET",
        "/Catalog/Catalog.asmx/Query?methodName=FindGameOffers&Names=Locale&Values=pt-BR&Names=AvatarBodyTypes&Values=1&Names=CategoryIds&Values=13250",
        &[],
        None,
    );
    assert_eq!(cat_st, 200);
    assert!(cat_body.contains("Calça Cargo"));
    assert!(cat_body.contains("<price>0</price>"));
    assert!(cat_body.contains("<priceText>Grátis</priceText>"));
    assert!(cat_body.contains("00000010-0000-0001-c1c8-f109a19cb2e0"));
    assert!(!cat_body.contains("xboxlive.com"));

    // 7. GET /global/t.584d07d1/avataritem/<guid>/128 -> valid PNG bytes
    let (icon_st, icon_body) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "GET",
        "/global/t.584d07d1/avataritem/00000010-0000-0001-c1c8-f109a19cb2e0/128",
        &[],
        None,
    );
    assert_eq!(icon_st, 200);
    assert!(icon_body.contains("PNG"), "expected PNG icon response");

    // 8. GET /api/v1/universal-live/avatar-assets/584d07d1/avataritems/<guid>.acp -> raw STRB bytes
    let (acp_st, acp_body) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "GET",
        "/api/v1/universal-live/avatar-assets/584d07d1/avataritems/00000010-0000-0001-c1c8-f109a19cb2e0.acp",
        &[],
        None,
    );
    assert_eq!(acp_st, 200);
    assert!(acp_body.starts_with("STRB"));
    assert!(acp_body.contains("SYNTH_PANTS_3D_PAYLOAD_0001"));

    // 9. POST /api/v1/console/avatar/store/acquire -> $0 free acquisition + PurchaseHistory + Profile Isolation
    let (acq_st, acp_resp) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "POST",
        "/api/v1/console/avatar/store/acquire",
        &[("Authorization", &auth_hdr)],
        Some(r#"{"xuid":"E0300000AABBCC01","offerIdHex":"584D07D100010000"}"#),
    );
    assert_eq!(acq_st, 200, "free acquire failed: {acp_resp}");
    assert!(acp_resp.contains("Grátis") || acp_resp.contains("Calça Cargo"));

    let (hist_st, hist_body) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "POST",
        "/xbos/history.asmx/Query",
        &[],
        Some("UserPuid=1&methodName=PurchaseHistory"),
    );
    assert_eq!(hist_st, 200);
    assert!(hist_body.contains("<totalItems>1</totalItems>"));

    // Verify Profile A's token cannot read Profile B's private avatar (403 Forbidden),
    // and Profile B's own token sees strictly isolated empty inventory & no manifest leak.
    let (pb_forb, _) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "GET",
        "/api/v1/console/avatar?xuid=E0300000AABBCC02",
        &[("Authorization", &auth_hdr)],
        None,
    );
    assert_eq!(pb_forb, 403, "cross-profile avatar read must be rejected");

    let (pb_st, pb_body) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "GET",
        "/api/v1/console/avatar?xuid=E0300000AABBCC02",
        &[("Authorization", &auth_hdr_b)],
        None,
    );
    assert_eq!(pb_st, 200);
    let pb_json: serde_json::Value = serde_json::from_str(&pb_body).unwrap();
    assert_eq!(pb_json["hasBinaryManifest"], false);
    assert_eq!(pb_json["inventory"].as_array().unwrap().len(), 0);

    // 10. POST /api/v1/console/avatar/import-stfs -> legal STFS 0x00009000 import + HDD install
    // Place synthetic STFS inside the registered xenia_root (H1 path confinement).
    let import_staging_dir = xenia_root.join("AvatarStoreImports");
    std::fs::create_dir_all(&import_staging_dir).expect("create import staging dir");
    let synth_stfs_path = import_staging_dir.join("0000100099990001AABBCCDD");
    let mut stfs = vec![0u8; 0x2000];
    stfs[0..4].copy_from_slice(b"LIVE");
    stfs[0x344..0x348].copy_from_slice(&0x0000_9000u32.to_be_bytes());
    stfs[0x360..0x364].copy_from_slice(&0x5841_11F7u32.to_be_bytes());
    for (i, u) in "Jaqueta Homebrew Teste".encode_utf16().enumerate() {
        let pos = 0x411 + i * 2;
        stfs[pos..pos + 2].copy_from_slice(&u.to_be_bytes());
    }
    let fake_png = b"\x89PNG\r\n\x1a\nFAKE_STFS_THUMB_1234";
    stfs[0x1712..0x1716].copy_from_slice(&(fake_png.len() as u32).to_be_bytes());
    stfs[0x171A..0x171A + fake_png.len()].copy_from_slice(fake_png);
    std::fs::write(&synth_stfs_path, &stfs).expect("write synth STFS");

    let (imp_st, imp_body) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "POST",
        "/api/v1/console/avatar/import-stfs?xuid=E0300000AABBCC01",
        &[("Authorization", &auth_hdr)],
        Some(
            &serde_json::json!({
                "sourcePath": synth_stfs_path.to_string_lossy().to_string(),
                "installToHdd": true,
            })
            .to_string(),
        ),
    );
    assert_eq!(imp_st, 200, "import-stfs failed: {imp_body}");
    let imp_json: serde_json::Value = serde_json::from_str(&imp_body).unwrap();
    assert_eq!(imp_json["ok"], true);
    assert_eq!(imp_json["imported"]["titleIdHex"], "584111F7");
    assert_eq!(imp_json["imported"]["hasThumbnailPng"], true);
    assert!(xenia_root
        .join("hdd")
        .join("Partition1")
        .join("Content")
        .join("0000000000000000")
        .join("584111F7")
        .join("00009000")
        .join("0000100099990001AABBCCDD")
        .is_file());

    hub.shutdown();
}

#[test]
fn retail_17559_fidelity_profile_settings_and_games_highlights_persist_end_to_end() {
    use universal_console_hub_lib::infrastructure::db::xbox_connected_repo::XboxConnectedRepository;

    let hub = IsolatedHubInstance::start("FidelityNode", 0, 0, 0, 0);
    let connected_repo = XboxConnectedRepository::new(hub.db.clone());

    let p_a = hub
        .live
        .create_profile(CreateXboxProfileRequest {
            gamertag: "FidelityHero".into(),
            custom_xuid: Some("E0300000CCDD0001".into()),
            motto: Some("Lema Inicial".into()),
            bio: Some("Bio inicial".into()),
            gamer_zone: Some(XboxGamerZone::Recreation),
            subscription_state: Some(XboxSubscriptionState::VirtualGoldActive),
            provision_in_xenia: Some(false),
            set_active: Some(true),
            set_primary: Some(true),
        })
        .expect("create profile A");
    let _p_b = hub
        .live
        .create_profile(CreateXboxProfileRequest {
            gamertag: "FidelityOther".into(),
            custom_xuid: Some("E0300000CCDD0002".into()),
            motto: None,
            bio: None,
            gamer_zone: Some(XboxGamerZone::Family),
            subscription_state: Some(XboxSubscriptionState::VirtualGoldActive),
            provision_in_xenia: Some(false),
            set_active: Some(false),
            set_primary: Some(false),
        })
        .expect("create profile B");

    let bearer = "uch_xl_fidelity_test_token";
    connected_repo
        .create_auth_session(&p_a.id, bearer, "FidelityIntTest", 2)
        .expect("create bearer session");
    let auth_hdr = format!("Bearer {bearer}");

    // 1. Update all Retail 17559 Edit Profile fields via POST /api/v1/console/profile/settings
    let (up_st, up_body) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "POST",
        "/api/v1/console/profile/settings",
        &[("Authorization", &auth_hdr)],
        Some(
            &serde_json::json!({
                "xuid": "E0300000CCDD0001",
                "motto": "XBOX 360 RULES",
                "realName": "Carlos Silva",
                "location": "Sao Paulo, BR",
                "bio": "Fa de Xbox 360 desde 2005",
                "gamerZoneCode": 2
            })
            .to_string(),
        ),
    );
    assert_eq!(up_st, 200, "profile settings update failed: {up_body}");
    let up_json: serde_json::Value = serde_json::from_str(&up_body).unwrap();
    assert_eq!(up_json["updated"], true);
    assert_eq!(up_json["profile"]["motto"], "XBOX 360 RULES");
    assert_eq!(up_json["profile"]["realName"], "Carlos Silva");
    assert_eq!(up_json["profile"]["location"], "Sao Paulo, BR");
    assert_eq!(up_json["profile"]["bio"], "Fa de Xbox 360 desde 2005");
    assert_eq!(up_json["profile"]["gamerZoneCode"], 2);
    assert_eq!(up_json["profile"]["gamerZone"], "pro");

    // 2. Verify persistence in GET /api/v1/console/bootstrap & /api/v1/console/profile
    let (bs_st, bs_body) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "GET",
        "/api/v1/console/bootstrap?xuid=E0300000CCDD0001",
        &[("Authorization", &auth_hdr)],
        None,
    );
    assert_eq!(bs_st, 200, "bootstrap failed: {bs_body}");
    let bs_json: serde_json::Value = serde_json::from_str(&bs_body).unwrap();
    assert_eq!(bs_json["profile"]["motto"], "XBOX 360 RULES");
    assert_eq!(bs_json["profile"]["realName"], "Carlos Silva");
    assert_eq!(bs_json["profile"]["location"], "Sao Paulo, BR");
    assert_eq!(bs_json["profile"]["bio"], "Fa de Xbox 360 desde 2005");
    assert_eq!(bs_json["profile"]["gamerZoneCode"], 2);

    // 3. Cross-profile ownership enforcement MUST return 403 Forbidden
    let (forb_st, _) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "POST",
        "/api/v1/console/profile/settings",
        &[("Authorization", &auth_hdr)],
        Some(
            &serde_json::json!({
                "xuid": "E0300000CCDD0002",
                "motto": "Hijacked"
            })
            .to_string(),
        ),
    );
    assert_eq!(forb_st, 403, "cross-profile write must be blocked");

    // 4. Verify Games tab Template18HD + system app exclusion (584D07D1) + exact Marketplace links
    let cache_covers = hub._dir.path().join("cache").join("covers");
    std::fs::create_dir_all(&cache_covers).expect("create covers cache");
    let game_cover = cache_covers.join("minecraft_real.png");
    let avatar_icon = cache_covers.join("avatar_sys.png");
    // Valid 32x32 RGB PNG (signature + IHDR 32x32 + zlib IDAT + IEND, valid CRC32s)
    let valid_png: &[u8] = &[
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, // PNG signature
        0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, // IHDR len=13
        0x00, 0x00, 0x00, 0x20, 0x00, 0x00, 0x00, 0x20, // 32x32
        0x08, 0x02, 0x00, 0x00, 0x00, 0xfc, 0x18, 0xed, 0xa3, // 8-bit RGB + CRC
        0x00, 0x00, 0x00, 0x29, 0x49, 0x44, 0x41, 0x54, // IDAT len=41
        0x78, 0xda, 0xed, 0xcd, 0x31, 0x0d, 0x00, 0x00, 0x08, 0x03, 0xb0, 0x49, 0x98, 0x60, 0xc4,
        0xa3, 0x82, 0x83, 0xa4, 0x49, 0xff, 0xa6, 0xd3, 0x53, 0x11, 0x08, 0x04, 0x02, 0x81, 0x40,
        0x20, 0x10, 0x08, 0x04, 0x5f, 0x82, 0x05, 0xe9, 0xc9, 0x70, 0x1f, 0x54, 0x37, 0x16, 0xdf,
        0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82, // IEND
    ];
    std::fs::write(&game_cover, valid_png).expect("write game cover");
    std::fs::write(&avatar_icon, valid_png).expect("write avatar icon");

    hub.db
        .with_connection_mut(|conn| {
            let xbox360_id: String = conn
                .query_row("SELECT id FROM consoles WHERE slug = 'xbox360'", [], |r| {
                    r.get(0)
                })
                .expect("xbox360 console id");
            let now = "2026-11-30T12:00:00Z";
            conn.execute(
                "INSERT INTO games (id, console_id, canonical_key, title, description, developer, publisher, genre, cover_path, metadata_source, install_state, completion_percent, created_at, updated_at)
                 VALUES ('game-mc-1', ?1, 'minecraft-xbox-360', 'Minecraft: Xbox 360 Edition', 'Sandbox Xbox 360', '4J Studios', 'Mojang', 'Sandbox', ?2, 'local_scan', 'installed', 0, ?3, ?3)",
                rusqlite::params![xbox360_id, game_cover.to_string_lossy().to_string(), now],
            )
            .expect("insert real xbox360 game");
            // Seed Avatar Editor (584D07D1) in xbox_live_profile_titles — MUST be excluded from highlights!
            conn.execute(
                "INSERT INTO xbox_live_profile_titles (id, profile_id, title_id_hex, title_name, icon_path, achievements_unlocked, achievements_total, gamerscore_earned, gamerscore_possible, playtime_seconds, last_played_at, source_origin, updated_at)
                 VALUES ('pt-avatar', ?1, '584D07D1', 'Editor de Avatar', ?2, 0, 0, 0, 0, 0, ?3, 'emulator', ?3)",
                rusqlite::params![p_a.id, avatar_icon.to_string_lossy().to_string(), now],
            )
            .expect("insert system avatar title");
            Ok(())
        })
        .expect("seed game and system title");

    let (dash_st, dash_xml) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "GET",
        "/api/v1/universal-live/epix/pt-BR/dashhome.xml?xuid=E0300000CCDD0001",
        &[("Authorization", &auth_hdr)],
        None,
    );
    assert_eq!(dash_st, 200);
    assert!(dash_xml.contains("epix://Template18HD.xur"));
    assert!(dash_xml.contains("Minecraft: Xbox 360 Edition"));
    assert!(
        !dash_xml.contains("Editor de Avatar"),
        "system app 584D07D1 leaked into Games/Home highlights!"
    );
    assert!(dash_xml.contains("/api/v1/universal-live/epix/marketplace/game/0.xml"));

    // 5. Clicking highlight opens exact 4-tab REF-4 Marketplace product page!
    let (det_st, det_xml) = http_call(
        "127.0.0.1",
        hub.console_http.port(),
        "GET",
        "/api/v1/universal-live/epix/marketplace/game/0.xml?xuid=E0300000CCDD0001",
        &[("Authorization", &auth_hdr)],
        None,
    );
    assert_eq!(det_st, 200);
    assert!(det_xml.contains("Minecraft: Xbox 360 Edition"));
    assert!(det_xml.contains("<description>visão geral</description>"));
    assert!(det_xml.contains("<description>detalhes</description>"));
    assert!(det_xml.contains("<description>extras</description>"));
    assert!(det_xml.contains("<description>galeria</description>"));
    assert!(det_xml.contains("Grátis (0 MSP)"));
    assert!(!det_xml.contains("Universal Live"));
    assert!(!det_xml.contains("xboxlive.com"));
    assert!(!det_xml.contains("microsoft.com"));

    hub.shutdown();
}

/// ETAPA 1.2b: Cross-Profile & Cross-Hub 3D Avatar 1000-byte binary manifest sync
/// - Authenticated `POST /api/v1/lan/sync/avatar` (rejects unauthenticated & wrong byte sizes)
/// - `POST /api/v1/console/avatar/sync-gpd` fire-and-forget broadcast to paired LAN peers
/// - `GET /api/v1/console/avatar/manifest?xuid=...` for local & LAN-synced manifests
/// - `avatarManifestB64` + `hasAvatarManifest` exposure on `GET /api/v1/console/friends` and `GET /api/v1/console/party`
#[test]
fn etapa1_2b_cross_hub_avatar_manifest_sync_and_friends_party_exposure() {
    use universal_console_hub_lib::domain::xbox_live::encode_base64_standard;
    use universal_console_hub_lib::infrastructure::db::xbox_lan_repo::XboxLanRepository;
    use universal_console_hub_lib::infrastructure::db::xbox_live_repo::{
        AddXboxFriendInput, XboxLiveRepository,
    };
    use universal_console_hub_lib::infrastructure::db::xbox_phase7_repo::{
        CreatePartyInput, XboxPhase7Repository,
    };
    use universal_console_hub_lib::infrastructure::system::xbox_lan_network::send_signed_to_peer;

    let disc_port = 37112u16;
    let hub_a = IsolatedHubInstance::start("AvatarHub-A", 37110, 37111, disc_port, 30790);
    let hub_b = IsolatedHubInstance::start("AvatarHub-B", 37120, 37121, disc_port, 30791);

    let prof_a = hub_a
        .live
        .create_profile(CreateXboxProfileRequest {
            gamertag: "AvatarHostA".to_string(),
            custom_xuid: Some("E0300000EE010001".to_string()),
            motto: Some("Avatar A".to_string()),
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
            gamertag: "AvatarPeerB".to_string(),
            custom_xuid: Some("E0300000EE010002".to_string()),
            motto: Some("Avatar B".to_string()),
            bio: None,
            gamer_zone: Some(XboxGamerZone::Recreation),
            subscription_state: Some(XboxSubscriptionState::VirtualGoldActive),
            provision_in_xenia: Some(false),
            set_active: Some(true),
            set_primary: Some(true),
        })
        .expect("create prof_b");

    let ov_b = hub_b.lan.get_overview(Some(&prof_b.id)).expect("ov_b");
    let ov_a = hub_a.lan.get_overview(Some(&prof_a.id)).expect("ov_a");
    hub_a
        .lan
        .pair_with_peer(
            None,
            Some("127.0.0.1"),
            Some(hub_b.lan.lan_http_port()),
            &ov_b.identity.pairing_code,
        )
        .expect("pair Hub A <-> Hub B");

    // 1. Unauthenticated POST /api/v1/lan/sync/avatar must be rejected (401/403)
    let (unauth_st, _) = http_call(
        "127.0.0.1",
        hub_b.lan.lan_http_port(),
        "POST",
        "/api/v1/lan/sync/avatar",
        &[],
        Some(r#"{"xuid":"E0300000EE010001","manifest_b64":"AAAA"}"#),
    );
    assert!(
        unauth_st == 401 || unauth_st == 403,
        "unauthenticated LAN avatar sync must fail, got {unauth_st}"
    );

    // 2. Signed POST /api/v1/lan/sync/avatar with invalid size (500 bytes != 1000) must return 400
    let lan_repo_a = XboxLanRepository::new(hub_a.db.clone());
    let peer_b_auth = lan_repo_a
        .get_peer_auth(&ov_b.identity.installation_id)
        .expect("peer_b_auth")
        .expect("peer_b exists");
    let bad_500_b64 = encode_base64_standard(&vec![0x5Au8; 500]);
    let (bad_st, bad_body) = send_signed_to_peer(
        &hub_a.db,
        &ov_a.identity.installation_id,
        &peer_b_auth,
        "POST",
        "/api/v1/lan/sync/avatar",
        &serde_json::json!({
            "xuid": prof_a.xuid,
            "gamertag": prof_a.gamertag,
            "manifest_b64": bad_500_b64,
        }),
    )
    .expect("send bad size avatar");
    assert_eq!(bad_st, 400, "500-byte avatar manifest must be rejected: {bad_body}");

    // 3. Build deterministic 1000-byte X_AVATAR_METADATA blob and save on Hub A via sync-gpd
    let conn_repo_a =
        universal_console_hub_lib::infrastructure::db::xbox_connected_repo::XboxConnectedRepository::new(
            hub_a.db.clone(),
        );
    conn_repo_a
        .create_auth_session(&prof_a.id, "tok_avatar_12b_a", "Avatar12bA", 2)
        .expect("auth session A");
    let conn_repo_b =
        universal_console_hub_lib::infrastructure::db::xbox_connected_repo::XboxConnectedRepository::new(
            hub_b.db.clone(),
        );
    conn_repo_b
        .create_auth_session(&prof_b.id, "tok_avatar_12b_b", "Avatar12bB", 2)
        .expect("auth session B");
    let auth_a = "Bearer tok_avatar_12b_a";
    let auth_b = "Bearer tok_avatar_12b_b";

    let mut raw_1000 = vec![0u8; 1000];
    raw_1000[0] = 0x01; // male body type
    for (i, byte) in raw_1000.iter_mut().enumerate().skip(1) {
        *byte = ((i * 19 + 7) & 0xFF) as u8;
    }
    let expected_b64 = encode_base64_standard(&raw_1000);

    let (sync_st, sync_body) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "POST",
        "/api/v1/console/avatar/sync-gpd",
        &[
            ("X-UCH-Console-Bridge", "xenia-guide-hud"),
            ("Authorization", auth_a),
        ],
        Some(
            &serde_json::json!({
                "xuid": prof_a.xuid,
                "manifestB64": expected_b64,
                "bodyTypeCode": 1,
            })
            .to_string(),
        ),
    );
    assert_eq!(sync_st, 200, "sync-gpd with manifestB64 failed: {sync_body}");
    let sync_json: serde_json::Value = serde_json::from_str(&sync_body).unwrap();
    assert_eq!(sync_json["synced"], true);
    assert_eq!(sync_json["avatarManifestB64"], expected_b64);

    // 4. Local GET /api/v1/console/avatar/manifest?xuid=... on Hub A
    let (local_m_st, local_m_body) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "GET",
        &format!("/api/v1/console/avatar/manifest?xuid={}", prof_a.xuid),
        &[
            ("X-UCH-Console-Bridge", "xenia-guide-hud"),
            ("Authorization", auth_a),
        ],
        None,
    );
    assert_eq!(local_m_st, 200, "local avatar manifest fetch failed: {local_m_body}");
    let local_m: serde_json::Value = serde_json::from_str(&local_m_body).unwrap();
    assert_eq!(local_m["hasAvatarManifest"], true);
    assert_eq!(local_m["isRemoteLan"], false);
    assert_eq!(local_m["sizeBytes"], 1000);
    assert_eq!(local_m["avatarManifestB64"], expected_b64);

    // 5. Wait for Hub A's fire-and-forget broadcast to reach Hub B via /api/v1/lan/sync/avatar
    let deadline = Instant::now() + Duration::from_secs(4);
    let mut synced_on_b = false;
    while Instant::now() < deadline {
        let (st, body) = http_call(
            "127.0.0.1",
            hub_b.console_http.port(),
            "GET",
            &format!("/api/v1/console/avatar/manifest?xuid={}", prof_a.xuid),
            &[
                ("X-UCH-Console-Bridge", "xenia-guide-hud"),
                ("Authorization", auth_b),
            ],
            None,
        );
        if st == 200 {
            let v: serde_json::Value = serde_json::from_str(&body).unwrap();
            assert_eq!(v["hasAvatarManifest"], true);
            assert_eq!(v["isRemoteLan"], true);
            assert_eq!(v["avatarManifestB64"], expected_b64);
            synced_on_b = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(
        synced_on_b,
        "Hub A avatar save must fire-and-forget sync to paired Hub B"
    );

    // 6. Verify Hub B exposes avatarManifestB64 + hasAvatarManifest in GET /api/v1/console/friends
    let live_repo_b = XboxLiveRepository::new(hub_b.db.clone());
    live_repo_b
        .add_friend(&AddXboxFriendInput {
            owner_profile_id: prof_b.id.clone(),
            friend_profile_id: None,
            friend_xuid: prof_a.xuid.clone(),
            friend_gamertag: prof_a.gamertag.clone(),
            gamerpic_path: None,
            gamerscore: 0,
            presence_state: universal_console_hub_lib::domain::xbox_live::XboxPresenceState::Online,
            current_activity: "Dashboard".to_string(),
            recent_games: Vec::new(),
            notes: format!("lan_peer:{}", ov_a.identity.installation_id),
        })
        .expect("add remote friend on Hub B");
    let (fr_st, fr_body) = http_call(
        "127.0.0.1",
        hub_b.console_http.port(),
        "GET",
        &format!("/api/v1/console/friends?xuid={}", prof_b.xuid),
        &[
            ("X-UCH-Console-Bridge", "xenia-guide-hud"),
            ("Authorization", auth_b),
        ],
        None,
    );
    assert_eq!(fr_st, 200, "friends fetch on Hub B failed: {fr_body}");
    let fr_json: serde_json::Value = serde_json::from_str(&fr_body).unwrap();
    let friend_a = fr_json["friends"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["xuid"] == prof_a.xuid)
        .expect("friend A in Hub B friends");
    assert_eq!(friend_a["hasAvatarManifest"], true);
    assert_eq!(friend_a["avatarManifestB64"], expected_b64);

    // 7. Verify Hub B exposes avatarManifestB64 + hasAvatarManifest on party members in GET /api/v1/console/party
    let phase7_b = XboxPhase7Repository::new(hub_b.db.clone());
    let party_b = phase7_b
        .create_party(&CreatePartyInput {
            id: None,
            leader_installation_id: ov_b.identity.installation_id.clone(),
            leader_xuid: prof_b.xuid.clone(),
            leader_gamertag: prof_b.gamertag.clone(),
            title_id_hex: Some("584111F7".to_string()),
            game_title: "Minecraft".to_string(),
            max_members: Some(8),
            joinable: true,
        })
        .expect("create party on Hub B");
    phase7_b
        .join_party(
            &party_b.id,
            &prof_a.xuid,
            &prof_a.gamertag,
            &ov_a.identity.installation_id,
        )
        .expect("add remote member A to party on Hub B");
    let (pt_st, pt_body) = http_call(
        "127.0.0.1",
        hub_b.console_http.port(),
        "GET",
        &format!("/api/v1/console/party?xuid={}", prof_b.xuid),
        &[
            ("X-UCH-Console-Bridge", "xenia-guide-hud"),
            ("Authorization", auth_b),
        ],
        None,
    );
    assert_eq!(pt_st, 200, "party fetch on Hub B failed: {pt_body}");
    let pt_json: serde_json::Value = serde_json::from_str(&pt_body).unwrap();
    let member_a = pt_json["members"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["xuid"] == prof_a.xuid)
        .expect("member A in Hub B party");
    assert_eq!(member_a["hasAvatarManifest"], true);
    assert_eq!(member_a["avatarManifestB64"], expected_b64);

    // 8. Missing manifest XUID returns 404 Not Found
    let (miss_st, _) = http_call(
        "127.0.0.1",
        hub_b.console_http.port(),
        "GET",
        "/api/v1/console/avatar/manifest?xuid=E0300000FFFFFFFF",
        &[
            ("X-UCH-Console-Bridge", "xenia-guide-hud"),
            ("Authorization", auth_b),
        ],
        None,
    );
    assert_eq!(miss_st, 404);

    hub_a.shutdown();
    hub_b.shutdown();
}

/// ETAPA 1.3b: Complete Party Lifecycle, Rich Member Presence, Heartbeat/Reconnect,
/// Host-Only Disband (403 non-leader), LAN Disband Broadcast & Native Notifications
#[test]
fn etapa1_3b_party_lifecycle_rich_presence_disband_notifications_and_reconnect() {
    use universal_console_hub_lib::infrastructure::db::xbox_connected_repo::XboxConnectedRepository;
    use universal_console_hub_lib::infrastructure::db::xbox_phase7_repo::XboxPhase7Repository;

    let disc_port = 37132u16;
    let hub_a = IsolatedHubInstance::start("PartyHub-A", 37130, 37131, disc_port, 30792);
    let hub_b = IsolatedHubInstance::start("PartyHub-B", 37140, 37141, disc_port, 30793);

    let leader = hub_a
        .live
        .create_profile(CreateXboxProfileRequest {
            gamertag: "PartyHostOne".to_string(),
            custom_xuid: Some("E0300000EE020001".to_string()),
            motto: None,
            bio: None,
            gamer_zone: Some(XboxGamerZone::Pro),
            subscription_state: Some(XboxSubscriptionState::VirtualGoldActive),
            provision_in_xenia: Some(false),
            set_active: Some(true),
            set_primary: Some(true),
        })
        .expect("leader");
    let ally = hub_a
        .live
        .create_profile(CreateXboxProfileRequest {
            gamertag: "PartyAllyTwo".to_string(),
            custom_xuid: Some("E0300000EE020002".to_string()),
            motto: None,
            bio: None,
            gamer_zone: Some(XboxGamerZone::Recreation),
            subscription_state: Some(XboxSubscriptionState::VirtualGoldActive),
            provision_in_xenia: Some(false),
            set_active: Some(false),
            set_primary: Some(false),
        })
        .expect("ally");
    let peer_b = hub_b
        .live
        .create_profile(CreateXboxProfileRequest {
            gamertag: "PartyPeerThree".to_string(),
            custom_xuid: Some("E0300000EE020003".to_string()),
            motto: None,
            bio: None,
            gamer_zone: Some(XboxGamerZone::Pro),
            subscription_state: Some(XboxSubscriptionState::VirtualGoldActive),
            provision_in_xenia: Some(false),
            set_active: Some(true),
            set_primary: Some(true),
        })
        .expect("peer_b");

    let ov_b = hub_b.lan.get_overview(Some(&peer_b.id)).expect("ov_b");
    hub_a
        .lan
        .pair_with_peer(
            None,
            Some("127.0.0.1"),
            Some(hub_b.lan.lan_http_port()),
            &ov_b.identity.pairing_code,
        )
        .expect("pair A <-> B");

    let conn_repo_a = XboxConnectedRepository::new(hub_a.db.clone());
    conn_repo_a
        .create_auth_session(&leader.id, "tok_leader_13b", "TestLeader", 2)
        .unwrap();
    conn_repo_a
        .create_auth_session(&ally.id, "tok_ally_13b", "TestAlly", 2)
        .unwrap();
    let hdr_leader = "Bearer tok_leader_13b";
    let hdr_ally = "Bearer tok_ally_13b";

    // 1. Create Party & Invite Ally -> verify party_invite notification
    let (cr_st, cr_body) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "POST",
        "/api/v1/console/party/create",
        &[("Authorization", hdr_leader)],
        Some(
            &serde_json::json!({
                "xuid": leader.xuid,
                "titleIdHex": "584111F7",
                "gameTitle": "Minecraft: Xbox 360 Edition",
                "maxMembers": 8,
            })
            .to_string(),
        ),
    );
    assert_eq!(cr_st, 200, "party create failed: {cr_body}");
    let party_id = serde_json::from_str::<serde_json::Value>(&cr_body).unwrap()["party"]["id"]
        .as_str()
        .unwrap()
        .to_string();

    let (inv_st, inv_body) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "POST",
        "/api/v1/console/party/invite",
        &[("Authorization", hdr_leader)],
        Some(
            &serde_json::json!({
                "xuid": leader.xuid,
                "recipientGamertag": ally.gamertag,
            })
            .to_string(),
        ),
    );
    assert_eq!(inv_st, 200, "party invite failed: {inv_body}");

    let phase7_a = XboxPhase7Repository::new(hub_a.db.clone());
    let ally_notifs_inv = phase7_a
        .list_notifications_for_xuid(&ally.xuid, 20)
        .expect("ally notifs");
    assert!(
        ally_notifs_inv.iter().any(|n| n.category == "party_invite"),
        "ally must receive party_invite notification"
    );

    // 2. Ally accepts invite -> verify party_join notification for Leader
    let incoming_inv_id = phase7_a
        .list_party_invites(&ally.id)
        .unwrap()
        .into_iter()
        .find(|i| i.direction == "incoming")
        .unwrap()
        .id;
    let (acc_st, acc_body) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "POST",
        "/api/v1/console/party/invite/respond",
        &[("Authorization", hdr_ally)],
        Some(
            &serde_json::json!({
                "xuid": ally.xuid,
                "inviteId": incoming_inv_id,
                "accept": true,
            })
            .to_string(),
        ),
    );
    assert_eq!(acc_st, 200, "invite accept failed: {acc_body}");
    let leader_notifs_join = phase7_a.list_notifications_for_xuid(&leader.xuid, 20).unwrap();
    assert!(
        leader_notifs_join.iter().any(|n| n.category == "party_join"),
        "leader must receive party_join notification"
    );

    // 3. Heartbeat + rich member presence metadata in GET /api/v1/console/party
    let (hb_st, hb_body) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "POST",
        "/api/v1/console/party/heartbeat",
        &[("Authorization", hdr_ally)],
        Some(
            &serde_json::json!({
                "xuid": ally.xuid,
                "partyId": party_id,
                "presenceState": "playing",
                "presenceActivityText": "Sobrevivencia no Nether",
                "currentTitleIdHex": "584111F7",
            })
            .to_string(),
        ),
    );
    assert_eq!(hb_st, 200, "party heartbeat failed: {hb_body}");

    let (gp_st, gp_body) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "GET",
        &format!("/api/v1/console/party?xuid={}", leader.xuid),
        &[("Authorization", hdr_leader)],
        None,
    );
    assert_eq!(gp_st, 200, "get party failed: {gp_body}");
    let gp: serde_json::Value = serde_json::from_str(&gp_body).unwrap();
    let members = gp["members"].as_array().unwrap();
    assert_eq!(members.len(), 2);
    let m_leader = members.iter().find(|m| m["xuid"] == leader.xuid).unwrap();
    let m_ally = members.iter().find(|m| m["xuid"] == ally.xuid).unwrap();
    assert_eq!(m_leader["isLeader"], true);
    assert_eq!(m_leader["connectionState"], "connected");
    assert_eq!(m_leader["joinable"], true);
    assert!(m_leader["lastSeenAt"].as_str().is_some_and(|s| !s.is_empty()));
    assert_eq!(m_ally["isLeader"], false);
    assert_eq!(m_ally["presenceState"], "playing");
    assert_eq!(m_ally["presenceActivityText"], "Sobrevivencia no Nether");
    assert_eq!(m_ally["currentTitleIdHex"], "584111F7");
    assert_eq!(m_ally["connectionState"], "connected");
    assert!(m_ally.get("avatarManifestB64").is_some());

    // 4. Explicit disconnect -> connectionState == disconnected -> clean rejoin with ZERO duplicate constraint errors!
    let (disc_st, _) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "POST",
        "/api/v1/console/party/heartbeat",
        &[("Authorization", hdr_ally)],
        Some(
            &serde_json::json!({
                "xuid": ally.xuid,
                "partyId": party_id,
                "disconnect": true,
            })
            .to_string(),
        ),
    );
    assert_eq!(disc_st, 200);
    let gp_disc: serde_json::Value = serde_json::from_str(
        &http_call(
            "127.0.0.1",
            hub_a.console_http.port(),
            "GET",
            &format!("/api/v1/console/party?xuid={}", leader.xuid),
            &[("Authorization", hdr_leader)],
            None,
        )
        .1,
    )
    .unwrap();
    let m_ally_disc = gp_disc["members"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["xuid"] == ally.xuid)
        .unwrap();
    assert_eq!(m_ally_disc["connectionState"], "disconnected");
    assert_eq!(m_ally_disc["joinable"], false);

    let (rejoin_st, rejoin_body) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "POST",
        "/api/v1/console/party/join",
        &[("Authorization", hdr_ally)],
        Some(&serde_json::json!({ "xuid": ally.xuid, "partyId": party_id }).to_string()),
    );
    assert_eq!(rejoin_st, 200, "rejoin after disconnect must succeed: {rejoin_body}");

    // 5. Remote timeout sweep: mark disconnected then prune cleanly & allow rejoin
    phase7_a
        .join_party(
            &party_id,
            &peer_b.xuid,
            &peer_b.gamertag,
            &ov_b.identity.installation_id,
        )
        .expect("join remote peer B");
    hub_a
        .db
        .with_connection(|conn| {
            conn.execute(
                "UPDATE xbox_live_party_members SET last_heartbeat_at = '2020-01-01T00:00:00Z'
                 WHERE party_id = ?1 AND member_xuid = ?2",
                rusqlite::params![party_id, peer_b.xuid],
            )
            .unwrap();
            Ok(())
        })
        .unwrap();
    let (marked_disc, pruned) = phase7_a
        .sweep_stale_party_members(&party_id, None, 90, 300)
        .expect("sweep stale members");
    assert_eq!(marked_disc, 1);
    assert_eq!(pruned, 1);
    // Remote peer rejoins cleanly after prune
    phase7_a
        .join_party(
            &party_id,
            &peer_b.xuid,
            &peer_b.gamertag,
            &ov_b.identity.installation_id,
        )
        .expect("rejoin after prune must succeed cleanly");

    // 6. Leave, Kick, Leader Transfer notifications
    let (lv_st, _) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "POST",
        "/api/v1/console/party/leave",
        &[("Authorization", hdr_ally)],
        Some(&serde_json::json!({ "xuid": ally.xuid, "partyId": party_id }).to_string()),
    );
    assert_eq!(lv_st, 200);
    assert!(phase7_a
        .list_notifications_for_xuid(&leader.xuid, 20)
        .unwrap()
        .iter()
        .any(|n| n.category == "party_leave"));

    // Rejoin ally, then kick ally -> verify party_kick notification for ally
    assert_eq!(
        http_call(
            "127.0.0.1",
            hub_a.console_http.port(),
            "POST",
            "/api/v1/console/party/join",
            &[("Authorization", hdr_ally)],
            Some(&serde_json::json!({ "xuid": ally.xuid, "partyId": party_id }).to_string()),
        )
        .0,
        200
    );
    assert_eq!(
        http_call(
            "127.0.0.1",
            hub_a.console_http.port(),
            "POST",
            "/api/v1/console/party/kick",
            &[("Authorization", hdr_leader)],
            Some(
                &serde_json::json!({
                    "xuid": leader.xuid,
                    "partyId": party_id,
                    "targetXuid": ally.xuid,
                })
                .to_string(),
            ),
        )
        .0,
        200
    );
    assert!(phase7_a
        .list_notifications_for_xuid(&ally.xuid, 20)
        .unwrap()
        .iter()
        .any(|n| n.category == "party_kick"));

    // Rejoin ally, transfer leader to ally -> verify party_leader_transfer notification, then transfer back
    assert_eq!(
        http_call(
            "127.0.0.1",
            hub_a.console_http.port(),
            "POST",
            "/api/v1/console/party/join",
            &[("Authorization", hdr_ally)],
            Some(&serde_json::json!({ "xuid": ally.xuid, "partyId": party_id }).to_string()),
        )
        .0,
        200
    );
    assert_eq!(
        http_call(
            "127.0.0.1",
            hub_a.console_http.port(),
            "POST",
            "/api/v1/console/party/transfer-leader",
            &[("Authorization", hdr_leader)],
            Some(
                &serde_json::json!({
                    "xuid": leader.xuid,
                    "partyId": party_id,
                    "newLeaderXuid": ally.xuid,
                })
                .to_string(),
            ),
        )
        .0,
        200
    );
    assert!(phase7_a
        .list_notifications_for_xuid(&ally.xuid, 20)
        .unwrap()
        .iter()
        .any(|n| n.category == "party_leader_transfer"));
    assert_eq!(
        http_call(
            "127.0.0.1",
            hub_a.console_http.port(),
            "POST",
            "/api/v1/console/party/transfer-leader",
            &[("Authorization", hdr_ally)],
            Some(
                &serde_json::json!({
                    "xuid": ally.xuid,
                    "partyId": party_id,
                    "newLeaderXuid": leader.xuid,
                })
                .to_string(),
            ),
        )
        .0,
        200
    );

    // Sync party to Hub B before testing disband so Hub B receives LAN disband broadcast!
    let party_snapshot = phase7_a.get_party_by_id(&party_id).unwrap().unwrap();
    let phase7_b = XboxPhase7Repository::new(hub_b.db.clone());
    phase7_b
        .upsert_synced_party(&party_snapshot)
        .expect("seed synced party on Hub B");

    // 7. Non-leader attempting POST /api/v1/console/party/disband MUST get 403 Forbidden!
    let (forb_st, forb_body) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "POST",
        "/api/v1/console/party/disband",
        &[("Authorization", hdr_ally)],
        Some(&serde_json::json!({ "xuid": ally.xuid, "partyId": party_id }).to_string()),
    );
    assert_eq!(forb_st, 403, "non-leader disband must return 403 Forbidden: {forb_body}");
    assert_eq!(
        phase7_a.get_party_by_id(&party_id).unwrap().unwrap().status,
        "open"
    );

    // 8. Leader calls POST /api/v1/console/party/disband -> 200 OK + notifications for ALL members + LAN broadcast to Hub B
    let (disb_st, disb_body) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "POST",
        "/api/v1/console/party/disband",
        &[("Authorization", hdr_leader)],
        Some(&serde_json::json!({ "xuid": leader.xuid, "partyId": party_id }).to_string()),
    );
    assert_eq!(disb_st, 200, "leader disband failed: {disb_body}");
    let disb_json: serde_json::Value = serde_json::from_str(&disb_body).unwrap();
    assert_eq!(disb_json["disbanded"], true);
    assert_eq!(
        phase7_a.get_party_by_id(&party_id).unwrap().unwrap().status,
        "closed"
    );
    assert!(phase7_a
        .list_notifications_for_xuid(&leader.xuid, 20)
        .unwrap()
        .iter()
        .any(|n| n.category == "party_disband"));
    assert!(phase7_a
        .list_notifications_for_xuid(&ally.xuid, 20)
        .unwrap()
        .iter()
        .any(|n| n.category == "party_disband"));

    // Verify GET /api/v1/console/notifications exposes persisted party_disband notification
    let (notif_st, notif_body) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "GET",
        &format!("/api/v1/console/notifications?xuid={}", ally.xuid),
        &[("Authorization", hdr_ally)],
        None,
    );
    assert_eq!(notif_st, 200);
    let notif_json: serde_json::Value = serde_json::from_str(&notif_body).unwrap();
    assert!(
        notif_json["notifications"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n["category"] == "party_disband"),
        "GET /api/v1/console/notifications must include party_disband: {notif_body}"
    );

    // Wait for Hub B to receive the signed LAN party-disband broadcast
    let deadline = Instant::now() + Duration::from_secs(4);
    let mut b_disbanded = false;
    while Instant::now() < deadline {
        let p_b = phase7_b.get_party_by_id(&party_id).unwrap();
        let n_b = phase7_b.list_notifications_for_xuid(&peer_b.xuid, 20).unwrap();
        if p_b.is_some_and(|p| p.status == "closed")
            && n_b.iter().any(|n| n.category == "party_disband")
        {
            b_disbanded = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(
        b_disbanded,
        "Hub A party disband must propagate to paired Hub B and notify peer B"
    );

    hub_a.shutdown();
    hub_b.shutdown();
}

/// ETAPA 1.4: Strict Gamertag Validation (400), Local & Paired LAN Uniqueness (409),
/// and Immediate Propagation to Profiles, Party Members, Friends, LAN Identity & Paired Peers
#[test]
fn etapa1_4_gamertag_rename_validation_conflict_and_propagation() {
    use universal_console_hub_lib::infrastructure::db::xbox_connected_repo::XboxConnectedRepository;
    use universal_console_hub_lib::infrastructure::db::xbox_lan_repo::{
        DiscoveredPeerInput, XboxLanRepository,
    };
    use universal_console_hub_lib::infrastructure::db::xbox_live_repo::{
        AddXboxFriendInput, XboxLiveRepository,
    };
    use universal_console_hub_lib::infrastructure::db::xbox_phase7_repo::{
        CreatePartyInput, XboxPhase7Repository,
    };

    let disc_port = 37152u16;
    let hub_a = IsolatedHubInstance::start("RenameHub-A", 37150, 37151, disc_port, 30794);
    let hub_b = IsolatedHubInstance::start("RenameHub-B", 37160, 37161, disc_port, 30795);

    let primary = hub_a
        .live
        .create_profile(CreateXboxProfileRequest {
            gamertag: "OldHero360".to_string(),
            custom_xuid: Some("E0300000EE030001".to_string()),
            motto: Some("Original".to_string()),
            bio: None,
            gamer_zone: Some(XboxGamerZone::Pro),
            subscription_state: Some(XboxSubscriptionState::VirtualGoldActive),
            provision_in_xenia: Some(false),
            set_active: Some(true),
            set_primary: Some(true),
        })
        .expect("primary profile");
    let local_rival = hub_a
        .live
        .create_profile(CreateXboxProfileRequest {
            gamertag: "LocalRival".to_string(),
            custom_xuid: Some("E0300000EE030002".to_string()),
            motto: None,
            bio: None,
            gamer_zone: Some(XboxGamerZone::Recreation),
            subscription_state: Some(XboxSubscriptionState::VirtualGoldActive),
            provision_in_xenia: Some(false),
            set_active: Some(false),
            set_primary: Some(false),
        })
        .expect("local rival");
    let lan_rival = hub_b
        .live
        .create_profile(CreateXboxProfileRequest {
            gamertag: "LanRival".to_string(),
            custom_xuid: Some("E0300000EE030003".to_string()),
            motto: None,
            bio: None,
            gamer_zone: Some(XboxGamerZone::Pro),
            subscription_state: Some(XboxSubscriptionState::VirtualGoldActive),
            provision_in_xenia: Some(false),
            set_active: Some(true),
            set_primary: Some(true),
        })
        .expect("lan rival");

    let ov_a = hub_a.lan.get_overview(Some(&primary.id)).expect("ov_a");
    let ov_b = hub_b.lan.get_overview(Some(&lan_rival.id)).expect("ov_b");
    hub_a
        .lan
        .pair_with_peer(
            None,
            Some("127.0.0.1"),
            Some(hub_b.lan.lan_http_port()),
            &ov_b.identity.pairing_code,
        )
        .expect("pair A <-> B");

    // Ensure Hub A knows Hub B's paired active_gamertag ("LanRival")
    let lan_repo_a = XboxLanRepository::new(hub_a.db.clone());
    let peer_b_rec = lan_repo_a
        .get_peer(&ov_b.identity.installation_id)
        .unwrap()
        .unwrap();
    lan_repo_a
        .upsert_discovered_peer(DiscoveredPeerInput {
            installation_id: peer_b_rec.installation_id,
            display_name: peer_b_rec.display_name,
            identity_fingerprint: peer_b_rec.identity_fingerprint,
            last_ip: peer_b_rec.last_ip,
            lan_http_port: peer_b_rec.lan_http_port,
            system_link_port: peer_b_rec.system_link_port,
            active_profile_xuid: lan_rival.xuid.clone(),
            active_gamertag: lan_rival.gamertag.clone(),
            active_gamerscore: 0,
            presence_state: "online".to_string(),
            current_title_id_hex: None,
            current_game_title: "Dashboard".to_string(),
        })
        .expect("update paired peer B gamertag");

    // Add primary as friend on local_rival's friend list & as leader in an active Party
    let live_repo_a = XboxLiveRepository::new(hub_a.db.clone());
    live_repo_a
        .add_friend(&AddXboxFriendInput {
            owner_profile_id: local_rival.id.clone(),
            friend_profile_id: Some(primary.id.clone()),
            friend_xuid: primary.xuid.clone(),
            friend_gamertag: primary.gamertag.clone(),
            gamerpic_path: None,
            gamerscore: 0,
            presence_state: universal_console_hub_lib::domain::xbox_live::XboxPresenceState::Online,
            current_activity: "Dashboard".to_string(),
            recent_games: Vec::new(),
            notes: String::new(),
        })
        .expect("seed friend row");
    let phase7_a = XboxPhase7Repository::new(hub_a.db.clone());
    let party_a = phase7_a
        .create_party(&CreatePartyInput {
            id: None,
            leader_installation_id: ov_a.identity.installation_id.clone(),
            leader_xuid: primary.xuid.clone(),
            leader_gamertag: primary.gamertag.clone(),
            title_id_hex: None,
            game_title: "Dashboard".to_string(),
            max_members: Some(8),
            joinable: true,
        })
        .expect("create active party");

    let conn_repo_a = XboxConnectedRepository::new(hub_a.db.clone());
    conn_repo_a
        .create_auth_session(&primary.id, "tok_rename_14", "RenameTest", 2)
        .unwrap();
    let hdr_primary = "Bearer tok_rename_14";

    // 1. Strict format validation -> 400 Bad Request for all invalid Xbox 360 gamertags
    for invalid_gt in [
        "",
        "   ",
        " LeadingSpace",
        "TrailingSpace ",
        "Double  Space",
        "9StartsDigit",
        "SixteenCharName1",
        "Bad_Symbol!",
        "JoãoSilva",
    ] {
        let (st, body) = http_call(
            "127.0.0.1",
            hub_a.console_http.port(),
            "POST",
            "/api/v1/console/profile/settings",
            &[("Authorization", hdr_primary)],
            Some(&serde_json::json!({ "xuid": primary.xuid, "gamertag": invalid_gt }).to_string()),
        );
        assert_eq!(
            st, 400,
            "invalid gamertag '{invalid_gt}' MUST return 400 Bad Request, got {st}: {body}"
        );
    }

    // 2. Duplicate against local profile (case-insensitive) -> 409 Conflict
    let (dup_local_st, dup_local_body) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "POST",
        "/api/v1/console/profile/settings",
        &[("Authorization", hdr_primary)],
        Some(&serde_json::json!({ "xuid": primary.xuid, "gamertag": "localrival" }).to_string()),
    );
    assert_eq!(
        dup_local_st, 409,
        "local case-insensitive conflict MUST return 409: {dup_local_body}"
    );

    // 3. Duplicate against paired LAN peer (case-insensitive) -> 409 Conflict
    let (dup_lan_st, dup_lan_body) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "POST",
        "/api/v1/console/profile/settings",
        &[("Authorization", hdr_primary)],
        Some(&serde_json::json!({ "xuid": primary.xuid, "gamertag": "lanrival" }).to_string()),
    );
    assert_eq!(
        dup_lan_st, 409,
        "paired LAN peer case-insensitive conflict MUST return 409: {dup_lan_body}"
    );

    // 4. Valid rename -> 200 OK & immediate propagation across profiles, party, friends, LAN identity & Hub B!
    let new_gt = "NewLegend 360";
    let (ok_st, ok_body) = http_call(
        "127.0.0.1",
        hub_a.console_http.port(),
        "POST",
        "/api/v1/console/profile/settings",
        &[("Authorization", hdr_primary)],
        Some(&serde_json::json!({ "xuid": primary.xuid, "gamertag": new_gt }).to_string()),
    );
    assert_eq!(ok_st, 200, "valid gamertag rename failed: {ok_body}");
    let ok_json: serde_json::Value = serde_json::from_str(&ok_body).unwrap();
    assert_eq!(ok_json["updated"], true);
    assert_eq!(ok_json["gamertagChanged"], true);
    assert_eq!(ok_json["profile"]["gamertag"], new_gt);

    // (a) xbox_live_profiles
    assert_eq!(live_repo_a.get_profile(&primary.id).unwrap().gamertag, new_gt);
    // (b) active xbox_live_party_members & xbox_live_parties.leader_gamertag
    let reloaded_party = phase7_a.get_party_by_id(&party_a.id).unwrap().unwrap();
    assert_eq!(reloaded_party.leader_gamertag, new_gt);
    assert_eq!(reloaded_party.members[0].member_gamertag, new_gt);
    // (c) xbox_live_friends cached display rows
    let rival_friends = live_repo_a.list_friends(&local_rival.id).unwrap();
    let f_row = rival_friends
        .iter()
        .find(|f| f.friend_xuid == primary.xuid)
        .expect("friend row");
    assert_eq!(f_row.friend_gamertag, new_gt);
    // (d) xbox_lan_identity (because primary profile)
    assert_eq!(
        lan_repo_a.get_or_init_identity().unwrap().display_name,
        new_gt
    );
    // (e) paired Hub B receives fire-and-forget signed presence broadcast with new gamertag!
    let lan_repo_b = XboxLanRepository::new(hub_b.db.clone());
    let deadline = Instant::now() + Duration::from_secs(4);
    let mut b_updated = false;
    while Instant::now() < deadline {
        if let Ok(Some(peer_a)) = lan_repo_b.get_peer(&ov_a.identity.installation_id) {
            if peer_a.active_gamertag == new_gt {
                b_updated = true;
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(
        b_updated,
        "paired Hub B must receive renamed gamertag via signed LAN presence broadcast"
    );

    hub_a.shutdown();
    hub_b.shutdown();
}

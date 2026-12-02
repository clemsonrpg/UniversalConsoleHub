use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, UdpSocket};
use std::path::PathBuf;
use std::sync::{Arc, Once};
use std::time::Duration;

use chrono::{Duration as ChronoDuration, Utc};
use tempfile::TempDir;

use universal_console_hub_lib::application::xbox_lan_service::XboxLanService;
use universal_console_hub_lib::application::xbox_live_service::{
    CreateXboxProfileRequest, XboxLiveService,
};
use universal_console_hub_lib::domain::error::DomainError;
use universal_console_hub_lib::domain::xbox_lan::{sign_lan_request, LanTrustStatus};
use universal_console_hub_lib::domain::xbox_live::{
    XboxGamerZone, XboxMessageType, XboxSubscriptionState,
};
use universal_console_hub_lib::infrastructure::db::manager::DatabaseManager;
use universal_console_hub_lib::infrastructure::db::xbox_connected_repo::XboxConnectedRepository;
use universal_console_hub_lib::infrastructure::db::xbox_lan_repo::XboxLanRepository;
use universal_console_hub_lib::infrastructure::db::xbox_live_repo::{
    SendXboxMessageInput, XboxLiveRepository,
};
use universal_console_hub_lib::infrastructure::db::xbox_multiplayer_repo::{
    CreateGameInviteInput, CreateXSessionInput, JoinXSessionInput, XboxMultiplayerRepository,
};
use universal_console_hub_lib::infrastructure::db::xbox_phase7_repo::{
    UniversalPartyMemberRecord, XboxPhase7Repository,
};
use universal_console_hub_lib::infrastructure::system::universal_live_udp_relay::{
    decode_relay_frame, encode_relay_frame, hex16_to_bytes8, RelayConfig, RelayOpcode,
    UniversalLiveUdpRelay, MAX_PEERS_PER_ROOM, MAX_RELAY_PAYLOAD_BYTES, MAX_ROOMS,
};
use universal_console_hub_lib::infrastructure::system::xbox_live_http_server::XboxLiveHttpServer;

static INIT_EPHEMERAL_RELAY: Once = Once::new();

fn ensure_ephemeral_relay_env() {
    INIT_EPHEMERAL_RELAY.call_once(|| {
        std::env::set_var("UCH_RELAY_PORT", "0");
    });
}

fn http_call(
    host: &str,
    port: u16,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: Option<&str>,
) -> (u16, String, String) {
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
    let _ = stream.flush();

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

fn raw_http_call(host: &str, port: u16, raw_request: &[u8]) -> (u16, String) {
    let addr: SocketAddr = format!("{host}:{port}").parse().expect("valid addr");
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(3))
        .expect("connect raw HTTP");
    stream.set_read_timeout(Some(Duration::from_secs(3))).ok();
    stream.set_write_timeout(Some(Duration::from_secs(3))).ok();
    let _ = stream.write_all(raw_request);
    let _ = stream.flush();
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

struct IsolatedSecurityHub {
    dir: TempDir,
    db: DatabaseManager,
    live: XboxLiveService,
    lan: XboxLanService,
    console_http: XboxLiveHttpServer,
}

impl IsolatedSecurityHub {
    fn start(name: &str, disc_port: u16, sl_port: u16) -> Self {
        ensure_ephemeral_relay_env();
        let dir = TempDir::new().expect("tempdir");
        let db = DatabaseManager::open(&dir.path().join("hub.db")).expect("open isolated db");
        let live = XboxLiveService::new(
            db.clone(),
            dir.path().join("covers"),
            dir.path().join("backups"),
        );
        let lan = XboxLanService::new_with_instance_config(db.clone(), name, 0, disc_port, sl_port);
        let console_http = XboxLiveHttpServer::start_with_console_downloader_and_lan(
            db.clone(),
            0,
            None,
            Some(Arc::new(lan.clone())),
        )
        .expect("start console loopback server");
        lan.set_local_console_port(console_http.port());
        Self {
            dir,
            db,
            live,
            lan,
            console_http,
        }
    }

    fn create_profile(&self, gamertag: &str, xuid: &str, active: bool) -> (String, String) {
        let prof = self
            .live
            .create_profile(CreateXboxProfileRequest {
                gamertag: gamertag.to_string(),
                custom_xuid: Some(xuid.to_string()),
                motto: Some(format!("Motto {gamertag}")),
                bio: None,
                gamer_zone: Some(XboxGamerZone::Pro),
                subscription_state: Some(XboxSubscriptionState::VirtualGoldActive),
                provision_in_xenia: Some(false),
                set_active: Some(active),
                set_primary: Some(active),
            })
            .expect("create profile");
        (prof.id, prof.xuid)
    }

    fn issue_bearer_token(&self, profile_id: &str, raw_token: &str) -> String {
        let repo = XboxConnectedRepository::new(self.db.clone());
        let sess = repo
            .create_auth_session(profile_id, raw_token, "SecurityTestXenia", 7)
            .expect("create auth session");
        sess.id
    }

    fn console_post(&self, path: &str, token: Option<&str>, body: &serde_json::Value) -> (u16, serde_json::Value) {
        let body_str = serde_json::to_string(body).expect("serialize body");
        let auth_val = token.map(|t| format!("Bearer {t}"));
        let mut headers: Vec<(&str, &str)> = Vec::new();
        if let Some(ref auth) = auth_val {
            headers.push(("Authorization", auth.as_str()));
        }
        let (status, _head, raw) = http_call(
            "127.0.0.1",
            self.console_http.port(),
            "POST",
            path,
            &headers,
            Some(&body_str),
        );
        let json = serde_json::from_str(&raw).unwrap_or_else(|_| serde_json::json!({ "raw": raw }));
        (status, json)
    }

    fn console_get(&self, path: &str, token: Option<&str>, extra: &[(&str, &str)]) -> (u16, serde_json::Value) {
        let auth_val = token.map(|t| format!("Bearer {t}"));
        let mut headers: Vec<(&str, &str)> = extra.to_vec();
        if let Some(ref auth) = auth_val {
            headers.push(("Authorization", auth.as_str()));
        }
        let (status, _head, raw) = http_call(
            "127.0.0.1",
            self.console_http.port(),
            "GET",
            path,
            &headers,
            None,
        );
        let json = serde_json::from_str(&raw).unwrap_or_else(|_| serde_json::json!({ "raw": raw }));
        (status, json)
    }

    fn shutdown(&self) {
        self.console_http.shutdown();
        self.lan.shutdown();
    }
}

#[allow(clippy::too_many_arguments)]
fn send_signed_lan_raw(
    target_port: u16,
    peer_id: &str,
    shared_secret: &str,
    session_token: &str,
    method: &str,
    sign_target: &str,
    wire_target: &str,
    ts: i64,
    nonce: &str,
    sign_body: &str,
    wire_body: &str,
) -> (u16, serde_json::Value) {
    let sig = sign_lan_request(
        shared_secret,
        method,
        sign_target,
        ts,
        nonce,
        sign_body.as_bytes(),
    );
    let ts_str = ts.to_string();
    let headers = [
        ("X-UCH-Peer-Id", peer_id),
        ("X-UCH-Timestamp", ts_str.as_str()),
        ("X-UCH-Nonce", nonce),
        ("X-UCH-Session-Token", session_token),
        ("X-UCH-Signature", sig.as_str()),
    ];
    let body_opt = if method.eq_ignore_ascii_case("GET") {
        None
    } else {
        Some(wire_body)
    };
    let (status, _head, raw) = http_call("127.0.0.1", target_port, method, wire_target, &headers, body_opt);
    let json = serde_json::from_str(&raw).unwrap_or_else(|_| serde_json::json!({ "raw": raw }));
    (status, json)
}

// ============================================================================
// 1. Console Auth Fail-Closed, Origin Anti-CSRF & Status PIN Hygiene
// ============================================================================

#[test]
fn console_auth_rejects_missing_malformed_revoked_and_expired_bearer_tokens() {
    let hub = IsolatedSecurityHub::start("SecAuthHub", 36911, 30911);
    let (prof_id, _xuid) = hub.create_profile("SecAuthAlpha", "E030000010010001", true);

    let tok_valid = "uch_test_token_valid_0001";
    let sess_valid_id = hub.issue_bearer_token(&prof_id, tok_valid);
    let tok_revoked = "uch_test_token_revoked_0002";
    let sess_revoked_id = hub.issue_bearer_token(&prof_id, tok_revoked);
    let tok_expired = "uch_test_token_expired_0003";
    let sess_expired_id = hub.issue_bearer_token(&prof_id, tok_expired);

    let connected_repo = XboxConnectedRepository::new(hub.db.clone());
    assert!(connected_repo.revoke_auth_session(&sess_revoked_id).unwrap());

    // Backdate expired token strictly in SQLite
    hub.db
        .with_connection(|conn| {
            conn.execute(
                "UPDATE xbox_live_auth_sessions SET expires_at = '2020-01-01T00:00:00Z' WHERE id = ?1",
                [&sess_expired_id],
            )
            .unwrap();
            Ok(())
        })
        .unwrap();

    // 1. Unauthenticated /api/v1/console/status succeeds (public allowlist) and NEVER leaks lanPairingCode
    let actual_pin = hub.lan.get_overview(None).unwrap().identity.pairing_code;
    let (st_status, st_json) = hub.console_get("/api/v1/console/status", None, &[]);
    assert_eq!(st_status, 200);
    let status_serialized = st_json.to_string();
    assert!(
        !status_serialized.contains("lanPairingCode"),
        "unauthenticated /status must not expose lanPairingCode"
    );
    assert!(
        !status_serialized.contains(&actual_pin),
        "unauthenticated /status must not leak actual pairing PIN"
    );

    // 2. Origin header (anti-CSRF / DNS rebinding) -> 403 even on /status and with valid Bearer
    let (origin_st, _) = hub.console_get(
        "/api/v1/console/status",
        None,
        &[("Origin", "http://evil.example")],
    );
    assert_eq!(origin_st, 403);
    let (origin_authed_st, _) = hub.console_get(
        "/api/v1/console/profile",
        Some(tok_valid),
        &[("Origin", "http://evil.example")],
    );
    assert_eq!(origin_authed_st, 403);

    // 3. Mutating console endpoints reject missing, malformed, revoked, and expired Bearer tokens with 401
    let mutating_routes = [
        (
            "/api/v1/console/profile/settings",
            serde_json::json!({ "motto": "UnauthHack" }),
        ),
        (
            "/api/v1/console/party/create",
            serde_json::json!({ "gameTitle": "UnauthParty" }),
        ),
        (
            "/api/v1/console/xsession/create",
            serde_json::json!({ "gameTitle": "UnauthXSession", "privacyMode": "public" }),
        ),
        ("/api/v1/console/lan/rotate-pin", serde_json::json!({})),
        (
            "/api/v1/console/lan/pair",
            serde_json::json!({ "peerIp": "192.168.1.99", "pairingCode": "123456" }),
        ),
    ];

    for (route, body) in &mutating_routes {
        // Missing Authorization header -> 401
        let (st_missing, _) = hub.console_post(route, None, body);
        assert_eq!(st_missing, 401, "missing Bearer must return 401 on {route}");

        // Malformed Authorization: Basic -> 401
        let body_str = serde_json::to_string(body).unwrap();
        let (st_basic, _, _) = http_call(
            "127.0.0.1",
            hub.console_http.port(),
            "POST",
            route,
            &[("Authorization", "Basic dXNlcjpwYXNz")],
            Some(&body_str),
        );
        assert_eq!(st_basic, 401, "malformed Basic auth must return 401 on {route}");

        // Revoked token -> 401
        let (st_revoked, _) = hub.console_post(route, Some(tok_revoked), body);
        assert_eq!(st_revoked, 401, "revoked Bearer must return 401 on {route}");

        // Expired token -> 401
        let (st_expired, _) = hub.console_post(route, Some(tok_expired), body);
        assert_eq!(st_expired, 401, "expired Bearer must return 401 on {route}");
    }

    // Valid token works cleanly on /api/v1/console/profile
    let (st_ok, _) = hub.console_get("/api/v1/console/profile", Some(tok_valid), &[]);
    assert_eq!(st_ok, 200);
    let _ = sess_valid_id;

    hub.shutdown();
}

// ============================================================================
// 2. Cross-Profile Ownership Enforcement Across Social, Party, Messages & XSession
// ============================================================================

#[test]
fn console_cross_profile_ownership_enforced_across_social_party_messages_and_xsession() {
    let hub = IsolatedSecurityHub::start("SecOwnerHub", 36912, 30912);
    let (prof_a_id, _xuid_a) = hub.create_profile("OwnerAlpha", "E030000020010001", true);
    let (prof_b_id, xuid_b) = hub.create_profile("OwnerBravo", "E030000020020002", false);
    let (prof_c_id, _xuid_c) = hub.create_profile("OwnerCharlie", "E030000020030003", false);

    let tok_a = "uch_owner_tok_a_1111";
    let tok_b = "uch_owner_tok_b_2222";
    hub.issue_bearer_token(&prof_a_id, tok_a);
    hub.issue_bearer_token(&prof_b_id, tok_b);

    // Seed real data owned by Profile B: incoming friend request from C, unread message from C, active XSession hosted by B
    let connected_repo = XboxConnectedRepository::new(hub.db.clone());
    let freq_for_b = connected_repo
        .send_friend_request(&prof_c_id, &prof_b_id, "Hi B")
        .expect("seed friend request for B");

    let live_repo = XboxLiveRepository::new(hub.db.clone());
    let msg_for_b = live_repo
        .send_message(&SendXboxMessageInput {
            sender_profile_id: Some(prof_c_id.clone()),
            sender_gamertag: "OwnerCharlie".to_string(),
            recipient_profile_id: prof_b_id.clone(),
            recipient_gamertag: "OwnerBravo".to_string(),
            subject: "Private to B".to_string(),
            body: "Secret body".to_string(),
            message_type: XboxMessageType::Text,
        })
        .expect("seed message for B");

    let (st_xs, xs_b_json) = hub.console_post(
        "/api/v1/console/xsession/create",
        Some(tok_b),
        &serde_json::json!({
            "gameTitle": "Halo 3 Private",
            "privacyMode": "private",
            "maxPublicSlots": 4
        }),
    );
    assert_eq!(st_xs, 200);
    let sess_b_id = xs_b_json["session"]["id"].as_str().unwrap().to_string();

    // Authenticate strictly as Profile A (`tok_a`) and attempt to act as Profile B across every route:
    // 1. POST /profile/settings as B -> 403
    let (st, _) = hub.console_post(
        "/api/v1/console/profile/settings",
        Some(tok_a),
        &serde_json::json!({ "xuid": xuid_b, "motto": "PwnedByA" }),
    );
    assert_eq!(st, 403);
    assert_eq!(
        live_repo.get_profile(&prof_b_id).unwrap().motto,
        "Motto OwnerBravo"
    );

    // 2. POST /friends/request as B -> 403
    let (st, _) = hub.console_post(
        "/api/v1/console/friends/request",
        Some(tok_a),
        &serde_json::json!({ "xuid": xuid_b, "targetGamertag": "OwnerAlpha" }),
    );
    assert_eq!(st, 403);

    // 3. POST /friends/respond as B -> 403
    let (st, _) = hub.console_post(
        "/api/v1/console/friends/respond",
        Some(tok_a),
        &serde_json::json!({ "xuid": xuid_b, "requestId": freq_for_b.id, "action": "accept" }),
    );
    assert_eq!(st, 403);
    assert_eq!(
        connected_repo
            .list_friend_requests(&prof_b_id)
            .unwrap()
            .into_iter()
            .find(|r| r.id == freq_for_b.id)
            .unwrap()
            .status,
        "pending"
    );

    // 4. POST /friends/remove as B -> 403
    let (st, _) = hub.console_post(
        "/api/v1/console/friends/remove",
        Some(tok_a),
        &serde_json::json!({ "xuid": xuid_b, "friendGamertag": "OwnerCharlie" }),
    );
    assert_eq!(st, 403);

    // 5. POST /messages/send impersonating senderXuid = B -> 403
    let (st, _) = hub.console_post(
        "/api/v1/console/messages/send",
        Some(tok_a),
        &serde_json::json!({
            "senderXuid": xuid_b,
            "recipientGamertag": "OwnerCharlie",
            "body": "Forged from B"
        }),
    );
    assert_eq!(st, 403);

    // 6. POST /messages/read targeting Profile B's message -> 403, remains unread
    let (st, _) = hub.console_post(
        "/api/v1/console/messages/read",
        Some(tok_a),
        &serde_json::json!({ "xuid": xuid_b, "messageId": msg_for_b.id }),
    );
    assert_eq!(st, 403);
    let b_msg_after = live_repo
        .list_messages(&prof_b_id)
        .unwrap()
        .into_iter()
        .find(|m| m.id == msg_for_b.id)
        .unwrap();
    assert!(!b_msg_after.is_read, "Profile B message must remain unread");

    // 7. POST /party/create as B -> 403, no party created for B
    let (st, _) = hub.console_post(
        "/api/v1/console/party/create",
        Some(tok_a),
        &serde_json::json!({ "xuid": xuid_b, "gameTitle": "ForgedParty" }),
    );
    assert_eq!(st, 403);
    let phase7_repo = XboxPhase7Repository::new(hub.db.clone());
    assert!(phase7_repo.get_active_party_for_xuid(&xuid_b).unwrap().is_none());

    // 8. POST /xsession/join spoofing Profile B's XUID AND spoofing a non-local remote XUID -> BOTH 403
    let (st_b_spoof, _) = hub.console_post(
        "/api/v1/console/xsession/join",
        Some(tok_a),
        &serde_json::json!({ "sessionId": sess_b_id, "xuid": xuid_b }),
    );
    assert_eq!(st_b_spoof, 403);
    let (st_remote_spoof, _) = hub.console_post(
        "/api/v1/console/xsession/join",
        Some(tok_a),
        &serde_json::json!({ "sessionId": sess_b_id, "xuid": "E0300000DEAD9999" }),
    );
    assert_eq!(
        st_remote_spoof, 403,
        "spoofing a non-local remote XUID on /xsession/join must be rejected with 403"
    );

    // 9. POST /xsession/leave trying to evict host B -> 403
    let (st_leave, _) = hub.console_post(
        "/api/v1/console/xsession/leave",
        Some(tok_a),
        &serde_json::json!({ "sessionId": sess_b_id, "xuid": xuid_b }),
    );
    assert_eq!(st_leave, 403);

    // 10. POST /xsession/transport-confirm trying to confirm transport for Profile B -> 403
    let (st_tc, _) = hub.console_post(
        "/api/v1/console/xsession/transport-confirm",
        Some(tok_a),
        &serde_json::json!({
            "sessionId": sess_b_id,
            "xuid": xuid_b,
            "packetsRx": 10,
            "packetsTx": 10,
            "hostConfirmed": false
        }),
    );
    assert_eq!(st_tc, 403);

    // Verify zero mutation on B's private session
    let mp_repo = XboxMultiplayerRepository::new(hub.db.clone());
    let sess_after = mp_repo.get_xsession(&sess_b_id).unwrap().unwrap();
    assert_eq!(sess_after.participants.len(), 1);
    assert!(sess_after.host_xuid.eq_ignore_ascii_case(&xuid_b));

    hub.shutdown();
}

// ============================================================================
// 3. XSession Host-Only Mutations, Conflict Hijack & Honest Transport Confirm
// ============================================================================

#[test]
fn xsession_host_only_mutations_and_hijack_attempts_return_403() {
    let hub = IsolatedSecurityHub::start("SecXSessionHub", 36913, 30913);
    let (prof_a_id, xuid_a) = hub.create_profile("HostAlpha", "E030000030010001", true);
    let (prof_b_id, xuid_b) = hub.create_profile("JoinerBravo", "E030000030020002", false);

    let tok_a = "uch_xs_tok_a_1111";
    let tok_b = "uch_xs_tok_b_2222";
    hub.issue_bearer_token(&prof_a_id, tok_a);
    hub.issue_bearer_token(&prof_b_id, tok_b);

    let (st_create, created_json) = hub.console_post(
        "/api/v1/console/xsession/create",
        Some(tok_a),
        &serde_json::json!({
            "sessionId": "sec-test-session-s1",
            "gameTitle": "Minecraft: Xbox 360 Edition",
            "titleIdHex": "584111F7",
            "privacyMode": "public",
            "maxPublicSlots": 4
        }),
    );
    assert_eq!(st_create, 200);
    let sid = created_json["session"]["id"].as_str().unwrap().to_string();
    assert_eq!(sid, "sec-test-session-s1");

    // 1. Conflict hijack via /xsession/create with existing sessionId owned by Profile A -> 403 HOST_ONLY
    let (st_hijack, hijack_json) = hub.console_post(
        "/api/v1/console/xsession/create",
        Some(tok_b),
        &serde_json::json!({
            "sessionId": sid,
            "gameTitle": "Hijacked World",
            "privacyMode": "public"
        }),
    );
    assert_eq!(st_hijack, 403);
    assert_eq!(hijack_json["code"], "HOST_ONLY");

    // 2. Non-host attempts all host-only mutations -> 403 HOST_ONLY
    let host_only_calls = [
        (
            "/api/v1/console/xsession/modify",
            serde_json::json!({ "sessionId": sid, "gameTitle": "Tampered", "privacyMode": "private" }),
        ),
        (
            "/api/v1/console/xsession/start",
            serde_json::json!({ "sessionId": sid }),
        ),
        (
            "/api/v1/console/xsession/end",
            serde_json::json!({ "sessionId": sid, "close": true }),
        ),
        (
            "/api/v1/console/xsession/state",
            serde_json::json!({ "sessionId": sid, "lifecycleState": "closed" }),
        ),
        (
            "/api/v1/console/xsession/heartbeat",
            serde_json::json!({ "sessionId": sid }),
        ),
        (
            "/api/v1/console/xsession/delete",
            serde_json::json!({ "sessionId": sid }),
        ),
        (
            "/api/v1/console/xsession/migrate-host",
            serde_json::json!({
                "sessionId": sid,
                "newHostXuid": xuid_b,
                "newHostGamertag": "JoinerBravo"
            }),
        ),
    ];

    for (route, payload) in &host_only_calls {
        let (st, j) = hub.console_post(route, Some(tok_b), payload);
        assert_eq!(st, 403, "non-host {route} must return 403, got {st} ({j})");
        assert_eq!(j["code"], "HOST_ONLY", "expected HOST_ONLY code on {route}");
    }

    // 3. Profile B joins legitimately (`joining`), then tries `hostConfirmed: true` as non-host -> 403 HOST_ONLY
    let (st_join, join_json) = hub.console_post(
        "/api/v1/console/xsession/join",
        Some(tok_b),
        &serde_json::json!({ "sessionId": sid }),
    );
    assert_eq!(st_join, 200);
    assert_eq!(join_json["joinState"], "joining");

    let (st_fake_confirm, fake_confirm_json) = hub.console_post(
        "/api/v1/console/xsession/transport-confirm",
        Some(tok_b),
        &serde_json::json!({
            "sessionId": sid,
            "xuid": xuid_b,
            "packetsRx": 0,
            "packetsTx": 0,
            "hostConfirmed": true
        }),
    );
    assert_eq!(st_fake_confirm, 403);
    assert_eq!(fake_confirm_json["code"], "HOST_ONLY");

    // Verify Profile A is still host, session is untouched, and Profile B stays `joining` (never `connected`)
    let mp_repo = XboxMultiplayerRepository::new(hub.db.clone());
    let sess = mp_repo.get_xsession(&sid).unwrap().unwrap();
    assert!(sess.host_xuid.eq_ignore_ascii_case(&xuid_a));
    assert_eq!(sess.game_title, "Minecraft: Xbox 360 Edition");
    assert_eq!(sess.lifecycle_state, "joinable");
    let part_b = sess
        .participants
        .iter()
        .find(|p| p.xuid.eq_ignore_ascii_case(&xuid_b))
        .expect("Profile B participant");
    assert_eq!(
        part_b.join_state, "joining",
        "non-host hostConfirmed:true must never promote participant to connected"
    );

    hub.shutdown();
}

// ============================================================================
// 4. Game Invite & Party Invite Sender/Recipient IDOR & Replay Enforcement
// ============================================================================

#[test]
fn game_invite_and_party_invite_sender_recipient_and_replay_enforcement() {
    let hub = IsolatedSecurityHub::start("SecInviteHub", 36914, 30914);
    let (prof_a_id, _xuid_a) = hub.create_profile("InvSenderA", "E030000040010001", true);
    let (prof_b_id, xuid_b) = hub.create_profile("InvTargetB", "E030000040020002", false);
    let (prof_c_id, xuid_c) = hub.create_profile("InvAttackerC", "E030000040030003", false);

    let tok_a = "uch_inv_tok_a";
    let tok_b = "uch_inv_tok_b";
    let tok_c = "uch_inv_tok_c";
    hub.issue_bearer_token(&prof_a_id, tok_a);
    hub.issue_bearer_token(&prof_b_id, tok_b);
    hub.issue_bearer_token(&prof_c_id, tok_c);

    // Profile A creates a private XSession and a Party
    let (st_xs, xs_json) = hub.console_post(
        "/api/v1/console/xsession/create",
        Some(tok_a),
        &serde_json::json!({
            "gameTitle": "Private Coop Match",
            "titleIdHex": "584111F7",
            "privacyMode": "private",
            "allowInvites": true,
            "maxPublicSlots": 4
        }),
    );
    assert_eq!(st_xs, 200);
    let sess_id = xs_json["session"]["id"].as_str().unwrap().to_string();

    let (st_p, party_json) = hub.console_post(
        "/api/v1/console/party/create",
        Some(tok_a),
        &serde_json::json!({ "gameTitle": "Private Party", "joinable": false }),
    );
    assert_eq!(st_p, 200);
    let party_id = party_json["party"]["id"].as_str().unwrap().to_string();

    // Profile A invites Profile B to both the private XSession and the Party
    let (st_gi, gi_json) = hub.console_post(
        "/api/v1/console/invites/send",
        Some(tok_a),
        &serde_json::json!({
            "sessionId": sess_id,
            "recipientXuid": xuid_b,
            "messageText": "Join my private world"
        }),
    );
    assert_eq!(st_gi, 200);
    let game_inv_id = gi_json["invite"]["id"].as_str().unwrap().to_string();

    let (st_pi, pi_json) = hub.console_post(
        "/api/v1/console/party/invite",
        Some(tok_a),
        &serde_json::json!({ "recipientXuid": xuid_b, "message": "Join my party" }),
    );
    assert_eq!(st_pi, 200);
    let out_party_inv_id = pi_json["invite"]["id"].as_str().unwrap().to_string();
    let in_party_inv_id = format!("{out_party_inv_id}:in");

    // 1. Uninvited Profile C attempts accept, decline, cancel on Profile B's game invite -> ALL 403
    for action in ["accept", "decline", "cancel"] {
        let (st_c, j_c) = hub.console_post(
            "/api/v1/console/invites/respond",
            Some(tok_c),
            &serde_json::json!({ "inviteId": game_inv_id, "action": action }),
        );
        assert_eq!(
            st_c, 403,
            "uninvited Profile C {action} on B's game invite must return 403, got {st_c} ({j_c})"
        );
        assert!(
            j_c.get("inviteInfo").is_none() && !j_c.to_string().contains("xnkeyHex"),
            "rejected invite response must never leak xnkeyHex"
        );
    }

    // 2. Uninvited Profile C attempts to accept Profile B's incoming party invite -> 403
    let (st_c_pi, _) = hub.console_post(
        "/api/v1/console/party/invite/respond",
        Some(tok_c),
        &serde_json::json!({ "inviteId": in_party_inv_id, "accept": true }),
    );
    assert_eq!(st_c_pi, 403);

    // Verify Profile C was NOT added to session or party
    let mp_repo = XboxMultiplayerRepository::new(hub.db.clone());
    let sess_now = mp_repo.get_xsession(&sess_id).unwrap().unwrap();
    assert!(!sess_now
        .participants
        .iter()
        .any(|p| p.xuid.eq_ignore_ascii_case(&xuid_c)));
    let phase7_repo = XboxPhase7Repository::new(hub.db.clone());
    let party_now = phase7_repo.get_party_by_id(&party_id).unwrap().unwrap();
    assert!(!party_now
        .members
        .iter()
        .any(|m| m.member_xuid.eq_ignore_ascii_case(&xuid_c)));

    // 3. Non-participant Profile C attempts to send an invite for Profile A's private session -> 403
    let (st_c_send, _) = hub.console_post(
        "/api/v1/console/invites/send",
        Some(tok_c),
        &serde_json::json!({ "sessionId": sess_id, "recipientXuid": xuid_b }),
    );
    assert_eq!(st_c_send, 403);

    // 4. Wrong roles: Recipient B cannot `cancel`; Sender A cannot `accept`
    let (st_b_cancel, _) = hub.console_post(
        "/api/v1/console/invites/respond",
        Some(tok_b),
        &serde_json::json!({ "inviteId": game_inv_id, "action": "cancel" }),
    );
    assert_eq!(st_b_cancel, 403);
    let (st_a_accept, _) = hub.console_post(
        "/api/v1/console/invites/respond",
        Some(tok_a),
        &serde_json::json!({ "inviteId": game_inv_id, "action": "accept" }),
    );
    assert_eq!(st_a_accept, 403);

    // 5. Sender A cancels invite -> 200; Recipient B replays accept -> 409 INVITE_NOT_PENDING
    let (st_cancel_ok, _) = hub.console_post(
        "/api/v1/console/invites/respond",
        Some(tok_a),
        &serde_json::json!({ "inviteId": game_inv_id, "action": "cancel" }),
    );
    assert_eq!(st_cancel_ok, 200);

    let (st_replay, replay_json) = hub.console_post(
        "/api/v1/console/invites/respond",
        Some(tok_b),
        &serde_json::json!({ "inviteId": game_inv_id, "action": "accept" }),
    );
    assert_eq!(st_replay, 409);
    assert_eq!(replay_json["code"], "INVITE_NOT_PENDING");

    // Profile B must NOT be added to private session after accepting a cancelled invite
    let sess_final = mp_repo.get_xsession(&sess_id).unwrap().unwrap();
    assert!(!sess_final
        .participants
        .iter()
        .any(|p| p.xuid.eq_ignore_ascii_case(&xuid_b)));

    hub.shutdown();
}

// ============================================================================
// 5. Party Non-Leader Actions, Heartbeat Prune Abuse, Non-Joinable & Atomicity
// ============================================================================

#[test]
fn party_non_leader_kick_disband_transfer_non_joinable_and_heartbeat_prune_abuse_rejected() {
    let hub = IsolatedSecurityHub::start("SecPartyHub", 36915, 30915);
    let (prof_a_id, xuid_a) = hub.create_profile("PartyLeaderA", "E030000050010001", true);
    let (prof_b_id, xuid_b) = hub.create_profile("PartyMemberB", "E030000050020002", false);
    let (prof_c_id, xuid_c) = hub.create_profile("PartyOutsiderC", "E030000050030003", false);

    let tok_a = "uch_party_tok_a";
    let tok_b = "uch_party_tok_b";
    let tok_c = "uch_party_tok_c";
    hub.issue_bearer_token(&prof_a_id, tok_a);
    hub.issue_bearer_token(&prof_b_id, tok_b);
    hub.issue_bearer_token(&prof_c_id, tok_c);

    // Profile A creates party and Profile B joins
    let (st_create, p_json) = hub.console_post(
        "/api/v1/console/party/create",
        Some(tok_a),
        &serde_json::json!({ "gameTitle": "Halo Party", "joinable": true }),
    );
    assert_eq!(st_create, 200);
    let party_id = p_json["party"]["id"].as_str().unwrap().to_string();

    let (st_join, _) = hub.console_post(
        "/api/v1/console/party/join",
        Some(tok_b),
        &serde_json::json!({ "partyId": party_id }),
    );
    assert_eq!(st_join, 200);

    // 1. Non-leader Profile B calls disband, kick, transfer-leader -> ALL 403
    let (st_disband, _) = hub.console_post(
        "/api/v1/console/party/disband",
        Some(tok_b),
        &serde_json::json!({ "partyId": party_id }),
    );
    assert_eq!(st_disband, 403);

    let (st_kick, _) = hub.console_post(
        "/api/v1/console/party/kick",
        Some(tok_b),
        &serde_json::json!({ "partyId": party_id, "targetXuid": xuid_a }),
    );
    assert_eq!(st_kick, 403);

    let (st_transfer, _) = hub.console_post(
        "/api/v1/console/party/transfer-leader",
        Some(tok_b),
        &serde_json::json!({ "partyId": party_id, "newLeaderXuid": xuid_b }),
    );
    assert_eq!(st_transfer, 403);

    // 2. Heartbeat prune abuse: backdate Leader A heartbeat by 5s, Profile B sends 1s overrides -> ignored!
    let five_secs_ago = (Utc::now() - ChronoDuration::seconds(5))
        .format("%Y-%m-%dT%H:%M:%SZ")
        .to_string();
    hub.db
        .with_connection(|conn| {
            conn.execute(
                "UPDATE xbox_live_party_members
                 SET last_heartbeat_at = ?1
                 WHERE party_id = ?2 AND upper(member_xuid) = upper(?3)",
                rusqlite::params![five_secs_ago, party_id, xuid_a],
            )
            .unwrap();
            Ok(())
        })
        .unwrap();

    let (st_hb, hb_json) = hub.console_post(
        "/api/v1/console/party/heartbeat",
        Some(tok_b),
        &serde_json::json!({
            "partyId": party_id,
            "disconnectTimeoutSecs": 1,
            "pruneTimeoutSecs": 1
        }),
    );
    assert_eq!(st_hb, 200);
    assert_eq!(hb_json["markedDisconnected"], 0);
    assert_eq!(hb_json["prunedMembers"], 0);

    let phase7_repo = XboxPhase7Repository::new(hub.db.clone());
    let party_after_hb = phase7_repo.get_party_by_id(&party_id).unwrap().unwrap();
    assert!(party_after_hb.leader_xuid.eq_ignore_ascii_case(&xuid_a));
    assert_eq!(party_after_hb.members.len(), 2);

    // 3. Mark party non-joinable (`joinable = 0`); uninvited Profile C calls /party/join -> 403
    hub.db
        .with_connection(|conn| {
            conn.execute(
                "UPDATE xbox_live_parties SET joinable = 0 WHERE id = ?1",
                [&party_id],
            )
            .unwrap();
            Ok(())
        })
        .unwrap();

    let (st_c_join, _) = hub.console_post(
        "/api/v1/console/party/join",
        Some(tok_c),
        &serde_json::json!({ "partyId": party_id }),
    );
    assert_eq!(st_c_join, 403);
    let party_after_c = phase7_repo.get_party_by_id(&party_id).unwrap().unwrap();
    assert!(!party_after_c
        .members
        .iter()
        .any(|m| m.member_xuid.eq_ignore_ascii_case(&xuid_c)));

    // 4. Atomic rollback in `upsert_synced_party` when one member has an invalid XUID
    let mut bad_party = party_after_c.clone();
    bad_party.updated_at = (Utc::now() + ChronoDuration::seconds(30))
        .format("%Y-%m-%dT%H:%M:%SZ")
        .to_string();
    bad_party.members.push(UniversalPartyMemberRecord {
        party_id: party_id.clone(),
        member_xuid: "INVALID_NOT_HEX_XUID".to_string(),
        online_xuid: "INVALID".to_string(),
        member_gamertag: "CorruptMember".to_string(),
        installation_id: "remote-bad".to_string(),
        role: "member".to_string(),
        presence_state: "online".to_string(),
        presence_activity_text: String::new(),
        current_title_id_hex: None,
        connection_state: "connected".to_string(),
        is_muted: false,
        joined_at: bad_party.updated_at.clone(),
        last_heartbeat_at: bad_party.updated_at.clone(),
    });
    assert!(
        phase7_repo.upsert_synced_party(&bad_party).is_err(),
        "upsert_synced_party with invalid member XUID must fail"
    );
    let party_preserved = phase7_repo.get_party_by_id(&party_id).unwrap().unwrap();
    assert_eq!(
        party_preserved.members.len(),
        2,
        "atomic rollback must preserve existing party members untouched"
    );

    hub.shutdown();
}

// ============================================================================
// 6. LAN PIN Brute-Force Lockout, Auto-Rotation & Paired-Peer Protection
// ============================================================================

#[test]
fn lan_pin_brute_force_rate_limit_lockout_and_paired_peer_protection() {
    let hub_a = IsolatedSecurityHub::start("SecPinHubA", 36961, 30961);
    let hub_b = IsolatedSecurityHub::start("SecPinHubB", 36962, 30962);
    let hub_c = IsolatedSecurityHub::start("SecPinHubC", 36963, 30963);

    hub_a.create_profile("PinUserA", "E030000060010001", true);
    hub_b.create_profile("PinUserB", "E030000060020002", true);
    hub_c.create_profile("PinUserC", "E030000060030003", true);

    // 1. Pair Hub A <-> Hub B legitimately first (before rate-limiting 127.0.0.1 on Hub C)
    let id_a = hub_a.lan.get_overview(None).unwrap().identity;
    let id_b_before = hub_b.lan.get_overview(None).unwrap().identity;
    let paired = hub_a
        .lan
        .pair_with_peer(
            None,
            Some("127.0.0.1"),
            Some(hub_b.lan.lan_http_port()),
            &id_b_before.pairing_code,
        )
        .expect("pair Hub A <-> Hub B");
    assert_eq!(paired.trust_status, LanTrustStatus::Paired);

    let lan_repo_b = XboxLanRepository::new(hub_b.db.clone());
    let peer_a_on_b_orig = lan_repo_b
        .get_peer(&id_a.installation_id)
        .unwrap()
        .expect("Hub A paired on Hub B");
    assert_eq!(peer_a_on_b_orig.trust_status, LanTrustStatus::Paired);

    // 2. Wrong-PIN /pair/request using Hub A's installation_id & attacker endpoint -> 403,
    //    Hub A remains Paired with unchanged last_ip & lan_http_port!
    let wrong_pin_payload = serde_json::json!({
        "installationId": id_a.installation_id,
        "displayName": "AttackerSpoof",
        "identityFingerprint": "f".repeat(64),
        "lanHttpPort": 44444,
        "systemLinkPort": 3074,
        "publicHubEndpoint": "10.99.99.99:44444",
        "pairingCode": "000000",
        "nonceA": "nonce-attacker-0000000000000001",
        "sessionTokenForResponder": "uch_lan_fake_token_1234567890abcdef"
    });
    let (st_wrong, _, _) = http_call(
        "127.0.0.1",
        hub_b.lan.lan_http_port(),
        "POST",
        "/api/v1/lan/pair/request",
        &[],
        Some(&wrong_pin_payload.to_string()),
    );
    assert_eq!(st_wrong, 403);

    let peer_a_after_wrong = lan_repo_b
        .get_peer(&id_a.installation_id)
        .unwrap()
        .unwrap();
    assert_eq!(peer_a_after_wrong.trust_status, LanTrustStatus::Paired);
    assert_eq!(peer_a_after_wrong.last_ip, peer_a_on_b_orig.last_ip);
    assert_eq!(
        peer_a_after_wrong.lan_http_port,
        peer_a_on_b_orig.lan_http_port
    );
    assert_eq!(
        peer_a_after_wrong.identity_fingerprint,
        peer_a_on_b_orig.identity_fingerprint
    );

    // 3. Spoofed UDP DiscoveryBeacon (`announce` with attacker port/fp AND `goodbye`)
    //    must NOT alter paired Hub A's last_ip, lan_http_port, identity_fingerprint, or is_online!
    let udp_sock = UdpSocket::bind("127.0.0.1:0").expect("bind attacker udp");
    let disc_target: SocketAddr = format!("127.0.0.1:{}", hub_b.lan.discovery_port())
        .parse()
        .unwrap();
    let spoof_announce = serde_json::json!({
        "magic": "UCH-LAN-V1",
        "protocolVersion": 1,
        "kind": "announce",
        "installationId": id_a.installation_id,
        "displayName": "HijackedHub",
        "identityFingerprint": "e".repeat(64),
        "lanHttpPort": 49999,
        "systemLinkPort": 3074,
        "activeProfileXuid": "E030000060010001",
        "activeGamertag": "PinUserA",
        "activeGamerscore": 100,
        "presenceState": "online",
        "currentTitleIdHex": null,
        "currentGameTitle": "",
        "timestampUnix": Utc::now().timestamp()
    });
    let _ = udp_sock.send_to(spoof_announce.to_string().as_bytes(), disc_target);

    let spoof_goodbye = serde_json::json!({
        "magic": "UCH-LAN-V1",
        "protocolVersion": 1,
        "kind": "goodbye",
        "installationId": id_a.installation_id,
        "displayName": "HijackedHub",
        "identityFingerprint": id_a.identity_fingerprint,
        "lanHttpPort": 49999,
        "systemLinkPort": 3074,
        "activeProfileXuid": "E030000060010001",
        "activeGamertag": "PinUserA",
        "activeGamerscore": 100,
        "presenceState": "offline",
        "currentTitleIdHex": null,
        "currentGameTitle": "",
        "timestampUnix": Utc::now().timestamp()
    });
    let _ = udp_sock.send_to(spoof_goodbye.to_string().as_bytes(), disc_target);
    std::thread::sleep(Duration::from_millis(200));

    let peer_a_after_udp = lan_repo_b
        .get_peer(&id_a.installation_id)
        .unwrap()
        .unwrap();
    assert_eq!(peer_a_after_udp.trust_status, LanTrustStatus::Paired);
    assert_eq!(peer_a_after_udp.last_ip, peer_a_on_b_orig.last_ip);
    assert_eq!(peer_a_after_udp.lan_http_port, peer_a_on_b_orig.lan_http_port);
    assert_eq!(
        peer_a_after_udp.identity_fingerprint,
        peer_a_on_b_orig.identity_fingerprint
    );
    assert!(
        peer_a_after_udp.is_online,
        "unauthenticated UDP goodbye must not knock a paired peer offline"
    );

    // 4. Send 6 rapid wrong-PIN /pair/request attempts to Hub C -> 5x 403, 6th returns 429 + Retry-After + PIN rotated
    let pin_c_initial = hub_c.lan.get_overview(None).unwrap().identity.pairing_code;
    for attempt in 1..=6u32 {
        let bad_pin = if pin_c_initial == format!("{attempt:06}") {
            format!("{:06}", attempt + 10)
        } else {
            format!("{attempt:06}")
        };
        let payload = serde_json::json!({
            "installationId": format!("bruteforce-inst-{attempt}"),
            "displayName": "BruteForcer",
            "identityFingerprint": "a".repeat(64),
            "lanHttpPort": 36091,
            "systemLinkPort": 3074,
            "pairingCode": bad_pin,
            "nonceA": format!("bruteforce-nonce-{attempt:016}"),
            "sessionTokenForResponder": "uch_lan_bruteforce_token_1234567890"
        });
        let (st, head, body) = http_call(
            "127.0.0.1",
            hub_c.lan.lan_http_port(),
            "POST",
            "/api/v1/lan/pair/request",
            &[],
            Some(&payload.to_string()),
        );
        if attempt <= 5 {
            assert_eq!(st, 403, "attempt {attempt} must return 403");
        } else {
            assert_eq!(st, 429, "6th rapid wrong PIN must trigger 429 lockout");
            assert!(
                head.to_ascii_lowercase().contains("retry-after:"),
                "429 response must include Retry-After header"
            );
            let j: serde_json::Value = serde_json::from_str(&body).unwrap();
            assert_eq!(j["code"], "PAIR_RATE_LIMITED");
            assert!(j["retryAfterSeconds"].as_u64().unwrap_or(0) >= 1);
        }
    }
    let pin_c_after = hub_c.lan.get_overview(None).unwrap().identity.pairing_code;
    assert_ne!(
        pin_c_after, pin_c_initial,
        "6-digit PIN must auto-rotate after 5 failed brute-force attempts"
    );

    hub_a.shutdown();
    hub_b.shutdown();
    hub_c.shutdown();
}

// ============================================================================
// 7. LAN HMAC Replay, Expiry Fail-Closed, Revocation, Cross-Peer Isolation, SSRF & Debug Redaction
// ============================================================================

#[test]
fn lan_hmac_replay_expiry_revocation_cross_peer_isolation_and_ssrf_rejected() {
    let hub_a = IsolatedSecurityHub::start("SecHmacHubA", 36971, 30971);
    let hub_b = IsolatedSecurityHub::start("SecHmacHubB", 36972, 30972);
    let hub_c = IsolatedSecurityHub::start("SecHmacHubC", 36973, 30973);

    let (prof_a_id, xuid_a) = hub_a.create_profile("HmacHostA", "E030000070010001", true);
    let (prof_b_id, xuid_b) = hub_b.create_profile("HmacPeerB", "E030000070020002", true);
    let (prof_c_id, xuid_c) = hub_c.create_profile("HmacPeerC", "E030000070030003", true);

    let tok_a = "uch_hmac_tok_a";
    let tok_c = "uch_hmac_tok_c";
    hub_a.issue_bearer_token(&prof_a_id, tok_a);
    hub_c.issue_bearer_token(&prof_c_id, tok_c);
    let _ = prof_b_id;

    // Pair Hub B -> Hub A and Hub C -> Hub A (refreshing Hub A's auto-rotated PIN before each pair!)
    let pin_a_1 = hub_a.lan.get_overview(None).unwrap().identity.pairing_code;
    hub_b
        .lan
        .pair_with_peer(None, Some("127.0.0.1"), Some(hub_a.lan.lan_http_port()), &pin_a_1)
        .expect("pair B -> A");
    let pin_a_2 = hub_a.lan.get_overview(None).unwrap().identity.pairing_code;
    hub_c
        .lan
        .pair_with_peer(None, Some("127.0.0.1"), Some(hub_a.lan.lan_http_port()), &pin_a_2)
        .expect("pair C -> A");

    let id_a = hub_a.lan.get_overview(None).unwrap().identity.installation_id;
    let id_b = hub_b.lan.get_overview(None).unwrap().identity.installation_id;
    let id_c = hub_c.lan.get_overview(None).unwrap().identity.installation_id;

    let lan_repo_b = XboxLanRepository::new(hub_b.db.clone());
    let auth_a_on_b = lan_repo_b.get_peer_auth(&id_a).unwrap().unwrap();
    let secret_b = auth_a_on_b.shared_secret_hex.as_deref().unwrap();
    let token_b = auth_a_on_b.outbound_session_token.as_deref().unwrap();

    let lan_repo_c = XboxLanRepository::new(hub_c.db.clone());
    let auth_a_on_c = lan_repo_c.get_peer_auth(&id_a).unwrap().unwrap();
    let secret_c = auth_a_on_c.shared_secret_hex.as_deref().unwrap();
    let token_c = auth_a_on_c.outbound_session_token.as_deref().unwrap();

    // Verify Debug output of LanPeerAuthMaterial NEVER exposes secrets
    let dbg_str = format!("{auth_a_on_b:?}");
    assert!(!dbg_str.contains(secret_b), "Debug must redact shared_secret_hex");
    assert!(
        !dbg_str.contains(token_b),
        "Debug must redact outbound_session_token"
    );
    assert!(dbg_str.contains("[REDACTED]"));

    let port_a = hub_a.lan.lan_http_port();
    let now_ts = Utc::now().timestamp();

    // 1. Valid signed request succeeds -> 200; exact nonce replay -> 409 Conflict
    let (st_ok, _) = send_signed_lan_raw(
        port_a,
        &id_b,
        secret_b,
        token_b,
        "GET",
        "/api/v1/lan/sync/state",
        "/api/v1/lan/sync/state",
        now_ts,
        "replay-nonce-0001",
        "",
        "",
    );
    assert_eq!(st_ok, 200);
    let (st_replay, _) = send_signed_lan_raw(
        port_a,
        &id_b,
        secret_b,
        token_b,
        "GET",
        "/api/v1/lan/sync/state",
        "/api/v1/lan/sync/state",
        now_ts,
        "replay-nonce-0001",
        "",
        "",
    );
    assert_eq!(st_replay, 409);

    // 2. Skewed timestamp outside +-120s -> 401
    let (st_skew, _) = send_signed_lan_raw(
        port_a,
        &id_b,
        secret_b,
        token_b,
        "GET",
        "/api/v1/lan/sync/state",
        "/api/v1/lan/sync/state",
        now_ts - 600,
        "skew-nonce-0002",
        "",
        "",
    );
    assert_eq!(st_skew, 401);

    // 3. Tampered body -> 401; tampered ?query string -> 401
    let (st_tamper_body, _) = send_signed_lan_raw(
        port_a,
        &id_b,
        secret_b,
        token_b,
        "POST",
        "/api/v1/lan/sync/presence",
        "/api/v1/lan/sync/presence",
        now_ts,
        "body-tamper-0003",
        r#"{"presenceState":"online"}"#,
        r#"{"presenceState":"playing"}"#,
    );
    assert_eq!(st_tamper_body, 401);

    let (st_tamper_query, _) = send_signed_lan_raw(
        port_a,
        &id_b,
        secret_b,
        token_b,
        "GET",
        "/api/v1/lan/sync/state",
        "/api/v1/lan/sync/state?tampered=1",
        now_ts,
        "query-tamper-0004",
        "",
        "",
    );
    assert_eq!(
        st_tamper_query, 401,
        "query string tampering must fail HMAC verification"
    );

    // 4. Token expiry fail-closed: expired, NULL, and malformed -> ALL 401
    let lan_repo_a = XboxLanRepository::new(hub_a.db.clone());
    let orig_exp = lan_repo_a
        .get_peer(&id_b)
        .unwrap()
        .unwrap()
        .session_token_expires_at
        .unwrap();
    for (idx, bad_exp) in [
        Some("2020-01-01T00:00:00Z"),
        None,
        Some("9999-99-99T99:99:99Z"),
    ]
    .iter()
    .enumerate()
    {
        hub_a
            .db
            .with_connection(|conn| {
                conn.execute(
                    "UPDATE xbox_lan_peers SET session_token_expires_at = ?1 WHERE installation_id = ?2",
                    rusqlite::params![bad_exp, id_b],
                )
                .unwrap();
                Ok(())
            })
            .unwrap();
        let (st_exp, _) = send_signed_lan_raw(
            port_a,
            &id_b,
            secret_b,
            token_b,
            "GET",
            "/api/v1/lan/sync/state",
            "/api/v1/lan/sync/state",
            now_ts,
            &format!("exp-nonce-{idx:04}"),
            "",
            "",
        );
        assert_eq!(st_exp, 401, "bad session_token_expires_at={bad_exp:?} must fail closed with 401");
    }
    // Restore valid expiry for cross-peer isolation checks
    hub_a
        .db
        .with_connection(|conn| {
            conn.execute(
                "UPDATE xbox_lan_peers SET session_token_expires_at = ?1 WHERE installation_id = ?2",
                rusqlite::params![orig_exp, id_b],
            )
            .unwrap();
            Ok(())
        })
        .unwrap();

    // 5. Cross-peer isolation: Hub A creates Party A, XSession A, LAN Session A; Peer C syncs Party C & XSession C to Hub A
    let (_, party_a_json) = hub_a.console_post(
        "/api/v1/console/party/create",
        Some(tok_a),
        &serde_json::json!({ "gameTitle": "HubA Party" }),
    );
    let party_a_id = party_a_json["party"]["id"].as_str().unwrap().to_string();

    let (_, sess_a_json) = hub_a.console_post(
        "/api/v1/console/xsession/create",
        Some(tok_a),
        &serde_json::json!({ "gameTitle": "HubA XSession", "privacyMode": "friends_only" }),
    );
    let sess_a_id = sess_a_json["session"]["id"].as_str().unwrap().to_string();

    let lan_sess_a = hub_a
        .lan
        .create_lan_session(
            Some(&prof_a_id),
            Some("584111F7"),
            "HubA System Link",
            "system_link_lan",
            4,
            "1122334455667788",
            "00112233445566778899AABBCCDDEEFF",
            "",
        )
        .expect("create LAN session on Hub A");

    // Peer C creates & syncs its own Party C and XSession C onto Hub A
    let (_, party_c_json) = hub_c.console_post(
        "/api/v1/console/party/create",
        Some(tok_c),
        &serde_json::json!({ "gameTitle": "PeerC Party" }),
    );
    let party_c_val = party_c_json["party"].clone();
    let party_c_id = party_c_val["id"].as_str().unwrap().to_string();
    let party_c_body = party_c_val.to_string();
    let (st_sync_pc, _) = send_signed_lan_raw(
        port_a,
        &id_c,
        secret_c,
        token_c,
        "POST",
        "/api/v1/lan/sync/party",
        "/api/v1/lan/sync/party",
        now_ts,
        "c-sync-party-001",
        &party_c_body,
        &party_c_body,
    );
    assert_eq!(st_sync_pc, 200);

    let (_, sess_c_json) = hub_c.console_post(
        "/api/v1/console/xsession/create",
        Some(tok_c),
        &serde_json::json!({ "gameTitle": "PeerC XSession", "privacyMode": "public" }),
    );
    let sess_c_val = sess_c_json["session"].clone();
    let sess_c_id = sess_c_val["id"].as_str().unwrap().to_string();
    let sess_c_body = sess_c_val.to_string();
    let (st_sync_sc, _) = send_signed_lan_raw(
        port_a,
        &id_c,
        secret_c,
        token_c,
        "POST",
        "/api/v1/lan/sync/xsession",
        "/api/v1/lan/sync/xsession",
        now_ts,
        "c-sync-xs-002",
        &sess_c_body,
        &sess_c_body,
    );
    assert_eq!(st_sync_sc, 200);

    // Peer B tries to disband Hub A's party AND Peer C's party -> BOTH 403
    for (idx, target_pid) in [&party_a_id, &party_c_id].iter().enumerate() {
        let body = serde_json::json!({
            "partyId": target_pid,
            "leaderXuid": xuid_b,
            "leaderGamertag": "HmacPeerB"
        })
        .to_string();
        let (st, _) = send_signed_lan_raw(
            port_a,
            &id_b,
            secret_b,
            token_b,
            "POST",
            "/api/v1/lan/sync/party-disband",
            "/api/v1/lan/sync/party-disband",
            now_ts,
            &format!("b-disband-{idx}"),
            &body,
            &body,
        );
        assert_eq!(st, 403, "Peer B must not disband another Hub's party");
    }

    // Peer B tries to close/tamper Hub A's XSession AND Peer C's XSession -> BOTH 403
    let mut tampered_a = sess_a_json["session"].clone();
    tampered_a["status"] = serde_json::json!("closed");
    tampered_a["lifecycleState"] = serde_json::json!("closed");
    tampered_a["updatedAt"] = serde_json::json!("2099-01-01T00:00:00Z");
    let ta_body = tampered_a.to_string();
    let (st_xs_a, _) = send_signed_lan_raw(
        port_a,
        &id_b,
        secret_b,
        token_b,
        "POST",
        "/api/v1/lan/sync/xsession",
        "/api/v1/lan/sync/xsession",
        now_ts,
        "b-hijack-xsa",
        &ta_body,
        &ta_body,
    );
    assert_eq!(st_xs_a, 403);

    let mut tampered_c = sess_c_val;
    tampered_c["gameTitle"] = serde_json::json!("PwnedByB");
    tampered_c["updatedAt"] = serde_json::json!("2099-01-01T00:00:00Z");
    let tc_body = tampered_c.to_string();
    let (st_xs_c, _) = send_signed_lan_raw(
        port_a,
        &id_b,
        secret_b,
        token_b,
        "POST",
        "/api/v1/lan/sync/xsession",
        "/api/v1/lan/sync/xsession",
        now_ts,
        "b-hijack-xsc",
        &tc_body,
        &tc_body,
    );
    assert_eq!(st_xs_c, 403);

    // Peer B tries to evict Host A via /lan/sync/session-leave -> 403
    let leave_host_body = serde_json::json!({
        "sessionId": lan_sess_a.id,
        "xuid": xuid_a
    })
    .to_string();
    let (st_leave_host, _) = send_signed_lan_raw(
        port_a,
        &id_b,
        secret_b,
        token_b,
        "POST",
        "/api/v1/lan/sync/session-leave",
        "/api/v1/lan/sync/session-leave",
        now_ts,
        "b-evict-host",
        &leave_host_body,
        &leave_host_body,
    );
    assert_eq!(st_leave_host, 403);

    // Verify ZERO mutation across Hub A's and Peer C's records on Hub A
    let phase7_a = XboxPhase7Repository::new(hub_a.db.clone());
    assert_eq!(phase7_a.get_party_by_id(&party_a_id).unwrap().unwrap().status, "open");
    assert_eq!(phase7_a.get_party_by_id(&party_c_id).unwrap().unwrap().status, "open");
    let mp_a = XboxMultiplayerRepository::new(hub_a.db.clone());
    assert_eq!(mp_a.get_xsession(&sess_a_id).unwrap().unwrap().lifecycle_state, "joinable");
    assert_eq!(mp_a.get_xsession(&sess_c_id).unwrap().unwrap().game_title, "PeerC XSession");
    assert_eq!(
        lan_repo_a.get_lan_session(&lan_sess_a.id).unwrap().unwrap().status,
        "open"
    );

    // 6. Revoke Peer B -> 403 Forbidden on subsequent signed calls
    hub_a.lan.revoke_peer(&id_b).expect("revoke Peer B");
    let (st_revoked, _) = send_signed_lan_raw(
        port_a,
        &id_b,
        secret_b,
        token_b,
        "GET",
        "/api/v1/lan/sync/state",
        "/api/v1/lan/sync/state",
        now_ts,
        "b-after-revoke",
        "",
        "",
    );
    assert_eq!(st_revoked, 403);

    // 7. Outbound peer SSRF protection in pair_with_peer
    assert!(matches!(
        hub_a.lan.pair_with_peer(None, Some("8.8.8.8"), Some(36091), "123456"),
        Err(DomainError::Validation(_))
    ));
    assert!(matches!(
        hub_a.lan.pair_with_peer(None, Some("169.254.169.254"), Some(80), "123456"),
        Err(DomainError::Validation(_))
    ));
    assert!(matches!(
        hub_a.lan.pair_with_peer(
            None,
            Some("127.0.0.1"),
            Some(hub_a.console_http.port()),
            "123456"
        ),
        Err(DomainError::Validation(_))
    ));
    let _ = xuid_c;

    hub_a.shutdown();
    hub_b.shutdown();
    hub_c.shutdown();
}

// ============================================================================
// 8. HTTP Framing Enforcement (413/400/501) & Path Confinement (Avatar STFS/GPD)
// ============================================================================

#[test]
fn http_framing_oversized_payload_and_path_confinement_rejected() {
    let hub = IsolatedSecurityHub::start("SecFrameHub", 36918, 30918);
    let (prof_id, _xuid) = hub.create_profile("FrameTester", "E030000080010001", true);
    let tok = "uch_frame_tok_0001";
    hub.issue_bearer_token(&prof_id, tok);

    // Register isolated xenia_root in emulators table so resolve_xenia_root points inside TempDir
    let xenia_root = hub.dir.path().join("xenia_root");
    std::fs::create_dir_all(&xenia_root).expect("create xenia_root");
    let fake_xenia_exe = xenia_root.join("xenia_canary.exe");
    std::fs::write(&fake_xenia_exe, b"MZ").expect("write dummy exe");
    hub.db
        .with_connection(|conn| {
            let updated = conn
                .execute(
                    "UPDATE emulators SET executable_path = ?1 WHERE slug = 'xenia-canary'",
                    [fake_xenia_exe.to_string_lossy().as_ref()],
                )
                .unwrap();
            assert_eq!(updated, 1, "seeded xenia-canary emulator row must exist");
            Ok(())
        })
        .unwrap();

    let console_port = hub.console_http.port();
    let lan_port = hub.lan.lan_http_port();

    // 1. Oversized Content-Length -> 413 Payload Too Large on BOTH servers
    let (st_c_413, _) = raw_http_call(
        "127.0.0.1",
        console_port,
        b"POST /api/v1/console/profile/settings HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 3000000\r\nConnection: close\r\n\r\n",
    );
    assert_eq!(st_c_413, 413);

    let (st_l_413, _) = raw_http_call(
        "127.0.0.1",
        lan_port,
        b"POST /api/v1/lan/pair/request HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 400000\r\nConnection: close\r\n\r\n",
    );
    assert_eq!(st_l_413, 413);

    // 2. Non-numeric Content-Length -> 400 Bad Request on BOTH servers
    let (st_c_badcl, _) = raw_http_call(
        "127.0.0.1",
        console_port,
        b"POST /api/v1/console/profile/settings HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: abc\r\nConnection: close\r\n\r\n",
    );
    assert_eq!(st_c_badcl, 400);

    let (st_l_badcl, _) = raw_http_call(
        "127.0.0.1",
        lan_port,
        b"POST /api/v1/lan/pair/request HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: abc\r\nConnection: close\r\n\r\n",
    );
    assert_eq!(st_l_badcl, 400);

    // 3. Duplicate Content-Length -> 400 Bad Request on BOTH servers
    let (st_c_dupcl, _) = raw_http_call(
        "127.0.0.1",
        console_port,
        b"POST /api/v1/console/profile/settings HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 2\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
    );
    assert_eq!(st_c_dupcl, 400);

    let (st_l_dupcl, _) = raw_http_call(
        "127.0.0.1",
        lan_port,
        b"POST /api/v1/lan/pair/request HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 2\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
    );
    assert_eq!(st_l_dupcl, 400);

    // 4. Transfer-Encoding -> 501 Not Implemented on BOTH servers
    let (st_c_te, _) = raw_http_call(
        "127.0.0.1",
        console_port,
        b"POST /api/v1/console/profile/settings HTTP/1.1\r\nHost: 127.0.0.1\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n0\r\n\r\n",
    );
    assert_eq!(st_c_te, 501);

    let (st_l_te, _) = raw_http_call(
        "127.0.0.1",
        lan_port,
        b"POST /api/v1/lan/pair/request HTTP/1.1\r\nHost: 127.0.0.1\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n0\r\n\r\n",
    );
    assert_eq!(st_l_te, 501);

    // 5. Path confinement on /avatar/import-stfs and /avatar/sync-gpd (traversal & UNC rejected)
    for bad_path in ["../../Windows/win.ini", r"\\127.0.0.1\c$\test"] {
        let (st_stfs, _) = hub.console_post(
            "/api/v1/console/avatar/import-stfs",
            Some(tok),
            &serde_json::json!({ "sourcePath": bad_path }),
        );
        assert!(
            st_stfs == 400 || st_stfs == 403,
            "import-stfs must reject '{bad_path}' with 400/403, got {st_stfs}"
        );

        let (st_gpd, _) = hub.console_post(
            "/api/v1/console/avatar/sync-gpd",
            Some(tok),
            &serde_json::json!({ "gpdPath": bad_path }),
        );
        assert!(
            st_gpd == 400 || st_gpd == 403,
            "sync-gpd must reject gpdPath '{bad_path}' with 400/403, got {st_gpd}"
        );

        let (st_root, _) = hub.console_post(
            "/api/v1/console/avatar/sync-gpd",
            Some(tok),
            &serde_json::json!({ "xeniaRoot": bad_path }),
        );
        assert!(
            st_root == 400 || st_root == 403,
            "sync-gpd must reject xeniaRoot '{bad_path}' with 400/403, got {st_root}"
        );
    }

    hub.shutdown();
}

// ============================================================================
// 9. UDP Relay Spoofing, Unregistered Forward, Reflection, Oversized & Room Flood
// ============================================================================

#[test]
fn udp_relay_rejects_spoofing_unregistered_forward_reflection_and_room_flood() {
    let relay = UniversalLiveUdpRelay::start_with_config(RelayConfig {
        preferred_port: Some(0),
        auth_secret: None,
        max_rooms: MAX_ROOMS,
        max_peers_per_room: MAX_PEERS_PER_ROOM,
        max_packets_per_sec_per_ip: 2000,
        max_control_packets_per_sec_per_ip: 500,
    })
    .expect("start UDP relay");
    let relay_addr: SocketAddr = format!("127.0.0.1:{}", relay.port()).parse().unwrap();

    let host_sock = UdpSocket::bind("127.0.0.1:0").expect("bind host");
    host_sock
        .set_read_timeout(Some(Duration::from_millis(150)))
        .unwrap();
    let client_sock = UdpSocket::bind("127.0.0.1:0").expect("bind client");
    client_sock
        .set_read_timeout(Some(Duration::from_millis(150)))
        .unwrap();
    let attacker_sock = UdpSocket::bind("127.0.0.1:0").expect("bind attacker");
    attacker_sock
        .set_read_timeout(Some(Duration::from_millis(150)))
        .unwrap();

    let r1 = hex16_to_bytes8("584111F70000CAFE").unwrap();
    let unknown_room = hex16_to_bytes8("584111F7DEADC0DE").unwrap();
    let host_xuid = hex16_to_bytes8("E030000090010001").unwrap();
    let client_xuid = hex16_to_bytes8("E030000090020002").unwrap();
    let unreg_xuid = hex16_to_bytes8("E030000090099999").unwrap();
    let mut buf = [0u8; 4096];

    // Register Host & Client into R1
    host_sock
        .send_to(
            &encode_relay_frame(RelayOpcode::Register, r1, host_xuid, 3074, &[]),
            relay_addr,
        )
        .unwrap();
    let (n, _) = host_sock.recv_from(&mut buf).unwrap();
    assert_eq!(decode_relay_frame(&buf[..n]).unwrap().opcode, RelayOpcode::Pong);

    client_sock
        .send_to(
            &encode_relay_frame(RelayOpcode::Register, r1, client_xuid, 3074, &[]),
            relay_addr,
        )
        .unwrap();
    let (n, _) = client_sock.recv_from(&mut buf).unwrap();
    assert_eq!(decode_relay_frame(&buf[..n]).unwrap().opcode, RelayOpcode::Pong);

    // 1. Unregistered sender Forward -> dropped
    attacker_sock
        .send_to(
            &encode_relay_frame(RelayOpcode::Forward, r1, unreg_xuid, 3074, b"UNREG_PKT"),
            relay_addr,
        )
        .unwrap();
    assert!(host_sock.recv_from(&mut buf).is_err());
    assert!(client_sock.recv_from(&mut buf).is_err());

    // 2. Spoofed Register, Ping, Forward pretending to be host_xuid from attacker_sock -> dropped, Host NOT hijacked
    for op in [RelayOpcode::Register, RelayOpcode::Ping, RelayOpcode::Forward] {
        attacker_sock
            .send_to(
                &encode_relay_frame(op, r1, host_xuid, 3074, b"SPOOF"),
                relay_addr,
            )
            .unwrap();
    }
    assert!(attacker_sock.recv_from(&mut buf).is_err());
    assert!(client_sock.recv_from(&mut buf).is_err());

    // Confirm real Client -> Host Forward still arrives at real host_sock (not attacker_sock)
    client_sock
        .send_to(
            &encode_relay_frame(RelayOpcode::Forward, r1, client_xuid, 3074, b"TO_REAL_HOST"),
            relay_addr,
        )
        .unwrap();
    let (n, _) = host_sock.recv_from(&mut buf).unwrap();
    assert_eq!(decode_relay_frame(&buf[..n]).unwrap().payload, b"TO_REAL_HOST");
    assert!(attacker_sock.recv_from(&mut buf).is_err());

    // 3. Ping for unknown room receives ZERO Pong reflection
    attacker_sock
        .send_to(
            &encode_relay_frame(RelayOpcode::Ping, unknown_room, unreg_xuid, 3074, &[]),
            relay_addr,
        )
        .unwrap();
    assert!(attacker_sock.recv_from(&mut buf).is_err());

    // 4. Oversized Forward (> 2048 B) is dropped
    let huge = vec![0x5Au8; MAX_RELAY_PAYLOAD_BYTES + 1];
    host_sock
        .send_to(
            &encode_relay_frame(RelayOpcode::Forward, r1, host_xuid, 3074, &huge),
            relay_addr,
        )
        .unwrap();
    assert!(client_sock.recv_from(&mut buf).is_err());

    // 5. Flood Register with MAX_ROOMS + 20 distinct rooms -> rooms capped <= MAX_ROOMS
    for i in 0..(MAX_ROOMS + 20) {
        let mut xnkid = [0u8; 8];
        xnkid.copy_from_slice(&(0x2000_0000_0000_0000u64 + i as u64).to_be_bytes());
        let _ = attacker_sock.send_to(
            &encode_relay_frame(RelayOpcode::Register, xnkid, unreg_xuid, 3074, &[]),
            relay_addr,
        );
    }
    std::thread::sleep(Duration::from_millis(80));
    let stats = relay.stats();
    assert!(
        stats.rooms <= MAX_ROOMS,
        "relay rooms {} exceeded MAX_ROOMS ({MAX_ROOMS})",
        stats.rooms
    );
    assert!(stats.oversized_dropped >= 1);
    assert_eq!(stats.packets_relayed, 1);

    relay.shutdown();
}

// ============================================================================
// 10. SQLite WAL Unclean Shutdown Recovery & Expired XSession/Invite Pruning
// ============================================================================

#[test]
fn sqlite_wal_unclean_shutdown_recovery_and_expired_session_pruning() {
    let dir = TempDir::new().expect("tempdir");
    let db_path = dir.path().join("live.db");
    let crashed_db_path = dir.path().join("crashed.db");
    let wal_src = PathBuf::from(format!("{}-wal", db_path.display()));
    let crashed_wal = PathBuf::from(format!("{}-wal", crashed_db_path.display()));
    let crashed_shm = PathBuf::from(format!("{}-shm", crashed_db_path.display()));

    let session_id: String;
    let invite_id: String;
    let raw_auth_token = "uch_wal_recovery_token_9999";

    {
        let db = DatabaseManager::open(&db_path).expect("open WAL db");
        // Disable auto-checkpoint so our newly committed records remain inside `-wal`
        db.with_connection(|conn| {
            conn.pragma_update(None, "wal_autocheckpoint", 0i64)
                .unwrap();
            Ok(())
        })
        .unwrap();

        let live_svc = XboxLiveService::new(
            db.clone(),
            dir.path().join("covers"),
            dir.path().join("backups"),
        );
        let prof_host = live_svc
            .create_profile(CreateXboxProfileRequest {
                gamertag: "WalHost".to_string(),
                custom_xuid: Some("E0300000A0010001".to_string()),
                motto: None,
                bio: None,
                gamer_zone: Some(XboxGamerZone::Pro),
                subscription_state: Some(XboxSubscriptionState::VirtualGoldActive),
                provision_in_xenia: Some(false),
                set_active: Some(true),
                set_primary: Some(true),
            })
            .expect("create WAL host");

        let connected_repo = XboxConnectedRepository::new(db.clone());
        connected_repo
            .create_auth_session(&prof_host.id, raw_auth_token, "WalCrashTest", 7)
            .expect("create auth session in WAL");

        let mp_repo = XboxMultiplayerRepository::new(db.clone());
        let sess = mp_repo
            .create_xsession(CreateXSessionInput {
                id: None,
                host_installation_id: "wal-inst-1".to_string(),
                host_xuid: prof_host.xuid.clone(),
                host_gamertag: prof_host.gamertag.clone(),
                title_id_hex: Some("584111F7".to_string()),
                game_title: "Minecraft WAL Recovery".to_string(),
                game_version: "TU19".to_string(),
                session_mode: "system_link_lan".to_string(),
                initial_lifecycle_state: Some("joinable".to_string()),
                privacy_mode: "public".to_string(),
                flags: 0,
                max_public_slots: 4,
                max_private_slots: 0,
                allow_join_in_progress: true,
                allow_invites: true,
                allow_friends_join: true,
                xnkid_hex: String::new(),
                xnkey_hex: String::new(),
                host_lan_ip: "127.0.0.1".to_string(),
                host_public_ip: String::new(),
                system_link_port: 3074,
                qos_port: 3074,
                relay_endpoint: "127.0.0.1:36093".to_string(),
                qos_payload_hex: String::new(),
                properties_json: "{}".to_string(),
                contexts_json: "{}".to_string(),
            })
            .expect("create XSession in WAL");
        session_id = sess.id.clone();

        mp_repo
            .join_xsession(JoinXSessionInput {
                session_id_or_xnkid: session_id.clone(),
                xuid: "E0300000A0020002".to_string(),
                gamertag: "WalJoiner".to_string(),
                installation_id: "wal-inst-2".to_string(),
                client_game_version: "TU19".to_string(),
                preferred_slot_type: "public".to_string(),
                is_friend: true,
            })
            .expect("join XSession in WAL");

        let inv = mp_repo
            .create_game_invite(CreateGameInviteInput {
                id: None,
                session_id: session_id.clone(),
                title_id_hex: "584111F7".to_string(),
                game_title: "Minecraft WAL Recovery".to_string(),
                game_version: "TU19".to_string(),
                sender_xuid: prof_host.xuid,
                sender_gamertag: prof_host.gamertag,
                recipient_xuid: "E0300000A0030003".to_string(),
                recipient_gamertag: "WalInvited".to_string(),
                xnkid_hex: sess.xnkid_hex,
                xnkey_hex: sess.xnkey_hex,
                host_lan_ip: "127.0.0.1".to_string(),
                host_system_link_port: 3074,
                relay_endpoint: "127.0.0.1:36093".to_string(),
                message_text: "Crash recovery test".to_string(),
                ttl_secs: Some(300),
            })
            .expect("create invite in WAL");
        invite_id = inv.id;

        // Snapshot main DB + live non-empty `-wal` WITHOUT `-shm` to simulate abrupt power loss
        // before Drop runs its clean shutdown checkpoint.
        assert!(wal_src.is_file(), "expected active -wal file");
        assert!(
            std::fs::metadata(&wal_src).unwrap().len() > 0,
            "expected non-empty -wal frames before simulated crash"
        );
        std::fs::copy(&db_path, &crashed_db_path).expect("copy main db");
        std::fs::copy(&wal_src, &crashed_wal).expect("copy live -wal");
        assert!(
            !crashed_shm.exists(),
            "simulated crash snapshot must have -wal present without -shm"
        );
    }

    // 1. Reopen crashed WAL database with DatabaseManager::open -> must recover cleanly!
    let recovered = DatabaseManager::open(&crashed_db_path)
        .expect("DatabaseManager::open must recover unclean WAL without -shm");
    assert!(matches!(recovered.verify_integrity(), Ok(true)));

    // Confirm data written into `-wal` survived recovery
    let connected_rec = XboxConnectedRepository::new(recovered.clone());
    assert!(
        connected_rec
            .verify_bearer_token(raw_auth_token)
            .unwrap()
            .is_some(),
        "auth session from -wal must survive recovery"
    );
    let mp_rec = XboxMultiplayerRepository::new(recovered.clone());
    let rec_sess = mp_rec
        .get_xsession(&session_id)
        .unwrap()
        .expect("XSession from -wal must survive recovery");
    assert_eq!(rec_sess.participants.len(), 2);

    // 2. Backdate XSession expires_at/last_heartbeat_at & GameInvite expires_at, then prune!
    recovered
        .with_connection(|conn| {
            conn.execute(
                "UPDATE xbox_live_xsessions
                 SET expires_at = '2020-01-01T00:00:00Z',
                     last_heartbeat_at = '2020-01-01T00:00:00Z'
                 WHERE id = ?1",
                [&session_id],
            )
            .unwrap();
            conn.execute(
                "UPDATE xbox_live_game_invites
                 SET expires_at = '2020-01-01T00:00:00Z'
                 WHERE id = ?1",
                [&invite_id],
            )
            .unwrap();
            Ok(())
        })
        .unwrap();

    let pruned = mp_rec.prune_expired_sessions().expect("prune expired sessions");
    assert!(pruned >= 1, "expected at least 1 expired session pruned");

    let sess_after = mp_rec.get_xsession(&session_id).unwrap().unwrap();
    assert_eq!(sess_after.lifecycle_state, "closed");
    assert_eq!(sess_after.status, "closed");
    assert!(
        sess_after
            .participants
            .iter()
            .all(|p| p.join_state == "disconnected"),
        "all participants of a pruned session must be marked disconnected, got {:?}",
        sess_after
            .participants
            .iter()
            .map(|p| (&p.xuid, &p.join_state))
            .collect::<Vec<_>>()
    );

    let inv_status: String = recovered
        .with_connection(|conn| {
            conn.query_row(
                "SELECT status FROM xbox_live_game_invites WHERE id = ?1",
                [&invite_id],
                |r| r.get(0),
            )
            .map_err(|e| DomainError::Database(e.to_string()))
        })
        .unwrap();
    assert_eq!(inv_status, "expired");
}

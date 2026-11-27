use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;

use crate::domain::error::DomainError;
use crate::domain::xbox_connected::{
    DownloadStatus, MarketplaceContentType, NetworkLayerKind, XboxAvatarProfileRecord,
};
use crate::domain::xbox_live::{
    validate_xbox_title_id, XboxAchievementOrigin, XboxLiveProfile, XboxMessageType,
    XboxPresenceState, XboxSessionMode,
};
use crate::infrastructure::db::manager::DatabaseManager;
use crate::infrastructure::db::xbox_connected_repo::{
    build_hub_catalog_payload, sha256_hex, XboxConnectedRepository,
};
use crate::infrastructure::db::xbox_live_repo::{
    CreateXboxSessionInput, SendXboxMessageInput, UpsertXboxAchievementInput, XboxLiveRepository,
};

pub const DEFAULT_XBOX_LIVE_HTTP_PORT: u16 = 36090;
const MAX_HTTP_HEADER_BYTES: usize = 64 * 1024;
const MAX_HTTP_BODY_BYTES: usize = 256 * 1024;
const CONNECTION_IO_TIMEOUT: Duration = Duration::from_secs(5);

/// Callback invoked when the Xbox 360 console triggers a Marketplace download/install
/// directly via `POST /api/v1/console/marketplace/download`.
pub type ConsoleMarketplaceDownloadFn =
    Arc<dyn Fn(&str, &str) -> Result<serde_json::Value, DomainError> + Send + Sync>;

struct ServerInner {
    addr: SocketAddr,
    running: AtomicBool,
    shutdown_tx: std::sync::Mutex<Option<oneshot::Sender<()>>>,
}

/// Real local-only HTTP/1.1 services API for Universal Xbox Live.
/// Strictly bound to loopback `127.0.0.1:<port>` (NEVER `0.0.0.0`).
#[derive(Clone)]
pub struct XboxLiveHttpServer {
    inner: Arc<ServerInner>,
}

impl XboxLiveHttpServer {
    /// Starts the local loopback HTTP/1.1 API server on `127.0.0.1:<preferred_port>` (falling back
    /// to an ephemeral loopback port `127.0.0.1:0` if `preferred_port` is busy).
    /// Works seamlessly whether called inside an active Tokio runtime or from synchronous code.
    pub fn start(db: DatabaseManager, preferred_port: u16) -> Result<Self, DomainError> {
        Self::start_with_console_downloader(db, preferred_port, None)
    }

    pub fn start_with_console_downloader(
        db: DatabaseManager,
        preferred_port: u16,
        console_downloader: Option<ConsoleMarketplaceDownloadFn>,
    ) -> Result<Self, DomainError> {
        let std_listener = std::net::TcpListener::bind(("127.0.0.1", preferred_port))
            .or_else(|_| std::net::TcpListener::bind(("127.0.0.1", 0)))
            .map_err(|e| {
                DomainError::Io(format!(
                    "falha ao vincular API HTTP local em 127.0.0.1: {e}"
                ))
            })?;
        std_listener
            .set_nonblocking(true)
            .map_err(|e| DomainError::Io(format!("falha set_nonblocking TcpListener: {e}")))?;
        let addr = std_listener
            .local_addr()
            .map_err(|e| DomainError::Io(format!("falha local_addr TcpListener: {e}")))?;

        let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
        let inner = Arc::new(ServerInner {
            addr,
            running: AtomicBool::new(true),
            shutdown_tx: std::sync::Mutex::new(Some(shutdown_tx)),
        });

        let inner_bg = Arc::clone(&inner);
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            let listener = TcpListener::from_std(std_listener).map_err(|e| {
                DomainError::Io(format!("falha TcpListener::from_std: {e}"))
            })?;
            handle.spawn(async move {
                run_accept_loop(listener, db, inner_bg, console_downloader, shutdown_rx).await;
            });
        } else {
            std::thread::Builder::new()
                .name("uch-xbox-live-http".to_string())
                .spawn(move || {
                    let rt = match tokio::runtime::Builder::new_multi_thread()
                        .worker_threads(2)
                        .enable_all()
                        .build()
                    {
                        Ok(r) => r,
                        Err(_) => {
                            inner_bg.running.store(false, Ordering::Release);
                            return;
                        }
                    };
                    rt.block_on(async move {
                        let Ok(listener) = TcpListener::from_std(std_listener) else {
                            inner_bg.running.store(false, Ordering::Release);
                            return;
                        };
                        run_accept_loop(listener, db, inner_bg, console_downloader, shutdown_rx)
                            .await;
                    });
                })
                .map_err(|e| {
                    DomainError::Io(format!("falha ao criar thread da API HTTP local: {e}"))
                })?;
        }

        Ok(Self { inner })
    }

    pub fn port(&self) -> u16 {
        self.inner.addr.port()
    }

    pub fn base_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.inner.addr.port())
    }

    pub fn is_running(&self) -> bool {
        self.inner.running.load(Ordering::Acquire)
    }

    pub fn shutdown(&self) {
        self.inner.running.store(false, Ordering::Release);
        if let Ok(mut guard) = self.inner.shutdown_tx.lock() {
            if let Some(tx) = guard.take() {
                let _ = tx.send(());
            }
        }
    }
}

async fn run_accept_loop(
    listener: TcpListener,
    db: DatabaseManager,
    inner: Arc<ServerInner>,
    console_downloader: Option<ConsoleMarketplaceDownloadFn>,
    mut shutdown_rx: oneshot::Receiver<()>,
) {
    loop {
        tokio::select! {
            _ = &mut shutdown_rx => break,
            accept_res = listener.accept() => {
                match accept_res {
                    Ok((stream, _peer)) => {
                        let db_conn = db.clone();
                        let port = inner.addr.port();
                        let dl_cb = console_downloader.clone();
                        tokio::spawn(async move {
                            let _ = handle_connection(stream, db_conn, port, dl_cb).await;
                        });
                    }
                    Err(_) => {
                        tokio::time::sleep(Duration::from_millis(25)).await;
                    }
                }
            }
        }
    }
    inner.running.store(false, Ordering::Release);
}

struct ParsedRequest {
    method: String,
    path: String,
    query: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl ParsedRequest {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    fn query_param(&self, key: &str) -> Option<String> {
        for pair in self.query.split('&') {
            if let Some((k, v)) = pair.split_once('=') {
                if k == key {
                    return Some(v.to_string());
                }
            }
        }
        None
    }
}

struct HttpResponse {
    status: u16,
    reason: &'static str,
    content_type: &'static str,
    extra_headers: Vec<(String, String)>,
    body: Vec<u8>,
    head_only: bool,
}

impl HttpResponse {
    fn json(status: u16, reason: &'static str, value: &serde_json::Value) -> Self {
        let body = serde_json::to_vec(value).unwrap_or_else(|_| b"{}".to_vec());
        Self {
            status,
            reason,
            content_type: "application/json; charset=utf-8",
            extra_headers: Vec::new(),
            body,
            head_only: false,
        }
    }

    fn ok_json(value: &serde_json::Value) -> Self {
        Self::json(200, "OK", value)
    }

    fn error(status: u16, reason: &'static str, msg: &str) -> Self {
        Self::json(status, reason, &serde_json::json!({ "error": msg }))
    }

    fn to_bytes(&self) -> Vec<u8> {
        let mut head = format!(
            "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Universal-Console-Hub: 1\r\nConnection: close\r\n",
            self.status,
            self.reason,
            self.content_type,
            self.body.len()
        );
        for (k, v) in &self.extra_headers {
            head.push_str(&format!("{k}: {v}\r\n"));
        }
        head.push_str("\r\n");
        let mut out = head.into_bytes();
        if !self.head_only {
            out.extend_from_slice(&self.body);
        }
        out
    }
}

async fn read_http_request(stream: &mut TcpStream) -> Option<ParsedRequest> {
    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 2048];
    let header_end = loop {
        let n = tokio::time::timeout(CONNECTION_IO_TIMEOUT, stream.read(&mut chunk))
            .await
            .ok()?
            .ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = find_header_end(&buf) {
            break pos;
        }
        if buf.len() > MAX_HTTP_HEADER_BYTES {
            return None;
        }
    };

    let head_str = std::str::from_utf8(&buf[..header_end]).ok()?;
    let mut lines = head_str.split("\r\n");
    let request_line = lines.next()?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next()?.to_ascii_uppercase();
    let raw_target = parts.next()?;
    let (path, query) = match raw_target.split_once('?') {
        Some((p, q)) => (p.to_string(), q.to_string()),
        None => (raw_target.to_string(), String::new()),
    };

    let mut headers = Vec::new();
    let mut content_length: usize = 0;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_string();
            let val = v.trim().to_string();
            if key.eq_ignore_ascii_case("content-length") {
                content_length = val.parse::<usize>().unwrap_or(0);
            }
            headers.push((key, val));
        }
    }

    if content_length > MAX_HTTP_BODY_BYTES {
        return None;
    }

    let body_start = header_end + 4;
    let mut body = if buf.len() > body_start {
        buf[body_start..].to_vec()
    } else {
        Vec::new()
    };
    while body.len() < content_length {
        let remaining = content_length - body.len();
        let to_read = remaining.min(chunk.len());
        let n = tokio::time::timeout(CONNECTION_IO_TIMEOUT, stream.read(&mut chunk[..to_read]))
            .await
            .ok()?
            .ok()?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(content_length);

    Some(ParsedRequest {
        method,
        path,
        query,
        headers,
        body,
    })
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

async fn handle_connection(
    mut stream: TcpStream,
    db: DatabaseManager,
    port: u16,
    console_downloader: Option<ConsoleMarketplaceDownloadFn>,
) -> Result<(), std::io::Error> {
    let started = Instant::now();
    let Some(req) = read_http_request(&mut stream).await else {
        return Ok(());
    };

    let method = req.method.clone();
    let path = req.path.clone();
    let from_console = req.path.starts_with("/api/v1/console/")
        || req.header("x-uch-console-bridge").is_some();
    let caller_header = req
        .header("x-uch-console-bridge")
        .unwrap_or("xenia-console")
        .to_string();
    let db_for_dispatch = db.clone();
    let resp = tokio::task::spawn_blocking(move || {
        dispatch_request(&req, &db_for_dispatch, port, console_downloader.as_ref())
    })
    .await
    .unwrap_or_else(|_| HttpResponse::error(500, "Internal Server Error", "worker panic"));
    let status = resp.status;
    let latency_ms = started.elapsed().as_millis() as i64;

    let bytes = resp.to_bytes();
    let _ = tokio::time::timeout(CONNECTION_IO_TIMEOUT, stream.write_all(&bytes)).await;
    let _ = stream.shutdown().await;

    // Persist audit log for real HTTP traffic, clearly distinguishing real Xenia console
    // traffic (`xenia_process`) from Hub companion/self probes (`hub_local_api`).
    let connected_repo = XboxConnectedRepository::new(db);
    let outcome = if status < 400 { "ok" } else { "error" };
    let layer = if from_console {
        NetworkLayerKind::XeniaProcess
    } else {
        NetworkLayerKind::HubLocalApi
    };
    let detail = if from_console {
        format!("HTTP {status} via {caller_header} (Console Xbox 360 -> 127.0.0.1:{port})")
    } else {
        format!("HTTP {status} em 127.0.0.1:{port}")
    };
    let _ = connected_repo.record_network_log(
        layer,
        &method,
        &path,
        Some(i64::from(status)),
        Some(latency_ms),
        outcome,
        &detail,
    );

    Ok(())
}

fn resolve_console_profile(
    live_repo: &XboxLiveRepository,
    xuid_opt: Option<&str>,
) -> Option<XboxLiveProfile> {
    if let Some(xuid) = xuid_opt.map(str::trim).filter(|s| !s.is_empty()) {
        if let Ok(Some(p)) = live_repo.get_profile_by_xuid(xuid) {
            return Some(p);
        }
    }
    live_repo
        .get_active_profile()
        .ok()
        .flatten()
        .or_else(|| live_repo.list_profiles().ok().and_then(|v| v.into_iter().next()))
}

fn format_avatar_summary(av: &XboxAvatarProfileRecord) -> String {
    let acc = if av.accessory == "none" {
        String::new()
    } else {
        format!(", {}", av.accessory)
    };
    format!(
        "{} | cabelo {} | {}{} ({})",
        av.outfit_style, av.hair_style, av.expression, acc, av.backdrop_theme
    )
}

/// Validates optional `Authorization: Bearer <token>` on `/api/v1/console/*` endpoints.
/// When a Bearer header is supplied (always sent by Hub-launched Xenia via `UCH_LIVE_BRIDGE_TOKEN`),
/// it MUST match an active, non-revoked, non-expired session in `xbox_live_auth_sessions`.
fn verify_console_auth(
    req: &ParsedRequest,
    connected_repo: &XboxConnectedRepository,
) -> Result<bool, HttpResponse> {
    let Some(auth_hdr) = req.header("authorization") else {
        return Ok(false);
    };
    let tok = auth_hdr
        .strip_prefix("Bearer ")
        .or_else(|| auth_hdr.strip_prefix("bearer "))
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let Some(token) = tok else {
        return Err(HttpResponse::error(
            401,
            "Unauthorized",
            "Header Authorization Bearer malformado",
        ));
    };
    match connected_repo.verify_bearer_token(token) {
        Ok(Some(_)) => Ok(true),
        Ok(None) => Err(HttpResponse::error(
            401,
            "Unauthorized",
            "Token Bearer do console inválido, revogado ou expirado",
        )),
        Err(err) => Err(HttpResponse::error(
            500,
            "Internal Server Error",
            &err.to_string(),
        )),
    }
}

fn dispatch_request(
    req: &ParsedRequest,
    db: &DatabaseManager,
    port: u16,
    console_downloader: Option<&ConsoleMarketplaceDownloadFn>,
) -> HttpResponse {
    let live_repo = XboxLiveRepository::new(db.clone());
    let connected_repo = XboxConnectedRepository::new(db.clone());

    let console_auth_verified = if req.path.starts_with("/api/v1/console/") {
        match verify_console_auth(req, &connected_repo) {
            Ok(verified) => verified,
            Err(resp) => return resp,
        }
    } else {
        false
    };

    match (req.method.as_str(), req.path.as_str()) {
        // =====================================================================
        // In-Console Xbox 360 Bridge Endpoints (Xenia `uch_live_bridge` -> Hub)
        // Strictly local 127.0.0.1 — ZERO Microsoft Xbox Live connections!
        // =====================================================================
        ("GET", "/api/v1/console/bootstrap") => {
            let xuid_q = req.query_param("xuid");
            let Some(profile) = resolve_console_profile(&live_repo, xuid_q.as_deref()) else {
                return HttpResponse::error(
                    404,
                    "Not Found",
                    "nenhum perfil Universal Xbox Live disponível no Hub",
                );
            };
            let friends = live_repo.list_friends(&profile.id).unwrap_or_default();
            let friends_online = friends
                .iter()
                .filter(|f| f.presence_state.as_str() != "offline")
                .count();
            let friend_requests = connected_repo
                .list_friend_requests(&profile.id)
                .unwrap_or_default();
            let pending_incoming_requests = friend_requests
                .iter()
                .filter(|r| r.status == "pending" && r.recipient_profile_id == profile.id)
                .count();
            let messages = live_repo.list_messages(&profile.id).unwrap_or_default();
            let unread_messages = messages
                .iter()
                .filter(|m| !m.is_read && m.recipient_profile_id == profile.id)
                .count();
            let open_sessions = live_repo
                .list_sessions()
                .unwrap_or_default()
                .into_iter()
                .filter(|s| s.status.as_str() != "closed")
                .count();
            let catalog_count = connected_repo
                .list_marketplace_items(Some(&profile.id), None, None)
                .map(|v| v.len())
                .unwrap_or(0);
            let avatar_summary = connected_repo
                .get_or_default_avatar(&profile.id, profile.avatar_asset_pack_detected, None)
                .map(|av| format_avatar_summary(&av))
                .unwrap_or_else(|_| "padrao".to_string());
            let titles_count = live_repo
                .list_profile_titles(&profile.id)
                .map(|v| v.len())
                .unwrap_or(0);
            let is_gold = profile.subscription_state.enables_social_features();
            let tier_label = if is_gold { "Gold" } else { "Local" };
            let welcome_toast = format!(
                "Universal Live: {} ({}) - {} amigos",
                profile.gamertag, tier_label, friends_online
            );

            HttpResponse::ok_json(&serde_json::json!({
                "service": "universal-xbox-live",
                "hubVersion": env!("CARGO_PKG_VERSION"),
                "officialMicrosoftLive": false,
                "authVerified": console_auth_verified,
                "port": port,
                "profile": {
                    "id": profile.id,
                    "xuid": profile.xuid,
                    "gamertag": profile.gamertag,
                    "gamerscore": profile.gamerscore,
                    "nativeGamerscore": profile.native_gamerscore,
                    "hubManualGamerscore": profile.hub_manual_gamerscore,
                    "reputationStars": profile.reputation_stars,
                    "motto": profile.motto,
                    "bio": profile.bio,
                    "gamerZone": profile.gamer_zone,
                    "subscriptionState": profile.subscription_state,
                    "nativeSyncStatus": profile.native_sync_status,
                    "isGold": is_gold,
                    "presenceState": profile.presence_state,
                    "activityText": profile.presence_activity_text,
                    "avatarSummary": avatar_summary,
                    "avatarPackDetected": profile.avatar_asset_pack_detected,
                    "titlesPlayedCount": titles_count,
                    "achievementsUnlockedCount": profile.achievements_unlocked_count,
                },
                "friendsOnlineCount": friends_online,
                "friendsTotalCount": friends.len(),
                "pendingRequestsCount": pending_incoming_requests,
                "unreadMessagesCount": unread_messages,
                "openSessionsCount": open_sessions,
                "marketplaceItemsCount": catalog_count,
                "welcomeToast": welcome_toast,
            }))
        }

        ("GET", "/api/v1/console/profile") => {
            let xuid_q = req.query_param("xuid");
            let Some(profile) = resolve_console_profile(&live_repo, xuid_q.as_deref()) else {
                return HttpResponse::error(
                    404,
                    "Not Found",
                    "nenhum perfil Universal Xbox Live disponível no Hub",
                );
            };
            let avatar = connected_repo
                .get_or_default_avatar(&profile.id, profile.avatar_asset_pack_detected, None)
                .ok();
            let avatar_summary = avatar
                .as_ref()
                .map(format_avatar_summary)
                .unwrap_or_else(|| "padrao".to_string());
            let titles = live_repo.list_profile_titles(&profile.id).unwrap_or_default();
            let achievements = live_repo
                .list_profile_achievements(&profile.id, None)
                .unwrap_or_default();
            let emulator_unlocked = achievements
                .iter()
                .filter(|a| a.is_unlocked && a.origin == XboxAchievementOrigin::Emulator)
                .count();
            let emulator_gs: i64 = achievements
                .iter()
                .filter(|a| a.is_unlocked && a.origin == XboxAchievementOrigin::Emulator)
                .map(|a| a.gamerscore)
                .sum();
            let local_unlocked = achievements
                .iter()
                .filter(|a| a.is_unlocked && a.origin == XboxAchievementOrigin::Local)
                .count();
            let local_gs: i64 = achievements
                .iter()
                .filter(|a| a.is_unlocked && a.origin == XboxAchievementOrigin::Local)
                .map(|a| a.gamerscore)
                .sum();
            let all_profiles: Vec<serde_json::Value> = live_repo
                .list_profiles()
                .unwrap_or_default()
                .into_iter()
                .map(|p| {
                    serde_json::json!({
                        "id": p.id,
                        "xuid": p.xuid,
                        "gamertag": p.gamertag,
                        "gamerscore": p.gamerscore,
                        "isActive": p.is_active,
                        "presenceState": p.presence_state,
                    })
                })
                .collect();
            let is_gold = profile.subscription_state.enables_social_features();

            HttpResponse::ok_json(&serde_json::json!({
                "officialMicrosoftLive": false,
                "authVerified": console_auth_verified,
                "profile": {
                    "id": profile.id,
                    "xuid": profile.xuid,
                    "gamertag": profile.gamertag,
                    "gamerscore": profile.gamerscore,
                    "nativeGamerscore": profile.native_gamerscore,
                    "hubManualGamerscore": profile.hub_manual_gamerscore,
                    "reputationStars": profile.reputation_stars,
                    "motto": profile.motto,
                    "bio": profile.bio,
                    "gamerZone": profile.gamer_zone,
                    "subscriptionState": profile.subscription_state,
                    "nativeSyncStatus": profile.native_sync_status,
                    "isGold": is_gold,
                    "presenceState": profile.presence_state,
                    "activityText": profile.presence_activity_text,
                    "avatarSummary": avatar_summary,
                    "avatarPackDetected": profile.avatar_asset_pack_detected,
                    "saveCount": profile.save_count,
                },
                "avatar": avatar,
                "achievementsSummary": {
                    "emulatorUnlockedCount": emulator_unlocked,
                    "emulatorGamerscore": emulator_gs,
                    "localUnlockedCount": local_unlocked,
                    "localGamerscore": local_gs,
                    "totalUnlockedCount": emulator_unlocked + local_unlocked,
                    "totalTrackedCount": achievements.len(),
                },
                "recentTitles": titles.iter().take(12).collect::<Vec<_>>(),
                "recentAchievements": achievements.iter().take(20).collect::<Vec<_>>(),
                "allProfiles": all_profiles,
            }))
        }

        ("GET", "/api/v1/console/friends") => {
            let xuid_q = req.query_param("xuid");
            let Some(profile) = resolve_console_profile(&live_repo, xuid_q.as_deref()) else {
                return HttpResponse::error(404, "Not Found", "perfil ativo não encontrado");
            };
            let friends = live_repo.list_friends(&profile.id).unwrap_or_default();
            let requests = connected_repo
                .list_friend_requests(&profile.id)
                .unwrap_or_default();
            let all_profiles = live_repo.list_profiles().unwrap_or_default();
            let friends_json: Vec<serde_json::Value> = friends
                .iter()
                .map(|f| {
                    let av_summary = f
                        .friend_profile_id
                        .as_deref()
                        .and_then(|pid| connected_repo.get_or_default_avatar(pid, false, None).ok())
                        .map(|av| format_avatar_summary(&av))
                        .unwrap_or_else(|| "Avatar local".to_string());
                    serde_json::json!({
                        "id": f.id,
                        "friendProfileId": f.friend_profile_id,
                        "xuid": f.friend_xuid,
                        "gamertag": f.friend_gamertag,
                        "gamerscore": f.gamerscore,
                        "presenceState": f.presence_state,
                        "currentActivity": f.current_activity,
                        "avatarSummary": av_summary,
                        "isFavorite": f.is_favorite,
                        "recentGames": f.recent_games,
                    })
                })
                .collect();
            let incoming_requests: Vec<serde_json::Value> = requests
                .iter()
                .filter(|r| r.status == "pending" && r.recipient_profile_id == profile.id)
                .map(|r| serde_json::to_value(r).unwrap_or_default())
                .collect();
            let outgoing_requests: Vec<serde_json::Value> = requests
                .iter()
                .filter(|r| r.status == "pending" && r.sender_profile_id == profile.id)
                .map(|r| serde_json::to_value(r).unwrap_or_default())
                .collect();
            let friend_xuids: std::collections::HashSet<String> = friends
                .iter()
                .map(|f| f.friend_xuid.to_ascii_uppercase())
                .collect();
            let discoverable_profiles: Vec<serde_json::Value> = all_profiles
                .iter()
                .filter(|p| {
                    p.id != profile.id && !friend_xuids.contains(&p.xuid.to_ascii_uppercase())
                })
                .map(|p| {
                    serde_json::json!({
                        "id": p.id,
                        "xuid": p.xuid,
                        "gamertag": p.gamertag,
                        "gamerscore": p.gamerscore,
                        "presenceState": p.presence_state,
                    })
                })
                .collect();
            let online_count = friends
                .iter()
                .filter(|f| f.presence_state.as_str() != "offline")
                .count();
            HttpResponse::ok_json(&serde_json::json!({
                "xuid": profile.xuid,
                "gamertag": profile.gamertag,
                "onlineCount": online_count,
                "totalCount": friends.len(),
                "pendingRequestsCount": incoming_requests.len(),
                "outgoingRequestsCount": outgoing_requests.len(),
                "friends": friends_json,
                "incomingRequests": incoming_requests,
                "outgoingRequests": outgoing_requests,
                "requests": requests,
                "discoverableProfiles": discoverable_profiles,
            }))
        }

        ("POST", "/api/v1/console/friends/request") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido para pedido de amizade");
            };
            let sender_xuid = payload
                .get("xuid")
                .or_else(|| payload.get("senderXuid"))
                .and_then(|v| v.as_str());
            let Some(sender) = resolve_console_profile(&live_repo, sender_xuid) else {
                return HttpResponse::error(404, "Not Found", "perfil remetente não encontrado");
            };
            let target_raw = payload
                .get("targetGamertag")
                .or_else(|| payload.get("targetXuid"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let Some(target_key) = target_raw else {
                return HttpResponse::error(
                    400,
                    "Bad Request",
                    "informe targetGamertag ou targetXuid",
                );
            };
            let message = payload
                .get("message")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Pedido de amizade via Xbox 360 Guide");
            if message.len() > 280 {
                return HttpResponse::error(
                    400,
                    "Bad Request",
                    "mensagem do pedido de amizade excede 280 caracteres",
                );
            }
            let profiles = live_repo.list_profiles().unwrap_or_default();
            let Some(target) = profiles.iter().find(|p| {
                p.gamertag.eq_ignore_ascii_case(target_key)
                    || p.xuid.eq_ignore_ascii_case(target_key)
                    || p.id == target_key
            }) else {
                return HttpResponse::error(
                    404,
                    "Not Found",
                    &format!("perfil '{target_key}' não encontrado no Universal Console Hub"),
                );
            };
            match connected_repo.send_friend_request(&sender.id, &target.id, message) {
                Ok(req_rec) => HttpResponse::json(
                    201,
                    "Created",
                    &serde_json::json!({
                        "ok": true,
                        "request": req_rec,
                        "toast": format!("Solicitacao enviada para {}", target.gamertag),
                    }),
                ),
                Err(err) => HttpResponse::error(400, "Bad Request", &err.to_string()),
            }
        }

        ("POST", "/api/v1/console/friends/respond") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido para resposta de amizade");
            };
            let actor_xuid = payload.get("xuid").and_then(|v| v.as_str());
            let Some(actor) = resolve_console_profile(&live_repo, actor_xuid) else {
                return HttpResponse::error(404, "Not Found", "perfil ativo não encontrado");
            };
            let Some(request_id) = payload
                .get("requestId")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                return HttpResponse::error(400, "Bad Request", "requestId obrigatório");
            };
            let action = payload
                .get("action")
                .and_then(|v| v.as_str())
                .unwrap_or("accept");
            match connected_repo.respond_friend_request(request_id, &actor.id, action) {
                Ok(updated) => {
                    let toast = match updated.status.as_str() {
                        "accepted" => format!("Amigo adicionado: {}", updated.sender_gamertag),
                        "declined" => format!("Solicitacao recusada: {}", updated.sender_gamertag),
                        _ => format!("Solicitacao cancelada ({})", updated.recipient_gamertag),
                    };
                    HttpResponse::ok_json(&serde_json::json!({
                        "ok": true,
                        "request": updated,
                        "toast": toast,
                    }))
                }
                Err(err) => HttpResponse::error(400, "Bad Request", &err.to_string()),
            }
        }

        ("POST", "/api/v1/console/friends/remove") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido para remoção de amigo");
            };
            let owner_xuid = payload.get("xuid").and_then(|v| v.as_str());
            let Some(owner) = resolve_console_profile(&live_repo, owner_xuid) else {
                return HttpResponse::error(404, "Not Found", "perfil ativo não encontrado");
            };
            let friend_id_opt = payload
                .get("friendId")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let friend_gt_opt = payload
                .get("friendGamertag")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let friends = live_repo.list_friends(&owner.id).unwrap_or_default();
            let Some(target_friend) = friends.into_iter().find(|f| {
                friend_id_opt.is_some_and(|id| f.id == id)
                    || friend_gt_opt.is_some_and(|gt| f.friend_gamertag.eq_ignore_ascii_case(gt))
            }) else {
                return HttpResponse::error(404, "Not Found", "amigo não encontrado na lista");
            };
            match live_repo.remove_friend(&owner.id, &target_friend.id) {
                Ok(()) => {
                    // Keep mutual friendship symmetric if the friend is another local Hub profile.
                    if let Some(other_pid) = target_friend.friend_profile_id.as_deref() {
                        if let Ok(other_friends) = live_repo.list_friends(other_pid) {
                            if let Some(rev) = other_friends.into_iter().find(|rf| {
                                rf.friend_profile_id.as_deref() == Some(owner.id.as_str())
                                    || rf.friend_xuid.eq_ignore_ascii_case(&owner.xuid)
                            }) {
                                let _ = live_repo.remove_friend(other_pid, &rev.id);
                            }
                        }
                    }
                    HttpResponse::ok_json(&serde_json::json!({
                        "ok": true,
                        "removedFriendId": target_friend.id,
                        "removedGamertag": target_friend.friend_gamertag,
                        "toast": format!("Amigo removido: {}", target_friend.friend_gamertag),
                    }))
                }
                Err(err) => HttpResponse::error(400, "Bad Request", &err.to_string()),
            }
        }

        ("GET", "/api/v1/console/friends/check") => {
            let xuid_q = req.query_param("xuid");
            let Some(profile) = resolve_console_profile(&live_repo, xuid_q.as_deref()) else {
                return HttpResponse::ok_json(&serde_json::json!({ "areFriends": false }));
            };
            let target_xuid = req.query_param("targetXuid").unwrap_or_default();
            let friends = live_repo.list_friends(&profile.id).unwrap_or_default();
            let are_friends = !target_xuid.trim().is_empty()
                && friends
                    .iter()
                    .any(|f| f.friend_xuid.eq_ignore_ascii_case(target_xuid.trim()));
            HttpResponse::ok_json(&serde_json::json!({
                "xuid": profile.xuid,
                "targetXuid": target_xuid,
                "areFriends": are_friends,
            }))
        }

        ("GET", "/api/v1/console/messages") => {
            let xuid_q = req.query_param("xuid");
            let Some(profile) = resolve_console_profile(&live_repo, xuid_q.as_deref()) else {
                return HttpResponse::error(404, "Not Found", "perfil ativo não encontrado");
            };
            let messages = live_repo.list_messages(&profile.id).unwrap_or_default();
            let unread = messages
                .iter()
                .filter(|m| !m.is_read && m.recipient_profile_id == profile.id)
                .count();
            let mut inbox = Vec::new();
            let mut sent = Vec::new();
            let mut enriched = Vec::new();
            let mut conv_map = std::collections::BTreeMap::<String, (usize, usize, String)>::new();
            for m in &messages {
                let is_received = m.recipient_profile_id == profile.id;
                let is_sent = m.sender_profile_id.as_deref() == Some(profile.id.as_str());
                let direction = if is_received && !is_sent {
                    "received"
                } else if is_sent && !is_received {
                    "sent"
                } else {
                    "received"
                };
                let peer = if direction == "sent" {
                    m.recipient_gamertag.clone()
                } else {
                    m.sender_gamertag.clone()
                };
                let entry = conv_map
                    .entry(peer)
                    .or_insert_with(|| (0usize, 0usize, m.sent_at.clone()));
                entry.0 += 1;
                if is_received && !m.is_read {
                    entry.1 += 1;
                }
                if m.sent_at > entry.2 {
                    entry.2 = m.sent_at.clone();
                }

                let mut val = serde_json::to_value(m).unwrap_or_default();
                if let Some(obj) = val.as_object_mut() {
                    obj.insert("direction".to_string(), serde_json::json!(direction));
                }
                if is_received {
                    inbox.push(val.clone());
                }
                if is_sent {
                    sent.push(val.clone());
                }
                enriched.push(val);
            }
            let conversations: Vec<serde_json::Value> = conv_map
                .into_iter()
                .map(|(peer, (count, unread_c, last_at))| {
                    serde_json::json!({
                        "peerGamertag": peer,
                        "messageCount": count,
                        "unreadCount": unread_c,
                        "lastMessageAt": last_at,
                    })
                })
                .collect();
            HttpResponse::ok_json(&serde_json::json!({
                "xuid": profile.xuid,
                "gamertag": profile.gamertag,
                "unreadCount": unread,
                "inboxCount": inbox.len(),
                "sentCount": sent.len(),
                "totalCount": enriched.len(),
                "inbox": inbox,
                "sent": sent,
                "conversations": conversations,
                "messages": enriched,
            }))
        }

        ("POST", "/api/v1/console/messages/send") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido para envio de mensagem");
            };
            let sender_xuid = payload.get("senderXuid").and_then(|v| v.as_str());
            let Some(sender) = resolve_console_profile(&live_repo, sender_xuid) else {
                return HttpResponse::error(404, "Not Found", "perfil remetente não encontrado");
            };
            let recipient_gt = payload
                .get("recipientGamertag")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&sender.gamertag);
            let subject = payload
                .get("subject")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Mensagem do Xbox 360");
            if subject.len() > 120 {
                return HttpResponse::error(
                    400,
                    "Bad Request",
                    "assunto da mensagem excede 120 caracteres",
                );
            }
            let body = payload
                .get("body")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Oi do Xbox 360 Guide!");
            let msg_type = payload
                .get("messageType")
                .and_then(|v| v.as_str())
                .and_then(|raw| XboxMessageType::parse(raw).ok())
                .unwrap_or(XboxMessageType::Text);
            let profiles = live_repo.list_profiles().unwrap_or_default();
            let recipient_id = profiles
                .iter()
                .find(|p| p.gamertag.eq_ignore_ascii_case(recipient_gt))
                .map(|p| p.id.clone())
                .unwrap_or_else(|| sender.id.clone());

            match live_repo.send_message(&SendXboxMessageInput {
                sender_profile_id: Some(sender.id.clone()),
                sender_gamertag: sender.gamertag.clone(),
                recipient_profile_id: recipient_id,
                recipient_gamertag: recipient_gt.to_string(),
                subject: subject.to_string(),
                body: body.to_string(),
                message_type: msg_type,
            }) {
                Ok(msg) => HttpResponse::json(
                    201,
                    "Created",
                    &serde_json::json!({
                        "ok": true,
                        "message": msg,
                        "toast": format!("Mensagem enviada para {}", recipient_gt),
                    }),
                ),
                Err(err) => HttpResponse::error(400, "Bad Request", &err.to_string()),
            }
        }

        ("POST", "/api/v1/console/messages/read") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido");
            };
            let xuid_q = payload.get("xuid").and_then(|v| v.as_str());
            let Some(profile) = resolve_console_profile(&live_repo, xuid_q) else {
                return HttpResponse::error(404, "Not Found", "perfil não encontrado");
            };
            let Some(message_id) = payload
                .get("messageId")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                return HttpResponse::error(400, "Bad Request", "messageId obrigatório");
            };
            match live_repo.mark_message_read(&profile.id, message_id) {
                Ok(()) => HttpResponse::ok_json(&serde_json::json!({
                    "ok": true,
                    "messageId": message_id,
                })),
                Err(err) => HttpResponse::error(400, "Bad Request", &err.to_string()),
            }
        }

        ("POST", "/api/v1/console/messages/read-all") => {
            let payload = serde_json::from_slice::<serde_json::Value>(&req.body).ok();
            let xuid_q = payload
                .as_ref()
                .and_then(|p| p.get("xuid").and_then(|v| v.as_str()))
                .map(str::to_string)
                .or_else(|| req.query_param("xuid"));
            let Some(profile) = resolve_console_profile(&live_repo, xuid_q.as_deref()) else {
                return HttpResponse::error(404, "Not Found", "perfil não encontrado");
            };
            let messages = live_repo.list_messages(&profile.id).unwrap_or_default();
            let mut marked = 0usize;
            for msg in messages {
                if !msg.is_read
                    && msg.recipient_profile_id == profile.id
                    && live_repo.mark_message_read(&profile.id, &msg.id).is_ok()
                {
                    marked += 1;
                }
            }
            HttpResponse::ok_json(&serde_json::json!({
                "ok": true,
                "markedRead": marked,
            }))
        }

        ("GET", "/api/v1/console/marketplace") => {
            let xuid_q = req.query_param("xuid");
            let profile = resolve_console_profile(&live_repo, xuid_q.as_deref());
            match connected_repo.list_marketplace_items(
                profile.as_ref().map(|p| p.id.as_str()),
                None,
                None,
            ) {
                Ok(items) => HttpResponse::ok_json(&serde_json::json!({
                    "xuid": profile.as_ref().map(|p| p.xuid.clone()),
                    "totalCount": items.len(),
                    "items": items,
                })),
                Err(err) => HttpResponse::error(500, "Internal Server Error", &err.to_string()),
            }
        }

        ("POST", "/api/v1/console/marketplace/download") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido para download");
            };
            let xuid_q = payload.get("xuid").and_then(|v| v.as_str());
            let Some(profile) = resolve_console_profile(&live_repo, xuid_q) else {
                return HttpResponse::error(404, "Not Found", "perfil ativo não encontrado");
            };
            let item_key = payload
                .get("itemId")
                .or_else(|| payload.get("slug"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let items = connected_repo
                .list_marketplace_items(Some(&profile.id), None, None)
                .unwrap_or_default();
            let target = match item_key {
                Some(k) => items
                    .into_iter()
                    .find(|i| i.id == k || i.slug.eq_ignore_ascii_case(k)),
                None => items.into_iter().next(),
            };
            let Some(item) = target else {
                return HttpResponse::error(404, "Not Found", "item do catálogo não encontrado");
            };

            if let Some(cb) = console_downloader {
                match cb(&profile.id, &item.id) {
                    Ok(result_json) => HttpResponse::ok_json(&result_json),
                    Err(err) => HttpResponse::error(500, "Internal Server Error", &err.to_string()),
                }
            } else {
                let _ = connected_repo.acquire_entitlement(&profile.id, &item.id);
                HttpResponse::ok_json(&serde_json::json!({
                    "ok": true,
                    "itemId": item.id,
                    "slug": item.slug,
                    "title": item.title,
                    "status": "acquired",
                    "toast": format!("Adquirido no Hub: {}", item.title),
                }))
            }
        }

        ("GET", "/api/v1/console/sessions") => {
            let sessions = live_repo.list_sessions().unwrap_or_default();
            let open_count = sessions
                .iter()
                .filter(|s| s.status.as_str() != "closed")
                .count();
            HttpResponse::ok_json(&serde_json::json!({
                "openCount": open_count,
                "totalCount": sessions.len(),
                "sessions": sessions,
            }))
        }

        ("POST", "/api/v1/console/sessions/create") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido para sessão");
            };
            let host_xuid = payload.get("hostXuid").and_then(|v| v.as_str());
            let Some(host_profile) = resolve_console_profile(&live_repo, host_xuid) else {
                return HttpResponse::error(404, "Not Found", "perfil host não encontrado");
            };
            let game_title = payload
                .get("gameTitle")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Grupo Xbox 360 (Universal Live)")
                .to_string();
            let title_id_hex = payload
                .get("titleIdHex")
                .and_then(|v| v.as_str())
                .and_then(|t| validate_xbox_title_id(t).ok());
            let max_players = payload
                .get("maxPlayers")
                .and_then(|v| v.as_i64())
                .unwrap_or(8);
            let join_code = format!(
                "UCH-{}",
                uuid::Uuid::new_v4().simple().to_string()[..5].to_uppercase()
            );
            match live_repo.create_session(&CreateXboxSessionInput {
                host_profile_id: host_profile.id.clone(),
                title_id_hex,
                game_title: game_title.clone(),
                session_mode: XboxSessionMode::LocalParty,
                max_players,
                join_code: join_code.clone(),
                endpoint_hint: format!("http://127.0.0.1:{port}"),
                participants: vec![host_profile.gamertag.clone()],
                notes: "Sessão criada diretamente de dentro do Xbox 360 Guide".to_string(),
            }) {
                Ok(sess) => HttpResponse::json(
                    201,
                    "Created",
                    &serde_json::json!({
                        "ok": true,
                        "session": sess,
                        "toast": format!("Grupo criado ({}) - Codigo {}", game_title, join_code),
                    }),
                ),
                Err(err) => HttpResponse::error(400, "Bad Request", &err.to_string()),
            }
        }

        ("POST", "/api/v1/console/sessions/invite") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido para convite");
            };
            let host_xuid = payload
                .get("hostXuid")
                .or_else(|| payload.get("xuid"))
                .and_then(|v| v.as_str());
            let Some(host) = resolve_console_profile(&live_repo, host_xuid) else {
                return HttpResponse::error(404, "Not Found", "perfil host não encontrado");
            };
            let Some(recipient_gt) = payload
                .get("recipientGamertag")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                return HttpResponse::error(400, "Bad Request", "recipientGamertag obrigatório");
            };
            let game_title = payload
                .get("gameTitle")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Grupo Xbox 360");
            let join_code = payload
                .get("joinCode")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("LOCAL");
            let profiles = live_repo.list_profiles().unwrap_or_default();
            let recipient_id = profiles
                .iter()
                .find(|p| p.gamertag.eq_ignore_ascii_case(recipient_gt))
                .map(|p| p.id.clone())
                .unwrap_or_else(|| host.id.clone());

            match live_repo.send_message(&SendXboxMessageInput {
                sender_profile_id: Some(host.id.clone()),
                sender_gamertag: host.gamertag.clone(),
                recipient_profile_id: recipient_id,
                recipient_gamertag: recipient_gt.to_string(),
                subject: format!("Convite: {game_title}"),
                body: format!(
                    "{} convidou voce para {game_title} (Codigo: {join_code}).",
                    host.gamertag
                ),
                message_type: XboxMessageType::PartyInvite,
            }) {
                Ok(msg) => HttpResponse::json(
                    201,
                    "Created",
                    &serde_json::json!({
                        "ok": true,
                        "invite": msg,
                        "toast": format!("Convite enviado para {}", recipient_gt),
                    }),
                ),
                Err(err) => HttpResponse::error(400, "Bad Request", &err.to_string()),
            }
        }

        ("POST", "/api/v1/console/achievements/unlock") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido para conquista");
            };
            let xuid_q = payload.get("xuid").and_then(|v| v.as_str());
            let Some(profile) = resolve_console_profile(&live_repo, xuid_q) else {
                return HttpResponse::error(404, "Not Found", "perfil não encontrado");
            };
            let title_id_raw = payload
                .get("titleIdHex")
                .and_then(|v| v.as_str())
                .unwrap_or("00000000");
            let Ok(title_id_hex) = validate_xbox_title_id(title_id_raw) else {
                return HttpResponse::error(400, "Bad Request", "titleIdHex inválido");
            };
            let title_name = payload
                .get("titleName")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Titulo Xbox 360");
            let achievement_id = payload
                .get("achievementId")
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            let name = payload
                .get("name")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Conquista Xbox 360");
            let description = payload
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let gamerscore = payload
                .get("gamerscore")
                .and_then(|v| v.as_i64())
                .unwrap_or(0)
                .clamp(0, 1000);

            match live_repo.upsert_profile_achievement(&UpsertXboxAchievementInput {
                profile_id: profile.id.clone(),
                title_id_hex,
                title_name: title_name.to_string(),
                achievement_id,
                name: name.to_string(),
                description: description.to_string(),
                locked_description: description.to_string(),
                gamerscore,
                is_secret: false,
                is_unlocked: true,
                unlocked_at: None,
                icon_path: None,
                origin: XboxAchievementOrigin::Emulator,
                rarity_label: None,
            }) {
                Ok((record, newly_unlocked)) => {
                    let total_gs = live_repo
                        .recompute_profile_gamerscore(&profile.id)
                        .unwrap_or(profile.gamerscore);
                    HttpResponse::ok_json(&serde_json::json!({
                        "ok": true,
                        "newlyUnlocked": newly_unlocked,
                        "gamerscore": total_gs,
                        "achievement": record,
                        "toast": format!("Conquista desbloqueada: {} ({}G)", name, gamerscore),
                    }))
                }
                Err(err) => HttpResponse::error(400, "Bad Request", &err.to_string()),
            }
        }

        ("POST", "/api/v1/console/presence") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido para presença");
            };
            let xuid_q = payload.get("xuid").and_then(|v| v.as_str());
            let Some(profile) = resolve_console_profile(&live_repo, xuid_q) else {
                return HttpResponse::error(404, "Not Found", "perfil não encontrado");
            };
            let state_raw = payload
                .get("presenceState")
                .and_then(|v| v.as_str())
                .unwrap_or("online");
            let state = match state_raw.trim() {
                "in_game" => XboxPresenceState::Playing,
                other => XboxPresenceState::parse(other).unwrap_or(XboxPresenceState::Online),
            };
            let activity_owned = match (
                payload
                    .get("activityText")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty()),
                payload
                    .get("titleName")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty()),
            ) {
                (Some(act), _) => act.to_string(),
                (None, Some(title)) => format!("Jogando {title}"),
                (None, None) => "Dashboard Xbox 360".to_string(),
            };
            match live_repo.set_presence_state(&profile.id, state, &activity_owned) {
                Ok(updated) => HttpResponse::ok_json(&serde_json::json!({
                    "ok": true,
                    "xuid": updated.xuid,
                    "presenceState": updated.presence_state,
                    "activityText": updated.presence_activity_text,
                })),
                Err(err) => HttpResponse::error(400, "Bad Request", &err.to_string()),
            }
        }

        ("GET", "/api/v1/console/notifications") => {
            let xuid_q = req.query_param("xuid");
            let Some(profile) = resolve_console_profile(&live_repo, xuid_q.as_deref()) else {
                return HttpResponse::ok_json(&serde_json::json!({ "notifications": [] }));
            };
            let mut notifications = Vec::<serde_json::Value>::new();

            // 1. Incoming pending friend requests
            let requests = connected_repo
                .list_friend_requests(&profile.id)
                .unwrap_or_default();
            for req_rec in requests
                .iter()
                .filter(|r| r.status == "pending" && r.recipient_profile_id == profile.id)
                .take(2)
            {
                notifications.push(serde_json::json!({
                    "id": format!("freq:{}", req_rec.id),
                    "category": "friend_request",
                    "notifyType": 0,
                    "text": format!("Pedido de amizade: {}", req_rec.sender_gamertag),
                }));
            }

            // 2. Unread messages and game/party invites
            let messages = live_repo.list_messages(&profile.id).unwrap_or_default();
            for m in messages
                .iter()
                .filter(|m| !m.is_read && m.recipient_profile_id == profile.id)
                .take(3)
            {
                let is_invite = matches!(
                    m.message_type,
                    XboxMessageType::GameInvite | XboxMessageType::PartyInvite
                );
                notifications.push(serde_json::json!({
                    "id": format!("{}:{}", if is_invite { "invite" } else { "msg" }, m.id),
                    "category": if is_invite { "invite" } else { "message" },
                    "notifyType": if is_invite { 2 } else { 3 },
                    "text": if is_invite {
                        format!("Convite de {}: {}", m.sender_gamertag, m.subject)
                    } else {
                        format!("Mensagem de {}: {}", m.sender_gamertag, m.subject)
                    },
                }));
            }

            // 3. Online friends
            let friends = live_repo.list_friends(&profile.id).unwrap_or_default();
            for f in friends
                .iter()
                .filter(|f| f.presence_state.as_str() != "offline")
                .take(2)
            {
                let act = if f.current_activity.trim().is_empty() {
                    "Online no Universal Live".to_string()
                } else {
                    f.current_activity.clone()
                };
                notifications.push(serde_json::json!({
                    "id": format!("friend_online:{}:{}", f.friend_xuid, f.presence_state.as_str()),
                    "category": "friend_online",
                    "notifyType": 1,
                    "text": format!("{} esta online - {}", f.friend_gamertag, act),
                }));
            }

            // 4. Recently unlocked emulator achievements
            let achievements = live_repo
                .list_profile_achievements(&profile.id, None)
                .unwrap_or_default();
            for ach in achievements
                .iter()
                .filter(|a| a.is_unlocked && a.origin == XboxAchievementOrigin::Emulator)
                .take(1)
            {
                notifications.push(serde_json::json!({
                    "id": format!("ach:{}", ach.id),
                    "category": "achievement",
                    "notifyType": 27,
                    "text": format!("Conquista: {} ({}G)", ach.name, ach.gamerscore),
                }));
            }

            // 5. Completed/installed Marketplace downloads
            let downloads = connected_repo
                .list_downloads(Some(&profile.id))
                .unwrap_or_default();
            for dl in downloads
                .iter()
                .filter(|d| matches!(d.status, DownloadStatus::Completed | DownloadStatus::Installed))
                .take(1)
            {
                notifications.push(serde_json::json!({
                    "id": format!("dl:{}:{}", dl.id, dl.status.as_str()),
                    "category": "download",
                    "notifyType": 12,
                    "text": format!("Download concluido: {}", dl.title),
                }));
            }

            // 6. Available catalog updates (unacquired TitleUpdate / SystemContent)
            let catalog = connected_repo
                .list_marketplace_items(Some(&profile.id), None, None)
                .unwrap_or_default();
            if let Some(upd) = catalog.iter().find(|it| {
                !it.owned_by_active_profile
                    && matches!(
                        it.content_type,
                        MarketplaceContentType::TitleUpdate | MarketplaceContentType::SystemContent
                    )
            }) {
                notifications.push(serde_json::json!({
                    "id": format!("upd:{}:{}", upd.slug, upd.version),
                    "category": "update",
                    "notifyType": 12,
                    "text": format!("Atualizacao disponivel: {} v{}", upd.title, upd.version),
                }));
            }

            HttpResponse::ok_json(&serde_json::json!({
                "xuid": profile.xuid,
                "notifications": notifications,
            }))
        }

        ("POST", "/api/v1/console/xhttp-log") => {
            let payload = serde_json::from_slice::<serde_json::Value>(&req.body).ok();
            let host = payload
                .as_ref()
                .and_then(|v| v.get("host").and_then(|s| s.as_str()))
                .unwrap_or("unknown");
            let url_path = payload
                .as_ref()
                .and_then(|v| v.get("path").and_then(|s| s.as_str()))
                .unwrap_or("/");
            HttpResponse::ok_json(&serde_json::json!({
                "ok": true,
                "interceptedHost": host,
                "interceptedPath": url_path,
                "redirectedToLocalHub": true,
                "officialMicrosoftContacted": false,
            }))
        }

        ("GET", "/health") => {
            let profiles = live_repo.list_profiles().unwrap_or_default();
            let active = profiles
                .iter()
                .find(|p| p.is_active)
                .or_else(|| profiles.first());
            HttpResponse::ok_json(&serde_json::json!({
                "status": "ok",
                "service": "universal-xbox-live",
                "version": env!("CARGO_PKG_VERSION"),
                "bind": format!("127.0.0.1:{port}"),
                "port": port,
                "profilesCount": profiles.len(),
                "activeProfile": active.map(|p| serde_json::json!({
                    "id": p.id,
                    "xuid": p.xuid,
                    "gamertag": p.gamertag,
                    "gamerscore": p.gamerscore,
                    "presenceState": p.presence_state,
                    "subscriptionState": p.subscription_state,
                })),
                "officialMicrosoftLive": false,
            }))
        }

        ("GET", "/api/v1/auth/verify") => {
            let token = req
                .header("authorization")
                .and_then(|v| v.strip_prefix("Bearer ").or_else(|| v.strip_prefix("bearer ")))
                .map(str::trim);
            let Some(tok) = token.filter(|t| !t.is_empty()) else {
                return HttpResponse::error(
                    401,
                    "Unauthorized",
                    "Header 'Authorization: Bearer <token>' ausente",
                );
            };
            match connected_repo.verify_bearer_token(tok) {
                Ok(Some(session)) => {
                    let prof = live_repo.get_profile(&session.profile_id).ok();
                    HttpResponse::ok_json(&serde_json::json!({
                        "valid": true,
                        "session": session,
                        "profile": prof.map(|p| serde_json::json!({
                            "id": p.id,
                            "xuid": p.xuid,
                            "gamertag": p.gamertag,
                        })),
                    }))
                }
                Ok(None) => HttpResponse::error(
                    401,
                    "Unauthorized",
                    "Token Bearer inválido, revogado ou expirado",
                ),
                Err(err) => HttpResponse::error(500, "Internal Server Error", &err.to_string()),
            }
        }

        ("GET", "/api/v1/profiles") => match live_repo.list_profiles() {
            Ok(profiles) => HttpResponse::ok_json(&serde_json::json!({ "profiles": profiles })),
            Err(err) => HttpResponse::error(500, "Internal Server Error", &err.to_string()),
        },

        ("GET", "/api/v1/presence") => {
            let profiles = live_repo.list_profiles().unwrap_or_default();
            let entries: Vec<serde_json::Value> = profiles
                .into_iter()
                .map(|p| {
                    serde_json::json!({
                        "profileId": p.id,
                        "xuid": p.xuid,
                        "gamertag": p.gamertag,
                        "presenceState": p.presence_state,
                        "activityText": p.presence_activity_text,
                        "subscriptionState": p.subscription_state,
                    })
                })
                .collect();
            HttpResponse::ok_json(&serde_json::json!({ "presence": entries }))
        }

        ("GET", "/api/v1/achievements/compare") => {
            let Some(a_key) = req.query_param("a") else {
                return HttpResponse::error(400, "Bad Request", "parâmetro 'a' obrigatório");
            };
            let Some(b_key) = req.query_param("b") else {
                return HttpResponse::error(400, "Bad Request", "parâmetro 'b' obrigatório");
            };
            let profiles = live_repo.list_profiles().unwrap_or_default();
            let resolve = |k: &str| {
                profiles
                    .iter()
                    .find(|p| p.id == k || p.xuid.eq_ignore_ascii_case(k))
                    .map(|p| p.id.clone())
            };
            let (Some(a_id), Some(b_id)) = (resolve(&a_key), resolve(&b_key)) else {
                return HttpResponse::error(404, "Not Found", "perfil para comparação não encontrado");
            };
            match connected_repo.compare_profile_achievements(&a_id, &b_id) {
                Ok(cmp) => HttpResponse::ok_json(&serde_json::to_value(cmp).unwrap_or_default()),
                Err(err) => HttpResponse::error(500, "Internal Server Error", &err.to_string()),
            }
        }

        ("GET", "/api/v1/marketplace/catalog") => {
            let active_id = live_repo
                .get_active_profile()
                .ok()
                .flatten()
                .map(|p| p.id);
            match connected_repo.list_marketplace_items(active_id.as_deref(), None, None) {
                Ok(items) => HttpResponse::ok_json(&serde_json::json!({ "items": items })),
                Err(err) => HttpResponse::error(500, "Internal Server Error", &err.to_string()),
            }
        }

        // Xenia Canary Netplay (`Xenia-WebServices`-compatible) Bridge Routes
        ("GET", "/players") => {
            let profiles = live_repo.list_profiles().unwrap_or_default();
            let players: Vec<serde_json::Value> = profiles
                .into_iter()
                .map(|p| {
                    serde_json::json!({
                        "xuid": p.xuid,
                        "gamertag": p.gamertag,
                        "presence": p.presence_state,
                        "gamerscore": p.gamerscore,
                    })
                })
                .collect();
            HttpResponse::ok_json(&serde_json::json!(players))
        }

        ("GET", "/sessions") => {
            let sessions = live_repo.list_sessions().unwrap_or_default();
            HttpResponse::ok_json(&serde_json::json!(sessions))
        }

        ("POST", "/sessions") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido para POST /sessions");
            };
            let game_title = payload
                .get("gameTitle")
                .or_else(|| payload.get("title"))
                .and_then(|v| v.as_str())
                .unwrap_or("Sessão Xenia Netplay")
                .to_string();
            let host = payload
                .get("hostXuid")
                .and_then(|v| v.as_str())
                .and_then(|x| live_repo.get_profile_by_xuid(x).ok().flatten())
                .or_else(|| live_repo.get_active_profile().ok().flatten());
            let Some(host_profile) = host else {
                return HttpResponse::error(
                    404,
                    "Not Found",
                    "nenhum perfil Xbox Live disponível para hospedar sessão",
                );
            };
            let max_players = payload
                .get("maxPlayers")
                .and_then(|v| v.as_i64())
                .unwrap_or(8);
            let title_id_hex = payload
                .get("titleIdHex")
                .and_then(|v| v.as_str())
                .map(str::to_string);
            let input = CreateXboxSessionInput {
                host_profile_id: host_profile.id.clone(),
                title_id_hex,
                game_title,
                session_mode: XboxSessionMode::NetplayApi,
                max_players,
                join_code: format!(
                    "NP-{}",
                    uuid::Uuid::new_v4().simple().to_string()[..6].to_uppercase()
                ),
                endpoint_hint: format!("http://127.0.0.1:{port}"),
                participants: vec![host_profile.gamertag],
                notes: "Sessão criada via ponte HTTP Netplay local".to_string(),
            };
            match live_repo.create_session(&input) {
                Ok(sess) => HttpResponse::json(
                    201,
                    "Created",
                    &serde_json::to_value(sess).unwrap_or_default(),
                ),
                Err(err) => HttpResponse::error(400, "Bad Request", &err.to_string()),
            }
        }

        // Dynamic path routes
        _ => dispatch_dynamic_route(req, &live_repo, &connected_repo),
    }
}

fn dispatch_dynamic_route(
    req: &ParsedRequest,
    live_repo: &XboxLiveRepository,
    connected_repo: &XboxConnectedRepository,
) -> HttpResponse {
    if matches!(req.method.as_str(), "GET" | "HEAD") {
        // GET/HEAD /api/v1/marketplace/files/<slug> with full HTTP Range: bytes=<start>-[<end>] support
        if let Some(slug) = req.path.strip_prefix("/api/v1/marketplace/files/") {
            let clean_slug = slug.trim_matches('/');
            let Some((filename, bytes)) = build_hub_catalog_payload(clean_slug) else {
                return HttpResponse::error(404, "Not Found", "arquivo de catálogo não encontrado");
            };
            let total_len = bytes.len();
            let digest = sha256_hex(&bytes);
            let head_only = req.method == "HEAD";

            if let Some(range_hdr) = req.header("range") {
                if let Some((start, end_inclusive)) = parse_single_byte_range(range_hdr, total_len)
                {
                    let slice = bytes[start..=end_inclusive].to_vec();
                    return HttpResponse {
                        status: 206,
                        reason: "Partial Content",
                        content_type: "application/octet-stream",
                        extra_headers: vec![
                            ("Accept-Ranges".to_string(), "bytes".to_string()),
                            (
                                "Content-Range".to_string(),
                                format!("bytes {start}-{end_inclusive}/{total_len}"),
                            ),
                            ("X-Content-SHA256".to_string(), digest),
                            (
                                "Content-Disposition".to_string(),
                                format!("attachment; filename=\"{filename}\""),
                            ),
                        ],
                        body: slice,
                        head_only,
                    };
                }
                return HttpResponse::error(
                    416,
                    "Range Not Satisfiable",
                    "faixa de bytes solicitada fora do tamanho do arquivo",
                );
            }

            return HttpResponse {
                status: 200,
                reason: "OK",
                content_type: "application/octet-stream",
                extra_headers: vec![
                    ("Accept-Ranges".to_string(), "bytes".to_string()),
                    ("X-Content-SHA256".to_string(), digest),
                    (
                        "Content-Disposition".to_string(),
                        format!("attachment; filename=\"{filename}\""),
                    ),
                ],
                body: bytes,
                head_only,
            };
        }
    }

    if req.method == "GET" {
        if let Some(rest) = req.path.strip_prefix("/api/v1/profiles/") {
            if let Some(xuid) = rest.strip_suffix("/avatar") {
                let Ok(Some(prof)) = live_repo.get_profile_by_xuid(xuid) else {
                    return HttpResponse::error(404, "Not Found", "perfil não encontrado");
                };
                return match connected_repo.get_or_default_avatar(
                    &prof.id,
                    prof.avatar_asset_pack_detected,
                    None,
                ) {
                    Ok(av) => HttpResponse::ok_json(&serde_json::to_value(av).unwrap_or_default()),
                    Err(e) => HttpResponse::error(500, "Internal Server Error", &e.to_string()),
                };
            }
            let xuid = rest.trim_matches('/');
            return match live_repo.get_profile_by_xuid(xuid) {
                Ok(Some(prof)) => {
                    HttpResponse::ok_json(&serde_json::to_value(prof).unwrap_or_default())
                }
                Ok(None) => HttpResponse::error(404, "Not Found", "perfil não encontrado"),
                Err(e) => HttpResponse::error(400, "Bad Request", &e.to_string()),
            };
        }

        if let Some(xuid) = req.path.strip_prefix("/api/v1/friends/") {
            let Ok(Some(prof)) = live_repo.get_profile_by_xuid(xuid.trim_matches('/')) else {
                return HttpResponse::error(404, "Not Found", "perfil não encontrado");
            };
            let friends = live_repo.list_friends(&prof.id).unwrap_or_default();
            let requests = connected_repo
                .list_friend_requests(&prof.id)
                .unwrap_or_default();
            return HttpResponse::ok_json(&serde_json::json!({
                "xuid": prof.xuid,
                "friends": friends,
                "requests": requests,
            }));
        }

        if let Some(xuid) = req.path.strip_prefix("/api/v1/achievements/") {
            let Ok(Some(prof)) = live_repo.get_profile_by_xuid(xuid.trim_matches('/')) else {
                return HttpResponse::error(404, "Not Found", "perfil não encontrado");
            };
            let titles = live_repo.list_profile_titles(&prof.id).unwrap_or_default();
            let achievements = live_repo
                .list_profile_achievements(&prof.id, None)
                .unwrap_or_default();
            return HttpResponse::ok_json(&serde_json::json!({
                "xuid": prof.xuid,
                "gamertag": prof.gamertag,
                "gamerscore": prof.gamerscore,
                "titles": titles,
                "achievements": achievements,
            }));
        }
    }

    HttpResponse::error(404, "Not Found", "endpoint não encontrado na API local do Hub")
}

fn parse_single_byte_range(header: &str, total_len: usize) -> Option<(usize, usize)> {
    if total_len == 0 {
        return None;
    }
    let spec = header.trim().strip_prefix("bytes=")?;
    let first = spec.split(',').next()?.trim();
    let (start_s, end_s) = first.split_once('-')?;
    let start: usize = start_s.trim().parse().ok()?;
    if start >= total_len {
        return None;
    }
    let end = if end_s.trim().is_empty() {
        total_len - 1
    } else {
        end_s.trim().parse::<usize>().ok()?.min(total_len - 1)
    };
    if end < start {
        return None;
    }
    Some((start, end))
}

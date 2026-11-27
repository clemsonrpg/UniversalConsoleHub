use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;

use crate::domain::error::DomainError;
use crate::domain::xbox_connected::NetworkLayerKind;
use crate::domain::xbox_live::XboxSessionMode;
use crate::infrastructure::db::manager::DatabaseManager;
use crate::infrastructure::db::xbox_connected_repo::{
    build_hub_catalog_payload, sha256_hex, XboxConnectedRepository,
};
use crate::infrastructure::db::xbox_live_repo::{CreateXboxSessionInput, XboxLiveRepository};

pub const DEFAULT_XBOX_LIVE_HTTP_PORT: u16 = 36090;
const MAX_HTTP_HEADER_BYTES: usize = 64 * 1024;
const MAX_HTTP_BODY_BYTES: usize = 256 * 1024;
const CONNECTION_IO_TIMEOUT: Duration = Duration::from_secs(5);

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
                run_accept_loop(listener, db, inner_bg, shutdown_rx).await;
            });
        } else {
            std::thread::Builder::new()
                .name("uch-xbox-live-http".to_string())
                .spawn(move || {
                    let rt = match tokio::runtime::Builder::new_current_thread()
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
                        run_accept_loop(listener, db, inner_bg, shutdown_rx).await;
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
                        tokio::spawn(async move {
                            let _ = handle_connection(stream, db_conn, port).await;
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
) -> Result<(), std::io::Error> {
    let started = Instant::now();
    let Some(req) = read_http_request(&mut stream).await else {
        return Ok(());
    };

    let method = req.method.clone();
    let path = req.path.clone();
    let resp = dispatch_request(&req, &db, port);
    let status = resp.status;
    let latency_ms = started.elapsed().as_millis() as i64;

    let bytes = resp.to_bytes();
    let _ = tokio::time::timeout(CONNECTION_IO_TIMEOUT, stream.write_all(&bytes)).await;
    let _ = stream.shutdown().await;

    // Persist audit log for real HTTP traffic
    let connected_repo = XboxConnectedRepository::new(db);
    let outcome = if status < 400 { "ok" } else { "error" };
    let _ = connected_repo.record_network_log(
        NetworkLayerKind::HubLocalApi,
        &method,
        &path,
        Some(i64::from(status)),
        Some(latency_ms),
        outcome,
        &format!("HTTP {status} em 127.0.0.1:{port}"),
    );

    Ok(())
}

fn dispatch_request(req: &ParsedRequest, db: &DatabaseManager, port: u16) -> HttpResponse {
    let live_repo = XboxLiveRepository::new(db.clone());
    let connected_repo = XboxConnectedRepository::new(db.clone());

    match (req.method.as_str(), req.path.as_str()) {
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

use std::io::{Read, Write};
use std::net::{
    Ipv4Addr, SocketAddr, SocketAddrV4, TcpStream as StdTcpStream, UdpSocket as StdUdpSocket,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::{Duration as ChronoDuration, Utc};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use uuid::Uuid;

use crate::domain::error::DomainError;
use crate::domain::player::now_utc_rfc3339;
use crate::domain::xbox_connected::NetworkLayerKind;
use crate::domain::xbox_lan::{
    constant_time_eq, derive_pair_shared_secret, sha256_bytes_hex, sign_lan_request,
    LanPeerAuthMaterial, LanSessionParticipant, LanTrustStatus, LAN_MULTICAST_GROUP,
    LAN_REPLAY_WINDOW_SECS,
};
use crate::infrastructure::db::manager::DatabaseManager;
use crate::infrastructure::db::xbox_connected_repo::XboxConnectedRepository;
use crate::infrastructure::db::xbox_lan_repo::{
    DiscoveredPeerInput, RecordRemoteMessageInput, UpsertLanInviteInput, UpsertLanSessionInput,
    UpsertRemoteFriendRequestInput, XboxLanRepository,
};
use crate::infrastructure::db::xbox_live_repo::XboxLiveRepository;

const MAX_LAN_HEADER_BYTES: usize = 32 * 1024;
const MAX_LAN_BODY_BYTES: usize = 256 * 1024;
const LAN_IO_TIMEOUT: Duration = Duration::from_secs(4);
const BEACON_INTERVAL_MS: u64 = 3000;
const PEER_STALE_SECS: i64 = 18;
const SESSION_STALE_SECS: i64 = 45;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct DiscoveryBeacon {
    magic: String,
    protocol_version: u8,
    kind: String, // "announce" | "goodbye"
    installation_id: String,
    display_name: String,
    identity_fingerprint: String,
    lan_http_port: u16,
    system_link_port: u16,
    active_profile_xuid: String,
    active_gamertag: String,
    active_gamerscore: i64,
    presence_state: String,
    current_title_id_hex: Option<String>,
    current_game_title: String,
    timestamp_unix: i64,
}

struct LanRuntimeInner {
    http_addr: SocketAddr,
    discovery_port: u16,
    http_running: AtomicBool,
    discovery_running: AtomicBool,
    shutdown_flag: AtomicBool,
    http_shutdown_tx: std::sync::Mutex<Option<oneshot::Sender<()>>>,
}

/// Real LAN peer-to-peer network runtime:
/// 1) UDP multicast (`239.255.36.92:<discovery_port>`) + controlled subnet broadcast discovery
/// 2) Authenticated LAN HTTP/1.1 peer sync server (`0.0.0.0:<lan_http_port>`) strictly separated
///    from the local loopback Xenia console bridge (`127.0.0.1:36090`).
#[derive(Clone)]
pub struct XboxLanNetworkRuntime {
    inner: Arc<LanRuntimeInner>,
    db: DatabaseManager,
}

impl XboxLanNetworkRuntime {
    pub fn start(db: DatabaseManager) -> Result<Self, DomainError> {
        let lan_repo = XboxLanRepository::new(db.clone());
        let identity = lan_repo.get_or_init_identity()?;

        let std_listener = std::net::TcpListener::bind(("0.0.0.0", identity.lan_http_port))
            .or_else(|_| std::net::TcpListener::bind(("0.0.0.0", 0)))
            .map_err(|e| {
                DomainError::Io(format!("falha ao vincular servidor LAN peer TCP: {e}"))
            })?;
        std_listener
            .set_nonblocking(true)
            .map_err(|e| DomainError::Io(format!("falha set_nonblocking LAN TCP: {e}")))?;
        let http_addr = std_listener
            .local_addr()
            .map_err(|e| DomainError::Io(format!("falha local_addr LAN TCP: {e}")))?;

        if http_addr.port() != identity.lan_http_port {
            let _ = lan_repo.update_bound_lan_http_port(http_addr.port());
        }

        let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
        let inner = Arc::new(LanRuntimeInner {
            http_addr,
            discovery_port: identity.discovery_port,
            http_running: AtomicBool::new(true),
            discovery_running: AtomicBool::new(false),
            shutdown_flag: AtomicBool::new(false),
            http_shutdown_tx: std::sync::Mutex::new(Some(shutdown_tx)),
        });

        // 1) Spawn LAN Peer HTTP/1.1 server
        let inner_http = Arc::clone(&inner);
        let db_http = db.clone();
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            let listener = TcpListener::from_std(std_listener)
                .map_err(|e| DomainError::Io(format!("falha TcpListener::from_std LAN: {e}")))?;
            handle.spawn(async move {
                run_lan_http_accept_loop(listener, db_http, inner_http, shutdown_rx).await;
            });
        } else {
            std::thread::Builder::new()
                .name("uch-lan-http".to_string())
                .spawn(move || {
                    let Ok(rt) = tokio::runtime::Builder::new_multi_thread()
                        .worker_threads(2)
                        .enable_all()
                        .build()
                    else {
                        inner_http.http_running.store(false, Ordering::Release);
                        return;
                    };
                    rt.block_on(async move {
                        let Ok(listener) = TcpListener::from_std(std_listener) else {
                            inner_http.http_running.store(false, Ordering::Release);
                            return;
                        };
                        run_lan_http_accept_loop(listener, db_http, inner_http, shutdown_rx).await;
                    });
                })
                .map_err(|e| DomainError::Io(format!("falha thread uch-lan-http: {e}")))?;
        }

        // 2) Spawn UDP Multicast + Broadcast Discovery thread (with SO_REUSEADDR for multi-instance support)
        let inner_disc = Arc::clone(&inner);
        let db_disc = db.clone();
        let _ = std::thread::Builder::new()
            .name("uch-lan-discovery".to_string())
            .spawn(move || {
                run_lan_discovery_loop(db_disc, inner_disc);
            });

        Ok(Self { inner, db })
    }

    pub fn lan_http_port(&self) -> u16 {
        self.inner.http_addr.port()
    }

    pub fn discovery_port(&self) -> u16 {
        self.inner.discovery_port
    }

    pub fn is_http_running(&self) -> bool {
        self.inner.http_running.load(Ordering::Acquire)
    }

    pub fn is_discovery_running(&self) -> bool {
        self.inner.discovery_running.load(Ordering::Acquire)
    }

    pub fn broadcast_beacon_now(&self, kind: &str) {
        let _ = send_discovery_beacon_once(
            &self.db,
            self.inner.discovery_port,
            self.lan_http_port(),
            kind,
        );
    }

    pub fn shutdown(&self) {
        if !self.inner.shutdown_flag.swap(true, Ordering::AcqRel) {
            let _ = send_discovery_beacon_once(
                &self.db,
                self.inner.discovery_port,
                self.lan_http_port(),
                "goodbye",
            );
        }
        self.inner.http_running.store(false, Ordering::Release);
        self.inner.discovery_running.store(false, Ordering::Release);
        if let Ok(mut guard) = self.inner.http_shutdown_tx.lock() {
            if let Some(tx) = guard.take() {
                let _ = tx.send(());
            }
        }
    }
}

/// Creates a reusable UDP socket bound to `0.0.0.0:<port>` with `SO_REUSEADDR` enabled so
/// multiple Hub instances (same PC or multiple LAN PCs) can all receive discovery multicast packets.
fn bind_reusable_udp_socket(port: u16) -> std::io::Result<StdUdpSocket> {
    #[cfg(windows)]
    {
        use std::os::windows::io::FromRawSocket;
        const AF_INET: i32 = 2;
        const SOCK_DGRAM: i32 = 2;
        const IPPROTO_UDP: i32 = 17;
        const SOL_SOCKET: i32 = 0xFFFF;
        const SO_REUSEADDR: i32 = 0x0004;
        const INVALID_SOCKET: usize = !0usize;

        #[repr(C)]
        struct SockAddrIn {
            sin_family: u16,
            sin_port: u16,
            sin_addr: u32,
            sin_zero: [u8; 8],
        }

        #[link(name = "ws2_32")]
        extern "system" {
            fn socket(af: i32, sock_type: i32, protocol: i32) -> usize;
            fn setsockopt(
                s: usize,
                level: i32,
                optname: i32,
                optval: *const u8,
                optlen: i32,
            ) -> i32;
            fn bind(s: usize, name: *const SockAddrIn, namelen: i32) -> i32;
            fn closesocket(s: usize) -> i32;
        }

        // Ensure Winsock is initialized via a temporary std socket first.
        let _init = StdUdpSocket::bind("127.0.0.1:0");

        // SAFETY: Standard Winsock2 UDP socket creation + SO_REUSEADDR + bind; transferred to std::net::UdpSocket.
        unsafe {
            let raw = socket(AF_INET, SOCK_DGRAM, IPPROTO_UDP);
            if raw == INVALID_SOCKET {
                return StdUdpSocket::bind(("0.0.0.0", port));
            }
            let one: i32 = 1;
            let _ = setsockopt(
                raw,
                SOL_SOCKET,
                SO_REUSEADDR,
                (&one as *const i32).cast::<u8>(),
                std::mem::size_of::<i32>() as i32,
            );
            let addr = SockAddrIn {
                sin_family: AF_INET as u16,
                sin_port: port.to_be(),
                sin_addr: 0,
                sin_zero: [0; 8],
            };
            if bind(raw, &addr, std::mem::size_of::<SockAddrIn>() as i32) != 0 {
                let err = std::io::Error::last_os_error();
                let _ = closesocket(raw);
                return Err(err);
            }
            Ok(StdUdpSocket::from_raw_socket(raw as u64))
        }
    }

    #[cfg(not(windows))]
    {
        StdUdpSocket::bind(("0.0.0.0", port))
    }
}

fn build_local_beacon(
    db: &DatabaseManager,
    lan_http_port: u16,
    kind: &str,
) -> Option<DiscoveryBeacon> {
    let lan_repo = XboxLanRepository::new(db.clone());
    let live_repo = XboxLiveRepository::new(db.clone());
    let identity = lan_repo.get_or_init_identity().ok()?;
    if !identity.lan_enabled {
        return None;
    }
    let profiles = live_repo.list_profiles().unwrap_or_default();
    let active = profiles
        .iter()
        .find(|p| p.is_active)
        .or_else(|| profiles.iter().find(|p| p.is_primary))
        .or_else(|| profiles.first());

    let (xuid, gamertag, gamerscore, presence, game_title) = match active {
        Some(p) => (
            p.xuid.clone(),
            p.gamertag.clone(),
            p.gamerscore,
            p.presence_state.as_str().to_string(),
            p.presence_activity_text.clone(),
        ),
        None => (
            String::new(),
            String::new(),
            0,
            "online".to_string(),
            String::new(),
        ),
    };

    let open_title_id = lan_repo
        .list_lan_sessions()
        .unwrap_or_default()
        .into_iter()
        .find(|s| s.host_installation_id == identity.installation_id && s.status != "closed")
        .and_then(|s| s.title_id_hex);

    Some(DiscoveryBeacon {
        magic: "UCH-LAN-V1".to_string(),
        protocol_version: 1,
        kind: kind.to_string(),
        installation_id: identity.installation_id,
        display_name: identity.display_name,
        identity_fingerprint: identity.identity_fingerprint,
        lan_http_port,
        system_link_port: identity.system_link_port,
        active_profile_xuid: xuid,
        active_gamertag: gamertag,
        active_gamerscore: gamerscore,
        presence_state: presence,
        current_title_id_hex: open_title_id,
        current_game_title: game_title,
        timestamp_unix: Utc::now().timestamp(),
    })
}

fn send_discovery_beacon_once(
    db: &DatabaseManager,
    discovery_port: u16,
    lan_http_port: u16,
    kind: &str,
) -> std::io::Result<()> {
    let Some(beacon) = build_local_beacon(db, lan_http_port, kind) else {
        return Ok(());
    };
    let payload = serde_json::to_vec(&beacon).unwrap_or_default();
    if payload.is_empty() {
        return Ok(());
    }
    let tx = StdUdpSocket::bind("0.0.0.0:0")?;
    let _ = tx.set_broadcast(true);
    let _ = tx.set_multicast_loop_v4(true);
    let _ = tx.set_multicast_ttl_v4(2);

    if let Ok(mcast_ip) = LAN_MULTICAST_GROUP.parse::<Ipv4Addr>() {
        let _ = tx.send_to(&payload, SocketAddrV4::new(mcast_ip, discovery_port));
    }
    let _ = tx.send_to(
        &payload,
        SocketAddrV4::new(Ipv4Addr::BROADCAST, discovery_port),
    );
    let _ = tx.send_to(
        &payload,
        SocketAddrV4::new(Ipv4Addr::LOCALHOST, discovery_port),
    );
    Ok(())
}

fn run_lan_discovery_loop(db: DatabaseManager, inner: Arc<LanRuntimeInner>) {
    let lan_repo = XboxLanRepository::new(db.clone());
    let rx_socket = match bind_reusable_udp_socket(inner.discovery_port) {
        Ok(s) => s,
        Err(_) => {
            inner.discovery_running.store(false, Ordering::Release);
            return;
        }
    };
    let _ = rx_socket.set_read_timeout(Some(Duration::from_millis(350)));
    if let Ok(mcast_ip) = LAN_MULTICAST_GROUP.parse::<Ipv4Addr>() {
        let _ = rx_socket.join_multicast_v4(&mcast_ip, &Ipv4Addr::UNSPECIFIED);
        let _ = rx_socket.set_multicast_loop_v4(true);
    }

    inner.discovery_running.store(true, Ordering::Release);
    let mut last_announce = Instant::now() - Duration::from_secs(10);
    let mut last_sweep = Instant::now();
    let mut buf = [0u8; 4096];

    while !inner.shutdown_flag.load(Ordering::Acquire) {
        if last_announce.elapsed() >= Duration::from_millis(BEACON_INTERVAL_MS) {
            let _ = send_discovery_beacon_once(
                &db,
                inner.discovery_port,
                inner.http_addr.port(),
                "announce",
            );
            last_announce = Instant::now();
        }

        if last_sweep.elapsed() >= Duration::from_secs(6) {
            if let Ok(id) = lan_repo.get_or_init_identity() {
                let _ = lan_repo.sweep_stale_peers_and_sessions(
                    PEER_STALE_SECS,
                    SESSION_STALE_SECS,
                    &id.installation_id,
                );
            }
            last_sweep = Instant::now();
        }

        match rx_socket.recv_from(&mut buf) {
            Ok((len, src_addr)) => {
                if len == 0 || len > buf.len() {
                    continue;
                }
                let Ok(beacon) = serde_json::from_slice::<DiscoveryBeacon>(&buf[..len]) else {
                    continue;
                };
                if beacon.magic != "UCH-LAN-V1" || beacon.protocol_version != 1 {
                    continue;
                }
                let Ok(my_id) = lan_repo.get_or_init_identity() else {
                    continue;
                };
                if beacon.installation_id == my_id.installation_id {
                    continue;
                }
                if (Utc::now().timestamp() - beacon.timestamp_unix).abs() > LAN_REPLAY_WINDOW_SECS {
                    continue;
                }
                if beacon.kind == "goodbye" {
                    let _ = lan_repo.mark_peer_offline(&beacon.installation_id);
                    continue;
                }
                let sender_ip = src_addr.ip().to_string();
                let _ = lan_repo.upsert_discovered_peer(DiscoveredPeerInput {
                    installation_id: beacon.installation_id,
                    display_name: beacon.display_name,
                    identity_fingerprint: beacon.identity_fingerprint,
                    last_ip: sender_ip,
                    lan_http_port: beacon.lan_http_port,
                    system_link_port: beacon.system_link_port,
                    active_profile_xuid: beacon.active_profile_xuid,
                    active_gamertag: beacon.active_gamertag,
                    active_gamerscore: beacon.active_gamerscore,
                    presence_state: beacon.presence_state,
                    current_title_id_hex: beacon.current_title_id_hex,
                    current_game_title: beacon.current_game_title,
                });
            }
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut => {}
            Err(_) => {
                std::thread::sleep(Duration::from_millis(250));
            }
        }
    }

    inner.discovery_running.store(false, Ordering::Release);
}

// ============================================================================
// Outbound Peer HTTP/1.1 Client (Signed HMAC-SHA256 + Session Token)
// ============================================================================

pub fn send_peer_http_json(
    db: &DatabaseManager,
    peer_ip: &str,
    peer_port: u16,
    method: &str,
    path: &str,
    body: &serde_json::Value,
    auth: Option<(&str, &str, &str)>, // (my_installation_id, shared_secret_hex, outbound_session_token)
) -> Result<(u16, serde_json::Value), DomainError> {
    let started = Instant::now();
    let addr_str = format!("{peer_ip}:{peer_port}");
    let sock_addr: SocketAddr = addr_str
        .parse()
        .map_err(|e| DomainError::Validation(format!("endereco LAN invalido '{addr_str}': {e}")))?;

    let mut stream = StdTcpStream::connect_timeout(&sock_addr, Duration::from_secs(3))
        .map_err(|e| DomainError::Io(format!("falha ao conectar ao peer LAN {addr_str}: {e}")))?;
    let _ = stream.set_read_timeout(Some(LAN_IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(LAN_IO_TIMEOUT));

    let body_bytes = if method.eq_ignore_ascii_case("GET") {
        Vec::new()
    } else {
        serde_json::to_vec(body).unwrap_or_else(|_| b"{}".to_vec())
    };

    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr_str}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
        body_bytes.len()
    );
    if let Some((my_id, shared_secret, session_token)) = auth {
        let ts = Utc::now().timestamp();
        let nonce = Uuid::new_v4().simple().to_string();
        let sig = sign_lan_request(shared_secret, method, path, ts, &nonce, &body_bytes);
        req.push_str(&format!("X-UCH-Peer-Id: {my_id}\r\n"));
        req.push_str(&format!("X-UCH-Timestamp: {ts}\r\n"));
        req.push_str(&format!("X-UCH-Nonce: {nonce}\r\n"));
        req.push_str(&format!("X-UCH-Session-Token: {session_token}\r\n"));
        req.push_str(&format!("X-UCH-Signature: {sig}\r\n"));
    }
    req.push_str("\r\n");

    stream
        .write_all(req.as_bytes())
        .and_then(|_| stream.write_all(&body_bytes))
        .and_then(|_| stream.flush())
        .map_err(|e| {
            DomainError::Io(format!(
                "falha ao enviar requisicao LAN para {addr_str}: {e}"
            ))
        })?;

    let mut raw_resp = Vec::new();
    let _ = stream.read_to_end(&mut raw_resp);
    let latency_ms = started.elapsed().as_millis() as i64;

    let Some(head_end) = find_header_end(&raw_resp) else {
        return Err(DomainError::Io(format!(
            "resposta HTTP LAN invalida de {addr_str}"
        )));
    };
    let head = String::from_utf8_lossy(&raw_resp[..head_end]);
    let status: u16 = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(500);
    let resp_body = &raw_resp[head_end + 4..];
    let parsed: serde_json::Value = serde_json::from_slice(resp_body).unwrap_or_else(
        |_| serde_json::json!({ "raw": String::from_utf8_lossy(resp_body).to_string() }),
    );

    let connected_repo = XboxConnectedRepository::new(db.clone());
    let _ = connected_repo.record_network_log(
        NetworkLayerKind::PeerLan,
        method,
        &format!("http://{addr_str}{path}"),
        Some(i64::from(status)),
        Some(latency_ms),
        if (200..300).contains(&status) {
            "ok"
        } else {
            "error"
        },
        &format!("outbound LAN peer call ({} bytes)", resp_body.len()),
    );

    Ok((status, parsed))
}

pub fn send_signed_to_peer(
    db: &DatabaseManager,
    my_installation_id: &str,
    peer_auth: &LanPeerAuthMaterial,
    method: &str,
    path: &str,
    body: &serde_json::Value,
) -> Result<(u16, serde_json::Value), DomainError> {
    if peer_auth.peer.trust_status != LanTrustStatus::Paired {
        return Err(DomainError::Validation(format!(
            "peer '{}' nao esta pareado",
            peer_auth.peer.display_name
        )));
    }
    let Some(secret) = peer_auth.shared_secret_hex.as_deref() else {
        return Err(DomainError::Validation(
            "peer pareado sem chave compartilhada".to_string(),
        ));
    };
    let Some(token) = peer_auth.outbound_session_token.as_deref() else {
        return Err(DomainError::Validation(
            "peer pareado sem token de sessao".to_string(),
        ));
    };
    send_peer_http_json(
        db,
        &peer_auth.peer.last_ip,
        peer_auth.peer.lan_http_port,
        method,
        path,
        body,
        Some((my_installation_id, secret, token)),
    )
}

// ============================================================================
// Inbound LAN Peer HTTP/1.1 Server
// ============================================================================

struct ParsedLanRequest {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl ParsedLanRequest {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

async fn run_lan_http_accept_loop(
    listener: TcpListener,
    db: DatabaseManager,
    inner: Arc<LanRuntimeInner>,
    mut shutdown_rx: oneshot::Receiver<()>,
) {
    loop {
        tokio::select! {
            _ = &mut shutdown_rx => break,
            accept_res = listener.accept() => {
                match accept_res {
                    Ok((stream, remote_addr)) => {
                        let db_conn = db.clone();
                        let bound_port = inner.http_addr.port();
                        tokio::spawn(async move {
                            let _ = handle_lan_connection(stream, remote_addr, db_conn, bound_port).await;
                        });
                    }
                    Err(_) => {
                        tokio::time::sleep(Duration::from_millis(25)).await;
                    }
                }
            }
        }
    }
    inner.http_running.store(false, Ordering::Release);
}

async fn read_lan_request(stream: &mut TcpStream) -> Option<ParsedLanRequest> {
    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 2048];
    let header_end = loop {
        let n = tokio::time::timeout(LAN_IO_TIMEOUT, stream.read(&mut chunk))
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
        if buf.len() > MAX_LAN_HEADER_BYTES {
            return None;
        }
    };
    let head = std::str::from_utf8(&buf[..header_end]).ok()?;
    let mut lines = head.split("\r\n");
    let req_line = lines.next()?;
    let mut parts = req_line.split_whitespace();
    let method = parts.next()?.to_ascii_uppercase();
    let raw_target = parts.next()?;
    let path = raw_target
        .split_once('?')
        .map(|(p, _)| p)
        .unwrap_or(raw_target)
        .to_string();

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
    if content_length > MAX_LAN_BODY_BYTES {
        return None;
    }

    let body_start = header_end + 4;
    let mut body = if buf.len() > body_start {
        buf[body_start..].to_vec()
    } else {
        Vec::new()
    };
    while body.len() < content_length {
        let rem = content_length - body.len();
        let to_read = rem.min(chunk.len());
        let n = tokio::time::timeout(LAN_IO_TIMEOUT, stream.read(&mut chunk[..to_read]))
            .await
            .ok()?
            .ok()?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(content_length);

    Some(ParsedLanRequest {
        method,
        path,
        headers,
        body,
    })
}

async fn handle_lan_connection(
    mut stream: TcpStream,
    remote_addr: SocketAddr,
    db: DatabaseManager,
    bound_port: u16,
) -> std::io::Result<()> {
    let started = Instant::now();
    let Some(req) = read_lan_request(&mut stream).await else {
        return Ok(());
    };
    let (status, reason, json) =
        route_lan_request(&db, &req, &remote_addr.ip().to_string(), bound_port);
    let body = serde_json::to_vec(&json).unwrap_or_else(|_| b"{}".to_vec());
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Universal-Console-Hub-LAN: 1\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(&body).await?;
    stream.flush().await?;

    let connected_repo = XboxConnectedRepository::new(db);
    let _ = connected_repo.record_network_log(
        NetworkLayerKind::PeerLan,
        &req.method,
        &req.path,
        Some(i64::from(status)),
        Some(started.elapsed().as_millis() as i64),
        if (200..300).contains(&status) {
            "ok"
        } else {
            "rejected"
        },
        &format!(
            "inbound LAN peer {} ({} bytes)",
            remote_addr.ip(),
            body.len()
        ),
    );
    Ok(())
}

fn verify_signed_lan_peer(
    lan_repo: &XboxLanRepository,
    req: &ParsedLanRequest,
) -> Result<LanPeerAuthMaterial, (u16, &'static str, serde_json::Value)> {
    let peer_id = req.header("x-uch-peer-id").unwrap_or("").trim();
    let ts_raw = req.header("x-uch-timestamp").unwrap_or("").trim();
    let nonce = req.header("x-uch-nonce").unwrap_or("").trim();
    let token = req.header("x-uch-session-token").unwrap_or("").trim();
    let sig = req.header("x-uch-signature").unwrap_or("").trim();

    if peer_id.is_empty()
        || ts_raw.is_empty()
        || nonce.is_empty()
        || token.is_empty()
        || sig.is_empty()
    {
        return Err((
            401,
            "Unauthorized",
            serde_json::json!({ "error": "cabecalhos de autenticacao LAN ausentes" }),
        ));
    }

    let ts: i64 = ts_raw.parse().map_err(|_| {
        (
            401,
            "Unauthorized",
            serde_json::json!({ "error": "timestamp LAN invalido" }),
        )
    })?;
    if (Utc::now().timestamp() - ts).abs() > LAN_REPLAY_WINDOW_SECS {
        return Err((
            401,
            "Unauthorized",
            serde_json::json!({ "error": "timestamp LAN fora da janela anti-replay" }),
        ));
    }

    let peer_auth = lan_repo
        .get_peer_auth(peer_id)
        .ok()
        .flatten()
        .ok_or_else(|| {
            (
                403,
                "Forbidden",
                serde_json::json!({ "error": "peer LAN desconhecido" }),
            )
        })?;

    if peer_auth.peer.trust_status != LanTrustStatus::Paired {
        return Err((
            403,
            "Forbidden",
            serde_json::json!({ "error": "peer LAN nao pareado ou revogado" }),
        ));
    }

    if let Some(exp) = peer_auth.peer.session_token_expires_at.as_deref() {
        if exp <= now_utc_rfc3339().as_str() {
            return Err((
                401,
                "Unauthorized",
                serde_json::json!({ "error": "token de sessao LAN expirado" }),
            ));
        }
    }

    let expected_hash = peer_auth.inbound_token_hash.as_deref().unwrap_or("");
    let actual_hash = sha256_bytes_hex(token.as_bytes());
    if expected_hash.is_empty() || !constant_time_eq(expected_hash, &actual_hash) {
        return Err((
            401,
            "Unauthorized",
            serde_json::json!({ "error": "token de sessao LAN invalido" }),
        ));
    }

    let secret = peer_auth.shared_secret_hex.as_deref().unwrap_or("");
    let expected_sig = sign_lan_request(secret, &req.method, &req.path, ts, nonce, &req.body);
    if secret.is_empty() || !constant_time_eq(&expected_sig, sig) {
        return Err((
            401,
            "Unauthorized",
            serde_json::json!({ "error": "assinatura HMAC-SHA256 LAN invalida" }),
        ));
    }

    // Anti-replay nonce check persisted in SQLite
    let fresh = lan_repo
        .check_and_record_nonce(peer_id, nonce)
        .unwrap_or(false);
    if !fresh {
        return Err((
            409,
            "Conflict",
            serde_json::json!({ "error": "replay detectado: nonce ja utilizado" }),
        ));
    }

    Ok(peer_auth)
}

fn resolve_local_active_profile(
    live_repo: &XboxLiveRepository,
) -> Option<crate::domain::xbox_live::XboxLiveProfile> {
    let profiles = live_repo.list_profiles().ok()?;
    profiles
        .iter()
        .find(|p| p.is_active)
        .or_else(|| profiles.iter().find(|p| p.is_primary))
        .or_else(|| profiles.first())
        .cloned()
}

fn route_lan_request(
    db: &DatabaseManager,
    req: &ParsedLanRequest,
    remote_ip: &str,
    bound_port: u16,
) -> (u16, &'static str, serde_json::Value) {
    let lan_repo = XboxLanRepository::new(db.clone());
    let live_repo = XboxLiveRepository::new(db.clone());

    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/api/v1/lan/health") => {
            let Ok(id) = lan_repo.get_or_init_identity() else {
                return (
                    500,
                    "Internal Server Error",
                    serde_json::json!({ "error": "lan identity error" }),
                );
            };
            let active = resolve_local_active_profile(&live_repo);
            (
                200,
                "OK",
                serde_json::json!({
                    "service": "universal-xbox-live-lan",
                    "protocolVersion": 1,
                    "installationId": id.installation_id,
                    "displayName": id.display_name,
                    "identityFingerprint": id.identity_fingerprint,
                    "lanHttpPort": bound_port,
                    "systemLinkPort": id.system_link_port,
                    "activeProfile": active.map(|p| serde_json::json!({
                        "xuid": p.xuid,
                        "gamertag": p.gamertag,
                        "gamerscore": p.gamerscore,
                        "presenceState": p.presence_state.as_str(),
                        "activityText": p.presence_activity_text,
                    })),
                }),
            )
        }

        // Mutual cryptographic pairing handshake requiring explicit 6-digit PIN match
        ("POST", "/api/v1/lan/pair/request") => {
            let Ok(body) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return (
                    400,
                    "Bad Request",
                    serde_json::json!({ "error": "JSON invalido" }),
                );
            };
            let Ok(my_id) = lan_repo.get_or_init_identity() else {
                return (
                    500,
                    "Internal Server Error",
                    serde_json::json!({ "error": "identity error" }),
                );
            };
            let peer_inst_id = body
                .get("installationId")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            let peer_name = body
                .get("displayName")
                .and_then(|v| v.as_str())
                .unwrap_or("Peer LAN")
                .trim();
            let peer_fp = body
                .get("identityFingerprint")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            let peer_http_port = body
                .get("lanHttpPort")
                .and_then(|v| v.as_u64())
                .unwrap_or(36091) as u16;
            let peer_sl_port = body
                .get("systemLinkPort")
                .and_then(|v| v.as_u64())
                .unwrap_or(3074) as u16;
            let pairing_code = body
                .get("pairingCode")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            let nonce_a = body
                .get("nonceA")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            let token_for_me = body
                .get("sessionTokenForResponder")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();

            if peer_inst_id.is_empty()
                || peer_inst_id == my_id.installation_id
                || peer_fp.len() != 64
                || nonce_a.len() < 16
                || token_for_me.len() < 24
            {
                return (
                    400,
                    "Bad Request",
                    serde_json::json!({ "error": "parametros de pareamento LAN invalidos" }),
                );
            }

            let active_xuid = body
                .get("activeProfileXuid")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let active_gt = body
                .get("activeGamertag")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let active_gs = body
                .get("activeGamerscore")
                .and_then(|v| v.as_i64())
                .unwrap_or(0);

            let _ = lan_repo.upsert_discovered_peer(DiscoveredPeerInput {
                installation_id: peer_inst_id.to_string(),
                display_name: peer_name.to_string(),
                identity_fingerprint: peer_fp.to_string(),
                last_ip: remote_ip.to_string(),
                lan_http_port: peer_http_port,
                system_link_port: peer_sl_port,
                active_profile_xuid: active_xuid,
                active_gamertag: active_gt,
                active_gamerscore: active_gs,
                presence_state: "online".to_string(),
                current_title_id_hex: None,
                current_game_title: String::new(),
            });

            // Never auto-trust unknown LAN devices without matching unexpired 6-digit PIN
            if my_id.pairing_code_expires_at <= now_utc_rfc3339() {
                return (
                    403,
                    "Forbidden",
                    serde_json::json!({ "error": "codigo de pareamento expirado" }),
                );
            }
            if !constant_time_eq(&my_id.pairing_code, pairing_code) {
                let _ = lan_repo.set_peer_pairing_pending(
                    peer_inst_id,
                    LanTrustStatus::PairingPendingIn,
                    nonce_a,
                );
                return (
                    403,
                    "Forbidden",
                    serde_json::json!({ "error": "codigo PIN de pareamento incorreto" }),
                );
            }

            let nonce_b = Uuid::new_v4().simple().to_string();
            let shared_secret = derive_pair_shared_secret(
                pairing_code,
                peer_inst_id,
                &my_id.installation_id,
                nonce_a,
                &nonce_b,
            );
            let token_for_requester = format!(
                "uch_lan_{}{}",
                Uuid::new_v4().simple(),
                Uuid::new_v4().simple()
            );
            let inbound_hash = sha256_bytes_hex(token_for_requester.as_bytes());
            let expires_at = (Utc::now() + ChronoDuration::days(7))
                .format("%Y-%m-%dT%H:%M:%SZ")
                .to_string();

            if let Err(e) = lan_repo.complete_peer_pairing(
                peer_inst_id,
                &shared_secret,
                &inbound_hash,
                token_for_me,
                &expires_at,
            ) {
                return (
                    500,
                    "Internal Server Error",
                    serde_json::json!({ "error": e.to_string() }),
                );
            }

            let my_active = resolve_local_active_profile(&live_repo);
            (
                200,
                "OK",
                serde_json::json!({
                    "ok": true,
                    "status": "paired",
                    "installationId": my_id.installation_id,
                    "displayName": my_id.display_name,
                    "identityFingerprint": my_id.identity_fingerprint,
                    "lanHttpPort": bound_port,
                    "systemLinkPort": my_id.system_link_port,
                    "nonceB": nonce_b,
                    "sessionTokenForRequester": token_for_requester,
                    "expiresAt": expires_at,
                    "activeProfileXuid": my_active.as_ref().map(|p| p.xuid.clone()).unwrap_or_default(),
                    "activeGamertag": my_active.as_ref().map(|p| p.gamertag.clone()).unwrap_or_default(),
                    "activeGamerscore": my_active.as_ref().map(|p| p.gamerscore).unwrap_or(0),
                }),
            )
        }

        // Signed revocation from paired peer
        ("POST", "/api/v1/lan/pair/revoke") => {
            let peer_auth = match verify_signed_lan_peer(&lan_repo, req) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let _ = lan_repo.revoke_peer(&peer_auth.peer.installation_id);
            (
                200,
                "OK",
                serde_json::json!({ "ok": true, "revoked": true }),
            )
        }

        // Signed presence update
        ("POST", "/api/v1/lan/sync/presence") => {
            let peer_auth = match verify_signed_lan_peer(&lan_repo, req) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let Ok(body) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return (
                    400,
                    "Bad Request",
                    serde_json::json!({ "error": "JSON invalido" }),
                );
            };
            let xuid = body
                .get("xuid")
                .and_then(|v| v.as_str())
                .unwrap_or(&peer_auth.peer.active_profile_xuid)
                .to_string();
            let gamertag = body
                .get("gamertag")
                .and_then(|v| v.as_str())
                .unwrap_or(&peer_auth.peer.active_gamertag)
                .to_string();
            let gamerscore = body
                .get("gamerscore")
                .and_then(|v| v.as_i64())
                .unwrap_or(peer_auth.peer.active_gamerscore);
            let presence = body
                .get("presenceState")
                .and_then(|v| v.as_str())
                .unwrap_or("online")
                .to_string();
            let title_id = body
                .get("titleIdHex")
                .and_then(|v| v.as_str())
                .map(str::to_string);
            let game_title = body
                .get("gameTitle")
                .or_else(|| body.get("activityText"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let sl_port = body
                .get("systemLinkPort")
                .and_then(|v| v.as_u64())
                .map(|p| p as u16)
                .unwrap_or(peer_auth.peer.system_link_port);

            let _ = lan_repo.upsert_discovered_peer(DiscoveredPeerInput {
                installation_id: peer_auth.peer.installation_id,
                display_name: peer_auth.peer.display_name,
                identity_fingerprint: peer_auth.peer.identity_fingerprint,
                last_ip: remote_ip.to_string(),
                lan_http_port: peer_auth.peer.lan_http_port,
                system_link_port: sl_port,
                active_profile_xuid: xuid,
                active_gamertag: gamertag,
                active_gamerscore: gamerscore,
                presence_state: presence,
                current_title_id_hex: title_id,
                current_game_title: game_title,
            });
            (200, "OK", serde_json::json!({ "ok": true }))
        }

        // Signed incoming cross-installation friend request
        ("POST", "/api/v1/lan/sync/friend-request") => {
            let peer_auth = match verify_signed_lan_peer(&lan_repo, req) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let Ok(body) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return (
                    400,
                    "Bad Request",
                    serde_json::json!({ "error": "JSON invalido" }),
                );
            };
            let Some(local_profile) = resolve_local_active_profile(&live_repo) else {
                return (
                    404,
                    "Not Found",
                    serde_json::json!({ "error": "nenhum perfil ativo local" }),
                );
            };
            let req_id = body
                .get("id")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| Uuid::new_v4().to_string());
            let sender_xuid = body
                .get("senderXuid")
                .and_then(|v| v.as_str())
                .unwrap_or(&peer_auth.peer.active_profile_xuid)
                .to_string();
            let sender_gt = body
                .get("senderGamertag")
                .and_then(|v| v.as_str())
                .unwrap_or(&peer_auth.peer.active_gamertag)
                .to_string();
            let sender_gs = body
                .get("senderGamerscore")
                .and_then(|v| v.as_i64())
                .unwrap_or(peer_auth.peer.active_gamerscore);
            let msg = body
                .get("message")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let created_at = body
                .get("createdAt")
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .unwrap_or_else(now_utc_rfc3339);

            match lan_repo.upsert_remote_friend_request(UpsertRemoteFriendRequestInput {
                id: req_id,
                direction: "incoming".to_string(),
                local_profile_id: local_profile.id,
                peer_installation_id: peer_auth.peer.installation_id,
                remote_xuid: sender_xuid,
                remote_gamertag: sender_gt,
                remote_gamerscore: sender_gs,
                message: msg,
                status: "pending".to_string(),
                created_at,
            }) {
                Ok(r) => (200, "OK", serde_json::json!({ "ok": true, "request": r })),
                Err(e) => (
                    400,
                    "Bad Request",
                    serde_json::json!({ "error": e.to_string() }),
                ),
            }
        }

        // Signed response (accept/decline) to an outgoing cross-installation friend request
        ("POST", "/api/v1/lan/sync/friend-respond") => {
            let peer_auth = match verify_signed_lan_peer(&lan_repo, req) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let Ok(body) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return (
                    400,
                    "Bad Request",
                    serde_json::json!({ "error": "JSON invalido" }),
                );
            };
            let req_id = body.get("requestId").and_then(|v| v.as_str()).unwrap_or("");
            let action = body
                .get("action")
                .and_then(|v| v.as_str())
                .unwrap_or("accept");
            let status = match action {
                "accept" | "accepted" => "accepted",
                "decline" | "declined" => "declined",
                "cancel" | "cancelled" => "cancelled",
                _ => "declined",
            };
            if let Ok(Some(_)) = lan_repo.get_remote_friend_request(req_id) {
                match lan_repo.respond_remote_friend_request(req_id, status) {
                    Ok(r) => (200, "OK", serde_json::json!({ "ok": true, "request": r })),
                    Err(e) => (
                        400,
                        "Bad Request",
                        serde_json::json!({ "error": e.to_string() }),
                    ),
                }
            } else if status == "accepted" {
                // Fallback if request row was reconciled by XUID
                if let Some(local_profile) = resolve_local_active_profile(&live_repo) {
                    let remote_xuid = body
                        .get("responderXuid")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&peer_auth.peer.active_profile_xuid)
                        .to_string();
                    let remote_gt = body
                        .get("responderGamertag")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&peer_auth.peer.active_gamertag)
                        .to_string();
                    let remote_gs = body
                        .get("responderGamerscore")
                        .and_then(|v| v.as_i64())
                        .unwrap_or(peer_auth.peer.active_gamerscore);
                    if let Ok(up) =
                        lan_repo.upsert_remote_friend_request(UpsertRemoteFriendRequestInput {
                            id: if req_id.is_empty() {
                                Uuid::new_v4().to_string()
                            } else {
                                req_id.to_string()
                            },
                            direction: "outgoing".to_string(),
                            local_profile_id: local_profile.id,
                            peer_installation_id: peer_auth.peer.installation_id,
                            remote_xuid,
                            remote_gamertag: remote_gt,
                            remote_gamerscore: remote_gs,
                            message: String::new(),
                            status: "pending".to_string(),
                            created_at: now_utc_rfc3339(),
                        })
                    {
                        let _ = lan_repo.respond_remote_friend_request(&up.id, "accepted");
                    }
                }
                (200, "OK", serde_json::json!({ "ok": true }))
            } else {
                (200, "OK", serde_json::json!({ "ok": true }))
            }
        }

        // Signed symmetric friend removal
        ("POST", "/api/v1/lan/sync/friend-remove") => {
            let peer_auth = match verify_signed_lan_peer(&lan_repo, req) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let Ok(body) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return (
                    400,
                    "Bad Request",
                    serde_json::json!({ "error": "JSON invalido" }),
                );
            };
            if let Some(local_profile) = resolve_local_active_profile(&live_repo) {
                let remote_xuid = body
                    .get("removerXuid")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&peer_auth.peer.active_profile_xuid);
                let _ = lan_repo.remove_remote_friend_by_xuid(&local_profile.id, remote_xuid);
            }
            (200, "OK", serde_json::json!({ "ok": true }))
        }

        // Signed incoming cross-installation message (idempotent canonical UUID)
        ("POST", "/api/v1/lan/sync/message") => {
            let peer_auth = match verify_signed_lan_peer(&lan_repo, req) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let Ok(body) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return (
                    400,
                    "Bad Request",
                    serde_json::json!({ "error": "JSON invalido" }),
                );
            };
            let Some(local_profile) = resolve_local_active_profile(&live_repo) else {
                return (
                    404,
                    "Not Found",
                    serde_json::json!({ "error": "nenhum perfil ativo local" }),
                );
            };
            let msg_id = body
                .get("id")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| Uuid::new_v4().to_string());
            let sender_xuid = body
                .get("senderXuid")
                .and_then(|v| v.as_str())
                .unwrap_or(&peer_auth.peer.active_profile_xuid)
                .to_string();
            let sender_gt = body
                .get("senderGamertag")
                .and_then(|v| v.as_str())
                .unwrap_or(&peer_auth.peer.active_gamertag)
                .to_string();
            let subject = body
                .get("subject")
                .and_then(|v| v.as_str())
                .unwrap_or("Mensagem LAN")
                .to_string();
            let text = body
                .get("body")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if text.is_empty() || text.len() > 2000 {
                return (
                    400,
                    "Bad Request",
                    serde_json::json!({ "error": "corpo de mensagem invalido" }),
                );
            }
            let msg_type = match body
                .get("messageType")
                .and_then(|v| v.as_str())
                .unwrap_or("text")
            {
                "game_invite" => "game_invite",
                "party_invite" => "party_invite",
                "system" => "system",
                _ => "text",
            };
            let sent_at = body
                .get("sentAt")
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .unwrap_or_else(now_utc_rfc3339);

            match lan_repo.record_remote_message(RecordRemoteMessageInput {
                id: msg_id.clone(),
                local_profile_id: local_profile.id,
                peer_installation_id: peer_auth.peer.installation_id,
                direction: "incoming".to_string(),
                sender_xuid,
                sender_gamertag: sender_gt,
                recipient_xuid: local_profile.xuid,
                recipient_gamertag: local_profile.gamertag,
                subject,
                body: text,
                message_type: msg_type.to_string(),
                sent_at,
            }) {
                Ok(inserted) => (
                    200,
                    "OK",
                    serde_json::json!({ "ok": true, "id": msg_id, "deduplicated": !inserted }),
                ),
                Err(e) => (
                    400,
                    "Bad Request",
                    serde_json::json!({ "error": e.to_string() }),
                ),
            }
        }

        // Signed LAN/System Link session upsert
        ("POST", "/api/v1/lan/sync/session-upsert") => {
            let peer_auth = match verify_signed_lan_peer(&lan_repo, req) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let Ok(body) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return (
                    400,
                    "Bad Request",
                    serde_json::json!({ "error": "JSON invalido" }),
                );
            };
            let id = body
                .get("id")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("")
                .to_string();
            if id.is_empty() {
                return (
                    400,
                    "Bad Request",
                    serde_json::json!({ "error": "session id obrigatorio" }),
                );
            }
            let participants: Vec<LanSessionParticipant> = body
                .get("participants")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let host_ip = body
                .get("hostLanIp")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty() && *s != "127.0.0.1")
                .unwrap_or(remote_ip)
                .to_string();
            let now = now_utc_rfc3339();
            match lan_repo.upsert_lan_session(UpsertLanSessionInput {
                id,
                host_installation_id: body
                    .get("hostInstallationId")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&peer_auth.peer.installation_id)
                    .to_string(),
                host_xuid: body
                    .get("hostXuid")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&peer_auth.peer.active_profile_xuid)
                    .to_string(),
                host_gamertag: body
                    .get("hostGamertag")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&peer_auth.peer.active_gamertag)
                    .to_string(),
                title_id_hex: body
                    .get("titleIdHex")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                game_title: body
                    .get("gameTitle")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Sessao LAN")
                    .to_string(),
                session_mode: body
                    .get("sessionMode")
                    .and_then(|v| v.as_str())
                    .unwrap_or("system_link_lan")
                    .to_string(),
                status: body
                    .get("status")
                    .and_then(|v| v.as_str())
                    .unwrap_or("open")
                    .to_string(),
                max_players: body.get("maxPlayers").and_then(|v| v.as_i64()).unwrap_or(8),
                join_code: body
                    .get("joinCode")
                    .and_then(|v| v.as_str())
                    .unwrap_or("LAN360")
                    .to_string(),
                host_lan_ip: host_ip,
                system_link_port: body
                    .get("systemLinkPort")
                    .and_then(|v| v.as_u64())
                    .map(|p| p as u16)
                    .unwrap_or(peer_auth.peer.system_link_port),
                xnkid_hex: body
                    .get("xnkidHex")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                xnkey_hex: body
                    .get("xnkeyHex")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                qos_payload_hex: body
                    .get("qosPayloadHex")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                participants,
                created_at: body
                    .get("createdAt")
                    .and_then(|v| v.as_str())
                    .map(str::to_string)
                    .unwrap_or_else(|| now.clone()),
                updated_at: body
                    .get("updatedAt")
                    .and_then(|v| v.as_str())
                    .map(str::to_string)
                    .unwrap_or(now),
            }) {
                Ok(s) => (200, "OK", serde_json::json!({ "ok": true, "session": s })),
                Err(e) => (
                    400,
                    "Bad Request",
                    serde_json::json!({ "error": e.to_string() }),
                ),
            }
        }

        // Signed join/leave notification from remote player
        ("POST", "/api/v1/lan/sync/session-join") => {
            let peer_auth = match verify_signed_lan_peer(&lan_repo, req) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let Ok(body) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return (
                    400,
                    "Bad Request",
                    serde_json::json!({ "error": "JSON invalido" }),
                );
            };
            let session_id = body.get("sessionId").and_then(|v| v.as_str()).unwrap_or("");
            let participant = LanSessionParticipant {
                installation_id: peer_auth.peer.installation_id,
                xuid: body
                    .get("xuid")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&peer_auth.peer.active_profile_xuid)
                    .to_string(),
                gamertag: body
                    .get("gamertag")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&peer_auth.peer.active_gamertag)
                    .to_string(),
                joined_at: now_utc_rfc3339(),
            };
            match lan_repo.join_lan_session(session_id, participant) {
                Ok(s) => (200, "OK", serde_json::json!({ "ok": true, "session": s })),
                Err(e) => (
                    400,
                    "Bad Request",
                    serde_json::json!({ "error": e.to_string() }),
                ),
            }
        }

        ("POST", "/api/v1/lan/sync/session-leave") => {
            let peer_auth = match verify_signed_lan_peer(&lan_repo, req) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let Ok(body) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return (
                    400,
                    "Bad Request",
                    serde_json::json!({ "error": "JSON invalido" }),
                );
            };
            let session_id = body.get("sessionId").and_then(|v| v.as_str()).unwrap_or("");
            let xuid = body
                .get("xuid")
                .and_then(|v| v.as_str())
                .unwrap_or(&peer_auth.peer.active_profile_xuid);
            match lan_repo.leave_lan_session(session_id, xuid) {
                Ok(s) => (200, "OK", serde_json::json!({ "ok": true, "session": s })),
                Err(e) => (
                    400,
                    "Bad Request",
                    serde_json::json!({ "error": e.to_string() }),
                ),
            }
        }

        // Signed incoming session invite (also ensures session exists locally)
        ("POST", "/api/v1/lan/sync/session-invite") => {
            let peer_auth = match verify_signed_lan_peer(&lan_repo, req) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let Ok(body) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return (
                    400,
                    "Bad Request",
                    serde_json::json!({ "error": "JSON invalido" }),
                );
            };
            let Some(local_profile) = resolve_local_active_profile(&live_repo) else {
                return (
                    404,
                    "Not Found",
                    serde_json::json!({ "error": "nenhum perfil ativo local" }),
                );
            };
            let now = now_utc_rfc3339();
            let session_id = body
                .get("sessionId")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let game_title = body
                .get("gameTitle")
                .and_then(|v| v.as_str())
                .unwrap_or("Sessao LAN")
                .to_string();
            let title_id_hex = body
                .get("titleIdHex")
                .and_then(|v| v.as_str())
                .map(str::to_string);
            let join_code = body
                .get("joinCode")
                .and_then(|v| v.as_str())
                .unwrap_or("LAN360")
                .to_string();
            let sender_xuid = body
                .get("senderXuid")
                .and_then(|v| v.as_str())
                .unwrap_or(&peer_auth.peer.active_profile_xuid)
                .to_string();
            let sender_gt = body
                .get("senderGamertag")
                .and_then(|v| v.as_str())
                .unwrap_or(&peer_auth.peer.active_gamertag)
                .to_string();

            if !session_id.is_empty()
                && lan_repo
                    .get_lan_session(&session_id)
                    .ok()
                    .flatten()
                    .is_none()
            {
                let _ = lan_repo.upsert_lan_session(UpsertLanSessionInput {
                    id: session_id.clone(),
                    host_installation_id: peer_auth.peer.installation_id.clone(),
                    host_xuid: sender_xuid.clone(),
                    host_gamertag: sender_gt.clone(),
                    title_id_hex: title_id_hex.clone(),
                    game_title: game_title.clone(),
                    session_mode: "system_link_lan".to_string(),
                    status: "open".to_string(),
                    max_players: body.get("maxPlayers").and_then(|v| v.as_i64()).unwrap_or(8),
                    join_code: join_code.clone(),
                    host_lan_ip: remote_ip.to_string(),
                    system_link_port: body
                        .get("systemLinkPort")
                        .and_then(|v| v.as_u64())
                        .map(|p| p as u16)
                        .unwrap_or(peer_auth.peer.system_link_port),
                    xnkid_hex: body
                        .get("xnkidHex")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    xnkey_hex: body
                        .get("xnkeyHex")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    qos_payload_hex: body
                        .get("qosPayloadHex")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    participants: vec![LanSessionParticipant {
                        installation_id: peer_auth.peer.installation_id.clone(),
                        xuid: sender_xuid.clone(),
                        gamertag: sender_gt.clone(),
                        joined_at: now.clone(),
                    }],
                    created_at: now.clone(),
                    updated_at: now.clone(),
                });
            }

            let invite_id = body
                .get("id")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| Uuid::new_v4().to_string());
            match lan_repo.upsert_session_invite(UpsertLanInviteInput {
                id: invite_id,
                session_id,
                direction: "incoming".to_string(),
                local_profile_id: local_profile.id,
                peer_installation_id: peer_auth.peer.installation_id,
                sender_xuid,
                sender_gamertag: sender_gt,
                recipient_xuid: local_profile.xuid,
                recipient_gamertag: local_profile.gamertag,
                title_id_hex,
                game_title,
                join_code,
                status: "pending".to_string(),
                created_at: now,
            }) {
                Ok(inv) => (200, "OK", serde_json::json!({ "ok": true, "invite": inv })),
                Err(e) => (
                    400,
                    "Bad Request",
                    serde_json::json!({ "error": e.to_string() }),
                ),
            }
        }

        // Phase 7 — Signed Hub-to-Hub Party Sync & Party Invites + Beacons
        ("POST", "/api/v1/lan/sync/party") => {
            if let Err(resp) = verify_signed_lan_peer(&lan_repo, req) {
                return resp;
            }
            let Ok(party) = serde_json::from_slice::<
                crate::infrastructure::db::xbox_phase7_repo::UniversalPartyRecord,
            >(&req.body) else {
                return (
                    400,
                    "Bad Request",
                    serde_json::json!({ "error": "JSON de Party inválido" }),
                );
            };
            let phase7_repo =
                crate::infrastructure::db::xbox_phase7_repo::XboxPhase7Repository::new(db.clone());
            match phase7_repo.upsert_synced_party(&party) {
                Ok(saved) => (200, "OK", serde_json::json!({ "ok": true, "party": saved })),
                Err(e) => (
                    400,
                    "Bad Request",
                    serde_json::json!({ "error": e.to_string() }),
                ),
            }
        }

        ("POST", "/api/v1/lan/sync/party-invite") => {
            let peer_auth = match verify_signed_lan_peer(&lan_repo, req) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let Ok(body) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return (
                    400,
                    "Bad Request",
                    serde_json::json!({ "error": "JSON inválido" }),
                );
            };
            let Some(local_profile) = resolve_local_active_profile(&live_repo) else {
                return (
                    404,
                    "Not Found",
                    serde_json::json!({ "error": "Nenhum perfil local ativo" }),
                );
            };
            let phase7_repo =
                crate::infrastructure::db::xbox_phase7_repo::XboxPhase7Repository::new(db.clone());
            let party_id = body
                .get("partyId")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let sender_xuid = body
                .get("senderXuid")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let sender_gt = body
                .get("senderGamertag")
                .and_then(|v| v.as_str())
                .unwrap_or("Amigo LAN")
                .to_string();
            let message = body
                .get("message")
                .and_then(|v| v.as_str())
                .unwrap_or("Convite de Party LAN");
            if let Some(party_val) = body.get("party") {
                if let Ok(party_rec) = serde_json::from_value::<
                    crate::infrastructure::db::xbox_phase7_repo::UniversalPartyRecord,
                >(party_val.clone())
                {
                    let _ = phase7_repo.upsert_synced_party(&party_rec);
                }
            }
            match phase7_repo.record_party_invite(
                body.get("id").and_then(|v| v.as_str()),
                &party_id,
                "incoming",
                &local_profile.id,
                &peer_auth.peer.installation_id,
                &sender_xuid,
                &sender_gt,
                &local_profile.xuid,
                &local_profile.gamertag,
                message,
            ) {
                Ok(inv) => (200, "OK", serde_json::json!({ "ok": true, "invite": inv })),
                Err(e) => (
                    400,
                    "Bad Request",
                    serde_json::json!({ "error": e.to_string() }),
                ),
            }
        }

        ("POST", "/api/v1/lan/sync/beacon") => {
            let peer_auth = match verify_signed_lan_peer(&lan_repo, req) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let Ok(body) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return (
                    400,
                    "Bad Request",
                    serde_json::json!({ "error": "JSON inválido" }),
                );
            };
            let phase7_repo =
                crate::infrastructure::db::xbox_phase7_repo::XboxPhase7Repository::new(db.clone());
            let author_xuid = body
                .get("authorXuid")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let author_gt = body
                .get("authorGamertag")
                .and_then(|v| v.as_str())
                .unwrap_or("Amigo LAN")
                .to_string();
            let title_id_hex = body
                .get("titleIdHex")
                .and_then(|v| v.as_str())
                .map(ToString::to_string);
            let title_name = body
                .get("titleName")
                .and_then(|v| v.as_str())
                .unwrap_or("Xbox 360")
                .to_string();
            let message = body
                .get("message")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            match phase7_repo.record_beacon_or_activity(
                &crate::infrastructure::db::xbox_phase7_repo::RecordBeaconActivityInput {
                    id: body
                        .get("id")
                        .and_then(|v| v.as_str())
                        .map(ToString::to_string),
                    profile_id: None,
                    author_xuid,
                    author_gamertag: author_gt,
                    installation_id: peer_auth.peer.installation_id,
                    kind: "beacon".to_string(),
                    title_id_hex,
                    title_name,
                    message,
                },
            ) {
                Ok(b) => (200, "OK", serde_json::json!({ "ok": true, "beacon": b })),
                Err(e) => (
                    400,
                    "Bad Request",
                    serde_json::json!({ "error": e.to_string() }),
                ),
            }
        }

        // Phase B — Signed Hub-to-Hub Achievement Sync (real unlocked/locked progress for friend comparison)
        ("POST", "/api/v1/lan/sync/achievements") => {
            let peer_auth = match verify_signed_lan_peer(&lan_repo, req) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let Ok(body) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return (
                    400,
                    "Bad Request",
                    serde_json::json!({ "error": "JSON inválido para conquistas LAN" }),
                );
            };
            let remote_xuid = body
                .get("xuid")
                .and_then(|v| v.as_str())
                .unwrap_or(&peer_auth.peer.active_profile_xuid);
            let remote_gt = body
                .get("gamertag")
                .and_then(|v| v.as_str())
                .unwrap_or(&peer_auth.peer.active_gamertag);
            let remote_gs = body.get("gamerscore").and_then(|v| v.as_i64());
            let items: Vec<
                crate::infrastructure::db::xbox_achievements_repo::RemotePeerAchievementInput,
            > = body
                .get("achievements")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let ach_repo =
                crate::infrastructure::db::xbox_achievements_repo::XboxAchievementsRepository::new(
                    db.clone(),
                );
            match ach_repo.upsert_remote_peer_achievements(
                &peer_auth.peer.installation_id,
                remote_xuid,
                remote_gt,
                remote_gs,
                &items,
            ) {
                Ok(synced_cnt) => (
                    200,
                    "OK",
                    serde_json::json!({ "ok": true, "syncedAchievements": synced_cnt }),
                ),
                Err(e) => (
                    400,
                    "Bad Request",
                    serde_json::json!({ "error": e.to_string() }),
                ),
            }
        }

        // Signed pull-reconciliation snapshot on reconnect/restart
        ("GET", "/api/v1/lan/sync/state") => {
            if let Err(resp) = verify_signed_lan_peer(&lan_repo, req) {
                return resp;
            }
            let my_id = lan_repo.get_or_init_identity().ok();
            let my_active = resolve_local_active_profile(&live_repo);
            let sessions: Vec<_> = lan_repo
                .list_lan_sessions()
                .unwrap_or_default()
                .into_iter()
                .filter(|s| {
                    s.status != "closed"
                        && my_id
                            .as_ref()
                            .is_some_and(|id| s.host_installation_id == id.installation_id)
                })
                .collect();
            let shareable_achievements: Vec<serde_json::Value> = my_active
                .as_ref()
                .and_then(|p| {
                    let allow = XboxConnectedRepository::new(db.clone())
                        .get_or_default_privacy(&p.id)
                        .map(|pr| pr.achievements_visibility != "nobody")
                        .unwrap_or(true);
                    if !allow {
                        return None;
                    }
                    live_repo
                        .list_profile_achievements(&p.id, None)
                        .ok()
                        .map(|rows| {
                            rows.into_iter()
                                .take(200)
                                .map(|a| {
                                    serde_json::json!({
                                        "titleIdHex": a.title_id_hex,
                                        "titleName": a.title_name,
                                        "achievementId": a.achievement_id,
                                        "name": a.name,
                                        "gamerscore": a.gamerscore,
                                        "isUnlocked": a.is_unlocked,
                                        "unlockedAt": a.unlocked_at,
                                    })
                                })
                                .collect()
                        })
                })
                .unwrap_or_default();
            (
                200,
                "OK",
                serde_json::json!({
                    "ok": true,
                    "installationId": my_id.as_ref().map(|i| i.installation_id.clone()).unwrap_or_default(),
                    "systemLinkPort": my_id.as_ref().map(|i| i.system_link_port).unwrap_or(3074),
                    "activeProfile": my_active.map(|p| serde_json::json!({
                        "xuid": p.xuid,
                        "gamertag": p.gamertag,
                        "gamerscore": p.gamerscore,
                        "presenceState": p.presence_state.as_str(),
                        "activityText": p.presence_activity_text,
                    })),
                    "openSessions": sessions,
                    "recentAchievements": shareable_achievements,
                }),
            )
        }

        _ => (
            404,
            "Not Found",
            serde_json::json!({ "error": format!("rota LAN desconhecida: {} {}", req.method, req.path) }),
        ),
    }
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

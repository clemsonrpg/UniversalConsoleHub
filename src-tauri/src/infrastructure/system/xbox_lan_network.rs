use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{
    IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4, TcpStream as StdTcpStream, ToSocketAddrs,
    UdpSocket as StdUdpSocket,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::{Duration as ChronoDuration, Utc};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{oneshot, Semaphore};
use uuid::Uuid;

use crate::domain::error::DomainError;
use crate::domain::player::now_utc_rfc3339;
use crate::domain::xbox_connected::NetworkLayerKind;
use crate::domain::xbox_lan::{
    constant_time_eq, derive_pair_shared_secret, sha256_bytes_hex, sign_lan_request,
    LanPeerAuthMaterial, LanSessionParticipant, LanTrustStatus, LAN_MULTICAST_GROUP,
    LAN_REPLAY_WINDOW_SECS,
};
use crate::domain::xbox_multiplayer::{
    parse_peer_endpoint_input, validate_relay_host_port, ConnectivityMode, ParsedPeerEndpoint,
    PeerEndpointScheme,
};
use crate::infrastructure::db::manager::DatabaseManager;
use crate::infrastructure::db::repositories::SqliteRepositories;
use crate::infrastructure::db::xbox_connected_repo::XboxConnectedRepository;
use crate::infrastructure::db::xbox_lan_repo::{
    DiscoveredPeerInput, RecordRemoteMessageInput, UpsertLanInviteInput, UpsertLanSessionInput,
    UpsertRemoteFriendRequestInput, XboxLanRepository,
};
use crate::infrastructure::db::xbox_live_repo::XboxLiveRepository;

const MAX_LAN_HEADER_BYTES: usize = 32 * 1024;
const MAX_LAN_BODY_BYTES: usize = 256 * 1024;
const MAX_PEER_RESPONSE_BYTES: usize = MAX_LAN_HEADER_BYTES + MAX_LAN_BODY_BYTES;
const MAX_LAN_CONCURRENT_CONNECTIONS: usize = 32;
pub const DEFAULT_CONSOLE_HTTP_PORT: u16 = 36090;
const LAN_IO_TIMEOUT: Duration = Duration::from_secs(4);
const BEACON_INTERVAL_MS: u64 = 3000;
const PEER_STALE_SECS: i64 = 18;
const SESSION_STALE_SECS: i64 = 45;
pub const PAIR_RATE_LIMIT_MAX_FAILURES: usize = 5;
pub const PAIR_RATE_LIMIT_WINDOW_SECS: u64 = 300;
const MAX_PAIR_RATE_TRACKED_IPS: usize = 1024;

pub const SETTING_PUBLIC_RELAY_ENDPOINT: &str = "universal_live.public_relay_endpoint";
pub const SETTING_PUBLIC_HUB_ENDPOINT: &str = "universal_live.public_hub_endpoint";
pub const SETTING_CONNECTIVITY_MODE: &str = "universal_live.connectivity_mode";

/// Cross-PC / Internet Universal Live connectivity configuration stored in `application_settings`.
/// Contains ONLY non-secret endpoint metadata (never PINs, shared secrets, or session tokens).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UniversalLiveNetworkConfig {
    pub public_relay_endpoint: String,
    pub public_hub_endpoint: String,
    pub connectivity_mode: String,
}

impl Default for UniversalLiveNetworkConfig {
    fn default() -> Self {
        Self {
            public_relay_endpoint: String::new(),
            public_hub_endpoint: String::new(),
            connectivity_mode: ConnectivityMode::Auto.as_str().to_string(),
        }
    }
}

/// Reads Universal Live Cross-PC / Internet network settings from `application_settings`
/// with fallback to `UCH_PUBLIC_RELAY_ENDPOINT`, `UCH_PUBLIC_HUB_ENDPOINT`, and `UCH_CONNECTIVITY_MODE`.
pub fn load_universal_live_network_config(db: &DatabaseManager) -> UniversalLiveNetworkConfig {
    let settings = SqliteRepositories::new(db.clone())
        .get_all_settings()
        .unwrap_or_default();

    let public_relay_endpoint = settings
        .get(SETTING_PUBLIC_RELAY_ENDPOINT)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            std::env::var("UCH_PUBLIC_RELAY_ENDPOINT")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_default();

    let public_hub_endpoint = settings
        .get(SETTING_PUBLIC_HUB_ENDPOINT)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            std::env::var("UCH_PUBLIC_HUB_ENDPOINT")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_default();

    let raw_mode = settings
        .get(SETTING_CONNECTIVITY_MODE)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            std::env::var("UCH_CONNECTIVITY_MODE")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| "auto".to_string());
    let connectivity_mode = ConnectivityMode::parse(&raw_mode)
        .unwrap_or(ConnectivityMode::Auto)
        .as_str()
        .to_string();

    UniversalLiveNetworkConfig {
        public_relay_endpoint,
        public_hub_endpoint,
        connectivity_mode,
    }
}

/// Validates and persists Universal Live Cross-PC / Internet network settings into `application_settings`.
pub fn save_universal_live_network_config(
    db: &DatabaseManager,
    config: &UniversalLiveNetworkConfig,
) -> Result<UniversalLiveNetworkConfig, DomainError> {
    let relay_clean = config.public_relay_endpoint.trim();
    let normalized_relay = if relay_clean.is_empty() {
        String::new()
    } else {
        let (host, port) = validate_relay_host_port(relay_clean)?;
        format!("{host}:{port}")
    };

    let hub_clean = config.public_hub_endpoint.trim();
    let normalized_hub = if hub_clean.is_empty() {
        String::new()
    } else {
        let parsed = parse_peer_endpoint_input(hub_clean, None, 36091)?;
        if parsed.scheme == PeerEndpointScheme::Https || !parsed.base_path.is_empty() {
            parsed.storage_host_value()
        } else {
            format!("{}:{}", parsed.host, parsed.port)
        }
    };

    let mode = ConnectivityMode::parse(&config.connectivity_mode)?;
    let repos = SqliteRepositories::new(db.clone());
    repos.upsert_setting(SETTING_PUBLIC_RELAY_ENDPOINT, &normalized_relay)?;
    repos.upsert_setting(SETTING_PUBLIC_HUB_ENDPOINT, &normalized_hub)?;
    repos.upsert_setting(SETTING_CONNECTIVITY_MODE, mode.as_str())?;

    Ok(UniversalLiveNetworkConfig {
        public_relay_endpoint: normalized_relay,
        public_hub_endpoint: normalized_hub,
        connectivity_mode: mode.as_str().to_string(),
    })
}

/// Per-source-IP brute-force rate limiter for `POST /api/v1/lan/pair/request`.
/// Enforces max `PAIR_RATE_LIMIT_MAX_FAILURES` (5) failed PIN attempts per 5 minutes.
#[derive(Clone, Default)]
struct PairRateLimiter {
    failures: Arc<Mutex<HashMap<String, Vec<Instant>>>>,
}

impl PairRateLimiter {
    fn check_retry_after(&self, ip: &str) -> Option<u64> {
        let window = Duration::from_secs(PAIR_RATE_LIMIT_WINDOW_SECS);
        let now = Instant::now();
        let mut guard = self.failures.lock().ok()?;
        let entries = guard.get_mut(ip)?;
        entries.retain(|ts| now.duration_since(*ts) < window);
        if entries.len() >= PAIR_RATE_LIMIT_MAX_FAILURES {
            let oldest = entries.first().copied().unwrap_or(now);
            let remaining = window.saturating_sub(now.duration_since(oldest)).as_secs();
            Some(remaining.max(1))
        } else {
            None
        }
    }

    fn record_failure(&self, ip: &str) -> usize {
        let window = Duration::from_secs(PAIR_RATE_LIMIT_WINDOW_SECS);
        let now = Instant::now();
        let Ok(mut guard) = self.failures.lock() else {
            return 0;
        };
        if guard.len() >= MAX_PAIR_RATE_TRACKED_IPS && !guard.contains_key(ip) {
            guard.retain(|_, list| {
                list.retain(|ts| now.duration_since(*ts) < window);
                !list.is_empty()
            });
        }
        let entries = guard.entry(ip.to_string()).or_default();
        entries.retain(|ts| now.duration_since(*ts) < window);
        entries.push(now);
        entries.len()
    }

    fn clear_ip(&self, ip: &str) {
        if let Ok(mut guard) = self.failures.lock() {
            guard.remove(ip);
        }
    }
}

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
    pair_rate_limiter: PairRateLimiter,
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
            pair_rate_limiter: PairRateLimiter::default(),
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
                    // C3: Never let unauthenticated UDP goodbye beacons knock a paired peer offline.
                    let is_paired = lan_repo
                        .get_peer(&beacon.installation_id)
                        .ok()
                        .flatten()
                        .is_some_and(|p| p.trust_status == LanTrustStatus::Paired);
                    if !is_paired {
                        let _ = lan_repo.mark_peer_offline(&beacon.installation_id);
                    }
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
// Outbound Peer HTTP/HTTPS Client (IPv4, DNS Hostname, Custom Port, Reverse Proxy)
// Hardened against SSRF (H3), CRLF header injection, redirects, and response OOM.
// Signed 4-Factor HMAC-SHA256 + Session Token — ZERO secrets ever logged!
// ============================================================================

fn validate_no_crlf(value: &str, label: &str) -> Result<(), DomainError> {
    if value.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0) {
        return Err(DomainError::Validation(format!(
            "valor invalido em {label}: caracteres de controle CR/LF/NUL nao permitidos"
        )));
    }
    Ok(())
}

fn is_forbidden_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            v4.is_unspecified()
                || v4.is_link_local()
                || v4.is_multicast()
                || v4.is_broadcast()
        }
        IpAddr::V6(v6) => {
            v6.is_unspecified()
                || v6.is_multicast()
                || ((v6.segments()[0] & 0xffc0) == 0xfe80)
        }
    }
}

fn is_private_lan_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_private(),
        IpAddr::V6(v6) => (v6.segments()[0] & 0xfe00) == 0xfc00,
    }
}

fn is_blocked_console_loopback_port(port: u16, blocked_console_port: Option<u16>) -> bool {
    if port == DEFAULT_CONSOLE_HTTP_PORT || blocked_console_port == Some(port) {
        return true;
    }
    std::env::var("UCH_CONSOLE_HTTP_PORT")
        .ok()
        .and_then(|s| s.trim().parse::<u16>().ok())
        .is_some_and(|env_port| env_port == port)
}

fn validate_resolved_peer_ip(
    ip: IpAddr,
    port: u16,
    allow_public_internet: bool,
    blocked_console_port: Option<u16>,
) -> Result<(), DomainError> {
    if is_forbidden_ip(ip) {
        return Err(DomainError::Validation(format!(
            "endereco IP de peer '{ip}' bloqueado por politica de seguranca (link-local/multicast/broadcast/unspecified)"
        )));
    }
    if ip.is_loopback() {
        if is_blocked_console_loopback_port(port, blocked_console_port) {
            return Err(DomainError::Validation(format!(
                "porta loopback {port} reservada ao servidor console local nao pode ser usada como peer LAN"
            )));
        }
        if port < 1024 {
            return Err(DomainError::Validation(format!(
                "porta loopback {port} invalida para peer LAN (deve ser >= 1024)"
            )));
        }
        return Ok(());
    }
    if is_private_lan_ip(ip) {
        return Ok(());
    }
    if !allow_public_internet {
        return Err(DomainError::Validation(format!(
            "endereco IP publico '{ip}' bloqueado no modo LAN (configure connectivityMode='internet_relay' ou use reverse proxy HTTPS)"
        )));
    }
    Ok(())
}

/// Validates an outbound peer endpoint target (IPv4, DNS hostname, `host:port`, `http://`, or `https://`)
/// against SSRF (H3), link-local/cloud metadata (`169.254.0.0/16`), multicast/broadcast/unspecified,
/// loopback console port (`127.0.0.1:36090` / `blocked_console_port`), privileged ports, and CRLF.
pub fn validate_outbound_peer_target(
    raw_input: &str,
    explicit_port: Option<u16>,
    allow_public_internet: bool,
    blocked_console_port: Option<u16>,
) -> Result<ParsedPeerEndpoint, DomainError> {
    validate_no_crlf(raw_input, "peer_endpoint")?;
    let trimmed = raw_input.trim();
    let has_explicit_https = trimmed.starts_with("https://");
    let has_explicit_scheme = has_explicit_https || trimmed.starts_with("http://");
    let parsed = parse_peer_endpoint_input(trimmed, explicit_port, 36091)?;

    if parsed.port == 0 {
        return Err(DomainError::Validation(
            "porta de peer LAN nao pode ser 0".to_string(),
        ));
    }
    if has_explicit_scheme {
        if parsed.port < 1024 && parsed.port != 80 && parsed.port != 443 {
            return Err(DomainError::Validation(format!(
                "porta privilegiada {} nao permitida para peer remoto",
                parsed.port
            )));
        }
    } else if parsed.port < 1024 {
        return Err(DomainError::Validation(format!(
            "porta de peer LAN {} deve ser >= 1024",
            parsed.port
        )));
    }

    let effective_allow_public = allow_public_internet || has_explicit_https;
    if parsed.host.eq_ignore_ascii_case("localhost") {
        validate_resolved_peer_ip(
            IpAddr::V4(Ipv4Addr::LOCALHOST),
            parsed.port,
            effective_allow_public,
            blocked_console_port,
        )?;
    } else if let Ok(ip) = parsed.host.parse::<IpAddr>() {
        validate_resolved_peer_ip(
            ip,
            parsed.port,
            effective_allow_public,
            blocked_console_port,
        )?;
    }

    Ok(parsed)
}

fn validate_synced_host_ip(raw: &str) -> Result<(), DomainError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    validate_no_crlf(trimmed, "hostLanIp")?;
    if trimmed.parse::<IpAddr>().is_ok_and(is_forbidden_ip) {
        return Err(DomainError::Validation(format!(
            "hostLanIp '{trimmed}' bloqueado por politica de seguranca"
        )));
    }
    Ok(())
}

fn validate_synced_relay_endpoint(raw: &str) -> Result<(), DomainError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    validate_no_crlf(trimmed, "relayEndpoint")?;
    let (host, _port) = validate_relay_host_port(trimmed)?;
    if host.parse::<IpAddr>().is_ok_and(is_forbidden_ip) {
        return Err(DomainError::Validation(format!(
            "relayEndpoint '{trimmed}' bloqueado por politica de seguranca"
        )));
    }
    Ok(())
}

#[cfg(windows)]
fn send_https_via_winhttp(
    host: &str,
    port: u16,
    method: &str,
    full_path: &str,
    extra_headers: &[(String, String)],
    body_bytes: &[u8],
) -> Result<(u16, Vec<u8>), DomainError> {
    use std::ffi::c_void;

    type HInternet = *mut c_void;
    const WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY: u32 = 4;
    const WINHTTP_FLAG_SECURE: u32 = 0x0080_0000;
    const WINHTTP_ADDREQ_FLAG_ADD: u32 = 0x2000_0000;
    const WINHTTP_ADDREQ_FLAG_REPLACE: u32 = 0x8000_0000;
    const WINHTTP_QUERY_STATUS_CODE: u32 = 19;
    const WINHTTP_QUERY_FLAG_NUMBER: u32 = 0x2000_0000;
    const WINHTTP_OPTION_REDIRECT_POLICY: u32 = 88;
    const WINHTTP_OPTION_REDIRECT_POLICY_NEVER: u32 = 0;

    #[link(name = "winhttp")]
    extern "system" {
        fn WinHttpOpen(
            psz_agent_w: *const u16,
            dw_access_type: u32,
            psz_proxy_w: *const u16,
            psz_proxy_bypass_w: *const u16,
            dw_flags: u32,
        ) -> HInternet;
        fn WinHttpSetTimeouts(
            h_internet: HInternet,
            n_resolve_timeout: i32,
            n_connect_timeout: i32,
            n_send_timeout: i32,
            n_receive_timeout: i32,
        ) -> i32;
        fn WinHttpSetOption(
            h_internet: HInternet,
            dw_option: u32,
            lp_buffer: *const c_void,
            dw_buffer_length: u32,
        ) -> i32;
        fn WinHttpConnect(
            h_session: HInternet,
            pswz_server_name: *const u16,
            n_server_port: u16,
            dw_reserved: u32,
        ) -> HInternet;
        fn WinHttpOpenRequest(
            h_connect: HInternet,
            pwsz_verb: *const u16,
            pwsz_object_name: *const u16,
            pwsz_version: *const u16,
            pwsz_referrer: *const u16,
            ppwsz_accept_types: *const *const u16,
            dw_flags: u32,
        ) -> HInternet;
        fn WinHttpAddRequestHeaders(
            h_request: HInternet,
            lpsz_headers: *const u16,
            dw_headers_length: u32,
            dw_modifiers: u32,
        ) -> i32;
        fn WinHttpSendRequest(
            h_request: HInternet,
            lpsz_headers: *const u16,
            dw_headers_length: u32,
            lp_optional: *const c_void,
            dw_optional_length: u32,
            dw_total_length: u32,
            dw_context: usize,
        ) -> i32;
        fn WinHttpReceiveResponse(h_request: HInternet, lp_reserved: *mut c_void) -> i32;
        fn WinHttpQueryHeaders(
            h_request: HInternet,
            dw_info_level: u32,
            pwsz_name: *const u16,
            lp_buffer: *mut c_void,
            lpdw_buffer_length: *mut u32,
            lpdw_index: *mut u32,
        ) -> i32;
        fn WinHttpQueryDataAvailable(h_request: HInternet, lpdw_number_of_bytes_available: *mut u32) -> i32;
        fn WinHttpReadData(
            h_request: HInternet,
            lp_buffer: *mut c_void,
            dw_number_of_bytes_to_read: u32,
            lpdw_number_of_bytes_read: *mut u32,
        ) -> i32;
        fn WinHttpCloseHandle(h_internet: HInternet) -> i32;
    }

    struct HandleGuard(HInternet);
    impl Drop for HandleGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: Valid WinHTTP handle opened in this function; closed exactly once on drop.
                unsafe {
                    let _ = WinHttpCloseHandle(self.0);
                }
            }
        }
    }

    fn to_wide_nul(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    let agent_w = to_wide_nul("UniversalConsoleHub/3.0");
    let host_w = to_wide_nul(host);
    let verb_w = to_wide_nul(method);
    let path_w = to_wide_nul(full_path);

    // SAFETY: Standard WinHTTP synchronous HTTPS client lifecycle with bounded buffers and RAII cleanup.
    unsafe {
        let session = HandleGuard(WinHttpOpen(
            agent_w.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        ));
        if session.0.is_null() {
            return Err(DomainError::Io(format!(
                "WinHttpOpen falhou para https://{host}:{port}: {}",
                std::io::Error::last_os_error()
            )));
        }
        let _ = WinHttpSetTimeouts(session.0, 3000, 3000, 4000, 4000);

        let connect = HandleGuard(WinHttpConnect(session.0, host_w.as_ptr(), port, 0));
        if connect.0.is_null() {
            return Err(DomainError::Io(format!(
                "WinHttpConnect falhou para https://{host}:{port}: {}",
                std::io::Error::last_os_error()
            )));
        }

        let request = HandleGuard(WinHttpOpenRequest(
            connect.0,
            verb_w.as_ptr(),
            path_w.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ));
        if request.0.is_null() {
            return Err(DomainError::Io(format!(
                "WinHttpOpenRequest falhou para https://{host}:{port}: {}",
                std::io::Error::last_os_error()
            )));
        }

        // H3: Never follow HTTP redirects to prevent SSRF / token leakage across hosts.
        let redirect_policy: u32 = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
        let _ = WinHttpSetOption(
            request.0,
            WINHTTP_OPTION_REDIRECT_POLICY,
            (&redirect_policy as *const u32).cast::<c_void>(),
            std::mem::size_of::<u32>() as u32,
        );

        let mut hdr_block = String::from("Content-Type: application/json\r\n");
        for (k, v) in extra_headers {
            hdr_block.push_str(&format!("{k}: {v}\r\n"));
        }
        let hdr_w = to_wide_nul(&hdr_block);
        let _ = WinHttpAddRequestHeaders(
            request.0,
            hdr_w.as_ptr(),
            u32::MAX,
            WINHTTP_ADDREQ_FLAG_ADD | WINHTTP_ADDREQ_FLAG_REPLACE,
        );

        let body_ptr = if body_bytes.is_empty() {
            std::ptr::null()
        } else {
            body_bytes.as_ptr().cast::<c_void>()
        };
        let body_len = body_bytes.len() as u32;
        if WinHttpSendRequest(
            request.0,
            std::ptr::null(),
            0,
            body_ptr,
            body_len,
            body_len,
            0,
        ) == 0
        {
            return Err(DomainError::Io(format!(
                "WinHttpSendRequest falhou para https://{host}:{port}: {}",
                std::io::Error::last_os_error()
            )));
        }
        if WinHttpReceiveResponse(request.0, std::ptr::null_mut()) == 0 {
            return Err(DomainError::Io(format!(
                "WinHttpReceiveResponse falhou para https://{host}:{port}: {}",
                std::io::Error::last_os_error()
            )));
        }

        let mut status_code: u32 = 500;
        let mut status_size: u32 = std::mem::size_of::<u32>() as u32;
        let mut hdr_index: u32 = 0;
        let _ = WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            (&mut status_code as *mut u32).cast::<c_void>(),
            &mut status_size,
            &mut hdr_index,
        );

        let mut out = Vec::new();
        loop {
            let mut avail: u32 = 0;
            if WinHttpQueryDataAvailable(request.0, &mut avail) == 0 || avail == 0 {
                break;
            }
            let remaining = MAX_LAN_BODY_BYTES.saturating_sub(out.len());
            if remaining == 0 {
                return Err(DomainError::Io(format!(
                    "resposta HTTPS de {host}:{port} excedeu limite maximo de {MAX_LAN_BODY_BYTES} bytes"
                )));
            }
            let to_read = (avail as usize).min(remaining).min(8192);
            let mut chunk = vec![0u8; to_read];
            let mut read_now: u32 = 0;
            if WinHttpReadData(
                request.0,
                chunk.as_mut_ptr().cast::<c_void>(),
                to_read as u32,
                &mut read_now,
            ) == 0
                || read_now == 0
            {
                break;
            }
            out.extend_from_slice(&chunk[..read_now as usize]);
        }

        Ok((status_code as u16, out))
    }
}

pub fn send_peer_http_json(
    db: &DatabaseManager,
    peer_ip: &str,
    peer_port: u16,
    method: &str,
    path: &str,
    body: &serde_json::Value,
    auth: Option<(&str, &str, &str)>, // (my_installation_id, shared_secret_hex, outbound_session_token)
) -> Result<(u16, serde_json::Value), DomainError> {
    send_peer_http_json_with_policy(db, peer_ip, peer_port, method, path, body, auth, None)
}

#[allow(clippy::too_many_arguments)]
pub fn send_peer_http_json_with_policy(
    db: &DatabaseManager,
    peer_ip: &str,
    peer_port: u16,
    method: &str,
    path: &str,
    body: &serde_json::Value,
    auth: Option<(&str, &str, &str)>,
    blocked_console_port: Option<u16>,
) -> Result<(u16, serde_json::Value), DomainError> {
    let started = Instant::now();
    validate_no_crlf(method, "method")?;
    validate_no_crlf(path, "path")?;
    let net_cfg = load_universal_live_network_config(db);
    let allow_public =
        net_cfg.connectivity_mode == "internet_relay" || peer_ip.trim().starts_with("https://");
    let parsed_ep =
        validate_outbound_peer_target(peer_ip, Some(peer_port), allow_public, blocked_console_port)?;
    let full_path = parsed_ep.full_request_path(path);
    validate_no_crlf(&full_path, "full_path")?;
    let host_hdr = parsed_ep.host_header();
    validate_no_crlf(&host_hdr, "Host")?;
    let display_url = parsed_ep.display_url(path);

    let body_bytes = if method.eq_ignore_ascii_case("GET") {
        Vec::new()
    } else {
        serde_json::to_vec(body).unwrap_or_else(|_| b"{}".to_vec())
    };

    // Always sign canonical API `path` so reverse proxies with a base_path prefix verify HMAC cleanly.
    let mut auth_headers: Vec<(String, String)> = Vec::new();
    if let Some((my_id, shared_secret, session_token)) = auth {
        validate_no_crlf(my_id, "X-UCH-Peer-Id")?;
        validate_no_crlf(session_token, "X-UCH-Session-Token")?;
        let ts = Utc::now().timestamp();
        let nonce = Uuid::new_v4().simple().to_string();
        let sig = sign_lan_request(shared_secret, method, path, ts, &nonce, &body_bytes);
        auth_headers.push(("X-UCH-Peer-Id".to_string(), my_id.to_string()));
        auth_headers.push(("X-UCH-Timestamp".to_string(), ts.to_string()));
        auth_headers.push(("X-UCH-Nonce".to_string(), nonce));
        auth_headers.push(("X-UCH-Session-Token".to_string(), session_token.to_string()));
        auth_headers.push(("X-UCH-Signature".to_string(), sig));
    }

    let (status, resp_body) = match parsed_ep.scheme {
        PeerEndpointScheme::Https => {
            #[cfg(windows)]
            {
                // H3: Pre-validate resolved IPs when DNS resolves locally so HTTPS reverse proxies
                // cannot point at cloud metadata (169.254.169.254) or the local console HTTP port.
                if let Ok(resolved) = (parsed_ep.host.as_str(), parsed_ep.port).to_socket_addrs() {
                    for addr in resolved {
                        validate_resolved_peer_ip(
                            addr.ip(),
                            addr.port(),
                            true,
                            blocked_console_port,
                        )?;
                    }
                }
                send_https_via_winhttp(
                    &parsed_ep.host,
                    parsed_ep.port,
                    method,
                    &full_path,
                    &auth_headers,
                    &body_bytes,
                )?
            }
            #[cfg(not(windows))]
            {
                return Err(DomainError::Validation(
                    "transporte HTTPS para peer remoto requer Windows WinHTTP".to_string(),
                ));
            }
        }
        PeerEndpointScheme::Http => {
            let resolved_addrs: Vec<SocketAddr> = (parsed_ep.host.as_str(), parsed_ep.port)
                .to_socket_addrs()
                .map_err(|e| {
                    DomainError::Io(format!(
                        "falha ao resolver peer '{}:{}': {e}",
                        parsed_ep.host, parsed_ep.port
                    ))
                })?
                .collect();
            let sock_addr = resolved_addrs
                .iter()
                .copied()
                .find(SocketAddr::is_ipv4)
                .or_else(|| resolved_addrs.first().copied())
                .ok_or_else(|| {
                    DomainError::Io(format!(
                        "nenhum endereco IP encontrado para '{}:{}'",
                        parsed_ep.host, parsed_ep.port
                    ))
                })?;

            // H3: Validate resolved SocketAddr right before TCP connect (blocks DNS rebinding to metadata/console).
            validate_resolved_peer_ip(
                sock_addr.ip(),
                sock_addr.port(),
                allow_public,
                blocked_console_port,
            )?;

            let mut stream = StdTcpStream::connect_timeout(&sock_addr, Duration::from_secs(3))
                .map_err(|e| {
                    DomainError::Io(format!(
                        "falha ao conectar ao peer {}:{} ({sock_addr}): {e}",
                        parsed_ep.host, parsed_ep.port
                    ))
                })?;
            let _ = stream.set_read_timeout(Some(LAN_IO_TIMEOUT));
            let _ = stream.set_write_timeout(Some(LAN_IO_TIMEOUT));

            let mut req = format!(
                "{method} {full_path} HTTP/1.1\r\nHost: {host_hdr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
                body_bytes.len()
            );
            for (k, v) in &auth_headers {
                req.push_str(&format!("{k}: {v}\r\n"));
            }
            req.push_str("\r\n");

            stream
                .write_all(req.as_bytes())
                .and_then(|_| stream.write_all(&body_bytes))
                .and_then(|_| stream.flush())
                .map_err(|e| {
                    DomainError::Io(format!(
                        "falha ao enviar requisicao para {host_hdr}: {e}"
                    ))
                })?;

            // H3: Strict upper bound on inbound peer HTTP response to prevent OOM DoS.
            let mut raw_resp = Vec::new();
            let read_res = stream
                .take((MAX_PEER_RESPONSE_BYTES + 1) as u64)
                .read_to_end(&mut raw_resp);
            if raw_resp.len() > MAX_PEER_RESPONSE_BYTES {
                return Err(DomainError::Io(format!(
                    "resposta HTTP de {host_hdr} excedeu limite maximo de {MAX_PEER_RESPONSE_BYTES} bytes"
                )));
            }
            if let (true, Err(e)) = (raw_resp.is_empty(), read_res) {
                return Err(DomainError::Io(format!(
                    "falha ao ler resposta HTTP de {host_hdr}: {e}"
                )));
            }
            let Some(head_end) = find_header_end(&raw_resp) else {
                return Err(DomainError::Io(format!(
                    "resposta HTTP invalida de {host_hdr}"
                )));
            };
            let head = String::from_utf8_lossy(&raw_resp[..head_end]);
            let status: u16 = head
                .lines()
                .next()
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|s| s.parse::<u16>().ok())
                .unwrap_or(500);
            (status, raw_resp[head_end + 4..].to_vec())
        }
    };

    let latency_ms = started.elapsed().as_millis() as i64;
    let parsed: serde_json::Value = serde_json::from_slice(&resp_body).unwrap_or_else(
        |_| serde_json::json!({ "raw": String::from_utf8_lossy(&resp_body).to_string() }),
    );

    let connected_repo = XboxConnectedRepository::new(db.clone());
    let _ = connected_repo.record_network_log(
        NetworkLayerKind::PeerLan,
        method,
        &display_url,
        Some(i64::from(status)),
        Some(latency_ms),
        if (200..300).contains(&status) {
            "ok"
        } else {
            "error"
        },
        &format!("outbound peer call ({} bytes)", resp_body.len()),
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
    raw_target: String,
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

async fn write_lan_json_response(
    stream: &mut TcpStream,
    status: u16,
    reason: &'static str,
    json: &serde_json::Value,
    extra_headers: &str,
) -> std::io::Result<usize> {
    let body = serde_json::to_vec(json).unwrap_or_else(|_| b"{}".to_vec());
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\n{extra_headers}X-Universal-Console-Hub-LAN: 1\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(&body).await?;
    stream.flush().await?;
    Ok(body.len())
}

async fn run_lan_http_accept_loop(
    listener: TcpListener,
    db: DatabaseManager,
    inner: Arc<LanRuntimeInner>,
    mut shutdown_rx: oneshot::Receiver<()>,
) {
    // M1-LAN: Bound concurrent LAN HTTP tasks to prevent resource exhaustion under flood.
    let conn_semaphore = Arc::new(Semaphore::new(MAX_LAN_CONCURRENT_CONNECTIONS));
    loop {
        tokio::select! {
            _ = &mut shutdown_rx => break,
            accept_res = listener.accept() => {
                match accept_res {
                    Ok((mut stream, remote_addr)) => {
                        match Arc::clone(&conn_semaphore).try_acquire_owned() {
                            Ok(permit) => {
                                let db_conn = db.clone();
                                let bound_port = inner.http_addr.port();
                                let pair_limiter = inner.pair_rate_limiter.clone();
                                tokio::spawn(async move {
                                    let _permit = permit;
                                    let _ = handle_lan_connection(
                                        stream,
                                        remote_addr,
                                        db_conn,
                                        bound_port,
                                        pair_limiter,
                                    )
                                    .await;
                                });
                            }
                            Err(_) => {
                                tokio::spawn(async move {
                                    let _ = write_lan_json_response(
                                        &mut stream,
                                        503,
                                        "Service Unavailable",
                                        &serde_json::json!({ "error": "servidor LAN sobrecarregado; tente novamente" }),
                                        "Retry-After: 2\r\n",
                                    )
                                    .await;
                                });
                            }
                        }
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

async fn read_lan_request(
    stream: &mut TcpStream,
) -> Result<Option<ParsedLanRequest>, (u16, &'static str, &'static str)> {
    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 2048];
    let header_end = loop {
        let n = match tokio::time::timeout(LAN_IO_TIMEOUT, stream.read(&mut chunk)).await {
            Ok(Ok(n)) => n,
            Ok(Err(_)) | Err(_) => {
                if buf.is_empty() {
                    return Ok(None);
                }
                return Err((408, "Request Timeout", "timeout ao ler requisicao HTTP LAN"));
            }
        };
        if n == 0 {
            if buf.is_empty() {
                return Ok(None);
            }
            return Err((400, "Bad Request", "cabecalhos HTTP LAN incompletos"));
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = find_header_end(&buf) {
            if pos > MAX_LAN_HEADER_BYTES {
                return Err((
                    431,
                    "Request Header Fields Too Large",
                    "cabecalhos HTTP LAN excedem o limite permitido",
                ));
            }
            break pos;
        }
        if buf.len() > MAX_LAN_HEADER_BYTES {
            return Err((
                431,
                "Request Header Fields Too Large",
                "cabecalhos HTTP LAN excedem o limite permitido",
            ));
        }
    };

    let head = std::str::from_utf8(&buf[..header_end])
        .map_err(|_| (400, "Bad Request", "cabecalhos HTTP LAN com UTF-8 invalido"))?;
    let mut lines = head.split("\r\n");
    let req_line = lines
        .next()
        .ok_or((400, "Bad Request", "linha de requisicao HTTP LAN ausente"))?;
    let mut parts = req_line.split_whitespace();
    let method = parts
        .next()
        .ok_or((400, "Bad Request", "metodo HTTP LAN ausente"))?
        .to_ascii_uppercase();
    let raw_target = parts
        .next()
        .ok_or((400, "Bad Request", "alvo HTTP LAN ausente"))?
        .to_string();
    let http_version = parts
        .next()
        .ok_or((400, "Bad Request", "versao HTTP LAN ausente"))?;
    if !http_version.starts_with("HTTP/1.") || parts.next().is_some() || !raw_target.starts_with('/')
    {
        return Err((
            400,
            "Bad Request",
            "linha de requisicao HTTP LAN malformada",
        ));
    }

    let path = raw_target
        .split_once('?')
        .map(|(p, _)| p)
        .unwrap_or(raw_target.as_str())
        .to_string();

    let mut headers = Vec::new();
    let mut content_length: Option<usize> = None;
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let Some((k, v)) = line.split_once(':') else {
            return Err((400, "Bad Request", "cabecalho HTTP LAN malformado"));
        };
        let key = k.trim().to_string();
        let val = v.trim().to_string();
        if key.is_empty() {
            return Err((400, "Bad Request", "nome de cabecalho HTTP LAN vazio"));
        }
        if key.eq_ignore_ascii_case("transfer-encoding") {
            return Err((
                501,
                "Not Implemented",
                "Transfer-Encoding nao suportado no servidor LAN",
            ));
        }
        if key.eq_ignore_ascii_case("content-length") {
            if content_length.is_some() {
                return Err((
                    400,
                    "Bad Request",
                    "cabecalho Content-Length duplicado nao permitido",
                ));
            }
            let parsed_len = val.parse::<usize>().map_err(|_| {
                (
                    400,
                    "Bad Request",
                    "cabecalho Content-Length numerico invalido",
                )
            })?;
            content_length = Some(parsed_len);
        }
        headers.push((key, val));
    }

    let expected_len = content_length.unwrap_or(0);
    if expected_len > MAX_LAN_BODY_BYTES {
        return Err((
            413,
            "Payload Too Large",
            "corpo da requisicao LAN excede o limite maximo permitido",
        ));
    }

    let body_start = header_end + 4;
    let mut body = if buf.len() > body_start {
        buf[body_start..].to_vec()
    } else {
        Vec::new()
    };
    while body.len() < expected_len {
        let rem = expected_len - body.len();
        let to_read = rem.min(chunk.len());
        let n = match tokio::time::timeout(LAN_IO_TIMEOUT, stream.read(&mut chunk[..to_read])).await
        {
            Ok(Ok(n)) => n,
            Ok(Err(_)) | Err(_) => {
                return Err((
                    400,
                    "Bad Request",
                    "corpo da requisicao HTTP LAN incompleto ou timeout",
                ));
            }
        };
        if n == 0 {
            return Err((
                400,
                "Bad Request",
                "corpo da requisicao HTTP LAN truncado antes de Content-Length",
            ));
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(expected_len);

    Ok(Some(ParsedLanRequest {
        method,
        path,
        raw_target,
        headers,
        body,
    }))
}

async fn handle_lan_connection(
    mut stream: TcpStream,
    remote_addr: SocketAddr,
    db: DatabaseManager,
    bound_port: u16,
    pair_rate_limiter: PairRateLimiter,
) -> std::io::Result<()> {
    let started = Instant::now();
    let req = match read_lan_request(&mut stream).await {
        Ok(Some(req)) => req,
        Ok(None) => return Ok(()),
        Err((status, reason, err_msg)) => {
            let _ = write_lan_json_response(
                &mut stream,
                status,
                reason,
                &serde_json::json!({ "error": err_msg }),
                "",
            )
            .await;
            return Ok(());
        }
    };
    let (status, reason, json) = route_lan_request(
        &db,
        &req,
        &remote_addr.ip().to_string(),
        bound_port,
        &pair_rate_limiter,
    );
    let retry_after_hdr = if status == 429 {
        let secs = json
            .get("retryAfterSeconds")
            .and_then(|v| v.as_u64())
            .unwrap_or(PAIR_RATE_LIMIT_WINDOW_SECS);
        format!("Retry-After: {secs}\r\n")
    } else {
        String::new()
    };
    let body_len = write_lan_json_response(&mut stream, status, reason, &json, &retry_after_hdr).await?;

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
            "inbound LAN peer {} ({body_len} bytes)",
            remote_addr.ip()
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

    // H5: Fail closed on session_token_expires_at (NULL, malformed, or <= now -> 401).
    let Some(exp_raw) = peer_auth.peer.session_token_expires_at.as_deref() else {
        return Err((
            401,
            "Unauthorized",
            serde_json::json!({ "error": "token de sessao LAN sem data de expiracao" }),
        ));
    };
    let Ok(exp_dt) = chrono::DateTime::parse_from_rfc3339(exp_raw.trim()) else {
        return Err((
            401,
            "Unauthorized",
            serde_json::json!({ "error": "data de expiracao do token LAN invalida" }),
        ));
    };
    if exp_dt.with_timezone(&Utc) <= Utc::now() {
        return Err((
            401,
            "Unauthorized",
            serde_json::json!({ "error": "token de sessao LAN expirado" }),
        ));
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

    // M2: Verify HMAC over the full raw request target (including any ?query parameters).
    let secret = peer_auth.shared_secret_hex.as_deref().unwrap_or("");
    let expected_sig = sign_lan_request(secret, &req.method, &req.raw_target, ts, nonce, &req.body);
    if secret.is_empty() || !constant_time_eq(&expected_sig, sig) {
        return Err((
            401,
            "Unauthorized",
            serde_json::json!({ "error": "assinatura HMAC-SHA256 LAN invalida" }),
        ));
    }

    // Anti-replay nonce check persisted in SQLite (with lazy expiry pruning).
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

/// M4-LAN: Logs internal database/IO errors server-side and never leaks SQLite/OS internals
/// to remote LAN peers.
fn sanitize_lan_domain_error(
    context: &str,
    err: &DomainError,
) -> (u16, &'static str, serde_json::Value) {
    match err {
        DomainError::Validation(msg) => (400, "Bad Request", serde_json::json!({ "error": msg })),
        DomainError::NotFound(msg) => (404, "Not Found", serde_json::json!({ "error": msg })),
        DomainError::Conflict(msg) => (409, "Conflict", serde_json::json!({ "error": msg })),
        _ => {
            tracing::error!(context, error = %err, "LAN peer sync internal error");
            (
                500,
                "Internal Server Error",
                serde_json::json!({ "error": "erro interno no servidor LAN" }),
            )
        }
    }
}

/// H4: Prevents a paired peer from impersonating a local profile XUID or another paired peer's XUID.
fn ensure_xuid_belongs_to_peer(
    live_repo: &XboxLiveRepository,
    lan_repo: &XboxLanRepository,
    peer_auth: &LanPeerAuthMaterial,
    claimed_xuid: &str,
) -> Result<(), (u16, &'static str, serde_json::Value)> {
    let clean = claimed_xuid.trim();
    if clean.is_empty() {
        return Ok(());
    }
    let matches_local = live_repo
        .list_profiles()
        .is_ok_and(|profiles| profiles.iter().any(|p| p.xuid.eq_ignore_ascii_case(clean)));
    if matches_local {
        return Err((
            403,
            "Forbidden",
            serde_json::json!({ "error": "peer remoto nao pode agir em nome de um perfil local" }),
        ));
    }
    let matches_other_peer = lan_repo.list_peers().is_ok_and(|peers| {
        peers.iter().any(|other| {
            other.installation_id != peer_auth.peer.installation_id
                && !other.active_profile_xuid.is_empty()
                && other.active_profile_xuid.eq_ignore_ascii_case(clean)
        })
    });
    if matches_other_peer {
        return Err((
            403,
            "Forbidden",
            serde_json::json!({ "error": "peer remoto nao pode agir em nome de outro peer LAN" }),
        ));
    }
    Ok(())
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
    pair_rate_limiter: &PairRateLimiter,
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
            let net_cfg = load_universal_live_network_config(db);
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
                    "publicHubEndpoint": net_cfg.public_hub_endpoint,
                    "publicRelayEndpoint": net_cfg.public_relay_endpoint,
                    "connectivityMode": net_cfg.connectivity_mode,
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
        // Hardened with per-IP brute-force rate limiting (max 5 failed attempts / 5 min -> 429 Retry-After).
        ("POST", "/api/v1/lan/pair/request") => {
            if let Some(retry_after) = pair_rate_limiter.check_retry_after(remote_ip) {
                return (
                    429,
                    "Too Many Requests",
                    serde_json::json!({
                        "error": "muitas tentativas de pareamento incorretas; aguarde antes de tentar novamente",
                        "code": "PAIR_RATE_LIMITED",
                        "retryAfterSeconds": retry_after,
                    }),
                );
            }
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

            // C3: Verify PIN expiry and PIN equality STRICTLY BEFORE mutating any peer record,
            // so a wrong PIN can NEVER overwrite last_ip or downgrade an already-paired peer!
            let pin_expired = chrono::DateTime::parse_from_rfc3339(
                my_id.pairing_code_expires_at.trim(),
            )
            .map(|dt| dt.with_timezone(&Utc) <= Utc::now())
            .unwrap_or(true);
            if pin_expired {
                let fails = pair_rate_limiter.record_failure(remote_ip);
                if fails >= PAIR_RATE_LIMIT_MAX_FAILURES {
                    let _ = lan_repo.rotate_pairing_code();
                }
                return (
                    403,
                    "Forbidden",
                    serde_json::json!({ "error": "codigo de pareamento expirado" }),
                );
            }
            if !constant_time_eq(&my_id.pairing_code, pairing_code) {
                let fails = pair_rate_limiter.record_failure(remote_ip);
                if fails >= PAIR_RATE_LIMIT_MAX_FAILURES {
                    let _ = lan_repo.rotate_pairing_code();
                }
                // Only mark non-paired existing peers as pending; never touch/downgrade paired peers.
                let is_non_paired_existing = lan_repo
                    .get_peer(peer_inst_id)
                    .ok()
                    .flatten()
                    .is_some_and(|p| p.trust_status != LanTrustStatus::Paired);
                if is_non_paired_existing {
                    let _ = lan_repo.set_peer_pairing_pending(
                        peer_inst_id,
                        LanTrustStatus::PairingPendingIn,
                        nonce_a,
                    );
                }
                return (
                    403,
                    "Forbidden",
                    serde_json::json!({ "error": "codigo PIN de pareamento incorreto" }),
                );
            }

            pair_rate_limiter.clear_ip(remote_ip);

            let (peer_store_host, peer_store_port) = body
                .get("publicHubEndpoint")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .and_then(|raw| {
                    validate_outbound_peer_target(raw, None, true, None)
                        .ok()
                        .map(|parsed| (parsed.storage_host_value(), parsed.port))
                })
                .unwrap_or_else(|| (remote_ip.to_string(), peer_http_port));

            if let Err(e) = lan_repo.upsert_authenticated_peer(DiscoveredPeerInput {
                installation_id: peer_inst_id.to_string(),
                display_name: peer_name.to_string(),
                identity_fingerprint: peer_fp.to_string(),
                last_ip: peer_store_host,
                lan_http_port: peer_store_port,
                system_link_port: peer_sl_port,
                active_profile_xuid: active_xuid,
                active_gamertag: active_gt,
                active_gamerscore: active_gs,
                presence_state: "online".to_string(),
                current_title_id_hex: None,
                current_game_title: String::new(),
            }) {
                return sanitize_lan_domain_error("pair_request_upsert_peer", &e);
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
                return sanitize_lan_domain_error("pair_request_complete", &e);
            }

            // C3: Rotate the 6-digit pairing PIN immediately after every successful pairing.
            let _ = lan_repo.rotate_pairing_code();

            let my_active = resolve_local_active_profile(&live_repo);
            let my_net_cfg = load_universal_live_network_config(db);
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
                    "publicHubEndpoint": my_net_cfg.public_hub_endpoint,
                    "publicRelayEndpoint": my_net_cfg.public_relay_endpoint,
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
            if let Err(resp) = ensure_xuid_belongs_to_peer(&live_repo, &lan_repo, &peer_auth, &xuid)
            {
                return resp;
            }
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

            let effective_last_ip = if peer_auth.peer.last_ip.starts_with("http://")
                || peer_auth.peer.last_ip.starts_with("https://")
                || (!peer_auth.peer.last_ip.is_empty()
                    && peer_auth.peer.last_ip.parse::<IpAddr>().is_err())
            {
                peer_auth.peer.last_ip.clone()
            } else {
                remote_ip.to_string()
            };

            let _ = lan_repo.upsert_authenticated_peer(DiscoveredPeerInput {
                installation_id: peer_auth.peer.installation_id,
                display_name: peer_auth.peer.display_name,
                identity_fingerprint: peer_auth.peer.identity_fingerprint,
                last_ip: effective_last_ip,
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
            if let Err(resp) =
                ensure_xuid_belongs_to_peer(&live_repo, &lan_repo, &peer_auth, &sender_xuid)
            {
                return resp;
            }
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
                Err(e) => sanitize_lan_domain_error("sync_friend_request", &e),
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
            if let Ok(Some(existing_req)) = lan_repo.get_remote_friend_request(req_id) {
                // H4: Bind friend-respond strictly to the peer that owns this request.
                if existing_req.peer_installation_id != peer_auth.peer.installation_id {
                    return (
                        403,
                        "Forbidden",
                        serde_json::json!({ "error": "pedido de amizade pertence a outro peer LAN" }),
                    );
                }
                match lan_repo.respond_remote_friend_request_scoped(
                    None,
                    Some(&peer_auth.peer.installation_id),
                    req_id,
                    status,
                ) {
                    Ok(r) => (200, "OK", serde_json::json!({ "ok": true, "request": r })),
                    Err(e) => sanitize_lan_domain_error("sync_friend_respond", &e),
                }
            } else if status == "accepted" {
                // Fallback if request row was reconciled by XUID
                let remote_xuid = body
                    .get("responderXuid")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&peer_auth.peer.active_profile_xuid)
                    .to_string();
                if let Err(resp) =
                    ensure_xuid_belongs_to_peer(&live_repo, &lan_repo, &peer_auth, &remote_xuid)
                {
                    return resp;
                }
                if !peer_auth.peer.active_profile_xuid.is_empty()
                    && !remote_xuid.eq_ignore_ascii_case(&peer_auth.peer.active_profile_xuid)
                {
                    return (
                        403,
                        "Forbidden",
                        serde_json::json!({ "error": "responderXuid nao corresponde ao peer autenticado" }),
                    );
                }
                if let Some(local_profile) = resolve_local_active_profile(&live_repo) {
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
                            peer_installation_id: peer_auth.peer.installation_id.clone(),
                            remote_xuid,
                            remote_gamertag: remote_gt,
                            remote_gamerscore: remote_gs,
                            message: String::new(),
                            status: "pending".to_string(),
                            created_at: now_utc_rfc3339(),
                        })
                    {
                        let _ = lan_repo.respond_remote_friend_request_scoped(
                            None,
                            Some(&peer_auth.peer.installation_id),
                            &up.id,
                            "accepted",
                        );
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
            let remote_xuid = body
                .get("removerXuid")
                .and_then(|v| v.as_str())
                .unwrap_or(&peer_auth.peer.active_profile_xuid)
                .trim();
            if remote_xuid.is_empty() {
                return (
                    400,
                    "Bad Request",
                    serde_json::json!({ "error": "removerXuid obrigatorio" }),
                );
            }
            if let Err(resp) =
                ensure_xuid_belongs_to_peer(&live_repo, &lan_repo, &peer_auth, remote_xuid)
            {
                return resp;
            }
            if let Some(local_profile) = resolve_local_active_profile(&live_repo) {
                // H4: Verify removerXuid actually belongs to peer_auth (active XUID or projected friend note).
                let expected_note = format!("lan_peer:{}", peer_auth.peer.installation_id);
                let matches_active = !peer_auth.peer.active_profile_xuid.is_empty()
                    && peer_auth
                        .peer
                        .active_profile_xuid
                        .eq_ignore_ascii_case(remote_xuid);
                let matches_projected_friend = live_repo
                    .list_friends(&local_profile.id)
                    .unwrap_or_default()
                    .into_iter()
                    .any(|f| {
                        f.friend_xuid.eq_ignore_ascii_case(remote_xuid)
                            && f.notes == expected_note
                    });
                if !matches_active && !matches_projected_friend {
                    return (
                        403,
                        "Forbidden",
                        serde_json::json!({ "error": "removerXuid nao pertence ao peer autenticado" }),
                    );
                }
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
            if let Err(resp) =
                ensure_xuid_belongs_to_peer(&live_repo, &lan_repo, &peer_auth, &sender_xuid)
            {
                return resp;
            }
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
                Err(e) => sanitize_lan_domain_error("sync_message", &e),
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
            let claimed_host_inst = body
                .get("hostInstallationId")
                .and_then(|v| v.as_str())
                .unwrap_or(&peer_auth.peer.installation_id)
                .trim();
            // H4: A peer can only upsert LAN sessions hosted by itself.
            if claimed_host_inst != peer_auth.peer.installation_id {
                return (
                    403,
                    "Forbidden",
                    serde_json::json!({ "error": "peer remoto nao pode alterar sessao LAN hospedada por outro Hub" }),
                );
            }
            let owned_by_other_host = lan_repo
                .get_lan_session(&id)
                .ok()
                .flatten()
                .is_some_and(|ex| ex.host_installation_id != peer_auth.peer.installation_id);
            if owned_by_other_host {
                return (
                    403,
                    "Forbidden",
                    serde_json::json!({ "error": "sessao LAN pertence a outro host" }),
                );
            }
            let host_xuid = body
                .get("hostXuid")
                .and_then(|v| v.as_str())
                .unwrap_or(&peer_auth.peer.active_profile_xuid)
                .to_string();
            if let Err(resp) =
                ensure_xuid_belongs_to_peer(&live_repo, &lan_repo, &peer_auth, &host_xuid)
            {
                return resp;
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
            if let Err(e) = validate_synced_host_ip(&host_ip) {
                return sanitize_lan_domain_error("sync_session_upsert_ip", &e);
            }
            let now = now_utc_rfc3339();
            match lan_repo.upsert_lan_session(UpsertLanSessionInput {
                id,
                host_installation_id: peer_auth.peer.installation_id,
                host_xuid,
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
                Err(e) => sanitize_lan_domain_error("sync_session_upsert", &e),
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
            let joiner_xuid = body
                .get("xuid")
                .and_then(|v| v.as_str())
                .unwrap_or(&peer_auth.peer.active_profile_xuid)
                .to_string();
            if let Err(resp) =
                ensure_xuid_belongs_to_peer(&live_repo, &lan_repo, &peer_auth, &joiner_xuid)
            {
                return resp;
            }
            let participant = LanSessionParticipant {
                installation_id: peer_auth.peer.installation_id,
                xuid: joiner_xuid,
                gamertag: body
                    .get("gamertag")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&peer_auth.peer.active_gamertag)
                    .to_string(),
                joined_at: now_utc_rfc3339(),
            };
            match lan_repo.join_lan_session(session_id, participant) {
                Ok(s) => (200, "OK", serde_json::json!({ "ok": true, "session": s })),
                Err(e) => sanitize_lan_domain_error("sync_session_join", &e),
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
                .unwrap_or(&peer_auth.peer.active_profile_xuid)
                .trim();
            if let Err(resp) = ensure_xuid_belongs_to_peer(&live_repo, &lan_repo, &peer_auth, xuid)
            {
                return resp;
            }
            // H4: Peer cannot evict host or another peer's participant from a LAN session!
            if let Ok(Some(sess)) = lan_repo.get_lan_session(session_id) {
                if sess.host_installation_id != peer_auth.peer.installation_id
                    && sess.host_xuid.eq_ignore_ascii_case(xuid)
                {
                    return (
                        403,
                        "Forbidden",
                        serde_json::json!({ "error": "peer remoto nao pode remover o host da sessao LAN" }),
                    );
                }
                let belongs_to_peer = sess.participants.iter().any(|p| {
                    p.installation_id == peer_auth.peer.installation_id
                        && p.xuid.eq_ignore_ascii_case(xuid)
                }) || (!peer_auth.peer.active_profile_xuid.is_empty()
                    && peer_auth
                        .peer
                        .active_profile_xuid
                        .eq_ignore_ascii_case(xuid));
                if !belongs_to_peer {
                    return (
                        403,
                        "Forbidden",
                        serde_json::json!({ "error": "peer remoto nao pode remover outro jogador da sessao LAN" }),
                    );
                }
            }
            match lan_repo.leave_lan_session(session_id, xuid) {
                Ok(s) => (200, "OK", serde_json::json!({ "ok": true, "session": s })),
                Err(e) => sanitize_lan_domain_error("sync_session_leave", &e),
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
            if let Err(resp) =
                ensure_xuid_belongs_to_peer(&live_repo, &lan_repo, &peer_auth, &sender_xuid)
            {
                return resp;
            }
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
                Err(e) => sanitize_lan_domain_error("sync_session_invite", &e),
            }
        }

        // ETAPA 1.2b — Signed Hub-to-Hub 3D Avatar 1000-byte Binary Manifest Sync
        ("POST", "/api/v1/lan/sync/avatar") => {
            let peer_auth = match verify_signed_lan_peer(&lan_repo, req) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let Ok(body) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return (
                    400,
                    "Bad Request",
                    serde_json::json!({ "error": "JSON inválido para manifesto de avatar LAN" }),
                );
            };
            let remote_xuid = body
                .get("xuid")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&peer_auth.peer.active_profile_xuid);
            if let Err(resp) =
                ensure_xuid_belongs_to_peer(&live_repo, &lan_repo, &peer_auth, remote_xuid)
            {
                return resp;
            }
            let remote_gt = body
                .get("gamertag")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&peer_auth.peer.active_gamertag);
            let Some(manifest_b64) = body
                .get("manifest_b64")
                .or_else(|| body.get("manifestB64"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                return (
                    400,
                    "Bad Request",
                    serde_json::json!({
                        "error": "Campo 'manifest_b64' obrigatório (1000 bytes X_AVATAR_METADATA em Base64)"
                    }),
                );
            };
            let Some(decoded) =
                crate::domain::xbox_live::decode_base64_bounded(manifest_b64, 1024)
            else {
                return (
                    400,
                    "Bad Request",
                    serde_json::json!({
                        "error": "manifest_b64 inválido: Base64 malformado ou excede 1000 bytes (X_AVATAR_METADATA)"
                    }),
                );
            };
            if decoded.len()
                != crate::infrastructure::db::xbox_phase7_repo::X_AVATAR_METADATA_BYTES
            {
                return (
                    400,
                    "Bad Request",
                    serde_json::json!({
                        "error": format!(
                            "manifest_b64 inválido: esperado exatamente 1000 bytes (X_AVATAR_METADATA), recebido {} bytes",
                            decoded.len()
                        )
                    }),
                );
            }
            let body_type_code = body
                .get("bodyTypeCode")
                .or_else(|| body.get("body_type_code"))
                .and_then(|v| v.as_i64());
            let phase7_repo =
                crate::infrastructure::db::xbox_phase7_repo::XboxPhase7Repository::new(db.clone());
            // H4: Reject overwriting an avatar manifest owned by the local Hub or another paired peer.
            let avatar_owned_by_other = phase7_repo
                .get_avatar_manifest_by_xuid(remote_xuid)
                .ok()
                .flatten()
                .is_some_and(|existing_av| {
                    !existing_av.is_remote_lan
                        || existing_av.peer_installation_id.as_deref()
                            != Some(peer_auth.peer.installation_id.as_str())
                });
            if avatar_owned_by_other {
                return (
                    403,
                    "Forbidden",
                    serde_json::json!({ "error": "manifesto de avatar pertence a outro Hub/peer" }),
                );
            }
            match phase7_repo.upsert_remote_avatar_manifest(
                &peer_auth.peer.installation_id,
                remote_xuid,
                remote_gt,
                &decoded,
                body_type_code,
            ) {
                Ok(saved) => (
                    200,
                    "OK",
                    serde_json::json!({
                        "ok": true,
                        "xuid": saved.xuid,
                        "manifestSha256": saved.manifest_sha256,
                        "bodyTypeCode": saved.body_type_code,
                        "sizeBytes": crate::infrastructure::db::xbox_phase7_repo::X_AVATAR_METADATA_BYTES,
                        "syncedAt": saved.synced_at,
                    }),
                ),
                Err(e) => sanitize_lan_domain_error("sync_avatar", &e),
            }
        }

        // Phase 7 — Signed Hub-to-Hub Party Sync & Party Invites + Beacons
        ("POST", "/api/v1/lan/sync/party") => {
            let peer_auth = match verify_signed_lan_peer(&lan_repo, req) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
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
            // H4: Cross-peer isolation on Party sync.
            let party_to_save = match phase7_repo.get_party_by_id(&party.id) {
                Ok(Some(existing)) => {
                    if existing.leader_installation_id == peer_auth.peer.installation_id {
                        if party.status == "closed" {
                            let _ = phase7_repo.apply_remote_party_disband(
                                &party.id,
                                &party.leader_xuid,
                                &party.leader_gamertag,
                            );
                        }
                        party
                    } else {
                        // Non-leader peer may NEVER close the party or mutate leader/settings.
                        let header_tampered = party.status == "closed"
                            || party.leader_installation_id != existing.leader_installation_id
                            || !party.leader_xuid.eq_ignore_ascii_case(&existing.leader_xuid)
                            || party.joinable != existing.joinable
                            || party.max_members != existing.max_members
                            || party.game_title != existing.game_title;
                        if header_tampered {
                            return (
                                403,
                                "Forbidden",
                                serde_json::json!({ "error": "apenas o lider da Party pode alterar ou encerrar este grupo" }),
                            );
                        }
                        let mut self_members = Vec::new();
                        let mut other_members = Vec::new();
                        for m in &party.members {
                            if m.installation_id == peer_auth.peer.installation_id {
                                if m.role.eq_ignore_ascii_case("leader") {
                                    return (
                                        403,
                                        "Forbidden",
                                        serde_json::json!({ "error": "peer nao-lider nao pode promover-se a lider da Party" }),
                                    );
                                }
                                if let Err(resp) = ensure_xuid_belongs_to_peer(
                                    &live_repo,
                                    &lan_repo,
                                    &peer_auth,
                                    &m.member_xuid,
                                ) {
                                    return resp;
                                }
                                self_members.push(m.clone());
                            } else {
                                other_members.push(m);
                            }
                        }
                        if self_members.is_empty() {
                            return (
                                403,
                                "Forbidden",
                                serde_json::json!({ "error": "peer nao-lider nao pode sobrescrever Party de outro Hub" }),
                            );
                        }
                        if !other_members.is_empty() {
                            let existing_others: Vec<_> = existing
                                .members
                                .iter()
                                .filter(|m| m.installation_id != peer_auth.peer.installation_id)
                                .collect();
                            if other_members.len() != existing_others.len() {
                                return (
                                    403,
                                    "Forbidden",
                                    serde_json::json!({ "error": "peer nao-lider nao pode adicionar ou remover outros membros da Party" }),
                                );
                            }
                            for om in &other_members {
                                let matches_existing = existing_others.iter().any(|em| {
                                    em.member_xuid.eq_ignore_ascii_case(&om.member_xuid)
                                        && em.installation_id == om.installation_id
                                        && em.role == om.role
                                        && em.connection_state == om.connection_state
                                });
                                if !matches_existing {
                                    return (
                                        403,
                                        "Forbidden",
                                        serde_json::json!({ "error": "peer nao-lider nao pode alterar outros membros da Party" }),
                                    );
                                }
                            }
                        }
                        let mut merged = existing;
                        merged
                            .members
                            .retain(|m| m.installation_id != peer_auth.peer.installation_id);
                        merged.members.extend(self_members);
                        if party.updated_at > merged.updated_at {
                            merged.updated_at = party.updated_at;
                        }
                        merged
                    }
                }
                Ok(None) => {
                    if party.leader_installation_id != peer_auth.peer.installation_id {
                        return (
                            403,
                            "Forbidden",
                            serde_json::json!({ "error": "peer remoto nao pode criar Party em nome de outro lider" }),
                        );
                    }
                    if let Err(resp) = ensure_xuid_belongs_to_peer(
                        &live_repo,
                        &lan_repo,
                        &peer_auth,
                        &party.leader_xuid,
                    ) {
                        return resp;
                    }
                    if party.status == "closed" {
                        let _ = phase7_repo.apply_remote_party_disband(
                            &party.id,
                            &party.leader_xuid,
                            &party.leader_gamertag,
                        );
                    }
                    party
                }
                Err(e) => return sanitize_lan_domain_error("sync_party_lookup", &e),
            };
            match phase7_repo.upsert_synced_party(&party_to_save) {
                Ok(saved) => (200, "OK", serde_json::json!({ "ok": true, "party": saved })),
                Err(e) => sanitize_lan_domain_error("sync_party", &e),
            }
        }

        // ETAPA 1.3b — Signed Hub-to-Hub Party Disband Broadcast
        ("POST", "/api/v1/lan/sync/party-disband") => {
            let peer_auth = match verify_signed_lan_peer(&lan_repo, req) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let Ok(body) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return (
                    400,
                    "Bad Request",
                    serde_json::json!({ "error": "JSON inválido para encerramento de Party LAN" }),
                );
            };
            let party_id = body
                .get("partyId")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .unwrap_or("");
            if party_id.is_empty() {
                return (
                    400,
                    "Bad Request",
                    serde_json::json!({ "error": "partyId obrigatório" }),
                );
            }
            let leader_xuid = body
                .get("leaderXuid")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&peer_auth.peer.active_profile_xuid);
            if let Err(resp) =
                ensure_xuid_belongs_to_peer(&live_repo, &lan_repo, &peer_auth, leader_xuid)
            {
                return resp;
            }
            let leader_gt = body
                .get("leaderGamertag")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&peer_auth.peer.active_gamertag);
            let phase7_repo =
                crate::infrastructure::db::xbox_phase7_repo::XboxPhase7Repository::new(db.clone());
            // H4: Strictly verify the sender peer owns (leads) the target party before disbanding!
            match phase7_repo.get_party_by_id(party_id) {
                Ok(Some(existing)) => {
                    if existing.leader_installation_id != peer_auth.peer.installation_id {
                        return (
                            403,
                            "Forbidden",
                            serde_json::json!({ "error": "peer remoto nao e o lider desta Party" }),
                        );
                    }
                }
                Ok(None) => {
                    return (
                        403,
                        "Forbidden",
                        serde_json::json!({ "error": "Party desconhecida ou nao liderada por este peer" }),
                    );
                }
                Err(e) => return sanitize_lan_domain_error("sync_party_disband_lookup", &e),
            }
            match phase7_repo.apply_remote_party_disband(party_id, leader_xuid, leader_gt) {
                Ok(notified) => (
                    200,
                    "OK",
                    serde_json::json!({
                        "ok": true,
                        "disbanded": true,
                        "partyId": party_id,
                        "notifiedMembers": notified,
                    }),
                ),
                Err(e) => sanitize_lan_domain_error("sync_party_disband", &e),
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
            if let Err(resp) =
                ensure_xuid_belongs_to_peer(&live_repo, &lan_repo, &peer_auth, &sender_xuid)
            {
                return resp;
            }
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
                    // H4: Only upsert embedded party snapshot if it is owned by peer_auth and
                    // does not overwrite an existing party led by another Hub/peer.
                    let can_upsert = party_rec.leader_installation_id
                        == peer_auth.peer.installation_id
                        && match phase7_repo.get_party_by_id(&party_rec.id) {
                            Ok(Some(ex)) => {
                                ex.leader_installation_id == peer_auth.peer.installation_id
                            }
                            Ok(None) => true,
                            Err(_) => false,
                        };
                    if can_upsert {
                        let _ = phase7_repo.upsert_synced_party(&party_rec);
                    }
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
                Ok(inv) => {
                    let _ = phase7_repo.record_notification(
                        &crate::infrastructure::db::xbox_phase7_repo::RecordNotificationInput {
                            recipient_xuid: local_profile.xuid.clone(),
                            category: "party_invite".to_string(),
                            notify_type: 4,
                            text: format!("Convite de Grupo de {sender_gt}"),
                            party_id: Some(party_id.clone()),
                            actor_xuid: if sender_xuid.is_empty() {
                                None
                            } else {
                                Some(sender_xuid.clone())
                            },
                            actor_gamertag: sender_gt.clone(),
                        },
                    );
                    (200, "OK", serde_json::json!({ "ok": true, "invite": inv }))
                }
                Err(e) => sanitize_lan_domain_error("sync_party_invite", &e),
            }
        }

        // ETAPA 3 — Signed Hub-to-Hub Universal Live XSession Sync (4-factor HMAC)
        ("POST", "/api/v1/lan/sync/xsession") => {
            let peer_auth = match verify_signed_lan_peer(&lan_repo, req) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let Ok(mut session) = serde_json::from_slice::<
                crate::domain::xbox_multiplayer::XSessionRecord,
            >(&req.body) else {
                return (
                    400,
                    "Bad Request",
                    serde_json::json!({ "error": "JSON de XSession inválido" }),
                );
            };
            if !remote_ip.is_empty()
                && (session.host_lan_ip.trim().is_empty()
                    || (session.host_lan_ip == "127.0.0.1" && remote_ip != "127.0.0.1"))
            {
                session.host_lan_ip = remote_ip.to_string();
            }
            if !remote_ip.is_empty() && remote_ip != "127.0.0.1" {
                if let Some(port_part) = session.relay_endpoint.strip_prefix("127.0.0.1:") {
                    session.relay_endpoint = format!("{remote_ip}:{port_part}");
                }
            }
            // H3: Validate hostLanIp & relayEndpoint before persistence.
            if let Err(e) = validate_synced_host_ip(&session.host_lan_ip) {
                return sanitize_lan_domain_error("sync_xsession_host_ip", &e);
            }
            if let Err(e) = validate_synced_relay_endpoint(&session.relay_endpoint) {
                return sanitize_lan_domain_error("sync_xsession_relay_ep", &e);
            }

            let mp_repo =
                crate::infrastructure::db::xbox_multiplayer_repo::XboxMultiplayerRepository::new(
                    db.clone(),
                );
            // H4: Strict host/peer isolation on XSession sync.
            let session_to_save = match mp_repo.get_xsession(&session.id) {
                Ok(Some(existing)) => {
                    if existing.host_installation_id == peer_auth.peer.installation_id {
                        // Peer is the legitimate host of this session.
                        if session.host_installation_id != peer_auth.peer.installation_id {
                            // Allow host migration only if the new host is an active participant.
                            let valid_migration = existing.participants.iter().any(|p| {
                                p.installation_id == session.host_installation_id
                                    && p.xuid.eq_ignore_ascii_case(&session.host_xuid)
                            });
                            if !valid_migration {
                                return (
                                    403,
                                    "Forbidden",
                                    serde_json::json!({ "error": "migracao de host XSession invalida" }),
                                );
                            }
                        }
                        session
                    } else {
                        // Non-host peer: reject ANY session-header tampering or closing/closed
                        // transition; allow ONLY legitimate self-participant updates merged onto `existing`.
                        let incoming_terminal = session.status == "closed"
                            || session.lifecycle_state == "closing"
                            || session.lifecycle_state == "closed";
                        let existing_terminal = existing.status == "closed"
                            || existing.lifecycle_state == "closing"
                            || existing.lifecycle_state == "closed";
                        let relay_ok = session.relay_endpoint.is_empty()
                            || existing.relay_endpoint.is_empty()
                            || session.relay_endpoint == existing.relay_endpoint
                            || (existing.relay_endpoint.starts_with("127.0.0.1:")
                                && session.relay_endpoint.rsplit(':').next()
                                    == existing.relay_endpoint.rsplit(':').next());
                        let header_tampered = (incoming_terminal && !existing_terminal)
                            || session.host_installation_id != existing.host_installation_id
                            || !session.host_xuid.eq_ignore_ascii_case(&existing.host_xuid)
                            || session.privacy_mode != existing.privacy_mode
                            || session.game_title != existing.game_title
                            || session.max_public_slots != existing.max_public_slots
                            || session.max_private_slots != existing.max_private_slots
                            || session.allow_join_in_progress != existing.allow_join_in_progress
                            || session.allow_invites != existing.allow_invites
                            || session.allow_friends_join != existing.allow_friends_join
                            || (!session.xnkid_hex.is_empty()
                                && !existing.xnkid_hex.is_empty()
                                && !session.xnkid_hex.eq_ignore_ascii_case(&existing.xnkid_hex))
                            || (!session.xnkey_hex.is_empty()
                                && !existing.xnkey_hex.is_empty()
                                && !session.xnkey_hex.eq_ignore_ascii_case(&existing.xnkey_hex))
                            || !relay_ok;
                        if header_tampered {
                            return (
                                403,
                                "Forbidden",
                                serde_json::json!({ "error": "peer nao-host nao pode modificar ou encerrar XSession de outro Hub" }),
                            );
                        }

                        let mut self_parts = Vec::new();
                        let mut other_parts = Vec::new();
                        for p in &session.participants {
                            if p.installation_id == peer_auth.peer.installation_id {
                                if p.is_host {
                                    return (
                                        403,
                                        "Forbidden",
                                        serde_json::json!({ "error": "peer nao-host nao pode marcar-se como host da XSession" }),
                                    );
                                }
                                if let Err(resp) = ensure_xuid_belongs_to_peer(
                                    &live_repo,
                                    &lan_repo,
                                    &peer_auth,
                                    &p.xuid,
                                ) {
                                    return resp;
                                }
                                let mut clean_p = p.clone();
                                clean_p.is_host = false;
                                self_parts.push(clean_p);
                            } else {
                                other_parts.push(p);
                            }
                        }
                        if self_parts.is_empty() {
                            return (
                                403,
                                "Forbidden",
                                serde_json::json!({ "error": "peer nao-host nao pode sobrescrever XSession de outro Hub" }),
                            );
                        }
                        if !other_parts.is_empty() {
                            let existing_others: Vec<_> = existing
                                .participants
                                .iter()
                                .filter(|p| p.installation_id != peer_auth.peer.installation_id)
                                .collect();
                            if other_parts.len() != existing_others.len() {
                                return (
                                    403,
                                    "Forbidden",
                                    serde_json::json!({ "error": "peer nao-host nao pode adicionar ou remover outros participantes da XSession" }),
                                );
                            }
                            for op in &other_parts {
                                let matches_existing = existing_others.iter().any(|ep| {
                                    ep.xuid.eq_ignore_ascii_case(&op.xuid)
                                        && ep.installation_id == op.installation_id
                                        && ep.is_host == op.is_host
                                        && ep.join_state == op.join_state
                                });
                                if !matches_existing {
                                    return (
                                        403,
                                        "Forbidden",
                                        serde_json::json!({ "error": "peer nao-host nao pode alterar estado de outros participantes da XSession" }),
                                    );
                                }
                            }
                        }

                        let mut merged = existing;
                        merged
                            .participants
                            .retain(|p| p.installation_id != peer_auth.peer.installation_id);
                        merged.participants.extend(self_parts);
                        if session.updated_at > merged.updated_at {
                            merged.updated_at = session.updated_at;
                        }
                        merged
                    }
                }
                Ok(None) => {
                    if session.host_installation_id != peer_auth.peer.installation_id {
                        return (
                            403,
                            "Forbidden",
                            serde_json::json!({ "error": "peer remoto nao pode registrar XSession em nome de outro host" }),
                        );
                    }
                    if let Err(resp) = ensure_xuid_belongs_to_peer(
                        &live_repo,
                        &lan_repo,
                        &peer_auth,
                        &session.host_xuid,
                    ) {
                        return resp;
                    }
                    session
                }
                Err(e) => return sanitize_lan_domain_error("sync_xsession_lookup", &e),
            };
            match mp_repo.upsert_synced_xsession(&session_to_save) {
                Ok(saved) => (
                    200,
                    "OK",
                    serde_json::json!({ "ok": true, "session": saved }),
                ),
                Err(e) => sanitize_lan_domain_error("sync_xsession", &e),
            }
        }

        // ETAPA 3 — Signed Hub-to-Hub Game Invite Sync (4-factor HMAC)
        ("POST", "/api/v1/lan/sync/game-invite") => {
            let peer_auth = match verify_signed_lan_peer(&lan_repo, req) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let Ok(body) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return (
                    400,
                    "Bad Request",
                    serde_json::json!({ "error": "JSON de convite de jogo inválido" }),
                );
            };
            let invite_val = body.get("invite").cloned().unwrap_or_else(|| body.clone());
            let Ok(mut invite) = serde_json::from_value::<
                crate::domain::xbox_multiplayer::GameInviteRecord,
            >(invite_val) else {
                return (
                    400,
                    "Bad Request",
                    serde_json::json!({ "error": "Payload de GameInviteRecord inválido" }),
                );
            };
            if let Err(resp) =
                ensure_xuid_belongs_to_peer(&live_repo, &lan_repo, &peer_auth, &invite.sender_xuid)
            {
                return resp;
            }
            let mut embedded_session = body
                .get("session")
                .and_then(|v| {
                    serde_json::from_value::<crate::domain::xbox_multiplayer::XSessionRecord>(
                        v.clone(),
                    )
                    .ok()
                });
            if !remote_ip.is_empty()
                && (invite.host_lan_ip.trim().is_empty()
                    || (invite.host_lan_ip == "127.0.0.1" && remote_ip != "127.0.0.1"))
            {
                invite.host_lan_ip = remote_ip.to_string();
            }
            if !remote_ip.is_empty() && remote_ip != "127.0.0.1" {
                if let Some(port_part) = invite.relay_endpoint.strip_prefix("127.0.0.1:") {
                    invite.relay_endpoint = format!("{remote_ip}:{port_part}");
                }
            }
            if let Err(e) = validate_synced_host_ip(&invite.host_lan_ip) {
                return sanitize_lan_domain_error("sync_game_invite_host_ip", &e);
            }
            if let Err(e) = validate_synced_relay_endpoint(&invite.relay_endpoint) {
                return sanitize_lan_domain_error("sync_game_invite_relay_ep", &e);
            }

            let mp_repo =
                crate::infrastructure::db::xbox_multiplayer_repo::XboxMultiplayerRepository::new(
                    db.clone(),
                );
            if let Some(ref mut sess) = embedded_session {
                if !remote_ip.is_empty()
                    && (sess.host_lan_ip.trim().is_empty()
                        || (sess.host_lan_ip == "127.0.0.1" && remote_ip != "127.0.0.1"))
                {
                    sess.host_lan_ip = remote_ip.to_string();
                }
                if !remote_ip.is_empty() && remote_ip != "127.0.0.1" {
                    if let Some(port_part) = sess.relay_endpoint.strip_prefix("127.0.0.1:") {
                        sess.relay_endpoint = format!("{remote_ip}:{port_part}");
                    }
                }
                if let Err(e) = validate_synced_host_ip(&sess.host_lan_ip) {
                    return sanitize_lan_domain_error("sync_game_invite_sess_host_ip", &e);
                }
                if let Err(e) = validate_synced_relay_endpoint(&sess.relay_endpoint) {
                    return sanitize_lan_domain_error("sync_game_invite_sess_relay_ep", &e);
                }
                // H4: Embedded session snapshot in game-invite must be hosted by peer_auth and
                // must never overwrite a session owned by the local Hub or another peer.
                let sess_owned = sess.host_installation_id == peer_auth.peer.installation_id
                    && match mp_repo.get_xsession(&sess.id) {
                        Ok(Some(ex)) => ex.host_installation_id == peer_auth.peer.installation_id,
                        Ok(None) => true,
                        Err(_) => false,
                    };
                if !sess_owned {
                    embedded_session = None;
                }
            }

            match mp_repo.upsert_synced_game_invite(&invite, embedded_session.as_ref()) {
                Ok(saved) => {
                    let phase7_repo =
                        crate::infrastructure::db::xbox_phase7_repo::XboxPhase7Repository::new(
                            db.clone(),
                        );
                    let _ = phase7_repo.record_notification(
                        &crate::infrastructure::db::xbox_phase7_repo::RecordNotificationInput {
                            recipient_xuid: saved.recipient_xuid.clone(),
                            category: "game_invite".to_string(),
                            notify_type: 3,
                            text: format!(
                                "Convite de jogo de {}: {}",
                                saved.sender_gamertag, saved.game_title
                            ),
                            party_id: Some(saved.session_id.clone()),
                            actor_xuid: Some(saved.sender_xuid.clone()),
                            actor_gamertag: saved.sender_gamertag.clone(),
                        },
                    );
                    (200, "OK", serde_json::json!({ "ok": true, "invite": saved }))
                }
                Err(e) => sanitize_lan_domain_error("sync_game_invite", &e),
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
            if let Err(resp) =
                ensure_xuid_belongs_to_peer(&live_repo, &lan_repo, &peer_auth, &author_xuid)
            {
                return resp;
            }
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
                Err(e) => sanitize_lan_domain_error("sync_beacon", &e),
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
            if let Err(resp) =
                ensure_xuid_belongs_to_peer(&live_repo, &lan_repo, &peer_auth, remote_xuid)
            {
                return resp;
            }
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
                Err(e) => sanitize_lan_domain_error("sync_achievements", &e),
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
            let phase7_repo_state =
                crate::infrastructure::db::xbox_phase7_repo::XboxPhase7Repository::new(db.clone());
            let active_avatar_b64 = my_active.as_ref().and_then(|p| {
                phase7_repo_state
                    .get_avatar_manifest(&p.id)
                    .ok()
                    .flatten()
                    .and_then(|m| {
                        crate::domain::xbox_live::avatar_manifest_hex_to_base64(&m.manifest_hex)
                    })
            });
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
                        "avatarManifestB64": active_avatar_b64,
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

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use tokio::net::UdpSocket;
use tokio::sync::oneshot;
use uuid::Uuid;

use crate::domain::error::DomainError;
use crate::domain::xbox_lan::{constant_time_eq, hmac_sha256_hex};
use crate::domain::xbox_multiplayer::{
    classify_ip_scope, resolve_effective_relay_endpoint, validate_relay_host_port, NetworkScope,
    RelayEndpointResolution,
};

pub const DEFAULT_UDP_RELAY_PORT: u16 = 36093;
pub const RELAY_MAGIC: [u8; 4] = *b"UCHR";
pub const RELAY_HEADER_LEN: usize = 23;
pub const RELAY_AUTH_TICKET_MAGIC: [u8; 5] = *b"AUTH1";
pub const RELAY_AUTH_TICKET_LEN: usize = 45; // 5B magic + 8B i64 BE expires + 32B HMAC-SHA256
pub const PEER_IDLE_TIMEOUT: Duration = Duration::from_secs(120);
pub const MAX_ROOMS: usize = 64;
pub const MAX_PEERS_PER_ROOM: usize = 16;
pub const MAX_RELAY_PAYLOAD_BYTES: usize = 2048;
pub const DEFAULT_MAX_RELAY_ROOMS: usize = MAX_ROOMS;
pub const DEFAULT_MAX_PEERS_PER_ROOM: usize = MAX_PEERS_PER_ROOM;
pub const DEFAULT_MAX_PACKETS_PER_SEC_PER_IP: u32 = 600;
pub const DEFAULT_MAX_CONTROL_PACKETS_PER_SEC_PER_IP: u32 = 30;
const MAX_UDP_PACKET_BYTES: usize = 65507;
const MAX_RATE_TRACKED_IPS: usize = 4096;
const SWEEP_INTERVAL: Duration = Duration::from_secs(15);
const MIN_ON_DEMAND_SWEEP_INTERVAL: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum RelayOpcode {
    Register = 0x01,
    Forward = 0x02,
    Ping = 0x03,
    Pong = 0x04,
    ReflexiveQuery = 0x05,
    ReflexiveReply = 0x06,
}

impl RelayOpcode {
    pub fn from_byte(b: u8) -> Option<Self> {
        match b {
            0x01 => Some(Self::Register),
            0x02 => Some(Self::Forward),
            0x03 => Some(Self::Ping),
            0x04 => Some(Self::Pong),
            0x05 => Some(Self::ReflexiveQuery),
            0x06 => Some(Self::ReflexiveReply),
            _ => None,
        }
    }

    pub fn is_control(self) -> bool {
        matches!(self, Self::Register | Self::Ping | Self::ReflexiveQuery)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelayFrame<'a> {
    pub opcode: RelayOpcode,
    pub xnkid: [u8; 8],
    pub sender_xuid: [u8; 8],
    pub logical_port: u16,
    pub payload: &'a [u8],
}

/// Encodes a `UCHR` binary relay frame:
/// `b"UCHR" (4B) | opcode (1B) | xnkid (8B) | sender_xuid (8B) | logical_port BE (2B) | payload`.
pub fn encode_relay_frame(
    opcode: RelayOpcode,
    xnkid: [u8; 8],
    sender_xuid: [u8; 8],
    logical_port: u16,
    payload: &[u8],
) -> Vec<u8> {
    let mut buf = Vec::with_capacity(RELAY_HEADER_LEN + payload.len());
    buf.extend_from_slice(&RELAY_MAGIC);
    buf.push(opcode as u8);
    buf.extend_from_slice(&xnkid);
    buf.extend_from_slice(&sender_xuid);
    buf.extend_from_slice(&logical_port.to_be_bytes());
    buf.extend_from_slice(payload);
    buf
}

/// Decodes and validates a `UCHR` binary relay frame.
pub fn decode_relay_frame(bytes: &[u8]) -> Option<RelayFrame<'_>> {
    if bytes.len() < RELAY_HEADER_LEN {
        return None;
    }
    if bytes[0..4] != RELAY_MAGIC {
        return None;
    }
    let opcode = RelayOpcode::from_byte(bytes[4])?;
    let mut xnkid = [0u8; 8];
    xnkid.copy_from_slice(&bytes[5..13]);
    let mut sender_xuid = [0u8; 8];
    sender_xuid.copy_from_slice(&bytes[13..21]);
    let logical_port = u16::from_be_bytes([bytes[21], bytes[22]]);
    Some(RelayFrame {
        opcode,
        xnkid,
        sender_xuid,
        logical_port,
        payload: &bytes[RELAY_HEADER_LEN..],
    })
}

/// Parses a 16-character hex string (XNKID or XUID) into 8 raw bytes.
pub fn hex16_to_bytes8(hex: &str) -> Option<[u8; 8]> {
    let clean = hex.trim().trim_start_matches("0x").trim_start_matches("0X");
    if clean.len() != 16 || !clean.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [0u8; 8];
    for (i, slot) in out.iter_mut().enumerate() {
        let byte = u8::from_str_radix(&clean[i * 2..i * 2 + 2], 16).ok()?;
        *slot = byte;
    }
    Some(out)
}

fn hex_to_32_bytes(hex: &str) -> Option<[u8; 32]> {
    if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

fn compute_ticket_mac_hex(
    secret: &str,
    xnkid: [u8; 8],
    sender_xuid: [u8; 8],
    expires_unix: i64,
) -> String {
    let mut msg = Vec::with_capacity(13 + 8 + 8 + 8);
    msg.extend_from_slice(b"UCHR-AUTH-V1|");
    msg.extend_from_slice(&xnkid);
    msg.extend_from_slice(&sender_xuid);
    msg.extend_from_slice(&expires_unix.to_be_bytes());
    hmac_sha256_hex(secret.as_bytes(), &msg)
}

/// Builds a 45-byte HMAC-SHA256 `AUTH1` relay registration ticket bound to `(xnkid, sender_xuid, expires_unix)`.
pub fn build_relay_auth_ticket(
    secret: &str,
    xnkid: [u8; 8],
    sender_xuid: [u8; 8],
    ttl_secs: i64,
) -> Vec<u8> {
    let expires_unix = Utc::now().timestamp() + ttl_secs.clamp(5, 86_400);
    build_relay_auth_ticket_at(secret, xnkid, sender_xuid, expires_unix)
}

/// Deterministic variant of `build_relay_auth_ticket` with explicit expiry Unix timestamp.
pub fn build_relay_auth_ticket_at(
    secret: &str,
    xnkid: [u8; 8],
    sender_xuid: [u8; 8],
    expires_unix: i64,
) -> Vec<u8> {
    let mac_hex = compute_ticket_mac_hex(secret, xnkid, sender_xuid, expires_unix);
    let mac_bytes = hex_to_32_bytes(&mac_hex).unwrap_or([0u8; 32]);
    let mut out = Vec::with_capacity(RELAY_AUTH_TICKET_LEN);
    out.extend_from_slice(&RELAY_AUTH_TICKET_MAGIC);
    out.extend_from_slice(&expires_unix.to_be_bytes());
    out.extend_from_slice(&mac_bytes);
    out
}

/// Constant-time verification of an `AUTH1` relay registration ticket.
pub fn verify_relay_auth_ticket(
    secret: &str,
    xnkid: [u8; 8],
    sender_xuid: [u8; 8],
    payload: &[u8],
    now_unix: i64,
) -> bool {
    if secret.is_empty() || payload.len() < RELAY_AUTH_TICKET_LEN {
        return false;
    }
    if payload[0..5] != RELAY_AUTH_TICKET_MAGIC {
        return false;
    }
    let mut exp_bytes = [0u8; 8];
    exp_bytes.copy_from_slice(&payload[5..13]);
    let expires_unix = i64::from_be_bytes(exp_bytes);
    if expires_unix < now_unix || expires_unix > now_unix + 86_400 {
        return false;
    }
    let expected_hex = compute_ticket_mac_hex(secret, xnkid, sender_xuid, expires_unix);
    let provided_hex: String = payload[13..45].iter().map(|b| format!("{b:02x}")).collect();
    constant_time_eq(&expected_hex, &provided_hex)
}

/// Parses a `PONG` / `ReflexiveReply` address payload (`ipv4:port` ASCII or 6-byte IPv4+BE-port).
pub fn parse_reflexive_addr(payload: &[u8]) -> Option<SocketAddr> {
    if let Ok(text) = std::str::from_utf8(payload) {
        if let Ok(addr) = text.trim().parse::<SocketAddr>() {
            return Some(addr);
        }
    }
    if payload.len() == 6 {
        let ip = std::net::Ipv4Addr::new(payload[0], payload[1], payload[2], payload[3]);
        let port = u16::from_be_bytes([payload[4], payload[5]]);
        return Some(SocketAddr::from((ip, port)));
    }
    None
}

/// Result of a real `UCHR` `ReflexiveQuery (0x05)` -> `ReflexiveReply (0x06)` NAT probe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReflexiveDiscoveryResult {
    pub relay_endpoint: String,
    pub resolved_relay_addr: String,
    pub local_addr: String,
    pub observed_addr: String,
    pub observed_ip: String,
    pub observed_port: u16,
    pub port_preserved: bool,
    pub scope: NetworkScope,
    pub rtt_ms: u64,
}

/// Performs a real `UCHR` `ReflexiveQuery (0x05)` -> `ReflexiveReply (0x06)` against any
/// local, LAN, or public Internet Universal Live UDP Relay (zero external third-party STUN servers).
pub fn query_relay_reflexive_addr(
    relay_endpoint: &str,
    sender_xuid_hex: Option<&str>,
    timeout: Duration,
) -> Result<ReflexiveDiscoveryResult, DomainError> {
    let (host, port) = validate_relay_host_port(relay_endpoint)?;
    let addrs: Vec<SocketAddr> = (host.as_str(), port)
        .to_socket_addrs()
        .map_err(|e| {
            DomainError::Io(format!(
                "falha ao resolver endpoint UDP Relay '{host}:{port}': {e}"
            ))
        })?
        .collect();
    let target_addr = addrs
        .iter()
        .copied()
        .find(SocketAddr::is_ipv4)
        .or_else(|| addrs.first().copied())
        .ok_or_else(|| {
            DomainError::Io(format!(
                "nenhum endereco IP resolvido para UDP Relay '{host}:{port}'"
            ))
        })?;

    let bind_addr = if target_addr.ip().is_loopback() {
        "127.0.0.1:0"
    } else if target_addr.is_ipv4() {
        "0.0.0.0:0"
    } else {
        "[::]:0"
    };
    let sock = std::net::UdpSocket::bind(bind_addr)
        .map_err(|e| DomainError::Io(format!("falha ao abrir socket UDP reflexive probe: {e}")))?;
    let local_addr = sock
        .local_addr()
        .map_err(|e| DomainError::Io(format!("falha local_addr reflexive probe: {e}")))?;
    let _ = sock.set_read_timeout(Some(timeout));
    let _ = sock.set_write_timeout(Some(timeout));

    let mut nonce = [0u8; 8];
    nonce.copy_from_slice(&Uuid::new_v4().as_bytes()[..8]);
    let sender_xuid = sender_xuid_hex
        .and_then(hex16_to_bytes8)
        .unwrap_or([0u8; 8]);

    let req_frame = encode_relay_frame(
        RelayOpcode::ReflexiveQuery,
        nonce,
        sender_xuid,
        local_addr.port(),
        &[],
    );
    let started = Instant::now();
    sock.send_to(&req_frame, target_addr).map_err(|e| {
        DomainError::Io(format!(
            "falha ao enviar UCHR ReflexiveQuery para {target_addr}: {e}"
        ))
    })?;

    let deadline = started + timeout;
    let mut recv_buf = [0u8; 512];
    loop {
        let now = Instant::now();
        if now >= deadline {
            return Err(DomainError::Io(format!(
                "timeout aguardando UCHR ReflexiveReply de {host}:{port}"
            )));
        }
        let _ = sock.set_read_timeout(Some(deadline.saturating_duration_since(now)));
        let (n, _) = sock.recv_from(&mut recv_buf).map_err(|e| {
            DomainError::Io(format!(
                "timeout ou erro aguardando UCHR ReflexiveReply de {host}:{port}: {e}"
            ))
        })?;
        let Some(frame) = decode_relay_frame(&recv_buf[..n]) else {
            continue;
        };
        if frame.opcode != RelayOpcode::ReflexiveReply || frame.xnkid != nonce {
            continue;
        }
        let observed = parse_reflexive_addr(frame.payload).ok_or_else(|| {
            DomainError::Io("UCHR ReflexiveReply recebido com endereco malformado".to_string())
        })?;
        let rtt_ms = started.elapsed().as_millis() as u64;
        let observed_ip = observed.ip().to_string();
        let scope = classify_ip_scope(&observed_ip);
        return Ok(ReflexiveDiscoveryResult {
            relay_endpoint: format!("{host}:{port}"),
            resolved_relay_addr: target_addr.to_string(),
            local_addr: local_addr.to_string(),
            observed_addr: observed.to_string(),
            observed_ip,
            observed_port: observed.port(),
            port_preserved: observed.port() == local_addr.port(),
            scope,
            rtt_ms,
        });
    }
}

/// Configuration for `UniversalLiveUdpRelay` supporting both open LAN and hardened public Internet Relay deployments.
#[derive(Clone)]
pub struct RelayConfig {
    pub preferred_port: Option<u16>,
    pub auth_secret: Option<String>,
    pub max_rooms: usize,
    pub max_peers_per_room: usize,
    pub max_packets_per_sec_per_ip: u32,
    pub max_control_packets_per_sec_per_ip: u32,
}

impl std::fmt::Debug for RelayConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RelayConfig")
            .field("preferred_port", &self.preferred_port)
            .field(
                "auth_secret",
                &self.auth_secret.as_ref().map(|_| "[REDACTED]"),
            )
            .field("max_rooms", &self.max_rooms)
            .field("max_peers_per_room", &self.max_peers_per_room)
            .field(
                "max_packets_per_sec_per_ip",
                &self.max_packets_per_sec_per_ip,
            )
            .field(
                "max_control_packets_per_sec_per_ip",
                &self.max_control_packets_per_sec_per_ip,
            )
            .finish()
    }
}

impl RelayConfig {
    pub fn from_env(preferred_port: Option<u16>) -> Self {
        let auth_secret = std::env::var("UCH_RELAY_AUTH_SECRET")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let max_rooms = std::env::var("UCH_RELAY_MAX_ROOMS")
            .ok()
            .and_then(|s| s.trim().parse::<usize>().ok())
            .filter(|&v| v > 0)
            .unwrap_or(DEFAULT_MAX_RELAY_ROOMS);
        let max_peers_per_room = std::env::var("UCH_RELAY_MAX_PEERS_PER_ROOM")
            .ok()
            .and_then(|s| s.trim().parse::<usize>().ok())
            .filter(|&v| v > 0)
            .unwrap_or(DEFAULT_MAX_PEERS_PER_ROOM);
        Self {
            preferred_port,
            auth_secret,
            max_rooms,
            max_peers_per_room,
            max_packets_per_sec_per_ip: DEFAULT_MAX_PACKETS_PER_SEC_PER_IP,
            max_control_packets_per_sec_per_ip: DEFAULT_MAX_CONTROL_PACKETS_PER_SEC_PER_IP,
        }
    }
}

/// Atomic telemetry snapshot of the self-hosted Universal Live UDP Relay.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelayStatsSnapshot {
    pub running: bool,
    pub port: u16,
    pub auth_required: bool,
    pub rooms: usize,
    pub peers: usize,
    pub packets_relayed: u64,
    pub bytes_relayed: u64,
    pub registrations: u64,
    pub reflexive_queries: u64,
    pub auth_rejected: u64,
    pub rate_limited: u64,
    pub oversized_dropped: u64,
}

struct RelayInner {
    addr: SocketAddr,
    auth_required: bool,
    running: AtomicBool,
    rooms: AtomicUsize,
    peers: AtomicUsize,
    packets_relayed: AtomicU64,
    bytes_relayed: AtomicU64,
    registrations: AtomicU64,
    reflexive_queries: AtomicU64,
    auth_rejected: AtomicU64,
    rate_limited: AtomicU64,
    oversized_dropped: AtomicU64,
    shutdown_tx: std::sync::Mutex<Option<oneshot::Sender<()>>>,
}

/// Self-hosted Universal Live UDP Relay & NAT-Reflexive Signaling Server.
/// Zero external servers, zero Microsoft dependencies, gracefully degrades in offline/restricted environments.
#[derive(Clone)]
pub struct UniversalLiveUdpRelay {
    inner: Arc<RelayInner>,
}

impl UniversalLiveUdpRelay {
    /// Starts the built-in UDP Relay using environment defaults (`UCH_RELAY_PORT`, `UCH_RELAY_AUTH_SECRET`).
    ///
    /// Port selection order:
    /// 1. Explicit `preferred_port` argument (`Some(0)` forces OS-ephemeral port).
    /// 2. `UCH_RELAY_PORT` environment variable (`0` forces OS-ephemeral port).
    /// 3. `DEFAULT_UDP_RELAY_PORT` (`36093`), falling back to OS-ephemeral port `0` if busy.
    ///
    /// If binding fails completely, logs a warning and returns `None` without breaking HTTP or offline mode.
    pub fn start(preferred_port: Option<u16>) -> Option<Self> {
        Self::start_with_config(RelayConfig::from_env(preferred_port))
    }

    /// Starts the built-in UDP Relay with explicit security, authentication, and rate-limiting settings.
    pub fn start_with_config(config: RelayConfig) -> Option<Self> {
        let requested_port = config.preferred_port.unwrap_or_else(|| {
            std::env::var("UCH_RELAY_PORT")
                .ok()
                .and_then(|raw| raw.trim().parse::<u16>().ok())
                .unwrap_or(DEFAULT_UDP_RELAY_PORT)
        });

        let std_sock = match std::net::UdpSocket::bind(("0.0.0.0", requested_port)) {
            Ok(sock) => sock,
            Err(first_err) if requested_port != 0 => {
                tracing::warn!(
                    port = requested_port,
                    error = %first_err,
                    "UCH UDP Relay port unavailable; falling back to ephemeral UDP port"
                );
                match std::net::UdpSocket::bind(("0.0.0.0", 0)) {
                    Ok(sock) => sock,
                    Err(fallback_err) => {
                        tracing::warn!(
                            error = %fallback_err,
                            "UCH UDP Relay failed to bind fallback UDP socket; continuing without UDP relay"
                        );
                        return None;
                    }
                }
            }
            Err(err) => {
                tracing::warn!(
                    port = requested_port,
                    error = %err,
                    "UCH UDP Relay failed to bind UDP socket; continuing without UDP relay"
                );
                return None;
            }
        };

        if let Err(err) = std_sock.set_nonblocking(true) {
            tracing::warn!(error = %err, "UCH UDP Relay set_nonblocking failed");
            return None;
        }
        let addr = match std_sock.local_addr() {
            Ok(a) => a,
            Err(err) => {
                tracing::warn!(error = %err, "UCH UDP Relay local_addr failed");
                return None;
            }
        };

        let auth_required = config
            .auth_secret
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty());
        let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
        let inner = Arc::new(RelayInner {
            addr,
            auth_required,
            running: AtomicBool::new(true),
            rooms: AtomicUsize::new(0),
            peers: AtomicUsize::new(0),
            packets_relayed: AtomicU64::new(0),
            bytes_relayed: AtomicU64::new(0),
            registrations: AtomicU64::new(0),
            reflexive_queries: AtomicU64::new(0),
            auth_rejected: AtomicU64::new(0),
            rate_limited: AtomicU64::new(0),
            oversized_dropped: AtomicU64::new(0),
            shutdown_tx: std::sync::Mutex::new(Some(shutdown_tx)),
        });

        let inner_bg = Arc::clone(&inner);
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            match UdpSocket::from_std(std_sock) {
                Ok(tokio_sock) => {
                    handle.spawn(async move {
                        run_relay_loop(tokio_sock, inner_bg, config, shutdown_rx).await;
                    });
                }
                Err(err) => {
                    tracing::warn!(error = %err, "UCH UDP Relay UdpSocket::from_std failed");
                    return None;
                }
            }
        } else {
            let spawn_res = std::thread::Builder::new()
                .name("uch-udp-relay".to_string())
                .spawn(move || {
                    let rt = match tokio::runtime::Builder::new_current_thread()
                        .enable_io()
                        .enable_time()
                        .build()
                    {
                        Ok(r) => r,
                        Err(_) => {
                            inner_bg.running.store(false, Ordering::Release);
                            return;
                        }
                    };
                    rt.block_on(async move {
                        let Ok(tokio_sock) = UdpSocket::from_std(std_sock) else {
                            inner_bg.running.store(false, Ordering::Release);
                            return;
                        };
                        run_relay_loop(tokio_sock, inner_bg, config, shutdown_rx).await;
                    });
                });
            if let Err(err) = spawn_res {
                tracing::warn!(error = %err, "UCH UDP Relay failed to spawn background thread");
                return None;
            }
        }

        Some(Self { inner })
    }

    pub fn port(&self) -> u16 {
        self.inner.addr.port()
    }

    pub fn is_running(&self) -> bool {
        self.inner.running.load(Ordering::Acquire)
    }

    /// Resolves the best relay endpoint prioritizing `UCH_PUBLIC_RELAY_ENDPOINT`,
    /// then discovered reflexive address, then LAN IPv4, never faking `127.0.0.1` as remote-routable.
    pub fn resolve_endpoint(
        &self,
        configured_public_relay: Option<&str>,
        discovered_reflexive: Option<&str>,
        lan_ipv4: Option<&str>,
        allow_loopback_fallback: bool,
    ) -> Option<RelayEndpointResolution> {
        let env_public = std::env::var("UCH_PUBLIC_RELAY_ENDPOINT")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let effective_configured = configured_public_relay
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or(env_public.as_deref());
        resolve_effective_relay_endpoint(
            effective_configured,
            discovered_reflexive,
            lan_ipv4,
            Some(self.port()),
            allow_loopback_fallback,
        )
    }

    /// Backwards-compatible endpoint formatter that honors `UCH_PUBLIC_RELAY_ENDPOINT` when set,
    /// otherwise formats `<host_ip>:<relay_port>`.
    pub fn relay_endpoint_for(&self, host_ip: &str) -> String {
        if let Ok(pub_ep) = std::env::var("UCH_PUBLIC_RELAY_ENDPOINT") {
            let trimmed = pub_ep.trim();
            if !trimmed.is_empty() && validate_relay_host_port(trimmed).is_ok() {
                return trimmed.to_string();
            }
        }
        let host = host_ip.trim();
        let ip = if host.is_empty() || host == "0.0.0.0" {
            "127.0.0.1"
        } else {
            host
        };
        format!("{ip}:{}", self.port())
    }

    pub fn stats(&self) -> RelayStatsSnapshot {
        RelayStatsSnapshot {
            running: self.inner.running.load(Ordering::Acquire),
            port: self.inner.addr.port(),
            auth_required: self.inner.auth_required,
            rooms: self.inner.rooms.load(Ordering::Relaxed),
            peers: self.inner.peers.load(Ordering::Relaxed),
            packets_relayed: self.inner.packets_relayed.load(Ordering::Relaxed),
            bytes_relayed: self.inner.bytes_relayed.load(Ordering::Relaxed),
            registrations: self.inner.registrations.load(Ordering::Relaxed),
            reflexive_queries: self.inner.reflexive_queries.load(Ordering::Relaxed),
            auth_rejected: self.inner.auth_rejected.load(Ordering::Relaxed),
            rate_limited: self.inner.rate_limited.load(Ordering::Relaxed),
            oversized_dropped: self.inner.oversized_dropped.load(Ordering::Relaxed),
        }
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

struct PeerEntry {
    addr: SocketAddr,
    last_seen: Instant,
}

struct IpRateWindow {
    window_start: Instant,
    total_packets: u32,
    control_packets: u32,
}

fn allow_packet_from_ip(
    limiter: &mut HashMap<IpAddr, IpRateWindow>,
    ip: IpAddr,
    is_control: bool,
    now: Instant,
    max_total: u32,
    max_control: u32,
) -> bool {
    if limiter.len() >= MAX_RATE_TRACKED_IPS && !limiter.contains_key(&ip) {
        limiter.retain(|_, w| now.duration_since(w.window_start) < Duration::from_secs(5));
        if limiter.len() >= MAX_RATE_TRACKED_IPS {
            return false;
        }
    }
    let entry = limiter.entry(ip).or_insert_with(|| IpRateWindow {
        window_start: now,
        total_packets: 0,
        control_packets: 0,
    });
    if now.duration_since(entry.window_start) >= Duration::from_secs(1) {
        entry.window_start = now;
        entry.total_packets = 0;
        entry.control_packets = 0;
    }
    if entry.total_packets >= max_total {
        return false;
    }
    if is_control && entry.control_packets >= max_control {
        return false;
    }
    entry.total_packets += 1;
    if is_control {
        entry.control_packets += 1;
    }
    true
}

fn sweep_idle_peers(
    rooms: &mut HashMap<[u8; 8], HashMap<[u8; 8], PeerEntry>>,
    limiter: &mut HashMap<IpAddr, IpRateWindow>,
    now: Instant,
    inner: &RelayInner,
) -> usize {
    rooms.retain(|_, room| {
        room.retain(|_, peer| now.duration_since(peer.last_seen) <= PEER_IDLE_TIMEOUT);
        !room.is_empty()
    });
    limiter.retain(|_, w| now.duration_since(w.window_start) < Duration::from_secs(10));
    let total_peers: usize = rooms.values().map(HashMap::len).sum();
    inner.rooms.store(rooms.len(), Ordering::Relaxed);
    inner.peers.store(total_peers, Ordering::Relaxed);
    total_peers
}

async fn run_relay_loop(
    socket: UdpSocket,
    inner: Arc<RelayInner>,
    config: RelayConfig,
    mut shutdown_rx: oneshot::Receiver<()>,
) {
    let mut rooms: HashMap<[u8; 8], HashMap<[u8; 8], PeerEntry>> = HashMap::new();
    let mut limiter: HashMap<IpAddr, IpRateWindow> = HashMap::new();
    let mut total_peers: usize = 0;
    let mut last_sweep = Instant::now();
    let mut buf = vec![0u8; MAX_UDP_PACKET_BYTES];
    let mut sweep_tick = tokio::time::interval(SWEEP_INTERVAL);
    sweep_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        tokio::select! {
            _ = &mut shutdown_rx => break,
            _ = sweep_tick.tick() => {
                let now = Instant::now();
                total_peers = sweep_idle_peers(&mut rooms, &mut limiter, now, &inner);
                last_sweep = now;
            }
            recv_res = socket.recv_from(&mut buf) => {
                let Ok((len, src_addr)) = recv_res else {
                    continue;
                };
                let packet = &buf[..len];
                let Some(frame) = decode_relay_frame(packet) else {
                    continue;
                };
                let now = Instant::now();
                if !allow_packet_from_ip(
                    &mut limiter,
                    src_addr.ip(),
                    frame.opcode.is_control(),
                    now,
                    config.max_packets_per_sec_per_ip,
                    config.max_control_packets_per_sec_per_ip,
                ) {
                    inner.rate_limited.fetch_add(1, Ordering::Relaxed);
                    continue;
                }

                match frame.opcode {
                    RelayOpcode::ReflexiveQuery => {
                        inner.reflexive_queries.fetch_add(1, Ordering::Relaxed);
                        let reflexive = src_addr.to_string();
                        let reply = encode_relay_frame(
                            RelayOpcode::ReflexiveReply,
                            frame.xnkid,
                            frame.sender_xuid,
                            frame.logical_port,
                            reflexive.as_bytes(),
                        );
                        let _ = socket.send_to(&reply, src_addr).await;
                    }
                    RelayOpcode::Register => {
                        if let Some(ref secret) = config.auth_secret {
                            let now_unix = Utc::now().timestamp();
                            if !verify_relay_auth_ticket(
                                secret,
                                frame.xnkid,
                                frame.sender_xuid,
                                frame.payload,
                                now_unix,
                            ) {
                                inner.auth_rejected.fetch_add(1, Ordering::Relaxed);
                                continue;
                            }
                        }

                        if let Some(room) = rooms.get_mut(&frame.xnkid) {
                            if let Some(existing) = room.get_mut(&frame.sender_xuid) {
                                let still_active =
                                    now.duration_since(existing.last_seen) <= PEER_IDLE_TIMEOUT;
                                // C4 Anti-hijack: never let an unauthenticated different source
                                // overwrite an active peer's registered SocketAddr.
                                if still_active
                                    && existing.addr != src_addr
                                    && config.auth_secret.is_none()
                                {
                                    inner.auth_rejected.fetch_add(1, Ordering::Relaxed);
                                    continue;
                                }
                                existing.addr = src_addr;
                                existing.last_seen = now;
                            } else {
                                if room.len() >= config.max_peers_per_room {
                                    inner.rate_limited.fetch_add(1, Ordering::Relaxed);
                                    continue;
                                }
                                room.insert(
                                    frame.sender_xuid,
                                    PeerEntry {
                                        addr: src_addr,
                                        last_seen: now,
                                    },
                                );
                                total_peers += 1;
                                inner.peers.store(total_peers, Ordering::Relaxed);
                            }
                        } else {
                            // Enforce room cap with throttled on-demand sweep (never O(R*P) per packet).
                            if rooms.len() >= config.max_rooms {
                                if now.duration_since(last_sweep) >= MIN_ON_DEMAND_SWEEP_INTERVAL {
                                    total_peers =
                                        sweep_idle_peers(&mut rooms, &mut limiter, now, &inner);
                                    last_sweep = now;
                                }
                                if rooms.len() >= config.max_rooms {
                                    inner.rate_limited.fetch_add(1, Ordering::Relaxed);
                                    continue;
                                }
                            }
                            let mut new_room = HashMap::new();
                            new_room.insert(
                                frame.sender_xuid,
                                PeerEntry {
                                    addr: src_addr,
                                    last_seen: now,
                                },
                            );
                            rooms.insert(frame.xnkid, new_room);
                            total_peers += 1;
                            inner.rooms.store(rooms.len(), Ordering::Relaxed);
                            inner.peers.store(total_peers, Ordering::Relaxed);
                        }

                        inner.registrations.fetch_add(1, Ordering::Relaxed);

                        let reflexive = src_addr.to_string();
                        let pong = encode_relay_frame(
                            RelayOpcode::Pong,
                            frame.xnkid,
                            frame.sender_xuid,
                            frame.logical_port,
                            reflexive.as_bytes(),
                        );
                        let _ = socket.send_to(&pong, src_addr).await;
                    }
                    RelayOpcode::Ping => {
                        // C4 Anti-reflection & anti-hijack: ONLY reply Pong when (xnkid, sender_xuid)
                        // is actively registered in that room AND src_addr matches the registered addr.
                        let verified = rooms
                            .get_mut(&frame.xnkid)
                            .and_then(|room| room.get_mut(&frame.sender_xuid))
                            .is_some_and(|entry| {
                                if entry.addr == src_addr
                                    && now.duration_since(entry.last_seen) <= PEER_IDLE_TIMEOUT
                                {
                                    entry.last_seen = now;
                                    true
                                } else {
                                    false
                                }
                            });
                        if !verified {
                            inner.auth_rejected.fetch_add(1, Ordering::Relaxed);
                            continue;
                        }
                        let reflexive = src_addr.to_string();
                        let pong = encode_relay_frame(
                            RelayOpcode::Pong,
                            frame.xnkid,
                            frame.sender_xuid,
                            frame.logical_port,
                            reflexive.as_bytes(),
                        );
                        let _ = socket.send_to(&pong, src_addr).await;
                    }
                    RelayOpcode::Forward => {
                        // C4 Amplification protection: drop any Forward payload exceeding Xbox 360 MTU cap.
                        if frame.payload.len() > MAX_RELAY_PAYLOAD_BYTES {
                            inner.oversized_dropped.fetch_add(1, Ordering::Relaxed);
                            continue;
                        }

                        let mut targets: Vec<SocketAddr> = Vec::new();
                        let mut authorized = false;
                        if let Some(room) = rooms.get_mut(&frame.xnkid) {
                            // C4 Strict sender binding in BOTH open-LAN and authenticated modes:
                            // sender must be actively registered AND src_addr must match registered addr.
                            authorized = room
                                .get_mut(&frame.sender_xuid)
                                .is_some_and(|sender_entry| {
                                    if sender_entry.addr == src_addr
                                        && now.duration_since(sender_entry.last_seen)
                                            <= PEER_IDLE_TIMEOUT
                                    {
                                        sender_entry.last_seen = now;
                                        true
                                    } else {
                                        false
                                    }
                                });

                            if authorized {
                                for (peer_xuid, entry) in room.iter() {
                                    if *peer_xuid != frame.sender_xuid
                                        && now.duration_since(entry.last_seen) <= PEER_IDLE_TIMEOUT
                                    {
                                        targets.push(entry.addr);
                                    }
                                }
                            }
                        }

                        if !authorized {
                            inner.auth_rejected.fetch_add(1, Ordering::Relaxed);
                            continue;
                        }

                        for dst in targets {
                            if socket.send_to(packet, dst).await.is_ok() {
                                inner.packets_relayed.fetch_add(1, Ordering::Relaxed);
                                inner
                                    .bytes_relayed
                                    .fetch_add(packet.len() as u64, Ordering::Relaxed);
                            }
                        }
                    }
                    RelayOpcode::Pong | RelayOpcode::ReflexiveReply => {}
                }
            }
        }
    }

    inner.rooms.store(0, Ordering::Relaxed);
    inner.peers.store(0, Ordering::Relaxed);
    inner.running.store(false, Ordering::Release);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relay_frame_codec_roundtrip_and_rejects_invalid_packets() {
        let xnkid = hex16_to_bytes8("A1B2C3D4E5F60708").expect("xnkid");
        let xuid = hex16_to_bytes8("E030000011223344").expect("xuid");
        let encoded =
            encode_relay_frame(RelayOpcode::Forward, xnkid, xuid, 3074, b"minecraft-hello");
        assert_eq!(encoded.len(), RELAY_HEADER_LEN + b"minecraft-hello".len());

        let decoded = decode_relay_frame(&encoded).expect("valid frame");
        assert_eq!(decoded.opcode, RelayOpcode::Forward);
        assert_eq!(decoded.xnkid, xnkid);
        assert_eq!(decoded.sender_xuid, xuid);
        assert_eq!(decoded.logical_port, 3074);
        assert_eq!(decoded.payload, b"minecraft-hello");

        // Reflexive opcodes 0x05 & 0x06 round-trip cleanly
        let rq = encode_relay_frame(RelayOpcode::ReflexiveQuery, xnkid, xuid, 36093, &[]);
        assert_eq!(decode_relay_frame(&rq).unwrap().opcode, RelayOpcode::ReflexiveQuery);
        let rr = encode_relay_frame(
            RelayOpcode::ReflexiveReply,
            xnkid,
            xuid,
            36093,
            b"203.0.113.10:50000",
        );
        let dec_rr = decode_relay_frame(&rr).unwrap();
        assert_eq!(dec_rr.opcode, RelayOpcode::ReflexiveReply);
        assert_eq!(
            parse_reflexive_addr(dec_rr.payload),
            Some("203.0.113.10:50000".parse().unwrap())
        );

        // Reject truncated packet, bad magic, unknown opcode
        assert!(decode_relay_frame(&encoded[..10]).is_none());
        let mut bad_magic = encoded.clone();
        bad_magic[0] = b'X';
        assert!(decode_relay_frame(&bad_magic).is_none());
        let mut bad_op = encoded;
        bad_op[4] = 0x99;
        assert!(decode_relay_frame(&bad_op).is_none());
    }

    #[test]
    fn udp_relay_register_ping_pong_and_bidirectional_forward_over_localhost() {
        let relay = UniversalLiveUdpRelay::start_with_config(RelayConfig {
            preferred_port: Some(0),
            auth_secret: None,
            max_rooms: DEFAULT_MAX_RELAY_ROOMS,
            max_peers_per_room: DEFAULT_MAX_PEERS_PER_ROOM,
            max_packets_per_sec_per_ip: DEFAULT_MAX_PACKETS_PER_SEC_PER_IP,
            max_control_packets_per_sec_per_ip: DEFAULT_MAX_CONTROL_PACKETS_PER_SEC_PER_IP,
        })
        .expect("start ephemeral UDP relay");
        assert!(relay.is_running());
        assert!(relay.port() > 0);
        let relay_addr: SocketAddr = format!("127.0.0.1:{}", relay.port()).parse().unwrap();

        let host_sock = std::net::UdpSocket::bind("127.0.0.1:0").expect("bind host sock");
        host_sock
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let client_sock = std::net::UdpSocket::bind("127.0.0.1:0").expect("bind client sock");
        client_sock
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();

        let xnkid = hex16_to_bytes8("584111F7CAFEBABE").unwrap();
        let host_xuid = hex16_to_bytes8("E0300000AAAA0001").unwrap();
        let client_xuid = hex16_to_bytes8("E0300000BBBB0002").unwrap();

        // 1. REGISTER Host -> receives reflexive PONG with its real ephemeral SocketAddr
        let reg_host = encode_relay_frame(RelayOpcode::Register, xnkid, host_xuid, 3074, &[]);
        host_sock.send_to(&reg_host, relay_addr).unwrap();
        let mut recv_buf = [0u8; 512];
        let (n, _) = host_sock.recv_from(&mut recv_buf).unwrap();
        let pong_host = decode_relay_frame(&recv_buf[..n]).expect("host pong");
        assert_eq!(pong_host.opcode, RelayOpcode::Pong);
        assert_eq!(
            parse_reflexive_addr(pong_host.payload),
            Some(host_sock.local_addr().unwrap())
        );

        // 2. REGISTER Client -> receives reflexive PONG
        let reg_client = encode_relay_frame(RelayOpcode::Register, xnkid, client_xuid, 3074, &[]);
        client_sock.send_to(&reg_client, relay_addr).unwrap();
        let (n, _) = client_sock.recv_from(&mut recv_buf).unwrap();
        let pong_client = decode_relay_frame(&recv_buf[..n]).expect("client pong");
        assert_eq!(pong_client.opcode, RelayOpcode::Pong);
        assert_eq!(
            parse_reflexive_addr(pong_client.payload),
            Some(client_sock.local_addr().unwrap())
        );

        // 3. PING -> PONG NAT keepalive
        let ping_client = encode_relay_frame(RelayOpcode::Ping, xnkid, client_xuid, 3074, &[]);
        client_sock.send_to(&ping_client, relay_addr).unwrap();
        let (n, _) = client_sock.recv_from(&mut recv_buf).unwrap();
        let ping_pong = decode_relay_frame(&recv_buf[..n]).expect("ping pong");
        assert_eq!(ping_pong.opcode, RelayOpcode::Pong);

        // 4. FORWARD Host -> Client (preserves sender_xuid & logical_port & payload)
        let fwd_h2c = encode_relay_frame(
            RelayOpcode::Forward,
            xnkid,
            host_xuid,
            3074,
            b"CHUNK_WORLD_DATA_01",
        );
        host_sock.send_to(&fwd_h2c, relay_addr).unwrap();
        let (n, _) = client_sock.recv_from(&mut recv_buf).unwrap();
        let got_c = decode_relay_frame(&recv_buf[..n]).expect("client recv forward");
        assert_eq!(got_c.opcode, RelayOpcode::Forward);
        assert_eq!(got_c.xnkid, xnkid);
        assert_eq!(got_c.sender_xuid, host_xuid);
        assert_eq!(got_c.logical_port, 3074);
        assert_eq!(got_c.payload, b"CHUNK_WORLD_DATA_01");

        // 5. FORWARD Client -> Host (bidirectional exchange)
        let fwd_c2h = encode_relay_frame(
            RelayOpcode::Forward,
            xnkid,
            client_xuid,
            3074,
            b"PLAYER_SPAWN_ACK_02",
        );
        client_sock.send_to(&fwd_c2h, relay_addr).unwrap();
        let (n, _) = host_sock.recv_from(&mut recv_buf).unwrap();
        let got_h = decode_relay_frame(&recv_buf[..n]).expect("host recv forward");
        assert_eq!(got_h.opcode, RelayOpcode::Forward);
        assert_eq!(got_h.sender_xuid, client_xuid);
        assert_eq!(got_h.logical_port, 3074);
        assert_eq!(got_h.payload, b"PLAYER_SPAWN_ACK_02");

        // 6. Verify real atomic telemetry stats
        let stats = relay.stats();
        assert!(stats.running);
        assert_eq!(stats.rooms, 1);
        assert_eq!(stats.peers, 2);
        assert_eq!(stats.registrations, 2);
        assert_eq!(stats.packets_relayed, 2);
        assert_eq!(
            stats.bytes_relayed,
            (fwd_h2c.len() + fwd_c2h.len()) as u64
        );

        relay.shutdown();
    }

    #[test]
    fn udp_relay_reflexive_query_and_reply_discovers_real_socket_addr_and_rtt() {
        let relay = UniversalLiveUdpRelay::start_with_config(RelayConfig {
            preferred_port: Some(0),
            auth_secret: None,
            max_rooms: DEFAULT_MAX_RELAY_ROOMS,
            max_peers_per_room: DEFAULT_MAX_PEERS_PER_ROOM,
            max_packets_per_sec_per_ip: DEFAULT_MAX_PACKETS_PER_SEC_PER_IP,
            max_control_packets_per_sec_per_ip: DEFAULT_MAX_CONTROL_PACKETS_PER_SEC_PER_IP,
        })
        .expect("start relay");

        let ep = format!("127.0.0.1:{}", relay.port());
        let res = query_relay_reflexive_addr(
            &ep,
            Some("E030000011223344"),
            Duration::from_secs(2),
        )
        .expect("reflexive query must succeed");
        assert_eq!(res.observed_addr, res.local_addr);
        assert!(res.port_preserved);
        assert_eq!(res.scope, NetworkScope::LocalLoopback);
        assert!(res.rtt_ms < 1000);
        assert_eq!(relay.stats().reflexive_queries, 1);

        relay.shutdown();
    }

    #[test]
    fn udp_relay_hmac_auth_rejects_unauthenticated_expired_and_spoofed_peers_and_allows_valid_tickets() {
        let secret = "super-secret-relay-key-for-unit-test";
        let relay = UniversalLiveUdpRelay::start_with_config(RelayConfig {
            preferred_port: Some(0),
            auth_secret: Some(secret.to_string()),
            max_rooms: 16,
            max_peers_per_room: 4,
            max_packets_per_sec_per_ip: 200,
            max_control_packets_per_sec_per_ip: 30,
        })
        .expect("start authenticated relay");
        assert!(relay.stats().auth_required);

        let relay_addr: SocketAddr = format!("127.0.0.1:{}", relay.port()).parse().unwrap();
        let xnkid = hex16_to_bytes8("584111F712345678").unwrap();
        let host_xuid = hex16_to_bytes8("E0300000AA000001").unwrap();
        let client_xuid = hex16_to_bytes8("E0300000BB000002").unwrap();

        let host_sock = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        host_sock
            .set_read_timeout(Some(Duration::from_millis(200)))
            .unwrap();
        let client_sock = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        client_sock
            .set_read_timeout(Some(Duration::from_millis(200)))
            .unwrap();
        let attacker_sock = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        attacker_sock
            .set_read_timeout(Some(Duration::from_millis(150)))
            .unwrap();

        // 1. Unauthenticated REGISTER must be rejected silently
        attacker_sock
            .send_to(
                &encode_relay_frame(RelayOpcode::Register, xnkid, host_xuid, 3074, &[]),
                relay_addr,
            )
            .unwrap();
        let mut buf = [0u8; 256];
        assert!(attacker_sock.recv_from(&mut buf).is_err());

        // 2. Expired HMAC ticket must be rejected
        let expired_ticket = build_relay_auth_ticket_at(secret, xnkid, host_xuid, 1000);
        attacker_sock
            .send_to(
                &encode_relay_frame(
                    RelayOpcode::Register,
                    xnkid,
                    host_xuid,
                    3074,
                    &expired_ticket,
                ),
                relay_addr,
            )
            .unwrap();
        assert!(attacker_sock.recv_from(&mut buf).is_err());

        // 3. Valid HMAC tickets register both Host & Client cleanly
        let host_ticket = build_relay_auth_ticket(secret, xnkid, host_xuid, 120);
        host_sock
            .send_to(
                &encode_relay_frame(RelayOpcode::Register, xnkid, host_xuid, 3074, &host_ticket),
                relay_addr,
            )
            .unwrap();
        let (n, _) = host_sock.recv_from(&mut buf).unwrap();
        assert_eq!(decode_relay_frame(&buf[..n]).unwrap().opcode, RelayOpcode::Pong);

        let client_ticket = build_relay_auth_ticket(secret, xnkid, client_xuid, 120);
        client_sock
            .send_to(
                &encode_relay_frame(
                    RelayOpcode::Register,
                    xnkid,
                    client_xuid,
                    3074,
                    &client_ticket,
                ),
                relay_addr,
            )
            .unwrap();
        let (n, _) = client_sock.recv_from(&mut buf).unwrap();
        assert_eq!(decode_relay_frame(&buf[..n]).unwrap().opcode, RelayOpcode::Pong);

        // 4. Spoofed FORWARD from attacker socket pretending to be host_xuid MUST be dropped
        attacker_sock
            .send_to(
                &encode_relay_frame(RelayOpcode::Forward, xnkid, host_xuid, 3074, b"SPOOF"),
                relay_addr,
            )
            .unwrap();
        assert!(
            client_sock.recv_from(&mut buf).is_err(),
            "spoofed UDP packet from unregistered source socket must never be forwarded"
        );

        // 5. Real authenticated Host -> Client FORWARD succeeds
        host_sock
            .send_to(
                &encode_relay_frame(RelayOpcode::Forward, xnkid, host_xuid, 3074, b"REAL_AUTH_PKT"),
                relay_addr,
            )
            .unwrap();
        let (n, _) = client_sock.recv_from(&mut buf).unwrap();
        assert_eq!(decode_relay_frame(&buf[..n]).unwrap().payload, b"REAL_AUTH_PKT");

        let st = relay.stats();
        assert!(st.auth_rejected >= 3);
        assert_eq!(st.packets_relayed, 1);

        // Verify Debug formatting NEVER exposes auth_secret
        let dbg = format!(
            "{:?}",
            RelayConfig {
                preferred_port: Some(0),
                auth_secret: Some(secret.to_string()),
                max_rooms: 16,
                max_peers_per_room: 4,
                max_packets_per_sec_per_ip: 200,
                max_control_packets_per_sec_per_ip: 30,
            }
        );
        assert!(!dbg.contains(secret));
        assert!(dbg.contains("[REDACTED]"));

        relay.shutdown();
    }

    #[test]
    fn udp_relay_enforces_per_ip_rate_limiting_and_room_peer_caps() {
        let relay = UniversalLiveUdpRelay::start_with_config(RelayConfig {
            preferred_port: Some(0),
            auth_secret: None,
            max_rooms: 1,
            max_peers_per_room: 1,
            max_packets_per_sec_per_ip: 20,
            max_control_packets_per_sec_per_ip: 2,
        })
        .expect("start capped relay");
        let relay_addr: SocketAddr = format!("127.0.0.1:{}", relay.port()).parse().unwrap();
        let sock = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        sock.set_read_timeout(Some(Duration::from_millis(120)))
            .unwrap();

        let xnkid_1 = hex16_to_bytes8("0000000000000001").unwrap();
        let xnkid_2 = hex16_to_bytes8("0000000000000002").unwrap();
        let xuid_1 = hex16_to_bytes8("E030000000000001").unwrap();
        let xuid_2 = hex16_to_bytes8("E030000000000002").unwrap();
        let mut buf = [0u8; 256];

        // First REGISTER fills the single room & peer slot
        sock.send_to(
            &encode_relay_frame(RelayOpcode::Register, xnkid_1, xuid_1, 3074, &[]),
            relay_addr,
        )
        .unwrap();
        let (n, _) = sock.recv_from(&mut buf).unwrap();
        assert_eq!(decode_relay_frame(&buf[..n]).unwrap().opcode, RelayOpcode::Pong);

        // Second REGISTER into room #2 exceeds max_rooms=1 -> rejected
        sock.send_to(
            &encode_relay_frame(RelayOpcode::Register, xnkid_2, xuid_2, 3074, &[]),
            relay_addr,
        )
        .unwrap();
        assert!(sock.recv_from(&mut buf).is_err());

        // Third control packet in the same second exceeds max_control_packets_per_sec=2 -> rate-limited
        sock.send_to(
            &encode_relay_frame(RelayOpcode::ReflexiveQuery, xnkid_1, xuid_1, 3074, &[]),
            relay_addr,
        )
        .unwrap();
        assert!(sock.recv_from(&mut buf).is_err());

        assert!(relay.stats().rate_limited >= 2);
        assert_eq!(relay.stats().rooms, 1);
        assert_eq!(relay.stats().peers, 1);
        relay.shutdown();
    }

    #[test]
    fn udp_relay_rejects_spoofing_unregistered_forward_reflection_oversized_and_room_flood() {
        let relay = UniversalLiveUdpRelay::start_with_config(RelayConfig {
            preferred_port: Some(0),
            auth_secret: None,
            max_rooms: MAX_ROOMS,
            max_peers_per_room: MAX_PEERS_PER_ROOM,
            max_packets_per_sec_per_ip: 2000,
            max_control_packets_per_sec_per_ip: 500,
        })
        .expect("start hardened open-LAN relay");
        let relay_addr: SocketAddr = format!("127.0.0.1:{}", relay.port()).parse().unwrap();

        let host_sock = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        host_sock
            .set_read_timeout(Some(Duration::from_millis(120)))
            .unwrap();
        let client_sock = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        client_sock
            .set_read_timeout(Some(Duration::from_millis(120)))
            .unwrap();
        let attacker_sock = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        attacker_sock
            .set_read_timeout(Some(Duration::from_millis(120)))
            .unwrap();

        let room_id = hex16_to_bytes8("584111F7AABBCCDD").unwrap();
        let unknown_room = hex16_to_bytes8("584111F7DEADBEEF").unwrap();
        let host_xuid = hex16_to_bytes8("E030000010000001").unwrap();
        let client_xuid = hex16_to_bytes8("E030000020000002").unwrap();
        let rogue_xuid = hex16_to_bytes8("E030000099999999").unwrap();
        let mut buf = [0u8; 4096];

        // Register legitimate Host & Client
        host_sock
            .send_to(
                &encode_relay_frame(RelayOpcode::Register, room_id, host_xuid, 3074, &[]),
                relay_addr,
            )
            .unwrap();
        let (n, _) = host_sock.recv_from(&mut buf).unwrap();
        assert_eq!(decode_relay_frame(&buf[..n]).unwrap().opcode, RelayOpcode::Pong);

        client_sock
            .send_to(
                &encode_relay_frame(RelayOpcode::Register, room_id, client_xuid, 3074, &[]),
                relay_addr,
            )
            .unwrap();
        let (n, _) = client_sock.recv_from(&mut buf).unwrap();
        assert_eq!(decode_relay_frame(&buf[..n]).unwrap().opcode, RelayOpcode::Pong);

        // 1. Unregistered sender Forward must be dropped
        attacker_sock
            .send_to(
                &encode_relay_frame(RelayOpcode::Forward, room_id, rogue_xuid, 3074, b"ROGUE"),
                relay_addr,
            )
            .unwrap();
        assert!(host_sock.recv_from(&mut buf).is_err());
        assert!(client_sock.recv_from(&mut buf).is_err());

        // 2. Spoofed Register, Ping, and Forward pretending to be host_xuid from attacker_sock
        //    must be rejected AND must NOT hijack host_sock's registered SocketAddr!
        attacker_sock
            .send_to(
                &encode_relay_frame(RelayOpcode::Register, room_id, host_xuid, 3074, &[]),
                relay_addr,
            )
            .unwrap();
        assert!(attacker_sock.recv_from(&mut buf).is_err());

        attacker_sock
            .send_to(
                &encode_relay_frame(RelayOpcode::Ping, room_id, host_xuid, 3074, &[]),
                relay_addr,
            )
            .unwrap();
        assert!(attacker_sock.recv_from(&mut buf).is_err());

        attacker_sock
            .send_to(
                &encode_relay_frame(RelayOpcode::Forward, room_id, host_xuid, 3074, b"HIJACK"),
                relay_addr,
            )
            .unwrap();
        assert!(client_sock.recv_from(&mut buf).is_err());

        // Verify Client -> Host still delivers to real host_sock (not attacker_sock!)
        client_sock
            .send_to(
                &encode_relay_frame(RelayOpcode::Forward, room_id, client_xuid, 3074, b"STILL_HOST"),
                relay_addr,
            )
            .unwrap();
        let (n, _) = host_sock.recv_from(&mut buf).unwrap();
        assert_eq!(decode_relay_frame(&buf[..n]).unwrap().payload, b"STILL_HOST");
        assert!(attacker_sock.recv_from(&mut buf).is_err());

        // 3. Ping for unknown room receives ZERO Pong reflection
        attacker_sock
            .send_to(
                &encode_relay_frame(RelayOpcode::Ping, unknown_room, rogue_xuid, 3074, &[]),
                relay_addr,
            )
            .unwrap();
        assert!(attacker_sock.recv_from(&mut buf).is_err());

        // 4. Oversized Forward (> MAX_RELAY_PAYLOAD_BYTES) is dropped
        let oversized = vec![0xABu8; MAX_RELAY_PAYLOAD_BYTES + 1];
        host_sock
            .send_to(
                &encode_relay_frame(RelayOpcode::Forward, room_id, host_xuid, 3074, &oversized),
                relay_addr,
            )
            .unwrap();
        assert!(client_sock.recv_from(&mut buf).is_err());

        // 5. Room flood with MAX_ROOMS + 20 distinct xnkids keeps rooms <= MAX_ROOMS
        for i in 0..(MAX_ROOMS + 20) {
            let mut flood_xnkid = [0u8; 8];
            flood_xnkid.copy_from_slice(&(0x1000_0000_0000_0000u64 + i as u64).to_be_bytes());
            let _ = attacker_sock.send_to(
                &encode_relay_frame(RelayOpcode::Register, flood_xnkid, rogue_xuid, 3074, &[]),
                relay_addr,
            );
        }
        std::thread::sleep(Duration::from_millis(80));
        let st = relay.stats();
        assert!(st.rooms <= MAX_ROOMS);
        assert!(st.oversized_dropped >= 1);
        assert!(st.auth_rejected >= 5);
        assert_eq!(st.packets_relayed, 1);

        relay.shutdown();
    }
}

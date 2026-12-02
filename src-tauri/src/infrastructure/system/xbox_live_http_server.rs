use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;

use crate::domain::error::DomainError;
use crate::domain::player::now_utc_rfc3339;
use crate::domain::xbox_connected::{
    DownloadStatus, InstalledXboxPackageRecord, MarketplaceAcquisitionRecord,
    MarketplaceContentType, MarketplaceItemRecord, NetworkLayerKind, XboxAvatarProfileRecord,
    XboxDownloadRecord,
};
use crate::domain::xbox_lan::{
    derive_independent_online_xuid, derive_system_link_identity, LanInstallationIdentity,
    LanPeerRecord, LanRemoteFriendRequestRecord, LanRemoteMessageRecord, LanSessionInviteRecord,
    LanSessionRecord, LanTrustStatus, NetworkIsolationAuditEvent, SystemLinkTelemetryReport,
    XboxLanNetworkOverviewDto, XboxLiveConnectionState,
};
use crate::domain::xbox_live::{
    avatar_manifest_hex_to_base64, decode_base64_bounded as domain_decode_base64_bounded,
    encode_hex_upper_bytes, validate_xbox_gamertag_strict, validate_xbox_title_id,
    validate_xbox_xuid, XboxAchievementOrigin, XboxGamerZone, XboxLiveProfile, XboxMessageType,
    XboxPresenceState, XboxSessionMode,
};
use crate::domain::xbox_multiplayer::{
    resolve_effective_relay_endpoint, MultiplayerRuleError, XSessionLifecycleState,
    XSessionParticipantState, XSessionRecord,
};
use crate::infrastructure::db::manager::DatabaseManager;
use crate::infrastructure::db::xbox_achievements_repo::{
    UpsertCatalogAchievementInput, ValidatedUnlockInput, XboxAchievementsRepository,
};
use crate::infrastructure::db::xbox_connected_repo::{
    build_hub_catalog_payload, sha256_hex, RecordAcquisitionInput, XboxConnectedRepository,
};
use crate::infrastructure::db::xbox_lan_repo::XboxLanRepository;
use crate::infrastructure::db::xbox_live_repo::{
    CreateXboxSessionInput, SendXboxMessageInput, UpsertXboxAchievementInput, XboxLiveRepository,
};
use crate::infrastructure::db::xbox_multiplayer_repo::{
    CreateGameInviteInput, CreateXSessionInput, JoinXSessionInput, ModifyXSessionInput,
    RespondGameInviteOutcome, SearchXSessionsQuery, XboxMultiplayerRepository,
};
use crate::infrastructure::db::xbox_phase7_repo::{
    CreatePartyInput, PartyActionError, PartyDisbandError, RecordBeaconActivityInput,
    RecordNotificationInput, UniversalPartyRecord, UpsertAvatarItemInput,
    UpsertAvatarManifestInput, XboxPhase7Repository, MAX_XBOX360_PARTY_MEMBERS,
    PARTY_MEMBER_DISCONNECT_TIMEOUT_SECS, PARTY_MEMBER_PRUNE_TIMEOUT_SECS,
};
use crate::infrastructure::system::cover_cache::CoverCache;
use crate::infrastructure::system::security::SecurityManager;
use crate::infrastructure::system::universal_live_avatar::{
    find_profile_dashboard_gpd, import_user_stfs_avatar_package, inspect_avatar_runtime_assets,
    parse_avatar_manifest_from_gpd_bytes, sanitize_avatar_console_path, X_AVATAR_METADATA_SIZE,
};
use crate::infrastructure::system::universal_live_avatar_store::{
    build_avatar_store_catalog, build_avatar_storefront_manifest_xml, build_catalog_query_xml,
    build_purchase_history_xml, find_catalog_item_by_offer, parse_xbox_catalog_params,
    render_avatar_store_artwork_png, resolve_avatar_preview_binary,
};
use crate::infrastructure::system::universal_live_epix::{
    build_dashhome_manifest_xml, build_lan_submanifest_xml,
    build_marketplace_category_manifest_xml, build_marketplace_item_detail_manifest_xml,
    build_marketplace_submanifest_xml, render_dynamic_tile_png, EpixMarketplaceItem,
    FeaturedXbox360Game, UniversalLiveDashboardSnapshot,
};
use crate::infrastructure::system::universal_live_network_diag::{
    run_network_diagnostics, run_network_field_test,
};
use crate::infrastructure::system::universal_live_udp_relay::{
    RelayStatsSnapshot, UniversalLiveUdpRelay,
};
use crate::infrastructure::system::xbox_lan_network::{
    load_universal_live_network_config, save_universal_live_network_config,
    UniversalLiveNetworkConfig,
};
use crate::infrastructure::system::xbox_package_inspector::extract_package_thumbnail_png;

pub const DEFAULT_XBOX_LIVE_HTTP_PORT: u16 = 36090;
const MAX_HTTP_HEADER_BYTES: usize = 64 * 1024;
const MAX_HTTP_BODY_BYTES: usize = 2 * 1024 * 1024;
const MAX_CONCURRENT_CONNECTIONS: usize = 64;
const CONNECTION_IO_TIMEOUT: Duration = Duration::from_secs(5);

/// Callback invoked when the Xbox 360 console triggers a Marketplace download/install
/// directly via `POST /api/v1/console/marketplace/download`.
pub type ConsoleMarketplaceDownloadFn =
    Arc<dyn Fn(&str, &str) -> Result<serde_json::Value, DomainError> + Send + Sync>;

/// Port trait allowing the local loopback console HTTP server to delegate Marketplace,
/// free acquisition, resumable download management (Start/Pause/Resume/Cancel/Install),
/// purchase history, and verified package installation to `XboxConnectedService` without
/// creating an infrastructure -> application dependency cycle.
pub trait XboxMarketplaceBridge: Send + Sync {
    fn acquire_free(
        &self,
        profile_id: &str,
        item_id: &str,
        source: &str,
    ) -> Result<MarketplaceItemRecord, DomainError>;
    fn start_download(
        &self,
        profile_id: &str,
        item_id: &str,
    ) -> Result<XboxDownloadRecord, DomainError>;
    fn pause_download(&self, download_id: &str) -> Result<XboxDownloadRecord, DomainError>;
    fn resume_download(&self, download_id: &str) -> Result<XboxDownloadRecord, DomainError>;
    fn cancel_download(&self, download_id: &str) -> Result<XboxDownloadRecord, DomainError>;
    fn install_download(&self, download_id: &str) -> Result<XboxDownloadRecord, DomainError>;
    fn list_downloads(
        &self,
        profile_id: Option<&str>,
    ) -> Result<Vec<XboxDownloadRecord>, DomainError>;
    fn list_acquisitions(
        &self,
        profile_id: &str,
    ) -> Result<Vec<MarketplaceAcquisitionRecord>, DomainError>;
    fn list_installed_packages(
        &self,
        title_id_hex: Option<&str>,
    ) -> Result<Vec<InstalledXboxPackageRecord>, DomainError>;
    fn sync_local_packages(&self) -> Result<usize, DomainError>;
}

/// Port trait allowing the local loopback console HTTP server to delegate cross-installation
/// LAN operations to `XboxLanService` without creating an infrastructure -> application cycle.
pub trait XboxLanBridge: Send + Sync {
    fn get_overview(
        &self,
        profile_id: Option<&str>,
    ) -> Result<XboxLanNetworkOverviewDto, DomainError>;
    fn rotate_pairing_code(&self) -> Result<LanInstallationIdentity, DomainError>;
    fn pair_with_peer(
        &self,
        peer_installation_id: Option<&str>,
        peer_ip: Option<&str>,
        peer_port: Option<u16>,
        pairing_code: &str,
    ) -> Result<LanPeerRecord, DomainError>;
    fn revoke_peer(&self, peer_installation_id: &str) -> Result<LanPeerRecord, DomainError>;
    fn send_friend_request_to_peer(
        &self,
        local_profile_id: Option<&str>,
        peer_installation_id: &str,
        message: &str,
    ) -> Result<LanRemoteFriendRequestRecord, DomainError>;
    fn respond_remote_friend_request(
        &self,
        request_id: &str,
        action: &str,
    ) -> Result<LanRemoteFriendRequestRecord, DomainError>;
    fn remove_remote_friend(
        &self,
        local_profile_id: &str,
        remote_xuid: &str,
        peer_installation_id: Option<&str>,
    ) -> Result<(), DomainError>;
    fn send_message_to_peer(
        &self,
        local_profile_id: Option<&str>,
        peer_installation_id: &str,
        subject: &str,
        body: &str,
        message_type: &str,
    ) -> Result<LanRemoteMessageRecord, DomainError>;
    fn broadcast_presence_to_paired_peers(
        &self,
        xuid: &str,
        gamertag: &str,
        gamerscore: i64,
        presence_state: &str,
        title_id_hex: Option<&str>,
        game_title: &str,
    );
    fn broadcast_achievements_to_paired_peers(&self, _profile_id: &str) {}
    fn broadcast_avatar_manifest_to_paired_peers(
        &self,
        _xuid: &str,
        _gamertag: &str,
        _manifest_b64: &str,
        _body_type_code: i64,
    ) {
    }
    fn broadcast_party_update_to_paired_peers(&self, _party: &UniversalPartyRecord) {}
    fn broadcast_party_disband_to_paired_peers(
        &self,
        _party_id: &str,
        _leader_xuid: &str,
        _leader_gamertag: &str,
    ) {
    }
    fn broadcast_party_invite_to_peer(
        &self,
        _peer_installation_id: &str,
        _payload: serde_json::Value,
    ) {
    }
    fn broadcast_xsession_to_paired_peers(&self, _session: &XSessionRecord) {}
    fn broadcast_game_invite_to_peer(
        &self,
        _peer_installation_id: Option<&str>,
        _recipient_xuid: &str,
        _payload: serde_json::Value,
    ) {
    }
    #[allow(clippy::too_many_arguments)]
    fn create_lan_session(
        &self,
        local_profile_id: Option<&str>,
        title_id_hex: Option<&str>,
        game_title: &str,
        session_mode: &str,
        max_players: i64,
        xnkid_hex: &str,
        xnkey_hex: &str,
        qos_payload_hex: &str,
    ) -> Result<LanSessionRecord, DomainError>;
    fn join_lan_session(
        &self,
        local_profile_id: Option<&str>,
        session_id: &str,
    ) -> Result<LanSessionRecord, DomainError>;
    fn leave_lan_session(
        &self,
        local_profile_id: Option<&str>,
        session_id: &str,
    ) -> Result<LanSessionRecord, DomainError>;
    fn invite_peer_to_session(
        &self,
        local_profile_id: Option<&str>,
        session_id: &str,
        peer_installation_id: &str,
    ) -> Result<LanSessionInviteRecord, DomainError>;
    fn respond_session_invite(
        &self,
        invite_id: &str,
        action: &str,
    ) -> Result<LanSessionInviteRecord, DomainError>;
    #[allow(clippy::too_many_arguments)]
    fn announce_system_link_host(
        &self,
        local_profile_id: Option<&str>,
        title_id_hex: Option<&str>,
        game_title: &str,
        xnkid_hex: &str,
        xnkey_hex: &str,
        qos_payload_hex: &str,
        system_link_port: Option<u16>,
    ) -> Result<LanSessionRecord, DomainError>;
    fn reconcile_all_paired_peers(&self) -> Result<usize, DomainError>;
}

struct ServerInner {
    addr: SocketAddr,
    running: AtomicBool,
    external_blocked_count: AtomicUsize,
    redirected_requests_count: AtomicUsize,
    udp_relay: Option<UniversalLiveUdpRelay>,
    shutdown_tx: std::sync::Mutex<Option<oneshot::Sender<()>>>,
}

impl ServerInner {
    fn relay_port(&self) -> Option<u16> {
        self.udp_relay
            .as_ref()
            .filter(|r| r.is_running())
            .map(UniversalLiveUdpRelay::port)
    }

    fn relay_endpoint_for(&self, host_ip: &str) -> Option<String> {
        self.udp_relay
            .as_ref()
            .filter(|r| r.is_running())
            .map(|r| r.relay_endpoint_for(host_ip))
    }

    fn resolve_relay_endpoint(
        &self,
        configured_public_relay: Option<&str>,
        discovered_reflexive: Option<&str>,
        lan_ipv4: Option<&str>,
        allow_loopback_fallback: bool,
    ) -> Option<String> {
        if let Some(relay) = self.udp_relay.as_ref().filter(|r| r.is_running()) {
            return relay
                .resolve_endpoint(
                    configured_public_relay,
                    discovered_reflexive,
                    lan_ipv4,
                    allow_loopback_fallback,
                )
                .map(|res| res.endpoint);
        }
        resolve_effective_relay_endpoint(
            configured_public_relay,
            discovered_reflexive,
            lan_ipv4,
            None,
            allow_loopback_fallback,
        )
        .map(|res| res.endpoint)
    }

    fn relay_stats(&self) -> RelayStatsSnapshot {
        self.udp_relay
            .as_ref()
            .map(UniversalLiveUdpRelay::stats)
            .unwrap_or_default()
    }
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
        Self::start_with_console_downloader_and_lan(db, preferred_port, console_downloader, None)
    }

    pub fn start_with_console_downloader_and_lan(
        db: DatabaseManager,
        preferred_port: u16,
        console_downloader: Option<ConsoleMarketplaceDownloadFn>,
        lan_bridge: Option<Arc<dyn XboxLanBridge>>,
    ) -> Result<Self, DomainError> {
        Self::start_with_bridges(db, preferred_port, console_downloader, lan_bridge, None)
    }

    pub fn start_with_bridges(
        db: DatabaseManager,
        preferred_port: u16,
        console_downloader: Option<ConsoleMarketplaceDownloadFn>,
        lan_bridge: Option<Arc<dyn XboxLanBridge>>,
        marketplace_bridge: Option<Arc<dyn XboxMarketplaceBridge>>,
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

        let udp_relay = UniversalLiveUdpRelay::start(None);
        let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
        let inner = Arc::new(ServerInner {
            addr,
            running: AtomicBool::new(true),
            external_blocked_count: AtomicUsize::new(0),
            redirected_requests_count: AtomicUsize::new(0),
            udp_relay,
            shutdown_tx: std::sync::Mutex::new(Some(shutdown_tx)),
        });

        let inner_bg = Arc::clone(&inner);
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            let listener = TcpListener::from_std(std_listener)
                .map_err(|e| DomainError::Io(format!("falha TcpListener::from_std: {e}")))?;
            handle.spawn(async move {
                run_accept_loop(
                    listener,
                    db,
                    inner_bg,
                    console_downloader,
                    lan_bridge,
                    marketplace_bridge,
                    shutdown_rx,
                )
                .await;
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
                        run_accept_loop(
                            listener,
                            db,
                            inner_bg,
                            console_downloader,
                            lan_bridge,
                            marketplace_bridge,
                            shutdown_rx,
                        )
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

    pub fn relay_port(&self) -> Option<u16> {
        self.inner.relay_port()
    }

    pub fn relay_endpoint_for(&self, host_ip: &str) -> Option<String> {
        self.inner.relay_endpoint_for(host_ip)
    }

    pub fn relay_stats(&self) -> RelayStatsSnapshot {
        self.inner.relay_stats()
    }

    pub fn shutdown(&self) {
        self.inner.running.store(false, Ordering::Release);
        if let Some(ref relay) = self.inner.udp_relay {
            relay.shutdown();
        }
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
    lan_bridge: Option<Arc<dyn XboxLanBridge>>,
    marketplace_bridge: Option<Arc<dyn XboxMarketplaceBridge>>,
    mut shutdown_rx: oneshot::Receiver<()>,
) {
    let conn_semaphore = Arc::new(tokio::sync::Semaphore::new(MAX_CONCURRENT_CONNECTIONS));
    loop {
        tokio::select! {
            _ = &mut shutdown_rx => break,
            accept_res = listener.accept() => {
                match accept_res {
                    Ok((mut stream, _peer)) => {
                        let Ok(permit) = conn_semaphore.clone().try_acquire_owned() else {
                            let busy = HttpResponse::error(
                                503,
                                "Service Unavailable",
                                "servidor local ocupado (limite de conexões simultâneas atingido)",
                            )
                            .to_bytes();
                            tokio::spawn(async move {
                                let _ = tokio::time::timeout(CONNECTION_IO_TIMEOUT, stream.write_all(&busy)).await;
                                let _ = stream.shutdown().await;
                            });
                            continue;
                        };
                        let db_conn = db.clone();
                        let inner_conn = Arc::clone(&inner);
                        let dl_cb = console_downloader.clone();
                        let lan_cb = lan_bridge.clone();
                        let mkt_cb = marketplace_bridge.clone();
                        tokio::spawn(async move {
                            let _permit = permit;
                            let _ = handle_connection(
                                stream,
                                db_conn,
                                inner_conn,
                                dl_cb,
                                lan_cb,
                                mkt_cb,
                            )
                            .await;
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
                    return Some(percent_decode_query_value(v));
                }
            }
        }
        None
    }
}

fn percent_decode_query_value(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Ok(h1), Ok(h2)) = (
                std::str::from_utf8(&bytes[i + 1..i + 2]),
                std::str::from_utf8(&bytes[i + 2..i + 3]),
            ) {
                let hex = format!("{h1}{h2}");
                if let Ok(val) = u8::from_str_radix(&hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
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

    fn internal_error(context: &str, err: impl std::fmt::Display) -> Self {
        tracing::error!(context, error = %err, "xbox live http server internal error");
        Self::error(500, "Internal Server Error", "erro interno no servidor")
    }

    fn party_action_error(err: PartyActionError) -> Self {
        match err {
            PartyActionError::NotLeader(msg) | PartyActionError::Forbidden(msg) => {
                Self::error(403, "Forbidden", &msg)
            }
            PartyActionError::Conflict(msg) => Self::error(409, "Conflict", &msg),
            PartyActionError::Domain(DomainError::NotFound(msg)) => {
                Self::error(404, "Not Found", &msg)
            }
            PartyActionError::Domain(DomainError::Conflict(msg)) => {
                Self::error(409, "Conflict", &msg)
            }
            PartyActionError::Domain(DomainError::Validation(msg)) => {
                Self::error(400, "Bad Request", &msg)
            }
            PartyActionError::Domain(other) => Self::internal_error("party_action", other),
        }
    }

    fn multiplayer_error(err: MultiplayerRuleError) -> Self {
        let (status, reason) = err.http_status();
        let body = match &err {
            MultiplayerRuleError::VersionMismatch {
                host_version,
                client_version,
                message,
            } => serde_json::json!({
                "ok": false,
                "code": err.code(),
                "error": message,
                "hostVersion": host_version,
                "clientVersion": client_version,
            }),
            MultiplayerRuleError::Database(raw) => {
                tracing::error!(error = %raw, "xsession multiplayer database error");
                serde_json::json!({
                    "ok": false,
                    "code": err.code(),
                    "error": "erro interno no servidor",
                })
            }
            _ => serde_json::json!({
                "ok": false,
                "code": err.code(),
                "error": err.message(),
            }),
        };
        Self::json(status, reason, &body)
    }

    fn xml(body: String, head_only: bool) -> Self {
        Self {
            status: 200,
            reason: "OK",
            content_type: "text/xml; charset=utf-8",
            extra_headers: vec![("X-Universal-Live-Epix".to_string(), "1".to_string())],
            body: body.into_bytes(),
            head_only,
        }
    }

    fn png(bytes: Vec<u8>, head_only: bool) -> Self {
        Self::image(bytes, "image/png", head_only)
    }

    fn image(bytes: Vec<u8>, content_type: &'static str, head_only: bool) -> Self {
        Self {
            status: 200,
            reason: "OK",
            content_type,
            extra_headers: vec![("X-Universal-Live-Asset".to_string(), "1".to_string())],
            body: bytes,
            head_only,
        }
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

enum HttpReadError {
    EofOrTimeout,
    BadRequest(&'static str),
    PayloadTooLarge,
    HeaderTooLarge,
    NotImplemented(&'static str),
}

impl HttpReadError {
    fn to_response(&self) -> Option<HttpResponse> {
        match self {
            Self::EofOrTimeout => None,
            Self::BadRequest(msg) => Some(HttpResponse::error(400, "Bad Request", msg)),
            Self::PayloadTooLarge => Some(HttpResponse::error(
                413,
                "Payload Too Large",
                "corpo da requisição HTTP excede o limite permitido",
            )),
            Self::HeaderTooLarge => Some(HttpResponse::error(
                431,
                "Request Header Fields Too Large",
                "cabeçalhos HTTP excedem o limite permitido",
            )),
            Self::NotImplemented(msg) => Some(HttpResponse::error(501, "Not Implemented", msg)),
        }
    }
}

async fn read_http_request(stream: &mut TcpStream) -> Result<ParsedRequest, HttpReadError> {
    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 2048];
    let header_end = loop {
        let n = tokio::time::timeout(CONNECTION_IO_TIMEOUT, stream.read(&mut chunk))
            .await
            .map_err(|_| HttpReadError::EofOrTimeout)?
            .map_err(|_| HttpReadError::EofOrTimeout)?;
        if n == 0 {
            return Err(HttpReadError::EofOrTimeout);
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = find_header_end(&buf) {
            break pos;
        }
        if buf.len() > MAX_HTTP_HEADER_BYTES {
            return Err(HttpReadError::HeaderTooLarge);
        }
    };

    let head_str = std::str::from_utf8(&buf[..header_end])
        .map_err(|_| HttpReadError::BadRequest("Cabeçalhos HTTP com codificação inválida"))?;
    let mut lines = head_str.split("\r\n");
    let request_line = lines
        .next()
        .ok_or(HttpReadError::BadRequest("Linha de requisição HTTP ausente"))?;
    let mut parts = request_line.split_whitespace();
    let method = parts
        .next()
        .ok_or(HttpReadError::BadRequest("Método HTTP ausente"))?
        .to_ascii_uppercase();
    let raw_target = parts
        .next()
        .ok_or(HttpReadError::BadRequest("Alvo HTTP ausente"))?;
    let (path, query) = match raw_target.split_once('?') {
        Some((p, q)) => (p.to_string(), q.to_string()),
        None => (raw_target.to_string(), String::new()),
    };

    let mut headers = Vec::new();
    let mut content_length: Option<usize> = None;
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let Some((k, v)) = line.split_once(':') else {
            return Err(HttpReadError::BadRequest("Cabeçalho HTTP malformado"));
        };
        let key = k.trim().to_string();
        let val = v.trim().to_string();
        if key.eq_ignore_ascii_case("transfer-encoding") {
            return Err(HttpReadError::NotImplemented(
                "Transfer-Encoding não suportado na API loopback local",
            ));
        }
        if key.eq_ignore_ascii_case("content-length") {
            if content_length.is_some() {
                return Err(HttpReadError::BadRequest(
                    "Cabeçalho Content-Length duplicado",
                ));
            }
            if val.is_empty() || !val.bytes().all(|b| b.is_ascii_digit()) {
                return Err(HttpReadError::BadRequest("Cabeçalho Content-Length inválido"));
            }
            let parsed = val
                .parse::<usize>()
                .map_err(|_| HttpReadError::BadRequest("Cabeçalho Content-Length inválido"))?;
            content_length = Some(parsed);
        }
        headers.push((key, val));
    }

    let content_length = content_length.unwrap_or(0);
    if content_length > MAX_HTTP_BODY_BYTES {
        return Err(HttpReadError::PayloadTooLarge);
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
            .map_err(|_| HttpReadError::EofOrTimeout)?
            .map_err(|_| HttpReadError::EofOrTimeout)?;
        if n == 0 {
            return Err(HttpReadError::BadRequest(
                "Corpo HTTP truncado antes do Content-Length",
            ));
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(content_length);

    Ok(ParsedRequest {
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
    inner: Arc<ServerInner>,
    console_downloader: Option<ConsoleMarketplaceDownloadFn>,
    lan_bridge: Option<Arc<dyn XboxLanBridge>>,
    marketplace_bridge: Option<Arc<dyn XboxMarketplaceBridge>>,
) -> Result<(), std::io::Error> {
    let port = inner.addr.port();
    let started = Instant::now();
    let req = match read_http_request(&mut stream).await {
        Ok(req) => req,
        Err(err) => {
            if let Some(err_resp) = err.to_response() {
                let bytes = err_resp.to_bytes();
                let _ = tokio::time::timeout(CONNECTION_IO_TIMEOUT, stream.write_all(&bytes)).await;
                let _ = stream.shutdown().await;
            }
            return Ok(());
        }
    };

    let method = req.method.clone();
    let path = req.path.clone();
    let from_console = req.path.starts_with("/api/v1/console/")
        || req.path.starts_with("/api/v1/universal-live/")
        || req.header("x-uch-console-bridge").is_some();
    let caller_header = req
        .header("x-uch-console-bridge")
        .unwrap_or("xenia-console")
        .to_string();
    let db_for_dispatch = db.clone();
    let inner_for_dispatch = Arc::clone(&inner);
    let resp = tokio::task::spawn_blocking(move || {
        dispatch_request(
            &req,
            &db_for_dispatch,
            &inner_for_dispatch,
            console_downloader.as_ref(),
            lan_bridge.as_deref(),
            marketplace_bridge.as_deref(),
        )
    })
    .await
    .unwrap_or_else(|_| {
        tracing::error!("xbox live http dispatch worker panicked");
        HttpResponse::error(500, "Internal Server Error", "erro interno no servidor")
    });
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
    live_repo.get_active_profile().ok().flatten().or_else(|| {
        live_repo
            .list_profiles()
            .ok()
            .and_then(|v| v.into_iter().next())
    })
}

fn resolve_xenia_root(db: &DatabaseManager, override_path: Option<&str>) -> std::path::PathBuf {
    if let Some(p) = override_path.map(str::trim).filter(|s| !s.is_empty()) {
        return std::path::PathBuf::from(p);
    }
    if let Ok(env_root) = std::env::var("UCH_XENIA_ROOT") {
        let trimmed = env_root.trim();
        if !trimmed.is_empty() {
            return std::path::PathBuf::from(trimmed);
        }
    }
    // Check SQLite emulators table (configured Xenia Guide HUD / Canary executable parent dir)
    if let Ok(Some(exe_str)) = db.with_connection(|conn| {
        let stmt = conn.prepare(
            "SELECT executable_path FROM emulators
             WHERE executable_path IS NOT NULL AND trim(executable_path) != ''
               AND (lower(slug) LIKE '%xenia%' OR lower(executable_path) LIKE '%xenia%')
             ORDER BY CASE WHEN lower(executable_path) LIKE '%xenia_guide_hud%' THEN 0 ELSE 1 END
             LIMIT 1",
        );
        let Ok(mut st) = stmt else {
            return Ok(None);
        };
        let mut rows = match st.query([]) {
            Ok(r) => r,
            Err(_) => return Ok(None),
        };
        if let Ok(Some(row)) = rows.next() {
            let path_s: String = row.get(0).unwrap_or_default();
            if !path_s.trim().is_empty() {
                return Ok(Some(path_s));
            }
        }
        Ok(None)
    }) {
        let exe_path = std::path::PathBuf::from(&exe_str);
        if let Some(parent) = exe_path.parent() {
            if parent.join("systems").join("17559").is_dir() || parent.is_dir() {
                return parent.to_path_buf();
            }
        }
    }
    // Walk up from current_dir and current_exe looking for emulators/XENIA_GUIDE_HUD
    for mut cur in [
        std::env::current_dir().ok(),
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(std::path::Path::to_path_buf)),
    ]
    .into_iter()
    .flatten()
    {
        for _ in 0..6 {
            let candidate = cur.join("emulators").join("XENIA_GUIDE_HUD");
            if candidate.join("systems").join("17559").is_dir() || candidate.is_dir() {
                return candidate;
            }
            if !cur.pop() {
                break;
            }
        }
    }
    std::env::current_dir()
        .unwrap_or_default()
        .join("emulators")
        .join("XENIA_GUIDE_HUD")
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

fn clamp_trimmed_chars(raw: &str, max_chars: usize) -> String {
    raw.trim().chars().take(max_chars).collect()
}

fn gamer_zone_to_xbox_code(zone: XboxGamerZone) -> i32 {
    match zone {
        XboxGamerZone::Recreation => 1,
        XboxGamerZone::Pro => 2,
        XboxGamerZone::Family => 3,
        XboxGamerZone::Underground => 4,
    }
}

fn parse_gamer_zone_from_console(
    zone_str: Option<&str>,
    zone_code: Option<i64>,
    fallback: XboxGamerZone,
) -> Result<XboxGamerZone, DomainError> {
    if let Some(code) = zone_code {
        return match code {
            1 => Ok(XboxGamerZone::Recreation),
            2 => Ok(XboxGamerZone::Pro),
            3 => Ok(XboxGamerZone::Family),
            4 => Ok(XboxGamerZone::Underground),
            other => Err(DomainError::Validation(format!(
                "código de Gamer Zone Xbox 360 inválido: {other} (esperado 1..4)"
            ))),
        };
    }
    if let Some(raw) = zone_str.map(str::trim).filter(|s| !s.is_empty()) {
        return match raw.to_ascii_lowercase().as_str() {
            "recreation" | "recreacao" | "recreação" => Ok(XboxGamerZone::Recreation),
            "pro" | "profissional" => Ok(XboxGamerZone::Pro),
            "family" | "familia" | "família" => Ok(XboxGamerZone::Family),
            "underground" | "alternativo" => Ok(XboxGamerZone::Underground),
            _ => XboxGamerZone::parse(raw),
        };
    }
    Ok(fallback)
}

fn extract_profile_extended_fields(settings_json: &str) -> (String, String) {
    let parsed: serde_json::Value =
        serde_json::from_str(settings_json).unwrap_or_else(|_| serde_json::json!({}));
    let real_name = parsed
        .get("realName")
        .and_then(serde_json::Value::as_str)
        .map(|s| clamp_trimmed_chars(s, 128))
        .unwrap_or_default();
    let location = parsed
        .get("location")
        .and_then(serde_json::Value::as_str)
        .map(|s| clamp_trimmed_chars(s, 40))
        .unwrap_or_default();
    (real_name, location)
}

fn merge_profile_extended_fields(
    settings_json: &str,
    real_name: Option<&str>,
    location: Option<&str>,
) -> String {
    let mut map = serde_json::from_str::<serde_json::Value>(settings_json)
        .ok()
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    if let Some(name) = real_name {
        map.insert(
            "realName".to_string(),
            serde_json::Value::String(clamp_trimmed_chars(name, 128)),
        );
    }
    if let Some(loc) = location {
        map.insert(
            "location".to_string(),
            serde_json::Value::String(clamp_trimmed_chars(loc, 40)),
        );
    }
    serde_json::Value::Object(map).to_string()
}

/// Computes the authoritative single source of truth `XboxLiveConnectionState`
/// consumed by both `GET /api/v1/console/connection-state` and `GET /api/v1/console/bootstrap`.
fn build_connection_state(
    live_repo: &XboxLiveRepository,
    connected_repo: &XboxConnectedRepository,
    lan_repo: &XboxLanRepository,
    lan_bridge: Option<&dyn XboxLanBridge>,
    server: &ServerInner,
    console_auth_verified: bool,
    xuid_opt: Option<&str>,
) -> XboxLiveConnectionState {
    let external_services_blocked_count = server.external_blocked_count.load(Ordering::Relaxed);
    let redirected_requests_count = server.redirected_requests_count.load(Ordering::Relaxed);
    let profile = resolve_console_profile(live_repo, xuid_opt);
    let lan_identity = lan_repo.get_or_init_identity().ok();
    let lan_peers = lan_repo.list_peers().unwrap_or_default();
    let lan_peers_discovered_count = lan_peers.len();
    let lan_peers_paired_count = lan_peers
        .iter()
        .filter(|p| p.trust_status == LanTrustStatus::Paired)
        .count();
    let lan_peers_online_count = lan_peers.iter().filter(|p| p.is_online).count();
    let lan_overview = lan_bridge.and_then(|lan| {
        lan.get_overview(profile.as_ref().map(|p| p.id.as_str()))
            .ok()
    });
    let lan_connected = lan_overview
        .as_ref()
        .is_some_and(|ov| ov.lan_server_running || ov.discovery_running)
        || lan_identity.as_ref().is_some_and(|id| id.lan_enabled);
    let lan_installation_id = lan_identity
        .as_ref()
        .map(|i| i.installation_id.clone())
        .unwrap_or_default();
    let lan_system_link_port = lan_identity
        .as_ref()
        .map(|i| i.system_link_port)
        .unwrap_or(3074);

    let open_sessions_count = live_repo
        .list_sessions()
        .unwrap_or_default()
        .into_iter()
        .filter(|s| s.status.as_str() != "closed")
        .count()
        + lan_repo
            .list_lan_sessions()
            .unwrap_or_default()
            .into_iter()
            .filter(|s| s.status != "closed")
            .count();

    let updated_at = now_utc_rfc3339();

    let Some(profile) = profile else {
        return XboxLiveConnectionState {
            profile_selected: false,
            profile_id: None,
            gamertag: String::new(),
            xuid: String::new(),
            online_xuid: String::new(),
            auth_state: "unauthenticated".to_string(),
            auth_verified: console_auth_verified,
            hub_available: true,
            is_offline: true,
            is_connected_to_universal_live: false,
            connection_phase: "none_selected".to_string(),
            dashboard_manifest_ready: true,
            external_services_blocked_count,
            redirected_requests_count,
            virtual_gold_active: false,
            presence_state: "offline".to_string(),
            activity_text: String::new(),
            lan_connected,
            lan_installation_id,
            lan_system_link_port,
            lan_peers_discovered_count,
            lan_peers_paired_count,
            lan_peers_online_count,
            social_service_state: "offline".to_string(),
            sessions_service_state: if lan_connected {
                "degraded".to_string()
            } else {
                "offline".to_string()
            },
            achievements_service_state: "offline".to_string(),
            game_connection_state: "offline".to_string(),
            friends_total_count: 0,
            friends_online_count: 0,
            unread_messages_count: 0,
            pending_requests_count: 0,
            open_sessions_count,
            active_title_id_hex: None,
            active_title_name: None,
            official_microsoft_live: false,
            updated_at,
        };
    };

    let friends = live_repo.list_friends(&profile.id).unwrap_or_default();
    let friends_total_count = friends.len();
    let friends_online_count = friends
        .iter()
        .filter(|f| f.presence_state.as_str() != "offline")
        .count();

    let friend_requests = connected_repo
        .list_friend_requests(&profile.id)
        .unwrap_or_default();
    let remote_requests = lan_repo
        .list_remote_friend_requests(&profile.id)
        .unwrap_or_default();
    let pending_requests_count = friend_requests
        .iter()
        .filter(|r| r.status == "pending" && r.recipient_profile_id == profile.id)
        .count()
        + remote_requests
            .iter()
            .filter(|r| r.status == "pending" && r.direction == "incoming")
            .count();

    let messages = live_repo.list_messages(&profile.id).unwrap_or_default();
    let remote_messages = lan_repo
        .list_remote_messages(&profile.id)
        .unwrap_or_default();
    let unread_messages_count = messages
        .iter()
        .filter(|m| !m.is_read && m.recipient_profile_id == profile.id)
        .count()
        + remote_messages
            .iter()
            .filter(|m| !m.is_read && m.direction == "incoming")
            .count();

    let virtual_gold_active = profile.subscription_state.enables_social_features();
    let presence_str = profile.presence_state.as_str().to_string();
    let explicitly_offline = presence_str == "offline"
        || profile.subscription_state.as_str() == "offline"
        || profile.subscription_state.as_str() == "services_unavailable";
    let is_connected_to_universal_live = !explicitly_offline;
    let auth_state = if explicitly_offline {
        "offline".to_string()
    } else if console_auth_verified {
        "authenticated".to_string()
    } else {
        "local_session".to_string()
    };
    let social_service_state = if !is_connected_to_universal_live {
        "offline".to_string()
    } else if virtual_gold_active {
        "ready".to_string()
    } else {
        "degraded".to_string()
    };
    let sessions_service_state = if !is_connected_to_universal_live {
        "offline".to_string()
    } else if lan_connected {
        "ready".to_string()
    } else {
        "degraded".to_string()
    };
    let achievements_service_state = if is_connected_to_universal_live {
        "ready".to_string()
    } else {
        "offline".to_string()
    };
    let game_connection_state = if !is_connected_to_universal_live {
        "offline".to_string()
    } else if presence_str == "playing" {
        "in_game_online".to_string()
    } else if presence_str == "in_dashboard" || presence_str == "online" || presence_str == "away" {
        "in_dashboard_online".to_string()
    } else {
        "local_only".to_string()
    };
    let online_xuid = derive_independent_online_xuid(&profile.xuid);
    let connection_phase = if explicitly_offline {
        "disconnected".to_string()
    } else if !console_auth_verified {
        "profile_selected".to_string()
    } else if !virtual_gold_active || !lan_connected {
        "partially_available".to_string()
    } else {
        "connected".to_string()
    };

    XboxLiveConnectionState {
        profile_selected: true,
        profile_id: Some(profile.id),
        gamertag: profile.gamertag,
        xuid: profile.xuid,
        online_xuid,
        auth_state,
        auth_verified: console_auth_verified,
        hub_available: true,
        is_offline: explicitly_offline,
        is_connected_to_universal_live,
        connection_phase,
        dashboard_manifest_ready: is_connected_to_universal_live,
        external_services_blocked_count,
        redirected_requests_count,
        virtual_gold_active,
        presence_state: presence_str,
        activity_text: profile.presence_activity_text,
        lan_connected,
        lan_installation_id,
        lan_system_link_port,
        lan_peers_discovered_count,
        lan_peers_paired_count,
        lan_peers_online_count,
        social_service_state,
        sessions_service_state,
        achievements_service_state,
        game_connection_state,
        friends_total_count,
        friends_online_count,
        unread_messages_count,
        pending_requests_count,
        open_sessions_count,
        active_title_id_hex: None,
        active_title_name: None,
        official_microsoft_live: false,
        updated_at,
    }
}

/// Returns `true` for routes that MUST present a valid `Authorization: Bearer <token>`
/// (fail-closed console authentication). Only explicit read-only health/status/catalog/EPIX
/// endpoints and Retail 17559 `AvatarEditor.xex` SOAP catalog queries are exempt.
fn requires_console_bearer_auth(method: &str, path: &str) -> bool {
    if matches!(method, "GET" | "HEAD")
        && (path == "/health"
            || path == "/api/v1/auth/verify"
            || path == "/api/v1/console/status"
            || path == "/api/v1/console/avatar/store/catalog"
            || path == "/api/v1/console/avatar/store/offer"
            || path == "/api/v1/console/marketplace"
            || path == "/api/v1/console/marketplace/installed"
            || path.starts_with("/api/v1/console/marketplace/item/")
            || path.starts_with("/api/v1/console/marketplace/title/")
            || path.starts_with("/api/v1/universal-live/")
            || path.starts_with("/global/")
            || path.starts_with("/Global/")
            || path.starts_with("/api/v1/marketplace/"))
    {
        return false;
    }

    let normalized = path
        .strip_prefix("/api/v1/universal-live/proxy")
        .unwrap_or(path);
    let norm_lower = normalized.to_ascii_lowercase();
    if matches!(method, "GET" | "POST" | "HEAD")
        && (norm_lower == "/catalog/catalog.asmx/query"
            || norm_lower == "/xbos/history.asmx/query")
    {
        return false;
    }

    path.starts_with("/api/v1/console/") || (method == "POST" && path == "/sessions")
}

/// Validates `Authorization: Bearer <token>` on `/api/v1/console/*` endpoints.
/// When a Bearer header is supplied (always sent by Hub-launched Xenia via `UCH_LIVE_BRIDGE_TOKEN`),
/// it MUST match an active, non-revoked, non-expired session in `xbox_live_auth_sessions`.
fn verify_console_auth(
    req: &ParsedRequest,
    connected_repo: &XboxConnectedRepository,
) -> Result<Option<String>, HttpResponse> {
    let Some(auth_hdr) = req.header("authorization") else {
        return Ok(None);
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
        Ok(Some(session)) => Ok(Some(session.profile_id)),
        Ok(None) => Err(HttpResponse::error(
            401,
            "Unauthorized",
            "Token Bearer do console inválido, revogado ou expirado",
        )),
        Err(err) => Err(HttpResponse::internal_error("verify_bearer_token", err)),
    }
}

/// Resolves the acting local Xbox Live profile strictly bound to the authenticated Bearer token.
/// When authenticated, rejects any requested `xuid` that does not match the token owner (closing
/// both cross-profile takeover and remote-XUID spoofing).
fn resolve_authenticated_profile(
    live_repo: &XboxLiveRepository,
    authed_profile_id: Option<&str>,
    requested_xuid: Option<&str>,
) -> Result<XboxLiveProfile, HttpResponse> {
    let requested_clean = requested_xuid.map(str::trim).filter(|s| !s.is_empty());
    if let Some(auth_pid) = authed_profile_id {
        let authed_prof = live_repo.get_profile(auth_pid).map_err(|_| {
            HttpResponse::error(401, "Unauthorized", "perfil autenticado não encontrado")
        })?;
        if let Some(rx) = requested_clean {
            if !authed_prof.xuid.eq_ignore_ascii_case(rx) {
                return Err(HttpResponse::error(
                    403,
                    "Forbidden",
                    "token Bearer autenticado não pertence ao perfil solicitado",
                ));
            }
        }
        return Ok(authed_prof);
    }
    resolve_console_profile(live_repo, requested_clean)
        .ok_or_else(|| HttpResponse::error(404, "Not Found", "perfil ativo não encontrado"))
}

/// Confines a user-supplied filesystem path strictly inside `xenia_root`, rejecting UNC paths,
/// NUL bytes, and parent-directory / symlink escapes with HTTP 403 Forbidden.
fn confine_path_to_xenia_root(
    xenia_root: &std::path::Path,
    raw: &str,
) -> Result<std::path::PathBuf, HttpResponse> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.contains('\0')
        || trimmed.starts_with("\\\\")
        || trimmed.starts_with("//")
    {
        return Err(HttpResponse::error(
            403,
            "Forbidden",
            "caminho fora da área autorizada do emulador bloqueado por segurança",
        ));
    }
    SecurityManager::ensure_within_base(xenia_root, std::path::Path::new(trimmed)).map_err(|_| {
        HttpResponse::error(
            403,
            "Forbidden",
            "caminho fora da área autorizada do emulador bloqueado por segurança",
        )
    })
}

/// Sanitizes a filename for safe inclusion in an HTTP `Content-Disposition` header parameter.
fn sanitize_content_disposition_filename(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '"' | '\\' | '/' | '\r' | '\n' | ';' | ':')
        })
        .take(128)
        .collect();
    let trimmed = clean.trim();
    if trimmed.is_empty() {
        "package.bin".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Converts a raw Windows/host filesystem path into a safe logical Xbox 360 console path
/// (`HDD:\Content\...`) so host directories and usernames are never exposed over console APIs.
fn sanitize_console_path(raw: Option<&str>) -> Option<String> {
    let p = raw?.trim();
    if p.is_empty() {
        return None;
    }
    if p.starts_with("hub://") {
        return Some(p.to_string());
    }
    let norm = p.replace('/', "\\");
    let lower = norm.to_ascii_lowercase();
    if let Some(idx) = lower.find("\\content\\0000000000000000\\") {
        return Some(format!("HDD:{}", &norm[idx..]));
    }
    if let Some(idx) = lower.find("\\content\\") {
        return Some(format!("HDD:{}", &norm[idx..]));
    }
    std::path::Path::new(p)
        .file_name()
        .and_then(|f| f.to_str())
        .map(|f| format!("HDD:\\Downloads\\{f}"))
}

fn marketplace_item_to_console_json(item: &MarketplaceItemRecord, port: u16) -> serde_json::Value {
    let thumb_url = format!(
        "http://127.0.0.1:{port}/api/v1/universal-live/marketplace/thumb/{}.png",
        item.id
    );
    serde_json::json!({
        "id": item.id,
        "slug": item.slug,
        "title": item.title,
        "subtitle": item.subtitle,
        "description": item.description,
        "publisher": item.publisher,
        "contentType": item.content_type,
        "category": item.category,
        "titleIdHex": item.title_id_hex,
        "mediaIdHex": item.media_id_hex,
        "contentIdHex": item.content_id_hex,
        "stfsContentTypeHex": item.stfs_content_type_hex,
        "originalFilename": item.original_filename,
        "dependencies": item.dependencies,
        "compatibilityStatus": item.compatibility_status,
        "xeniaCompatibilityNote": item.xenia_compatibility_note,
        "avatarOfferIdHex": item.avatar_offer_id_hex,
        "avatarAssetGuid": item.avatar_asset_guid,
        "isAvailable": item.is_available,
        "version": item.version,
        "pricePoints": 0,
        "priceLabel": "Grátis",
        "isFree": true,
        "fileSizeBytes": item.file_size_bytes,
        "sha256Expected": item.sha256_expected,
        "thumbnailUrl": thumb_url,
        "screenshots": item.screenshots,
        "installTargetKind": item.install_target_kind,
        "sourceOrigin": item.source_origin,
        "ownedByActiveProfile": item.owned_by_active_profile,
        "installedVersion": item.installed_version,
        "createdAt": item.created_at,
        "updatedAt": item.updated_at,
        "officialMicrosoftLive": false,
    })
}

fn download_to_console_json(dl: &XboxDownloadRecord) -> serde_json::Value {
    serde_json::json!({
        "id": dl.id,
        "profileId": dl.profile_id,
        "marketplaceItemId": dl.marketplace_item_id,
        "title": dl.title,
        "contentType": dl.content_type,
        "status": dl.status,
        "stageLabelPt": dl.stage_label_pt,
        "bytesDownloaded": dl.bytes_downloaded,
        "totalBytes": dl.total_bytes,
        "speedBytesPerSec": dl.speed_bytes_per_sec,
        "progressPercent": dl.progress_percent,
        "resumable": dl.resumable,
        "attemptCount": dl.attempt_count,
        "integrityVerified": dl.integrity_verified,
        "actualSha256": dl.actual_sha256,
        "installedPath": sanitize_console_path(dl.installed_path.as_deref()),
        "errorMessage": dl.error_message,
        "startedAt": dl.started_at,
        "updatedAt": dl.updated_at,
        "completedAt": dl.completed_at,
    })
}

fn item_has_real_stfs_thumbnail(item: &MarketplaceItemRecord) -> bool {
    if item.source_origin == "user_local_source" && !item.download_url.starts_with("http://") {
        let p = std::path::Path::new(&item.download_url);
        if p.is_file() {
            return extract_package_thumbnail_png(p).is_some();
        }
    }
    false
}

fn to_epix_marketplace_item(item: &MarketplaceItemRecord) -> EpixMarketplaceItem {
    EpixMarketplaceItem {
        id: item.id.clone(),
        slug: item.slug.clone(),
        title: item.title.clone(),
        subtitle: item.subtitle.clone(),
        description: item.description.clone(),
        publisher: item.publisher.clone(),
        category: item.category.clone(),
        content_type: item.content_type.as_str().to_string(),
        title_id_hex: item.title_id_hex.clone(),
        media_id_hex: item.media_id_hex.clone(),
        version: item.version.clone(),
        file_size_bytes: item.file_size_bytes,
        compatibility_status: item.compatibility_status.clone(),
        owned: item.owned_by_active_profile,
        installed: item.installed_version.is_some(),
        has_real_thumb: item_has_real_stfs_thumbnail(item),
        cover_url_override: None,
        is_local_library_game: false,
    }
}

fn is_xbox360_system_title(title_id_hex: Option<&str>, title: &str) -> bool {
    if let Some(tid) = title_id_hex.map(str::trim) {
        let up = tid.to_ascii_uppercase();
        if matches!(
            up.as_str(),
            "584D07D1" | "584D07D2" | "FFFE07D1" | "FFFE07D2" | "FFFE07D3" | "FFFE07DF" | "00000000"
        ) {
            return true;
        }
    }
    let low = title.trim().to_ascii_lowercase();
    matches!(
        low.as_str(),
        "editor de avatar"
            | "avatar editor"
            | "xbox 360 dashboard"
            | "xbox dashboard"
            | "dashboard"
            | "dash"
            | "xbox guide"
    )
}

fn resolve_authorized_cover_in_cache(
    raw_path: &str,
    cache_dir: &std::path::Path,
) -> Option<std::path::PathBuf> {
    let raw = std::path::Path::new(raw_path);
    if let Ok(valid) = CoverCache::validate_authorized_cover_path(raw, cache_dir) {
        return Some(valid);
    }
    // When a database is relocated or copied alongside its `cache/covers/` directory,
    // allow matching strictly by leaf filename inside the authorized `cache_dir`.
    let fname = raw.file_name()?;
    let candidate = cache_dir.join(fname);
    CoverCache::validate_authorized_cover_path(&candidate, cache_dir).ok()
}

fn resolve_cover_cache_dir(db: &DatabaseManager) -> Option<std::path::PathBuf> {
    db.db_path
        .as_ref()
        .and_then(|p| p.parent())
        .map(|d| d.join("cache").join("covers"))
}

fn canonical_highlight_title_key(title: &str) -> String {
    let mut low = title.trim().to_ascii_lowercase();
    for suffix in [
        ": xbox 360 edition",
        " xbox 360 edition",
        ": xbox 360",
        " xbox 360",
    ] {
        if let Some(stripped) = low.strip_suffix(suffix) {
            low = stripped.trim().to_string();
        }
    }
    low.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect()
}

fn collect_featured_xbox360_games(
    db: &DatabaseManager,
    connected_repo: &XboxConnectedRepository,
    profile_id_opt: Option<&str>,
) -> Vec<FeaturedXbox360Game> {
    const MAX_XBOX360_EPIX_COVER_BYTES: u64 = 512 * 1024;
    let cache_dir_opt = resolve_cover_cache_dir(db).filter(|d| d.is_dir());

    let catalog_items = connected_repo
        .list_marketplace_items(profile_id_opt, None, None)
        .unwrap_or_default();
    let real_pkg_items: Vec<&MarketplaceItemRecord> = catalog_items
        .iter()
        .filter(|i| i.is_available && i.install_target_kind != "metadata_only")
        .collect();

    // Load known Title IDs from profile titles to enrich local Xbox 360 library games
    // and link matching Marketplace items directly. Never promote tiny 64x64 GPD title
    // icons from `xbox_live_profile_titles` into big 352x264 Dashboard highlights.
    let mut profile_title_ids: Vec<(String, String)> = Vec::new();
    struct LibraryGameRow {
        title: String,
        cover_path: String,
        publisher: String,
        description: String,
        genre: String,
    }
    let mut raw_library_candidates: Vec<LibraryGameRow> = Vec::new();
    let _ = db.with_connection(|conn| {
        if let Ok(mut stmt) = conn.prepare(
            "SELECT g.title, g.cover_path, COALESCE(g.publisher, ''), COALESCE(g.description, ''), COALESCE(g.genre, '')
             FROM games g
             JOIN consoles c ON c.id = g.console_id
             WHERE c.slug = 'xbox360'
               AND g.cover_path IS NOT NULL
               AND TRIM(g.cover_path) <> ''
             ORDER BY COALESCE(
                 (SELECT MAX(s.started_at) FROM game_sessions s WHERE s.game_id = g.id),
                 g.updated_at
             ) DESC, g.title ASC
             LIMIT 16",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok(LibraryGameRow {
                    title: r.get::<_, String>(0)?,
                    cover_path: r.get::<_, String>(1)?,
                    publisher: r.get::<_, String>(2)?,
                    description: r.get::<_, String>(3)?,
                    genre: r.get::<_, String>(4)?,
                })
            }) {
                for row in rows.flatten() {
                    raw_library_candidates.push(row);
                }
            }
        }
        if let Some(pid) = profile_id_opt {
            if let Ok(mut stmt) = conn.prepare(
                "SELECT title_name, title_id_hex
                 FROM xbox_live_profile_titles
                 WHERE profile_id = ?1
                 ORDER BY COALESCE(last_played_at, '') DESC, title_name ASC
                 LIMIT 24",
            ) {
                if let Ok(rows) = stmt.query_map(rusqlite::params![pid], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
                }) {
                    for (tname, tid) in rows.flatten() {
                        if let Some(tid_s) = tid {
                            if !is_xbox360_system_title(Some(&tid_s), &tname) {
                                profile_title_ids
                                    .push((canonical_highlight_title_key(&tname), tid_s));
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    });

    // Resolve covers and prioritize high-res JPEG/PNG artwork (larger file size) over
    // tiny 64x64 GPD icons so crisp real box art takes the large 352x264 highlight slot.
    let mut resolved_library: Vec<(LibraryGameRow, std::path::PathBuf, String, u64)> = Vec::new();
    if let Some(ref cache_dir) = cache_dir_opt {
        for row in raw_library_candidates {
            let clean_title = row.title.trim();
            if clean_title.is_empty() || is_xbox360_system_title(None, clean_title) {
                continue;
            }
            let Some(valid_path) = resolve_authorized_cover_in_cache(&row.cover_path, cache_dir)
            else {
                continue;
            };
            let Ok(meta) = std::fs::metadata(&valid_path) else {
                continue;
            };
            if meta.len() == 0 || meta.len() > MAX_XBOX360_EPIX_COVER_BYTES {
                continue;
            }
            let ext = valid_path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_ascii_lowercase())
                .unwrap_or_default();
            if ext != "png" && ext != "jpg" {
                continue;
            }
            let Ok(bytes) = std::fs::read(&valid_path) else {
                continue;
            };
            if !super::xbox_package_inspector::is_valid_decodable_image(&bytes) {
                continue;
            }
            resolved_library.push((row, valid_path, ext, meta.len()));
        }
    }
    resolved_library.sort_by_key(|a| std::cmp::Reverse(a.3));

    let mut out: Vec<FeaturedXbox360Game> = Vec::new();
    let mut seen_keys = std::collections::HashSet::new();

    // 1. Real user-owned Xbox 360 games from the library (`games` table) with authorized covers.
    for (row, valid_path, ext, _cover_bytes) in resolved_library {
        if out.len() >= 4 {
            break;
        }
        let clean_title = row.title.trim();
        let canon_key = canonical_highlight_title_key(clean_title);
        if canon_key.is_empty() || !seen_keys.insert(canon_key.clone()) {
            continue;
        }
        let title_id_hex = profile_title_ids
            .iter()
            .find(|(k, _)| k == &canon_key || k.contains(&canon_key) || canon_key.contains(k.as_str()))
            .map(|(_, tid)| tid.clone());
        let matching_mkt = real_pkg_items.iter().find(|it| {
            canonical_highlight_title_key(&it.title) == canon_key
                || (title_id_hex.is_some()
                    && it.title_id_hex.as_deref().map(str::to_ascii_uppercase)
                        == title_id_hex.as_deref().map(str::to_ascii_uppercase)
                    && it.content_type == MarketplaceContentType::Game)
        });
        let idx = out.len();
        let (detail_epix_path, marketplace_item_id, publisher, subtitle, description, fsize) =
            if let Some(m) = matching_mkt {
                (
                    format!("epix/marketplace/item/{}.xml", m.id),
                    Some(m.id.clone()),
                    m.publisher.clone(),
                    m.subtitle.clone(),
                    m.description.clone(),
                    m.file_size_bytes,
                )
            } else {
                let pub_name = if row.publisher.trim().is_empty() {
                    "Xbox 360".to_string()
                } else {
                    row.publisher.trim().to_string()
                };
                let sub_label = if row.genre.trim().is_empty() {
                    "Jogo Xbox 360 • Biblioteca Local".to_string()
                } else {
                    format!("{} • Biblioteca Local", row.genre.trim())
                };
                let desc = if row.description.trim().is_empty() {
                    format!("{clean_title} — Biblioteca Xbox 360.")
                } else {
                    row.description.trim().to_string()
                };
                (
                    format!("epix/marketplace/game/{idx}.xml"),
                    None,
                    pub_name,
                    sub_label,
                    desc,
                    0,
                )
            };
        out.push(FeaturedXbox360Game {
            title: clean_title.to_string(),
            title_id_hex,
            cover_ext: ext,
            cover_path: valid_path,
            cover_url_path: String::new(),
            detail_epix_path,
            marketplace_item_id,
            publisher,
            subtitle,
            description,
            content_type: "game".to_string(),
            file_size_bytes: fsize,
        });
    }

    // 2. Fill remaining highlight slots (up to 4) ONLY with real installable Marketplace
    // packages that carry a real embedded STFS thumbnail PNG — never fabricated entries!
    for item in &real_pkg_items {
        if out.len() >= 4 {
            break;
        }
        let clean_title = item.title.trim();
        if clean_title.is_empty()
            || is_xbox360_system_title(item.title_id_hex.as_deref(), clean_title)
            || !item_has_real_stfs_thumbnail(item)
        {
            continue;
        }
        let canon_key = canonical_highlight_title_key(clean_title);
        if canon_key.is_empty() || !seen_keys.insert(canon_key) {
            continue;
        }
        out.push(FeaturedXbox360Game {
            title: clean_title.to_string(),
            title_id_hex: item.title_id_hex.clone(),
            cover_ext: "png".to_string(),
            cover_path: std::path::PathBuf::new(),
            cover_url_path: format!("marketplace/thumb/{}.png", item.id),
            detail_epix_path: format!("epix/marketplace/item/{}.xml", item.id),
            marketplace_item_id: Some(item.id.clone()),
            publisher: item.publisher.clone(),
            subtitle: item.subtitle.clone(),
            description: item.description.clone(),
            content_type: item.content_type.as_str().to_string(),
            file_size_bytes: item.file_size_bytes,
        });
    }

    out
}

#[allow(clippy::too_many_arguments)]
fn build_dashboard_snapshot(
    db: &DatabaseManager,
    live_repo: &XboxLiveRepository,
    connected_repo: &XboxConnectedRepository,
    lan_repo: &XboxLanRepository,
    phase7_repo: &XboxPhase7Repository,
    server: &ServerInner,
    console_auth_verified: bool,
    xuid_opt: Option<&str>,
) -> UniversalLiveDashboardSnapshot {
    let profile = resolve_console_profile(live_repo, xuid_opt);
    let lan_identity = lan_repo.get_or_init_identity().ok();
    let lan_peers = lan_repo.list_peers().unwrap_or_default();
    let lan_peers_paired = lan_peers
        .iter()
        .filter(|p| p.trust_status == LanTrustStatus::Paired)
        .count();
    let lan_peers_online = lan_peers.iter().filter(|p| p.is_online).count();
    let open_sessions = live_repo
        .list_sessions()
        .unwrap_or_default()
        .into_iter()
        .filter(|s| s.status.as_str() != "closed")
        .count()
        + lan_repo
            .list_lan_sessions()
            .unwrap_or_default()
            .into_iter()
            .filter(|s| s.status != "closed")
            .count();

    let (
        gamertag,
        xuid,
        online_xuid,
        gamerscore,
        is_gold,
        presence_state,
        friends_online,
        friends_total,
        pending_requests,
        unread_messages,
        achievements_unlocked,
        recent_titles_count,
        online_friend_names,
        profile_id_opt,
    ) = if let Some(p) = profile {
        let friends = live_repo.list_friends(&p.id).unwrap_or_default();
        let online_names: Vec<String> = friends
            .iter()
            .filter(|f| f.presence_state.as_str() != "offline")
            .map(|f| f.friend_gamertag.clone())
            .collect();
        let reqs = connected_repo
            .list_friend_requests(&p.id)
            .unwrap_or_default()
            .into_iter()
            .filter(|r| r.status == "pending" && r.recipient_profile_id == p.id)
            .count()
            + lan_repo
                .list_remote_friend_requests(&p.id)
                .unwrap_or_default()
                .into_iter()
                .filter(|r| r.status == "pending" && r.direction == "incoming")
                .count();
        let unread = live_repo
            .list_messages(&p.id)
            .unwrap_or_default()
            .into_iter()
            .filter(|m| !m.is_read && m.recipient_profile_id == p.id)
            .count()
            + lan_repo
                .list_remote_messages(&p.id)
                .unwrap_or_default()
                .into_iter()
                .filter(|m| !m.is_read && m.direction == "incoming")
                .count();
        let recent_titles = live_repo
            .list_profile_titles(&p.id)
            .map(|v| v.len())
            .unwrap_or(0);
        let online_x = derive_independent_online_xuid(&p.xuid);
        let is_g = p.subscription_state.enables_social_features();
        (
            p.gamertag,
            p.xuid,
            online_x,
            p.gamerscore,
            is_g,
            p.presence_state.as_str().to_string(),
            online_names.len(),
            friends.len(),
            reqs,
            unread,
            p.achievements_unlocked_count,
            recent_titles,
            online_names,
            Some(p.id),
        )
    } else {
        (
            "Universal Live".to_string(),
            String::new(),
            String::new(),
            0,
            false,
            "online".to_string(),
            0,
            0,
            0,
            0,
            0,
            0,
            Vec::new(),
            None,
        )
    };

    let catalog = connected_repo
        .list_marketplace_items(profile_id_opt.as_deref(), None, None)
        .unwrap_or_default();
    let featured_catalog_titles: Vec<String> =
        catalog.iter().take(4).map(|it| it.title.clone()).collect();
    let avatar_manifest_synced = profile_id_opt
        .as_deref()
        .and_then(|pid| phase7_repo.get_avatar_manifest(pid).ok().flatten())
        .is_some();
    let party_member_count = if !xuid.is_empty() {
        phase7_repo
            .get_active_party_for_xuid(&xuid)
            .ok()
            .flatten()
            .map(|p| p.members.len())
            .unwrap_or(0)
    } else {
        0
    };
    let active_beacons_count = phase7_repo
        .list_beacons_and_activity(30)
        .unwrap_or_default()
        .into_iter()
        .filter(|b| b.kind == "beacon" && b.is_active)
        .count();

    let featured_games =
        collect_featured_xbox360_games(db, connected_repo, profile_id_opt.as_deref());

    UniversalLiveDashboardSnapshot {
        hub_port: server.addr.port(),
        gamertag,
        xuid,
        online_xuid,
        gamerscore,
        is_gold,
        auth_verified: console_auth_verified,
        presence_state,
        friends_online,
        friends_total,
        pending_requests,
        unread_messages,
        open_sessions,
        lan_peers_paired,
        lan_peers_online,
        lan_pairing_code: if console_auth_verified {
            lan_identity
                .as_ref()
                .map(|i| i.pairing_code.clone())
                .unwrap_or_else(|| "------".to_string())
        } else {
            "------".to_string()
        },
        lan_system_link_port: lan_identity
            .as_ref()
            .map(|i| i.system_link_port)
            .unwrap_or(3074),
        marketplace_items_count: catalog.len(),
        achievements_unlocked,
        recent_titles_count,
        external_blocked_count: server.external_blocked_count.load(Ordering::Relaxed),
        redirected_count: server.redirected_requests_count.load(Ordering::Relaxed),
        avatar_manifest_synced,
        party_member_count,
        active_beacons_count,
        featured_catalog_titles,
        online_friend_names,
        featured_games,
    }
}

fn dispatch_request(
    req: &ParsedRequest,
    db: &DatabaseManager,
    server: &ServerInner,
    console_downloader: Option<&ConsoleMarketplaceDownloadFn>,
    lan_bridge: Option<&dyn XboxLanBridge>,
    marketplace_bridge: Option<&dyn XboxMarketplaceBridge>,
) -> HttpResponse {
    // Anti-CSRF / DNS-rebinding guard: reject cross-origin browser requests to the loopback API.
    if req.header("origin").is_some() {
        return HttpResponse::error(
            403,
            "Forbidden",
            "requisições cross-origin de navegador não são permitidas na API local",
        );
    }

    let port = server.addr.port();
    let live_repo = XboxLiveRepository::new(db.clone());
    let connected_repo = XboxConnectedRepository::new(db.clone());
    let lan_repo = XboxLanRepository::new(db.clone());

    let requires_bearer = requires_console_bearer_auth(req.method.as_str(), req.path.as_str());
    let authed_profile_id = if req.path == "/api/v1/auth/verify" {
        None
    } else if requires_bearer
        || req.header("authorization").is_some()
        || req.path.starts_with("/api/v1/console/")
        || req.path.starts_with("/api/v1/universal-live/")
    {
        match verify_console_auth(req, &connected_repo) {
            Ok(Some(pid)) => Some(pid),
            Ok(None) if requires_bearer => {
                return HttpResponse::error(
                    401,
                    "Unauthorized",
                    "Header 'Authorization: Bearer <token>' obrigatório",
                );
            }
            Ok(None) => None,
            Err(resp) => return resp,
        }
    } else {
        None
    };
    let console_auth_verified = authed_profile_id.is_some();

    match (req.method.as_str(), req.path.as_str()) {
        // =====================================================================
        // In-Console Xbox 360 Bridge Endpoints (Xenia `uch_live_bridge` -> Hub)
        // Strictly local 127.0.0.1 — ZERO Microsoft Xbox Live connections!
        // =====================================================================
        ("GET", "/api/v1/console/status") => {
            let xuid_q = req.query_param("xuid");
            let state = build_connection_state(
                &live_repo,
                &connected_repo,
                &lan_repo,
                lan_bridge,
                server,
                console_auth_verified,
                xuid_q.as_deref(),
            );
            let lan_ip = lan_repo
                .get_or_init_identity()
                .map(|i| i.local_lan_ip)
                .unwrap_or_else(|_| "127.0.0.1".to_string());
            let relay_stats = server.relay_stats();
            let net_cfg = load_universal_live_network_config(db);
            let cfg_pub_relay = Some(net_cfg.public_relay_endpoint.trim())
                .filter(|s| !s.is_empty());
            let relay_endpoint = server
                .resolve_relay_endpoint(cfg_pub_relay, None, Some(&lan_ip), true)
                .unwrap_or_default();
            let mp_repo = XboxMultiplayerRepository::new(db.clone());
            let active_xsessions_count = mp_repo.count_active_xsessions().unwrap_or(0);
            HttpResponse::ok_json(&serde_json::json!({
                "ok": true,
                "service": "universal-xbox-live",
                "port": port,
                "connectionState": state,
                "activeXSessionsCount": active_xsessions_count,
                "udpRelay": {
                    "running": relay_stats.running,
                    "port": relay_stats.port,
                    "endpoint": relay_endpoint,
                    "rooms": relay_stats.rooms,
                    "peers": relay_stats.peers,
                    "packetsRelayed": relay_stats.packets_relayed,
                    "bytesRelayed": relay_stats.bytes_relayed,
                    "registrations": relay_stats.registrations,
                },
                "officialMicrosoftLive": false,
            }))
        }

        ("GET", "/api/v1/console/connection-state") => {
            let xuid_q = req.query_param("xuid");
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let state = build_connection_state(
                &live_repo,
                &connected_repo,
                &lan_repo,
                lan_bridge,
                server,
                console_auth_verified,
                Some(&profile.xuid),
            );
            let mut val = serde_json::to_value(&state).unwrap_or_default();
            let titles_cnt = live_repo
                .list_profile_titles(&profile.id)
                .map(|v| v.len())
                .unwrap_or(0);
            if let Some(obj) = val.as_object_mut() {
                obj.insert(
                    "gamerscore".to_string(),
                    serde_json::json!(profile.gamerscore),
                );
                obj.insert(
                    "titlesPlayedCount".to_string(),
                    serde_json::json!(titles_cnt),
                );
                obj.insert(
                    "achievementsUnlockedCount".to_string(),
                    serde_json::json!(profile.achievements_unlocked_count),
                );
            }
            HttpResponse::ok_json(&val)
        }

        ("GET", "/api/v1/console/bootstrap") => {
            let xuid_q = req.query_param("xuid");
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let connection_state = build_connection_state(
                &live_repo,
                &connected_repo,
                &lan_repo,
                lan_bridge,
                server,
                console_auth_verified,
                Some(&profile.xuid),
            );
            let friends = live_repo.list_friends(&profile.id).unwrap_or_default();
            let friends_online = friends
                .iter()
                .filter(|f| f.presence_state.as_str() != "offline")
                .count();
            let friend_requests = connected_repo
                .list_friend_requests(&profile.id)
                .unwrap_or_default();
            let remote_requests = lan_repo
                .list_remote_friend_requests(&profile.id)
                .unwrap_or_default();
            let pending_incoming_requests = friend_requests
                .iter()
                .filter(|r| r.status == "pending" && r.recipient_profile_id == profile.id)
                .count()
                + remote_requests
                    .iter()
                    .filter(|r| r.status == "pending" && r.direction == "incoming")
                    .count();
            let messages = live_repo.list_messages(&profile.id).unwrap_or_default();
            let remote_messages = lan_repo
                .list_remote_messages(&profile.id)
                .unwrap_or_default();
            let unread_messages = messages
                .iter()
                .filter(|m| !m.is_read && m.recipient_profile_id == profile.id)
                .count()
                + remote_messages
                    .iter()
                    .filter(|m| !m.is_read && m.direction == "incoming")
                    .count();
            let open_sessions = live_repo
                .list_sessions()
                .unwrap_or_default()
                .into_iter()
                .filter(|s| s.status.as_str() != "closed")
                .count()
                + lan_repo
                    .list_lan_sessions()
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|s| s.status != "closed")
                    .count();
            let lan_peers = lan_repo.list_peers().unwrap_or_default();
            let lan_peers_online = lan_peers.iter().filter(|p| p.is_online).count();
            let lan_peers_paired = lan_peers
                .iter()
                .filter(|p| p.trust_status == LanTrustStatus::Paired)
                .count();
            let pending_invites = lan_repo
                .list_session_invites(&profile.id)
                .unwrap_or_default()
                .into_iter()
                .filter(|i| i.direction == "incoming" && i.status == "pending")
                .count();
            let lan_identity = lan_repo.get_or_init_identity().ok();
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
            let (real_name, location) = extract_profile_extended_fields(&profile.settings_json);
            let tier_label = if is_gold { "Gold" } else { "Local" };
            let welcome_toast = format!(
                "{} ({}) - {} amigos online",
                profile.gamertag, tier_label, friends_online
            );

            HttpResponse::ok_json(&serde_json::json!({
                "service": "universal-xbox-live",
                "hubVersion": env!("CARGO_PKG_VERSION"),
                "officialMicrosoftLive": false,
                "authVerified": console_auth_verified,
                "port": port,
                "connectionState": connection_state,
                "profile": {
                    "id": profile.id,
                    "xuid": profile.xuid,
                    "onlineXuid": derive_independent_online_xuid(&profile.xuid),
                    "gamertag": profile.gamertag,
                    "gamerscore": profile.gamerscore,
                    "nativeGamerscore": profile.native_gamerscore,
                    "hubManualGamerscore": profile.hub_manual_gamerscore,
                    "reputationStars": profile.reputation_stars,
                    "motto": profile.motto,
                    "bio": profile.bio,
                    "realName": real_name,
                    "location": location,
                    "gamerZone": profile.gamer_zone,
                    "gamerZoneCode": gamer_zone_to_xbox_code(profile.gamer_zone),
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
                "pendingInvitesCount": pending_invites,
                "lanPeersOnlineCount": lan_peers_online,
                "lanPeersPairedCount": lan_peers_paired,
                "lanPairingCode": if console_auth_verified {
                    lan_identity.as_ref().map(|i| i.pairing_code.clone()).unwrap_or_default()
                } else {
                    String::new()
                },
                "lanInstallationId": lan_identity.as_ref().map(|i| i.installation_id.clone()).unwrap_or_default(),
                "lanSystemLinkPort": lan_identity.as_ref().map(|i| i.system_link_port).unwrap_or(3074),
                "marketplaceItemsCount": catalog_count,
                "welcomeToast": welcome_toast,
            }))
        }

        ("GET", "/api/v1/console/profile") => {
            let xuid_q = req.query_param("xuid");
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let avatar = connected_repo
                .get_or_default_avatar(&profile.id, profile.avatar_asset_pack_detected, None)
                .ok();
            let avatar_summary = avatar
                .as_ref()
                .map(format_avatar_summary)
                .unwrap_or_else(|| "padrao".to_string());
            let titles = live_repo
                .list_profile_titles(&profile.id)
                .unwrap_or_default();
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
            let (real_name, location) = extract_profile_extended_fields(&profile.settings_json);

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
                    "realName": real_name,
                    "location": location,
                    "gamerZone": profile.gamer_zone,
                    "gamerZoneCode": gamer_zone_to_xbox_code(profile.gamer_zone),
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

        ("POST", "/api/v1/console/profile/settings") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido no corpo");
            };
            let xuid_opt = payload.get("xuid").and_then(serde_json::Value::as_str);
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_opt,
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let old_gamertag = profile.gamertag.clone();
            let next_gamertag = match payload.get("gamertag") {
                None | Some(serde_json::Value::Null) => profile.gamertag.clone(),
                Some(serde_json::Value::String(raw_gt)) => {
                    match validate_xbox_gamertag_strict(raw_gt) {
                        Ok(valid) => valid,
                        Err(err) => {
                            return HttpResponse::error(400, "Bad Request", &err.to_string());
                        }
                    }
                }
                Some(_) => {
                    return HttpResponse::error(
                        400,
                        "Bad Request",
                        "Campo 'gamertag' deve ser uma string válida (1 a 15 caracteres ASCII).",
                    );
                }
            };
            let next_motto = payload
                .get("motto")
                .and_then(serde_json::Value::as_str)
                .map(|s| clamp_trimmed_chars(s, 21))
                .unwrap_or_else(|| profile.motto.clone());
            let next_bio = payload
                .get("bio")
                .and_then(serde_json::Value::as_str)
                .map(|s| clamp_trimmed_chars(s, 499))
                .unwrap_or_else(|| profile.bio.clone());
            let next_zone = match parse_gamer_zone_from_console(
                payload.get("gamerZone").and_then(serde_json::Value::as_str),
                payload
                    .get("gamerZoneCode")
                    .and_then(serde_json::Value::as_i64),
                profile.gamer_zone,
            ) {
                Ok(z) => z,
                Err(err) => return HttpResponse::error(400, "Bad Request", &err.to_string()),
            };
            let real_name_opt = payload.get("realName").and_then(serde_json::Value::as_str);
            let location_opt = payload.get("location").and_then(serde_json::Value::as_str);
            let next_settings_json =
                merge_profile_extended_fields(&profile.settings_json, real_name_opt, location_opt);
            match live_repo.update_profile_identity(
                &profile.id,
                &next_gamertag,
                &next_motto,
                &next_bio,
                next_zone,
                None,
                Some(&next_settings_json),
            ) {
                Ok(updated) => {
                    let gamertag_changed = updated.gamertag != old_gamertag;
                    if gamertag_changed {
                        if let Some(lan) = lan_bridge {
                            lan.broadcast_presence_to_paired_peers(
                                &updated.xuid,
                                &updated.gamertag,
                                updated.gamerscore,
                                updated.presence_state.as_str(),
                                None,
                                &updated.presence_activity_text,
                            );
                            let phase7_repo_gt = XboxPhase7Repository::new(db.clone());
                            if let Ok(Some(active_party)) =
                                phase7_repo_gt.get_active_party_for_xuid(&updated.xuid)
                            {
                                lan.broadcast_party_update_to_paired_peers(&active_party);
                            }
                        }
                    }
                    let (real_name, location) =
                        extract_profile_extended_fields(&updated.settings_json);
                    HttpResponse::ok_json(&serde_json::json!({
                        "officialMicrosoftLive": false,
                        "updated": true,
                        "gamertagChanged": gamertag_changed,
                        "profile": {
                            "id": updated.id,
                            "xuid": updated.xuid,
                            "onlineXuid": derive_independent_online_xuid(&updated.xuid),
                            "gamertag": updated.gamertag,
                            "motto": updated.motto,
                            "bio": updated.bio,
                            "realName": real_name,
                            "location": location,
                            "gamerZone": updated.gamer_zone,
                            "gamerZoneCode": gamer_zone_to_xbox_code(updated.gamer_zone),
                            "gamerscore": updated.gamerscore,
                            "reputationStars": updated.reputation_stars,
                        }
                    }))
                }
                Err(DomainError::Validation(msg)) => {
                    HttpResponse::error(400, "Bad Request", &msg)
                }
                Err(DomainError::Conflict(msg)) => HttpResponse::error(409, "Conflict", &msg),
                Err(err) => HttpResponse::internal_error("profile_settings_update", err),
            }
        }

        ("GET", "/api/v1/console/friends") => {
            let xuid_q = req.query_param("xuid");
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let friends = live_repo.list_friends(&profile.id).unwrap_or_default();
            let requests = connected_repo
                .list_friend_requests(&profile.id)
                .unwrap_or_default();
            let remote_requests = lan_repo
                .list_remote_friend_requests(&profile.id)
                .unwrap_or_default();
            let all_profiles = live_repo.list_profiles().unwrap_or_default();
            let phase7_repo_friends = XboxPhase7Repository::new(db.clone());
            let avatar_manifest_map = phase7_repo_friends
                .list_avatar_manifest_b64_map()
                .unwrap_or_default();
            let paired_peers: Vec<_> = lan_repo
                .list_peers()
                .unwrap_or_default()
                .into_iter()
                .filter(|p| p.trust_status == LanTrustStatus::Paired)
                .collect();
            let mp_repo_friends = XboxMultiplayerRepository::new(db.clone());
            let friend_xuid_list: Vec<String> =
                friends.iter().map(|f| f.friend_xuid.clone()).collect();
            let active_sessions_by_xuid = mp_repo_friends
                .find_active_sessions_for_xuids(&friend_xuid_list)
                .unwrap_or_default();
            let friends_json: Vec<serde_json::Value> = friends
                .iter()
                .map(|f| {
                    let peer_inst_id = f.notes.strip_prefix("lan_peer:").map(str::to_string);
                    let av_summary = f
                        .friend_profile_id
                        .as_deref()
                        .and_then(|pid| connected_repo.get_or_default_avatar(pid, false, None).ok())
                        .map(|av| format_avatar_summary(&av))
                        .unwrap_or_else(|| {
                            if peer_inst_id.is_some() {
                                "Jogador LAN".to_string()
                            } else {
                                "Avatar local".to_string()
                            }
                        });
                    let linked_profile = f
                        .friend_profile_id
                        .as_deref()
                        .and_then(|pid| all_profiles.iter().find(|p| p.id == pid));
                    let (friend_real_name, friend_location) = linked_profile
                        .map(|lp| extract_profile_extended_fields(&lp.settings_json))
                        .unwrap_or_default();
                    let avatar_manifest_b64 = avatar_manifest_map
                        .get(&f.friend_xuid.to_ascii_uppercase())
                        .cloned();
                    let active_session = active_sessions_by_xuid
                        .get(&f.friend_xuid.to_ascii_uppercase())
                        .map(XSessionRecord::to_summary_dto);
                    serde_json::json!({
                        "id": f.id,
                        "friendProfileId": f.friend_profile_id,
                        "xuid": f.friend_xuid,
                        "gamertag": f.friend_gamertag,
                        "gamerscore": f.gamerscore,
                        "reputationStars": linked_profile.map(|lp| lp.reputation_stars).unwrap_or(5),
                        "gamerZone": linked_profile.map(|lp| lp.gamer_zone.as_str()).unwrap_or("recreation"),
                        "motto": linked_profile.map(|lp| lp.motto.as_str()).unwrap_or(""),
                        "bio": linked_profile.map(|lp| lp.bio.as_str()).unwrap_or(""),
                        "realName": friend_real_name,
                        "location": friend_location,
                        "presenceState": f.presence_state,
                        "currentActivity": f.current_activity,
                        "avatarSummary": av_summary,
                        "hasAvatarManifest": avatar_manifest_b64.is_some(),
                        "avatarManifestB64": avatar_manifest_b64,
                        "isFavorite": f.is_favorite,
                        "recentGames": f.recent_games,
                        "isRemoteLan": peer_inst_id.is_some(),
                        "peerInstallationId": peer_inst_id,
                        "activeSession": active_session,
                    })
                })
                .collect();
            let mut incoming_requests: Vec<serde_json::Value> = requests
                .iter()
                .filter(|r| r.status == "pending" && r.recipient_profile_id == profile.id)
                .map(|r| serde_json::to_value(r).unwrap_or_default())
                .collect();
            for rr in remote_requests
                .iter()
                .filter(|r| r.status == "pending" && r.direction == "incoming")
            {
                incoming_requests.push(serde_json::json!({
                    "id": rr.id,
                    "senderGamertag": rr.remote_gamertag,
                    "senderXuid": rr.remote_xuid,
                    "recipientGamertag": profile.gamertag,
                    "message": rr.message,
                    "status": rr.status,
                    "isRemoteLan": true,
                    "peerInstallationId": rr.peer_installation_id,
                    "peerDisplayName": rr.peer_display_name,
                    "createdAt": rr.created_at,
                }));
            }
            let mut outgoing_requests: Vec<serde_json::Value> = requests
                .iter()
                .filter(|r| r.status == "pending" && r.sender_profile_id == profile.id)
                .map(|r| serde_json::to_value(r).unwrap_or_default())
                .collect();
            for rr in remote_requests
                .iter()
                .filter(|r| r.status == "pending" && r.direction == "outgoing")
            {
                outgoing_requests.push(serde_json::json!({
                    "id": rr.id,
                    "senderGamertag": profile.gamertag,
                    "recipientGamertag": rr.remote_gamertag,
                    "recipientXuid": rr.remote_xuid,
                    "message": rr.message,
                    "status": rr.status,
                    "isRemoteLan": true,
                    "peerInstallationId": rr.peer_installation_id,
                    "peerDisplayName": rr.peer_display_name,
                    "createdAt": rr.created_at,
                }));
            }
            let friend_xuids: std::collections::HashSet<String> = friends
                .iter()
                .map(|f| f.friend_xuid.to_ascii_uppercase())
                .collect();
            let mut discoverable_profiles: Vec<serde_json::Value> = all_profiles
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
                        "isRemoteLan": false,
                    })
                })
                .collect();
            for peer in &paired_peers {
                if !peer.active_profile_xuid.is_empty()
                    && !friend_xuids.contains(&peer.active_profile_xuid.to_ascii_uppercase())
                {
                    discoverable_profiles.push(serde_json::json!({
                        "id": peer.installation_id,
                        "peerInstallationId": peer.installation_id,
                        "peerDisplayName": peer.display_name,
                        "xuid": peer.active_profile_xuid,
                        "gamertag": peer.active_gamertag,
                        "gamerscore": peer.active_gamerscore,
                        "presenceState": if peer.is_online { peer.presence_state.as_str() } else { "offline" },
                        "isRemoteLan": true,
                    }));
                }
            }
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
                "remoteRequests": remote_requests,
                "discoverableProfiles": discoverable_profiles,
            }))
        }

        ("POST", "/api/v1/console/friends/request") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(
                    400,
                    "Bad Request",
                    "JSON inválido para pedido de amizade",
                );
            };
            let sender_xuid = payload
                .get("xuid")
                .or_else(|| payload.get("senderXuid"))
                .and_then(|v| v.as_str());
            let sender = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                sender_xuid,
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let explicit_peer_id = payload
                .get("peerInstallationId")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let target_raw = payload
                .get("targetGamertag")
                .or_else(|| payload.get("targetXuid"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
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
            if let Some(peer_id) = explicit_peer_id {
                let Some(lan) = lan_bridge else {
                    return HttpResponse::error(
                        503,
                        "Service Unavailable",
                        "rede LAN indisponivel",
                    );
                };
                return match lan.send_friend_request_to_peer(Some(&sender.id), peer_id, message) {
                    Ok(req_rec) => HttpResponse::json(
                        201,
                        "Created",
                        &serde_json::json!({
                            "ok": true,
                            "isRemoteLan": true,
                            "request": req_rec,
                            "toast": format!("Solicitacao LAN enviada para {}", req_rec.remote_gamertag),
                        }),
                    ),
                    Err(err) => HttpResponse::error(400, "Bad Request", &err.to_string()),
                };
            }
            let Some(target_key) = target_raw else {
                return HttpResponse::error(
                    400,
                    "Bad Request",
                    "informe targetGamertag, targetXuid ou peerInstallationId",
                );
            };
            let profiles = live_repo.list_profiles().unwrap_or_default();
            if let Some(target) = profiles.iter().find(|p| {
                p.gamertag.eq_ignore_ascii_case(target_key)
                    || p.xuid.eq_ignore_ascii_case(target_key)
                    || p.id == target_key
            }) {
                return match connected_repo.send_friend_request(&sender.id, &target.id, message) {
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
                };
            }
            if let (Some(lan), Ok(Some(remote_peer))) = (
                lan_bridge,
                lan_repo.find_paired_peer_by_gamertag_or_xuid(target_key),
            ) {
                return match lan.send_friend_request_to_peer(
                    Some(&sender.id),
                    &remote_peer.peer.installation_id,
                    message,
                ) {
                    Ok(req_rec) => HttpResponse::json(
                        201,
                        "Created",
                        &serde_json::json!({
                            "ok": true,
                            "isRemoteLan": true,
                            "request": req_rec,
                            "toast": format!("Solicitacao LAN enviada para {}", req_rec.remote_gamertag),
                        }),
                    ),
                    Err(err) => HttpResponse::error(400, "Bad Request", &err.to_string()),
                };
            }
            HttpResponse::error(
                404,
                "Not Found",
                &format!("perfil '{target_key}' não encontrado no Universal Console Hub ou peers LAN pareados"),
            )
        }

        ("POST", "/api/v1/console/friends/respond") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(
                    400,
                    "Bad Request",
                    "JSON inválido para resposta de amizade",
                );
            };
            let actor_xuid = payload.get("xuid").and_then(|v| v.as_str());
            let actor = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                actor_xuid,
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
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
            if let (Some(lan), Ok(Some(rreq))) =
                (lan_bridge, lan_repo.get_remote_friend_request(request_id))
            {
                if rreq.local_profile_id != actor.id {
                    return HttpResponse::error(
                        403,
                        "Forbidden",
                        "solicitação de amizade LAN não pertence ao perfil autenticado",
                    );
                }
                return match lan.respond_remote_friend_request(request_id, action) {
                    Ok(updated) => {
                        let toast = match updated.status.as_str() {
                            "accepted" => {
                                format!("Amigo LAN adicionado: {}", updated.remote_gamertag)
                            }
                            "declined" => {
                                format!("Solicitacao LAN recusada: {}", updated.remote_gamertag)
                            }
                            _ => format!("Solicitacao LAN cancelada ({})", updated.remote_gamertag),
                        };
                        HttpResponse::ok_json(&serde_json::json!({
                            "ok": true,
                            "isRemoteLan": true,
                            "request": updated,
                            "toast": toast,
                        }))
                    }
                    Err(err) => HttpResponse::error(400, "Bad Request", &err.to_string()),
                };
            }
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
                return HttpResponse::error(
                    400,
                    "Bad Request",
                    "JSON inválido para remoção de amigo",
                );
            };
            let owner_xuid = payload.get("xuid").and_then(|v| v.as_str());
            let owner = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                owner_xuid,
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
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
            if let Some(peer_id) = target_friend.notes.strip_prefix("lan_peer:") {
                if let Some(lan) = lan_bridge {
                    let _ = lan.remove_remote_friend(
                        &owner.id,
                        &target_friend.friend_xuid,
                        Some(peer_id),
                    );
                } else {
                    let _ = live_repo.remove_friend(&owner.id, &target_friend.id);
                }
                return HttpResponse::ok_json(&serde_json::json!({
                    "ok": true,
                    "isRemoteLan": true,
                    "removedFriendId": target_friend.id,
                    "removedGamertag": target_friend.friend_gamertag,
                    "toast": format!("Amigo LAN removido: {}", target_friend.friend_gamertag),
                }));
            }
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
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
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
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let messages = live_repo.list_messages(&profile.id).unwrap_or_default();
            let remote_messages = lan_repo
                .list_remote_messages(&profile.id)
                .unwrap_or_default();
            let mut unread = messages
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
                    obj.insert("isRemoteLan".to_string(), serde_json::json!(false));
                }
                if is_received {
                    inbox.push(val.clone());
                }
                if is_sent {
                    sent.push(val.clone());
                }
                enriched.push(val);
            }
            for rm in &remote_messages {
                let is_received = rm.direction == "incoming";
                let is_sent = rm.direction == "outgoing";
                let direction = if is_sent { "sent" } else { "received" };
                if is_received && !rm.is_read {
                    unread += 1;
                }
                let peer = if is_sent {
                    rm.recipient_gamertag.clone()
                } else {
                    rm.sender_gamertag.clone()
                };
                let entry = conv_map
                    .entry(peer)
                    .or_insert_with(|| (0usize, 0usize, rm.sent_at.clone()));
                entry.0 += 1;
                if is_received && !rm.is_read {
                    entry.1 += 1;
                }
                if rm.sent_at > entry.2 {
                    entry.2 = rm.sent_at.clone();
                }
                let val = serde_json::json!({
                    "id": rm.id,
                    "senderGamertag": rm.sender_gamertag,
                    "senderXuid": rm.sender_xuid,
                    "recipientGamertag": rm.recipient_gamertag,
                    "recipientXuid": rm.recipient_xuid,
                    "subject": rm.subject,
                    "body": rm.body,
                    "messageType": rm.message_type,
                    "isRead": rm.is_read,
                    "sentAt": rm.sent_at,
                    "direction": direction,
                    "isRemoteLan": true,
                    "peerInstallationId": rm.peer_installation_id,
                });
                if is_received {
                    inbox.push(val.clone());
                }
                if is_sent {
                    sent.push(val.clone());
                }
                enriched.push(val);
            }
            enriched.sort_by(|a, b| {
                let ta = a.get("sentAt").and_then(|v| v.as_str()).unwrap_or("");
                let tb = b.get("sentAt").and_then(|v| v.as_str()).unwrap_or("");
                tb.cmp(ta)
            });
            inbox.sort_by(|a, b| {
                let ta = a.get("sentAt").and_then(|v| v.as_str()).unwrap_or("");
                let tb = b.get("sentAt").and_then(|v| v.as_str()).unwrap_or("");
                tb.cmp(ta)
            });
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
                return HttpResponse::error(
                    400,
                    "Bad Request",
                    "JSON inválido para envio de mensagem",
                );
            };
            let sender_xuid = payload.get("senderXuid").and_then(|v| v.as_str());
            let sender = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                sender_xuid,
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let explicit_peer_id = payload
                .get("peerInstallationId")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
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
            let local_recipient = profiles
                .iter()
                .find(|p| p.gamertag.eq_ignore_ascii_case(recipient_gt));

            let remote_peer_id = if let Some(pid) = explicit_peer_id {
                Some(pid.to_string())
            } else if local_recipient.is_none() {
                lan_repo
                    .find_paired_peer_by_gamertag_or_xuid(recipient_gt)
                    .ok()
                    .flatten()
                    .map(|p| p.peer.installation_id)
            } else {
                None
            };

            if let (Some(lan), Some(peer_id)) = (lan_bridge, remote_peer_id) {
                return match lan.send_message_to_peer(
                    Some(&sender.id),
                    &peer_id,
                    subject,
                    body,
                    msg_type.as_str(),
                ) {
                    Ok(msg) => HttpResponse::json(
                        201,
                        "Created",
                        &serde_json::json!({
                            "ok": true,
                            "isRemoteLan": true,
                            "message": msg,
                            "toast": format!("Mensagem LAN enviada para {}", msg.recipient_gamertag),
                        }),
                    ),
                    Err(err) => HttpResponse::error(400, "Bad Request", &err.to_string()),
                };
            }

            let recipient_id = local_recipient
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
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q,
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let Some(message_id) = payload
                .get("messageId")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                return HttpResponse::error(400, "Bad Request", "messageId obrigatório");
            };
            let owns_remote_msg = lan_repo
                .list_remote_messages(&profile.id)
                .unwrap_or_default()
                .iter()
                .any(|m| m.id == message_id);
            if owns_remote_msg
                && lan_repo
                    .mark_remote_message_read(message_id)
                    .unwrap_or(false)
            {
                return HttpResponse::ok_json(&serde_json::json!({
                    "ok": true,
                    "isRemoteLan": true,
                    "messageId": message_id,
                }));
            }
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
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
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
            let unread_remote = lan_repo
                .list_remote_messages(&profile.id)
                .unwrap_or_default()
                .into_iter()
                .filter(|m| !m.is_read && m.direction == "incoming")
                .count();
            if unread_remote > 0 && lan_repo.mark_all_remote_messages_read(&profile.id).is_ok() {
                marked += unread_remote;
            }
            HttpResponse::ok_json(&serde_json::json!({
                "ok": true,
                "markedRead": marked,
            }))
        }

        ("GET", "/api/v1/console/marketplace") => {
            let xuid_q = req.query_param("xuid");
            let profile = resolve_console_profile(&live_repo, xuid_q.as_deref());
            let ct_filter = req
                .query_param("contentType")
                .and_then(|s| MarketplaceContentType::parse(&s).ok());
            let search_q = req.query_param("search");
            let title_filter = req
                .query_param("titleId")
                .and_then(|t| validate_xbox_title_id(&t).ok());
            let category_filter = req.query_param("category");
            if let Some(mkt) = marketplace_bridge {
                let _ = mkt.sync_local_packages();
            }
            let items_res = if let Some(tid) = title_filter.as_deref() {
                connected_repo.list_marketplace_items_for_title(
                    profile.as_ref().map(|p| p.id.as_str()),
                    tid,
                )
            } else {
                connected_repo.list_marketplace_items(
                    profile.as_ref().map(|p| p.id.as_str()),
                    ct_filter,
                    search_q.as_deref(),
                )
            };
            let xenia_root = resolve_xenia_root(db, None);
            let avatar_catalog_count = build_avatar_store_catalog(&xenia_root).len();
            match items_res {
                Ok(raw_items) => {
                    let filtered: Vec<serde_json::Value> = raw_items
                        .iter()
                        .filter(|it| {
                            category_filter.as_deref().is_none_or(|c| {
                                c.is_empty()
                                    || it.category.to_ascii_lowercase().contains(&c.to_ascii_lowercase())
                            })
                        })
                        .map(|it| marketplace_item_to_console_json(it, port))
                        .collect();
                    HttpResponse::ok_json(&serde_json::json!({
                        "xuid": profile.as_ref().map(|p| p.xuid.clone()),
                        "allFree": true,
                        "pricePoints": 0,
                        "priceText": "Grátis",
                        "totalCount": filtered.len(),
                        "avatarStoreCount": avatar_catalog_count,
                        "items": filtered,
                        "officialMicrosoftLive": false,
                    }))
                }
                Err(err) => HttpResponse::internal_error("console_marketplace_list", err),
            }
        }

        ("POST", "/api/v1/console/marketplace/acquire") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido para aquisição");
            };
            let xuid_q = payload.get("xuid").and_then(|v| v.as_str());
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q,
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let Some(item_key) = payload
                .get("itemId")
                .or_else(|| payload.get("slug"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                return HttpResponse::error(400, "Bad Request", "itemId ou slug obrigatório");
            };
            let source = payload
                .get("source")
                .and_then(|v| v.as_str())
                .unwrap_or("universal_live_marketplace");
            let items = connected_repo
                .list_marketplace_items(Some(&profile.id), None, None)
                .unwrap_or_default();
            let Some(item) = items
                .into_iter()
                .find(|i| i.id == item_key || i.slug.eq_ignore_ascii_case(item_key))
            else {
                return HttpResponse::error(404, "Not Found", "item do catálogo não encontrado");
            };
            if !item.is_available {
                return HttpResponse::error(
                    409,
                    "Conflict",
                    "item não está disponível para aquisição no momento",
                );
            }
            let acquired_res = if let Some(mkt) = marketplace_bridge {
                mkt.acquire_free(&profile.id, &item.id, source)
            } else {
                connected_repo
                    .acquire_entitlement(&profile.id, &item.id)
                    .and_then(|_| {
                        let _ = connected_repo.record_acquisition(&RecordAcquisitionInput {
                            profile_id: profile.id.clone(),
                            item_key: format!("mkt:{}", item.id),
                            marketplace_item_id: Some(item.id.clone()),
                            avatar_offer_id_hex: item.avatar_offer_id_hex.clone(),
                            title: item.title.clone(),
                            content_type: item.content_type,
                            category: item.category.clone(),
                            title_id_hex: item.title_id_hex.clone(),
                            media_id_hex: item.media_id_hex.clone(),
                            acquisition_source: source.to_string(),
                            install_status: "acquired".to_string(),
                            installed_path: None,
                            sha256_verified: None,
                        });
                        connected_repo.get_marketplace_item(&item.id, Some(&profile.id))
                    })
            };
            match acquired_res {
                Ok(updated) => HttpResponse::ok_json(&serde_json::json!({
                    "ok": true,
                    "pricePoints": 0,
                    "priceText": "Grátis",
                    "charged": false,
                    "item": marketplace_item_to_console_json(&updated, port),
                    "toast": format!("Adquirido (Grátis): {}", updated.title),
                    "officialMicrosoftLive": false,
                })),
                Err(err) => HttpResponse::error(400, "Bad Request", &err.to_string()),
            }
        }

        ("GET", "/api/v1/console/marketplace/history") => {
            let xuid_q = req.query_param("xuid");
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let acqs = connected_repo
                .list_acquisitions(&profile.id)
                .unwrap_or_default();
            let entries: Vec<serde_json::Value> = acqs
                .into_iter()
                .map(|a| {
                    serde_json::json!({
                        "id": a.id,
                        "itemKey": a.item_key,
                        "marketplaceItemId": a.marketplace_item_id,
                        "avatarOfferIdHex": a.avatar_offer_id_hex,
                        "title": a.title,
                        "contentType": a.content_type,
                        "category": a.category,
                        "titleIdHex": a.title_id_hex,
                        "mediaIdHex": a.media_id_hex,
                        "pricePoints": a.price_points,
                        "priceLabel": a.price_label,
                        "acquisitionSource": a.acquisition_source,
                        "installStatus": a.install_status,
                        "installedPath": sanitize_console_path(a.installed_path.as_deref()),
                        "sha256Verified": a.sha256_verified,
                        "acquiredAt": a.acquired_at,
                        "updatedAt": a.updated_at,
                    })
                })
                .collect();
            HttpResponse::ok_json(&serde_json::json!({
                "ok": true,
                "xuid": profile.xuid,
                "gamertag": profile.gamertag,
                "totalCount": entries.len(),
                "allFree": true,
                "entries": entries,
                "officialMicrosoftLive": false,
            }))
        }

        ("GET", "/api/v1/console/marketplace/installed") => {
            let tid_q = req.query_param("titleId");
            if let Some(mkt) = marketplace_bridge {
                let _ = mkt.sync_local_packages();
            }
            match connected_repo.list_installed_packages(tid_q.as_deref()) {
                Ok(pkgs) => {
                    let entries: Vec<serde_json::Value> = pkgs
                        .into_iter()
                        .map(|p| {
                            serde_json::json!({
                                "id": p.id,
                                "titleIdHex": p.title_id_hex,
                                "mediaIdHex": p.media_id_hex,
                                "contentIdHex": p.content_id_hex,
                                "stfsContentTypeHex": p.stfs_content_type_hex,
                                "displayName": p.display_name,
                                "publisher": p.publisher,
                                "originalFilename": p.original_filename,
                                "installedPath": sanitize_console_path(Some(&p.installed_path)),
                                "fileSizeBytes": p.file_size_bytes,
                                "sha256": p.sha256,
                                "signatureKind": p.signature_kind,
                                "recognitionStatus": p.recognition_status,
                                "recognitionDetail": p.recognition_detail,
                                "installedAt": p.installed_at,
                                "verifiedAt": p.verified_at,
                            })
                        })
                        .collect();
                    HttpResponse::ok_json(&serde_json::json!({
                        "ok": true,
                        "totalCount": entries.len(),
                        "packages": entries,
                        "officialMicrosoftLive": false,
                    }))
                }
                Err(err) => HttpResponse::error(400, "Bad Request", &err.to_string()),
            }
        }

        ("GET", "/api/v1/console/downloads") => {
            let xuid_q = req.query_param("xuid");
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            match connected_repo.list_downloads(Some(profile.id.as_str())) {
                Ok(list) => {
                    let active_count = list
                        .iter()
                        .filter(|d| {
                            matches!(
                                d.status,
                                DownloadStatus::Queued
                                    | DownloadStatus::Preparing
                                    | DownloadStatus::Downloading
                                    | DownloadStatus::Paused
                                    | DownloadStatus::Verifying
                                    | DownloadStatus::Installing
                            )
                        })
                        .count();
                    let items: Vec<serde_json::Value> =
                        list.iter().map(download_to_console_json).collect();
                    HttpResponse::ok_json(&serde_json::json!({
                        "ok": true,
                        "xuid": Some(profile.xuid),
                        "activeCount": active_count,
                        "totalCount": items.len(),
                        "downloads": items,
                        "officialMicrosoftLive": false,
                    }))
                }
                Err(err) => HttpResponse::internal_error("console_downloads_list", err),
            }
        }

        ("POST", "/api/v1/console/marketplace/download") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido para download");
            };
            let xuid_q = payload.get("xuid").and_then(|v| v.as_str());
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q,
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let item_key = payload
                .get("itemId")
                .or_else(|| payload.get("slug"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let auto_install = payload
                .get("autoInstall")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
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
            if !item.is_available {
                return HttpResponse::error(
                    409,
                    "Conflict",
                    "item não está disponível para download",
                );
            }

            if let Some(mkt) = marketplace_bridge {
                match mkt.start_download(&profile.id, &item.id) {
                    Ok(dl) => {
                        let final_dl = if auto_install
                            && dl.status == DownloadStatus::Completed
                            && dl.integrity_verified
                        {
                            mkt.install_download(&dl.id).unwrap_or(dl)
                        } else {
                            dl
                        };
                        HttpResponse::ok_json(&serde_json::json!({
                            "ok": true,
                            "downloadId": final_dl.id,
                            "itemId": item.id,
                            "slug": item.slug,
                            "title": final_dl.title,
                            "status": final_dl.status,
                            "stageLabelPt": final_dl.stage_label_pt,
                            "integrityVerified": final_dl.integrity_verified,
                            "sha256": final_dl.actual_sha256,
                            "installedPath": sanitize_console_path(final_dl.installed_path.as_deref()),
                            "download": download_to_console_json(&final_dl),
                            "toast": format!("Download concluido: {}", final_dl.title),
                        }))
                    }
                    Err(err) => HttpResponse::internal_error("marketplace_start_download", err),
                }
            } else if let Some(cb) = console_downloader {
                match cb(&profile.id, &item.id) {
                    Ok(result_json) => HttpResponse::ok_json(&result_json),
                    Err(err) => HttpResponse::internal_error("console_downloader_cb", err),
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
            let xuid_q = req.query_param("xuid");
            let active_prof = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => Some(p),
                Err(resp) if authed_profile_id.is_some() => return resp,
                Err(_) => None,
            };
            let local_sessions = live_repo.list_sessions().unwrap_or_default();
            let lan_sessions = lan_repo.list_lan_sessions().unwrap_or_default();
            let incoming_invites: Vec<_> = active_prof
                .as_ref()
                .and_then(|p| lan_repo.list_session_invites(&p.id).ok())
                .unwrap_or_default()
                .into_iter()
                .filter(|i| i.direction == "incoming" && i.status == "pending")
                .collect();

            let mut merged = Vec::<serde_json::Value>::new();
            for s in &lan_sessions {
                let names: Vec<String> =
                    s.participants.iter().map(|p| p.gamertag.clone()).collect();
                merged.push(serde_json::json!({
                    "id": s.id,
                    "hostInstallationId": s.host_installation_id,
                    "hostGamertag": s.host_gamertag,
                    "titleIdHex": s.title_id_hex,
                    "gameTitle": s.game_title,
                    "sessionMode": s.session_mode,
                    "status": s.status,
                    "maxPlayers": s.max_players,
                    "joinCode": s.join_code,
                    "hostLanIp": s.host_lan_ip,
                    "systemLinkPort": s.system_link_port,
                    "xnkidHex": s.xnkid_hex,
                    "participants": names,
                    "participantDetails": s.participants,
                    "isLan": true,
                }));
            }
            for s in &local_sessions {
                let mut val = serde_json::to_value(s).unwrap_or_default();
                if let Some(obj) = val.as_object_mut() {
                    obj.insert("isLan".to_string(), serde_json::json!(false));
                }
                merged.push(val);
            }
            let open_count = lan_sessions.iter().filter(|s| s.status != "closed").count()
                + local_sessions
                    .iter()
                    .filter(|s| s.status.as_str() != "closed")
                    .count();
            HttpResponse::ok_json(&serde_json::json!({
                "openCount": open_count,
                "totalCount": merged.len(),
                "sessions": merged,
                "lanSessions": lan_sessions,
                "incomingInvites": incoming_invites,
            }))
        }

        ("POST", "/api/v1/console/sessions/create") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido para sessão");
            };
            let host_xuid = payload.get("hostXuid").and_then(|v| v.as_str());
            let host_profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                host_xuid,
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let game_title = payload
                .get("gameTitle")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Grupo Xbox 360")
                .to_string();
            let title_id_hex = payload
                .get("titleIdHex")
                .and_then(|v| v.as_str())
                .and_then(|t| validate_xbox_title_id(t).ok());
            let max_players = payload
                .get("maxPlayers")
                .and_then(|v| v.as_i64())
                .unwrap_or(8);
            let session_mode_raw = payload
                .get("sessionMode")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let wants_lan = payload
                .get("isLan")
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
                || matches!(session_mode_raw, "system_link_lan" | "lan_party");
            if wants_lan {
                if let Some(lan) = lan_bridge {
                    let xnkid = payload
                        .get("xnkidHex")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    let xnkey = payload
                        .get("xnkeyHex")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    let qos = payload
                        .get("qosPayloadHex")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    return match lan.create_lan_session(
                        Some(&host_profile.id),
                        title_id_hex.as_deref(),
                        &game_title,
                        if session_mode_raw.is_empty() {
                            "system_link_lan"
                        } else {
                            session_mode_raw
                        },
                        max_players,
                        xnkid,
                        xnkey,
                        qos,
                    ) {
                        Ok(sess) => HttpResponse::json(
                            201,
                            "Created",
                            &serde_json::json!({
                                "ok": true,
                                "isLan": true,
                                "session": sess,
                                "toast": format!("Sessão LAN criada ({}) - {}", sess.game_title, sess.join_code),
                            }),
                        ),
                        Err(err) => HttpResponse::error(400, "Bad Request", &err.to_string()),
                    };
                }
            }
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
                        "toast": format!("Grupo criado ({}) - Código {}", game_title, join_code),
                    }),
                ),
                Err(err) => HttpResponse::error(400, "Bad Request", &err.to_string()),
            }
        }

        ("POST", "/api/v1/console/sessions/join") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido");
            };
            let xuid = payload.get("xuid").and_then(|v| v.as_str());
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid,
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let Some(session_id) = payload
                .get("sessionId")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                return HttpResponse::error(400, "Bad Request", "sessionId obrigatório");
            };
            if let (Some(lan), Ok(Some(_))) = (lan_bridge, lan_repo.get_lan_session(session_id)) {
                return match lan.join_lan_session(Some(&profile.id), session_id) {
                    Ok(sess) => HttpResponse::ok_json(&serde_json::json!({
                        "ok": true,
                        "isLan": true,
                        "session": sess,
                        "toast": format!("Entrou na sessao LAN: {}", sess.game_title),
                    })),
                    Err(err) => HttpResponse::error(400, "Bad Request", &err.to_string()),
                };
            }
            match live_repo.join_session(session_id, &profile.id) {
                Ok(sess) => HttpResponse::ok_json(&serde_json::json!({
                    "ok": true,
                    "session": sess,
                    "toast": format!("Entrou na sessao: {}", sess.game_title),
                })),
                Err(err) => HttpResponse::error(400, "Bad Request", &err.to_string()),
            }
        }

        ("POST", "/api/v1/console/sessions/leave") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido");
            };
            let xuid = payload.get("xuid").and_then(|v| v.as_str());
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid,
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let Some(session_id) = payload
                .get("sessionId")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                return HttpResponse::error(400, "Bad Request", "sessionId obrigatório");
            };
            if let (Some(lan), Ok(Some(_))) = (lan_bridge, lan_repo.get_lan_session(session_id)) {
                return match lan.leave_lan_session(Some(&profile.id), session_id) {
                    Ok(sess) => HttpResponse::ok_json(&serde_json::json!({
                        "ok": true,
                        "isLan": true,
                        "session": sess,
                        "toast": format!("Saiu da sessao LAN: {}", sess.game_title),
                    })),
                    Err(err) => HttpResponse::error(400, "Bad Request", &err.to_string()),
                };
            }
            HttpResponse::error(404, "Not Found", "sessao LAN não encontrada")
        }

        ("POST", "/api/v1/console/sessions/invite") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido para convite");
            };
            let host_xuid = payload
                .get("hostXuid")
                .or_else(|| payload.get("xuid"))
                .and_then(|v| v.as_str());
            let host = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                host_xuid,
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let session_id_opt = payload
                .get("sessionId")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let explicit_peer_id = payload
                .get("peerInstallationId")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let recipient_gt = payload
                .get("recipientGamertag")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());

            // Route to cross-Hub LAN session invite whenever targeting a paired LAN peer with a LAN session
            let resolved_peer_id = if let Some(pid) = explicit_peer_id {
                Some(pid.to_string())
            } else if let Some(gt) = recipient_gt {
                let local_exists = live_repo
                    .list_profiles()
                    .unwrap_or_default()
                    .iter()
                    .any(|p| p.gamertag.eq_ignore_ascii_case(gt));
                if !local_exists {
                    lan_repo
                        .find_paired_peer_by_gamertag_or_xuid(gt)
                        .ok()
                        .flatten()
                        .map(|p| p.peer.installation_id)
                } else {
                    None
                }
            } else {
                None
            };

            if let (Some(lan), Some(peer_id)) = (lan_bridge, resolved_peer_id) {
                let target_sess_id = if let Some(sid) = session_id_opt {
                    Some(sid.to_string())
                } else {
                    lan_repo
                        .list_lan_sessions()
                        .unwrap_or_default()
                        .into_iter()
                        .find(|s| s.status != "closed")
                        .map(|s| s.id)
                };
                if let Some(sid) = target_sess_id {
                    return match lan.invite_peer_to_session(Some(&host.id), &sid, &peer_id) {
                        Ok(inv) => HttpResponse::json(
                            201,
                            "Created",
                            &serde_json::json!({
                                "ok": true,
                                "isLan": true,
                                "invite": inv,
                                "toast": format!("Convite LAN enviado para {}", inv.recipient_gamertag),
                            }),
                        ),
                        Err(err) => HttpResponse::error(400, "Bad Request", &err.to_string()),
                    };
                }
            }

            let Some(recipient_gt) = recipient_gt else {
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

        ("POST", "/api/v1/console/sessions/invite/respond") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido");
            };
            let actor_xuid = payload.get("xuid").and_then(|v| v.as_str());
            let actor = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                actor_xuid,
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let Some(invite_id) = payload
                .get("inviteId")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                return HttpResponse::error(400, "Bad Request", "inviteId obrigatório");
            };
            let action = payload
                .get("action")
                .and_then(|v| v.as_str())
                .unwrap_or("accept");
            if let Ok(Some(inv_rec)) = lan_repo.get_session_invite(invite_id) {
                if inv_rec.local_profile_id != actor.id {
                    return HttpResponse::error(
                        403,
                        "Forbidden",
                        "convite de sessão LAN não pertence ao perfil autenticado",
                    );
                }
            }
            let Some(lan) = lan_bridge else {
                return HttpResponse::error(503, "Service Unavailable", "rede LAN indisponivel");
            };
            match lan.respond_session_invite(invite_id, action) {
                Ok(inv) => HttpResponse::ok_json(&serde_json::json!({
                    "ok": true,
                    "invite": inv,
                    "toast": if inv.status == "accepted" {
                        format!("Convite aceito: {}", inv.game_title)
                    } else {
                        format!("Convite recusado: {}", inv.game_title)
                    },
                })),
                Err(err) => HttpResponse::error(400, "Bad Request", &err.to_string()),
            }
        }

        ("POST", "/api/v1/console/achievements/catalog") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido para catálogo");
            };
            let title_id_raw = payload
                .get("titleIdHex")
                .and_then(|v| v.as_str())
                .unwrap_or("00000000");
            let Ok(title_id_hex) = validate_xbox_title_id(title_id_raw) else {
                return HttpResponse::error(400, "Bad Request", "titleIdHex inválido");
            };
            if title_id_hex == "00000000" {
                return HttpResponse::error(400, "Bad Request", "titleIdHex 00000000 inválido");
            }
            let title_name = payload
                .get("titleName")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Titulo Xbox 360")
                .to_string();
            let source = match payload
                .get("metadataSource")
                .and_then(|v| v.as_str())
                .unwrap_or("spa")
            {
                "gpd" => "gpd",
                _ => "spa",
            };
            let cache_dir = resolve_cover_cache_dir(db);
            let title_icon_path = payload
                .get("titleIconPngBase64")
                .and_then(|v| v.as_str())
                .and_then(|b64| try_cache_base64_png_icon(b64, cache_dir.as_deref()));

            let Some(arr) = payload.get("achievements").and_then(|v| v.as_array()) else {
                return HttpResponse::error(
                    400,
                    "Bad Request",
                    "campo 'achievements' obrigatório para catálogo",
                );
            };
            let mut entries = Vec::with_capacity(arr.len());
            let mut total_gs = 0i64;
            for item in arr.iter().take(256) {
                let ach_id = item
                    .get("achievementId")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0);
                let name = item
                    .get("name")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .unwrap_or("");
                if !(1..=65_535).contains(&ach_id) || name.is_empty() {
                    continue;
                }
                let gs = item
                    .get("gamerscore")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0)
                    .clamp(0, 1000);
                total_gs += gs;
                let unlocked_desc = item
                    .get("description")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let locked_desc = item
                    .get("lockedDescription")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&unlocked_desc)
                    .to_string();
                let image_id = item.get("imageId").and_then(|v| v.as_i64()).unwrap_or(0);
                let is_secret = item
                    .get("isSecret")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let icon_path = item
                    .get("iconPngBase64")
                    .and_then(|v| v.as_str())
                    .and_then(|b64| try_cache_base64_png_icon(b64, cache_dir.as_deref()));
                entries.push(UpsertCatalogAchievementInput {
                    title_id_hex: title_id_hex.clone(),
                    achievement_id: ach_id,
                    title_name: title_name.clone(),
                    name: name.to_string(),
                    unlocked_description: unlocked_desc,
                    locked_description: locked_desc,
                    gamerscore: gs,
                    image_id,
                    is_secret,
                    icon_path,
                    metadata_source: source.to_string(),
                    title_total_achievements: 0,
                    title_total_gamerscore: 0,
                });
            }
            let total_cnt = entries.len() as i64;
            for e in &mut entries {
                e.title_total_achievements = total_cnt;
                e.title_total_gamerscore = total_gs;
            }

            let ach_repo = XboxAchievementsRepository::new(db.clone());
            match ach_repo.upsert_catalog_entries(&entries) {
                Ok(upserted) => {
                    // Optionally seed locked achievement rows for authenticated profile (never overwrites unlocks)
                    let xuid_q = payload.get("xuid").and_then(|v| v.as_str());
                    if let Ok(profile) = resolve_authenticated_profile(
                        &live_repo,
                        authed_profile_id.as_deref(),
                        xuid_q,
                    ) {
                        let _ = live_repo.upsert_profile_title(
                            &crate::infrastructure::db::xbox_live_repo::UpsertXboxTitleInput {
                                profile_id: profile.id.clone(),
                                title_id_hex: title_id_hex.clone(),
                                game_id: None,
                                title_name: title_name.clone(),
                                icon_path: title_icon_path,
                                achievements_unlocked: 0,
                                achievements_total: total_cnt,
                                gamerscore_earned: 0,
                                gamerscore_possible: total_gs,
                                playtime_seconds: 0,
                                last_played_at: Some(now_utc_rfc3339()),
                                source_origin: XboxAchievementOrigin::Emulator,
                            },
                        );
                        for e in &entries {
                            let _ =
                                live_repo.upsert_profile_achievement(&UpsertXboxAchievementInput {
                                    profile_id: profile.id.clone(),
                                    title_id_hex: e.title_id_hex.clone(),
                                    title_name: e.title_name.clone(),
                                    achievement_id: e.achievement_id,
                                    name: e.name.clone(),
                                    description: e.unlocked_description.clone(),
                                    locked_description: e.locked_description.clone(),
                                    gamerscore: e.gamerscore,
                                    is_secret: e.is_secret,
                                    is_unlocked: false,
                                    unlocked_at: None,
                                    icon_path: e.icon_path.clone(),
                                    origin: XboxAchievementOrigin::Emulator,
                                    rarity_label: None,
                                });
                        }
                    }
                    HttpResponse::ok_json(&serde_json::json!({
                        "ok": true,
                        "titleIdHex": title_id_hex,
                        "titleName": title_name,
                        "catalogUpserted": upserted,
                        "totalGamerscorePossible": total_gs,
                    }))
                }
                Err(err) => HttpResponse::error(400, "Bad Request", &err.to_string()),
            }
        }

        ("POST", "/api/v1/console/achievements/unlock") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido para conquista");
            };
            let xuid_q = payload.get("xuid").and_then(|v| v.as_str());
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q,
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let title_id_raw = payload
                .get("titleIdHex")
                .and_then(|v| v.as_str())
                .unwrap_or("00000000");
            let Ok(title_id_hex) = validate_xbox_title_id(title_id_raw) else {
                return HttpResponse::error(400, "Bad Request", "titleIdHex inválido");
            };
            let achievement_id = payload
                .get("achievementId")
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            let ach_repo = XboxAchievementsRepository::new(db.clone());
            let cache_dir = resolve_cover_cache_dir(db);

            // If canonical catalog does not have this title yet, inspect real local GPDs read-only first
            // so GPD metadata is authoritative before falling back to unverified_no_metadata.
            if ach_repo
                .list_catalog_for_title(&title_id_hex)
                .map(|v| v.is_empty())
                .unwrap_or(true)
            {
                let xenia_root = resolve_xenia_root(db, None);
                if xenia_root.is_dir() {
                    let _ = ach_repo.sync_profile_gpds_from_disk(
                        &xenia_root,
                        cache_dir.as_deref(),
                        Some(&profile.xuid),
                    );
                }
            }

            let icon_path = payload
                .get("iconPngBase64")
                .and_then(|v| v.as_str())
                .and_then(|b64| try_cache_base64_png_icon(b64, cache_dir.as_deref()));
            let title_name = payload
                .get("titleName")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Titulo Xbox 360")
                .to_string();
            let client_name = payload
                .get("name")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .unwrap_or("")
                .to_string();
            let client_desc = payload
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let client_locked_desc = payload
                .get("lockedDescription")
                .and_then(|v| v.as_str())
                .unwrap_or(&client_desc)
                .to_string();
            let client_gs = payload
                .get("gamerscore")
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            let client_is_secret = payload
                .get("isSecret")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let event_key = payload
                .get("eventKey")
                .and_then(|v| v.as_str())
                .map(str::to_string);
            let unlocked_at = payload
                .get("unlockedAt")
                .and_then(|v| v.as_str())
                .map(str::to_string);

            match ach_repo.process_validated_unlock(&ValidatedUnlockInput {
                event_key,
                profile_id: profile.id.clone(),
                xuid: profile.xuid.clone(),
                gamertag: profile.gamertag.clone(),
                title_id_hex,
                title_name,
                achievement_id,
                client_name,
                client_description: client_desc,
                client_locked_description: client_locked_desc,
                client_gamerscore: client_gs,
                client_is_secret,
                unlocked_at,
                icon_path,
            }) {
                Ok(outcome) => {
                    if let Some(lan) = lan_bridge {
                        if outcome.newly_unlocked {
                            lan.broadcast_achievements_to_paired_peers(&profile.id);
                        }
                    }
                    HttpResponse::ok_json(&serde_json::json!({
                        "ok": true,
                        "eventKey": outcome.event_key,
                        "validationStatus": outcome.validation_status,
                        "newlyUnlocked": outcome.newly_unlocked,
                        "gamerscore": outcome.total_gamerscore,
                        "titleAchievementsUnlocked": outcome.title_achievements_unlocked,
                        "titleAchievementsTotal": outcome.title_achievements_total,
                        "titleGamerscoreEarned": outcome.title_gamerscore_earned,
                        "titleGamerscorePossible": outcome.title_gamerscore_possible,
                        "achievement": outcome.achievement,
                        "toast": format!(
                            "Conquista desbloqueada - {}G - {}",
                            outcome.achievement.gamerscore,
                            outcome.achievement.name
                        ),
                    }))
                }
                Err(err) => HttpResponse::error(400, "Bad Request", &err.to_string()),
            }
        }

        ("POST", "/api/v1/console/achievements/sync-events") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(
                    400,
                    "Bad Request",
                    "JSON inválido para lote de conquistas",
                );
            };
            let Some(events) = payload.get("events").and_then(|v| v.as_array()) else {
                return HttpResponse::error(400, "Bad Request", "campo 'events' obrigatório");
            };
            let ach_repo = XboxAchievementsRepository::new(db.clone());
            let cache_dir = resolve_cover_cache_dir(db);
            let xenia_root = resolve_xenia_root(db, None);
            let mut accepted_keys: Vec<String> = Vec::new();
            let mut rejected: Vec<serde_json::Value> = Vec::new();
            let mut newly_unlocked_total = 0usize;
            let mut touched_profile_ids = std::collections::HashSet::new();

            for ev in events.iter().take(128) {
                let xuid_q = ev.get("xuid").and_then(|v| v.as_str());
                let profile = match resolve_authenticated_profile(
                    &live_repo,
                    authed_profile_id.as_deref(),
                    xuid_q,
                ) {
                    Ok(p) => p,
                    Err(_) => {
                        rejected.push(serde_json::json!({
                            "eventKey": ev.get("eventKey"),
                            "error": "perfil não autorizado ou não encontrado",
                        }));
                        continue;
                    }
                };
                let tid_raw = ev
                    .get("titleIdHex")
                    .and_then(|v| v.as_str())
                    .unwrap_or("00000000");
                let Ok(tid) = validate_xbox_title_id(tid_raw) else {
                    rejected.push(serde_json::json!({
                        "eventKey": ev.get("eventKey"),
                        "error": "titleIdHex inválido",
                    }));
                    continue;
                };
                if ach_repo
                    .list_catalog_for_title(&tid)
                    .map(|v| v.is_empty())
                    .unwrap_or(true)
                    && xenia_root.is_dir()
                {
                    let _ = ach_repo.sync_profile_gpds_from_disk(
                        &xenia_root,
                        cache_dir.as_deref(),
                        Some(&profile.xuid),
                    );
                }
                let icon_path = ev
                    .get("iconPngBase64")
                    .and_then(|v| v.as_str())
                    .and_then(|b64| try_cache_base64_png_icon(b64, cache_dir.as_deref()));
                let desc = ev
                    .get("description")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let locked_desc = ev
                    .get("lockedDescription")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&desc)
                    .to_string();
                match ach_repo.process_validated_unlock(&ValidatedUnlockInput {
                    event_key: ev
                        .get("eventKey")
                        .and_then(|v| v.as_str())
                        .map(str::to_string),
                    profile_id: profile.id.clone(),
                    xuid: profile.xuid.clone(),
                    gamertag: profile.gamertag.clone(),
                    title_id_hex: tid,
                    title_name: ev
                        .get("titleName")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    achievement_id: ev
                        .get("achievementId")
                        .and_then(|v| v.as_i64())
                        .unwrap_or(0),
                    client_name: ev
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    client_description: desc,
                    client_locked_description: locked_desc,
                    client_gamerscore: ev.get("gamerscore").and_then(|v| v.as_i64()).unwrap_or(0),
                    client_is_secret: ev
                        .get("isSecret")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false),
                    unlocked_at: ev
                        .get("unlockedAt")
                        .and_then(|v| v.as_str())
                        .map(str::to_string),
                    icon_path,
                }) {
                    Ok(out) => {
                        accepted_keys.push(out.event_key);
                        if out.newly_unlocked {
                            newly_unlocked_total += 1;
                            touched_profile_ids.insert(profile.id);
                        }
                    }
                    Err(e) => {
                        rejected.push(serde_json::json!({
                            "eventKey": ev.get("eventKey"),
                            "error": e.to_string(),
                        }));
                    }
                }
            }

            if let Some(lan) = lan_bridge {
                for pid in &touched_profile_ids {
                    lan.broadcast_achievements_to_paired_peers(pid);
                }
            }
            let active_gs = live_repo
                .get_active_profile()
                .ok()
                .flatten()
                .map(|p| p.gamerscore)
                .unwrap_or(0);

            HttpResponse::ok_json(&serde_json::json!({
                "ok": true,
                "acceptedEventKeys": accepted_keys,
                "rejected": rejected,
                "newlyUnlockedCount": newly_unlocked_total,
                "gamerscore": active_gs,
            }))
        }

        ("POST", "/api/v1/console/achievements/sync-gpd") => {
            let payload = serde_json::from_slice::<serde_json::Value>(&req.body)
                .unwrap_or_else(|_| serde_json::json!({}));
            let xuid_param = payload
                .get("xuid")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .or_else(|| req.query_param("xuid"));
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_param.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let base_xenia_root = resolve_xenia_root(db, None);
            let xenia_root = match payload
                .get("xeniaRoot")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                Some(raw_override) => match confine_path_to_xenia_root(&base_xenia_root, raw_override) {
                    Ok(p) => p,
                    Err(resp) => return resp,
                },
                None => base_xenia_root,
            };
            let cache_dir = resolve_cover_cache_dir(db);
            let ach_repo = XboxAchievementsRepository::new(db.clone());
            match ach_repo.sync_profile_gpds_from_disk(
                &xenia_root,
                cache_dir.as_deref(),
                Some(profile.xuid.as_str()),
            ) {
                Ok(summary) => {
                    if let Some(lan) = lan_bridge {
                        if summary.newly_unlocked_count > 0 {
                            lan.broadcast_achievements_to_paired_peers(&profile.id);
                        }
                    }
                    HttpResponse::ok_json(&serde_json::json!({
                        "ok": true,
                        "summary": summary,
                        "gamerscore": summary.active_gamerscore,
                        "titlesPlayedCount": summary.active_titles_played,
                        "achievementsUnlockedCount": summary.active_achievements_unlocked,
                    }))
                }
                Err(err) => HttpResponse::internal_error("achievements_sync_gpd", err),
            }
        }

        ("GET", "/api/v1/console/achievements/compare") => {
            let xuid_q = req.query_param("xuid");
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let Some(friend_key) = req
                .query_param("friendXuid")
                .or_else(|| req.query_param("friend"))
                .filter(|s| !s.trim().is_empty())
            else {
                return HttpResponse::error(
                    400,
                    "Bad Request",
                    "parâmetro 'friendXuid' obrigatório",
                );
            };
            let ach_repo = XboxAchievementsRepository::new(db.clone());
            match ach_repo.compare_profile_with_target(&profile.id, &friend_key) {
                Ok(dto) => HttpResponse::ok_json(&serde_json::to_value(dto).unwrap_or_default()),
                Err(DomainError::NotFound(msg)) => HttpResponse::error(404, "Not Found", &msg),
                Err(err) => HttpResponse::internal_error("achievements_compare", err),
            }
        }

        ("POST", "/api/v1/console/presence") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido para presença");
            };
            let xuid_q = payload.get("xuid").and_then(|v| v.as_str());
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q,
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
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
            let title_id_hex = payload
                .get("titleIdHex")
                .and_then(|v| v.as_str())
                .and_then(|t| validate_xbox_title_id(t).ok());
            let title_name_for_lan = payload
                .get("titleName")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&activity_owned)
                .to_string();
            match live_repo.set_presence_state(&profile.id, state, &activity_owned) {
                Ok(updated) => {
                    let phase7_repo_pres = XboxPhase7Repository::new(db.clone());
                    let _ = phase7_repo_pres.touch_member_heartbeat_and_presence(
                        &updated.xuid,
                        Some(updated.presence_state.as_str()),
                        Some(&updated.presence_activity_text),
                        title_id_hex.as_deref(),
                    );
                    if let Some(lan) = lan_bridge {
                        lan.broadcast_presence_to_paired_peers(
                            &updated.xuid,
                            &updated.gamertag,
                            updated.gamerscore,
                            updated.presence_state.as_str(),
                            title_id_hex.as_deref(),
                            &title_name_for_lan,
                        );
                    }
                    HttpResponse::ok_json(&serde_json::json!({
                        "ok": true,
                        "xuid": updated.xuid,
                        "presenceState": updated.presence_state,
                        "activityText": updated.presence_activity_text,
                    }))
                }
                Err(err) => HttpResponse::error(400, "Bad Request", &err.to_string()),
            }
        }

        ("GET", "/api/v1/console/lan/peers") => {
            let xuid_q = req.query_param("xuid");
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => Some(p),
                Err(resp) if authed_profile_id.is_some() => return resp,
                Err(_) => None,
            };
            if let Some(lan) = lan_bridge {
                match lan.get_overview(profile.as_ref().map(|p| p.id.as_str())) {
                    Ok(ov) => HttpResponse::ok_json(&serde_json::to_value(ov).unwrap_or_default()),
                    Err(err) => HttpResponse::internal_error("lan_get_overview", err),
                }
            } else {
                let identity = lan_repo.get_or_init_identity().ok();
                let peers = lan_repo.list_peers().unwrap_or_default();
                HttpResponse::ok_json(&serde_json::json!({
                    "identity": identity,
                    "lanServerRunning": false,
                    "discoveryRunning": false,
                    "peers": peers,
                }))
            }
        }

        ("POST", "/api/v1/console/lan/pair") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(
                    400,
                    "Bad Request",
                    "JSON inválido para pareamento LAN",
                );
            };
            let Some(lan) = lan_bridge else {
                return HttpResponse::error(503, "Service Unavailable", "rede LAN indisponivel");
            };
            let peer_id = payload.get("peerInstallationId").and_then(|v| v.as_str());
            let peer_ip = payload.get("peerIp").and_then(|v| v.as_str());
            let peer_port = payload
                .get("peerPort")
                .and_then(|v| v.as_u64())
                .map(|p| p as u16);
            let pairing_code = payload
                .get("pairingCode")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            match lan.pair_with_peer(peer_id, peer_ip, peer_port, pairing_code) {
                Ok(peer) => HttpResponse::ok_json(&serde_json::json!({
                    "ok": true,
                    "peer": peer,
                    "toast": format!("LAN pareada com {}", peer.display_name),
                })),
                Err(err) => HttpResponse::error(400, "Bad Request", &err.to_string()),
            }
        }

        ("POST", "/api/v1/console/lan/revoke") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido");
            };
            let Some(lan) = lan_bridge else {
                return HttpResponse::error(503, "Service Unavailable", "rede LAN indisponivel");
            };
            let Some(peer_id) = payload
                .get("peerInstallationId")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                return HttpResponse::error(400, "Bad Request", "peerInstallationId obrigatório");
            };
            match lan.revoke_peer(peer_id) {
                Ok(peer) => HttpResponse::ok_json(&serde_json::json!({
                    "ok": true,
                    "peer": peer,
                    "toast": format!("Peer LAN revogado: {}", peer.display_name),
                })),
                Err(err) => HttpResponse::error(400, "Bad Request", &err.to_string()),
            }
        }

        ("POST", "/api/v1/console/lan/rotate-pin") => {
            let Some(lan) = lan_bridge else {
                return HttpResponse::error(503, "Service Unavailable", "rede LAN indisponivel");
            };
            match lan.rotate_pairing_code() {
                Ok(id) => HttpResponse::ok_json(&serde_json::json!({
                    "ok": true,
                    "identity": id,
                    "toast": format!("Novo PIN LAN: {}", id.pairing_code),
                })),
                Err(err) => HttpResponse::internal_error("lan_rotate_pin", err),
            }
        }

        ("POST", "/api/v1/console/lan/reconcile") => {
            let Some(lan) = lan_bridge else {
                return HttpResponse::error(503, "Service Unavailable", "rede LAN indisponivel");
            };
            match lan.reconcile_all_paired_peers() {
                Ok(synced) => HttpResponse::ok_json(&serde_json::json!({
                    "ok": true,
                    "syncedPeers": synced,
                })),
                Err(err) => HttpResponse::internal_error("lan_reconcile", err),
            }
        }

        ("GET", "/api/v1/console/systemlink/peers") => {
            let identity = match lan_repo.get_or_init_identity() {
                Ok(id) => id,
                Err(err) => return HttpResponse::internal_error("systemlink_identity", err),
            };
            let (local_vip, local_mac) = derive_system_link_identity(&identity.installation_id);
            let peers = lan_repo.list_system_link_peers().unwrap_or_default();
            let sessions: Vec<_> = lan_repo
                .list_lan_sessions()
                .unwrap_or_default()
                .into_iter()
                .filter(|s| s.status != "closed")
                .collect();
            HttpResponse::ok_json(&serde_json::json!({
                "installationId": identity.installation_id,
                "displayName": identity.display_name,
                "localLanIp": identity.local_lan_ip,
                "localSystemLinkPort": identity.system_link_port,
                "localVirtualIpv4": local_vip,
                "localMacHex": local_mac,
                "peers": peers,
                "sessions": sessions,
            }))
        }

        ("POST", "/api/v1/console/systemlink/announce") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(
                    400,
                    "Bad Request",
                    "JSON inválido para anuncio System Link",
                );
            };
            let xuid = payload.get("xuid").and_then(|v| v.as_str());
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid,
            ) {
                Ok(p) => Some(p),
                Err(resp) if authed_profile_id.is_some() => return resp,
                Err(_) => None,
            };
            let title_id_hex = payload
                .get("titleIdHex")
                .and_then(|v| v.as_str())
                .and_then(|t| validate_xbox_title_id(t).ok());
            let game_title = payload
                .get("gameTitle")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("System Link Session");
            let xnkid_hex = payload
                .get("xnkidHex")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let xnkey_hex = payload
                .get("xnkeyHex")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let qos_payload_hex = payload
                .get("qosPayloadHex")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let sl_port = payload
                .get("systemLinkPort")
                .and_then(|v| v.as_u64())
                .map(|p| p as u16);
            let Some(lan) = lan_bridge else {
                return HttpResponse::error(503, "Service Unavailable", "rede LAN indisponivel");
            };
            match lan.announce_system_link_host(
                profile.as_ref().map(|p| p.id.as_str()),
                title_id_hex.as_deref(),
                game_title,
                xnkid_hex,
                xnkey_hex,
                qos_payload_hex,
                sl_port,
            ) {
                Ok(sess) => HttpResponse::ok_json(&serde_json::json!({
                    "ok": true,
                    "session": sess,
                })),
                Err(err) => HttpResponse::error(400, "Bad Request", &err.to_string()),
            }
        }

        ("POST", "/api/v1/console/systemlink/telemetry") => {
            let Ok(report) = serde_json::from_slice::<SystemLinkTelemetryReport>(&req.body) else {
                return HttpResponse::error(
                    400,
                    "Bad Request",
                    "JSON inválido para telemetria System Link",
                );
            };
            let detail = format!(
                "SystemLink {}:{} (logical={} mac={}) title='{}' tx={}pkts/{}B rx={}pkts/{}B bcast={} ucast={} vdp={} udp={} tcp={} qos(tx={},rx={},resp={},rtt={}ms) errs={} timeouts={} socks={} nat={}",
                report.local_ip,
                report.os_port,
                report.logical_port,
                report.local_mac,
                report.game_title,
                report.tx_packets,
                report.tx_bytes,
                report.rx_packets,
                report.rx_bytes,
                report.broadcast_packets,
                report.unicast_packets,
                report.vdp_packets,
                report.udp_packets,
                report.tcp_packets,
                report.qos_probes_sent,
                report.qos_probes_recv,
                report.qos_responses_sent,
                report.last_qos_rtt_ms,
                report.socket_errors,
                report.timeouts,
                report.active_sockets,
                report.nat_entries,
            );
            let _ = connected_repo.record_network_log(
                NetworkLayerKind::XeniaProcess,
                "TELEMETRY",
                "/api/v1/console/systemlink/telemetry",
                Some(200),
                Some(i64::from(report.last_qos_rtt_ms)),
                if report.socket_errors == 0 {
                    "ok"
                } else {
                    "degraded"
                },
                &detail,
            );
            HttpResponse::ok_json(&serde_json::json!({
                "ok": true,
                "recorded": true,
                "summary": detail,
            }))
        }

        ("GET", "/api/v1/console/notifications") => {
            let xuid_q = req.query_param("xuid");
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let mut notifications = Vec::<serde_json::Value>::new();

            // 1. Incoming pending friend requests (local + paired LAN peers)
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
            let remote_reqs = lan_repo
                .list_remote_friend_requests(&profile.id)
                .unwrap_or_default();
            for rreq in remote_reqs
                .iter()
                .filter(|r| r.status == "pending" && r.direction == "incoming")
                .take(2)
            {
                notifications.push(serde_json::json!({
                    "id": format!("lan_freq:{}", rreq.id),
                    "category": "friend_request",
                    "notifyType": 0,
                    "text": format!("Pedido de amizade LAN: {}", rreq.remote_gamertag),
                }));
            }

            // 1b. Incoming pending LAN session invites
            let lan_invites = lan_repo
                .list_session_invites(&profile.id)
                .unwrap_or_default();
            for inv in lan_invites
                .iter()
                .filter(|i| i.direction == "incoming" && i.status == "pending")
                .take(2)
            {
                notifications.push(serde_json::json!({
                    "id": format!("lan_inv:{}", inv.id),
                    "category": "invite",
                    "notifyType": 2,
                    "text": format!("Convite LAN de {}: {}", inv.sender_gamertag, inv.game_title),
                }));
            }

            // 2. Unread messages and game/party invites (local + paired LAN peers)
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
            let remote_msgs = lan_repo
                .list_remote_messages(&profile.id)
                .unwrap_or_default();
            for rm in remote_msgs
                .iter()
                .filter(|m| !m.is_read && m.direction == "incoming")
                .take(3)
            {
                notifications.push(serde_json::json!({
                    "id": format!("lan_msg:{}", rm.id),
                    "category": "message",
                    "notifyType": 3,
                    "text": format!("Mensagem LAN de {}: {}", rm.sender_gamertag, rm.subject),
                }));
            }

            // 3. Online friends (authentic Xbox 360 XNOTIFYUI_TYPE_FRIENDONLINE = 0)
            let friends = live_repo.list_friends(&profile.id).unwrap_or_default();
            for f in friends
                .iter()
                .filter(|f| f.presence_state.as_str() != "offline")
                .take(2)
            {
                notifications.push(serde_json::json!({
                    "id": format!("friend_online:{}:{}", f.friend_xuid, f.presence_state.as_str()),
                    "category": "friend_online",
                    "notifyType": 0,
                    "text": format!("{} está online", f.friend_gamertag),
                }));
            }

            // 4. Native console achievement unlock toasts are rendered authentically
            //    by Retail 17559 `xam.xex` (`XUserWriteAchievements` -> native 608x90
            //    toast with green orb, PNG icon, and Gamerscore). Do NOT re-emit
            //    `notifyType: 27` over `/api/v1/console/notifications`, which would
            //    cause duplicate/garbled toasts and cold-restart replays.

            // 5. Completed/installed downloads
            let downloads = connected_repo
                .list_downloads(Some(&profile.id))
                .unwrap_or_default();
            for dl in downloads
                .iter()
                .filter(|d| {
                    matches!(
                        d.status,
                        DownloadStatus::Completed | DownloadStatus::Installed
                    )
                })
                .take(1)
            {
                notifications.push(serde_json::json!({
                    "id": format!("dl:{}:{}", dl.id, dl.status.as_str()),
                    "category": "download",
                    "notifyType": 3,
                    "text": format!("Download concluído: {}", dl.title),
                }));
            }

            // 6. Persisted native notifications (`xbox_live_notifications`: Party invite/join/leave/kick/leader/disband)
            let phase7_repo_notif = XboxPhase7Repository::new(db.clone());
            let persisted_notifs = phase7_repo_notif
                .list_notifications_for_xuid(&profile.xuid, 20)
                .unwrap_or_default();
            let mut covered_invite_party_ids = std::collections::HashSet::<String>::new();
            for n in &persisted_notifs {
                if n.category == "party_invite" {
                    if let Some(pid) = &n.party_id {
                        covered_invite_party_ids.insert(pid.clone());
                    }
                }
                notifications.push(serde_json::json!({
                    "id": format!("notif:{}", n.id),
                    "category": n.category,
                    "notifyType": n.notify_type,
                    "text": n.text,
                    "partyId": n.party_id,
                    "actorXuid": n.actor_xuid,
                    "actorGamertag": n.actor_gamertag,
                    "createdAt": n.created_at,
                }));
            }

            // 6b. Pending incoming Party invites fallback (legacy rows not yet in `xbox_live_notifications`)
            let party_invites = phase7_repo_notif
                .list_party_invites(&profile.id)
                .unwrap_or_default();
            for pinv in party_invites
                .iter()
                .filter(|i| {
                    i.status == "pending"
                        && i.direction == "incoming"
                        && !covered_invite_party_ids.contains(&i.party_id)
                })
                .take(2)
            {
                notifications.push(serde_json::json!({
                    "id": format!("party_inv:{}", pinv.id),
                    "category": "party_invite",
                    "notifyType": 4,
                    "text": format!("Convite de Party de {}", pinv.sender_gamertag),
                }));
            }

            HttpResponse::ok_json(&serde_json::json!({
                "xuid": profile.xuid,
                "notifications": notifications,
            }))
        }

        ("GET", "/api/v1/console/party") => {
            let xuid_q = req.query_param("xuid");
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => Some(p),
                Err(resp) if authed_profile_id.is_some() => return resp,
                Err(_) => None,
            };
            let phase7_repo = XboxPhase7Repository::new(db.clone());
            let avatar_manifest_map = phase7_repo
                .list_avatar_manifest_b64_map()
                .unwrap_or_default();
            let all_profiles = live_repo.list_profiles().unwrap_or_default();
            let all_peers = lan_repo.list_peers().unwrap_or_default();
            let local_inst_id = lan_repo
                .get_or_init_identity()
                .map(|i| i.installation_id)
                .unwrap_or_else(|_| "local-hub".to_string());

            // 1. Check real Phase 7 Party (up to 8 members) first
            if let Some(ref p) = profile {
                if let Ok(Some(initial_party)) = phase7_repo.get_active_party_for_xuid(&p.xuid) {
                    // Refresh polling member heartbeat and sweep timed-out remote members
                    let _ = phase7_repo.touch_member_heartbeat_and_presence(
                        &p.xuid,
                        None,
                        None,
                        None,
                    );
                    let _ = phase7_repo.sweep_stale_party_members(
                        &initial_party.id,
                        Some(&local_inst_id),
                        PARTY_MEMBER_DISCONNECT_TIMEOUT_SECS,
                        PARTY_MEMBER_PRUNE_TIMEOUT_SECS,
                    );
                    if let Ok(Some(party)) = phase7_repo.get_active_party_for_xuid(&p.xuid) {
                        let invites = phase7_repo.list_party_invites(&p.id).unwrap_or_default();
                        let mp_repo_party = XboxMultiplayerRepository::new(db.clone());
                        let party_xuids: Vec<String> = party
                            .members
                            .iter()
                            .map(|m| m.member_xuid.clone())
                            .collect();
                        let party_sessions_map = mp_repo_party
                            .find_active_sessions_for_xuids(&party_xuids)
                            .unwrap_or_default();
                        let leader_active_session = party_sessions_map
                            .get(&party.leader_xuid.to_ascii_uppercase())
                            .map(XSessionRecord::to_summary_dto);
                        let members: Vec<serde_json::Value> = party
                            .members
                            .iter()
                            .map(|m| {
                                let is_leader = m.role == "leader"
                                    || m.member_xuid.eq_ignore_ascii_case(&party.leader_xuid);
                                let local_match = all_profiles
                                    .iter()
                                    .find(|lp| lp.xuid.eq_ignore_ascii_case(&m.member_xuid));
                                let peer_match = all_peers.iter().find(|peer| {
                                    peer.active_profile_xuid
                                        .eq_ignore_ascii_case(&m.member_xuid)
                                });
                                let eff_presence = if m.connection_state == "disconnected" {
                                    "offline".to_string()
                                } else if !m.presence_state.is_empty() {
                                    m.presence_state.clone()
                                } else if let Some(lp) = local_match {
                                    lp.presence_state.as_str().to_string()
                                } else if let Some(peer) = peer_match {
                                    if peer.is_online {
                                        peer.presence_state.clone()
                                    } else {
                                        "offline".to_string()
                                    }
                                } else {
                                    "online".to_string()
                                };
                                let eff_activity = if !m.presence_activity_text.trim().is_empty() {
                                    m.presence_activity_text.clone()
                                } else if let Some(lp) = local_match {
                                    if !lp.presence_activity_text.trim().is_empty() {
                                        lp.presence_activity_text.clone()
                                    } else {
                                        party.game_title.clone()
                                    }
                                } else if let Some(peer) = peer_match {
                                    if !peer.current_game_title.trim().is_empty() {
                                        peer.current_game_title.clone()
                                    } else {
                                        party.game_title.clone()
                                    }
                                } else {
                                    party.game_title.clone()
                                };
                                let eff_title_id = m
                                    .current_title_id_hex
                                    .clone()
                                    .or_else(|| {
                                        peer_match.and_then(|peer| peer.current_title_id_hex.clone())
                                    })
                                    .or_else(|| party.title_id_hex.clone());
                                let member_joinable = party.joinable
                                    && party.status != "closed"
                                    && m.connection_state == "connected";
                                let avatar_manifest_b64 = avatar_manifest_map
                                    .get(&m.member_xuid.to_ascii_uppercase())
                                    .cloned();
                                let member_active_session = party_sessions_map
                                    .get(&m.member_xuid.to_ascii_uppercase())
                                    .map(XSessionRecord::to_summary_dto);
                                serde_json::json!({
                                    "xuid": m.member_xuid,
                                    "onlineXuid": m.online_xuid,
                                    "gamertag": m.member_gamertag,
                                    "installationId": m.installation_id,
                                    "role": m.role,
                                    "isLeader": is_leader,
                                    "presenceState": eff_presence,
                                    "presenceActivityText": eff_activity,
                                    "currentTitleIdHex": eff_title_id,
                                    "joinable": member_joinable,
                                    "lastSeenAt": m.last_heartbeat_at,
                                    "connectionState": m.connection_state,
                                    "isMuted": m.is_muted,
                                    "isLocal": m.member_xuid.eq_ignore_ascii_case(&p.xuid),
                                    "hasAvatarManifest": avatar_manifest_b64.is_some(),
                                    "avatarManifestB64": avatar_manifest_b64,
                                    "activeSession": member_active_session,
                                })
                            })
                            .collect();
                        return HttpResponse::ok_json(&serde_json::json!({
                            "inParty": true,
                            "partyId": party.id,
                            "sessionId": party.id,
                            "leaderXuid": party.leader_xuid,
                            "leaderGamertag": party.leader_gamertag,
                            "isLeader": party.leader_xuid.eq_ignore_ascii_case(&p.xuid),
                            "titleIdHex": party.title_id_hex,
                            "gameTitle": party.game_title,
                            "joinable": party.joinable,
                            "maxMembers": party.max_members,
                            "memberCount": members.len(),
                            "members": members,
                            "activeSession": leader_active_session,
                            "pendingInvites": invites.into_iter().filter(|i| i.status == "pending").collect::<Vec<_>>(),
                            "openParties": phase7_repo.list_open_parties().unwrap_or_default(),
                            "voiceChatSupported": false,
                            "voiceChatStatus": "unavailable_in_xenia",
                            "officialMicrosoftLive": false,
                        }));
                    }
                }
            }

            // 2. Fallback to open LAN/local sessions for backward compatibility with Phase 6
            let lan_sessions: Vec<_> = lan_repo
                .list_lan_sessions()
                .unwrap_or_default()
                .into_iter()
                .filter(|s| s.status != "closed")
                .collect();
            let local_sessions: Vec<_> = live_repo
                .list_sessions()
                .unwrap_or_default()
                .into_iter()
                .filter(|s| s.status.as_str() != "closed")
                .collect();
            let mut members = Vec::<serde_json::Value>::new();
            let mut active_session_id: Option<String> = None;
            let mut active_game_title = String::new();
            if let Some(s) = lan_sessions.first() {
                active_session_id = Some(s.id.clone());
                active_game_title = s.game_title.clone();
                for p in &s.participants {
                    let is_leader = p.xuid.eq_ignore_ascii_case(&s.host_xuid);
                    let avatar_manifest_b64 = avatar_manifest_map
                        .get(&p.xuid.to_ascii_uppercase())
                        .cloned();
                    members.push(serde_json::json!({
                        "xuid": p.xuid,
                        "onlineXuid": derive_independent_online_xuid(&p.xuid),
                        "gamertag": p.gamertag,
                        "installationId": p.installation_id,
                        "role": if is_leader { "leader" } else { "member" },
                        "isLeader": is_leader,
                        "presenceState": "playing",
                        "presenceActivityText": s.game_title,
                        "currentTitleIdHex": s.title_id_hex,
                        "joinable": s.status != "closed",
                        "lastSeenAt": s.last_heartbeat_at,
                        "connectionState": "connected",
                        "isLocal": profile.as_ref().is_some_and(|lp| lp.xuid.eq_ignore_ascii_case(&p.xuid)),
                        "hasAvatarManifest": avatar_manifest_b64.is_some(),
                        "avatarManifestB64": avatar_manifest_b64,
                    }));
                }
            } else if let Some(s) = local_sessions.first() {
                active_session_id = Some(s.id.clone());
                active_game_title = s.game_title.clone();
                for gt in &s.participants {
                    let pxuid = profile.as_ref().map(|p| p.xuid.clone()).unwrap_or_default();
                    let avatar_manifest_b64 = avatar_manifest_map
                        .get(&pxuid.to_ascii_uppercase())
                        .cloned();
                    members.push(serde_json::json!({
                        "xuid": pxuid,
                        "onlineXuid": profile.as_ref().map(|p| derive_independent_online_xuid(&p.xuid)).unwrap_or_default(),
                        "gamertag": gt,
                        "role": "leader",
                        "isLeader": true,
                        "presenceState": "in_party",
                        "presenceActivityText": s.game_title,
                        "currentTitleIdHex": s.title_id_hex,
                        "joinable": s.status.as_str() != "closed",
                        "lastSeenAt": s.updated_at,
                        "connectionState": "connected",
                        "isLocal": true,
                        "hasAvatarManifest": avatar_manifest_b64.is_some(),
                        "avatarManifestB64": avatar_manifest_b64,
                    }));
                }
            }
            let pending_invites = profile
                .as_ref()
                .map(|p| {
                    phase7_repo
                        .list_party_invites(&p.id)
                        .unwrap_or_default()
                        .into_iter()
                        .filter(|i| i.status == "pending")
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            HttpResponse::ok_json(&serde_json::json!({
                "inParty": !members.is_empty(),
                "partyId": active_session_id,
                "sessionId": active_session_id,
                "gameTitle": active_game_title,
                "maxMembers": MAX_XBOX360_PARTY_MEMBERS,
                "memberCount": members.len(),
                "members": members,
                "pendingInvites": pending_invites,
                "openParties": phase7_repo.list_open_parties().unwrap_or_default(),
                "voiceChatSupported": false,
                "voiceChatStatus": "unavailable_in_xenia",
                "officialMicrosoftLive": false,
            }))
        }

        ("POST", "/api/v1/console/party/create") => {
            let payload: serde_json::Value =
                serde_json::from_slice(&req.body).unwrap_or_else(|_| serde_json::json!({}));
            let xuid_q = payload
                .get("xuid")
                .and_then(|v| v.as_str())
                .map(ToString::to_string)
                .or_else(|| req.query_param("xuid"));
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let phase7_repo = XboxPhase7Repository::new(db.clone());
            let inst_id = lan_repo
                .get_or_init_identity()
                .map(|i| i.installation_id)
                .unwrap_or_else(|_| "local-hub".to_string());
            let game_title = payload
                .get("gameTitle")
                .and_then(|v| v.as_str())
                .unwrap_or("Dashboard Xbox 360 (Metro 17559)")
                .to_string();
            let title_id_hex = payload
                .get("titleIdHex")
                .and_then(|v| v.as_str())
                .map(ToString::to_string);
            let max_members = payload.get("maxMembers").and_then(|v| v.as_i64());
            let joinable = payload
                .get("joinable")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            match phase7_repo.create_party(&CreatePartyInput {
                id: None,
                leader_installation_id: inst_id.clone(),
                leader_xuid: profile.xuid.clone(),
                leader_gamertag: profile.gamertag.clone(),
                title_id_hex: title_id_hex.clone(),
                game_title: game_title.clone(),
                max_members,
                joinable,
            }) {
                Ok(party) => {
                    let _ = phase7_repo.record_beacon_or_activity(&RecordBeaconActivityInput {
                        id: None,
                        profile_id: Some(profile.id.clone()),
                        author_xuid: profile.xuid.clone(),
                        author_gamertag: profile.gamertag.clone(),
                        installation_id: inst_id,
                        kind: "party_created".to_string(),
                        title_id_hex,
                        title_name: game_title,
                        message: format!(
                            "{} criou uma Party (ate {} jogadores)",
                            profile.gamertag, party.max_members
                        ),
                    });
                    if let Some(lan) = lan_bridge {
                        lan.broadcast_party_update_to_paired_peers(&party);
                    }
                    HttpResponse::ok_json(&serde_json::json!({
                        "ok": true,
                        "party": party,
                        "voiceChatSupported": false,
                        "voiceChatStatus": "unavailable_in_xenia",
                    }))
                }
                Err(e) => HttpResponse::error(400, "Bad Request", &e.to_string()),
            }
        }

        ("POST", "/api/v1/console/party/join") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido");
            };
            let party_id = payload
                .get("partyId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let xuid_q = payload
                .get("xuid")
                .and_then(|v| v.as_str())
                .map(ToString::to_string)
                .or_else(|| req.query_param("xuid"));
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let inst_id = lan_repo
                .get_or_init_identity()
                .map(|i| i.installation_id)
                .unwrap_or_else(|_| "local-hub".to_string());
            let phase7_repo = XboxPhase7Repository::new(db.clone());
            let was_connected = phase7_repo
                .get_party_by_id(party_id)
                .ok()
                .flatten()
                .is_some_and(|p| {
                    p.members.iter().any(|m| {
                        m.member_xuid.eq_ignore_ascii_case(&profile.xuid)
                            && m.connection_state == "connected"
                    })
                });
            match phase7_repo.join_party(party_id, &profile.xuid, &profile.gamertag, &inst_id) {
                Ok(party) => {
                    if !was_connected {
                        for m in &party.members {
                            if !m.member_xuid.eq_ignore_ascii_case(&profile.xuid) {
                                let _ = phase7_repo.record_notification(&RecordNotificationInput {
                                    recipient_xuid: m.member_xuid.clone(),
                                    category: "party_join".to_string(),
                                    notify_type: 3,
                                    text: format!("{} entrou no Grupo", profile.gamertag),
                                    party_id: Some(party.id.clone()),
                                    actor_xuid: Some(profile.xuid.clone()),
                                    actor_gamertag: profile.gamertag.clone(),
                                });
                            }
                        }
                    }
                    if let Some(lan) = lan_bridge {
                        lan.broadcast_party_update_to_paired_peers(&party);
                    }
                    HttpResponse::ok_json(&serde_json::json!({ "ok": true, "party": party }))
                }
                Err(e) => HttpResponse::party_action_error(e),
            }
        }

        ("POST", "/api/v1/console/party/leave") => {
            let payload: serde_json::Value =
                serde_json::from_slice(&req.body).unwrap_or_else(|_| serde_json::json!({}));
            let xuid_q = payload
                .get("xuid")
                .and_then(|v| v.as_str())
                .map(ToString::to_string)
                .or_else(|| req.query_param("xuid"));
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let phase7_repo = XboxPhase7Repository::new(db.clone());
            let party_id = payload
                .get("partyId")
                .and_then(|v| v.as_str())
                .map(ToString::to_string)
                .or_else(|| {
                    phase7_repo
                        .get_active_party_for_xuid(&profile.xuid)
                        .ok()
                        .flatten()
                        .map(|p| p.id)
                });
            let Some(pid) = party_id else {
                return HttpResponse::ok_json(&serde_json::json!({ "ok": true, "left": false }));
            };
            let before_party = phase7_repo.get_party_by_id(&pid).ok().flatten();
            match phase7_repo.leave_party(&pid, &profile.xuid) {
                Ok(party) => {
                    let was_leader = before_party
                        .as_ref()
                        .is_some_and(|bp| bp.leader_xuid.eq_ignore_ascii_case(&profile.xuid));
                    for m in &party.members {
                        let _ = phase7_repo.record_notification(&RecordNotificationInput {
                            recipient_xuid: m.member_xuid.clone(),
                            category: "party_leave".to_string(),
                            notify_type: 3,
                            text: format!("{} saiu do Grupo", profile.gamertag),
                            party_id: Some(party.id.clone()),
                            actor_xuid: Some(profile.xuid.clone()),
                            actor_gamertag: profile.gamertag.clone(),
                        });
                    }
                    if was_leader
                        && party.status != "closed"
                        && !party.leader_xuid.eq_ignore_ascii_case(&profile.xuid)
                    {
                        for m in &party.members {
                            let msg = if m.member_xuid.eq_ignore_ascii_case(&party.leader_xuid) {
                                "Você agora é o líder do Grupo".to_string()
                            } else {
                                format!("{} agora é o líder do Grupo", party.leader_gamertag)
                            };
                            let _ = phase7_repo.record_notification(&RecordNotificationInput {
                                recipient_xuid: m.member_xuid.clone(),
                                category: "party_leader_transfer".to_string(),
                                notify_type: 3,
                                text: msg,
                                party_id: Some(party.id.clone()),
                                actor_xuid: Some(party.leader_xuid.clone()),
                                actor_gamertag: party.leader_gamertag.clone(),
                            });
                        }
                    }
                    if let Some(lan) = lan_bridge {
                        if party.status == "closed" {
                            lan.broadcast_party_disband_to_paired_peers(
                                &party.id,
                                &profile.xuid,
                                &profile.gamertag,
                            );
                        } else {
                            lan.broadcast_party_update_to_paired_peers(&party);
                        }
                    }
                    HttpResponse::ok_json(
                        &serde_json::json!({ "ok": true, "left": true, "party": party }),
                    )
                }
                Err(e) => HttpResponse::error(400, "Bad Request", &e.to_string()),
            }
        }

        ("POST", "/api/v1/console/party/disband") => {
            let payload: serde_json::Value =
                serde_json::from_slice(&req.body).unwrap_or_else(|_| serde_json::json!({}));
            let xuid_q = payload
                .get("xuid")
                .and_then(|v| v.as_str())
                .map(ToString::to_string)
                .or_else(|| req.query_param("xuid"));
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let phase7_repo = XboxPhase7Repository::new(db.clone());
            let party_id = payload
                .get("partyId")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
                .or_else(|| {
                    phase7_repo
                        .get_active_party_for_xuid(&profile.xuid)
                        .ok()
                        .flatten()
                        .map(|p| p.id)
                });
            let Some(pid) = party_id else {
                return HttpResponse::error(
                    404,
                    "Not Found",
                    "Nenhum Grupo ativo encontrado para encerrar",
                );
            };
            match phase7_repo.disband_party(&pid, &profile.xuid) {
                Ok((party, prior_members)) => {
                    if let Some(lan) = lan_bridge {
                        lan.broadcast_party_disband_to_paired_peers(
                            &party.id,
                            &profile.xuid,
                            &profile.gamertag,
                        );
                    }
                    let notified_xuids: Vec<String> =
                        prior_members.into_iter().map(|m| m.member_xuid).collect();
                    HttpResponse::ok_json(&serde_json::json!({
                        "ok": true,
                        "disbanded": true,
                        "partyId": party.id,
                        "notifiedCount": notified_xuids.len(),
                        "notifiedMembers": notified_xuids,
                        "party": party,
                    }))
                }
                Err(PartyDisbandError::NotLeader(msg)) => {
                    HttpResponse::error(403, "Forbidden", &msg)
                }
                Err(PartyDisbandError::Domain(DomainError::NotFound(msg))) => {
                    HttpResponse::error(404, "Not Found", &msg)
                }
                Err(PartyDisbandError::Domain(e)) => {
                    HttpResponse::error(400, "Bad Request", &e.to_string())
                }
            }
        }

        ("POST", "/api/v1/console/party/heartbeat") => {
            let payload: serde_json::Value =
                serde_json::from_slice(&req.body).unwrap_or_else(|_| serde_json::json!({}));
            let xuid_q = payload
                .get("xuid")
                .and_then(|v| v.as_str())
                .map(ToString::to_string)
                .or_else(|| req.query_param("xuid"));
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let phase7_repo = XboxPhase7Repository::new(db.clone());
            let party_id = payload
                .get("partyId")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
                .or_else(|| {
                    phase7_repo
                        .get_active_party_for_xuid(&profile.xuid)
                        .ok()
                        .flatten()
                        .map(|p| p.id)
                });
            let Some(pid) = party_id else {
                return HttpResponse::error(404, "Not Found", "Nenhum Grupo ativo encontrado");
            };
            let presence_state = payload.get("presenceState").and_then(|v| v.as_str());
            let activity_text = payload
                .get("presenceActivityText")
                .or_else(|| payload.get("activityText"))
                .and_then(|v| v.as_str());
            let title_id_hex = payload
                .get("currentTitleIdHex")
                .or_else(|| payload.get("titleIdHex"))
                .and_then(|v| v.as_str());
            let disconnect = payload
                .get("disconnect")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let local_inst_id = lan_repo
                .get_or_init_identity()
                .map(|i| i.installation_id)
                .unwrap_or_else(|_| "local-hub".to_string());

            match phase7_repo.heartbeat_party_member(
                &pid,
                &profile.xuid,
                presence_state,
                activity_text,
                title_id_hex,
                disconnect,
            ) {
                Ok(_) => {
                    // Always enforce server-side timeout constants (ignore any client-supplied timeout overrides).
                    let (marked_disc, pruned_cnt) = phase7_repo
                        .sweep_stale_party_members(
                            &pid,
                            Some(&local_inst_id),
                            PARTY_MEMBER_DISCONNECT_TIMEOUT_SECS,
                            PARTY_MEMBER_PRUNE_TIMEOUT_SECS,
                        )
                        .unwrap_or((0, 0));
                    let party = phase7_repo.get_party_by_id(&pid).ok().flatten();
                    if let (Some(lan), Some(ref p_ref)) = (lan_bridge, &party) {
                        lan.broadcast_party_update_to_paired_peers(p_ref);
                    }
                    HttpResponse::ok_json(&serde_json::json!({
                        "ok": true,
                        "partyId": pid,
                        "connectionState": if disconnect { "disconnected" } else { "connected" },
                        "markedDisconnected": marked_disc,
                        "prunedMembers": pruned_cnt,
                        "party": party,
                    }))
                }
                Err(DomainError::NotFound(msg)) => HttpResponse::error(404, "Not Found", &msg),
                Err(e) => HttpResponse::error(400, "Bad Request", &e.to_string()),
            }
        }

        ("POST", "/api/v1/console/party/kick") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido");
            };
            let party_id = payload
                .get("partyId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let target_xuid = payload
                .get("targetXuid")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let xuid_q = payload
                .get("xuid")
                .and_then(|v| v.as_str())
                .map(ToString::to_string)
                .or_else(|| req.query_param("xuid"));
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let phase7_repo = XboxPhase7Repository::new(db.clone());
            let target_gt = phase7_repo
                .get_party_by_id(party_id)
                .ok()
                .flatten()
                .and_then(|p| {
                    p.members
                        .into_iter()
                        .find(|m| m.member_xuid.eq_ignore_ascii_case(target_xuid))
                        .map(|m| m.member_gamertag)
                })
                .unwrap_or_else(|| target_xuid.to_string());
            match phase7_repo.kick_party_member(party_id, &profile.xuid, target_xuid) {
                Ok(party) => {
                    if let Ok(clean_target_xuid) = validate_xbox_xuid(target_xuid) {
                        let _ = phase7_repo.record_notification(&RecordNotificationInput {
                            recipient_xuid: clean_target_xuid,
                            category: "party_kick".to_string(),
                            notify_type: 3,
                            text: format!(
                                "Você foi removido do Grupo por {}",
                                profile.gamertag
                            ),
                            party_id: Some(party.id.clone()),
                            actor_xuid: Some(profile.xuid.clone()),
                            actor_gamertag: profile.gamertag.clone(),
                        });
                    }
                    for m in &party.members {
                        if !m.member_xuid.eq_ignore_ascii_case(&profile.xuid) {
                            let _ = phase7_repo.record_notification(&RecordNotificationInput {
                                recipient_xuid: m.member_xuid.clone(),
                                category: "party_kick".to_string(),
                                notify_type: 3,
                                text: format!("{target_gt} foi removido do Grupo"),
                                party_id: Some(party.id.clone()),
                                actor_xuid: Some(profile.xuid.clone()),
                                actor_gamertag: profile.gamertag.clone(),
                            });
                        }
                    }
                    if let Some(lan) = lan_bridge {
                        lan.broadcast_party_update_to_paired_peers(&party);
                    }
                    HttpResponse::ok_json(&serde_json::json!({ "ok": true, "party": party }))
                }
                Err(e) => HttpResponse::party_action_error(e),
            }
        }

        ("POST", "/api/v1/console/party/transfer-leader") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido");
            };
            let party_id = payload
                .get("partyId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let new_leader_xuid = payload
                .get("newLeaderXuid")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let xuid_q = payload
                .get("xuid")
                .and_then(|v| v.as_str())
                .map(ToString::to_string)
                .or_else(|| req.query_param("xuid"));
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let phase7_repo = XboxPhase7Repository::new(db.clone());
            match phase7_repo.transfer_party_leader(party_id, &profile.xuid, new_leader_xuid) {
                Ok(party) => {
                    for m in &party.members {
                        let text = if m.member_xuid.eq_ignore_ascii_case(&party.leader_xuid) {
                            "Você agora é o líder do Grupo".to_string()
                        } else {
                            format!("{} agora é o líder do Grupo", party.leader_gamertag)
                        };
                        let _ = phase7_repo.record_notification(&RecordNotificationInput {
                            recipient_xuid: m.member_xuid.clone(),
                            category: "party_leader_transfer".to_string(),
                            notify_type: 3,
                            text,
                            party_id: Some(party.id.clone()),
                            actor_xuid: Some(profile.xuid.clone()),
                            actor_gamertag: profile.gamertag.clone(),
                        });
                    }
                    if let Some(lan) = lan_bridge {
                        lan.broadcast_party_update_to_paired_peers(&party);
                    }
                    HttpResponse::ok_json(&serde_json::json!({ "ok": true, "party": party }))
                }
                Err(e) => HttpResponse::party_action_error(e),
            }
        }

        ("POST", "/api/v1/console/party/invite") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido");
            };
            let xuid_q = payload
                .get("xuid")
                .and_then(|v| v.as_str())
                .map(ToString::to_string)
                .or_else(|| req.query_param("xuid"));
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let recipient_gt = payload
                .get("recipientGamertag")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            let recipient_xuid_opt = payload
                .get("recipientXuid")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let phase7_repo = XboxPhase7Repository::new(db.clone());
            let inst_id = lan_repo
                .get_or_init_identity()
                .map(|i| i.installation_id)
                .unwrap_or_else(|_| "local-hub".to_string());
            let party = match phase7_repo.get_active_party_for_xuid(&profile.xuid) {
                Ok(Some(p)) => p,
                _ => match phase7_repo.create_party(&CreatePartyInput {
                    id: None,
                    leader_installation_id: inst_id.clone(),
                    leader_xuid: profile.xuid.clone(),
                    leader_gamertag: profile.gamertag.clone(),
                    title_id_hex: None,
                    game_title: "Dashboard Xbox 360 (Metro 17559)".to_string(),
                    max_members: Some(MAX_XBOX360_PARTY_MEMBERS as i64),
                    joinable: true,
                }) {
                    Ok(p) => p,
                    Err(e) => return HttpResponse::error(400, "Bad Request", &e.to_string()),
                },
            };

            let all_profiles = live_repo.list_profiles().unwrap_or_default();
            let local_target = all_profiles.iter().find(|p| {
                recipient_xuid_opt.is_some_and(|rx| p.xuid.eq_ignore_ascii_case(rx))
                    || (!recipient_gt.is_empty() && p.gamertag.eq_ignore_ascii_case(recipient_gt))
            });
            let remote_peer = if local_target.is_none() {
                lan_repo
                    .list_peers()
                    .unwrap_or_default()
                    .into_iter()
                    .find(|peer| {
                        peer.trust_status == LanTrustStatus::Paired
                            && (recipient_xuid_opt.is_some_and(|rx| {
                                peer.active_profile_xuid.eq_ignore_ascii_case(rx)
                            }) || (!recipient_gt.is_empty()
                                && peer.active_gamertag.eq_ignore_ascii_case(recipient_gt)))
                    })
            } else {
                None
            };
            let target_xuid = local_target
                .map(|p| p.xuid.clone())
                .or_else(|| {
                    remote_peer
                        .as_ref()
                        .map(|peer| peer.active_profile_xuid.clone())
                        .filter(|s| !s.is_empty())
                })
                .or_else(|| recipient_xuid_opt.map(ToString::to_string))
                .unwrap_or_else(|| "E030000000000002".to_string());
            let target_gt = local_target
                .map(|p| p.gamertag.clone())
                .or_else(|| {
                    remote_peer
                        .as_ref()
                        .map(|peer| peer.active_gamertag.clone())
                        .filter(|s| !s.is_empty())
                })
                .unwrap_or_else(|| {
                    if recipient_gt.is_empty() {
                        target_xuid.clone()
                    } else {
                        recipient_gt.to_string()
                    }
                });
            let msg = payload
                .get("message")
                .and_then(|v| v.as_str())
                .unwrap_or("Venha para o meu Grupo no Xbox 360!");

            let invite_id = uuid::Uuid::new_v4().to_string();
            let peer_inst_for_out = remote_peer
                .as_ref()
                .map(|peer| peer.installation_id.as_str())
                .unwrap_or(inst_id.as_str());
            let out_inv = phase7_repo.record_party_invite(
                Some(&invite_id),
                &party.id,
                "outgoing",
                &profile.id,
                peer_inst_for_out,
                &profile.xuid,
                &profile.gamertag,
                &target_xuid,
                &target_gt,
                msg,
            );
            if let Some(lt) = local_target {
                let _ = phase7_repo.record_party_invite(
                    Some(&format!("{invite_id}:in")),
                    &party.id,
                    "incoming",
                    &lt.id,
                    &inst_id,
                    &profile.xuid,
                    &profile.gamertag,
                    &lt.xuid,
                    &lt.gamertag,
                    msg,
                );
                let _ = phase7_repo.record_notification(&RecordNotificationInput {
                    recipient_xuid: lt.xuid.clone(),
                    category: "party_invite".to_string(),
                    notify_type: 4,
                    text: format!("Convite de Grupo de {}", profile.gamertag),
                    party_id: Some(party.id.clone()),
                    actor_xuid: Some(profile.xuid.clone()),
                    actor_gamertag: profile.gamertag.clone(),
                });
            } else if let (Some(peer), Some(lan)) = (&remote_peer, lan_bridge) {
                lan.broadcast_party_invite_to_peer(
                    &peer.installation_id,
                    serde_json::json!({
                        "id": format!("{invite_id}:in"),
                        "partyId": party.id,
                        "senderXuid": profile.xuid,
                        "senderGamertag": profile.gamertag,
                        "message": msg,
                        "party": party,
                    }),
                );
            }
            match out_inv {
                Ok(inv) => HttpResponse::ok_json(
                    &serde_json::json!({ "ok": true, "party": party, "invite": inv }),
                ),
                Err(e) => HttpResponse::error(400, "Bad Request", &e.to_string()),
            }
        }

        ("POST", "/api/v1/console/party/invite/respond") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido");
            };
            let invite_id = payload
                .get("inviteId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let accept = payload
                .get("accept")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let xuid_q = payload
                .get("xuid")
                .and_then(|v| v.as_str())
                .map(ToString::to_string)
                .or_else(|| req.query_param("xuid"));
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let phase7_repo = XboxPhase7Repository::new(db.clone());
            match phase7_repo.respond_party_invite(invite_id, &profile.id, &profile.xuid, accept) {
                Ok(inv) => {
                    let mut party_joined = None;
                    if accept {
                        let inst_id = lan_repo
                            .get_or_init_identity()
                            .map(|i| i.installation_id)
                            .unwrap_or_else(|_| "local-hub".to_string());
                        if let Ok(p) = phase7_repo.join_party(
                            &inv.party_id,
                            &profile.xuid,
                            &profile.gamertag,
                            &inst_id,
                        ) {
                            for m in &p.members {
                                if !m.member_xuid.eq_ignore_ascii_case(&profile.xuid) {
                                    let _ =
                                        phase7_repo.record_notification(&RecordNotificationInput {
                                            recipient_xuid: m.member_xuid.clone(),
                                            category: "party_join".to_string(),
                                            notify_type: 3,
                                            text: format!("{} entrou no Grupo", profile.gamertag),
                                            party_id: Some(p.id.clone()),
                                            actor_xuid: Some(profile.xuid.clone()),
                                            actor_gamertag: profile.gamertag.clone(),
                                        });
                                }
                            }
                            if let Some(lan) = lan_bridge {
                                lan.broadcast_party_update_to_paired_peers(&p);
                            }
                            party_joined = Some(p);
                        }
                    }
                    HttpResponse::ok_json(&serde_json::json!({
                        "ok": true,
                        "invite": inv,
                        "party": party_joined,
                    }))
                }
                Err(e) => HttpResponse::party_action_error(e),
            }
        }

        // =====================================================================
        // Phase 7 — Real 3D Avatar GPD Manifest, Runtime Assets & Inventory
        // =====================================================================
        ("GET", "/api/v1/console/avatar") => {
            let xuid_q = req.query_param("xuid");
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let phase7_repo = XboxPhase7Repository::new(db.clone());
            let mut manifest = phase7_repo.get_avatar_manifest(&profile.id).ok().flatten();
            if let Some(ref mut m) = manifest {
                m.gpd_path = sanitize_avatar_console_path(&m.gpd_path);
            }
            let inventory: Vec<_> = phase7_repo
                .list_avatar_inventory(&profile.id)
                .unwrap_or_default()
                .into_iter()
                .map(|mut item| {
                    item.stfs_path = item
                        .stfs_path
                        .as_deref()
                        .map(sanitize_avatar_console_path)
                        .filter(|s| !s.is_empty());
                    item
                })
                .collect();
            let xenia_root = resolve_xenia_root(db, None);
            let runtime_report = inspect_avatar_runtime_assets(&xenia_root);
            let sanitized_runtime = runtime_report.sanitized_for_console();
            let avatar_style = connected_repo
                .get_or_default_avatar(
                    &profile.id,
                    runtime_report.avatar_asset_pack_present,
                    sanitized_runtime.avatar_editor_path.clone(),
                )
                .ok()
                .map(|mut av| {
                    av.native_avatar_editor_path = av
                        .native_avatar_editor_path
                        .as_deref()
                        .map(sanitize_avatar_console_path)
                        .filter(|s| !s.is_empty());
                    av
                });
            HttpResponse::ok_json(&serde_json::json!({
                "xuid": profile.xuid,
                "gamertag": profile.gamertag,
                "hasBinaryManifest": manifest.is_some(),
                "avatarManifestB64": manifest.as_ref().and_then(|m| avatar_manifest_hex_to_base64(&m.manifest_hex)),
                "binaryManifest": manifest,
                "avatarStyle": avatar_style,
                "inventory": inventory,
                "runtimeAssets": sanitized_runtime,
                "officialMicrosoftLive": false,
            }))
        }

        ("GET", "/api/v1/console/avatar/manifest") => {
            let requested_xuid = req
                .query_param("xuid")
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    authed_profile_id
                        .as_deref()
                        .and_then(|pid| live_repo.get_profile(pid).ok())
                        .or_else(|| resolve_console_profile(&live_repo, None))
                        .map(|p| p.xuid)
                });
            let Some(raw_xuid) = requested_xuid else {
                return HttpResponse::error(
                    404,
                    "Not Found",
                    "Nenhum XUID informado e nenhum perfil ativo encontrado",
                );
            };
            let clean_xuid = match validate_xbox_xuid(&raw_xuid) {
                Ok(x) => x,
                Err(e) => return HttpResponse::error(400, "Bad Request", &e.to_string()),
            };
            let phase7_repo = XboxPhase7Repository::new(db.clone());
            match phase7_repo.get_avatar_manifest_by_xuid(&clean_xuid) {
                Ok(Some(found)) => HttpResponse::ok_json(&serde_json::json!({
                    "ok": true,
                    "xuid": found.xuid,
                    "hasAvatarManifest": true,
                    "avatarManifestB64": found.manifest_b64,
                    "manifestB64": found.manifest_b64,
                    "manifestSha256": found.manifest_sha256,
                    "bodyTypeCode": found.body_type_code,
                    "sizeBytes": X_AVATAR_METADATA_SIZE,
                    "source": found.source,
                    "isRemoteLan": found.is_remote_lan,
                    "peerInstallationId": found.peer_installation_id,
                    "syncedAt": found.synced_at,
                    "updatedAt": found.updated_at,
                    "officialMicrosoftLive": false,
                })),
                Ok(None) => HttpResponse::error(
                    404,
                    "Not Found",
                    "Manifesto de avatar 3D não encontrado para este XUID",
                ),
                Err(e) => HttpResponse::error(400, "Bad Request", &e.to_string()),
            }
        }

        ("GET", "/api/v1/console/avatar/store/catalog") => {
            let xuid_q = req.query_param("xuid");
            let profile = resolve_console_profile(&live_repo, xuid_q.as_deref());
            let phase7_repo = XboxPhase7Repository::new(db.clone());
            let owned_ids: std::collections::HashSet<String> = profile
                .as_ref()
                .map(|p| {
                    phase7_repo
                        .list_avatar_inventory(&p.id)
                        .unwrap_or_default()
                        .into_iter()
                        .map(|i| i.asset_id_hex.to_ascii_uppercase())
                        .collect()
                })
                .unwrap_or_default();
            let xenia_root = resolve_xenia_root(db, None);
            let catalog = build_avatar_store_catalog(&xenia_root);
            let cat_filter = req.query_param("category");
            let items: Vec<serde_json::Value> = catalog
                .into_iter()
                .filter(|it| {
                    cat_filter
                        .as_deref()
                        .is_none_or(|c| c.is_empty() || it.category.eq_ignore_ascii_case(c))
                })
                .map(|it| {
                    let owned = owned_ids.contains(&it.offer_id_hex)
                        || owned_ids.contains(&it.asset_guid.to_ascii_uppercase());
                    let mut v = serde_json::to_value(&it).unwrap_or_default();
                    if let Some(obj) = v.as_object_mut() {
                        obj.insert(
                            "ownedByActiveProfile".into(),
                            serde_json::Value::Bool(owned),
                        );
                    }
                    v
                })
                .collect();
            HttpResponse::ok_json(&serde_json::json!({
                "ok": true,
                "count": items.len(),
                "allFree": true,
                "pricePoints": 0,
                "priceText": "Grátis",
                "items": items,
                "officialMicrosoftLive": false,
            }))
        }

        ("GET", "/api/v1/console/avatar/store/offer") => {
            let offer_hex = req.query_param("offerIdHex").unwrap_or_default();
            let xuid_q = req.query_param("xuid");
            let profile = resolve_console_profile(&live_repo, xuid_q.as_deref());
            let phase7_repo = XboxPhase7Repository::new(db.clone());
            let xenia_root = resolve_xenia_root(db, None);
            let catalog = build_avatar_store_catalog(&xenia_root);
            let Some(item) = find_catalog_item_by_offer(&catalog, &offer_hex) else {
                return HttpResponse::error(404, "Not Found", "Oferta de avatar não encontrada");
            };
            let owned = profile.as_ref().is_some_and(|p| {
                phase7_repo
                    .list_avatar_inventory(&p.id)
                    .unwrap_or_default()
                    .iter()
                    .any(|inv| {
                        inv.asset_id_hex.eq_ignore_ascii_case(&item.offer_id_hex)
                            || inv.asset_id_hex.eq_ignore_ascii_case(&item.asset_guid)
                    })
            });
            HttpResponse::ok_json(&serde_json::json!({
                "ok": true,
                "offerIdHex": item.offer_id_hex,
                "offerGuid": item.offer_guid,
                "assetGuid": item.asset_guid,
                "titleIdHex": item.title_id_hex,
                "name": item.name_pt_br,
                "nameEn": item.name_en,
                "category": item.category,
                "categoryLabel": item.category_label_pt,
                "sourceOrigin": item.source_origin,
                "sourceLabel": item.source_label,
                "pricePoints": 0,
                "priceText": "Grátis",
                "ownedByActiveProfile": owned,
                "officialMicrosoftLive": false,
            }))
        }

        ("POST", "/api/v1/console/avatar/store/acquire") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido");
            };
            let xuid_q = payload
                .get("xuid")
                .and_then(|v| v.as_str())
                .map(ToString::to_string)
                .or_else(|| req.query_param("xuid"));
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let offer_hex = payload
                .get("offerIdHex")
                .or_else(|| payload.get("assetGuid"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let xenia_root = resolve_xenia_root(db, None);
            let catalog = build_avatar_store_catalog(&xenia_root);
            let Some(item) = find_catalog_item_by_offer(&catalog, offer_hex) else {
                return HttpResponse::error(
                    404,
                    "Not Found",
                    "Item não encontrado no catálogo local da Loja de Avatar",
                );
            };

            // If backed by a user-supplied STFS 0x00009000 package in AvatarStorePackages,
            // install it cleanly into hdd/Partition1/Content/0000000000000000/<TitleID>/00009000/
            let mut installed_stfs_path = item.stfs_path.clone();
            if let Some(src_path_str) = &item.stfs_path {
                if let Ok(installed) = import_user_stfs_avatar_package(
                    &xenia_root,
                    std::path::Path::new(src_path_str),
                    true,
                ) {
                    installed_stfs_path = Some(installed.file_path);
                }
            }

            let phase7_repo = XboxPhase7Repository::new(db.clone());
            match phase7_repo.upsert_avatar_inventory_item(&UpsertAvatarItemInput {
                profile_id: profile.id.clone(),
                asset_id_hex: item.offer_id_hex.clone(),
                title_id_hex: item.title_id_hex.clone(),
                category: item.category.clone(),
                subcategory: format!("store_{}", item.store_category_id),
                name: item.name_pt_br.clone(),
                source_origin: item.source_origin.clone(),
                stfs_path: installed_stfs_path.clone(),
                is_equipped: false,
            }) {
                Ok(saved) => {
                    let inst_id = lan_repo
                        .get_or_init_identity()
                        .map(|i| i.installation_id)
                        .unwrap_or_else(|_| "local-hub".to_string());
                    let _ = phase7_repo.record_beacon_or_activity(&RecordBeaconActivityInput {
                        id: None,
                        profile_id: Some(profile.id.clone()),
                        author_xuid: profile.xuid.clone(),
                        author_gamertag: profile.gamertag.clone(),
                        installation_id: inst_id,
                        kind: "avatar_updated".to_string(),
                        title_id_hex: Some(item.title_id_hex.clone()),
                        title_name: "Loja de Avatar".to_string(),
                        message: format!(
                            "{} adquiriu gratuitamente '{}' na Loja de Avatar",
                            profile.gamertag, item.name_pt_br
                        ),
                    });
                    let _ = connected_repo.record_acquisition(&RecordAcquisitionInput {
                        profile_id: profile.id.clone(),
                        item_key: format!("avatar:{}", item.offer_id_hex),
                        marketplace_item_id: None,
                        avatar_offer_id_hex: Some(item.offer_id_hex.clone()),
                        title: item.name_pt_br.clone(),
                        content_type: MarketplaceContentType::AvatarItem,
                        category: item.category_label_pt.clone(),
                        title_id_hex: Some(item.title_id_hex.clone()),
                        media_id_hex: None,
                        acquisition_source: "retail_avatar_editor".to_string(),
                        install_status: "installed".to_string(),
                        installed_path: installed_stfs_path.clone(),
                        sha256_verified: None,
                    });
                    HttpResponse::ok_json(&serde_json::json!({
                        "ok": true,
                        "pricePoints": 0,
                        "priceText": "Grátis",
                        "item": saved,
                        "name": item.name_pt_br,
                        "assetGuid": item.asset_guid,
                        "installedStfsPath": sanitize_console_path(installed_stfs_path.as_deref()),
                        "toast": format!("Adquirido (Grátis): {}", item.name_pt_br),
                        "officialMicrosoftLive": false,
                    }))
                }
                Err(e) => HttpResponse::error(400, "Bad Request", &e.to_string()),
            }
        }

        ("POST", "/api/v1/console/avatar/import-stfs") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido");
            };
            let xuid_q = payload
                .get("xuid")
                .and_then(|v| v.as_str())
                .map(ToString::to_string)
                .or_else(|| req.query_param("xuid"));
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let source_path = payload
                .get("sourcePath")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let install_to_hdd = payload
                .get("installToHdd")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let xenia_root = resolve_xenia_root(db, None);
            let confined_source = match confine_path_to_xenia_root(&xenia_root, source_path) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            match import_user_stfs_avatar_package(&xenia_root, &confined_source, install_to_hdd) {
                Ok(imported) => {
                    let phase7_repo = XboxPhase7Repository::new(db.clone());
                    let _ = phase7_repo.upsert_avatar_inventory_item(&UpsertAvatarItemInput {
                        profile_id: profile.id,
                        asset_id_hex: imported.asset_id_hex.clone(),
                        title_id_hex: imported.title_id_hex.clone(),
                        category: "costume".to_string(),
                        subcategory: "stfs_00009000".to_string(),
                        name: imported.display_name.clone(),
                        source_origin: "local_stfs_9000".to_string(),
                        stfs_path: Some(sanitize_avatar_console_path(&imported.file_path)),
                        is_equipped: false,
                    });
                    HttpResponse::ok_json(&serde_json::json!({
                        "ok": true,
                        "imported": imported.sanitized_for_console(),
                        "officialMicrosoftLive": false,
                    }))
                }
                Err(e) => HttpResponse::error(400, "Bad Request", &e),
            }
        }

        ("POST", "/api/v1/console/avatar/sync-gpd") => {
            let payload: serde_json::Value =
                serde_json::from_slice(&req.body).unwrap_or_else(|_| serde_json::json!({}));
            let xuid_q = payload
                .get("xuid")
                .and_then(|v| v.as_str())
                .map(ToString::to_string)
                .or_else(|| req.query_param("xuid"));
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let phase7_repo = XboxPhase7Repository::new(db.clone());
            let base_xenia_root = resolve_xenia_root(db, None);
            let xenia_root = match payload
                .get("xeniaRoot")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                Some(raw_override) => match confine_path_to_xenia_root(&base_xenia_root, raw_override) {
                    Ok(p) => p,
                    Err(resp) => return resp,
                },
                None => base_xenia_root,
            };
            let runtime_report = inspect_avatar_runtime_assets(&xenia_root);
            let sanitized_runtime = runtime_report.sanitized_for_console();

            // Support direct manifestB64/manifest_b64 (exact 1000 bytes), manifestHex (exact 2000 hex),
            // or reading real FFFE07D1.gpd from Xenia storage.
            let direct_b64 = payload
                .get("manifestB64")
                .or_else(|| payload.get("manifest_b64"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let direct_hex_raw = payload
                .get("manifestHex")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());

            let (manifest_hex, manifest_sha256, body_type_code, gpd_path_str, source) =
                if let Some(b64_str) = direct_b64 {
                    let Some(raw) = domain_decode_base64_bounded(b64_str, X_AVATAR_METADATA_SIZE + 32)
                    else {
                        return HttpResponse::error(
                            400,
                            "Bad Request",
                            "manifestB64 inválido: Base64 malformado ou excede 1000 bytes",
                        );
                    };
                    if raw.len() != X_AVATAR_METADATA_SIZE {
                        return HttpResponse::error(
                            400,
                            "Bad Request",
                            &format!(
                                "manifestB64 inválido: esperado exatamente 1000 bytes (X_AVATAR_METADATA), recebido {} bytes",
                                raw.len()
                            ),
                        );
                    }
                    let sha = crate::domain::xbox_lan::sha256_bytes_hex(&raw).to_ascii_uppercase();
                    let bt = payload
                        .get("bodyTypeCode")
                        .and_then(|v| v.as_i64())
                        .unwrap_or_else(|| (raw[0] & 0x03) as i64);
                    let src = payload
                        .get("source")
                        .and_then(|v| v.as_str())
                        .unwrap_or("retail_avatar_editor")
                        .to_string();
                    (
                        encode_hex_upper_bytes(&raw),
                        sha,
                        bt,
                        payload
                            .get("gpdPath")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                        src,
                    )
                } else if let Some(hex_str) = direct_hex_raw {
                    if hex_str.len() != X_AVATAR_METADATA_SIZE * 2 {
                        return HttpResponse::error(
                            400,
                            "Bad Request",
                            "manifestHex inválido: esperado exatamente 2000 caracteres hexadecimais (1000 bytes)",
                        );
                    }
                    let mut raw = Vec::with_capacity(X_AVATAR_METADATA_SIZE);
                    let mut valid = true;
                    for chunk in hex_str.as_bytes().chunks_exact(2) {
                        if let Ok(b) = std::str::from_utf8(chunk)
                            .ok()
                            .and_then(|s| u8::from_str_radix(s, 16).ok())
                            .ok_or(())
                        {
                            raw.push(b);
                        } else {
                            valid = false;
                            break;
                        }
                    }
                    if !valid || raw.len() != X_AVATAR_METADATA_SIZE {
                        return HttpResponse::error(400, "Bad Request", "manifestHex inválido");
                    }
                    let sha = crate::domain::xbox_lan::sha256_bytes_hex(&raw).to_ascii_uppercase();
                    let bt = payload
                        .get("bodyTypeCode")
                        .and_then(|v| v.as_i64())
                        .unwrap_or(1);
                    let src = payload
                        .get("source")
                        .and_then(|v| v.as_str())
                        .unwrap_or("retail_avatar_editor")
                        .to_string();
                    (
                        hex_str.to_ascii_uppercase(),
                        sha,
                        bt,
                        payload
                            .get("gpdPath")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                        src,
                    )
                } else {
                    let gpd_path = match payload
                        .get("gpdPath")
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        Some(raw_gpd) => match confine_path_to_xenia_root(&xenia_root, raw_gpd) {
                            Ok(p) => Some(p),
                            Err(resp) => return resp,
                        },
                        None => find_profile_dashboard_gpd(&xenia_root, &profile.xuid),
                    };
                    let Some(gp) = gpd_path else {
                        return HttpResponse::ok_json(&serde_json::json!({
                            "ok": true,
                            "synced": false,
                            "reason": "gpd_not_found",
                            "runtimeAssets": sanitized_runtime,
                        }));
                    };
                    let bytes = match std::fs::read(&gp) {
                        Ok(b) => b,
                        Err(e) => {
                            return HttpResponse::error(
                                400,
                                "Bad Request",
                                &format!("falha ao ler FFFE07D1.gpd: {e}"),
                            )
                        }
                    };
                    let sanitized_gpd_str = sanitize_avatar_console_path(&gp.to_string_lossy());
                    match parse_avatar_manifest_from_gpd_bytes(&bytes) {
                        Ok(Some(parsed)) => (
                            parsed.manifest_hex,
                            parsed.manifest_sha256,
                            parsed.body_type_code,
                            sanitized_gpd_str,
                            "gpd_sync".to_string(),
                        ),
                        Ok(None) => {
                            return HttpResponse::ok_json(&serde_json::json!({
                                "ok": true,
                                "synced": false,
                                "reason": "avatar_setting_0x63E83FFF_not_yet_saved",
                                "gpdPath": sanitized_gpd_str,
                                "runtimeAssets": sanitized_runtime,
                            }));
                        }
                        Err(e) => return HttpResponse::error(400, "Bad Request", &e),
                    }
                };

            // Also register any locally discovered STFS 0x00009000 Avatar Items into inventory
            for item in &runtime_report.discovered_stfs_items {
                let _ = phase7_repo.upsert_avatar_inventory_item(&UpsertAvatarItemInput {
                    profile_id: profile.id.clone(),
                    asset_id_hex: item.asset_id_hex.clone(),
                    title_id_hex: item.title_id_hex.clone(),
                    category: "prop".to_string(),
                    subcategory: "stfs_00009000".to_string(),
                    name: item.display_name.clone(),
                    source_origin: "local_stfs_9000".to_string(),
                    stfs_path: Some(sanitize_avatar_console_path(&item.file_path)),
                    is_equipped: false,
                });
            }

            let sanitized_gpd_for_db = sanitize_avatar_console_path(&gpd_path_str);
            match phase7_repo.upsert_avatar_manifest(&UpsertAvatarManifestInput {
                profile_id: profile.id.clone(),
                xuid: profile.xuid.clone(),
                manifest_hex,
                manifest_sha256,
                body_type_code,
                source,
                avatar_asset_pack_sha256: runtime_report.avatar_asset_pack_sha256.clone(),
                gpd_path: sanitized_gpd_for_db,
            }) {
                Ok(saved) => {
                    let inst_id = lan_repo
                        .get_or_init_identity()
                        .map(|i| i.installation_id)
                        .unwrap_or_else(|_| "local-hub".to_string());
                    let _ = phase7_repo.record_beacon_or_activity(&RecordBeaconActivityInput {
                        id: None,
                        profile_id: Some(profile.id.clone()),
                        author_xuid: profile.xuid.clone(),
                        author_gamertag: profile.gamertag.clone(),
                        installation_id: inst_id,
                        kind: "avatar_updated".to_string(),
                        title_id_hex: Some("584D07D1".to_string()),
                        title_name: "Avatar Editor 3D".to_string(),
                        message: format!("{} atualizou seu Avatar 3D Xbox 360", profile.gamertag),
                    });
                    let avatar_manifest_b64 = avatar_manifest_hex_to_base64(&saved.manifest_hex);
                    if let (Some(lan), Some(ref b64)) = (lan_bridge, &avatar_manifest_b64) {
                        lan.broadcast_avatar_manifest_to_paired_peers(
                            &profile.xuid,
                            &profile.gamertag,
                            b64,
                            saved.body_type_code,
                        );
                    }
                    HttpResponse::ok_json(&serde_json::json!({
                        "ok": true,
                        "synced": true,
                        "avatarManifestB64": avatar_manifest_b64,
                        "manifest": saved,
                        "runtimeAssets": sanitized_runtime,
                    }))
                }
                Err(e) => HttpResponse::error(400, "Bad Request", &e.to_string()),
            }
        }

        ("POST", "/api/v1/console/avatar/award") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido");
            };
            let xuid_q = payload
                .get("xuid")
                .and_then(|v| v.as_str())
                .map(ToString::to_string)
                .or_else(|| req.query_param("xuid"));
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let phase7_repo = XboxPhase7Repository::new(db.clone());
            let title_id_hex = payload
                .get("titleIdHex")
                .and_then(|v| v.as_str())
                .unwrap_or("FFFE07DF")
                .to_string();
            let asset_id_hex = payload
                .get("assetIdHex")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let name = payload
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("Avatar Award")
                .to_string();
            let category = payload
                .get("category")
                .and_then(|v| v.as_str())
                .unwrap_or("award")
                .to_string();
            let source_origin = payload
                .get("sourceOrigin")
                .and_then(|v| v.as_str())
                .unwrap_or("game_award")
                .to_string();
            match phase7_repo.upsert_avatar_inventory_item(&UpsertAvatarItemInput {
                profile_id: profile.id,
                asset_id_hex,
                title_id_hex,
                category,
                subcategory: payload
                    .get("subcategory")
                    .and_then(|v| v.as_str())
                    .unwrap_or("general")
                    .to_string(),
                name,
                source_origin,
                stfs_path: payload
                    .get("stfsPath")
                    .and_then(|v| v.as_str())
                    .map(sanitize_avatar_console_path)
                    .filter(|s| !s.is_empty()),
                is_equipped: payload
                    .get("isEquipped")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
            }) {
                Ok(item) => HttpResponse::ok_json(&serde_json::json!({ "ok": true, "item": item })),
                Err(e) => HttpResponse::error(400, "Bad Request", &e.to_string()),
            }
        }

        ("POST", "/api/v1/console/avatar/equip") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido");
            };
            let xuid_q = payload
                .get("xuid")
                .and_then(|v| v.as_str())
                .map(ToString::to_string)
                .or_else(|| req.query_param("xuid"));
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let asset_id_hex = payload
                .get("assetIdHex")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let equipped = payload
                .get("equipped")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let phase7_repo = XboxPhase7Repository::new(db.clone());
            match phase7_repo.equip_avatar_item(&profile.id, asset_id_hex, equipped) {
                Ok(item) => HttpResponse::ok_json(&serde_json::json!({ "ok": true, "item": item })),
                Err(e) => HttpResponse::error(400, "Bad Request", &e.to_string()),
            }
        }

        // =====================================================================
        // Phase 7 — Beacons & Activity Feed (Independent replacement for Guide.Beacons.xex)
        // =====================================================================
        ("GET", "/api/v1/console/beacons") => {
            let phase7_repo = XboxPhase7Repository::new(db.clone());
            let items = phase7_repo
                .list_beacons_and_activity(40)
                .unwrap_or_default();
            let active_beacons: Vec<_> = items
                .iter()
                .filter(|i| i.kind == "beacon" && i.is_active)
                .cloned()
                .collect();
            HttpResponse::ok_json(&serde_json::json!({
                "beacons": active_beacons,
                "activityFeed": items,
                "implementationKind": "independent_universal_live_module",
                "officialMicrosoftLive": false,
            }))
        }

        ("POST", "/api/v1/console/beacons/set") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido");
            };
            let xuid_q = payload
                .get("xuid")
                .and_then(|v| v.as_str())
                .map(ToString::to_string)
                .or_else(|| req.query_param("xuid"));
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let phase7_repo = XboxPhase7Repository::new(db.clone());
            let inst_id = lan_repo
                .get_or_init_identity()
                .map(|i| i.installation_id)
                .unwrap_or_else(|_| "local-hub".to_string());
            let title_id_hex = payload
                .get("titleIdHex")
                .and_then(|v| v.as_str())
                .map(ToString::to_string);
            let title_name = payload
                .get("titleName")
                .and_then(|v| v.as_str())
                .unwrap_or("Xbox 360")
                .to_string();
            let message = payload
                .get("message")
                .and_then(|v| v.as_str())
                .unwrap_or("Quero jogar este titulo na LAN!")
                .to_string();
            match phase7_repo.record_beacon_or_activity(&RecordBeaconActivityInput {
                id: None,
                profile_id: Some(profile.id),
                author_xuid: profile.xuid,
                author_gamertag: profile.gamertag,
                installation_id: inst_id,
                kind: "beacon".to_string(),
                title_id_hex,
                title_name,
                message,
            }) {
                Ok(beacon) => {
                    HttpResponse::ok_json(&serde_json::json!({ "ok": true, "beacon": beacon }))
                }
                Err(e) => HttpResponse::error(400, "Bad Request", &e.to_string()),
            }
        }

        ("POST", "/api/v1/console/beacons/clear") => {
            let payload: serde_json::Value =
                serde_json::from_slice(&req.body).unwrap_or_else(|_| serde_json::json!({}));
            let xuid_q = payload
                .get("xuid")
                .and_then(|v| v.as_str())
                .map(ToString::to_string)
                .or_else(|| req.query_param("xuid"));
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let phase7_repo = XboxPhase7Repository::new(db.clone());
            match phase7_repo.clear_active_beacons(&profile.xuid) {
                Ok(cleared) => {
                    HttpResponse::ok_json(&serde_json::json!({ "ok": true, "cleared": cleared }))
                }
                Err(e) => HttpResponse::error(400, "Bad Request", &e.to_string()),
            }
        }

        // =====================================================================
        // Phase 7 — Friends Block / Unblock (Parte 10.1)
        // =====================================================================
        ("GET", "/api/v1/console/friends/blocked") => {
            let xuid_q = req.query_param("xuid");
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let phase7_repo = XboxPhase7Repository::new(db.clone());
            let blocked = phase7_repo
                .list_blocked_users(&profile.id)
                .unwrap_or_default();
            HttpResponse::ok_json(&serde_json::json!({ "xuid": profile.xuid, "blocked": blocked }))
        }

        ("POST", "/api/v1/console/friends/block") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido");
            };
            let xuid_q = payload
                .get("xuid")
                .and_then(|v| v.as_str())
                .map(ToString::to_string)
                .or_else(|| req.query_param("xuid"));
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let target_xuid = payload
                .get("targetXuid")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let target_gt = payload
                .get("targetGamertag")
                .and_then(|v| v.as_str())
                .unwrap_or(target_xuid);
            let reason = payload.get("reason").and_then(|v| v.as_str()).unwrap_or("");
            let phase7_repo = XboxPhase7Repository::new(db.clone());
            match phase7_repo.block_user(&profile.id, target_xuid, target_gt, reason) {
                Ok(rec) => {
                    HttpResponse::ok_json(&serde_json::json!({ "ok": true, "blocked": rec }))
                }
                Err(e) => HttpResponse::error(400, "Bad Request", &e.to_string()),
            }
        }

        ("POST", "/api/v1/console/friends/unblock") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido");
            };
            let xuid_q = payload
                .get("xuid")
                .and_then(|v| v.as_str())
                .map(ToString::to_string)
                .or_else(|| req.query_param("xuid"));
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let target_xuid = payload
                .get("targetXuid")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let phase7_repo = XboxPhase7Repository::new(db.clone());
            match phase7_repo.unblock_user(&profile.id, target_xuid) {
                Ok(unblocked) => HttpResponse::ok_json(
                    &serde_json::json!({ "ok": true, "unblocked": unblocked }),
                ),
                Err(e) => HttpResponse::error(400, "Bad Request", &e.to_string()),
            }
        }

        // =====================================================================
        // ETAPA 3 — Universal Live Multiplayer: Game Sessions, Matchmaking,
        //           Transport Confirmation & Game Invites
        // =====================================================================
        ("POST", "/api/v1/console/xsession/create") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido");
            };
            let xuid_q = payload
                .get("xuid")
                .and_then(|v| v.as_str())
                .map(ToString::to_string)
                .or_else(|| req.query_param("xuid"));
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let inst = lan_repo.get_or_init_identity().ok();
            let inst_id = inst
                .as_ref()
                .map(|i| i.installation_id.clone())
                .unwrap_or_else(|| "local-hub".to_string());
            let default_sl_port = inst.as_ref().map(|i| i.system_link_port).unwrap_or(3074);
            let default_lan_ip = inst
                .as_ref()
                .map(|i| i.local_lan_ip.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "127.0.0.1".to_string());

            let title_id_hex = payload
                .get("titleIdHex")
                .or_else(|| payload.get("titleId"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_ascii_uppercase);
            let game_title = payload
                .get("gameTitle")
                .and_then(|v| v.as_str())
                .unwrap_or("Xbox 360 Match")
                .to_string();
            if game_title.chars().count() > 128 {
                return HttpResponse::error(
                    400,
                    "Bad Request",
                    "gameTitle excede o limite de 128 caracteres",
                );
            }
            let game_version = payload
                .get("gameVersion")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let privacy_mode = payload
                .get("privacyMode")
                .and_then(|v| v.as_str())
                .unwrap_or("friends_only")
                .to_string();
            let initial_lifecycle_state = payload
                .get("lifecycleState")
                .and_then(|v| v.as_str())
                .map(ToString::to_string);
            let flags = payload.get("flags").and_then(|v| v.as_i64()).unwrap_or(0);
            let max_players_hint = payload
                .get("maxPlayers")
                .and_then(|v| v.as_i64())
                .unwrap_or(8)
                .clamp(2, 16);
            let max_public_slots = payload
                .get("maxPublicSlots")
                .and_then(|v| v.as_i64())
                .unwrap_or(max_players_hint)
                .clamp(0, 16);
            let max_private_slots = payload
                .get("maxPrivateSlots")
                .and_then(|v| v.as_i64())
                .unwrap_or(0)
                .clamp(0, 16);
            let allow_join_in_progress = payload
                .get("allowJoinInProgress")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let allow_invites = payload
                .get("allowInvites")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let allow_friends_join = payload
                .get("allowFriendsJoin")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let xnkid_hex = payload
                .get("xnkidHex")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_ascii_uppercase();
            let xnkey_hex = payload
                .get("xnkeyHex")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_ascii_uppercase();
            let host_ip = payload
                .get("hostLanIp")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
                .unwrap_or(default_lan_ip);
            let host_public_ip = payload
                .get("hostPublicIp")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let sl_port = payload
                .get("systemLinkPort")
                .and_then(|v| v.as_u64())
                .map(|p| p as u16)
                .filter(|&p| p > 0)
                .unwrap_or(default_sl_port);
            let qos_port = payload
                .get("qosPort")
                .and_then(|v| v.as_u64())
                .map(|p| p as u16)
                .filter(|&p| p > 0)
                .unwrap_or(sl_port);
            let net_cfg = load_universal_live_network_config(db);
            let cfg_pub_relay = Some(net_cfg.public_relay_endpoint.trim())
                .filter(|s| !s.is_empty());
            let relay_endpoint = payload
                .get("relayEndpoint")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
                .or_else(|| {
                    server.resolve_relay_endpoint(cfg_pub_relay, None, Some(&host_ip), true)
                })
                .unwrap_or_default();
            let qos_payload_hex = payload
                .get("qosPayloadHex")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if qos_payload_hex.len() > 2048 {
                return HttpResponse::error(
                    400,
                    "Bad Request",
                    "qosPayloadHex excede o limite de 2048 caracteres",
                );
            }
            let properties_json = payload
                .get("properties")
                .map(|v| v.to_string())
                .or_else(|| {
                    payload
                        .get("propertiesJson")
                        .and_then(|v| v.as_str())
                        .map(ToString::to_string)
                })
                .unwrap_or_else(|| "{}".to_string());
            if properties_json.len() > 16_384 {
                return HttpResponse::error(
                    400,
                    "Bad Request",
                    "properties excede o limite de 16384 bytes",
                );
            }
            let contexts_json = payload
                .get("contexts")
                .map(|v| v.to_string())
                .or_else(|| {
                    payload
                        .get("contextsJson")
                        .and_then(|v| v.as_str())
                        .map(ToString::to_string)
                })
                .unwrap_or_else(|| "{}".to_string());
            if contexts_json.len() > 16_384 {
                return HttpResponse::error(
                    400,
                    "Bad Request",
                    "contexts excede o limite de 16384 bytes",
                );
            }
            let sid = payload
                .get("sessionId")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);
            let session_mode = payload
                .get("sessionMode")
                .and_then(|v| v.as_str())
                .unwrap_or("system_link_lan")
                .to_string();

            let mp_repo = XboxMultiplayerRepository::new(db.clone());
            match mp_repo.create_xsession(CreateXSessionInput {
                id: sid,
                host_installation_id: inst_id,
                host_xuid: profile.xuid,
                host_gamertag: profile.gamertag,
                title_id_hex,
                game_title,
                game_version,
                session_mode,
                initial_lifecycle_state,
                privacy_mode,
                flags,
                max_public_slots,
                max_private_slots,
                allow_join_in_progress,
                allow_invites,
                allow_friends_join,
                xnkid_hex,
                xnkey_hex,
                host_lan_ip: host_ip,
                host_public_ip,
                system_link_port: sl_port,
                qos_port,
                relay_endpoint,
                qos_payload_hex,
                properties_json,
                contexts_json,
            }) {
                Ok(sess) => {
                    if let Some(lb) = lan_bridge {
                        lb.broadcast_xsession_to_paired_peers(&sess);
                    }
                    HttpResponse::ok_json(&serde_json::json!({
                        "ok": true,
                        "session": sess,
                        "officialMicrosoftLive": false,
                    }))
                }
                Err(e) => HttpResponse::multiplayer_error(e),
            }
        }

        ("POST", "/api/v1/console/xsession/state") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido");
            };
            let actor = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                payload.get("xuid").and_then(|v| v.as_str()),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let key = payload
                .get("sessionId")
                .or_else(|| payload.get("xnkidHex"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let target_str = payload
                .get("lifecycleState")
                .or_else(|| payload.get("status"))
                .and_then(|v| v.as_str())
                .unwrap_or("joinable");
            let Ok(target) = XSessionLifecycleState::parse(target_str) else {
                return HttpResponse::error(400, "Bad Request", "Estado de sessão inválido");
            };
            let mp_repo = XboxMultiplayerRepository::new(db.clone());
            match mp_repo.transition_xsession_state(&actor.xuid, key, target) {
                Ok(updated) => {
                    if let Some(lb) = lan_bridge {
                        lb.broadcast_xsession_to_paired_peers(&updated);
                    }
                    HttpResponse::ok_json(&serde_json::json!({
                        "ok": true,
                        "session": updated,
                    }))
                }
                Err(e) => HttpResponse::multiplayer_error(e),
            }
        }

        ("POST", "/api/v1/console/xsession/modify") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido");
            };
            let actor = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                payload.get("xuid").and_then(|v| v.as_str()),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let game_title = payload
                .get("gameTitle")
                .and_then(|v| v.as_str())
                .map(ToString::to_string);
            if game_title.as_deref().is_some_and(|s| s.chars().count() > 128) {
                return HttpResponse::error(
                    400,
                    "Bad Request",
                    "gameTitle excede o limite de 128 caracteres",
                );
            }
            let qos_payload_hex = payload
                .get("qosPayloadHex")
                .and_then(|v| v.as_str())
                .map(ToString::to_string);
            if qos_payload_hex.as_deref().is_some_and(|s| s.len() > 2048) {
                return HttpResponse::error(
                    400,
                    "Bad Request",
                    "qosPayloadHex excede o limite de 2048 caracteres",
                );
            }
            let properties_json = payload.get("properties").map(|v| v.to_string());
            if properties_json.as_deref().is_some_and(|s| s.len() > 16_384) {
                return HttpResponse::error(
                    400,
                    "Bad Request",
                    "properties excede o limite de 16384 bytes",
                );
            }
            let contexts_json = payload.get("contexts").map(|v| v.to_string());
            if contexts_json.as_deref().is_some_and(|s| s.len() > 16_384) {
                return HttpResponse::error(
                    400,
                    "Bad Request",
                    "contexts excede o limite de 16384 bytes",
                );
            }
            let key = payload
                .get("sessionId")
                .or_else(|| payload.get("xnkidHex"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let mp_repo = XboxMultiplayerRepository::new(db.clone());
            match mp_repo.modify_xsession(
                &actor.xuid,
                ModifyXSessionInput {
                    session_id_or_xnkid: key,
                    game_title,
                    game_version: payload
                        .get("gameVersion")
                        .and_then(|v| v.as_str())
                        .map(ToString::to_string),
                    privacy_mode: payload
                        .get("privacyMode")
                        .and_then(|v| v.as_str())
                        .map(ToString::to_string),
                    max_public_slots: payload
                        .get("maxPublicSlots")
                        .or_else(|| payload.get("maxPlayers"))
                        .and_then(|v| v.as_i64()),
                    max_private_slots: payload.get("maxPrivateSlots").and_then(|v| v.as_i64()),
                    allow_join_in_progress: payload
                        .get("allowJoinInProgress")
                        .and_then(|v| v.as_bool()),
                    allow_invites: payload.get("allowInvites").and_then(|v| v.as_bool()),
                    allow_friends_join: payload.get("allowFriendsJoin").and_then(|v| v.as_bool()),
                    flags: payload.get("flags").and_then(|v| v.as_i64()),
                    qos_payload_hex,
                    properties_json,
                    contexts_json,
                    relay_endpoint: payload
                        .get("relayEndpoint")
                        .and_then(|v| v.as_str())
                        .map(ToString::to_string),
                    host_public_ip: payload
                        .get("hostPublicIp")
                        .and_then(|v| v.as_str())
                        .map(ToString::to_string),
                },
            ) {
                Ok(updated) => {
                    if let Some(lb) = lan_bridge {
                        lb.broadcast_xsession_to_paired_peers(&updated);
                    }
                    HttpResponse::ok_json(&serde_json::json!({ "ok": true, "session": updated }))
                }
                Err(e) => HttpResponse::multiplayer_error(e),
            }
        }

        ("POST", "/api/v1/console/xsession/start") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido");
            };
            let actor = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                payload.get("xuid").and_then(|v| v.as_str()),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let key = payload
                .get("sessionId")
                .or_else(|| payload.get("xnkidHex"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let mp_repo = XboxMultiplayerRepository::new(db.clone());
            match mp_repo.transition_xsession_state(&actor.xuid, key, XSessionLifecycleState::InGame) {
                Ok(updated) => {
                    if let Some(lb) = lan_bridge {
                        lb.broadcast_xsession_to_paired_peers(&updated);
                    }
                    HttpResponse::ok_json(&serde_json::json!({ "ok": true, "session": updated }))
                }
                Err(e) => HttpResponse::multiplayer_error(e),
            }
        }

        ("POST", "/api/v1/console/xsession/end") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido");
            };
            let actor = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                payload.get("xuid").and_then(|v| v.as_str()),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let key = payload
                .get("sessionId")
                .or_else(|| payload.get("xnkidHex"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let target = if payload
                .get("close")
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
            {
                XSessionLifecycleState::Closing
            } else {
                XSessionLifecycleState::Joinable
            };
            let mp_repo = XboxMultiplayerRepository::new(db.clone());
            match mp_repo.transition_xsession_state(&actor.xuid, key, target) {
                Ok(updated) => {
                    if let Some(lb) = lan_bridge {
                        lb.broadcast_xsession_to_paired_peers(&updated);
                    }
                    HttpResponse::ok_json(&serde_json::json!({ "ok": true, "session": updated }))
                }
                Err(e) => HttpResponse::multiplayer_error(e),
            }
        }

        ("POST", "/api/v1/console/xsession/heartbeat") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido");
            };
            let actor = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                payload.get("xuid").and_then(|v| v.as_str()),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let key = payload
                .get("sessionId")
                .or_else(|| payload.get("xnkidHex"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let mp_repo = XboxMultiplayerRepository::new(db.clone());
            match mp_repo.heartbeat_xsession(&actor.xuid, key) {
                Ok(updated) => {
                    if let Some(lb) = lan_bridge {
                        lb.broadcast_xsession_to_paired_peers(&updated);
                    }
                    HttpResponse::ok_json(&serde_json::json!({ "ok": true, "session": updated }))
                }
                Err(e) => HttpResponse::multiplayer_error(e),
            }
        }

        ("POST", "/api/v1/console/xsession/delete") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido");
            };
            let actor = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                payload.get("xuid").and_then(|v| v.as_str()),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let key = payload
                .get("sessionId")
                .or_else(|| payload.get("xnkidHex"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let mp_repo = XboxMultiplayerRepository::new(db.clone());
            match mp_repo.transition_xsession_state(&actor.xuid, key, XSessionLifecycleState::Closed) {
                Ok(updated) => {
                    if let Some(lb) = lan_bridge {
                        lb.broadcast_xsession_to_paired_peers(&updated);
                    }
                    HttpResponse::ok_json(&serde_json::json!({
                        "ok": true,
                        "deleted": true,
                        "session": updated,
                    }))
                }
                Err(e) => HttpResponse::multiplayer_error(e),
            }
        }

        ("POST", "/api/v1/console/xsession/migrate-host") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido");
            };
            let actor = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                payload.get("xuid").and_then(|v| v.as_str()),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let key = payload
                .get("sessionId")
                .or_else(|| payload.get("xnkidHex"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let new_host_xuid = payload
                .get("newHostXuid")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let new_host_gt = payload
                .get("newHostGamertag")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let new_inst = payload
                .get("newHostInstallationId")
                .and_then(|v| v.as_str());
            let new_ip = payload.get("newHostLanIp").and_then(|v| v.as_str());
            let new_port = payload
                .get("newSystemLinkPort")
                .and_then(|v| v.as_u64())
                .map(|p| p as u16);
            let new_relay = payload.get("newRelayEndpoint").and_then(|v| v.as_str());
            let mp_repo = XboxMultiplayerRepository::new(db.clone());
            match mp_repo.migrate_host(
                &actor.xuid,
                key,
                new_host_xuid,
                new_host_gt,
                new_inst,
                new_ip,
                new_port,
                new_relay,
            ) {
                Ok(updated) => {
                    if let Some(lb) = lan_bridge {
                        lb.broadcast_xsession_to_paired_peers(&updated);
                    }
                    HttpResponse::ok_json(&serde_json::json!({ "ok": true, "session": updated }))
                }
                Err(e) => HttpResponse::multiplayer_error(e),
            }
        }

        ("POST", "/api/v1/console/xsession/join") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido");
            };
            let key = payload
                .get("sessionId")
                .or_else(|| payload.get("xnkidHex"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let xuid_q = payload
                .get("xuid")
                .and_then(|v| v.as_str())
                .map(ToString::to_string)
                .or_else(|| req.query_param("xuid"));
            let local_profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let joiner_xuid = local_profile.xuid.clone();
            let joiner_gt = payload
                .get("gamertag")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
                .unwrap_or_else(|| local_profile.gamertag.clone());
            let inst_id = lan_repo
                .get_or_init_identity()
                .map(|i| i.installation_id)
                .unwrap_or_else(|_| "local-hub".to_string());
            let client_game_version = payload
                .get("gameVersion")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let preferred_slot_type = payload
                .get("slotType")
                .and_then(|v| v.as_str())
                .unwrap_or("public")
                .to_string();

            let mp_repo = XboxMultiplayerRepository::new(db.clone());
            let mut is_friend = false;
            if let Ok(Some(target_sess)) = mp_repo.get_xsession(&key) {
                is_friend = live_repo
                    .list_friends(&local_profile.id)
                    .unwrap_or_default()
                    .iter()
                    .any(|f| f.friend_xuid.eq_ignore_ascii_case(&target_sess.host_xuid));
                if !is_friend {
                    if let Ok(Some(host_prof)) =
                        live_repo.get_profile_by_xuid(&target_sess.host_xuid)
                    {
                        is_friend = live_repo
                            .list_friends(&host_prof.id)
                            .unwrap_or_default()
                            .iter()
                            .any(|f| f.friend_xuid.eq_ignore_ascii_case(&joiner_xuid));
                    }
                }
            }

            match mp_repo.join_xsession(JoinXSessionInput {
                session_id_or_xnkid: key,
                xuid: joiner_xuid.clone(),
                gamertag: joiner_gt,
                installation_id: inst_id,
                client_game_version,
                preferred_slot_type,
                is_friend,
            }) {
                Ok(updated) => {
                    let p_state = updated
                        .participants
                        .iter()
                        .find(|p| p.xuid.eq_ignore_ascii_case(&joiner_xuid))
                        .map(|p| p.join_state.clone())
                        .unwrap_or_else(|| "joining".to_string());
                    if let Some(lb) = lan_bridge {
                        lb.broadcast_xsession_to_paired_peers(&updated);
                    }
                    HttpResponse::ok_json(&serde_json::json!({
                        "ok": true,
                        "joinState": p_state,
                        "session": updated,
                    }))
                }
                Err(e) => HttpResponse::multiplayer_error(e),
            }
        }

        ("POST", "/api/v1/console/xsession/leave") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido");
            };
            let actor = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                None,
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let key = payload
                .get("sessionId")
                .or_else(|| payload.get("xnkidHex"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let xuid_q = payload
                .get("xuid")
                .and_then(|v| v.as_str())
                .map(ToString::to_string)
                .or_else(|| req.query_param("xuid"));
            let leaver_xuid = xuid_q
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| actor.xuid.clone());
            let mp_repo = XboxMultiplayerRepository::new(db.clone());
            if !actor.xuid.eq_ignore_ascii_case(&leaver_xuid) {
                let is_session_host = mp_repo
                    .get_xsession(key)
                    .ok()
                    .flatten()
                    .is_some_and(|s| s.host_xuid.eq_ignore_ascii_case(&actor.xuid));
                if !is_session_host {
                    return HttpResponse::error(
                        403,
                        "Forbidden",
                        "Apenas o próprio jogador ou o host da XSession pode remover este participante",
                    );
                }
            }
            match mp_repo.leave_xsession(key, &leaver_xuid) {
                Ok(updated) => {
                    if let Some(lb) = lan_bridge {
                        lb.broadcast_xsession_to_paired_peers(&updated);
                    }
                    HttpResponse::ok_json(&serde_json::json!({ "ok": true, "session": updated }))
                }
                Err(e) => HttpResponse::multiplayer_error(MultiplayerRuleError::from(e)),
            }
        }

        ("POST", "/api/v1/console/xsession/transport-confirm") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido");
            };
            let actor = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                None,
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let key = payload
                .get("xnkidHex")
                .or_else(|| payload.get("sessionId"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let xuid = payload
                .get("xuid")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
                .unwrap_or_else(|| actor.xuid.clone());
            let packets_rx = payload
                .get("packetsRx")
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            let packets_tx = payload
                .get("packetsTx")
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            let host_confirmed = payload
                .get("hostConfirmed")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let mp_repo = XboxMultiplayerRepository::new(db.clone());
            let Some(existing_sess) = mp_repo.get_xsession(key).ok().flatten() else {
                return HttpResponse::error(404, "Not Found", "XSession não encontrada");
            };
            let is_session_host = existing_sess.host_xuid.eq_ignore_ascii_case(&actor.xuid);
            if host_confirmed && !is_session_host {
                return HttpResponse::multiplayer_error(MultiplayerRuleError::PrivacyDenied {
                    code: "HOST_ONLY",
                    message: "Apenas o host da XSession pode confirmar transporte como host"
                        .to_string(),
                });
            }
            if !is_session_host && !actor.xuid.eq_ignore_ascii_case(&xuid) {
                return HttpResponse::error(
                    403,
                    "Forbidden",
                    "token Bearer autenticado não pode confirmar transporte para outro jogador",
                );
            }
            match mp_repo.confirm_transport(key, &xuid, packets_rx, packets_tx, host_confirmed) {
                Ok((updated_session, participant)) => {
                    if let Some(lb) = lan_bridge {
                        lb.broadcast_xsession_to_paired_peers(&updated_session);
                    }
                    HttpResponse::ok_json(&serde_json::json!({
                        "ok": true,
                        "joinState": participant.join_state,
                        "participant": participant,
                        "session": updated_session,
                    }))
                }
                Err(e) => HttpResponse::multiplayer_error(MultiplayerRuleError::from(e)),
            }
        }

        ("GET", "/api/v1/console/xsession/details") => {
            let key = req
                .query_param("xnkid")
                .or_else(|| req.query_param("xnkidHex"))
                .or_else(|| req.query_param("sessionId"))
                .unwrap_or_default();
            let mp_repo = XboxMultiplayerRepository::new(db.clone());
            match mp_repo.get_xsession(&key) {
                Ok(Some(sess)) => {
                    let connectivity = sess.connectivity_info();
                    let joinable = sess.compute_joinable();
                    HttpResponse::ok_json(&serde_json::json!({
                        "ok": true,
                        "session": sess,
                        "connectivity": connectivity,
                        "participants": sess.participants,
                        "joinable": joinable,
                        "officialMicrosoftLive": false,
                    }))
                }
                Ok(None) => HttpResponse::error(404, "Not Found", "XSession não encontrada"),
                Err(e) => HttpResponse::error(400, "Bad Request", &e.to_string()),
            }
        }

        ("GET", "/api/v1/console/xsession/search") => {
            let title_filter = req
                .query_param("titleId")
                .or_else(|| req.query_param("titleIdHex"))
                .map(|s| s.trim().to_ascii_uppercase())
                .filter(|s| !s.is_empty());
            let game_version = req
                .query_param("gameVersion")
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let xnkids: Vec<String> = req
                .query_param("xnkids")
                .map(|raw| {
                    raw.split(',')
                        .map(|s| s.trim().to_ascii_uppercase())
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            let friends_only = req
                .query_param("friendsOnly")
                .is_some_and(|v| v.eq_ignore_ascii_case("true") || v == "1");
            let open_only = req
                .query_param("openOnly")
                .is_some_and(|v| v.eq_ignore_ascii_case("true") || v == "1");
            let privacy = req
                .query_param("privacy")
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let xuid_q = req.query_param("xuid");
            let caller_profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => Some(p),
                Err(resp) if authed_profile_id.is_some() => return resp,
                Err(_) => None,
            };
            let caller_xuid = caller_profile.as_ref().map(|p| p.xuid.clone());
            let mut friend_xuids = std::collections::HashSet::new();
            if let Some(ref prof) = caller_profile {
                friend_xuids.insert(prof.xuid.to_ascii_uppercase());
                for f in live_repo.list_friends(&prof.id).unwrap_or_default() {
                    friend_xuids.insert(f.friend_xuid.to_ascii_uppercase());
                }
            }

            let mp_repo = XboxMultiplayerRepository::new(db.clone());
            let sessions = mp_repo
                .search_xsessions(&SearchXSessionsQuery {
                    title_id_hex: title_filter,
                    game_version,
                    xnkids,
                    friends_only,
                    open_only,
                    caller_xuid,
                    friend_xuids,
                    privacy,
                })
                .unwrap_or_default();
            HttpResponse::ok_json(&serde_json::json!({
                "ok": true,
                "count": sessions.len(),
                "sessions": sessions,
                "officialMicrosoftLive": false,
            }))
        }

        // =====================================================================
        // ETAPA 3 — Native Xbox 360 Game Invites (`XINVITE_INFO` + LAN Sync)
        // =====================================================================
        ("POST", "/api/v1/console/invites/send") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido");
            };
            let xuid_q = payload
                .get("xuid")
                .and_then(|v| v.as_str())
                .map(ToString::to_string)
                .or_else(|| req.query_param("xuid"));
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let mp_repo = XboxMultiplayerRepository::new(db.clone());
            let session_key = payload
                .get("sessionId")
                .or_else(|| payload.get("xnkidHex"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let session_opt = if let Some(sk) = session_key {
                mp_repo.get_xsession(sk).ok().flatten()
            } else {
                mp_repo
                    .find_active_sessions_for_xuids(std::slice::from_ref(&profile.xuid))
                    .ok()
                    .and_then(|mut map| map.remove(&profile.xuid.to_ascii_uppercase()))
            };
            let Some(session) = session_opt else {
                return HttpResponse::error(
                    404,
                    "Not Found",
                    "Nenhuma XSession ativa encontrada para enviar convite",
                );
            };
            let sender_is_member = session.host_xuid.eq_ignore_ascii_case(&profile.xuid)
                || session.participants.iter().any(|p| {
                    p.xuid.eq_ignore_ascii_case(&profile.xuid)
                        && XSessionParticipantState::parse(&p.join_state)
                            .is_ok_and(XSessionParticipantState::occupies_slot)
                });
            if !sender_is_member {
                return HttpResponse::multiplayer_error(MultiplayerRuleError::PrivacyDenied {
                    code: "FORBIDDEN",
                    message: "Apenas o host ou participantes ativos da XSession podem enviar convites"
                        .to_string(),
                });
            }
            if XSessionLifecycleState::parse(&session.lifecycle_state)
                .unwrap_or(XSessionLifecycleState::Closed)
                .is_terminal()
            {
                return HttpResponse::multiplayer_error(MultiplayerRuleError::SessionClosed {
                    code: "SESSION_CLOSED",
                    message: "Sessão já encerrada".to_string(),
                });
            }
            if !session.allow_invites {
                return HttpResponse::multiplayer_error(MultiplayerRuleError::PrivacyDenied {
                    code: "INVITES_DISABLED",
                    message: "Convites desativados para esta sessão".to_string(),
                });
            }

            let message_text = payload
                .get("messageText")
                .or_else(|| payload.get("message"))
                .and_then(|v| v.as_str())
                .unwrap_or("Convite para jogar")
                .to_string();
            let party_wide = payload
                .get("partyWide")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);

            let friends = live_repo.list_friends(&profile.id).unwrap_or_default();
            let all_profiles = live_repo.list_profiles().unwrap_or_default();
            let all_peers = lan_repo.list_peers().unwrap_or_default();
            let phase7_repo_inv = XboxPhase7Repository::new(db.clone());

            // (recipient_xuid, recipient_gamertag, optional peer_installation_id)
            let mut recipients: Vec<(String, String, Option<String>)> = Vec::new();
            if party_wide {
                if let Ok(Some(party)) = phase7_repo_inv.get_active_party_for_xuid(&profile.xuid) {
                    for m in &party.members {
                        if !m.member_xuid.eq_ignore_ascii_case(&profile.xuid)
                            && m.connection_state == "connected"
                        {
                            let peer_inst = all_peers
                                .iter()
                                .find(|peer| {
                                    peer.installation_id == m.installation_id
                                        || peer
                                            .active_profile_xuid
                                            .eq_ignore_ascii_case(&m.member_xuid)
                                })
                                .map(|peer| peer.installation_id.clone());
                            recipients.push((
                                m.member_xuid.clone(),
                                m.member_gamertag.clone(),
                                peer_inst,
                            ));
                        }
                    }
                }
            } else {
                let rec_xuid_raw = payload
                    .get("recipientXuid")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                let rec_gt_raw = payload
                    .get("recipientGamertag")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty());

                if let Some(rx) = rec_xuid_raw {
                    let matched_friend = friends
                        .iter()
                        .find(|f| f.friend_xuid.eq_ignore_ascii_case(rx));
                    let matched_peer = all_peers
                        .iter()
                        .find(|p| p.active_profile_xuid.eq_ignore_ascii_case(rx));
                    let matched_local = all_profiles
                        .iter()
                        .find(|p| p.xuid.eq_ignore_ascii_case(rx));
                    let gt = rec_gt_raw
                        .map(ToString::to_string)
                        .or_else(|| matched_friend.map(|f| f.friend_gamertag.clone()))
                        .or_else(|| matched_peer.map(|p| p.active_gamertag.clone()))
                        .or_else(|| matched_local.map(|p| p.gamertag.clone()))
                        .unwrap_or_else(|| "Player360".to_string());
                    let peer_inst = matched_friend
                        .and_then(|f| f.notes.strip_prefix("lan_peer:").map(str::to_string))
                        .or_else(|| matched_peer.map(|p| p.installation_id.clone()));
                    recipients.push((rx.to_ascii_uppercase(), gt, peer_inst));
                } else if let Some(rgt) = rec_gt_raw {
                    if let Some(f) = friends
                        .iter()
                        .find(|f| f.friend_gamertag.eq_ignore_ascii_case(rgt))
                    {
                        let peer_inst = f.notes.strip_prefix("lan_peer:").map(str::to_string);
                        recipients.push((
                            f.friend_xuid.clone(),
                            f.friend_gamertag.clone(),
                            peer_inst,
                        ));
                    } else if let Some(p) = all_peers
                        .iter()
                        .find(|p| p.active_gamertag.eq_ignore_ascii_case(rgt))
                    {
                        recipients.push((
                            p.active_profile_xuid.clone(),
                            p.active_gamertag.clone(),
                            Some(p.installation_id.clone()),
                        ));
                    } else if let Some(lp) = all_profiles
                        .iter()
                        .find(|p| p.gamertag.eq_ignore_ascii_case(rgt))
                    {
                        recipients.push((lp.xuid.clone(), lp.gamertag.clone(), None));
                    }
                }
            }

            if recipients.is_empty() {
                return HttpResponse::error(
                    400,
                    "Bad Request",
                    "Nenhum destinatário válido encontrado para o convite de jogo",
                );
            }

            // Reject self-invites and respect bidirectional block lists.
            let mut filtered_recipients = Vec::with_capacity(recipients.len());
            for (rec_xuid, rec_gt, peer_inst_opt) in recipients {
                if rec_xuid.eq_ignore_ascii_case(&profile.xuid) {
                    if !party_wide {
                        return HttpResponse::error(
                            400,
                            "Bad Request",
                            "Não é permitido enviar convite de jogo para si mesmo",
                        );
                    }
                    continue;
                }
                let sender_blocked = phase7_repo_inv
                    .is_user_blocked(&profile.id, &rec_xuid)
                    .unwrap_or(false);
                let recipient_blocked = all_profiles
                    .iter()
                    .find(|p| p.xuid.eq_ignore_ascii_case(&rec_xuid))
                    .is_some_and(|rp| {
                        phase7_repo_inv
                            .is_user_blocked(&rp.id, &profile.xuid)
                            .unwrap_or(false)
                    });
                if sender_blocked || recipient_blocked {
                    if !party_wide {
                        return HttpResponse::error(
                            403,
                            "Forbidden",
                            "Não é possível enviar convite de jogo devido às configurações de bloqueio",
                        );
                    }
                    continue;
                }
                filtered_recipients.push((rec_xuid, rec_gt, peer_inst_opt));
            }
            if filtered_recipients.is_empty() {
                return HttpResponse::error(
                    400,
                    "Bad Request",
                    "Nenhum destinatário elegível encontrado para o convite de jogo",
                );
            }

            let mut created_invites = Vec::new();
            for (rec_xuid, rec_gt, peer_inst_opt) in filtered_recipients {
                let inv = match mp_repo.create_game_invite(CreateGameInviteInput {
                    id: None,
                    session_id: session.id.clone(),
                    title_id_hex: session.title_id_hex.clone().unwrap_or_default(),
                    game_title: session.game_title.clone(),
                    game_version: session.game_version.clone(),
                    sender_xuid: profile.xuid.clone(),
                    sender_gamertag: profile.gamertag.clone(),
                    recipient_xuid: rec_xuid.clone(),
                    recipient_gamertag: rec_gt.clone(),
                    xnkid_hex: session.xnkid_hex.clone(),
                    xnkey_hex: session.xnkey_hex.clone(),
                    host_lan_ip: session.host_lan_ip.clone(),
                    host_system_link_port: session.system_link_port,
                    relay_endpoint: session.relay_endpoint.clone(),
                    message_text: message_text.clone(),
                    ttl_secs: payload.get("ttlSecs").and_then(|v| v.as_i64()),
                }) {
                    Ok(i) => i,
                    Err(e) => return HttpResponse::error(400, "Bad Request", &e.to_string()),
                };

                // Persist native notification in `xbox_live_notifications`
                let _ = phase7_repo_inv.record_notification(&RecordNotificationInput {
                    recipient_xuid: inv.recipient_xuid.clone(),
                    category: "game_invite".to_string(),
                    notify_type: 3,
                    text: format!(
                        "Convite de jogo de {}: {}",
                        profile.gamertag, session.game_title
                    ),
                    party_id: Some(session.id.clone()),
                    actor_xuid: Some(profile.xuid.clone()),
                    actor_gamertag: profile.gamertag.clone(),
                });

                // Push over 4-factor HMAC LAN sync when paired peers exist
                if let Some(lb) = lan_bridge {
                    lb.broadcast_game_invite_to_peer(
                        peer_inst_opt.as_deref(),
                        &inv.recipient_xuid,
                        serde_json::json!({
                            "invite": inv,
                            "session": session,
                        }),
                    );
                }

                created_invites.push(inv);
            }

            let first_invite = created_invites.first().cloned();
            HttpResponse::ok_json(&serde_json::json!({
                "ok": true,
                "invite": first_invite,
                "invites": created_invites,
                "sentCount": created_invites.len(),
                "partyWide": party_wide,
                "officialMicrosoftLive": false,
            }))
        }

        ("GET", "/api/v1/console/invites") => {
            let xuid_q = req.query_param("xuid");
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let mp_repo = XboxMultiplayerRepository::new(db.clone());
            let (incoming, outgoing) = mp_repo
                .list_game_invites_for_xuid(&profile.xuid)
                .unwrap_or_default();
            let pending_count = incoming.iter().filter(|i| i.status == "pending").count();
            HttpResponse::ok_json(&serde_json::json!({
                "ok": true,
                "xuid": profile.xuid,
                "pendingCount": pending_count,
                "invites": incoming,
                "incoming": incoming,
                "outgoing": outgoing,
                "officialMicrosoftLive": false,
            }))
        }

        ("POST", "/api/v1/console/invites/respond") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(400, "Bad Request", "JSON inválido");
            };
            let invite_id = payload
                .get("inviteId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let xuid_q = payload
                .get("xuid")
                .and_then(|v| v.as_str())
                .map(ToString::to_string)
                .or_else(|| req.query_param("xuid"));
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let action = payload
                .get("action")
                .and_then(|v| v.as_str())
                .map(ToString::to_string)
                .or_else(|| {
                    payload.get("accept").and_then(|v| v.as_bool()).map(|a| {
                        if a {
                            "accept".to_string()
                        } else {
                            "decline".to_string()
                        }
                    })
                })
                .unwrap_or_else(|| "accept".to_string());
            let client_game_version = payload
                .get("gameVersion")
                .or_else(|| payload.get("clientGameVersion"))
                .and_then(|v| v.as_str());
            let inst_id = lan_repo
                .get_or_init_identity()
                .map(|i| i.installation_id)
                .unwrap_or_else(|_| "local-hub".to_string());

            let mp_repo = XboxMultiplayerRepository::new(db.clone());
            match mp_repo.respond_game_invite(
                invite_id,
                &profile.xuid,
                &profile.gamertag,
                &inst_id,
                &action,
                client_game_version,
            ) {
                Ok(RespondGameInviteOutcome::Accepted {
                    invite,
                    invite_info,
                    session,
                }) => {
                    if let Some(lb) = lan_bridge {
                        lb.broadcast_xsession_to_paired_peers(&session);
                    }
                    HttpResponse::ok_json(&serde_json::json!({
                        "ok": true,
                        "action": "accept",
                        "invite": invite,
                        "inviteInfo": invite_info,
                        "session": session,
                        "officialMicrosoftLive": false,
                    }))
                }
                Ok(RespondGameInviteOutcome::Declined { invite }) => {
                    HttpResponse::ok_json(&serde_json::json!({
                        "ok": true,
                        "action": "decline",
                        "invite": invite,
                    }))
                }
                Ok(RespondGameInviteOutcome::Cancelled { invite }) => {
                    HttpResponse::ok_json(&serde_json::json!({
                        "ok": true,
                        "action": "cancel",
                        "invite": invite,
                    }))
                }
                Ok(RespondGameInviteOutcome::Expired { invite }) => HttpResponse::json(
                    410,
                    "Gone",
                    &serde_json::json!({
                        "ok": false,
                        "code": "INVITE_EXPIRED",
                        "error": "Convite de jogo expirado",
                        "invite": invite,
                    }),
                ),
                Ok(RespondGameInviteOutcome::HostDisconnected { invite }) => HttpResponse::json(
                    410,
                    "Gone",
                    &serde_json::json!({
                        "ok": false,
                        "code": "HOST_DISCONNECTED",
                        "error": "O host desconectou ou encerrou a sessão",
                        "invite": invite,
                    }),
                ),
                Ok(RespondGameInviteOutcome::SessionFull { invite }) => HttpResponse::json(
                    409,
                    "Conflict",
                    &serde_json::json!({
                        "ok": false,
                        "code": "SESSION_FULL",
                        "error": "A sessão está lotada",
                        "invite": invite,
                    }),
                ),
                Ok(RespondGameInviteOutcome::VersionMismatch {
                    invite,
                    host_version,
                    client_version,
                }) => HttpResponse::json(
                    409,
                    "Conflict",
                    &serde_json::json!({
                        "ok": false,
                        "code": "VERSION_MISMATCH",
                        "error": format!(
                            "Versão incompatível: host '{}' vs cliente '{}'",
                            host_version, client_version
                        ),
                        "hostVersion": host_version,
                        "clientVersion": client_version,
                        "invite": invite,
                    }),
                ),
                Ok(RespondGameInviteOutcome::NotPending { invite }) => HttpResponse::json(
                    409,
                    "Conflict",
                    &serde_json::json!({
                        "ok": false,
                        "code": "INVITE_NOT_PENDING",
                        "error": format!(
                            "Convite de jogo não está mais pendente (estado atual: {})",
                            invite.status
                        ),
                        "invite": invite,
                    }),
                ),
                Err(e) => HttpResponse::multiplayer_error(e),
            }
        }

        ("GET", "/api/v1/console/presence/friends") => {
            let xuid_q = req.query_param("xuid");
            let profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                xuid_q.as_deref(),
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
            };
            let friends = live_repo.list_friends(&profile.id).unwrap_or_default();
            let entries: Vec<serde_json::Value> = friends
                .iter()
                .map(|f| {
                    serde_json::json!({
                        "xuid": f.friend_xuid,
                        "onlineXuid": derive_independent_online_xuid(&f.friend_xuid),
                        "gamertag": f.friend_gamertag,
                        "gamerscore": f.gamerscore,
                        "presenceState": f.presence_state,
                        "isOnline": f.presence_state.as_str() != "offline",
                        "currentActivity": f.current_activity,
                    })
                })
                .collect();
            HttpResponse::ok_json(&serde_json::json!({
                "xuid": profile.xuid,
                "onlineXuid": derive_independent_online_xuid(&profile.xuid),
                "friends": entries,
                "officialMicrosoftLive": false,
            }))
        }

        // =====================================================================
        // Universal Live Network Diagnostics, Field-Test & Cross-PC Config
        // =====================================================================
        ("GET", "/api/v1/console/network/diagnostics") => {
            let report = run_network_diagnostics(db, server.relay_port(), None);
            HttpResponse::ok_json(&serde_json::to_value(report).unwrap_or_default())
        }

        ("POST", "/api/v1/console/network/field-test") => {
            let report = run_network_field_test(db, server.relay_port(), None);
            HttpResponse::ok_json(&serde_json::to_value(report).unwrap_or_default())
        }

        ("GET", "/api/v1/console/network/config") => {
            let cfg = load_universal_live_network_config(db);
            HttpResponse::ok_json(&serde_json::json!({
                "ok": true,
                "publicRelayEndpoint": cfg.public_relay_endpoint,
                "publicHubEndpoint": cfg.public_hub_endpoint,
                "connectivityMode": cfg.connectivity_mode,
                "config": cfg,
                "officialMicrosoftLive": false,
            }))
        }

        ("POST", "/api/v1/console/network/config") => {
            let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
                return HttpResponse::error(
                    400,
                    "Bad Request",
                    "JSON inválido para configuração de rede Universal Live",
                );
            };
            let current = load_universal_live_network_config(db);
            let next_cfg = UniversalLiveNetworkConfig {
                public_relay_endpoint: payload
                    .get("publicRelayEndpoint")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string)
                    .unwrap_or(current.public_relay_endpoint),
                public_hub_endpoint: payload
                    .get("publicHubEndpoint")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string)
                    .unwrap_or(current.public_hub_endpoint),
                connectivity_mode: payload
                    .get("connectivityMode")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string)
                    .unwrap_or(current.connectivity_mode),
            };
            match save_universal_live_network_config(db, &next_cfg) {
                Ok(saved) => HttpResponse::ok_json(&serde_json::json!({
                    "ok": true,
                    "publicRelayEndpoint": saved.public_relay_endpoint,
                    "publicHubEndpoint": saved.public_hub_endpoint,
                    "connectivityMode": saved.connectivity_mode,
                    "config": saved,
                    "officialMicrosoftLive": false,
                })),
                Err(DomainError::Validation(msg)) => {
                    HttpResponse::error(400, "Bad Request", &msg)
                }
                Err(err) => HttpResponse::internal_error("save_network_config", err),
            }
        }

        ("POST", "/api/v1/console/network-audit") => {
            let Ok(event) = serde_json::from_slice::<NetworkIsolationAuditEvent>(&req.body) else {
                return HttpResponse::error(
                    400,
                    "Bad Request",
                    "JSON inválido para auditoria de isolamento de rede",
                );
            };
            let cls = if event.classification.trim().is_empty() {
                "blocked_microsoft"
            } else {
                event.classification.trim()
            };
            if cls.starts_with("blocked") {
                server
                    .external_blocked_count
                    .fetch_add(1, Ordering::Relaxed);
            } else if cls.starts_with("redirected") {
                server
                    .redirected_requests_count
                    .fetch_add(1, Ordering::Relaxed);
            }
            let detail = format!(
                "[{}] mod={} api={} host='{}' path='{}' -> {} ({})",
                cls,
                event.module,
                event.api,
                event.destination_host,
                event.destination_path,
                event.outcome,
                event.detail
            );
            let _ = connected_repo.record_network_log(
                NetworkLayerKind::XeniaProcess,
                "ISOLATION",
                &format!("{} {}", event.api, event.destination_host),
                Some(if cls.starts_with("blocked") { 403 } else { 200 }),
                Some(0),
                cls,
                &detail,
            );
            HttpResponse::ok_json(&serde_json::json!({
                "ok": true,
                "recorded": true,
                "classification": cls,
                "externalServicesBlockedCount": server.external_blocked_count.load(Ordering::Relaxed),
                "redirectedRequestsCount": server.redirected_requests_count.load(Ordering::Relaxed),
                "officialMicrosoftContacted": false,
            }))
        }

        ("GET", "/api/v1/console/network-audit") => {
            let logs = connected_repo.list_network_logs(60).unwrap_or_default();
            let audit_logs: Vec<_> = logs
                .into_iter()
                .filter(|l| {
                    l.method == "ISOLATION"
                        || l.endpoint.starts_with("/api/v1/universal-live/")
                        || l.endpoint == "/api/v1/console/xhttp-log"
                })
                .collect();
            HttpResponse::ok_json(&serde_json::json!({
                "officialMicrosoftLive": false,
                "externalServicesBlockedCount": server.external_blocked_count.load(Ordering::Relaxed),
                "redirectedRequestsCount": server.redirected_requests_count.load(Ordering::Relaxed),
                "events": audit_logs,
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
            server
                .external_blocked_count
                .fetch_add(1, Ordering::Relaxed);
            let detail = format!(
                "[blocked_microsoft] api=NetDll_XHttpConnect host='{host}' path='{url_path}' -> bloqueado localmente (zero trafego Microsoft)"
            );
            let _ = connected_repo.record_network_log(
                NetworkLayerKind::XeniaProcess,
                "ISOLATION",
                &format!("NetDll_XHttpConnect {host}"),
                Some(403),
                Some(0),
                "blocked_microsoft",
                &detail,
            );
            HttpResponse::ok_json(&serde_json::json!({
                "ok": true,
                "interceptedHost": host,
                "interceptedPath": url_path,
                "redirectedToLocalHub": true,
                "officialMicrosoftContacted": false,
                "externalServicesBlockedCount": server.external_blocked_count.load(Ordering::Relaxed),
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
                .and_then(|v| {
                    v.strip_prefix("Bearer ")
                        .or_else(|| v.strip_prefix("bearer "))
                })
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
                Err(err) => HttpResponse::internal_error("auth_verify", err),
            }
        }

        ("GET", "/api/v1/profiles") => match live_repo.list_profiles() {
            Ok(profiles) => HttpResponse::ok_json(&serde_json::json!({ "profiles": profiles })),
            Err(err) => HttpResponse::internal_error("list_profiles", err),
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
            let Some(a_id) = resolve(&a_key) else {
                return HttpResponse::error(
                    404,
                    "Not Found",
                    "perfil 'a' para comparação não encontrado",
                );
            };
            if let Some(b_id) = resolve(&b_key) {
                match connected_repo.compare_profile_achievements(&a_id, &b_id) {
                    Ok(cmp) => {
                        HttpResponse::ok_json(&serde_json::to_value(cmp).unwrap_or_default())
                    }
                    Err(err) => HttpResponse::internal_error("compare_achievements_local", err),
                }
            } else {
                let ach_repo = XboxAchievementsRepository::new(db.clone());
                match ach_repo.compare_profile_with_target(&a_id, &b_key) {
                    Ok(dto) => HttpResponse::ok_json(
                        &serde_json::to_value(dto.comparison).unwrap_or_default(),
                    ),
                    Err(DomainError::NotFound(msg)) => HttpResponse::error(404, "Not Found", &msg),
                    Err(err) => HttpResponse::internal_error("compare_achievements_target", err),
                }
            }
        }

        ("GET", "/api/v1/marketplace/catalog") => {
            let active_id = live_repo.get_active_profile().ok().flatten().map(|p| p.id);
            match connected_repo.list_marketplace_items(active_id.as_deref(), None, None) {
                Ok(items) => HttpResponse::ok_json(&serde_json::json!({ "items": items })),
                Err(err) => HttpResponse::internal_error("marketplace_catalog", err),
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
                return HttpResponse::error(
                    400,
                    "Bad Request",
                    "JSON inválido para POST /sessions",
                );
            };
            let game_title = payload
                .get("gameTitle")
                .or_else(|| payload.get("title"))
                .and_then(|v| v.as_str())
                .unwrap_or("Sessão Xenia Netplay")
                .to_string();
            let host_xuid = payload.get("hostXuid").and_then(|v| v.as_str());
            let host_profile = match resolve_authenticated_profile(
                &live_repo,
                authed_profile_id.as_deref(),
                host_xuid,
            ) {
                Ok(p) => p,
                Err(resp) => return resp,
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
        _ => {
            let phase7_repo = XboxPhase7Repository::new(db.clone());
            dispatch_dynamic_route(
                req,
                db,
                &live_repo,
                &connected_repo,
                &lan_repo,
                &phase7_repo,
                server,
                console_auth_verified,
                authed_profile_id.as_deref(),
                marketplace_bridge,
            )
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn dispatch_dynamic_route(
    req: &ParsedRequest,
    db: &DatabaseManager,
    live_repo: &XboxLiveRepository,
    connected_repo: &XboxConnectedRepository,
    lan_repo: &XboxLanRepository,
    phase7_repo: &XboxPhase7Repository,
    server: &ServerInner,
    console_auth_verified: bool,
    authed_profile_id: Option<&str>,
    marketplace_bridge: Option<&dyn XboxMarketplaceBridge>,
) -> HttpResponse {
    // =========================================================================
    // Phase C Dynamic Console Marketplace & Active Downloads Control Routes
    // =========================================================================
    let port = server.addr.port();
    if req.method == "GET" {
        if let Some(raw_key) = req.path.strip_prefix("/api/v1/console/marketplace/item/") {
            let key = raw_key.trim_matches('/');
            if key.is_empty() || key.contains("..") || key.contains('/') || key.contains('\\') {
                return HttpResponse::error(400, "Bad Request", "identificador de item inválido");
            }
            let xuid_q = req.query_param("xuid");
            let profile = resolve_console_profile(live_repo, xuid_q.as_deref());
            let pid = profile.as_ref().map(|p| p.id.as_str());
            let found = connected_repo
                .get_marketplace_item(key, pid)
                .ok()
                .or_else(|| {
                    connected_repo
                        .get_marketplace_item_by_slug(key, pid)
                        .ok()
                        .flatten()
                });
            let Some(item) = found else {
                return HttpResponse::error(404, "Not Found", "item do catálogo não encontrado");
            };
            let active_dl = pid
                .and_then(|p| connected_repo.find_active_download(p, &item.id).ok().flatten())
                .map(|d| download_to_console_json(&d));
            return HttpResponse::ok_json(&serde_json::json!({
                "ok": true,
                "item": marketplace_item_to_console_json(&item, port),
                "activeDownload": active_dl,
                "officialMicrosoftLive": false,
            }));
        }

        if let Some(raw_tid) = req.path.strip_prefix("/api/v1/console/marketplace/title/") {
            let tid_clean = raw_tid.trim_matches('/');
            let Ok(valid_tid) = validate_xbox_title_id(tid_clean) else {
                return HttpResponse::error(400, "Bad Request", "Title ID deve ter 8 caracteres hex");
            };
            let xuid_q = req.query_param("xuid");
            let profile = resolve_console_profile(live_repo, xuid_q.as_deref());
            let pid = profile.as_ref().map(|p| p.id.as_str());
            let items: Vec<serde_json::Value> = connected_repo
                .list_marketplace_items_for_title(pid, &valid_tid)
                .unwrap_or_default()
                .iter()
                .map(|it| marketplace_item_to_console_json(it, port))
                .collect();
            let installed: Vec<serde_json::Value> = connected_repo
                .list_installed_packages(Some(&valid_tid))
                .unwrap_or_default()
                .into_iter()
                .map(|p| {
                    serde_json::json!({
                        "id": p.id,
                        "titleIdHex": p.title_id_hex,
                        "mediaIdHex": p.media_id_hex,
                        "contentIdHex": p.content_id_hex,
                        "stfsContentTypeHex": p.stfs_content_type_hex,
                        "displayName": p.display_name,
                        "originalFilename": p.original_filename,
                        "installedPath": sanitize_console_path(Some(&p.installed_path)),
                        "signatureKind": p.signature_kind,
                        "recognitionStatus": p.recognition_status,
                        "recognitionDetail": p.recognition_detail,
                    })
                })
                .collect();
            let xenia_root = resolve_xenia_root(db, None);
            let avatar_items: Vec<serde_json::Value> = build_avatar_store_catalog(&xenia_root)
                .into_iter()
                .filter(|a| a.title_id_hex.eq_ignore_ascii_case(&valid_tid))
                .map(|a| {
                    serde_json::json!({
                        "offerIdHex": a.offer_id_hex,
                        "assetGuid": a.asset_guid,
                        "name": a.name_pt_br,
                        "category": a.category,
                        "pricePoints": 0,
                        "priceText": "Grátis",
                    })
                })
                .collect();
            return HttpResponse::ok_json(&serde_json::json!({
                "ok": true,
                "titleIdHex": valid_tid,
                "marketplaceItems": items,
                "installedPackages": installed,
                "avatarItems": avatar_items,
                "officialMicrosoftLive": false,
            }));
        }
    }

    if req.method == "POST" {
        if let Some(rest) = req.path.strip_prefix("/api/v1/console/downloads/") {
            let parts: Vec<&str> = rest.trim_matches('/').split('/').collect();
            if parts.len() == 2 {
                let download_id = parts[0];
                let action = parts[1];
                if download_id.is_empty()
                    || download_id.contains("..")
                    || download_id.contains('\\')
                {
                    return HttpResponse::error(400, "Bad Request", "downloadId inválido");
                }
                let Ok(dl) = connected_repo.get_download(download_id) else {
                    return HttpResponse::error(404, "Not Found", "download não encontrado");
                };
                if let Some(auth_pid) = authed_profile_id {
                    if auth_pid != dl.profile_id {
                        return HttpResponse::error(
                            403,
                            "Forbidden",
                            "token Bearer autenticado não pertence ao dono deste download",
                        );
                    }
                }
                let Some(mkt) = marketplace_bridge else {
                    return HttpResponse::error(
                        503,
                        "Service Unavailable",
                        "gerenciador de downloads do Hub não inicializado",
                    );
                };
                let res = match action {
                    "pause" => mkt.pause_download(download_id),
                    "resume" => mkt.resume_download(download_id),
                    "cancel" => mkt.cancel_download(download_id),
                    "install" => mkt.install_download(download_id),
                    _ => {
                        return HttpResponse::error(
                            404,
                            "Not Found",
                            "ação de download desconhecida",
                        );
                    }
                };
                return match res {
                    Ok(updated) => HttpResponse::ok_json(&serde_json::json!({
                        "ok": true,
                        "action": action,
                        "download": download_to_console_json(&updated),
                        "toast": format!("{}: {}", updated.stage_label_pt, updated.title),
                    })),
                    Err(err) => HttpResponse::error(400, "Bad Request", &err.to_string()),
                };
            }
        }
    }
    // =========================================================================
    // Retail 17559 AvatarEditor.xex Avatar Marketplace (Catalog.asmx / history.asmx)
    // Accepts BOTH GET and POST (both direct and via /api/v1/universal-live/proxy/...)
    // Strictly local 127.0.0.1 — ALL items $0 / Grátis!
    // =========================================================================
    let normalized_path = req
        .path
        .strip_prefix("/api/v1/universal-live/proxy")
        .unwrap_or(req.path.as_str());
    let norm_lower = normalized_path.to_ascii_lowercase();
    if matches!(req.method.as_str(), "GET" | "POST" | "HEAD")
        && (norm_lower == "/catalog/catalog.asmx/query" || norm_lower == "/xbos/history.asmx/query")
    {
        server
            .redirected_requests_count
            .fetch_add(1, Ordering::Relaxed);
        let head_only = req.method == "HEAD";
        let xenia_root = resolve_xenia_root(db, None);
        let catalog = build_avatar_store_catalog(&xenia_root);
        let body_str = String::from_utf8_lossy(&req.body);
        let params = parse_xbox_catalog_params(&req.query, &body_str);
        if norm_lower == "/xbos/history.asmx/query" {
            let inventory = resolve_console_profile(live_repo, None)
                .map(|p| phase7_repo.list_avatar_inventory(&p.id).unwrap_or_default())
                .unwrap_or_default();
            return HttpResponse::xml(build_purchase_history_xml(&inventory, &catalog), head_only);
        }
        return HttpResponse::xml(
            build_catalog_query_xml(server.addr.port(), &params, &catalog),
            head_only,
        );
    }

    if matches!(req.method.as_str(), "GET" | "HEAD") {
        let head_only = req.method == "HEAD";

        // Retail 17559 AvatarEditor.xex + xam.xex avatar item icons & 3D .acp/.bin previews
        if norm_lower.starts_with("/global/t.") && norm_lower.contains("/avataritem/") {
            let xenia_root = resolve_xenia_root(db, None);
            let parts: Vec<&str> = normalized_path.split('/').collect();
            let guid_key = parts.get(4).copied().unwrap_or("popular");
            let png = render_avatar_store_artwork_png(&xenia_root, guid_key);
            return HttpResponse::png(png, head_only);
        }

        // =====================================================================
        // Phase 6 & Avatar Store: Universal Live EPIX Manifests & Assets
        // Strictly local 127.0.0.1 — feeds real SQLite state directly to dash.xex
        // and AvatarEditor.xex!
        // =====================================================================
        if let Some(rest) = req.path.strip_prefix("/api/v1/universal-live/") {
            server
                .redirected_requests_count
                .fetch_add(1, Ordering::Relaxed);
            let clean = rest.trim_matches('/');

            // Avatar Storefront EPIX XML (`avatarmarketplace.xml`) & artwork PNGs
            if let Some(store_rest) = clean.strip_prefix("avatar-store/") {
                if let Some(img_name) = store_rest.strip_prefix("img/") {
                    let xenia_root = resolve_xenia_root(db, None);
                    let png = render_avatar_store_artwork_png(&xenia_root, img_name);
                    return HttpResponse::png(png, head_only);
                }
                let locale = store_rest.split('/').next().unwrap_or("pt-BR");
                return HttpResponse::xml(
                    build_avatar_storefront_manifest_xml(server.addr.port(), locale),
                    head_only,
                );
            }

            // Live 3D Avatar preview binaries: `/avatar-assets/<tid>/avataritems/<guid>.acp`
            if let Some(av_rest) = clean.strip_prefix("avatar-assets/") {
                let xenia_root = resolve_xenia_root(db, None);
                let file_seg = av_rest.rsplit('/').next().unwrap_or("");
                if let Some(bin) = resolve_avatar_preview_binary(&xenia_root, file_seg) {
                    return HttpResponse {
                        status: 200,
                        reason: "OK",
                        content_type: "application/octet-stream",
                        extra_headers: vec![(
                            "X-Universal-Live-Avatar".to_string(),
                            "1".to_string(),
                        )],
                        body: bin,
                        head_only,
                    };
                }
                return HttpResponse::error(404, "Not Found", "asset 3D de avatar não encontrado");
            }

            let xuid_q = req.query_param("xuid");
            let snap = build_dashboard_snapshot(
                db,
                live_repo,
                connected_repo,
                lan_repo,
                phase7_repo,
                server,
                console_auth_verified,
                xuid_q.as_deref(),
            );
            if let Some(cover_req) = clean.strip_prefix("covers/") {
                let stem = cover_req
                    .split('.')
                    .next()
                    .unwrap_or_default()
                    .trim_matches('/');
                let idx_opt = stem
                    .strip_prefix("home-")
                    .or_else(|| stem.strip_prefix("games-"))
                    .and_then(|s| s.parse::<usize>().ok());
                if let (Some(idx), Some(cache_dir)) = (idx_opt, resolve_cover_cache_dir(db)) {
                    if let Some(game) = snap.featured_games.get(idx) {
                        if let Ok(valid) =
                            CoverCache::validate_authorized_cover_path(&game.cover_path, &cache_dir)
                        {
                            if let Ok(bytes) = std::fs::read(&valid) {
                                let ct = if game.cover_ext == "jpg" {
                                    "image/jpeg"
                                } else {
                                    "image/png"
                                };
                                return HttpResponse::image(bytes, ct, head_only);
                            }
                        }
                    }
                }
                return HttpResponse::error(404, "Not Found", "capa do jogo não encontrada");
            }
            // Marketplace item real STFS thumbnail PNG (or clean studio category fallback)
            if let Some(thumb_rest) = clean.strip_prefix("marketplace/thumb/") {
                let raw_key = thumb_rest
                    .trim_matches('/')
                    .trim_end_matches(".png")
                    .trim_end_matches(".jpg");
                if raw_key.is_empty()
                    || raw_key.contains("..")
                    || raw_key.contains('/')
                    || raw_key.contains('\\')
                {
                    return HttpResponse::error(400, "Bad Request", "identificador de imagem inválido");
                }
                let found = connected_repo
                    .get_marketplace_item(raw_key, None)
                    .ok()
                    .or_else(|| {
                        connected_repo
                            .get_marketplace_item_by_slug(raw_key, None)
                            .ok()
                            .flatten()
                    });
                if let Some(item) = found {
                    if item.source_origin == "user_local_source"
                        && !item.download_url.starts_with("http://")
                    {
                        if let Some(png) =
                            extract_package_thumbnail_png(std::path::Path::new(&item.download_url))
                        {
                            return HttpResponse::png(png, head_only);
                        }
                    }
                    let fallback = match item.content_type {
                        MarketplaceContentType::Theme => "home-promo.png",
                        MarketplaceContentType::AvatarItem => "social-live.png",
                        _ => "marketplace-live.png",
                    };
                    return HttpResponse::png(render_dynamic_tile_png(fallback, &snap), head_only);
                }
                return HttpResponse::png(
                    render_dynamic_tile_png("marketplace-live.png", &snap),
                    head_only,
                );
            }
            if let Some(asset_name) = clean.strip_prefix("assets/") {
                let png = render_dynamic_tile_png(asset_name, &snap);
                return HttpResponse::png(png, head_only);
            }
            if clean.starts_with("epix/") || clean.ends_with(".xml") {
                if clean.ends_with("marketplace.xml") {
                    return HttpResponse::xml(build_marketplace_submanifest_xml(&snap), head_only);
                }
                if let Some(mkt_rest) = clean.strip_prefix("epix/marketplace/") {
                    let profile = resolve_console_profile(live_repo, xuid_q.as_deref());
                    let pid = profile.as_ref().map(|p| p.id.as_str());
                    if let Some(mkt) = marketplace_bridge {
                        let _ = mkt.sync_local_packages();
                    }
                    let all_items = connected_repo
                        .list_marketplace_items(pid, None, None)
                        .unwrap_or_default();

                    let add_no_cache = |resp: &mut HttpResponse| {
                        resp.extra_headers.push((
                            "Cache-Control".to_string(),
                            "no-store, no-cache, must-revalidate".to_string(),
                        ));
                        resp.extra_headers
                            .push(("Pragma".to_string(), "no-cache".to_string()));
                    };

                    if mkt_rest == "active-downloads.xml" {
                        let mut resp = HttpResponse::xml(
                            build_marketplace_submanifest_xml(&snap),
                            head_only,
                        );
                        add_no_cache(&mut resp);
                        resp.extra_headers.push((
                            "X-UCH-Trigger-Blade".to_string(),
                            "active-downloads".to_string(),
                        ));
                        return resp;
                    }
                    if mkt_rest == "purchase-history.xml" {
                        let mut resp = HttpResponse::xml(
                            build_marketplace_submanifest_xml(&snap),
                            head_only,
                        );
                        add_no_cache(&mut resp);
                        resp.extra_headers.push((
                            "X-UCH-Trigger-Blade".to_string(),
                            "purchase-history".to_string(),
                        ));
                        return resp;
                    }
                    let collect_related_extras = |current_id: &str,
                                                  title_id_opt: Option<&str>|
                     -> Vec<EpixMarketplaceItem> {
                        let Some(target_tid) = title_id_opt
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(str::to_ascii_uppercase)
                        else {
                            return Vec::new();
                        };
                        all_items
                            .iter()
                            .filter(|other| {
                                other.is_available
                                    && other.install_target_kind != "metadata_only"
                                    && other.id != current_id
                                    && other
                                        .title_id_hex
                                        .as_deref()
                                        .map(|t| t.trim().eq_ignore_ascii_case(&target_tid))
                                        .unwrap_or(false)
                            })
                            .map(to_epix_marketplace_item)
                            .collect()
                    };

                    if let Some(game_xml) = mkt_rest.strip_prefix("game/") {
                        let idx_str = game_xml.trim_end_matches(".xml");
                        if let Ok(idx) = idx_str.parse::<usize>() {
                            if let Some(game) = snap.featured_games.get(idx) {
                                let cover_rel = if game.cover_url_path.trim().is_empty() {
                                    let ext = if game.cover_ext.eq_ignore_ascii_case("jpg")
                                        || game.cover_ext.eq_ignore_ascii_case("jpeg")
                                    {
                                        "jpg"
                                    } else {
                                        "png"
                                    };
                                    format!("covers/games-{idx}.{ext}")
                                } else {
                                    game.cover_url_path.clone()
                                };
                                let epix_it = EpixMarketplaceItem {
                                    id: game
                                        .marketplace_item_id
                                        .clone()
                                        .unwrap_or_else(|| format!("local-game-{idx}")),
                                    slug: format!("local-game-{idx}"),
                                    title: game.title.clone(),
                                    subtitle: game.subtitle.clone(),
                                    description: game.description.clone(),
                                    publisher: game.publisher.clone(),
                                    category: "games".to_string(),
                                    content_type: game.content_type.clone(),
                                    title_id_hex: game.title_id_hex.clone(),
                                    media_id_hex: None,
                                    version: "1.0".to_string(),
                                    file_size_bytes: game.file_size_bytes,
                                    compatibility_status: "verified".to_string(),
                                    owned: true,
                                    installed: true,
                                    has_real_thumb: true,
                                    cover_url_override: Some(cover_rel),
                                    is_local_library_game: game.marketplace_item_id.is_none(),
                                };
                                let extras = collect_related_extras(
                                    &epix_it.id,
                                    epix_it.title_id_hex.as_deref(),
                                );
                                let mut resp = HttpResponse::xml(
                                    build_marketplace_item_detail_manifest_xml(
                                        &epix_it, &extras, &snap,
                                    ),
                                    head_only,
                                );
                                add_no_cache(&mut resp);
                                return resp;
                            }
                        }
                        let mut resp = HttpResponse::xml(
                            build_marketplace_submanifest_xml(&snap),
                            head_only,
                        );
                        add_no_cache(&mut resp);
                        return resp;
                    }
                    if let Some(item_xml) = mkt_rest.strip_prefix("item/") {
                        let item_id = item_xml.trim_end_matches(".xml");
                        if let Some(item) = all_items
                            .iter()
                            .find(|i| i.id == item_id || i.slug.eq_ignore_ascii_case(item_id))
                        {
                            let epix_it = to_epix_marketplace_item(item);
                            let extras = collect_related_extras(
                                &item.id,
                                item.title_id_hex.as_deref(),
                            );
                            let mut resp = HttpResponse::xml(
                                build_marketplace_item_detail_manifest_xml(
                                    &epix_it, &extras, &snap,
                                ),
                                head_only,
                            );
                            add_no_cache(&mut resp);
                            return resp;
                        }
                        let mut resp = HttpResponse::xml(
                            build_marketplace_submanifest_xml(&snap),
                            head_only,
                        );
                        add_no_cache(&mut resp);
                        return resp;
                    }
                    if let Some(acq_xml) = mkt_rest.strip_prefix("action-acquire/") {
                        let item_id = acq_xml.trim_end_matches(".xml");
                        let xml = all_items
                            .iter()
                            .find(|i| i.id == item_id || i.slug.eq_ignore_ascii_case(item_id))
                            .map(|it| {
                                let epix_it = to_epix_marketplace_item(it);
                                let extras = collect_related_extras(
                                    &it.id,
                                    it.title_id_hex.as_deref(),
                                );
                                build_marketplace_item_detail_manifest_xml(
                                    &epix_it, &extras, &snap,
                                )
                            })
                            .unwrap_or_else(|| build_marketplace_submanifest_xml(&snap));
                        let mut resp = HttpResponse::xml(xml, head_only);
                        add_no_cache(&mut resp);
                        resp.extra_headers.push((
                            "X-UCH-Trigger-Blade".to_string(),
                            format!("marketplace-acquire:{item_id}"),
                        ));
                        return resp;
                    }
                    if let Some(det_xml) = mkt_rest.strip_prefix("action-details/") {
                        let item_id = det_xml.trim_end_matches(".xml");
                        let xml = all_items
                            .iter()
                            .find(|i| i.id == item_id || i.slug.eq_ignore_ascii_case(item_id))
                            .map(|it| {
                                let epix_it = to_epix_marketplace_item(it);
                                let extras = collect_related_extras(
                                    &it.id,
                                    it.title_id_hex.as_deref(),
                                );
                                build_marketplace_item_detail_manifest_xml(
                                    &epix_it, &extras, &snap,
                                )
                            })
                            .unwrap_or_else(|| build_marketplace_submanifest_xml(&snap));
                        let mut resp = HttpResponse::xml(xml, head_only);
                        add_no_cache(&mut resp);
                        resp.extra_headers.push((
                            "X-UCH-Trigger-Blade".to_string(),
                            format!("marketplace-details:{item_id}"),
                        ));
                        return resp;
                    }
                    if mkt_rest.starts_with("action-browse-") {
                        let mut resp = HttpResponse::xml(
                            build_marketplace_submanifest_xml(&snap),
                            head_only,
                        );
                        add_no_cache(&mut resp);
                        resp.extra_headers.push((
                            "X-UCH-Trigger-Blade".to_string(),
                            "marketplace-browse".to_string(),
                        ));
                        return resp;
                    }

                    // Authentic category filtering: ONLY real user-supplied / executable packages
                    // (exclude metadata-only Hub guide docs so empty categories are shown honestly!)
                    let real_pkg_items: Vec<&MarketplaceItemRecord> = all_items
                        .iter()
                        .filter(|i| i.is_available && i.install_target_kind != "metadata_only")
                        .collect();
                    let (cat_id, cat_title, matched): (&str, &str, Vec<EpixMarketplaceItem>) =
                        match mkt_rest {
                            "cat-games.xml" => (
                                "games",
                                "Jogos e Demonstracoes",
                                real_pkg_items
                                    .iter()
                                    .filter(|i| i.content_type == MarketplaceContentType::Game)
                                    .map(|i| to_epix_marketplace_item(i))
                                    .collect(),
                            ),
                            "cat-dlc.xml" => (
                                "dlc",
                                "Complementos e DLC",
                                real_pkg_items
                                    .iter()
                                    .filter(|i| {
                                        matches!(
                                            i.content_type,
                                            MarketplaceContentType::Dlc
                                                | MarketplaceContentType::Addon
                                        )
                                    })
                                    .map(|i| to_epix_marketplace_item(i))
                                    .collect(),
                            ),
                            "cat-tu.xml" => (
                                "tu",
                                "Atualizações (Title Updates)",
                                real_pkg_items
                                    .iter()
                                    .filter(|i| {
                                        i.content_type == MarketplaceContentType::TitleUpdate
                                    })
                                    .map(|i| to_epix_marketplace_item(i))
                                    .collect(),
                            ),
                            "cat-themes.xml" => (
                                "themes",
                                "Temas e Personalização",
                                real_pkg_items
                                    .iter()
                                    .filter(|i| i.content_type == MarketplaceContentType::Theme)
                                    .map(|i| to_epix_marketplace_item(i))
                                    .collect(),
                            ),
                            "cat-avatar.xml" => (
                                "avatar",
                                "Loja Xbox Avatar",
                                real_pkg_items
                                    .iter()
                                    .filter(|i| {
                                        i.content_type == MarketplaceContentType::AvatarItem
                                    })
                                    .map(|i| to_epix_marketplace_item(i))
                                    .collect(),
                            ),
                            "cat-all.xml" => {
                                let mut sorted: Vec<EpixMarketplaceItem> = real_pkg_items
                                    .iter()
                                    .map(|i| to_epix_marketplace_item(i))
                                    .collect();
                                sorted.sort_by(|a, b| {
                                    a.title
                                        .to_ascii_lowercase()
                                        .cmp(&b.title.to_ascii_lowercase())
                                });
                                ("all", "Catálogo A - Z", sorted)
                            }
                            _ => (
                                "all",
                                "Loja Xbox",
                                real_pkg_items
                                    .iter()
                                    .map(|i| to_epix_marketplace_item(i))
                                    .collect(),
                            ),
                        };
                    let mut resp = HttpResponse::xml(
                        build_marketplace_category_manifest_xml(cat_id, cat_title, &matched, &snap),
                        head_only,
                    );
                    add_no_cache(&mut resp);
                    return resp;
                }
                if clean.ends_with("lan.xml") {
                    return HttpResponse::xml(build_lan_submanifest_xml(&snap), head_only);
                }
                return HttpResponse::xml(build_dashhome_manifest_xml(&snap), head_only);
            }
            if clean.starts_with("proxy/") {
                let lower = clean.to_ascii_lowercase();
                if lower.ends_with(".png") || lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
                    let png = render_dynamic_tile_png("home-hero.png", &snap);
                    return HttpResponse::png(png, head_only);
                }
                if lower.ends_with(".xml")
                    || lower.contains("dashhome")
                    || lower.contains("manifest")
                {
                    return HttpResponse::xml(build_dashhome_manifest_xml(&snap), head_only);
                }
                return HttpResponse::ok_json(&serde_json::json!({
                    "service": "universal-xbox-live",
                    "redirected": true,
                    "officialMicrosoftLive": false,
                    "path": req.path,
                }));
            }
        }

        // GET/HEAD /api/v1/marketplace/files/<id_or_slug> with strict access control
        // (zero arbitrary file reads or path traversal) + full HTTP Range: bytes=<start>-[<end>]
        if let Some(raw_slug) = req.path.strip_prefix("/api/v1/marketplace/files/") {
            let clean_key = raw_slug.trim_matches('/');
            if clean_key.is_empty()
                || clean_key.len() > 96
                || clean_key.contains("..")
                || clean_key.contains('/')
                || clean_key.contains('\\')
                || clean_key.contains('%')
                || clean_key.contains('\0')
                || !clean_key
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
            {
                return HttpResponse::error(
                    400,
                    "Bad Request",
                    "identificador de arquivo do Marketplace inválido ou bloqueado por segurança",
                );
            }
            let payload_opt: Option<(String, Vec<u8>)> = build_hub_catalog_payload(clean_key)
                .or_else(|| {
                    let item = connected_repo
                        .get_marketplace_item(clean_key, None)
                        .ok()
                        .or_else(|| {
                            connected_repo
                                .get_marketplace_item_by_slug(clean_key, None)
                                .ok()
                                .flatten()
                        })?;
                    if !item.is_available || item.source_origin != "user_local_source" {
                        return None;
                    }
                    let valid_file = SecurityManager::validate_existing_file(
                        std::path::Path::new(&item.download_url),
                    )
                    .ok()?;
                    // Cap in-memory HTTP read to 128 MB to prevent OOM on giant discs
                    let meta = std::fs::metadata(&valid_file).ok()?;
                    if meta.len() > 128 * 1024 * 1024 {
                        return None;
                    }
                    let bytes = std::fs::read(&valid_file).ok()?;
                    let fname = item
                        .original_filename
                        .clone()
                        .unwrap_or_else(|| format!("{}.pkg", item.slug));
                    Some((fname, bytes))
                });
            let Some((filename, bytes)) = payload_opt else {
                return HttpResponse::error(404, "Not Found", "arquivo de catálogo não encontrado");
            };
            let safe_filename = sanitize_content_disposition_filename(&filename);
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
                                format!("attachment; filename=\"{safe_filename}\""),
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
                        format!("attachment; filename=\"{safe_filename}\""),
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
                    Err(e) => HttpResponse::internal_error("get_profile_avatar", e),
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

    HttpResponse::error(
        404,
        "Not Found",
        "endpoint não encontrado na API local do Hub",
    )
}

fn try_cache_base64_png_icon(b64: &str, cache_dir: Option<&std::path::Path>) -> Option<String> {
    let dir = cache_dir?;
    let bytes = domain_decode_base64_bounded(b64, 512 * 1024)?;
    CoverCache::import_image_bytes(&bytes, dir)
        .ok()
        .map(|p| p.to_string_lossy().to_string())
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

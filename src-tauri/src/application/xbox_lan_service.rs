use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, Mutex};

use chrono::{Duration as ChronoDuration, Utc};
use uuid::Uuid;

use crate::domain::error::DomainError;
use crate::domain::player::now_utc_rfc3339;
use crate::domain::xbox_lan::{
    derive_pair_shared_secret, sha256_bytes_hex, LanInstallationIdentity, LanPeerRecord,
    LanRemoteFriendRequestRecord, LanRemoteMessageRecord, LanSessionInviteRecord,
    LanSessionParticipant, LanSessionRecord, LanTrustStatus, XboxLanNetworkOverviewDto,
};
use crate::domain::xbox_multiplayer::{resolve_effective_relay_endpoint, RelayEndpointResolution};
use crate::infrastructure::db::manager::DatabaseManager;
use crate::infrastructure::db::xbox_lan_repo::{
    DiscoveredPeerInput, RecordRemoteMessageInput, UpsertLanInviteInput, UpsertLanSessionInput,
    UpsertRemoteFriendRequestInput, XboxLanRepository,
};
use crate::infrastructure::db::xbox_live_repo::XboxLiveRepository;
use crate::infrastructure::system::xbox_lan_network::{
    load_universal_live_network_config, save_universal_live_network_config,
    send_peer_http_json_with_policy, send_signed_to_peer, validate_outbound_peer_target,
    UniversalLiveNetworkConfig, XboxLanNetworkRuntime, DEFAULT_CONSOLE_HTTP_PORT,
};
use crate::infrastructure::system::xbox_live_http_server::XboxLanBridge;

fn default_blocked_console_port() -> u16 {
    std::env::var("UCH_CONSOLE_HTTP_PORT")
        .ok()
        .and_then(|s| s.trim().parse::<u16>().ok())
        .unwrap_or(DEFAULT_CONSOLE_HTTP_PORT)
}

#[derive(Clone)]
pub struct XboxLanService {
    db: DatabaseManager,
    lan_repo: XboxLanRepository,
    live_repo: XboxLiveRepository,
    runtime: Arc<Mutex<Option<XboxLanNetworkRuntime>>>,
    local_console_port: Arc<AtomicU16>,
}

impl XboxLanService {
    pub fn new(db: DatabaseManager) -> Self {
        let lan_repo = XboxLanRepository::new(db.clone());
        let _ = lan_repo.get_or_init_identity();
        let rt = XboxLanNetworkRuntime::start(db.clone()).ok();
        Self {
            db: db.clone(),
            lan_repo,
            live_repo: XboxLiveRepository::new(db),
            runtime: Arc::new(Mutex::new(rt)),
            local_console_port: Arc::new(AtomicU16::new(default_blocked_console_port())),
        }
    }

    pub fn new_with_instance_config(
        db: DatabaseManager,
        display_name: &str,
        lan_http_port: u16,
        discovery_port: u16,
        system_link_port: u16,
    ) -> Self {
        let lan_repo = XboxLanRepository::new(db.clone());
        let _ = lan_repo.configure_identity_for_instance(
            display_name,
            lan_http_port,
            discovery_port,
            system_link_port,
        );
        let rt = XboxLanNetworkRuntime::start(db.clone()).ok();
        Self {
            db: db.clone(),
            lan_repo,
            live_repo: XboxLiveRepository::new(db),
            runtime: Arc::new(Mutex::new(rt)),
            local_console_port: Arc::new(AtomicU16::new(default_blocked_console_port())),
        }
    }

    /// Registers the dynamically bound local console HTTP server port so outbound peer calls
    /// can never target `127.0.0.1:<console_port>` via SSRF (H3).
    pub fn set_local_console_port(&self, port: u16) {
        self.local_console_port.store(port, Ordering::Relaxed);
    }

    fn blocked_console_port(&self) -> Option<u16> {
        let port = self.local_console_port.load(Ordering::Relaxed);
        (port > 0).then_some(port)
    }

    pub fn lan_http_port(&self) -> u16 {
        self.runtime
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|r| r.lan_http_port()))
            .unwrap_or_else(|| {
                self.lan_repo
                    .get_or_init_identity()
                    .map(|i| i.lan_http_port)
                    .unwrap_or(36091)
            })
    }

    pub fn discovery_port(&self) -> u16 {
        self.runtime
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|r| r.discovery_port()))
            .unwrap_or_else(|| {
                self.lan_repo
                    .get_or_init_identity()
                    .map(|i| i.discovery_port)
                    .unwrap_or(36092)
            })
    }

    pub fn system_link_port(&self) -> u16 {
        self.lan_repo
            .get_or_init_identity()
            .map(|i| i.system_link_port)
            .unwrap_or(3074)
    }

    pub fn shutdown(&self) {
        if let Ok(mut guard) = self.runtime.lock() {
            if let Some(rt) = guard.take() {
                rt.shutdown();
            }
        }
    }

    pub fn get_overview(
        &self,
        profile_id: Option<&str>,
    ) -> Result<XboxLanNetworkOverviewDto, DomainError> {
        let mut identity = self.lan_repo.get_or_init_identity()?;
        let (lan_server_running, discovery_running) = self
            .runtime
            .lock()
            .ok()
            .and_then(|g| {
                g.as_ref().map(|r| {
                    identity.lan_http_port = r.lan_http_port();
                    (r.is_http_running(), r.is_discovery_running())
                })
            })
            .unwrap_or((false, false));

        let active_id = self.resolve_active_profile_id(profile_id)?;
        let peers = self.lan_repo.list_peers()?;
        let remote_friend_requests = match active_id.as_deref() {
            Some(pid) => self.lan_repo.list_remote_friend_requests(pid)?,
            None => Vec::new(),
        };
        let remote_messages = match active_id.as_deref() {
            Some(pid) => self.lan_repo.list_remote_messages(pid)?,
            None => Vec::new(),
        };
        let lan_sessions = self.lan_repo.list_lan_sessions()?;
        let session_invites = match active_id.as_deref() {
            Some(pid) => self.lan_repo.list_session_invites(pid)?,
            None => Vec::new(),
        };
        let system_link_peers = self.lan_repo.list_system_link_peers()?;

        Ok(XboxLanNetworkOverviewDto {
            identity,
            lan_server_running,
            discovery_running,
            peers,
            remote_friend_requests,
            remote_messages,
            lan_sessions,
            session_invites,
            system_link_peers,
        })
    }

    pub fn rotate_pairing_code(&self) -> Result<LanInstallationIdentity, DomainError> {
        self.lan_repo.rotate_pairing_code()
    }

    pub fn get_network_config(&self) -> UniversalLiveNetworkConfig {
        load_universal_live_network_config(&self.db)
    }

    pub fn update_network_config(
        &self,
        config: &UniversalLiveNetworkConfig,
    ) -> Result<UniversalLiveNetworkConfig, DomainError> {
        save_universal_live_network_config(&self.db, config)
    }

    /// Resolves the best reachable UDP Relay endpoint without hardcoding `127.0.0.1` for remote peers.
    pub fn resolve_public_relay_endpoint(
        &self,
        local_relay_port: Option<u16>,
        discovered_reflexive: Option<&str>,
        allow_loopback_fallback: bool,
    ) -> Option<RelayEndpointResolution> {
        let cfg = load_universal_live_network_config(&self.db);
        let lan_ip = self
            .lan_repo
            .get_or_init_identity()
            .ok()
            .map(|i| i.local_lan_ip);
        resolve_effective_relay_endpoint(
            if cfg.public_relay_endpoint.is_empty() {
                None
            } else {
                Some(cfg.public_relay_endpoint.as_str())
            },
            discovered_reflexive,
            lan_ip.as_deref(),
            local_relay_port,
            allow_loopback_fallback,
        )
    }

    /// Pairs with a remote Hub installation using IPv4, DNS hostname, `host:port`,
    /// `http://...`, or `https://...` reverse-proxy URL + 6-digit PIN.
    pub fn pair_with_remote_endpoint(
        &self,
        peer_host_or_url: &str,
        peer_port: Option<u16>,
        pairing_code: &str,
    ) -> Result<LanPeerRecord, DomainError> {
        self.pair_with_peer(None, Some(peer_host_or_url), peer_port, pairing_code)
    }

    /// Initiates mutual cryptographic pairing with another Universal Console Hub installation
    /// identified either by discovered `peer_installation_id` or explicit `peer_ip` (IPv4, DNS hostname,
    /// `host:port`, `http://...`, or `https://...`) + optional `peer_port`.
    pub fn pair_with_peer(
        &self,
        peer_installation_id: Option<&str>,
        peer_ip: Option<&str>,
        peer_port: Option<u16>,
        pairing_code: &str,
    ) -> Result<LanPeerRecord, DomainError> {
        let code = pairing_code.trim();
        if code.len() != 6 || !code.chars().all(|c| c.is_ascii_digit()) {
            return Err(DomainError::Validation(
                "codigo PIN de pareamento deve conter exatamente 6 digitos".to_string(),
            ));
        }

        let my_net_cfg = load_universal_live_network_config(&self.db);
        let allow_public = my_net_cfg.connectivity_mode == "internet_relay";
        let blocked_console = self.blocked_console_port();

        let (target_endpoint_storage, target_port, explicit_remote) =
            if let Some(pid) = peer_installation_id.filter(|s| !s.is_empty()) {
                let peer = self.lan_repo.get_peer(pid)?.ok_or_else(|| {
                    DomainError::NotFound(format!("peer LAN '{pid}' nao descoberto"))
                })?;
                let validated = validate_outbound_peer_target(
                    &peer.last_ip,
                    Some(peer.lan_http_port),
                    allow_public,
                    blocked_console,
                )?;
                (validated.storage_host_value(), validated.port, false)
            } else {
                let raw_target = peer_ip
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        DomainError::Validation(
                            "informe peer_installation_id ou peer_ip/hostname para parear"
                                .to_string(),
                        )
                    })?;
                let parsed = validate_outbound_peer_target(
                    raw_target,
                    peer_port,
                    allow_public,
                    blocked_console,
                )?;
                (parsed.storage_host_value(), parsed.port, true)
            };

        let my_id = self.lan_repo.get_or_init_identity()?;
        let active = self.resolve_active_profile(None)?;
        let nonce_a = Uuid::new_v4().simple().to_string();
        let token_for_responder = format!(
            "uch_lan_{}{}",
            Uuid::new_v4().simple(),
            Uuid::new_v4().simple()
        );
        let inbound_hash = sha256_bytes_hex(token_for_responder.as_bytes());

        let payload = serde_json::json!({
            "installationId": my_id.installation_id,
            "displayName": my_id.display_name,
            "identityFingerprint": my_id.identity_fingerprint,
            "lanHttpPort": self.lan_http_port(),
            "systemLinkPort": my_id.system_link_port,
            "publicHubEndpoint": my_net_cfg.public_hub_endpoint,
            "pairingCode": code,
            "nonceA": nonce_a,
            "sessionTokenForResponder": token_for_responder,
            "activeProfileXuid": active.as_ref().map(|p| p.xuid.clone()).unwrap_or_default(),
            "activeGamertag": active.as_ref().map(|p| p.gamertag.clone()).unwrap_or_default(),
            "activeGamerscore": active.as_ref().map(|p| p.gamerscore).unwrap_or(0),
        });

        let (status, resp) = send_peer_http_json_with_policy(
            &self.db,
            &target_endpoint_storage,
            target_port,
            "POST",
            "/api/v1/lan/pair/request",
            &payload,
            None,
            blocked_console,
        )?;
        if status != 200 {
            let err_msg = resp
                .get("error")
                .and_then(|v| v.as_str())
                .unwrap_or("pareamento rejeitado pelo peer remoto");
            return Err(DomainError::Validation(format!(
                "pareamento LAN recusado (HTTP {status}): {err_msg}"
            )));
        }

        let remote_id = resp
            .get("installationId")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                DomainError::Validation("resposta de pareamento sem installationId".to_string())
            })?;
        let remote_name = resp
            .get("displayName")
            .and_then(|v| v.as_str())
            .unwrap_or("Peer LAN");
        let remote_fp = resp
            .get("identityFingerprint")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        // Preserve caller-verified external port/URL when pairing across NAT or reverse proxy.
        let remote_http_port = if explicit_remote {
            target_port
        } else {
            resp.get("lanHttpPort")
                .and_then(|v| v.as_u64())
                .map(|p| p as u16)
                .unwrap_or(target_port)
        };
        let remote_sl_port = resp
            .get("systemLinkPort")
            .and_then(|v| v.as_u64())
            .map(|p| p as u16)
            .unwrap_or(3074);
        let nonce_b = resp
            .get("nonceB")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                DomainError::Validation("resposta de pareamento sem nonceB".to_string())
            })?;
        let outbound_token = resp
            .get("sessionTokenForRequester")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                DomainError::Validation("resposta de pareamento sem token de sessao".to_string())
            })?;
        // H5: Strictly parse responder's expiresAt as RFC3339, reject missing/malformed/expired,
        // and clamp to at most Utc::now() + 7 days so a peer cannot mint a non-expiring token.
        let raw_expires = resp
            .get("expiresAt")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                DomainError::Validation(
                    "resposta de pareamento sem data de expiracao (expiresAt)".to_string(),
                )
            })?;
        let parsed_exp = chrono::DateTime::parse_from_rfc3339(raw_expires)
            .map_err(|_| {
                DomainError::Validation(
                    "resposta de pareamento com expiresAt RFC3339 invalido".to_string(),
                )
            })?
            .with_timezone(&Utc);
        let now_utc = Utc::now();
        if parsed_exp <= now_utc {
            return Err(DomainError::Validation(
                "resposta de pareamento com token ja expirado".to_string(),
            ));
        }
        let max_allowed_exp = now_utc + ChronoDuration::days(7);
        let expires_at = parsed_exp
            .min(max_allowed_exp)
            .format("%Y-%m-%dT%H:%M:%SZ")
            .to_string();

        let _ = self.lan_repo.upsert_authenticated_peer(DiscoveredPeerInput {
            installation_id: remote_id.to_string(),
            display_name: remote_name.to_string(),
            identity_fingerprint: remote_fp.to_string(),
            last_ip: target_endpoint_storage,
            lan_http_port: remote_http_port,
            system_link_port: remote_sl_port,
            active_profile_xuid: resp
                .get("activeProfileXuid")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            active_gamertag: resp
                .get("activeGamertag")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            active_gamerscore: resp
                .get("activeGamerscore")
                .and_then(|v| v.as_i64())
                .unwrap_or(0),
            presence_state: "online".to_string(),
            current_title_id_hex: None,
            current_game_title: String::new(),
        })?;

        let shared_secret =
            derive_pair_shared_secret(code, &my_id.installation_id, remote_id, &nonce_a, nonce_b);
        self.lan_repo.complete_peer_pairing(
            remote_id,
            &shared_secret,
            &inbound_hash,
            outbound_token,
            &expires_at,
        )
    }

    pub fn revoke_peer(&self, peer_installation_id: &str) -> Result<LanPeerRecord, DomainError> {
        let my_id = self.lan_repo.get_or_init_identity()?;
        if let Some(auth) = self.lan_repo.get_peer_auth(peer_installation_id)? {
            if auth.peer.trust_status == LanTrustStatus::Paired {
                let _ = send_signed_to_peer(
                    &self.db,
                    &my_id.installation_id,
                    &auth,
                    "POST",
                    "/api/v1/lan/pair/revoke",
                    &serde_json::json!({ "installationId": my_id.installation_id }),
                );
            }
        }
        self.lan_repo.revoke_peer(peer_installation_id)
    }

    // -------------------------------------------------------------------------
    // Cross-Installation Social Sync (Friends, Messages, Presence)
    // -------------------------------------------------------------------------

    pub fn send_friend_request_to_peer(
        &self,
        local_profile_id: Option<&str>,
        peer_installation_id: &str,
        message: &str,
    ) -> Result<LanRemoteFriendRequestRecord, DomainError> {
        let profile = self
            .resolve_active_profile(local_profile_id)?
            .ok_or_else(|| DomainError::NotFound("nenhum perfil Xbox Live ativo".to_string()))?;
        let my_id = self.lan_repo.get_or_init_identity()?;
        let peer_auth = self
            .lan_repo
            .get_peer_auth(peer_installation_id)?
            .ok_or_else(|| DomainError::NotFound(format!("peer LAN {peer_installation_id}")))?;
        if peer_auth.peer.trust_status != LanTrustStatus::Paired {
            return Err(DomainError::Validation(
                "pareie o computador LAN antes de enviar pedidos de amizade".to_string(),
            ));
        }
        if peer_auth.peer.active_profile_xuid.is_empty() {
            return Err(DomainError::Validation(
                "peer LAN remoto ainda nao possui perfil Xbox Live ativo".to_string(),
            ));
        }

        let req_id = Uuid::new_v4().to_string();
        let now = now_utc_rfc3339();
        let payload = serde_json::json!({
            "id": req_id,
            "senderXuid": profile.xuid,
            "senderGamertag": profile.gamertag,
            "senderGamerscore": profile.gamerscore,
            "message": message.trim(),
            "createdAt": now,
        });

        let (status, resp) = send_signed_to_peer(
            &self.db,
            &my_id.installation_id,
            &peer_auth,
            "POST",
            "/api/v1/lan/sync/friend-request",
            &payload,
        )?;
        if status != 200 {
            let err = resp
                .get("error")
                .and_then(|v| v.as_str())
                .unwrap_or("falha ao enviar pedido LAN");
            return Err(DomainError::Io(format!(
                "peer retornou HTTP {status}: {err}"
            )));
        }

        self.lan_repo
            .upsert_remote_friend_request(UpsertRemoteFriendRequestInput {
                id: req_id,
                direction: "outgoing".to_string(),
                local_profile_id: profile.id,
                peer_installation_id: peer_auth.peer.installation_id,
                remote_xuid: peer_auth.peer.active_profile_xuid,
                remote_gamertag: peer_auth.peer.active_gamertag,
                remote_gamerscore: peer_auth.peer.active_gamerscore,
                message: message.trim().to_string(),
                status: "pending".to_string(),
                created_at: now,
            })
    }

    pub fn respond_remote_friend_request(
        &self,
        request_id: &str,
        action: &str,
    ) -> Result<LanRemoteFriendRequestRecord, DomainError> {
        self.respond_remote_friend_request_internal(None, request_id, action)
    }

    /// Profile-scoped variant binding remote friend request response to `local_profile_id`.
    pub fn respond_remote_friend_request_for_profile(
        &self,
        local_profile_id: &str,
        request_id: &str,
        action: &str,
    ) -> Result<LanRemoteFriendRequestRecord, DomainError> {
        self.respond_remote_friend_request_internal(Some(local_profile_id), request_id, action)
    }

    fn respond_remote_friend_request_internal(
        &self,
        expected_local_profile_id: Option<&str>,
        request_id: &str,
        action: &str,
    ) -> Result<LanRemoteFriendRequestRecord, DomainError> {
        let req = self
            .lan_repo
            .get_remote_friend_request(request_id)?
            .ok_or_else(|| DomainError::NotFound(format!("pedido LAN {request_id}")))?;
        let new_status = match action {
            "accept" | "accepted" => "accepted",
            "decline" | "declined" => "declined",
            "cancel" | "cancelled" => "cancelled",
            _ => return Err(DomainError::Validation(format!("acao invalida '{action}'"))),
        };

        let updated = self.lan_repo.respond_remote_friend_request_scoped(
            expected_local_profile_id,
            None,
            request_id,
            new_status,
        )?;

        let my_id = self.lan_repo.get_or_init_identity()?;
        let active = self.resolve_active_profile(Some(&req.local_profile_id))?;
        if let Some(peer_auth) = self.lan_repo.get_peer_auth(&req.peer_installation_id)? {
            if peer_auth.peer.trust_status == LanTrustStatus::Paired {
                let payload = serde_json::json!({
                    "requestId": request_id,
                    "action": new_status,
                    "responderXuid": active.as_ref().map(|p| p.xuid.clone()).unwrap_or_default(),
                    "responderGamertag": active.as_ref().map(|p| p.gamertag.clone()).unwrap_or_default(),
                    "responderGamerscore": active.as_ref().map(|p| p.gamerscore).unwrap_or(0),
                });
                let _ = send_signed_to_peer(
                    &self.db,
                    &my_id.installation_id,
                    &peer_auth,
                    "POST",
                    "/api/v1/lan/sync/friend-respond",
                    &payload,
                );
            }
        }
        Ok(updated)
    }

    pub fn remove_remote_friend(
        &self,
        local_profile_id: &str,
        remote_xuid: &str,
        peer_installation_id: Option<&str>,
    ) -> Result<(), DomainError> {
        self.lan_repo
            .remove_remote_friend_by_xuid(local_profile_id, remote_xuid)?;
        let my_id = self.lan_repo.get_or_init_identity()?;
        let active = self.resolve_active_profile(Some(local_profile_id))?;
        let peer_auth = if let Some(pid) = peer_installation_id {
            self.lan_repo.get_peer_auth(pid)?
        } else {
            self.lan_repo
                .find_paired_peer_by_gamertag_or_xuid(remote_xuid)?
        };
        if let Some(auth) = peer_auth {
            let _ = send_signed_to_peer(
                &self.db,
                &my_id.installation_id,
                &auth,
                "POST",
                "/api/v1/lan/sync/friend-remove",
                &serde_json::json!({
                    "removerXuid": active.as_ref().map(|p| p.xuid.clone()).unwrap_or_default(),
                }),
            );
        }
        Ok(())
    }

    pub fn send_message_to_peer(
        &self,
        local_profile_id: Option<&str>,
        peer_installation_id: &str,
        subject: &str,
        body: &str,
        message_type: &str,
    ) -> Result<LanRemoteMessageRecord, DomainError> {
        let trimmed = body.trim();
        if trimmed.is_empty() || trimmed.len() > 2000 {
            return Err(DomainError::Validation(
                "mensagem deve ter entre 1 e 2000 caracteres".to_string(),
            ));
        }
        let profile = self
            .resolve_active_profile(local_profile_id)?
            .ok_or_else(|| DomainError::NotFound("nenhum perfil Xbox Live ativo".to_string()))?;
        let my_id = self.lan_repo.get_or_init_identity()?;
        let peer_auth = self
            .lan_repo
            .get_peer_auth(peer_installation_id)?
            .ok_or_else(|| DomainError::NotFound(format!("peer LAN {peer_installation_id}")))?;
        if peer_auth.peer.trust_status != LanTrustStatus::Paired {
            return Err(DomainError::Validation(
                "pareie o computador LAN antes de enviar mensagens".to_string(),
            ));
        }

        let msg_id = Uuid::new_v4().to_string();
        let sent_at = now_utc_rfc3339();
        let subj = if subject.trim().is_empty() {
            "Xbox 360 Guide (LAN)"
        } else {
            subject.trim()
        };
        let payload = serde_json::json!({
            "id": msg_id,
            "senderXuid": profile.xuid,
            "senderGamertag": profile.gamertag,
            "subject": subj,
            "body": trimmed,
            "messageType": message_type,
            "sentAt": sent_at,
        });

        let (status, resp) = send_signed_to_peer(
            &self.db,
            &my_id.installation_id,
            &peer_auth,
            "POST",
            "/api/v1/lan/sync/message",
            &payload,
        )?;
        if status != 200 {
            let err = resp
                .get("error")
                .and_then(|v| v.as_str())
                .unwrap_or("falha ao entregar mensagem LAN");
            return Err(DomainError::Io(format!(
                "peer retornou HTTP {status}: {err}"
            )));
        }

        let _ = self
            .lan_repo
            .record_remote_message(RecordRemoteMessageInput {
                id: msg_id.clone(),
                local_profile_id: profile.id.clone(),
                peer_installation_id: peer_auth.peer.installation_id,
                direction: "outgoing".to_string(),
                sender_xuid: profile.xuid,
                sender_gamertag: profile.gamertag,
                recipient_xuid: peer_auth.peer.active_profile_xuid,
                recipient_gamertag: peer_auth.peer.active_gamertag,
                subject: subj.to_string(),
                body: trimmed.to_string(),
                message_type: message_type.to_string(),
                sent_at,
            })?;

        self.lan_repo
            .list_remote_messages(&profile.id)?
            .into_iter()
            .find(|m| m.id == msg_id)
            .ok_or_else(|| DomainError::NotFound(format!("mensagem LAN {msg_id}")))
    }

    pub fn broadcast_presence_to_paired_peers(
        &self,
        xuid: &str,
        gamertag: &str,
        gamerscore: i64,
        presence_state: &str,
        title_id_hex: Option<&str>,
        game_title: &str,
    ) {
        let Ok(my_id) = self.lan_repo.get_or_init_identity() else {
            return;
        };
        if let Ok(guard) = self.runtime.lock() {
            if let Some(rt) = guard.as_ref() {
                rt.broadcast_beacon_now("announce");
            }
        }
        let payload = serde_json::json!({
            "xuid": xuid,
            "gamertag": gamertag,
            "gamerscore": gamerscore,
            "presenceState": presence_state,
            "titleIdHex": title_id_hex,
            "gameTitle": game_title,
            "systemLinkPort": my_id.system_link_port,
        });
        let db = self.db.clone();
        let my_inst = my_id.installation_id;
        let peers = self.lan_repo.list_peers_auth().unwrap_or_default();
        std::thread::spawn(move || {
            for peer in peers {
                if peer.peer.trust_status == LanTrustStatus::Paired {
                    let _ = send_signed_to_peer(
                        &db,
                        &my_inst,
                        &peer,
                        "POST",
                        "/api/v1/lan/sync/presence",
                        &payload,
                    );
                }
            }
        });
    }

    /// Broadcasts the local profile's real unlocked & tracked achievements to all paired LAN peers
    /// (honoring `xbox_live_profile_privacy.achievements_visibility != 'nobody'`).
    pub fn broadcast_achievements_to_paired_peers(&self, profile_id: &str) {
        let Ok(my_id) = self.lan_repo.get_or_init_identity() else {
            return;
        };
        let Ok(profile) = self.live_repo.get_profile(profile_id) else {
            return;
        };
        let connected_repo =
            crate::infrastructure::db::xbox_connected_repo::XboxConnectedRepository::new(
                self.db.clone(),
            );
        if connected_repo
            .get_or_default_privacy(&profile.id)
            .is_ok_and(|pr| pr.achievements_visibility == "nobody")
        {
            return;
        }
        let rows = self
            .live_repo
            .list_profile_achievements(&profile.id, None)
            .unwrap_or_default();
        let items: Vec<serde_json::Value> = rows
            .into_iter()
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
            .collect();
        let payload = serde_json::json!({
            "xuid": profile.xuid,
            "gamertag": profile.gamertag,
            "gamerscore": profile.gamerscore,
            "achievements": items,
        });
        let db = self.db.clone();
        let my_inst = my_id.installation_id;
        let peers = self.lan_repo.list_peers_auth().unwrap_or_default();
        std::thread::spawn(move || {
            for peer in peers {
                if peer.peer.trust_status == LanTrustStatus::Paired {
                    let _ = send_signed_to_peer(
                        &db,
                        &my_inst,
                        &peer,
                        "POST",
                        "/api/v1/lan/sync/achievements",
                        &payload,
                    );
                }
            }
        });
    }

    /// Fire-and-forget broadcast of the local profile's 1000-byte 3D Avatar binary manifest
    /// (`X_AVATAR_METADATA`) to all paired LAN peers via `POST /api/v1/lan/sync/avatar`.
    pub fn broadcast_avatar_manifest_to_paired_peers(
        &self,
        xuid: &str,
        gamertag: &str,
        manifest_b64: &str,
        body_type_code: i64,
    ) {
        let Ok(my_id) = self.lan_repo.get_or_init_identity() else {
            return;
        };
        let payload = serde_json::json!({
            "xuid": xuid,
            "gamertag": gamertag,
            "manifest_b64": manifest_b64,
            "manifestB64": manifest_b64,
            "bodyTypeCode": body_type_code,
        });
        let db = self.db.clone();
        let my_inst = my_id.installation_id;
        let peers = self.lan_repo.list_peers_auth().unwrap_or_default();
        std::thread::spawn(move || {
            for peer in peers {
                if peer.peer.trust_status == LanTrustStatus::Paired {
                    let _ = send_signed_to_peer(
                        &db,
                        &my_inst,
                        &peer,
                        "POST",
                        "/api/v1/lan/sync/avatar",
                        &payload,
                    );
                }
            }
        });
    }

    /// Fire-and-forget broadcast of updated Party roster/state to all paired LAN peers.
    pub fn broadcast_party_update_to_paired_peers(
        &self,
        party: &crate::infrastructure::db::xbox_phase7_repo::UniversalPartyRecord,
    ) {
        let Ok(my_id) = self.lan_repo.get_or_init_identity() else {
            return;
        };
        let Ok(payload) = serde_json::to_value(party) else {
            return;
        };
        let db = self.db.clone();
        let my_inst = my_id.installation_id;
        let peers = self.lan_repo.list_peers_auth().unwrap_or_default();
        std::thread::spawn(move || {
            for peer in peers {
                if peer.peer.trust_status == LanTrustStatus::Paired {
                    let _ = send_signed_to_peer(
                        &db,
                        &my_inst,
                        &peer,
                        "POST",
                        "/api/v1/lan/sync/party",
                        &payload,
                    );
                }
            }
        });
    }

    /// Fire-and-forget broadcast of host Party disband to all paired LAN peers.
    pub fn broadcast_party_disband_to_paired_peers(
        &self,
        party_id: &str,
        leader_xuid: &str,
        leader_gamertag: &str,
    ) {
        let Ok(my_id) = self.lan_repo.get_or_init_identity() else {
            return;
        };
        let payload = serde_json::json!({
            "partyId": party_id,
            "leaderXuid": leader_xuid,
            "leaderGamertag": leader_gamertag,
        });
        let db = self.db.clone();
        let my_inst = my_id.installation_id;
        let peers = self.lan_repo.list_peers_auth().unwrap_or_default();
        std::thread::spawn(move || {
            for peer in peers {
                if peer.peer.trust_status == LanTrustStatus::Paired {
                    let _ = send_signed_to_peer(
                        &db,
                        &my_inst,
                        &peer,
                        "POST",
                        "/api/v1/lan/sync/party-disband",
                        &payload,
                    );
                }
            }
        });
    }

    /// Fire-and-forget delivery of a signed Party invite to a specific paired LAN peer.
    pub fn broadcast_party_invite_to_peer(
        &self,
        peer_installation_id: &str,
        payload: serde_json::Value,
    ) {
        let Ok(my_id) = self.lan_repo.get_or_init_identity() else {
            return;
        };
        let Ok(Some(peer)) = self.lan_repo.get_peer_auth(peer_installation_id) else {
            return;
        };
        if peer.peer.trust_status != LanTrustStatus::Paired {
            return;
        }
        let db = self.db.clone();
        let my_inst = my_id.installation_id;
        std::thread::spawn(move || {
            let _ = send_signed_to_peer(
                &db,
                &my_inst,
                &peer,
                "POST",
                "/api/v1/lan/sync/party-invite",
                &payload,
            );
        });
    }

    /// Fire-and-forget broadcast of an ETAPA 3 XSession update to all paired LAN peers
    /// via 4-factor HMAC-authenticated `POST /api/v1/lan/sync/xsession`.
    pub fn broadcast_xsession_to_paired_peers(
        &self,
        session: &crate::domain::xbox_multiplayer::XSessionRecord,
    ) {
        let Ok(my_id) = self.lan_repo.get_or_init_identity() else {
            return;
        };
        let Ok(payload) = serde_json::to_value(session) else {
            return;
        };
        let db = self.db.clone();
        let my_inst = my_id.installation_id;
        let peers = self.lan_repo.list_peers_auth().unwrap_or_default();
        std::thread::spawn(move || {
            for peer in peers {
                if peer.peer.trust_status == LanTrustStatus::Paired {
                    let _ = send_signed_to_peer(
                        &db,
                        &my_inst,
                        &peer,
                        "POST",
                        "/api/v1/lan/sync/xsession",
                        &payload,
                    );
                }
            }
        });
    }

    /// Fire-and-forget delivery of an ETAPA 3 Game Invite to the matching paired LAN peer
    /// (or all paired peers if recipient installation is not pinned) via 4-factor HMAC
    /// `POST /api/v1/lan/sync/game-invite`.
    pub fn broadcast_game_invite_to_peer(
        &self,
        peer_installation_id: Option<&str>,
        recipient_xuid: &str,
        payload: serde_json::Value,
    ) {
        let Ok(my_id) = self.lan_repo.get_or_init_identity() else {
            return;
        };
        let db = self.db.clone();
        let my_inst = my_id.installation_id;
        let all_peers = self.lan_repo.list_peers_auth().unwrap_or_default();
        let paired_peers: Vec<_> = all_peers
            .into_iter()
            .filter(|p| p.peer.trust_status == LanTrustStatus::Paired)
            .collect();
        let mut targets: Vec<_> = if let Some(pid) = peer_installation_id.filter(|s| !s.is_empty())
        {
            paired_peers
                .iter()
                .filter(|p| p.peer.installation_id == pid)
                .cloned()
                .collect()
        } else {
            paired_peers
                .iter()
                .filter(|p| {
                    p.peer
                        .active_profile_xuid
                        .eq_ignore_ascii_case(recipient_xuid)
                })
                .cloned()
                .collect()
        };
        if targets.is_empty() {
            targets = paired_peers;
        }
        std::thread::spawn(move || {
            for peer in targets {
                let _ = send_signed_to_peer(
                    &db,
                    &my_inst,
                    &peer,
                    "POST",
                    "/api/v1/lan/sync/game-invite",
                    &payload,
                );
            }
        });
    }

    // -------------------------------------------------------------------------
    // Cross-Installation LAN & System Link Sessions + Invites
    // -------------------------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    pub fn create_lan_session(
        &self,
        local_profile_id: Option<&str>,
        title_id_hex: Option<&str>,
        game_title: &str,
        session_mode: &str,
        max_players: i64,
        xnkid_hex: &str,
        xnkey_hex: &str,
        qos_payload_hex: &str,
    ) -> Result<LanSessionRecord, DomainError> {
        let profile = self
            .resolve_active_profile(local_profile_id)?
            .ok_or_else(|| DomainError::NotFound("nenhum perfil Xbox Live ativo".to_string()))?;
        let my_id = self.lan_repo.get_or_init_identity()?;
        let now = now_utc_rfc3339();
        let sess_id = Uuid::new_v4().to_string();
        let join_code = format!(
            "LAN-{}",
            Uuid::new_v4().simple().to_string()[..6].to_ascii_uppercase()
        );
        let mode = if session_mode == "lan_party" {
            "lan_party"
        } else {
            "system_link_lan"
        };

        let session = self.lan_repo.upsert_lan_session(UpsertLanSessionInput {
            id: sess_id,
            host_installation_id: my_id.installation_id.clone(),
            host_xuid: profile.xuid.clone(),
            host_gamertag: profile.gamertag.clone(),
            title_id_hex: title_id_hex.map(str::to_string),
            game_title: game_title.trim().to_string(),
            session_mode: mode.to_string(),
            status: "open".to_string(),
            max_players,
            join_code,
            host_lan_ip: my_id.local_lan_ip.clone(),
            system_link_port: my_id.system_link_port,
            xnkid_hex: xnkid_hex.to_string(),
            xnkey_hex: xnkey_hex.to_string(),
            qos_payload_hex: qos_payload_hex.to_string(),
            participants: vec![LanSessionParticipant {
                installation_id: my_id.installation_id.clone(),
                xuid: profile.xuid,
                gamertag: profile.gamertag,
                joined_at: now.clone(),
            }],
            created_at: now.clone(),
            updated_at: now,
        })?;

        self.propagate_session_to_paired_peers(&session);
        Ok(session)
    }

    pub fn join_lan_session(
        &self,
        local_profile_id: Option<&str>,
        session_id: &str,
    ) -> Result<LanSessionRecord, DomainError> {
        let profile = self
            .resolve_active_profile(local_profile_id)?
            .ok_or_else(|| DomainError::NotFound("nenhum perfil Xbox Live ativo".to_string()))?;
        let my_id = self.lan_repo.get_or_init_identity()?;
        let updated = self.lan_repo.join_lan_session(
            session_id,
            LanSessionParticipant {
                installation_id: my_id.installation_id.clone(),
                xuid: profile.xuid.clone(),
                gamertag: profile.gamertag.clone(),
                joined_at: now_utc_rfc3339(),
            },
        )?;

        if updated.host_installation_id != my_id.installation_id {
            if let Some(host_peer) = self.lan_repo.get_peer_auth(&updated.host_installation_id)? {
                let _ = send_signed_to_peer(
                    &self.db,
                    &my_id.installation_id,
                    &host_peer,
                    "POST",
                    "/api/v1/lan/sync/session-join",
                    &serde_json::json!({
                        "sessionId": session_id,
                        "xuid": profile.xuid,
                        "gamertag": profile.gamertag,
                    }),
                );
            }
        } else {
            self.propagate_session_to_paired_peers(&updated);
        }
        Ok(updated)
    }

    pub fn leave_lan_session(
        &self,
        local_profile_id: Option<&str>,
        session_id: &str,
    ) -> Result<LanSessionRecord, DomainError> {
        let profile = self
            .resolve_active_profile(local_profile_id)?
            .ok_or_else(|| DomainError::NotFound("nenhum perfil Xbox Live ativo".to_string()))?;
        let my_id = self.lan_repo.get_or_init_identity()?;
        let updated = self.lan_repo.leave_lan_session(session_id, &profile.xuid)?;

        if updated.host_installation_id != my_id.installation_id {
            if let Some(host_peer) = self.lan_repo.get_peer_auth(&updated.host_installation_id)? {
                let _ = send_signed_to_peer(
                    &self.db,
                    &my_id.installation_id,
                    &host_peer,
                    "POST",
                    "/api/v1/lan/sync/session-leave",
                    &serde_json::json!({
                        "sessionId": session_id,
                        "xuid": profile.xuid,
                    }),
                );
            }
        } else {
            self.propagate_session_to_paired_peers(&updated);
        }
        Ok(updated)
    }

    pub fn invite_peer_to_session(
        &self,
        local_profile_id: Option<&str>,
        session_id: &str,
        peer_installation_id: &str,
    ) -> Result<LanSessionInviteRecord, DomainError> {
        let profile = self
            .resolve_active_profile(local_profile_id)?
            .ok_or_else(|| DomainError::NotFound("nenhum perfil Xbox Live ativo".to_string()))?;
        let my_id = self.lan_repo.get_or_init_identity()?;
        let session = self
            .lan_repo
            .get_lan_session(session_id)?
            .ok_or_else(|| DomainError::NotFound(format!("sessao LAN {session_id}")))?;
        let peer_auth = self
            .lan_repo
            .get_peer_auth(peer_installation_id)?
            .ok_or_else(|| DomainError::NotFound(format!("peer LAN {peer_installation_id}")))?;
        if peer_auth.peer.trust_status != LanTrustStatus::Paired {
            return Err(DomainError::Validation(
                "pareie o computador LAN antes de enviar convites".to_string(),
            ));
        }

        let invite_id = Uuid::new_v4().to_string();
        let now = now_utc_rfc3339();
        let payload = serde_json::json!({
            "id": invite_id,
            "sessionId": session.id,
            "senderXuid": profile.xuid,
            "senderGamertag": profile.gamertag,
            "titleIdHex": session.title_id_hex,
            "gameTitle": session.game_title,
            "joinCode": session.join_code,
            "maxPlayers": session.max_players,
            "systemLinkPort": session.system_link_port,
            "xnkidHex": session.xnkid_hex,
            "xnkeyHex": session.xnkey_hex,
            "qosPayloadHex": session.qos_payload_hex,
        });

        let (status, resp) = send_signed_to_peer(
            &self.db,
            &my_id.installation_id,
            &peer_auth,
            "POST",
            "/api/v1/lan/sync/session-invite",
            &payload,
        )?;
        if status != 200 {
            let err = resp
                .get("error")
                .and_then(|v| v.as_str())
                .unwrap_or("falha ao enviar convite LAN");
            return Err(DomainError::Io(format!(
                "peer retornou HTTP {status}: {err}"
            )));
        }

        self.lan_repo.upsert_session_invite(UpsertLanInviteInput {
            id: invite_id,
            session_id: session.id,
            direction: "outgoing".to_string(),
            local_profile_id: profile.id,
            peer_installation_id: peer_auth.peer.installation_id,
            sender_xuid: profile.xuid,
            sender_gamertag: profile.gamertag,
            recipient_xuid: peer_auth.peer.active_profile_xuid,
            recipient_gamertag: peer_auth.peer.active_gamertag,
            title_id_hex: session.title_id_hex,
            game_title: session.game_title,
            join_code: session.join_code,
            status: "pending".to_string(),
            created_at: now,
        })
    }

    pub fn respond_session_invite(
        &self,
        invite_id: &str,
        action: &str,
    ) -> Result<LanSessionInviteRecord, DomainError> {
        let inv = self
            .lan_repo
            .get_session_invite(invite_id)?
            .ok_or_else(|| DomainError::NotFound(format!("convite LAN {invite_id}")))?;
        let status = match action {
            "accept" | "accepted" => "accepted",
            _ => "declined",
        };
        let updated = self.lan_repo.respond_session_invite(invite_id, status)?;
        if status == "accepted" {
            let _ = self.join_lan_session(Some(&inv.local_profile_id), &inv.session_id);
        }
        Ok(updated)
    }

    /// Profile-scoped variant binding session invite response to `local_profile_id`.
    pub fn respond_session_invite_for_profile(
        &self,
        local_profile_id: &str,
        invite_id: &str,
        action: &str,
    ) -> Result<LanSessionInviteRecord, DomainError> {
        let status = match action {
            "accept" | "accepted" => "accepted",
            _ => "declined",
        };
        let updated = self
            .lan_repo
            .respond_session_invite_for_profile(local_profile_id, invite_id, status)?;
        if status == "accepted" {
            let _ = self.join_lan_session(Some(local_profile_id), &updated.session_id);
        }
        Ok(updated)
    }

    /// Announces or updates an active System Link host session reported by Xenia (`XNetQosListen`).
    #[allow(clippy::too_many_arguments)]
    pub fn announce_system_link_host(
        &self,
        local_profile_id: Option<&str>,
        title_id_hex: Option<&str>,
        game_title: &str,
        xnkid_hex: &str,
        xnkey_hex: &str,
        qos_payload_hex: &str,
        system_link_port: Option<u16>,
    ) -> Result<LanSessionRecord, DomainError> {
        let profile = self
            .resolve_active_profile(local_profile_id)?
            .ok_or_else(|| DomainError::NotFound("nenhum perfil Xbox Live ativo".to_string()))?;
        let my_id = self.lan_repo.get_or_init_identity()?;
        let now = now_utc_rfc3339();
        let existing = self.lan_repo.list_lan_sessions()?.into_iter().find(|s| {
            s.host_installation_id == my_id.installation_id
                && s.status != "closed"
                && ((!xnkid_hex.is_empty() && s.xnkid_hex.eq_ignore_ascii_case(xnkid_hex))
                    || (xnkid_hex.is_empty() && s.session_mode == "system_link_lan"))
        });
        let (sess_id, join_code, created_at, participants) = if let Some(prev) = existing {
            (prev.id, prev.join_code, prev.created_at, prev.participants)
        } else {
            (
                Uuid::new_v4().to_string(),
                format!(
                    "SLK-{}",
                    Uuid::new_v4().simple().to_string()[..6].to_ascii_uppercase()
                ),
                now.clone(),
                vec![LanSessionParticipant {
                    installation_id: my_id.installation_id.clone(),
                    xuid: profile.xuid.clone(),
                    gamertag: profile.gamertag.clone(),
                    joined_at: now.clone(),
                }],
            )
        };
        let session = self.lan_repo.upsert_lan_session(UpsertLanSessionInput {
            id: sess_id,
            host_installation_id: my_id.installation_id,
            host_xuid: profile.xuid,
            host_gamertag: profile.gamertag,
            title_id_hex: title_id_hex.map(str::to_string),
            game_title: game_title.trim().to_string(),
            session_mode: "system_link_lan".to_string(),
            status: "open".to_string(),
            max_players: 16,
            join_code,
            host_lan_ip: my_id.local_lan_ip,
            system_link_port: system_link_port.unwrap_or(my_id.system_link_port),
            xnkid_hex: xnkid_hex.to_string(),
            xnkey_hex: xnkey_hex.to_string(),
            qos_payload_hex: qos_payload_hex.to_string(),
            participants,
            created_at,
            updated_at: now,
        })?;
        self.propagate_session_to_paired_peers(&session);
        Ok(session)
    }

    /// Reconciles live presence & open sessions from all paired LAN peers (used on startup/reconnect).
    pub fn reconcile_all_paired_peers(&self) -> Result<usize, DomainError> {
        let my_id = self.lan_repo.get_or_init_identity()?;
        let peers = self.lan_repo.list_peers_auth()?;
        let mut synced = 0usize;
        for p in peers {
            if p.peer.trust_status != LanTrustStatus::Paired {
                continue;
            }
            if let Ok((200, state)) = send_signed_to_peer(
                &self.db,
                &my_id.installation_id,
                &p,
                "GET",
                "/api/v1/lan/sync/state",
                &serde_json::json!({}),
            ) {
                synced += 1;
                if let Some(ap) = state.get("activeProfile").and_then(|v| v.as_object()) {
                    let remote_xuid = ap
                        .get("xuid")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let remote_gt = ap
                        .get("gamertag")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let remote_gs = ap.get("gamerscore").and_then(|v| v.as_i64()).unwrap_or(0);
                    let _ = self.lan_repo.upsert_authenticated_peer(DiscoveredPeerInput {
                        installation_id: p.peer.installation_id.clone(),
                        display_name: p.peer.display_name.clone(),
                        identity_fingerprint: p.peer.identity_fingerprint.clone(),
                        last_ip: p.peer.last_ip.clone(),
                        lan_http_port: p.peer.lan_http_port,
                        system_link_port: state
                            .get("systemLinkPort")
                            .and_then(|v| v.as_u64())
                            .map(|v| v as u16)
                            .unwrap_or(p.peer.system_link_port),
                        active_profile_xuid: remote_xuid.clone(),
                        active_gamertag: remote_gt.clone(),
                        active_gamerscore: remote_gs,
                        presence_state: ap
                            .get("presenceState")
                            .and_then(|v| v.as_str())
                            .unwrap_or("online")
                            .to_string(),
                        current_title_id_hex: p.peer.current_title_id_hex.clone(),
                        current_game_title: ap
                            .get("activityText")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                    });
                    if let Some(av_b64) = ap.get("avatarManifestB64").and_then(|v| v.as_str()) {
                        if let Some(raw) =
                            crate::domain::xbox_live::decode_base64_bounded(av_b64, 1024)
                        {
                            if raw.len()
                                == crate::infrastructure::db::xbox_phase7_repo::X_AVATAR_METADATA_BYTES
                                && !remote_xuid.is_empty()
                            {
                                let phase7_repo =
                                    crate::infrastructure::db::xbox_phase7_repo::XboxPhase7Repository::new(
                                        self.db.clone(),
                                    );
                                let _ = phase7_repo.upsert_remote_avatar_manifest(
                                    &p.peer.installation_id,
                                    &remote_xuid,
                                    &remote_gt,
                                    &raw,
                                    None,
                                );
                            }
                        }
                    }
                    if let Some(arr) = state.get("recentAchievements").and_then(|v| v.as_array()) {
                        let items: Vec<
                            crate::infrastructure::db::xbox_achievements_repo::RemotePeerAchievementInput,
                        > = arr
                            .iter()
                            .filter_map(|v| serde_json::from_value(v.clone()).ok())
                            .collect();
                        if !items.is_empty() && !remote_xuid.is_empty() {
                            let ach_repo =
                                crate::infrastructure::db::xbox_achievements_repo::XboxAchievementsRepository::new(
                                    self.db.clone(),
                                );
                            let _ = ach_repo.upsert_remote_peer_achievements(
                                &p.peer.installation_id,
                                &remote_xuid,
                                &remote_gt,
                                Some(remote_gs),
                                &items,
                            );
                        }
                    }
                }
                if let Some(arr) = state.get("openSessions").and_then(|v| v.as_array()) {
                    for s in arr {
                        let Ok(rec) = serde_json::from_value::<LanSessionRecord>(s.clone()) else {
                            continue;
                        };
                        let _ = self.lan_repo.upsert_lan_session(UpsertLanSessionInput {
                            id: rec.id,
                            host_installation_id: rec.host_installation_id,
                            host_xuid: rec.host_xuid,
                            host_gamertag: rec.host_gamertag,
                            title_id_hex: rec.title_id_hex,
                            game_title: rec.game_title,
                            session_mode: rec.session_mode,
                            status: rec.status,
                            max_players: rec.max_players,
                            join_code: rec.join_code,
                            host_lan_ip: p.peer.last_ip.clone(),
                            system_link_port: rec.system_link_port,
                            xnkid_hex: rec.xnkid_hex,
                            xnkey_hex: rec.xnkey_hex,
                            qos_payload_hex: rec.qos_payload_hex,
                            participants: rec.participants,
                            created_at: rec.created_at,
                            updated_at: rec.updated_at,
                        });
                    }
                }
            }
        }
        Ok(synced)
    }

    fn propagate_session_to_paired_peers(&self, session: &LanSessionRecord) {
        let Ok(my_id) = self.lan_repo.get_or_init_identity() else {
            return;
        };
        let Ok(payload) = serde_json::to_value(session) else {
            return;
        };
        let peers = self.lan_repo.list_peers_auth().unwrap_or_default();
        for peer in peers {
            if peer.peer.trust_status == LanTrustStatus::Paired {
                let _ = send_signed_to_peer(
                    &self.db,
                    &my_id.installation_id,
                    &peer,
                    "POST",
                    "/api/v1/lan/sync/session-upsert",
                    &payload,
                );
            }
        }
    }

    fn resolve_active_profile(
        &self,
        profile_id: Option<&str>,
    ) -> Result<Option<crate::domain::xbox_live::XboxLiveProfile>, DomainError> {
        let profiles = self.live_repo.list_profiles()?;
        Ok(profile_id
            .and_then(|id| profiles.iter().find(|p| p.id == id))
            .or_else(|| profiles.iter().find(|p| p.is_active))
            .or_else(|| profiles.iter().find(|p| p.is_primary))
            .or_else(|| profiles.first())
            .cloned())
    }

    fn resolve_active_profile_id(
        &self,
        profile_id: Option<&str>,
    ) -> Result<Option<String>, DomainError> {
        Ok(self.resolve_active_profile(profile_id)?.map(|p| p.id))
    }
}

impl XboxLanBridge for XboxLanService {
    fn get_overview(
        &self,
        profile_id: Option<&str>,
    ) -> Result<XboxLanNetworkOverviewDto, DomainError> {
        XboxLanService::get_overview(self, profile_id)
    }

    fn rotate_pairing_code(&self) -> Result<LanInstallationIdentity, DomainError> {
        XboxLanService::rotate_pairing_code(self)
    }

    fn pair_with_peer(
        &self,
        peer_installation_id: Option<&str>,
        peer_ip: Option<&str>,
        peer_port: Option<u16>,
        pairing_code: &str,
    ) -> Result<LanPeerRecord, DomainError> {
        XboxLanService::pair_with_peer(self, peer_installation_id, peer_ip, peer_port, pairing_code)
    }

    fn revoke_peer(&self, peer_installation_id: &str) -> Result<LanPeerRecord, DomainError> {
        XboxLanService::revoke_peer(self, peer_installation_id)
    }

    fn send_friend_request_to_peer(
        &self,
        local_profile_id: Option<&str>,
        peer_installation_id: &str,
        message: &str,
    ) -> Result<LanRemoteFriendRequestRecord, DomainError> {
        XboxLanService::send_friend_request_to_peer(
            self,
            local_profile_id,
            peer_installation_id,
            message,
        )
    }

    fn respond_remote_friend_request(
        &self,
        request_id: &str,
        action: &str,
    ) -> Result<LanRemoteFriendRequestRecord, DomainError> {
        XboxLanService::respond_remote_friend_request(self, request_id, action)
    }

    fn remove_remote_friend(
        &self,
        local_profile_id: &str,
        remote_xuid: &str,
        peer_installation_id: Option<&str>,
    ) -> Result<(), DomainError> {
        XboxLanService::remove_remote_friend(
            self,
            local_profile_id,
            remote_xuid,
            peer_installation_id,
        )
    }

    fn send_message_to_peer(
        &self,
        local_profile_id: Option<&str>,
        peer_installation_id: &str,
        subject: &str,
        body: &str,
        message_type: &str,
    ) -> Result<LanRemoteMessageRecord, DomainError> {
        XboxLanService::send_message_to_peer(
            self,
            local_profile_id,
            peer_installation_id,
            subject,
            body,
            message_type,
        )
    }

    fn broadcast_presence_to_paired_peers(
        &self,
        xuid: &str,
        gamertag: &str,
        gamerscore: i64,
        presence_state: &str,
        title_id_hex: Option<&str>,
        game_title: &str,
    ) {
        XboxLanService::broadcast_presence_to_paired_peers(
            self,
            xuid,
            gamertag,
            gamerscore,
            presence_state,
            title_id_hex,
            game_title,
        );
    }

    fn broadcast_achievements_to_paired_peers(&self, profile_id: &str) {
        XboxLanService::broadcast_achievements_to_paired_peers(self, profile_id);
    }

    fn broadcast_avatar_manifest_to_paired_peers(
        &self,
        xuid: &str,
        gamertag: &str,
        manifest_b64: &str,
        body_type_code: i64,
    ) {
        XboxLanService::broadcast_avatar_manifest_to_paired_peers(
            self,
            xuid,
            gamertag,
            manifest_b64,
            body_type_code,
        );
    }

    fn broadcast_party_update_to_paired_peers(
        &self,
        party: &crate::infrastructure::db::xbox_phase7_repo::UniversalPartyRecord,
    ) {
        XboxLanService::broadcast_party_update_to_paired_peers(self, party);
    }

    fn broadcast_party_disband_to_paired_peers(
        &self,
        party_id: &str,
        leader_xuid: &str,
        leader_gamertag: &str,
    ) {
        XboxLanService::broadcast_party_disband_to_paired_peers(
            self,
            party_id,
            leader_xuid,
            leader_gamertag,
        );
    }

    fn broadcast_party_invite_to_peer(
        &self,
        peer_installation_id: &str,
        payload: serde_json::Value,
    ) {
        XboxLanService::broadcast_party_invite_to_peer(self, peer_installation_id, payload);
    }

    fn broadcast_xsession_to_paired_peers(
        &self,
        session: &crate::domain::xbox_multiplayer::XSessionRecord,
    ) {
        XboxLanService::broadcast_xsession_to_paired_peers(self, session);
    }

    fn broadcast_game_invite_to_peer(
        &self,
        peer_installation_id: Option<&str>,
        recipient_xuid: &str,
        payload: serde_json::Value,
    ) {
        XboxLanService::broadcast_game_invite_to_peer(
            self,
            peer_installation_id,
            recipient_xuid,
            payload,
        );
    }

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
    ) -> Result<LanSessionRecord, DomainError> {
        XboxLanService::create_lan_session(
            self,
            local_profile_id,
            title_id_hex,
            game_title,
            session_mode,
            max_players,
            xnkid_hex,
            xnkey_hex,
            qos_payload_hex,
        )
    }

    fn join_lan_session(
        &self,
        local_profile_id: Option<&str>,
        session_id: &str,
    ) -> Result<LanSessionRecord, DomainError> {
        XboxLanService::join_lan_session(self, local_profile_id, session_id)
    }

    fn leave_lan_session(
        &self,
        local_profile_id: Option<&str>,
        session_id: &str,
    ) -> Result<LanSessionRecord, DomainError> {
        XboxLanService::leave_lan_session(self, local_profile_id, session_id)
    }

    fn invite_peer_to_session(
        &self,
        local_profile_id: Option<&str>,
        session_id: &str,
        peer_installation_id: &str,
    ) -> Result<LanSessionInviteRecord, DomainError> {
        XboxLanService::invite_peer_to_session(
            self,
            local_profile_id,
            session_id,
            peer_installation_id,
        )
    }

    fn respond_session_invite(
        &self,
        invite_id: &str,
        action: &str,
    ) -> Result<LanSessionInviteRecord, DomainError> {
        XboxLanService::respond_session_invite(self, invite_id, action)
    }

    fn announce_system_link_host(
        &self,
        local_profile_id: Option<&str>,
        title_id_hex: Option<&str>,
        game_title: &str,
        xnkid_hex: &str,
        xnkey_hex: &str,
        qos_payload_hex: &str,
        system_link_port: Option<u16>,
    ) -> Result<LanSessionRecord, DomainError> {
        XboxLanService::announce_system_link_host(
            self,
            local_profile_id,
            title_id_hex,
            game_title,
            xnkid_hex,
            xnkey_hex,
            qos_payload_hex,
            system_link_port,
        )
    }

    fn reconcile_all_paired_peers(&self) -> Result<usize, DomainError> {
        XboxLanService::reconcile_all_paired_peers(self)
    }
}

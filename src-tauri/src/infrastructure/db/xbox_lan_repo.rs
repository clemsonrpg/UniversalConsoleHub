use chrono::{Duration as ChronoDuration, Utc};
use rusqlite::{params, OptionalExtension};
use uuid::Uuid;

use crate::domain::error::DomainError;
use crate::domain::player::now_utc_rfc3339;
use crate::domain::xbox_lan::{
    constant_time_eq, derive_system_link_identity, sha256_bytes_hex, LanInstallationIdentity,
    LanPeerAuthMaterial, LanPeerRecord, LanRemoteFriendRequestRecord, LanRemoteMessageRecord,
    LanSessionInviteRecord, LanSessionParticipant, LanSessionRecord, LanTrustStatus,
    SystemLinkPeerEndpoint, DEFAULT_LAN_DISCOVERY_PORT, DEFAULT_LAN_HTTP_PORT,
    DEFAULT_SYSTEM_LINK_PORT,
};
use crate::domain::xbox_live::{validate_xbox_title_id, validate_xbox_xuid, XboxPresenceState};

use super::manager::DatabaseManager;

/// Default TTL for 6-digit LAN/Internet pairing PINs (10 minutes).
pub const DEFAULT_PAIRING_PIN_TTL_MINS: i64 = 10;

#[derive(Debug, Clone)]
pub struct DiscoveredPeerInput {
    pub installation_id: String,
    pub display_name: String,
    pub identity_fingerprint: String,
    pub last_ip: String,
    pub lan_http_port: u16,
    pub system_link_port: u16,
    pub active_profile_xuid: String,
    pub active_gamertag: String,
    pub active_gamerscore: i64,
    pub presence_state: String,
    pub current_title_id_hex: Option<String>,
    pub current_game_title: String,
}

#[derive(Debug, Clone)]
pub struct UpsertRemoteFriendRequestInput {
    pub id: String,
    pub direction: String,
    pub local_profile_id: String,
    pub peer_installation_id: String,
    pub remote_xuid: String,
    pub remote_gamertag: String,
    pub remote_gamerscore: i64,
    pub message: String,
    pub status: String,
    pub created_at: String,
}

#[derive(Debug, Clone)]
pub struct RecordRemoteMessageInput {
    pub id: String,
    pub local_profile_id: String,
    pub peer_installation_id: String,
    pub direction: String,
    pub sender_xuid: String,
    pub sender_gamertag: String,
    pub recipient_xuid: String,
    pub recipient_gamertag: String,
    pub subject: String,
    pub body: String,
    pub message_type: String,
    pub sent_at: String,
}

#[derive(Debug, Clone)]
pub struct UpsertLanSessionInput {
    pub id: String,
    pub host_installation_id: String,
    pub host_xuid: String,
    pub host_gamertag: String,
    pub title_id_hex: Option<String>,
    pub game_title: String,
    pub session_mode: String,
    pub status: String,
    pub max_players: i64,
    pub join_code: String,
    pub host_lan_ip: String,
    pub system_link_port: u16,
    pub xnkid_hex: String,
    pub xnkey_hex: String,
    pub qos_payload_hex: String,
    pub participants: Vec<LanSessionParticipant>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone)]
pub struct UpsertLanInviteInput {
    pub id: String,
    pub session_id: String,
    pub direction: String,
    pub local_profile_id: String,
    pub peer_installation_id: String,
    pub sender_xuid: String,
    pub sender_gamertag: String,
    pub recipient_xuid: String,
    pub recipient_gamertag: String,
    pub title_id_hex: Option<String>,
    pub game_title: String,
    pub join_code: String,
    pub status: String,
    pub created_at: String,
}

#[derive(Clone)]
pub struct XboxLanRepository {
    db: DatabaseManager,
}

impl XboxLanRepository {
    pub fn new(db: DatabaseManager) -> Self {
        Self { db }
    }

    pub fn detect_local_lan_ip() -> String {
        if let Ok(sock) = std::net::UdpSocket::bind("0.0.0.0:0") {
            if sock.connect("8.8.8.8:80").is_ok() {
                if let Ok(addr) = sock.local_addr() {
                    if let std::net::IpAddr::V4(v4) = addr.ip() {
                        if !v4.is_loopback() && !v4.is_unspecified() {
                            return v4.to_string();
                        }
                    }
                }
            }
        }
        "127.0.0.1".to_string()
    }

    fn generate_six_digit_code() -> String {
        // Unbiased 20-bit rejection sampling over OS CSPRNG bytes (UUID v4 bytes 0..3 carry
        // 24 pure random bits, avoiding the fixed RFC 4122 version/variant bits in bytes 6 & 8).
        loop {
            let b = *Uuid::new_v4().as_bytes();
            let sample = ((u32::from(b[0]) << 12)
                | (u32::from(b[1]) << 4)
                | (u32::from(b[2]) >> 4))
                & 0x000F_FFFF;
            if sample < 1_000_000 {
                return format!("{sample:06}");
            }
        }
    }

    fn default_host_display_name() -> String {
        let host = std::env::var("COMPUTERNAME")
            .or_else(|_| std::env::var("HOSTNAME"))
            .unwrap_or_else(|_| "Xbox360-PC".to_string());
        let trimmed = host.trim();
        if trimmed.is_empty() {
            "Xbox360-PC".to_string()
        } else {
            trimmed.chars().take(48).collect()
        }
    }

    pub fn get_or_init_identity(&self) -> Result<LanInstallationIdentity, DomainError> {
        let local_ip = Self::detect_local_lan_ip();
        let env_lan_port = std::env::var("UCH_LAN_PORT")
            .ok()
            .and_then(|s| s.parse::<u16>().ok())
            .filter(|&p| p >= 1024);
        let env_disc_port = std::env::var("UCH_DISCOVERY_PORT")
            .ok()
            .and_then(|s| s.parse::<u16>().ok())
            .filter(|&p| p >= 1024);
        let env_sl_port = std::env::var("UCH_SYSTEM_LINK_PORT")
            .ok()
            .and_then(|s| s.parse::<u16>().ok())
            .filter(|&p| p >= 1024);
        let env_name = std::env::var("UCH_HUB_NAME")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        self.db.with_connection(|conn| {
            let existing: Option<LanInstallationIdentity> = conn
                .query_row(
                    "SELECT installation_id, display_name, identity_fingerprint, lan_enabled,
                            lan_http_port, discovery_port, system_link_port, pairing_code,
                            pairing_code_expires_at, created_at, updated_at
                     FROM xbox_lan_identity WHERE id = 1",
                    [],
                    |r| {
                        Ok(LanInstallationIdentity {
                            installation_id: r.get(0)?,
                            display_name: r.get(1)?,
                            identity_fingerprint: r.get(2)?,
                            lan_enabled: r.get::<_, i64>(3)? != 0,
                            lan_http_port: r.get::<_, i64>(4)? as u16,
                            discovery_port: r.get::<_, i64>(5)? as u16,
                            system_link_port: r.get::<_, i64>(6)? as u16,
                            pairing_code: r.get(7)?,
                            pairing_code_expires_at: r.get(8)?,
                            local_lan_ip: local_ip.clone(),
                            created_at: r.get(9)?,
                            updated_at: r.get(10)?,
                        })
                    },
                )
                .optional()
                .map_err(|e| DomainError::Database(e.to_string()))?;

            if let Some(mut id) = existing {
                let mut changed = false;
                if let Some(p) = env_lan_port {
                    if id.lan_http_port != p {
                        id.lan_http_port = p;
                        changed = true;
                    }
                }
                if let Some(p) = env_disc_port {
                    if id.discovery_port != p {
                        id.discovery_port = p;
                        changed = true;
                    }
                }
                if let Some(p) = env_sl_port {
                    if id.system_link_port != p {
                        id.system_link_port = p;
                        changed = true;
                    }
                }
                if let Some(ref name) = env_name {
                    if &id.display_name != name {
                        id.display_name = name.clone();
                        changed = true;
                    }
                }
                // Rotate expired pairing codes automatically
                let now = now_utc_rfc3339();
                if id.pairing_code_expires_at <= now {
                    id.pairing_code = Self::generate_six_digit_code();
                    id.pairing_code_expires_at =
                        (Utc::now() + ChronoDuration::minutes(DEFAULT_PAIRING_PIN_TTL_MINS))
                            .format("%Y-%m-%dT%H:%M:%SZ")
                            .to_string();
                    changed = true;
                }
                if changed {
                    id.updated_at = now;
                    conn.execute(
                        "UPDATE xbox_lan_identity
                         SET display_name = ?1, lan_http_port = ?2, discovery_port = ?3,
                             system_link_port = ?4, pairing_code = ?5, pairing_code_expires_at = ?6,
                             updated_at = ?7
                         WHERE id = 1",
                        params![
                            id.display_name,
                            id.lan_http_port as i64,
                            id.discovery_port as i64,
                            id.system_link_port as i64,
                            id.pairing_code,
                            id.pairing_code_expires_at,
                            id.updated_at,
                        ],
                    )
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                }
                return Ok(id);
            }

            let now = now_utc_rfc3339();
            let installation_id = Uuid::new_v4().to_string();
            let display_name = env_name.unwrap_or_else(Self::default_host_display_name);
            let secret_seed_hex = sha256_bytes_hex(
                format!("{}:{}:{}", Uuid::new_v4(), Uuid::new_v4(), now).as_bytes(),
            );
            let identity_fingerprint = sha256_bytes_hex(
                format!("uch-inst-fp-v1:{installation_id}:{secret_seed_hex}").as_bytes(),
            );
            let lan_http_port = env_lan_port.unwrap_or(DEFAULT_LAN_HTTP_PORT);
            let discovery_port = env_disc_port.unwrap_or(DEFAULT_LAN_DISCOVERY_PORT);
            let system_link_port = env_sl_port.unwrap_or(DEFAULT_SYSTEM_LINK_PORT);
            let pairing_code = Self::generate_six_digit_code();
            let pairing_code_expires_at =
                (Utc::now() + ChronoDuration::minutes(DEFAULT_PAIRING_PIN_TTL_MINS))
                    .format("%Y-%m-%dT%H:%M:%SZ")
                    .to_string();

            conn.execute(
                "INSERT INTO xbox_lan_identity (
                    id, installation_id, display_name, secret_seed_hex, identity_fingerprint,
                    lan_enabled, lan_http_port, discovery_port, system_link_port,
                    pairing_code, pairing_code_expires_at, created_at, updated_at
                 ) VALUES (1, ?1, ?2, ?3, ?4, 1, ?5, ?6, ?7, ?8, ?9, ?10, ?10)",
                params![
                    installation_id,
                    display_name,
                    secret_seed_hex,
                    identity_fingerprint,
                    lan_http_port as i64,
                    discovery_port as i64,
                    system_link_port as i64,
                    pairing_code,
                    pairing_code_expires_at,
                    now,
                ],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;

            Ok(LanInstallationIdentity {
                installation_id,
                display_name,
                identity_fingerprint,
                lan_enabled: true,
                lan_http_port,
                discovery_port,
                system_link_port,
                pairing_code,
                pairing_code_expires_at,
                local_lan_ip: local_ip,
                created_at: now.clone(),
                updated_at: now,
            })
        })
    }

    pub fn update_bound_lan_http_port(&self, actual_port: u16) -> Result<(), DomainError> {
        let now = now_utc_rfc3339();
        self.db.with_connection(|conn| {
            conn.execute(
                "UPDATE xbox_lan_identity SET lan_http_port = ?1, updated_at = ?2 WHERE id = 1",
                params![actual_port as i64, now],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(())
        })
    }

    pub fn configure_identity_for_instance(
        &self,
        display_name: &str,
        lan_http_port: u16,
        discovery_port: u16,
        system_link_port: u16,
    ) -> Result<LanInstallationIdentity, DomainError> {
        let _ = self.get_or_init_identity()?;
        let now = now_utc_rfc3339();
        self.db.with_connection(|conn| {
            conn.execute(
                "UPDATE xbox_lan_identity
                 SET display_name = ?1, lan_http_port = ?2, discovery_port = ?3,
                     system_link_port = ?4, updated_at = ?5
                 WHERE id = 1",
                params![
                    display_name.trim(),
                    lan_http_port as i64,
                    discovery_port as i64,
                    system_link_port as i64,
                    now,
                ],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(())
        })?;
        self.get_or_init_identity()
    }

    pub fn rotate_pairing_code(&self) -> Result<LanInstallationIdentity, DomainError> {
        let _ = self.get_or_init_identity()?;
        let new_code = Self::generate_six_digit_code();
        let expires = (Utc::now() + ChronoDuration::minutes(DEFAULT_PAIRING_PIN_TTL_MINS))
            .format("%Y-%m-%dT%H:%M:%SZ")
            .to_string();
        let now = now_utc_rfc3339();
        self.db.with_connection(|conn| {
            conn.execute(
                "UPDATE xbox_lan_identity
                 SET pairing_code = ?1, pairing_code_expires_at = ?2, updated_at = ?3
                 WHERE id = 1",
                params![new_code, expires, now],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(())
        })?;
        self.get_or_init_identity()
    }

    fn sync_paired_peer_projections(
        conn: &rusqlite::Connection,
        input: &DiscoveredPeerInput,
        presence: &str,
        clean_title: Option<&str>,
        now: &str,
    ) {
        if input.active_profile_xuid.is_empty() {
            return;
        }
        let act = if !input.current_game_title.is_empty() && presence == "playing" {
            format!("Jogando {}", input.current_game_title)
        } else if !input.current_game_title.is_empty() {
            input.current_game_title.clone()
        } else {
            format!("LAN ({})", input.display_name)
        };
        let _ = conn.execute(
            "UPDATE xbox_live_friends
             SET friend_gamertag = ?2, gamerscore = ?3, presence_state = ?4,
                 current_activity = ?5
             WHERE friend_xuid = ?1 AND friend_profile_id IS NULL",
            params![
                input.active_profile_xuid,
                input.active_gamertag,
                input.active_gamerscore.max(0),
                presence,
                act,
            ],
        );
        if !input.active_gamertag.trim().is_empty() {
            let _ = conn.execute(
                "UPDATE xbox_live_party_members
                 SET member_gamertag = ?2,
                     presence_state = ?3,
                     presence_activity_text = ?4,
                     current_title_id_hex = COALESCE(?5, current_title_id_hex),
                     last_heartbeat_at = ?6,
                     connection_state = 'connected'
                 WHERE upper(member_xuid) = upper(?1)
                   AND party_id IN (SELECT id FROM xbox_live_parties WHERE status != 'closed')",
                params![
                    input.active_profile_xuid,
                    input.active_gamertag,
                    presence,
                    act,
                    clean_title,
                    now,
                ],
            );
            let _ = conn.execute(
                "UPDATE xbox_live_parties
                 SET leader_gamertag = ?2, updated_at = ?3
                 WHERE upper(leader_xuid) = upper(?1) AND status != 'closed'",
                params![input.active_profile_xuid, input.active_gamertag, now],
            );
        }
    }

    /// Upserts a peer from unauthenticated discovery (e.g., UDP LAN beacon).
    ///
    /// Security invariant (C3): When a peer is already `paired`, NEVER overwrite its
    /// `identity_fingerprint`, `last_ip`, or `lan_http_port` from an unauthenticated source.
    /// Non-trust presence/liveness metadata is refreshed ONLY if `identity_fingerprint` matches
    /// in constant time; otherwise the paired peer record is left completely untouched.
    pub fn upsert_discovered_peer(
        &self,
        input: DiscoveredPeerInput,
    ) -> Result<LanPeerRecord, DomainError> {
        let clean_title = input
            .current_title_id_hex
            .as_deref()
            .and_then(|s| validate_xbox_title_id(s).ok());
        let presence = XboxPresenceState::parse(&input.presence_state)
            .unwrap_or(XboxPresenceState::Online)
            .as_str()
            .to_string();
        let now = now_utc_rfc3339();

        self.db.with_connection(|conn| {
            let exists: Option<(String, String)> = conn
                .query_row(
                    "SELECT trust_status, identity_fingerprint
                     FROM xbox_lan_peers WHERE installation_id = ?1",
                    params![input.installation_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(|e| DomainError::Database(e.to_string()))?;

            if let Some((trust, stored_fp)) = exists {
                if trust == "paired" {
                    // Protect paired peers from UDP beacon hijack: never overwrite
                    // identity_fingerprint, last_ip, or lan_http_port!
                    if !stored_fp.is_empty()
                        && !constant_time_eq(&stored_fp, &input.identity_fingerprint)
                    {
                        return Ok(());
                    }
                    conn.execute(
                        "UPDATE xbox_lan_peers
                         SET display_name = ?2, system_link_port = ?3,
                             active_profile_xuid = ?4, active_gamertag = ?5,
                             active_gamerscore = ?6, presence_state = ?7,
                             current_title_id_hex = ?8, current_game_title = ?9,
                             is_online = 1, last_seen_at = ?10, updated_at = ?10
                         WHERE installation_id = ?1 AND trust_status = 'paired'",
                        params![
                            input.installation_id,
                            input.display_name,
                            input.system_link_port as i64,
                            input.active_profile_xuid,
                            input.active_gamertag,
                            input.active_gamerscore.max(0),
                            presence,
                            clean_title,
                            input.current_game_title,
                            now,
                        ],
                    )
                    .map_err(|e| DomainError::Database(e.to_string()))?;

                    Self::sync_paired_peer_projections(
                        conn,
                        &input,
                        &presence,
                        clean_title.as_deref(),
                        &now,
                    );
                } else {
                    conn.execute(
                        "UPDATE xbox_lan_peers
                         SET display_name = ?2, identity_fingerprint = ?3, last_ip = ?4,
                             lan_http_port = ?5, system_link_port = ?6,
                             active_profile_xuid = ?7, active_gamertag = ?8,
                             active_gamerscore = ?9, presence_state = ?10,
                             current_title_id_hex = ?11, current_game_title = ?12,
                             is_online = 1, last_seen_at = ?13, updated_at = ?13
                         WHERE installation_id = ?1",
                        params![
                            input.installation_id,
                            input.display_name,
                            input.identity_fingerprint,
                            input.last_ip,
                            input.lan_http_port as i64,
                            input.system_link_port as i64,
                            input.active_profile_xuid,
                            input.active_gamertag,
                            input.active_gamerscore.max(0),
                            presence,
                            clean_title,
                            input.current_game_title,
                            now,
                        ],
                    )
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                }
            } else {
                conn.execute(
                    "INSERT INTO xbox_lan_peers (
                        installation_id, display_name, identity_fingerprint, last_ip,
                        lan_http_port, system_link_port, active_profile_xuid, active_gamertag,
                        active_gamerscore, presence_state, current_title_id_hex, current_game_title,
                        trust_status, is_online, last_seen_at, created_at, updated_at
                     ) VALUES (
                        ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12,
                        'discovered', 1, ?13, ?13, ?13
                     )",
                    params![
                        input.installation_id,
                        input.display_name,
                        input.identity_fingerprint,
                        input.last_ip,
                        input.lan_http_port as i64,
                        input.system_link_port as i64,
                        input.active_profile_xuid,
                        input.active_gamertag,
                        input.active_gamerscore.max(0),
                        presence,
                        clean_title,
                        input.current_game_title,
                        now,
                    ],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            }
            Ok(())
        })?;

        self.get_peer(&input.installation_id)?
            .ok_or_else(|| DomainError::NotFound(format!("lan peer {}", input.installation_id)))
    }

    /// Upserts a peer strictly from a cryptographically verified source (PIN-verified pairing
    /// handshake or 4-factor HMAC-SHA256 authenticated LAN sync). Allowed to update routing
    /// endpoints (`last_ip`, `lan_http_port`) and `identity_fingerprint` for paired peers.
    pub fn upsert_authenticated_peer(
        &self,
        input: DiscoveredPeerInput,
    ) -> Result<LanPeerRecord, DomainError> {
        let clean_title = input
            .current_title_id_hex
            .as_deref()
            .and_then(|s| validate_xbox_title_id(s).ok());
        let presence = XboxPresenceState::parse(&input.presence_state)
            .unwrap_or(XboxPresenceState::Online)
            .as_str()
            .to_string();
        let now = now_utc_rfc3339();

        self.db.with_connection(|conn| {
            let exists: Option<String> = conn
                .query_row(
                    "SELECT trust_status FROM xbox_lan_peers WHERE installation_id = ?1",
                    params![input.installation_id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| DomainError::Database(e.to_string()))?;

            if let Some(trust) = exists {
                conn.execute(
                    "UPDATE xbox_lan_peers
                     SET display_name = ?2, identity_fingerprint = ?3, last_ip = ?4,
                         lan_http_port = ?5, system_link_port = ?6,
                         active_profile_xuid = ?7, active_gamertag = ?8,
                         active_gamerscore = ?9, presence_state = ?10,
                         current_title_id_hex = ?11, current_game_title = ?12,
                         is_online = 1, last_seen_at = ?13, updated_at = ?13
                     WHERE installation_id = ?1",
                    params![
                        input.installation_id,
                        input.display_name,
                        input.identity_fingerprint,
                        input.last_ip,
                        input.lan_http_port as i64,
                        input.system_link_port as i64,
                        input.active_profile_xuid,
                        input.active_gamertag,
                        input.active_gamerscore.max(0),
                        presence,
                        clean_title,
                        input.current_game_title,
                        now,
                    ],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;

                if trust == "paired" {
                    Self::sync_paired_peer_projections(
                        conn,
                        &input,
                        &presence,
                        clean_title.as_deref(),
                        &now,
                    );
                }
            } else {
                conn.execute(
                    "INSERT INTO xbox_lan_peers (
                        installation_id, display_name, identity_fingerprint, last_ip,
                        lan_http_port, system_link_port, active_profile_xuid, active_gamertag,
                        active_gamerscore, presence_state, current_title_id_hex, current_game_title,
                        trust_status, is_online, last_seen_at, created_at, updated_at
                     ) VALUES (
                        ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12,
                        'discovered', 1, ?13, ?13, ?13
                     )",
                    params![
                        input.installation_id,
                        input.display_name,
                        input.identity_fingerprint,
                        input.last_ip,
                        input.lan_http_port as i64,
                        input.system_link_port as i64,
                        input.active_profile_xuid,
                        input.active_gamertag,
                        input.active_gamerscore.max(0),
                        presence,
                        clean_title,
                        input.current_game_title,
                        now,
                    ],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            }
            Ok(())
        })?;

        self.get_peer(&input.installation_id)?
            .ok_or_else(|| DomainError::NotFound(format!("lan peer {}", input.installation_id)))
    }

    pub fn mark_peer_offline(&self, installation_id: &str) -> Result<(), DomainError> {
        let now = now_utc_rfc3339();
        self.db.with_connection(|conn| {
            let xuid: Option<String> = conn
                .query_row(
                    "SELECT active_profile_xuid FROM xbox_lan_peers WHERE installation_id = ?1",
                    params![installation_id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| DomainError::Database(e.to_string()))?;

            conn.execute(
                "UPDATE xbox_lan_peers
                 SET is_online = 0, presence_state = 'offline', updated_at = ?2
                 WHERE installation_id = ?1",
                params![installation_id, now],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;

            if let Some(x) = xuid.filter(|s| !s.is_empty()) {
                let _ = conn.execute(
                    "UPDATE xbox_live_friends
                     SET presence_state = 'offline', current_activity = ''
                     WHERE friend_xuid = ?1 AND friend_profile_id IS NULL",
                    params![x],
                );
            }
            Ok(())
        })
    }

    pub fn sweep_stale_peers_and_sessions(
        &self,
        peer_stale_secs: i64,
        session_stale_secs: i64,
        local_installation_id: &str,
    ) -> Result<usize, DomainError> {
        let peer_cutoff = (Utc::now() - ChronoDuration::seconds(peer_stale_secs))
            .format("%Y-%m-%dT%H:%M:%SZ")
            .to_string();
        let sess_cutoff = (Utc::now() - ChronoDuration::seconds(session_stale_secs))
            .format("%Y-%m-%dT%H:%M:%SZ")
            .to_string();
        let nonce_cutoff = (Utc::now() - ChronoDuration::minutes(10))
            .format("%Y-%m-%dT%H:%M:%SZ")
            .to_string();
        let now = now_utc_rfc3339();

        self.db.with_connection(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT installation_id, active_profile_xuid
                     FROM xbox_lan_peers
                     WHERE is_online = 1 AND last_seen_at < ?1",
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let stale: Vec<(String, String)> = stmt
                .query_map(params![peer_cutoff], |r| Ok((r.get(0)?, r.get(1)?)))
                .map_err(|e| DomainError::Database(e.to_string()))?
                .filter_map(Result::ok)
                .collect();

            for (pid, xuid) in &stale {
                let _ = conn.execute(
                    "UPDATE xbox_lan_peers
                     SET is_online = 0, presence_state = 'offline', updated_at = ?2
                     WHERE installation_id = ?1",
                    params![pid, now],
                );
                if !xuid.is_empty() {
                    let _ = conn.execute(
                        "UPDATE xbox_live_friends
                         SET presence_state = 'offline', current_activity = ''
                         WHERE friend_xuid = ?1 AND friend_profile_id IS NULL",
                        params![xuid],
                    );
                }
            }

            let _ = conn.execute(
                "UPDATE xbox_lan_sessions
                 SET status = 'closed', updated_at = ?1
                 WHERE status != 'closed'
                   AND host_installation_id != ?2
                   AND last_heartbeat_at < ?3",
                params![now, local_installation_id, sess_cutoff],
            );

            let _ = conn.execute(
                "DELETE FROM xbox_lan_sync_nonces WHERE received_at < ?1",
                params![nonce_cutoff],
            );

            Ok(stale.len())
        })
    }

    pub fn set_peer_pairing_pending(
        &self,
        installation_id: &str,
        status: LanTrustStatus,
        pending_nonce: &str,
    ) -> Result<(), DomainError> {
        let now = now_utc_rfc3339();
        self.db.with_connection(|conn| {
            let current_trust: Option<String> = conn
                .query_row(
                    "SELECT trust_status FROM xbox_lan_peers WHERE installation_id = ?1",
                    params![installation_id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| DomainError::Database(e.to_string()))?;
            if current_trust.as_deref() == Some("paired") {
                return Err(DomainError::Validation(
                    "peer LAN ja pareado nao pode ser rebaixado para pendente".to_string(),
                ));
            }
            conn.execute(
                "UPDATE xbox_lan_peers
                 SET trust_status = ?2, pending_pairing_nonce = ?3, updated_at = ?4
                 WHERE installation_id = ?1 AND trust_status != 'paired'",
                params![installation_id, status.as_db_str(), pending_nonce, now],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(())
        })
    }

    pub fn complete_peer_pairing(
        &self,
        installation_id: &str,
        shared_secret_hex: &str,
        inbound_token_hash: &str,
        outbound_session_token: &str,
        expires_at: &str,
    ) -> Result<LanPeerRecord, DomainError> {
        let now = now_utc_rfc3339();
        self.db.with_connection(|conn| {
            conn.execute(
                "UPDATE xbox_lan_peers
                 SET trust_status = 'paired',
                     shared_secret_hex = ?2,
                     inbound_token_hash = ?3,
                     outbound_session_token = ?4,
                     session_token_expires_at = ?5,
                     pending_pairing_nonce = NULL,
                     paired_at = ?6,
                     revoked_at = NULL,
                     updated_at = ?6
                 WHERE installation_id = ?1",
                params![
                    installation_id,
                    shared_secret_hex,
                    inbound_token_hash,
                    outbound_session_token,
                    expires_at,
                    now,
                ],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(())
        })?;
        self.get_peer(installation_id)?
            .ok_or_else(|| DomainError::NotFound(format!("lan peer {installation_id}")))
    }

    pub fn revoke_peer(&self, installation_id: &str) -> Result<LanPeerRecord, DomainError> {
        let now = now_utc_rfc3339();
        self.db.with_connection(|conn| {
            conn.execute(
                "UPDATE xbox_lan_peers
                 SET trust_status = 'revoked',
                     shared_secret_hex = NULL,
                     inbound_token_hash = NULL,
                     outbound_session_token = NULL,
                     session_token_expires_at = NULL,
                     pending_pairing_nonce = NULL,
                     revoked_at = ?2,
                     updated_at = ?2
                 WHERE installation_id = ?1",
                params![installation_id, now],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;
            let _ = conn.execute(
                "DELETE FROM xbox_lan_sync_nonces WHERE peer_installation_id = ?1",
                params![installation_id],
            );
            Ok(())
        })?;
        self.get_peer(installation_id)?
            .ok_or_else(|| DomainError::NotFound(format!("lan peer {installation_id}")))
    }

    pub fn check_and_record_nonce(
        &self,
        peer_installation_id: &str,
        nonce: &str,
    ) -> Result<bool, DomainError> {
        if nonce.trim().is_empty() || nonce.len() > 128 {
            return Ok(false);
        }
        let now = now_utc_rfc3339();
        let nonce_cutoff = (Utc::now() - ChronoDuration::minutes(10))
            .format("%Y-%m-%dT%H:%M:%SZ")
            .to_string();
        self.db.with_connection(|conn| {
            // M2: Lazily prune expired nonces on every check so the table stays bounded
            // even if UDP discovery (:36092) fails to bind in restricted environments.
            let _ = conn.execute(
                "DELETE FROM xbox_lan_sync_nonces WHERE received_at < ?1",
                params![nonce_cutoff],
            );
            let inserted = conn
                .execute(
                    "INSERT OR IGNORE INTO xbox_lan_sync_nonces (peer_installation_id, nonce, received_at)
                     VALUES (?1, ?2, ?3)",
                    params![peer_installation_id, nonce, now],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(inserted > 0)
        })
    }

    pub fn get_peer(&self, installation_id: &str) -> Result<Option<LanPeerRecord>, DomainError> {
        Ok(self.get_peer_auth(installation_id)?.map(|a| a.peer))
    }

    pub fn get_peer_auth(
        &self,
        installation_id: &str,
    ) -> Result<Option<LanPeerAuthMaterial>, DomainError> {
        self.db.with_connection(|conn| {
            conn.query_row(
                "SELECT installation_id, display_name, identity_fingerprint, last_ip,
                        lan_http_port, system_link_port, active_profile_xuid, active_gamertag,
                        active_gamerscore, presence_state, current_title_id_hex, current_game_title,
                        trust_status, is_online, last_seen_at, paired_at, revoked_at,
                        session_token_expires_at, shared_secret_hex, inbound_token_hash,
                        outbound_session_token, pending_pairing_nonce
                 FROM xbox_lan_peers WHERE installation_id = ?1",
                params![installation_id],
                Self::map_peer_auth_row,
            )
            .optional()
            .map_err(|e| DomainError::Database(e.to_string()))?
            .transpose()
        })
    }

    pub fn list_peers(&self) -> Result<Vec<LanPeerRecord>, DomainError> {
        Ok(self
            .list_peers_auth()?
            .into_iter()
            .map(|a| a.peer)
            .collect())
    }

    pub fn list_peers_auth(&self) -> Result<Vec<LanPeerAuthMaterial>, DomainError> {
        self.db.with_connection(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT installation_id, display_name, identity_fingerprint, last_ip,
                            lan_http_port, system_link_port, active_profile_xuid, active_gamertag,
                            active_gamerscore, presence_state, current_title_id_hex, current_game_title,
                            trust_status, is_online, last_seen_at, paired_at, revoked_at,
                            session_token_expires_at, shared_secret_hex, inbound_token_hash,
                            outbound_session_token, pending_pairing_nonce
                     FROM xbox_lan_peers
                     ORDER BY CASE trust_status WHEN 'paired' THEN 0 WHEN 'pairing_pending_in' THEN 1
                                                WHEN 'pairing_pending_out' THEN 2 WHEN 'discovered' THEN 3
                                                ELSE 4 END,
                              is_online DESC, last_seen_at DESC",
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let rows = stmt
                .query_map([], Self::map_peer_auth_row)
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row.map_err(|e| DomainError::Database(e.to_string()))??);
            }
            Ok(out)
        })
    }

    pub fn find_paired_peer_by_gamertag_or_xuid(
        &self,
        target: &str,
    ) -> Result<Option<LanPeerAuthMaterial>, DomainError> {
        let needle = target.trim();
        let needle_upper = needle.to_ascii_uppercase();
        Ok(self.list_peers_auth()?.into_iter().find(|m| {
            m.peer.trust_status == LanTrustStatus::Paired
                && (m.peer.active_gamertag.eq_ignore_ascii_case(needle)
                    || m.peer
                        .active_profile_xuid
                        .eq_ignore_ascii_case(&needle_upper)
                    || m.peer.installation_id == needle)
        }))
    }

    // -------------------------------------------------------------------------
    // Remote Friend Requests & Mutual Remote Friend Projection
    // -------------------------------------------------------------------------

    pub fn upsert_remote_friend_request(
        &self,
        input: UpsertRemoteFriendRequestInput,
    ) -> Result<LanRemoteFriendRequestRecord, DomainError> {
        let clean_xuid = validate_xbox_xuid(&input.remote_xuid)?;
        let now = now_utc_rfc3339();
        self.db.with_connection(|conn| {
            conn.execute(
                "INSERT INTO xbox_lan_remote_friend_requests (
                    id, direction, local_profile_id, peer_installation_id, remote_xuid,
                    remote_gamertag, remote_gamerscore, message, status, created_at,
                    responded_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, NULL, ?11)
                 ON CONFLICT(local_profile_id, peer_installation_id, remote_xuid) DO UPDATE SET
                    id = excluded.id,
                    direction = excluded.direction,
                    remote_gamertag = excluded.remote_gamertag,
                    remote_gamerscore = excluded.remote_gamerscore,
                    message = excluded.message,
                    status = excluded.status,
                    responded_at = CASE WHEN excluded.status = 'pending' THEN NULL ELSE excluded.updated_at END,
                    updated_at = excluded.updated_at",
                params![
                    input.id,
                    input.direction,
                    input.local_profile_id,
                    input.peer_installation_id,
                    clean_xuid,
                    input.remote_gamertag,
                    input.remote_gamerscore.max(0),
                    input.message,
                    input.status,
                    input.created_at,
                    now,
                ],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(())
        })?;
        self.get_remote_friend_request(&input.id)?
            .ok_or_else(|| DomainError::NotFound(format!("lan friend request {}", input.id)))
    }

    pub fn get_remote_friend_request(
        &self,
        request_id: &str,
    ) -> Result<Option<LanRemoteFriendRequestRecord>, DomainError> {
        self.db.with_connection(|conn| {
            conn.query_row(
                "SELECT r.id, r.direction, r.local_profile_id, r.peer_installation_id,
                        COALESCE(p.display_name, r.peer_installation_id),
                        r.remote_xuid, r.remote_gamertag, r.remote_gamerscore,
                        r.message, r.status, r.created_at, r.responded_at, r.updated_at
                 FROM xbox_lan_remote_friend_requests r
                 LEFT JOIN xbox_lan_peers p ON p.installation_id = r.peer_installation_id
                 WHERE r.id = ?1",
                params![request_id],
                Self::map_remote_friend_req_row,
            )
            .optional()
            .map_err(|e| DomainError::Database(e.to_string()))
        })
    }

    pub fn list_remote_friend_requests(
        &self,
        local_profile_id: &str,
    ) -> Result<Vec<LanRemoteFriendRequestRecord>, DomainError> {
        self.db.with_connection(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT r.id, r.direction, r.local_profile_id, r.peer_installation_id,
                            COALESCE(p.display_name, r.peer_installation_id),
                            r.remote_xuid, r.remote_gamertag, r.remote_gamerscore,
                            r.message, r.status, r.created_at, r.responded_at, r.updated_at
                     FROM xbox_lan_remote_friend_requests r
                     LEFT JOIN xbox_lan_peers p ON p.installation_id = r.peer_installation_id
                     WHERE r.local_profile_id = ?1
                     ORDER BY CASE r.status WHEN 'pending' THEN 0 ELSE 1 END, r.updated_at DESC",
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let rows = stmt
                .query_map(params![local_profile_id], Self::map_remote_friend_req_row)
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row.map_err(|e| DomainError::Database(e.to_string()))?);
            }
            Ok(out)
        })
    }

    pub fn respond_remote_friend_request(
        &self,
        request_id: &str,
        new_status: &str,
    ) -> Result<LanRemoteFriendRequestRecord, DomainError> {
        self.respond_remote_friend_request_scoped(None, None, request_id, new_status)
    }

    /// Profile- and peer-scoped response to a remote friend request (prevents cross-profile
    /// and cross-peer tampering when caller identity is bound).
    pub fn respond_remote_friend_request_scoped(
        &self,
        expected_local_profile_id: Option<&str>,
        expected_peer_installation_id: Option<&str>,
        request_id: &str,
        new_status: &str,
    ) -> Result<LanRemoteFriendRequestRecord, DomainError> {
        let req = self
            .get_remote_friend_request(request_id)?
            .ok_or_else(|| DomainError::NotFound(format!("lan friend request {request_id}")))?;
        if let Some(pid) = expected_local_profile_id {
            if req.local_profile_id != pid {
                return Err(DomainError::Validation(
                    "pedido de amizade LAN pertence a outro perfil local".to_string(),
                ));
            }
        }
        if let Some(peer_id) = expected_peer_installation_id {
            if req.peer_installation_id != peer_id {
                return Err(DomainError::Validation(
                    "pedido de amizade LAN pertence a outro peer remoto".to_string(),
                ));
            }
        }
        let now = now_utc_rfc3339();
        let peer = self.get_peer(&req.peer_installation_id)?;
        let presence = peer
            .as_ref()
            .map(|p| p.presence_state.clone())
            .unwrap_or_else(|| "online".to_string());
        let activity = peer
            .as_ref()
            .map(|p| {
                if !p.current_game_title.is_empty() && p.presence_state == "playing" {
                    format!("Jogando {}", p.current_game_title)
                } else {
                    format!("LAN ({})", p.display_name)
                }
            })
            .unwrap_or_else(|| "LAN".to_string());

        self.db.with_connection(|conn| {
            conn.execute(
                "UPDATE xbox_lan_remote_friend_requests
                 SET status = ?2, responded_at = ?3, updated_at = ?3
                 WHERE id = ?1 AND local_profile_id = ?4",
                params![request_id, new_status, now, req.local_profile_id],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;

            if new_status == "accepted" {
                let fid = Uuid::new_v4().to_string();
                let notes = format!("lan_peer:{}", req.peer_installation_id);
                conn.execute(
                    "INSERT INTO xbox_live_friends (
                        id, owner_profile_id, friend_profile_id, friend_xuid, friend_gamertag,
                        gamerpic_path, gamerscore, presence_state, current_activity,
                        recent_games_json, is_favorite, notes, added_at
                     ) VALUES (?1, ?2, NULL, ?3, ?4, NULL, ?5, ?6, ?7, '[]', 0, ?8, ?9)
                     ON CONFLICT(owner_profile_id, friend_xuid) DO UPDATE SET
                        friend_gamertag = excluded.friend_gamertag,
                        gamerscore = excluded.gamerscore,
                        presence_state = excluded.presence_state,
                        current_activity = excluded.current_activity,
                        notes = excluded.notes",
                    params![
                        fid,
                        req.local_profile_id,
                        req.remote_xuid,
                        req.remote_gamertag,
                        req.remote_gamerscore,
                        presence,
                        activity,
                        notes,
                        now,
                    ],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            }
            Ok(())
        })?;

        self.get_remote_friend_request(request_id)?
            .ok_or_else(|| DomainError::NotFound(format!("lan friend request {request_id}")))
    }

    pub fn remove_remote_friend_by_xuid(
        &self,
        local_profile_id: &str,
        remote_xuid: &str,
    ) -> Result<(), DomainError> {
        let now = now_utc_rfc3339();
        self.db.with_connection(|conn| {
            conn.execute(
                "DELETE FROM xbox_live_friends
                 WHERE owner_profile_id = ?1 AND friend_xuid = ?2",
                params![local_profile_id, remote_xuid],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;
            let _ = conn.execute(
                "UPDATE xbox_lan_remote_friend_requests
                 SET status = 'cancelled', responded_at = ?3, updated_at = ?3
                 WHERE local_profile_id = ?1 AND remote_xuid = ?2",
                params![local_profile_id, remote_xuid, now],
            );
            Ok(())
        })
    }

    // -------------------------------------------------------------------------
    // Remote Synced Messages (Canonical UUID Dedup)
    // -------------------------------------------------------------------------

    pub fn record_remote_message(
        &self,
        input: RecordRemoteMessageInput,
    ) -> Result<bool, DomainError> {
        let now = now_utc_rfc3339();
        let is_read = if input.direction == "outgoing" {
            1i64
        } else {
            0i64
        };
        self.db.with_connection(|conn| {
            let inserted = conn
                .execute(
                    "INSERT OR IGNORE INTO xbox_lan_remote_messages (
                        id, local_profile_id, peer_installation_id, direction,
                        sender_xuid, sender_gamertag, recipient_xuid, recipient_gamertag,
                        subject, body, message_type, is_read, sent_at, synced_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
                    params![
                        input.id,
                        input.local_profile_id,
                        input.peer_installation_id,
                        input.direction,
                        input.sender_xuid,
                        input.sender_gamertag,
                        input.recipient_xuid,
                        input.recipient_gamertag,
                        input.subject,
                        input.body,
                        input.message_type,
                        is_read,
                        input.sent_at,
                        now,
                    ],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(inserted > 0)
        })
    }

    pub fn list_remote_messages(
        &self,
        local_profile_id: &str,
    ) -> Result<Vec<LanRemoteMessageRecord>, DomainError> {
        self.db.with_connection(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, local_profile_id, peer_installation_id, direction,
                            sender_xuid, sender_gamertag, recipient_xuid, recipient_gamertag,
                            subject, body, message_type, is_read, sent_at, synced_at
                     FROM xbox_lan_remote_messages
                     WHERE local_profile_id = ?1
                     ORDER BY sent_at DESC",
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let rows = stmt
                .query_map(params![local_profile_id], |r| {
                    Ok(LanRemoteMessageRecord {
                        id: r.get(0)?,
                        local_profile_id: r.get(1)?,
                        peer_installation_id: r.get(2)?,
                        direction: r.get(3)?,
                        sender_xuid: r.get(4)?,
                        sender_gamertag: r.get(5)?,
                        recipient_xuid: r.get(6)?,
                        recipient_gamertag: r.get(7)?,
                        subject: r.get(8)?,
                        body: r.get(9)?,
                        message_type: r.get(10)?,
                        is_read: r.get::<_, i64>(11)? != 0,
                        sent_at: r.get(12)?,
                        synced_at: r.get(13)?,
                    })
                })
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row.map_err(|e| DomainError::Database(e.to_string()))?);
            }
            Ok(out)
        })
    }

    pub fn mark_remote_message_read(&self, message_id: &str) -> Result<bool, DomainError> {
        self.db.with_connection(|conn| {
            let changed = conn
                .execute(
                    "UPDATE xbox_lan_remote_messages SET is_read = 1 WHERE id = ?1",
                    params![message_id],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(changed > 0)
        })
    }

    /// Profile-scoped variant preventing cross-profile tampering on synced LAN messages.
    pub fn mark_remote_message_read_for_profile(
        &self,
        local_profile_id: &str,
        message_id: &str,
    ) -> Result<bool, DomainError> {
        self.db.with_connection(|conn| {
            let changed = conn
                .execute(
                    "UPDATE xbox_lan_remote_messages
                     SET is_read = 1
                     WHERE id = ?1 AND local_profile_id = ?2",
                    params![message_id, local_profile_id],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(changed > 0)
        })
    }

    pub fn mark_all_remote_messages_read(&self, local_profile_id: &str) -> Result<(), DomainError> {
        self.db.with_connection(|conn| {
            conn.execute(
                "UPDATE xbox_lan_remote_messages
                 SET is_read = 1
                 WHERE local_profile_id = ?1 AND direction = 'incoming'",
                params![local_profile_id],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(())
        })
    }

    // -------------------------------------------------------------------------
    // LAN & System Link Sessions + Invites
    // -------------------------------------------------------------------------

    pub fn upsert_lan_session(
        &self,
        input: UpsertLanSessionInput,
    ) -> Result<LanSessionRecord, DomainError> {
        let clean_title = input
            .title_id_hex
            .as_deref()
            .and_then(|s| validate_xbox_title_id(s).ok());
        let p_json =
            serde_json::to_string(&input.participants).unwrap_or_else(|_| "[]".to_string());
        let now = now_utc_rfc3339();
        let max_p = input.max_players.clamp(2, 16);

        self.db.with_connection(|conn| {
            conn.execute(
                "INSERT INTO xbox_lan_sessions (
                    id, host_installation_id, host_xuid, host_gamertag, title_id_hex, game_title,
                    session_mode, status, max_players, join_code, host_lan_ip, system_link_port,
                    xnkid_hex, xnkey_hex, qos_payload_hex, participants_json,
                    last_heartbeat_at, created_at, updated_at
                 ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                    ?17, ?18, ?19
                 )
                 ON CONFLICT(id) DO UPDATE SET
                    status = excluded.status,
                    title_id_hex = COALESCE(excluded.title_id_hex, xbox_lan_sessions.title_id_hex),
                    game_title = excluded.game_title,
                    host_lan_ip = excluded.host_lan_ip,
                    system_link_port = excluded.system_link_port,
                    xnkid_hex = CASE WHEN excluded.xnkid_hex != '' THEN excluded.xnkid_hex ELSE xbox_lan_sessions.xnkid_hex END,
                    xnkey_hex = CASE WHEN excluded.xnkey_hex != '' THEN excluded.xnkey_hex ELSE xbox_lan_sessions.xnkey_hex END,
                    qos_payload_hex = CASE WHEN excluded.qos_payload_hex != '' THEN excluded.qos_payload_hex ELSE xbox_lan_sessions.qos_payload_hex END,
                    participants_json = excluded.participants_json,
                    last_heartbeat_at = excluded.last_heartbeat_at,
                    updated_at = excluded.updated_at
                 WHERE excluded.updated_at >= xbox_lan_sessions.updated_at",
                params![
                    input.id,
                    input.host_installation_id,
                    input.host_xuid,
                    input.host_gamertag,
                    clean_title,
                    input.game_title,
                    input.session_mode,
                    input.status,
                    max_p,
                    input.join_code,
                    input.host_lan_ip,
                    input.system_link_port as i64,
                    input.xnkid_hex,
                    input.xnkey_hex,
                    input.qos_payload_hex,
                    p_json,
                    now,
                    input.created_at,
                    input.updated_at,
                ],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(())
        })?;
        self.get_lan_session(&input.id)?
            .ok_or_else(|| DomainError::NotFound(format!("lan session {}", input.id)))
    }

    pub fn get_lan_session(
        &self,
        session_id: &str,
    ) -> Result<Option<LanSessionRecord>, DomainError> {
        self.db.with_connection(|conn| {
            conn.query_row(
                "SELECT id, host_installation_id, host_xuid, host_gamertag, title_id_hex,
                        game_title, session_mode, status, max_players, join_code, host_lan_ip,
                        system_link_port, xnkid_hex, xnkey_hex, qos_payload_hex,
                        participants_json, last_heartbeat_at, created_at, updated_at
                 FROM xbox_lan_sessions WHERE id = ?1",
                params![session_id],
                Self::map_lan_session_row,
            )
            .optional()
            .map_err(|e| DomainError::Database(e.to_string()))
        })
    }

    pub fn list_lan_sessions(&self) -> Result<Vec<LanSessionRecord>, DomainError> {
        self.db.with_connection(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, host_installation_id, host_xuid, host_gamertag, title_id_hex,
                            game_title, session_mode, status, max_players, join_code, host_lan_ip,
                            system_link_port, xnkid_hex, xnkey_hex, qos_payload_hex,
                            participants_json, last_heartbeat_at, created_at, updated_at
                     FROM xbox_lan_sessions
                     ORDER BY CASE status WHEN 'open' THEN 0 WHEN 'in_game' THEN 1 ELSE 2 END,
                              updated_at DESC",
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let rows = stmt
                .query_map([], Self::map_lan_session_row)
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row.map_err(|e| DomainError::Database(e.to_string()))?);
            }
            Ok(out)
        })
    }

    pub fn join_lan_session(
        &self,
        session_id: &str,
        participant: LanSessionParticipant,
    ) -> Result<LanSessionRecord, DomainError> {
        let mut sess = self
            .get_lan_session(session_id)?
            .ok_or_else(|| DomainError::NotFound(format!("lan session {session_id}")))?;
        if sess.status == "closed" {
            return Err(DomainError::Validation("sessao LAN encerrada".to_string()));
        }
        if !sess
            .participants
            .iter()
            .any(|p| p.xuid.eq_ignore_ascii_case(&participant.xuid))
        {
            if sess.participants.len() as i64 >= sess.max_players {
                return Err(DomainError::Validation("sessao LAN cheia".to_string()));
            }
            sess.participants.push(participant);
        }
        let now = now_utc_rfc3339();
        let p_json = serde_json::to_string(&sess.participants).unwrap_or_else(|_| "[]".to_string());
        self.db.with_connection(|conn| {
            conn.execute(
                "UPDATE xbox_lan_sessions
                 SET participants_json = ?2, last_heartbeat_at = ?3, updated_at = ?3
                 WHERE id = ?1",
                params![session_id, p_json, now],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(())
        })?;
        self.get_lan_session(session_id)?
            .ok_or_else(|| DomainError::NotFound(format!("lan session {session_id}")))
    }

    pub fn leave_lan_session(
        &self,
        session_id: &str,
        xuid: &str,
    ) -> Result<LanSessionRecord, DomainError> {
        let mut sess = self
            .get_lan_session(session_id)?
            .ok_or_else(|| DomainError::NotFound(format!("lan session {session_id}")))?;
        sess.participants
            .retain(|p| !p.xuid.eq_ignore_ascii_case(xuid));
        let new_status =
            if sess.participants.is_empty() || sess.host_xuid.eq_ignore_ascii_case(xuid) {
                "closed"
            } else {
                sess.status.as_str()
            };
        let now = now_utc_rfc3339();
        let p_json = serde_json::to_string(&sess.participants).unwrap_or_else(|_| "[]".to_string());
        self.db.with_connection(|conn| {
            conn.execute(
                "UPDATE xbox_lan_sessions
                 SET participants_json = ?2, status = ?3, updated_at = ?4
                 WHERE id = ?1",
                params![session_id, p_json, new_status, now],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(())
        })?;
        self.get_lan_session(session_id)?
            .ok_or_else(|| DomainError::NotFound(format!("lan session {session_id}")))
    }

    pub fn upsert_session_invite(
        &self,
        input: UpsertLanInviteInput,
    ) -> Result<LanSessionInviteRecord, DomainError> {
        let clean_title = input
            .title_id_hex
            .as_deref()
            .and_then(|s| validate_xbox_title_id(s).ok());
        self.db.with_connection(|conn| {
            conn.execute(
                "INSERT INTO xbox_lan_session_invites (
                    id, session_id, direction, local_profile_id, peer_installation_id,
                    sender_xuid, sender_gamertag, recipient_xuid, recipient_gamertag,
                    title_id_hex, game_title, join_code, status, created_at, responded_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, NULL)
                 ON CONFLICT(id) DO UPDATE SET status = excluded.status",
                params![
                    input.id,
                    input.session_id,
                    input.direction,
                    input.local_profile_id,
                    input.peer_installation_id,
                    input.sender_xuid,
                    input.sender_gamertag,
                    input.recipient_xuid,
                    input.recipient_gamertag,
                    clean_title,
                    input.game_title,
                    input.join_code,
                    input.status,
                    input.created_at,
                ],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(())
        })?;
        self.get_session_invite(&input.id)?
            .ok_or_else(|| DomainError::NotFound(format!("lan session invite {}", input.id)))
    }

    pub fn get_session_invite(
        &self,
        invite_id: &str,
    ) -> Result<Option<LanSessionInviteRecord>, DomainError> {
        self.db.with_connection(|conn| {
            conn.query_row(
                "SELECT id, session_id, direction, local_profile_id, peer_installation_id,
                        sender_xuid, sender_gamertag, recipient_xuid, recipient_gamertag,
                        title_id_hex, game_title, join_code, status, created_at, responded_at
                 FROM xbox_lan_session_invites WHERE id = ?1",
                params![invite_id],
                Self::map_session_invite_row,
            )
            .optional()
            .map_err(|e| DomainError::Database(e.to_string()))
        })
    }

    pub fn respond_session_invite(
        &self,
        invite_id: &str,
        status: &str,
    ) -> Result<LanSessionInviteRecord, DomainError> {
        let now = now_utc_rfc3339();
        self.db.with_connection(|conn| {
            conn.execute(
                "UPDATE xbox_lan_session_invites
                 SET status = ?2, responded_at = ?3
                 WHERE id = ?1",
                params![invite_id, status, now],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(())
        })?;
        self.get_session_invite(invite_id)?
            .ok_or_else(|| DomainError::NotFound(format!("lan session invite {invite_id}")))
    }

    /// Profile-scoped variant verifying the session invite belongs to `local_profile_id`.
    pub fn respond_session_invite_for_profile(
        &self,
        local_profile_id: &str,
        invite_id: &str,
        status: &str,
    ) -> Result<LanSessionInviteRecord, DomainError> {
        let inv = self
            .get_session_invite(invite_id)?
            .ok_or_else(|| DomainError::NotFound(format!("lan session invite {invite_id}")))?;
        if inv.local_profile_id != local_profile_id {
            return Err(DomainError::Validation(
                "convite de sessao LAN pertence a outro perfil local".to_string(),
            ));
        }
        let now = now_utc_rfc3339();
        self.db.with_connection(|conn| {
            conn.execute(
                "UPDATE xbox_lan_session_invites
                 SET status = ?2, responded_at = ?3
                 WHERE id = ?1 AND local_profile_id = ?4",
                params![invite_id, status, now, local_profile_id],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(())
        })?;
        self.get_session_invite(invite_id)?
            .ok_or_else(|| DomainError::NotFound(format!("lan session invite {invite_id}")))
    }

    pub fn list_session_invites(
        &self,
        local_profile_id: &str,
    ) -> Result<Vec<LanSessionInviteRecord>, DomainError> {
        self.db.with_connection(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, session_id, direction, local_profile_id, peer_installation_id,
                            sender_xuid, sender_gamertag, recipient_xuid, recipient_gamertag,
                            title_id_hex, game_title, join_code, status, created_at, responded_at
                     FROM xbox_lan_session_invites
                     WHERE local_profile_id = ?1
                     ORDER BY CASE status WHEN 'pending' THEN 0 ELSE 1 END, created_at DESC",
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let rows = stmt
                .query_map(params![local_profile_id], Self::map_session_invite_row)
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row.map_err(|e| DomainError::Database(e.to_string()))?);
            }
            Ok(out)
        })
    }

    pub fn list_system_link_peers(&self) -> Result<Vec<SystemLinkPeerEndpoint>, DomainError> {
        let peers = self.list_peers()?;
        Ok(peers
            .into_iter()
            .filter(|p| p.trust_status == LanTrustStatus::Paired)
            .map(|p| {
                let (vip, mac) = derive_system_link_identity(&p.installation_id);
                SystemLinkPeerEndpoint {
                    installation_id: p.installation_id,
                    display_name: p.display_name,
                    lan_ip: p.last_ip,
                    system_link_port: p.system_link_port,
                    virtual_ipv4: vip,
                    mac_hex: mac,
                    active_xuid: p.active_profile_xuid,
                    active_gamertag: p.active_gamertag,
                    current_title_id_hex: p.current_title_id_hex,
                    current_game_title: p.current_game_title,
                    is_online: p.is_online,
                }
            })
            .collect())
    }

    // -------------------------------------------------------------------------
    // Row Mappers
    // -------------------------------------------------------------------------

    fn map_peer_auth_row(
        row: &rusqlite::Row<'_>,
    ) -> rusqlite::Result<Result<LanPeerAuthMaterial, DomainError>> {
        let trust_raw: String = row.get(12)?;
        let trust_status = match LanTrustStatus::from_db_str(&trust_raw) {
            Ok(v) => v,
            Err(e) => return Ok(Err(e)),
        };
        let peer = LanPeerRecord {
            installation_id: row.get(0)?,
            display_name: row.get(1)?,
            identity_fingerprint: row.get(2)?,
            last_ip: row.get(3)?,
            lan_http_port: row.get::<_, i64>(4)? as u16,
            system_link_port: row.get::<_, i64>(5)? as u16,
            active_profile_xuid: row.get(6)?,
            active_gamertag: row.get(7)?,
            active_gamerscore: row.get(8)?,
            presence_state: row.get(9)?,
            current_title_id_hex: row.get(10)?,
            current_game_title: row.get(11)?,
            trust_status,
            is_online: row.get::<_, i64>(13)? != 0,
            last_seen_at: row.get(14)?,
            paired_at: row.get(15)?,
            revoked_at: row.get(16)?,
            session_token_expires_at: row.get(17)?,
        };
        Ok(Ok(LanPeerAuthMaterial {
            peer,
            shared_secret_hex: row.get(18)?,
            inbound_token_hash: row.get(19)?,
            outbound_session_token: row.get(20)?,
            pending_pairing_nonce: row.get(21)?,
        }))
    }

    fn map_remote_friend_req_row(
        row: &rusqlite::Row<'_>,
    ) -> rusqlite::Result<LanRemoteFriendRequestRecord> {
        Ok(LanRemoteFriendRequestRecord {
            id: row.get(0)?,
            direction: row.get(1)?,
            local_profile_id: row.get(2)?,
            peer_installation_id: row.get(3)?,
            peer_display_name: row.get(4)?,
            remote_xuid: row.get(5)?,
            remote_gamertag: row.get(6)?,
            remote_gamerscore: row.get(7)?,
            message: row.get(8)?,
            status: row.get(9)?,
            created_at: row.get(10)?,
            responded_at: row.get(11)?,
            updated_at: row.get(12)?,
        })
    }

    fn map_lan_session_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<LanSessionRecord> {
        let p_json: String = row.get(15)?;
        let participants: Vec<LanSessionParticipant> =
            serde_json::from_str(&p_json).unwrap_or_default();
        Ok(LanSessionRecord {
            id: row.get(0)?,
            host_installation_id: row.get(1)?,
            host_xuid: row.get(2)?,
            host_gamertag: row.get(3)?,
            title_id_hex: row.get(4)?,
            game_title: row.get(5)?,
            session_mode: row.get(6)?,
            status: row.get(7)?,
            max_players: row.get(8)?,
            join_code: row.get(9)?,
            host_lan_ip: row.get(10)?,
            system_link_port: row.get::<_, i64>(11)? as u16,
            xnkid_hex: row.get(12)?,
            xnkey_hex: row.get(13)?,
            qos_payload_hex: row.get(14)?,
            participants,
            last_heartbeat_at: row.get(16)?,
            created_at: row.get(17)?,
            updated_at: row.get(18)?,
        })
    }

    fn map_session_invite_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<LanSessionInviteRecord> {
        Ok(LanSessionInviteRecord {
            id: row.get(0)?,
            session_id: row.get(1)?,
            direction: row.get(2)?,
            local_profile_id: row.get(3)?,
            peer_installation_id: row.get(4)?,
            sender_xuid: row.get(5)?,
            sender_gamertag: row.get(6)?,
            recipient_xuid: row.get(7)?,
            recipient_gamertag: row.get(8)?,
            title_id_hex: row.get(9)?,
            game_title: row.get(10)?,
            join_code: row.get(11)?,
            status: row.get(12)?,
            created_at: row.get(13)?,
            responded_at: row.get(14)?,
        })
    }
}

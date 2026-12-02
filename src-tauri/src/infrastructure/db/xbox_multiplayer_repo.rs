use std::collections::{HashMap, HashSet};

use chrono::{Duration as ChronoDuration, Utc};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use uuid::Uuid;

use crate::domain::error::DomainError;
use crate::domain::player::now_utc_rfc3339;
use crate::domain::xbox_live::{validate_xbox_title_id, validate_xbox_xuid};
use crate::domain::xbox_multiplayer::{
    evaluate_transport_promotion, generate_random_xnkid_hex, generate_random_xnkey_hex,
    normalize_hex_fixed, recompute_session_slots, validate_join_eligibility, versions_compatible,
    GameInviteConnectivityInfo, GameInviteRecord, JoinEligibilityInput, JoinSlotDecision,
    MultiplayerRuleError, XSessionLifecycleState, XSessionParticipantRecord,
    XSessionParticipantState, XSessionPrivacyMode, XSessionRecord,
};

use super::manager::DatabaseManager;

pub const XSESSION_STALE_TIMEOUT_SECS: i64 = 90;
pub const GAME_INVITE_DEFAULT_TTL_SECS: i64 = 300;

fn future_utc_rfc3339(seconds: i64) -> String {
    (Utc::now() + ChronoDuration::seconds(seconds))
        .format("%Y-%m-%dT%H:%M:%SZ")
        .to_string()
}

fn past_utc_rfc3339(seconds: i64) -> String {
    (Utc::now() - ChronoDuration::seconds(seconds))
        .format("%Y-%m-%dT%H:%M:%SZ")
        .to_string()
}

#[derive(Debug, Clone)]
pub struct CreateXSessionInput {
    pub id: Option<String>,
    pub host_installation_id: String,
    pub host_xuid: String,
    pub host_gamertag: String,
    pub title_id_hex: Option<String>,
    pub game_title: String,
    pub game_version: String,
    pub session_mode: String,
    pub initial_lifecycle_state: Option<String>,
    pub privacy_mode: String,
    pub flags: i64,
    pub max_public_slots: i64,
    pub max_private_slots: i64,
    pub allow_join_in_progress: bool,
    pub allow_invites: bool,
    pub allow_friends_join: bool,
    pub xnkid_hex: String,
    pub xnkey_hex: String,
    pub host_lan_ip: String,
    pub host_public_ip: String,
    pub system_link_port: u16,
    pub qos_port: u16,
    pub relay_endpoint: String,
    pub qos_payload_hex: String,
    pub properties_json: String,
    pub contexts_json: String,
}

#[derive(Debug, Clone, Default)]
pub struct ModifyXSessionInput {
    pub session_id_or_xnkid: String,
    pub game_title: Option<String>,
    pub game_version: Option<String>,
    pub privacy_mode: Option<String>,
    pub max_public_slots: Option<i64>,
    pub max_private_slots: Option<i64>,
    pub allow_join_in_progress: Option<bool>,
    pub allow_invites: Option<bool>,
    pub allow_friends_join: Option<bool>,
    pub flags: Option<i64>,
    pub qos_payload_hex: Option<String>,
    pub properties_json: Option<String>,
    pub contexts_json: Option<String>,
    pub relay_endpoint: Option<String>,
    pub host_public_ip: Option<String>,
}

#[derive(Debug, Clone)]
pub struct JoinXSessionInput {
    pub session_id_or_xnkid: String,
    pub xuid: String,
    pub gamertag: String,
    pub installation_id: String,
    pub client_game_version: String,
    pub preferred_slot_type: String,
    pub is_friend: bool,
}

#[derive(Debug, Clone, Default)]
pub struct SearchXSessionsQuery {
    pub title_id_hex: Option<String>,
    pub game_version: Option<String>,
    pub xnkids: Vec<String>,
    pub friends_only: bool,
    pub open_only: bool,
    pub caller_xuid: Option<String>,
    pub friend_xuids: HashSet<String>,
    pub privacy: Option<String>,
}

#[derive(Debug, Clone)]
pub struct CreateGameInviteInput {
    pub id: Option<String>,
    pub session_id: String,
    pub title_id_hex: String,
    pub game_title: String,
    pub game_version: String,
    pub sender_xuid: String,
    pub sender_gamertag: String,
    pub recipient_xuid: String,
    pub recipient_gamertag: String,
    pub xnkid_hex: String,
    pub xnkey_hex: String,
    pub host_lan_ip: String,
    pub host_system_link_port: u16,
    pub relay_endpoint: String,
    pub message_text: String,
    pub ttl_secs: Option<i64>,
}

#[derive(Debug, Clone)]
pub enum RespondGameInviteOutcome {
    Accepted {
        invite: GameInviteRecord,
        invite_info: Box<GameInviteConnectivityInfo>,
        session: Box<XSessionRecord>,
    },
    Declined {
        invite: GameInviteRecord,
    },
    Cancelled {
        invite: GameInviteRecord,
    },
    Expired {
        invite: GameInviteRecord,
    },
    HostDisconnected {
        invite: GameInviteRecord,
    },
    SessionFull {
        invite: GameInviteRecord,
    },
    VersionMismatch {
        invite: GameInviteRecord,
        host_version: String,
        client_version: String,
    },
    NotPending {
        invite: GameInviteRecord,
    },
}

#[derive(Clone)]
pub struct XboxMultiplayerRepository {
    db: DatabaseManager,
}

impl XboxMultiplayerRepository {
    pub fn new(db: DatabaseManager) -> Self {
        Self { db }
    }

    fn prune_expired_tx(conn: &Connection) -> Result<usize, DomainError> {
        let now = now_utc_rfc3339();
        let cutoff = past_utc_rfc3339(XSESSION_STALE_TIMEOUT_SECS);
        let closed = conn
            .execute(
                "UPDATE xbox_live_xsessions
                 SET lifecycle_state = 'closed',
                     status = 'closed',
                     open_public_slots = 0,
                     open_private_slots = 0,
                     updated_at = ?1
                 WHERE lifecycle_state != 'closed'
                   AND (
                       (last_heartbeat_at != '' AND last_heartbeat_at < ?2)
                       OR (expires_at != '' AND expires_at < ?1)
                   )",
                params![now, cutoff],
            )
            .map_err(|e| DomainError::Database(format!("prune expired xsessions: {e}")))?;

        conn.execute(
            "UPDATE xbox_live_xsession_participants
             SET join_state = 'disconnected',
                 updated_at = ?1
             WHERE session_id IN (
                 SELECT id FROM xbox_live_xsessions WHERE lifecycle_state = 'closed'
             ) AND join_state NOT IN ('left', 'disconnected')",
            params![now],
        )
        .map_err(|e| DomainError::Database(format!("prune closed xsession participants: {e}")))?;

        conn.execute(
            "UPDATE xbox_live_game_invites
             SET status = 'expired',
                 responded_at = ?1
             WHERE status = 'pending' AND expires_at < ?1",
            params![now],
        )
        .map_err(|e| DomainError::Database(format!("prune expired game invites: {e}")))?;

        Ok(closed)
    }

    pub fn prune_expired_sessions(&self) -> Result<usize, DomainError> {
        self.db.with_connection_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let closed = Self::prune_expired_tx(&tx)?;
            tx.commit()
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(closed)
        })
    }

    fn load_participants_tx(
        conn: &Connection,
        session_id: &str,
    ) -> Result<Vec<XSessionParticipantRecord>, DomainError> {
        let mut stmt = conn
            .prepare(
                "SELECT session_id, xuid, gamertag, installation_id, slot_type, is_host,
                        join_state, confirmed_packets_rx, confirmed_packets_tx,
                        last_packet_at, joined_at, updated_at
                 FROM xbox_live_xsession_participants
                 WHERE session_id = ?1
                 ORDER BY is_host DESC, joined_at ASC",
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;
        let rows = stmt
            .query_map(params![session_id], |r| {
                Ok(XSessionParticipantRecord {
                    session_id: r.get(0)?,
                    xuid: r.get(1)?,
                    gamertag: r.get(2)?,
                    installation_id: r.get(3)?,
                    slot_type: r.get(4)?,
                    is_host: r.get::<_, i64>(5)? != 0,
                    join_state: r.get(6)?,
                    confirmed_packets_rx: r.get(7)?,
                    confirmed_packets_tx: r.get(8)?,
                    last_packet_at: r.get(9)?,
                    joined_at: r.get(10)?,
                    updated_at: r.get(11)?,
                })
            })
            .map_err(|e| DomainError::Database(e.to_string()))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| DomainError::Database(e.to_string()))?);
        }
        Ok(out)
    }

    fn map_session_row_without_participants(
        row: &rusqlite::Row<'_>,
    ) -> rusqlite::Result<XSessionRecord> {
        let id: String = row.get(0)?;
        let mut rec = XSessionRecord {
            session_id: id.clone(),
            id,
            host_installation_id: row.get(1)?,
            host_xuid: row.get(2)?,
            host_gamertag: row.get(3)?,
            title_id_hex: row.get(4)?,
            game_title: row.get(5)?,
            game_version: row.get(6)?,
            session_mode: row.get(7)?,
            status: row.get(8)?,
            lifecycle_state: row.get(9)?,
            privacy_mode: row.get(10)?,
            flags: row.get(11)?,
            max_public_slots: row.get(12)?,
            max_private_slots: row.get(13)?,
            open_public_slots: row.get(14)?,
            open_private_slots: row.get(15)?,
            filled_public_slots: row.get(16)?,
            filled_private_slots: row.get(17)?,
            max_players: row.get(18)?,
            allow_join_in_progress: row.get::<_, i64>(19)? != 0,
            allow_invites: row.get::<_, i64>(20)? != 0,
            allow_friends_join: row.get::<_, i64>(21)? != 0,
            join_code: row.get(22)?,
            xnkid_hex: row.get(23)?,
            xnkey_hex: row.get(24)?,
            host_lan_ip: row.get(25)?,
            host_public_ip: row.get(26)?,
            system_link_port: row.get::<_, i64>(27)? as u16,
            qos_port: row.get::<_, i64>(28)? as u16,
            relay_endpoint: row.get(29)?,
            qos_payload_hex: row.get(30)?,
            properties_json: row.get(31)?,
            contexts_json: row.get(32)?,
            last_heartbeat_at: row.get(33)?,
            expires_at: row.get(34)?,
            transport_packets_confirmed: row.get(35)?,
            joinable: false,
            participants: Vec::new(),
            created_at: row.get(36)?,
            updated_at: row.get(37)?,
        };
        rec.joinable = rec.compute_joinable();
        Ok(rec)
    }

    const SESSION_SELECT_COLS: &'static str = "
        id, host_installation_id, host_xuid, host_gamertag, title_id_hex,
        game_title, game_version, session_mode, status, lifecycle_state,
        privacy_mode, flags, max_public_slots, max_private_slots,
        open_public_slots, open_private_slots, filled_public_slots,
        filled_private_slots, max_players, allow_join_in_progress,
        allow_invites, allow_friends_join, join_code, xnkid_hex, xnkey_hex,
        host_lan_ip, host_public_ip, system_link_port, qos_port,
        relay_endpoint, qos_payload_hex, properties_json, contexts_json,
        last_heartbeat_at, expires_at, transport_packets_confirmed,
        created_at, updated_at
    ";

    fn resolve_session_id_tx(
        conn: &Connection,
        session_id_or_xnkid: &str,
    ) -> Result<Option<String>, DomainError> {
        let key = session_id_or_xnkid.trim();
        if key.is_empty() {
            return Ok(None);
        }
        let by_id: Option<String> = conn
            .query_row(
                "SELECT id FROM xbox_live_xsessions WHERE id = ?1",
                params![key],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| DomainError::Database(e.to_string()))?;
        if by_id.is_some() {
            return Ok(by_id);
        }
        conn.query_row(
            "SELECT id FROM xbox_live_xsessions
             WHERE upper(xnkid_hex) = upper(?1) AND xnkid_hex != ''
             ORDER BY CASE WHEN lifecycle_state != 'closed' THEN 0 ELSE 1 END, updated_at DESC
             LIMIT 1",
            params![key],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| DomainError::Database(e.to_string()))
    }

    fn load_session_by_id_tx(
        conn: &Connection,
        session_id: &str,
    ) -> Result<Option<XSessionRecord>, DomainError> {
        let sql = format!(
            "SELECT {} FROM xbox_live_xsessions WHERE id = ?1",
            Self::SESSION_SELECT_COLS
        );
        let Some(mut rec) = conn
            .query_row(&sql, params![session_id], Self::map_session_row_without_participants)
            .optional()
            .map_err(|e| DomainError::Database(e.to_string()))?
        else {
            return Ok(None);
        };
        rec.participants = Self::load_participants_tx(conn, &rec.id)?;
        rec.joinable = rec.compute_joinable();
        Ok(Some(rec))
    }

    fn recompute_and_persist_slots_tx(
        conn: &Connection,
        session_id: &str,
        now: &str,
    ) -> Result<XSessionRecord, DomainError> {
        let current = Self::load_session_by_id_tx(conn, session_id)?
            .ok_or_else(|| DomainError::NotFound(format!("XSession '{session_id}' não encontrada")))?;
        let lc = XSessionLifecycleState::parse(&current.lifecycle_state)
            .unwrap_or(XSessionLifecycleState::Joinable);
        let acc = recompute_session_slots(
            current.max_public_slots,
            current.max_private_slots,
            lc,
            &current.participants,
        );
        let total_packets: i64 = current
            .participants
            .iter()
            .map(|p| p.confirmed_packets_rx.max(0) + p.confirmed_packets_tx.max(0))
            .sum();

        conn.execute(
            "UPDATE xbox_live_xsessions
             SET max_public_slots = ?1,
                 max_private_slots = ?2,
                 filled_public_slots = ?3,
                 filled_private_slots = ?4,
                 open_public_slots = ?5,
                 open_private_slots = ?6,
                 max_players = ?7,
                 lifecycle_state = ?8,
                 status = ?9,
                 transport_packets_confirmed = ?10,
                 updated_at = ?11
             WHERE id = ?12",
            params![
                acc.max_public_slots,
                acc.max_private_slots,
                acc.filled_public_slots,
                acc.filled_private_slots,
                acc.open_public_slots,
                acc.open_private_slots,
                acc.max_players,
                acc.recomputed_lifecycle.as_str(),
                acc.recomputed_lifecycle.to_legacy_status(),
                total_packets.max(current.transport_packets_confirmed),
                now,
                session_id,
            ],
        )
        .map_err(|e| DomainError::Database(format!("recompute xsession slots: {e}")))?;

        Self::load_session_by_id_tx(conn, session_id)?
            .ok_or_else(|| DomainError::NotFound(format!("XSession '{session_id}' não encontrada")))
    }

    pub fn create_xsession(
        &self,
        input: CreateXSessionInput,
    ) -> Result<XSessionRecord, MultiplayerRuleError> {
        let host_xuid =
            validate_xbox_xuid(&input.host_xuid).map_err(MultiplayerRuleError::from)?;
        let clean_title = match input.title_id_hex.as_deref() {
            Some(raw) if !raw.trim().is_empty() => {
                Some(validate_xbox_title_id(raw).map_err(MultiplayerRuleError::from)?)
            }
            _ => None,
        };
        let privacy = XSessionPrivacyMode::parse(&input.privacy_mode)
            .map_err(MultiplayerRuleError::from)?;
        let initial_lc = match input.initial_lifecycle_state.as_deref() {
            Some(raw) if !raw.trim().is_empty() => {
                let parsed = XSessionLifecycleState::parse(raw)
                    .map_err(MultiplayerRuleError::from)?;
                if parsed == XSessionLifecycleState::Creating {
                    XSessionLifecycleState::Joinable
                } else {
                    parsed
                }
            }
            _ => XSessionLifecycleState::Joinable,
        };
        let xnkid_hex = {
            let norm = normalize_hex_fixed(&input.xnkid_hex, 16, "xnkidHex")
                .map_err(MultiplayerRuleError::from)?;
            if norm.is_empty() {
                generate_random_xnkid_hex()
            } else {
                norm
            }
        };
        let xnkey_hex = {
            let norm = normalize_hex_fixed(&input.xnkey_hex, 32, "xnkeyHex")
                .map_err(MultiplayerRuleError::from)?;
            if norm.is_empty() {
                generate_random_xnkey_hex()
            } else {
                norm
            }
        };
        let session_mode = match input.session_mode.as_str() {
            "system_link_lan" | "xsession_matchmaking" | "lan_party" | "relay" => {
                input.session_mode.as_str()
            }
            _ => "system_link_lan",
        };
        let max_pub = input.max_public_slots.clamp(0, 16);
        let max_priv = input.max_private_slots.clamp(0, 16);
        let (max_pub, max_priv) = if max_pub + max_priv < 2 {
            (2, 0)
        } else {
            (max_pub, max_priv)
        };
        let max_players = (max_pub + max_priv).clamp(2, 16);

        let sid = input
            .id
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        let join_code = format!(
            "XS{}",
            sid.replace('-', "").chars().take(6).collect::<String>()
        )
        .to_ascii_uppercase();
        let now = now_utc_rfc3339();
        let expires_at = future_utc_rfc3339(XSESSION_STALE_TIMEOUT_SECS);
        let sl_port = input.system_link_port.max(1);
        let qos_port = if input.qos_port == 0 { sl_port } else { input.qos_port };
        let host_slot_type = if max_pub > 0 { "public" } else { "private" };

        self.db
            .with_connection_mut(|conn| {
                let tx = conn
                    .transaction_with_behavior(TransactionBehavior::Immediate)
                    .map_err(|e| DomainError::Database(e.to_string()))?;

                // Prevent session hijack via client-supplied `sessionId` colliding with another host's session.
                let existing_host: Option<String> = tx
                    .query_row(
                        "SELECT host_xuid FROM xbox_live_xsessions WHERE id = ?1",
                        params![sid],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                if let Some(ref existing_hx) = existing_host {
                    if !existing_hx.eq_ignore_ascii_case(&host_xuid) {
                        return Ok(Err(MultiplayerRuleError::PrivacyDenied {
                            code: "HOST_ONLY",
                            message: "Sessão pertence a outro host e não pode ser sobrescrita"
                                .to_string(),
                        }));
                    }
                }

                tx.execute(
                    "INSERT INTO xbox_live_xsessions (
                        id, host_installation_id, host_xuid, host_gamertag, title_id_hex,
                        game_title, game_version, session_mode, status, lifecycle_state,
                        privacy_mode, flags, max_public_slots, max_private_slots,
                        open_public_slots, open_private_slots, filled_public_slots,
                        filled_private_slots, max_players, allow_join_in_progress,
                        allow_invites, allow_friends_join, join_code, xnkid_hex, xnkey_hex,
                        host_lan_ip, host_public_ip, system_link_port, qos_port,
                        relay_endpoint, qos_payload_hex, properties_json, contexts_json,
                        last_heartbeat_at, expires_at, transport_packets_confirmed,
                        created_at, updated_at
                     ) VALUES (
                        ?1, ?2, ?3, ?4, ?5,
                        ?6, ?7, ?8, ?9, ?10,
                        ?11, ?12, ?13, ?14,
                        ?15, ?16, ?17,
                        ?18, ?19, ?20,
                        ?21, ?22, ?23, ?24, ?25,
                        ?26, ?27, ?28, ?29,
                        ?30, ?31, ?32, ?33,
                        ?34, ?35, 0,
                        ?36, ?37
                     )
                     ON CONFLICT(id) DO UPDATE SET
                        host_installation_id = excluded.host_installation_id,
                        host_gamertag = excluded.host_gamertag,
                        title_id_hex = COALESCE(excluded.title_id_hex, xbox_live_xsessions.title_id_hex),
                        game_title = excluded.game_title,
                        game_version = excluded.game_version,
                        status = excluded.status,
                        lifecycle_state = excluded.lifecycle_state,
                        privacy_mode = excluded.privacy_mode,
                        flags = excluded.flags,
                        max_public_slots = excluded.max_public_slots,
                        max_private_slots = excluded.max_private_slots,
                        max_players = excluded.max_players,
                        allow_join_in_progress = excluded.allow_join_in_progress,
                        allow_invites = excluded.allow_invites,
                        allow_friends_join = excluded.allow_friends_join,
                        xnkid_hex = excluded.xnkid_hex,
                        xnkey_hex = excluded.xnkey_hex,
                        host_lan_ip = excluded.host_lan_ip,
                        host_public_ip = excluded.host_public_ip,
                        system_link_port = excluded.system_link_port,
                        qos_port = excluded.qos_port,
                        relay_endpoint = excluded.relay_endpoint,
                        qos_payload_hex = excluded.qos_payload_hex,
                        properties_json = excluded.properties_json,
                        contexts_json = excluded.contexts_json,
                        last_heartbeat_at = excluded.last_heartbeat_at,
                        expires_at = excluded.expires_at,
                        updated_at = excluded.updated_at
                     WHERE upper(xbox_live_xsessions.host_xuid) = upper(excluded.host_xuid)",
                    params![
                        sid,
                        input.host_installation_id,
                        host_xuid,
                        input.host_gamertag,
                        clean_title,
                        input.game_title,
                        input.game_version.trim(),
                        session_mode,
                        initial_lc.to_legacy_status(),
                        initial_lc.as_str(),
                        privacy.as_str(),
                        input.flags.max(0),
                        max_pub,
                        max_priv,
                        if host_slot_type == "public" {
                            (max_pub - 1).max(0)
                        } else {
                            max_pub
                        },
                        if host_slot_type == "private" {
                            (max_priv - 1).max(0)
                        } else {
                            max_priv
                        },
                        i64::from(host_slot_type == "public"),
                        i64::from(host_slot_type == "private"),
                        max_players,
                        i64::from(input.allow_join_in_progress),
                        i64::from(input.allow_invites),
                        i64::from(input.allow_friends_join),
                        join_code,
                        xnkid_hex,
                        xnkey_hex,
                        input.host_lan_ip,
                        input.host_public_ip,
                        i64::from(sl_port),
                        i64::from(qos_port),
                        input.relay_endpoint,
                        input.qos_payload_hex,
                        input.properties_json,
                        input.contexts_json,
                        now,
                        expires_at,
                        now,
                        now,
                    ],
                )
                .map_err(|e| DomainError::Database(format!("create xsession: {e}")))?;

                // Host owns the session locally and starts in 'connected' state.
                tx.execute(
                    "INSERT INTO xbox_live_xsession_participants (
                        session_id, xuid, gamertag, installation_id, slot_type, is_host,
                        join_state, confirmed_packets_rx, confirmed_packets_tx,
                        last_packet_at, joined_at, updated_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, 1, 'connected', 0, 0, '', ?6, ?6)
                     ON CONFLICT(session_id, xuid) DO UPDATE SET
                        gamertag = excluded.gamertag,
                        installation_id = excluded.installation_id,
                        is_host = 1,
                        join_state = 'connected',
                        updated_at = excluded.updated_at",
                    params![
                        sid,
                        host_xuid,
                        input.host_gamertag,
                        input.host_installation_id,
                        host_slot_type,
                        now,
                    ],
                )
                .map_err(|e| DomainError::Database(format!("insert host participant: {e}")))?;

                let saved = Self::recompute_and_persist_slots_tx(&tx, &sid, &now)?;
                tx.commit()
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                Ok(Ok(saved))
            })
            .map_err(MultiplayerRuleError::from)?
    }

    /// Persists an `XSessionRecord` received from a paired LAN Hub via `POST /api/v1/lan/sync/xsession`.
    pub fn upsert_synced_xsession(
        &self,
        session: &XSessionRecord,
    ) -> Result<XSessionRecord, DomainError> {
        let host_xuid = validate_xbox_xuid(&session.host_xuid)?;
        let clean_title = match session.title_id_hex.as_deref() {
            Some(raw) if !raw.trim().is_empty() => Some(validate_xbox_title_id(raw)?),
            _ => None,
        };
        let lc = XSessionLifecycleState::parse(&session.lifecycle_state)
            .unwrap_or(XSessionLifecycleState::Joinable);
        let privacy = XSessionPrivacyMode::parse(&session.privacy_mode)
            .unwrap_or(XSessionPrivacyMode::FriendsOnly);
        let session_mode = match session.session_mode.as_str() {
            "system_link_lan" | "xsession_matchmaking" | "lan_party" | "relay" => {
                session.session_mode.as_str()
            }
            _ => "system_link_lan",
        };
        let now = now_utc_rfc3339();
        let created_at = if session.created_at.ends_with('Z') && session.created_at.len() >= 20 {
            session.created_at.clone()
        } else {
            now.clone()
        };
        let updated_at = if session.updated_at.ends_with('Z') && session.updated_at.len() >= 20 {
            session.updated_at.clone()
        } else {
            now.clone()
        };
        let last_hb = if session.last_heartbeat_at.is_empty() {
            now.clone()
        } else {
            session.last_heartbeat_at.clone()
        };
        let expires_at = if session.expires_at.is_empty() {
            future_utc_rfc3339(XSESSION_STALE_TIMEOUT_SECS)
        } else {
            session.expires_at.clone()
        };
        let sl_port = session.system_link_port.max(1);
        let qos_port = if session.qos_port == 0 {
            sl_port
        } else {
            session.qos_port
        };
        let max_pub = session.max_public_slots.clamp(0, 16);
        let max_priv = session.max_private_slots.clamp(0, 16);
        let max_players = session.max_players.clamp(2, 16);

        self.db.with_connection_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|e| DomainError::Database(e.to_string()))?;

            tx.execute(
                "INSERT INTO xbox_live_xsessions (
                    id, host_installation_id, host_xuid, host_gamertag, title_id_hex,
                    game_title, game_version, session_mode, status, lifecycle_state,
                    privacy_mode, flags, max_public_slots, max_private_slots,
                    open_public_slots, open_private_slots, filled_public_slots,
                    filled_private_slots, max_players, allow_join_in_progress,
                    allow_invites, allow_friends_join, join_code, xnkid_hex, xnkey_hex,
                    host_lan_ip, host_public_ip, system_link_port, qos_port,
                    relay_endpoint, qos_payload_hex, properties_json, contexts_json,
                    last_heartbeat_at, expires_at, transport_packets_confirmed,
                    created_at, updated_at
                 ) VALUES (
                    ?1, ?2, ?3, ?4, ?5,
                    ?6, ?7, ?8, ?9, ?10,
                    ?11, ?12, ?13, ?14,
                    ?15, ?16, ?17,
                    ?18, ?19, ?20,
                    ?21, ?22, ?23, ?24, ?25,
                    ?26, ?27, ?28, ?29,
                    ?30, ?31, ?32, ?33,
                    ?34, ?35, ?36,
                    ?37, ?38
                 )
                 ON CONFLICT(id) DO UPDATE SET
                    host_installation_id = excluded.host_installation_id,
                    host_xuid = excluded.host_xuid,
                    host_gamertag = excluded.host_gamertag,
                    title_id_hex = COALESCE(excluded.title_id_hex, xbox_live_xsessions.title_id_hex),
                    game_title = excluded.game_title,
                    game_version = excluded.game_version,
                    status = excluded.status,
                    lifecycle_state = excluded.lifecycle_state,
                    privacy_mode = excluded.privacy_mode,
                    flags = excluded.flags,
                    max_public_slots = excluded.max_public_slots,
                    max_private_slots = excluded.max_private_slots,
                    open_public_slots = excluded.open_public_slots,
                    open_private_slots = excluded.open_private_slots,
                    filled_public_slots = excluded.filled_public_slots,
                    filled_private_slots = excluded.filled_private_slots,
                    max_players = excluded.max_players,
                    allow_join_in_progress = excluded.allow_join_in_progress,
                    allow_invites = excluded.allow_invites,
                    allow_friends_join = excluded.allow_friends_join,
                    xnkid_hex = CASE WHEN excluded.xnkid_hex != '' THEN excluded.xnkid_hex ELSE xbox_live_xsessions.xnkid_hex END,
                    xnkey_hex = CASE WHEN excluded.xnkey_hex != '' THEN excluded.xnkey_hex ELSE xbox_live_xsessions.xnkey_hex END,
                    host_lan_ip = CASE WHEN excluded.host_lan_ip != '' THEN excluded.host_lan_ip ELSE xbox_live_xsessions.host_lan_ip END,
                    host_public_ip = excluded.host_public_ip,
                    system_link_port = excluded.system_link_port,
                    qos_port = excluded.qos_port,
                    relay_endpoint = CASE WHEN excluded.relay_endpoint != '' THEN excluded.relay_endpoint ELSE xbox_live_xsessions.relay_endpoint END,
                    qos_payload_hex = excluded.qos_payload_hex,
                    properties_json = excluded.properties_json,
                    contexts_json = excluded.contexts_json,
                    last_heartbeat_at = excluded.last_heartbeat_at,
                    expires_at = excluded.expires_at,
                    transport_packets_confirmed = MAX(xbox_live_xsessions.transport_packets_confirmed, excluded.transport_packets_confirmed),
                    updated_at = excluded.updated_at
                 WHERE excluded.updated_at >= xbox_live_xsessions.updated_at",
                params![
                    session.id,
                    session.host_installation_id,
                    host_xuid,
                    session.host_gamertag,
                    clean_title,
                    session.game_title,
                    session.game_version,
                    session_mode,
                    lc.to_legacy_status(),
                    lc.as_str(),
                    privacy.as_str(),
                    session.flags.max(0),
                    max_pub,
                    max_priv,
                    session.open_public_slots.clamp(0, 16),
                    session.open_private_slots.clamp(0, 16),
                    session.filled_public_slots.clamp(0, 16),
                    session.filled_private_slots.clamp(0, 16),
                    max_players,
                    i64::from(session.allow_join_in_progress),
                    i64::from(session.allow_invites),
                    i64::from(session.allow_friends_join),
                    session.join_code,
                    session.xnkid_hex.to_ascii_uppercase(),
                    session.xnkey_hex.to_ascii_uppercase(),
                    session.host_lan_ip,
                    session.host_public_ip,
                    i64::from(sl_port),
                    i64::from(qos_port),
                    session.relay_endpoint,
                    session.qos_payload_hex,
                    session.properties_json,
                    session.contexts_json,
                    last_hb,
                    expires_at,
                    session.transport_packets_confirmed.max(0),
                    created_at,
                    updated_at,
                ],
            )
            .map_err(|e| DomainError::Database(format!("upsert synced xsession: {e}")))?;

            for p in &session.participants {
                let Ok(pxuid) = validate_xbox_xuid(&p.xuid) else {
                    continue;
                };
                let pstate = XSessionParticipantState::parse(&p.join_state)
                    .unwrap_or(XSessionParticipantState::Joining);
                let slot_type = if p.slot_type == "private" {
                    "private"
                } else {
                    "public"
                };
                let p_joined = if p.joined_at.ends_with('Z') && p.joined_at.len() >= 20 {
                    p.joined_at.clone()
                } else {
                    now.clone()
                };
                let p_updated = if p.updated_at.ends_with('Z') && p.updated_at.len() >= 20 {
                    p.updated_at.clone()
                } else {
                    now.clone()
                };
                tx.execute(
                    "INSERT INTO xbox_live_xsession_participants (
                        session_id, xuid, gamertag, installation_id, slot_type, is_host,
                        join_state, confirmed_packets_rx, confirmed_packets_tx,
                        last_packet_at, joined_at, updated_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
                     ON CONFLICT(session_id, xuid) DO UPDATE SET
                        gamertag = CASE WHEN excluded.gamertag != '' THEN excluded.gamertag ELSE xbox_live_xsession_participants.gamertag END,
                        installation_id = excluded.installation_id,
                        slot_type = excluded.slot_type,
                        is_host = excluded.is_host,
                        join_state = CASE
                            WHEN xbox_live_xsession_participants.join_state = 'connected'
                             AND excluded.join_state = 'joining'
                            THEN 'connected'
                            ELSE excluded.join_state
                        END,
                        confirmed_packets_rx = MAX(xbox_live_xsession_participants.confirmed_packets_rx, excluded.confirmed_packets_rx),
                        confirmed_packets_tx = MAX(xbox_live_xsession_participants.confirmed_packets_tx, excluded.confirmed_packets_tx),
                        last_packet_at = CASE WHEN excluded.last_packet_at != '' THEN excluded.last_packet_at ELSE xbox_live_xsession_participants.last_packet_at END,
                        updated_at = excluded.updated_at
                     WHERE excluded.updated_at >= xbox_live_xsession_participants.updated_at",
                    params![
                        session.id,
                        pxuid,
                        p.gamertag,
                        p.installation_id,
                        slot_type,
                        i64::from(p.is_host),
                        pstate.as_str(),
                        p.confirmed_packets_rx.max(0),
                        p.confirmed_packets_tx.max(0),
                        p.last_packet_at,
                        p_joined,
                        p_updated,
                    ],
                )
                .map_err(|e| DomainError::Database(format!("upsert synced participant: {e}")))?;
            }

            let saved = Self::recompute_and_persist_slots_tx(&tx, &session.id, &updated_at)?;
            tx.commit()
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(saved)
        })
    }

    pub fn get_xsession(&self, session_id_or_xnkid: &str) -> Result<Option<XSessionRecord>, DomainError> {
        self.db.with_connection(|conn| {
            let _ = Self::prune_expired_tx(conn);
            let Some(sid) = Self::resolve_session_id_tx(conn, session_id_or_xnkid)? else {
                return Ok(None);
            };
            Self::load_session_by_id_tx(conn, &sid)
        })
    }

    pub fn modify_xsession(
        &self,
        actor_xuid_raw: &str,
        input: ModifyXSessionInput,
    ) -> Result<XSessionRecord, MultiplayerRuleError> {
        let actor_xuid =
            validate_xbox_xuid(actor_xuid_raw).map_err(MultiplayerRuleError::from)?;
        let now = now_utc_rfc3339();
        let expires_at = future_utc_rfc3339(XSESSION_STALE_TIMEOUT_SECS);
        self.db
            .with_connection_mut(|conn| {
                let tx = conn
                    .transaction_with_behavior(TransactionBehavior::Immediate)
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                Self::prune_expired_tx(&tx)?;
                let Some(sid) = Self::resolve_session_id_tx(&tx, &input.session_id_or_xnkid)? else {
                    return Ok(Err(MultiplayerRuleError::NotFound(format!(
                        "XSession '{}' não encontrada",
                        input.session_id_or_xnkid
                    ))));
                };
                let Some(existing) = Self::load_session_by_id_tx(&tx, &sid)? else {
                    return Ok(Err(MultiplayerRuleError::NotFound(format!(
                        "XSession '{sid}' não encontrada"
                    ))));
                };
                if !existing.host_xuid.eq_ignore_ascii_case(&actor_xuid) {
                    return Ok(Err(MultiplayerRuleError::PrivacyDenied {
                        code: "HOST_ONLY",
                        message: "Apenas o host da XSession pode modificar esta sessão".to_string(),
                    }));
                }
                let cur_lc = XSessionLifecycleState::parse(&existing.lifecycle_state)
                    .unwrap_or(XSessionLifecycleState::Closed);
                if cur_lc.is_terminal() {
                    return Ok(Err(MultiplayerRuleError::SessionClosed {
                        code: "SESSION_CLOSED",
                        message: "Sessão já encerrada não pode ser modificada".to_string(),
                    }));
                }

                let privacy = match input.privacy_mode.as_deref() {
                    Some(raw) => XSessionPrivacyMode::parse(raw)?.as_str().to_string(),
                    None => existing.privacy_mode.clone(),
                };
                let max_pub = input
                    .max_public_slots
                    .unwrap_or(existing.max_public_slots)
                    .clamp(0, 16);
                let max_priv = input
                    .max_private_slots
                    .unwrap_or(existing.max_private_slots)
                    .clamp(0, 16);
                let (max_pub, max_priv) = if max_pub + max_priv < 2 {
                    (2, 0)
                } else {
                    (max_pub, max_priv)
                };

                tx.execute(
                    "UPDATE xbox_live_xsessions
                     SET game_title = ?1,
                         game_version = ?2,
                         privacy_mode = ?3,
                         max_public_slots = ?4,
                         max_private_slots = ?5,
                         allow_join_in_progress = ?6,
                         allow_invites = ?7,
                         allow_friends_join = ?8,
                         flags = ?9,
                         qos_payload_hex = ?10,
                         properties_json = ?11,
                         contexts_json = ?12,
                         relay_endpoint = ?13,
                         host_public_ip = ?14,
                         last_heartbeat_at = ?15,
                         expires_at = ?16,
                         updated_at = ?15
                     WHERE id = ?17",
                    params![
                        input.game_title.unwrap_or(existing.game_title),
                        input
                            .game_version
                            .map(|s| s.trim().to_string())
                            .unwrap_or(existing.game_version),
                        privacy,
                        max_pub,
                        max_priv,
                        i64::from(
                            input
                                .allow_join_in_progress
                                .unwrap_or(existing.allow_join_in_progress)
                        ),
                        i64::from(input.allow_invites.unwrap_or(existing.allow_invites)),
                        i64::from(
                            input
                                .allow_friends_join
                                .unwrap_or(existing.allow_friends_join)
                        ),
                        input.flags.unwrap_or(existing.flags).max(0),
                        input.qos_payload_hex.unwrap_or(existing.qos_payload_hex),
                        input.properties_json.unwrap_or(existing.properties_json),
                        input.contexts_json.unwrap_or(existing.contexts_json),
                        input.relay_endpoint.unwrap_or(existing.relay_endpoint),
                        input.host_public_ip.unwrap_or(existing.host_public_ip),
                        now,
                        expires_at,
                        sid,
                    ],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;

                let saved = Self::recompute_and_persist_slots_tx(&tx, &sid, &now)?;
                tx.commit()
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                Ok(Ok(saved))
            })
            .map_err(MultiplayerRuleError::from)?
    }

    pub fn transition_xsession_state(
        &self,
        actor_xuid_raw: &str,
        session_id_or_xnkid: &str,
        target: XSessionLifecycleState,
    ) -> Result<XSessionRecord, MultiplayerRuleError> {
        let actor_xuid =
            validate_xbox_xuid(actor_xuid_raw).map_err(MultiplayerRuleError::from)?;
        let now = now_utc_rfc3339();
        let expires_at = future_utc_rfc3339(XSESSION_STALE_TIMEOUT_SECS);
        self.db
            .with_connection_mut(|conn| {
                let tx = conn
                    .transaction_with_behavior(TransactionBehavior::Immediate)
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                Self::prune_expired_tx(&tx)?;
                let Some(sid) = Self::resolve_session_id_tx(&tx, session_id_or_xnkid)? else {
                    return Ok(Err(MultiplayerRuleError::NotFound(format!(
                        "XSession '{session_id_or_xnkid}' não encontrada"
                    ))));
                };
                let Some(existing) = Self::load_session_by_id_tx(&tx, &sid)? else {
                    return Ok(Err(MultiplayerRuleError::NotFound(format!(
                        "XSession '{sid}' não encontrada"
                    ))));
                };
                if !existing.host_xuid.eq_ignore_ascii_case(&actor_xuid) {
                    return Ok(Err(MultiplayerRuleError::PrivacyDenied {
                        code: "HOST_ONLY",
                        message: "Apenas o host da XSession pode alterar o estado desta sessão"
                            .to_string(),
                    }));
                }
                let current = XSessionLifecycleState::parse(&existing.lifecycle_state)
                    .unwrap_or(XSessionLifecycleState::Closed);
                if !current.can_transition_to(target) {
                    return Ok(Err(MultiplayerRuleError::SessionClosed {
                        code: "SESSION_CLOSED",
                        message: format!(
                            "Transição inválida de '{}' para '{}'",
                            current.as_str(),
                            target.as_str()
                        ),
                    }));
                }

                tx.execute(
                    "UPDATE xbox_live_xsessions
                     SET lifecycle_state = ?1,
                         status = ?2,
                         last_heartbeat_at = ?3,
                         expires_at = CASE WHEN ?1 IN ('closing', 'closed') THEN expires_at ELSE ?4 END,
                         updated_at = ?3
                     WHERE id = ?5",
                    params![
                        target.as_str(),
                        target.to_legacy_status(),
                        now,
                        expires_at,
                        sid,
                    ],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;

                if target.is_terminal() {
                    tx.execute(
                        "UPDATE xbox_live_xsession_participants
                         SET join_state = 'disconnected', updated_at = ?1
                         WHERE session_id = ?2 AND join_state NOT IN ('left', 'disconnected')",
                        params![now, sid],
                    )
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                }

                let saved = Self::recompute_and_persist_slots_tx(&tx, &sid, &now)?;
                tx.commit()
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                Ok(Ok(saved))
            })
            .map_err(MultiplayerRuleError::from)?
    }

    pub fn heartbeat_xsession(
        &self,
        actor_xuid_raw: &str,
        session_id_or_xnkid: &str,
    ) -> Result<XSessionRecord, MultiplayerRuleError> {
        let actor_xuid =
            validate_xbox_xuid(actor_xuid_raw).map_err(MultiplayerRuleError::from)?;
        let now = now_utc_rfc3339();
        let expires_at = future_utc_rfc3339(XSESSION_STALE_TIMEOUT_SECS);
        self.db
            .with_connection_mut(|conn| {
                let tx = conn
                    .transaction_with_behavior(TransactionBehavior::Immediate)
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                Self::prune_expired_tx(&tx)?;
                let Some(sid) = Self::resolve_session_id_tx(&tx, session_id_or_xnkid)? else {
                    return Ok(Err(MultiplayerRuleError::NotFound(format!(
                        "XSession '{session_id_or_xnkid}' não encontrada"
                    ))));
                };
                let Some(existing) = Self::load_session_by_id_tx(&tx, &sid)? else {
                    return Ok(Err(MultiplayerRuleError::NotFound(format!(
                        "XSession '{sid}' não encontrada"
                    ))));
                };
                if !existing.host_xuid.eq_ignore_ascii_case(&actor_xuid) {
                    return Ok(Err(MultiplayerRuleError::PrivacyDenied {
                        code: "HOST_ONLY",
                        message: "Apenas o host da XSession pode enviar heartbeat desta sessão"
                            .to_string(),
                    }));
                }
                let cur = XSessionLifecycleState::parse(&existing.lifecycle_state)
                    .unwrap_or(XSessionLifecycleState::Closed);
                if cur.is_terminal() {
                    return Ok(Err(MultiplayerRuleError::SessionClosed {
                        code: "SESSION_CLOSED",
                        message: "Sessão expirada ou encerrada".to_string(),
                    }));
                }

                tx.execute(
                    "UPDATE xbox_live_xsessions
                     SET last_heartbeat_at = ?1, expires_at = ?2, updated_at = ?1
                     WHERE id = ?3",
                    params![now, expires_at, sid],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;

                let saved = Self::load_session_by_id_tx(&tx, &sid)?
                    .ok_or_else(|| DomainError::NotFound(sid.clone()))?;
                tx.commit()
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                Ok(Ok(saved))
            })
            .map_err(MultiplayerRuleError::from)?
    }

    #[allow(clippy::too_many_arguments)]
    pub fn migrate_host(
        &self,
        actor_xuid_raw: &str,
        session_id_or_xnkid: &str,
        new_host_xuid_raw: &str,
        new_host_gamertag: &str,
        new_host_installation_id: Option<&str>,
        new_host_lan_ip: Option<&str>,
        new_system_link_port: Option<u16>,
        new_relay_endpoint: Option<&str>,
    ) -> Result<XSessionRecord, MultiplayerRuleError> {
        let actor_xuid =
            validate_xbox_xuid(actor_xuid_raw).map_err(MultiplayerRuleError::from)?;
        let new_host_xuid =
            validate_xbox_xuid(new_host_xuid_raw).map_err(MultiplayerRuleError::from)?;
        let now = now_utc_rfc3339();
        let expires_at = future_utc_rfc3339(XSESSION_STALE_TIMEOUT_SECS);
        self.db
            .with_connection_mut(|conn| {
                let tx = conn
                    .transaction_with_behavior(TransactionBehavior::Immediate)
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                Self::prune_expired_tx(&tx)?;
                let Some(sid) = Self::resolve_session_id_tx(&tx, session_id_or_xnkid)? else {
                    return Ok(Err(MultiplayerRuleError::NotFound(format!(
                        "XSession '{session_id_or_xnkid}' não encontrada"
                    ))));
                };
                let Some(existing) = Self::load_session_by_id_tx(&tx, &sid)? else {
                    return Ok(Err(MultiplayerRuleError::NotFound(sid.clone())));
                };
                if !existing.host_xuid.eq_ignore_ascii_case(&actor_xuid) {
                    return Ok(Err(MultiplayerRuleError::PrivacyDenied {
                        code: "HOST_ONLY",
                        message: "Apenas o host atual da XSession pode migrar a liderança"
                            .to_string(),
                    }));
                }
                if XSessionLifecycleState::parse(&existing.lifecycle_state)
                    .unwrap_or(XSessionLifecycleState::Closed)
                    .is_terminal()
                {
                    return Ok(Err(MultiplayerRuleError::SessionClosed {
                        code: "SESSION_CLOSED",
                        message: "Não é possível migrar host de sessão encerrada".to_string(),
                    }));
                }

                let existing_participant = existing
                    .participants
                    .iter()
                    .find(|p| p.xuid.eq_ignore_ascii_case(&new_host_xuid));
                let is_active_participant = existing_participant.is_some_and(|p| {
                    XSessionParticipantState::parse(&p.join_state)
                        .is_ok_and(XSessionParticipantState::occupies_slot)
                });
                if !is_active_participant {
                    return Ok(Err(MultiplayerRuleError::Validation(
                        "O novo host deve ser um participante ativo da XSession".to_string(),
                    )));
                }
                let eff_gt = if !new_host_gamertag.trim().is_empty() {
                    new_host_gamertag.trim().to_string()
                } else {
                    existing_participant
                        .map(|p| p.gamertag.clone())
                        .unwrap_or_else(|| "Host360".to_string())
                };
                let eff_inst = new_host_installation_id
                    .filter(|s| !s.trim().is_empty())
                    .map(ToString::to_string)
                    .or_else(|| existing_participant.map(|p| p.installation_id.clone()))
                    .unwrap_or_else(|| existing.host_installation_id.clone());
                let eff_ip = new_host_lan_ip
                    .filter(|s| !s.trim().is_empty())
                    .map(ToString::to_string)
                    .unwrap_or_else(|| existing.host_lan_ip.clone());
                let eff_port = new_system_link_port.unwrap_or(existing.system_link_port).max(1);
                let eff_relay = new_relay_endpoint
                    .filter(|s| !s.trim().is_empty())
                    .map(ToString::to_string)
                    .unwrap_or_else(|| existing.relay_endpoint.clone());

                tx.execute(
                    "UPDATE xbox_live_xsession_participants SET is_host = 0, updated_at = ?1
                     WHERE session_id = ?2",
                    params![now, sid],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;

                tx.execute(
                    "INSERT INTO xbox_live_xsession_participants (
                        session_id, xuid, gamertag, installation_id, slot_type, is_host,
                        join_state, confirmed_packets_rx, confirmed_packets_tx,
                        last_packet_at, joined_at, updated_at
                     ) VALUES (?1, ?2, ?3, ?4, 'public', 1, 'connected', 0, 0, '', ?5, ?5)
                     ON CONFLICT(session_id, xuid) DO UPDATE SET
                        gamertag = excluded.gamertag,
                        installation_id = excluded.installation_id,
                        is_host = 1,
                        join_state = 'connected',
                        updated_at = excluded.updated_at",
                    params![sid, new_host_xuid, eff_gt, eff_inst, now],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;

                tx.execute(
                    "UPDATE xbox_live_xsessions
                     SET host_installation_id = ?1,
                         host_xuid = ?2,
                         host_gamertag = ?3,
                         host_lan_ip = ?4,
                         system_link_port = ?5,
                         qos_port = ?5,
                         relay_endpoint = ?6,
                         last_heartbeat_at = ?7,
                         expires_at = ?8,
                         updated_at = ?7
                     WHERE id = ?9",
                    params![
                        eff_inst,
                        new_host_xuid,
                        eff_gt,
                        eff_ip,
                        i64::from(eff_port),
                        eff_relay,
                        now,
                        expires_at,
                        sid,
                    ],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;

                let saved = Self::recompute_and_persist_slots_tx(&tx, &sid, &now)?;
                tx.commit()
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                Ok(Ok(saved))
            })
            .map_err(MultiplayerRuleError::from)?
    }

    /// Joins a player to an XSession, strictly enforcing capacity, closure, version compatibility,
    /// and privacy. Remote joiners ALWAYS enter in `'joining'` state (NEVER `'connected'`).
    pub fn join_xsession(
        &self,
        input: JoinXSessionInput,
    ) -> Result<XSessionRecord, MultiplayerRuleError> {
        let joiner_xuid = validate_xbox_xuid(&input.xuid).map_err(MultiplayerRuleError::from)?;
        let now = now_utc_rfc3339();
        self.db
            .with_connection_mut(|conn| {
                let tx = conn
                    .transaction_with_behavior(TransactionBehavior::Immediate)
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                let _ = Self::prune_expired_tx(&tx);
                let Some(sid) = Self::resolve_session_id_tx(&tx, &input.session_id_or_xnkid)? else {
                    return Ok(Err(MultiplayerRuleError::NotFound(format!(
                        "XSession '{}' não encontrada",
                        input.session_id_or_xnkid
                    ))));
                };
                let Some(session) = Self::load_session_by_id_tx(&tx, &sid)? else {
                    return Ok(Err(MultiplayerRuleError::NotFound(sid)));
                };

                let lc = XSessionLifecycleState::parse(&session.lifecycle_state)
                    .unwrap_or(XSessionLifecycleState::Closed);
                let privacy = XSessionPrivacyMode::parse(&session.privacy_mode)
                    .unwrap_or(XSessionPrivacyMode::FriendsOnly);
                let is_host = session.host_xuid.eq_ignore_ascii_case(&joiner_xuid);

                let existing_participant = session
                    .participants
                    .iter()
                    .find(|p| p.xuid.eq_ignore_ascii_case(&joiner_xuid));
                let already_active = existing_participant.is_some_and(|p| {
                    XSessionParticipantState::parse(&p.join_state)
                        .is_ok_and(XSessionParticipantState::occupies_slot)
                });

                let has_invite_row: i64 = tx
                    .query_row(
                        "SELECT COUNT(*) FROM xbox_live_game_invites
                         WHERE session_id = ?1
                           AND upper(recipient_xuid) = upper(?2)
                           AND status IN ('pending', 'accepted')",
                        params![sid, joiner_xuid],
                        |r| r.get(0),
                    )
                    .unwrap_or(0);
                let has_invite = has_invite_row > 0
                    || existing_participant.is_some_and(|p| p.join_state == "invited");

                let decision = match validate_join_eligibility(&JoinEligibilityInput {
                    lifecycle_state: lc,
                    privacy_mode: privacy,
                    allow_join_in_progress: session.allow_join_in_progress,
                    allow_friends_join: session.allow_friends_join,
                    host_version: &session.game_version,
                    client_version: &input.client_game_version,
                    open_public_slots: session.open_public_slots,
                    open_private_slots: session.open_private_slots,
                    preferred_slot_type: &input.preferred_slot_type,
                    is_host,
                    is_friend: input.is_friend,
                    has_invite,
                    already_active_participant: already_active,
                }) {
                    Ok(d) => d,
                    Err(rule_err) => return Ok(Err(rule_err)),
                };

                match decision {
                    JoinSlotDecision::AlreadyActive => {
                        tx.execute(
                            "UPDATE xbox_live_xsession_participants
                             SET gamertag = CASE WHEN ?1 != '' THEN ?1 ELSE gamertag END,
                                 updated_at = ?2
                             WHERE session_id = ?3 AND upper(xuid) = upper(?4)",
                            params![input.gamertag, now, sid, joiner_xuid],
                        )
                        .map_err(|e| DomainError::Database(e.to_string()))?;
                    }
                    JoinSlotDecision::UsePublicSlot | JoinSlotDecision::UsePrivateSlot => {
                        let slot_type = if decision == JoinSlotDecision::UsePrivateSlot {
                            "private"
                        } else {
                            "public"
                        };
                        let initial_state = if is_host { "connected" } else { "joining" };
                        tx.execute(
                            "INSERT INTO xbox_live_xsession_participants (
                                session_id, xuid, gamertag, installation_id, slot_type, is_host,
                                join_state, confirmed_packets_rx, confirmed_packets_tx,
                                last_packet_at, joined_at, updated_at
                             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, 0, '', ?8, ?8)
                             ON CONFLICT(session_id, xuid) DO UPDATE SET
                                gamertag = excluded.gamertag,
                                installation_id = excluded.installation_id,
                                slot_type = excluded.slot_type,
                                join_state = excluded.join_state,
                                confirmed_packets_rx = 0,
                                confirmed_packets_tx = 0,
                                last_packet_at = '',
                                updated_at = excluded.updated_at",
                            params![
                                sid,
                                joiner_xuid,
                                input.gamertag,
                                input.installation_id,
                                slot_type,
                                i64::from(is_host),
                                initial_state,
                                now,
                            ],
                        )
                        .map_err(|e| DomainError::Database(format!("insert joiner: {e}")))?;
                    }
                }

                let saved = Self::recompute_and_persist_slots_tx(&tx, &sid, &now)?;
                tx.commit()
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                Ok(Ok(saved))
            })
            .map_err(MultiplayerRuleError::from)?
    }

    pub fn leave_xsession(
        &self,
        session_id_or_xnkid: &str,
        xuid_raw: &str,
    ) -> Result<XSessionRecord, DomainError> {
        let xuid = validate_xbox_xuid(xuid_raw)?;
        let now = now_utc_rfc3339();
        self.db.with_connection_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let Some(sid) = Self::resolve_session_id_tx(&tx, session_id_or_xnkid)? else {
                return Err(DomainError::NotFound(format!(
                    "XSession '{session_id_or_xnkid}' não encontrada"
                )));
            };
            tx.execute(
                "UPDATE xbox_live_xsession_participants
                 SET join_state = 'left', updated_at = ?1
                 WHERE session_id = ?2 AND upper(xuid) = upper(?3)",
                params![now, sid, xuid],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;

            let saved = Self::recompute_and_persist_slots_tx(&tx, &sid, &now)?;
            tx.commit()
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(saved)
        })
    }

    /// Confirms real transport packet exchange for a participant.
    /// Never promotes to `'connected'` unless `(packets_rx > 0 && packets_tx > 0)` or `host_confirmed == true`.
    pub fn confirm_transport(
        &self,
        session_id_or_xnkid: &str,
        xuid_raw: &str,
        packets_rx: i64,
        packets_tx: i64,
        host_confirmed: bool,
    ) -> Result<(XSessionRecord, XSessionParticipantRecord), DomainError> {
        let xuid = validate_xbox_xuid(xuid_raw)?;
        let now = now_utc_rfc3339();
        let expires_at = future_utc_rfc3339(XSESSION_STALE_TIMEOUT_SECS);
        self.db.with_connection_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let Some(sid) = Self::resolve_session_id_tx(&tx, session_id_or_xnkid)? else {
                return Err(DomainError::NotFound(format!(
                    "XSession '{session_id_or_xnkid}' não encontrada"
                )));
            };
            let existing: Option<(String, i64, i64)> = tx
                .query_row(
                    "SELECT join_state, confirmed_packets_rx, confirmed_packets_tx
                     FROM xbox_live_xsession_participants
                     WHERE session_id = ?1 AND upper(xuid) = upper(?2)",
                    params![sid, xuid],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let Some((cur_state_str, prev_rx, prev_tx)) = existing else {
                return Err(DomainError::NotFound(format!(
                    "Participante '{xuid}' não encontrado na XSession '{sid}'"
                )));
            };

            let cur_state = XSessionParticipantState::parse(&cur_state_str)
                .unwrap_or(XSessionParticipantState::Joining);
            let new_rx = prev_rx.max(packets_rx.max(0));
            let new_tx = prev_tx.max(packets_tx.max(0));
            let next_state =
                evaluate_transport_promotion(cur_state, new_rx, new_tx, host_confirmed);
            let last_packet_at = if new_rx > 0 || new_tx > 0 {
                now.as_str()
            } else {
                ""
            };

            tx.execute(
                "UPDATE xbox_live_xsession_participants
                 SET join_state = ?1,
                     confirmed_packets_rx = ?2,
                     confirmed_packets_tx = ?3,
                     last_packet_at = CASE WHEN ?4 != '' THEN ?4 ELSE last_packet_at END,
                     updated_at = ?5
                 WHERE session_id = ?6 AND upper(xuid) = upper(?7)",
                params![
                    next_state.as_str(),
                    new_rx,
                    new_tx,
                    last_packet_at,
                    now,
                    sid,
                    xuid,
                ],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;

            // Real traffic proves session liveness; refresh heartbeat/expiry when active.
            if new_rx > 0 || new_tx > 0 {
                let _ = tx.execute(
                    "UPDATE xbox_live_xsessions
                     SET last_heartbeat_at = ?1, expires_at = ?2, updated_at = ?1
                     WHERE id = ?3 AND lifecycle_state NOT IN ('closing', 'closed')",
                    params![now, expires_at, sid],
                );
            }

            let session = Self::recompute_and_persist_slots_tx(&tx, &sid, &now)?;
            let participant = session
                .participants
                .iter()
                .find(|p| p.xuid.eq_ignore_ascii_case(&xuid))
                .cloned()
                .ok_or_else(|| DomainError::NotFound(format!("Participante '{xuid}'")))?;

            tx.commit()
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok((session, participant))
        })
    }

    pub fn search_xsessions(
        &self,
        query: &SearchXSessionsQuery,
    ) -> Result<Vec<XSessionRecord>, DomainError> {
        let wanted_xnkids: HashSet<String> = query
            .xnkids
            .iter()
            .map(|s| s.trim().to_ascii_uppercase())
            .filter(|s| !s.is_empty())
            .collect();
        let wanted_title = query
            .title_id_hex
            .as_deref()
            .map(|s| s.trim().to_ascii_uppercase())
            .filter(|s| !s.is_empty());
        let wanted_version = query
            .game_version
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let wanted_privacy = query
            .privacy
            .as_deref()
            .and_then(|raw| XSessionPrivacyMode::parse(raw).ok());
        let caller_up = query
            .caller_xuid
            .as_deref()
            .map(|s| s.trim().to_ascii_uppercase())
            .filter(|s| !s.is_empty());

        self.db.with_connection(|conn| {
            let _ = Self::prune_expired_tx(conn);

            let invited_session_ids: HashSet<String> = if let Some(ref cx) = caller_up {
                let mut st = conn
                    .prepare(
                        "SELECT DISTINCT session_id FROM xbox_live_game_invites
                         WHERE upper(recipient_xuid) = ?1 AND status IN ('pending', 'accepted')",
                    )
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                let ids: HashSet<String> = st
                    .query_map(params![cx], |r| r.get::<_, String>(0))
                    .map_err(|e| DomainError::Database(e.to_string()))?
                    .filter_map(Result::ok)
                    .collect();
                ids
            } else {
                HashSet::new()
            };

            let sql = format!(
                "SELECT {} FROM xbox_live_xsessions
                 WHERE lifecycle_state NOT IN ('closing', 'closed')
                 ORDER BY updated_at DESC",
                Self::SESSION_SELECT_COLS
            );
            let mut stmt = conn
                .prepare(&sql)
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let rows = stmt
                .query_map([], Self::map_session_row_without_participants)
                .map_err(|e| DomainError::Database(e.to_string()))?;

            let mut out = Vec::new();
            for row in rows {
                let mut sess = row.map_err(|e| DomainError::Database(e.to_string()))?;
                sess.participants = Self::load_participants_tx(conn, &sess.id)?;
                sess.joinable = sess.compute_joinable();

                if !wanted_xnkids.is_empty()
                    && !wanted_xnkids.contains(&sess.xnkid_hex.to_ascii_uppercase())
                {
                    continue;
                }
                if let Some(ref tf) = wanted_title {
                    if !sess
                        .title_id_hex
                        .as_deref()
                        .is_some_and(|st| st.eq_ignore_ascii_case(tf))
                    {
                        continue;
                    }
                }
                if let Some(vf) = wanted_version {
                    if !sess.game_version.is_empty() && !sess.game_version.eq_ignore_ascii_case(vf)
                    {
                        continue;
                    }
                }
                if let Some(pf) = wanted_privacy {
                    if sess.privacy_mode != pf.as_str() {
                        continue;
                    }
                }
                if query.open_only && !sess.joinable {
                    continue;
                }

                // Private sessions are hidden from generic public search unless queried by explicit XNKIDs
                // or the caller is the host, an active participant, or holds an invite.
                if sess.privacy_mode == "private" && wanted_xnkids.is_empty() {
                    let allowed = caller_up.as_deref().is_some_and(|cx| {
                        sess.host_xuid.eq_ignore_ascii_case(cx)
                            || invited_session_ids.contains(&sess.id)
                            || sess.participants.iter().any(|p| {
                                p.xuid.eq_ignore_ascii_case(cx)
                                    && XSessionParticipantState::parse(&p.join_state)
                                        .is_ok_and(XSessionParticipantState::occupies_slot)
                            })
                    });
                    if !allowed {
                        continue;
                    }
                }

                if query.friends_only {
                    let matches_friend = query
                        .friend_xuids
                        .contains(&sess.host_xuid.to_ascii_uppercase())
                        || sess.participants.iter().any(|p| {
                            query.friend_xuids.contains(&p.xuid.to_ascii_uppercase())
                                && XSessionParticipantState::parse(&p.join_state)
                                    .is_ok_and(XSessionParticipantState::occupies_slot)
                        });
                    if !matches_friend {
                        continue;
                    }
                }

                out.push(sess);
            }
            Ok(out)
        })
    }

    /// Maps uppercase `XUID -> active non-closed XSessionRecord` for enriching
    /// `GET /api/v1/console/friends` and `GET /api/v1/console/party`.
    pub fn find_active_sessions_for_xuids(
        &self,
        xuids: &[String],
    ) -> Result<HashMap<String, XSessionRecord>, DomainError> {
        let wanted: HashSet<String> = xuids
            .iter()
            .map(|x| x.trim().to_ascii_uppercase())
            .filter(|x| !x.is_empty())
            .collect();
        if wanted.is_empty() {
            return Ok(HashMap::new());
        }
        let all_active = self.search_xsessions(&SearchXSessionsQuery::default())?;
        // Also fetch active private sessions directly so friends/party members in private lobbies
        // can still expose honest lobby presence (with privacy_mode="private") to their friends/party.
        let mut sessions = self.db.with_connection(|conn| {
            let sql = format!(
                "SELECT {} FROM xbox_live_xsessions
                 WHERE lifecycle_state NOT IN ('closing', 'closed')
                 ORDER BY updated_at DESC",
                Self::SESSION_SELECT_COLS
            );
            let mut stmt = conn
                .prepare(&sql)
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let rows = stmt
                .query_map([], Self::map_session_row_without_participants)
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                let mut sess = row.map_err(|e| DomainError::Database(e.to_string()))?;
                sess.participants = Self::load_participants_tx(conn, &sess.id)?;
                sess.joinable = sess.compute_joinable();
                out.push(sess);
            }
            Ok(out)
        })?;
        if sessions.is_empty() {
            sessions = all_active;
        }

        let mut by_xuid: HashMap<String, XSessionRecord> = HashMap::new();
        for sess in sessions {
            let host_up = sess.host_xuid.to_ascii_uppercase();
            if wanted.contains(&host_up) {
                by_xuid.entry(host_up).or_insert_with(|| sess.clone());
            }
            for p in &sess.participants {
                if XSessionParticipantState::parse(&p.join_state)
                    .is_ok_and(XSessionParticipantState::occupies_slot)
                {
                    let px = p.xuid.to_ascii_uppercase();
                    if wanted.contains(&px) {
                        by_xuid.entry(px).or_insert_with(|| sess.clone());
                    }
                }
            }
        }
        Ok(by_xuid)
    }

    pub fn count_active_xsessions(&self) -> Result<usize, DomainError> {
        self.db.with_connection(|conn| {
            let _ = Self::prune_expired_tx(conn);
            let cnt: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM xbox_live_xsessions
                     WHERE lifecycle_state NOT IN ('closing', 'closed')",
                    [],
                    |r| r.get(0),
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(cnt.max(0) as usize)
        })
    }

    // =========================================================================
    // Game Invites (`xbox_live_game_invites`)
    // =========================================================================

    fn map_invite_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<GameInviteRecord> {
        Ok(GameInviteRecord {
            id: r.get(0)?,
            session_id: r.get(1)?,
            title_id_hex: r.get(2)?,
            game_title: r.get(3)?,
            game_version: r.get(4)?,
            sender_xuid: r.get(5)?,
            sender_gamertag: r.get(6)?,
            recipient_xuid: r.get(7)?,
            recipient_gamertag: r.get(8)?,
            xnkid_hex: r.get(9)?,
            xnkey_hex: r.get(10)?,
            host_lan_ip: r.get(11)?,
            host_system_link_port: r.get::<_, i64>(12)? as u16,
            relay_endpoint: r.get(13)?,
            message_text: r.get(14)?,
            status: r.get(15)?,
            created_at: r.get(16)?,
            expires_at: r.get(17)?,
            responded_at: r.get(18)?,
        })
    }

    pub fn create_game_invite(
        &self,
        input: CreateGameInviteInput,
    ) -> Result<GameInviteRecord, DomainError> {
        let sender_xuid = validate_xbox_xuid(&input.sender_xuid)?;
        let recipient_xuid = validate_xbox_xuid(&input.recipient_xuid)?;
        let title_id_hex = if input.title_id_hex.trim().is_empty() {
            String::new()
        } else {
            validate_xbox_title_id(&input.title_id_hex)?
        };
        let id = input
            .id
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        let now = now_utc_rfc3339();
        let ttl = input
            .ttl_secs
            .unwrap_or(GAME_INVITE_DEFAULT_TTL_SECS)
            .clamp(15, 3600);
        let expires_at = future_utc_rfc3339(ttl);
        let sl_port = input.host_system_link_port.max(1);

        self.db.with_connection(|conn| {
            conn.execute(
                "INSERT INTO xbox_live_game_invites (
                    id, session_id, title_id_hex, game_title, game_version,
                    sender_xuid, sender_gamertag, recipient_xuid, recipient_gamertag,
                    xnkid_hex, xnkey_hex, host_lan_ip, host_system_link_port,
                    relay_endpoint, message_text, status, created_at, expires_at, responded_at
                 ) VALUES (
                    ?1, ?2, ?3, ?4, ?5,
                    ?6, ?7, ?8, ?9,
                    ?10, ?11, ?12, ?13,
                    ?14, ?15, 'pending', ?16, ?17, NULL
                 )
                 ON CONFLICT(id) DO UPDATE SET
                    status = excluded.status,
                    relay_endpoint = excluded.relay_endpoint,
                    host_lan_ip = excluded.host_lan_ip,
                    expires_at = excluded.expires_at",
                params![
                    id,
                    input.session_id,
                    title_id_hex,
                    input.game_title,
                    input.game_version.trim(),
                    sender_xuid,
                    input.sender_gamertag,
                    recipient_xuid,
                    input.recipient_gamertag,
                    input.xnkid_hex.to_ascii_uppercase(),
                    input.xnkey_hex.to_ascii_uppercase(),
                    input.host_lan_ip,
                    i64::from(sl_port),
                    input.relay_endpoint,
                    input.message_text,
                    now,
                    expires_at,
                ],
            )
            .map_err(|e| DomainError::Database(format!("create game invite: {e}")))?;

            Ok(GameInviteRecord {
                id,
                session_id: input.session_id,
                title_id_hex,
                game_title: input.game_title,
                game_version: input.game_version.trim().to_string(),
                sender_xuid,
                sender_gamertag: input.sender_gamertag,
                recipient_xuid,
                recipient_gamertag: input.recipient_gamertag,
                xnkid_hex: input.xnkid_hex.to_ascii_uppercase(),
                xnkey_hex: input.xnkey_hex.to_ascii_uppercase(),
                host_lan_ip: input.host_lan_ip,
                host_system_link_port: sl_port,
                relay_endpoint: input.relay_endpoint,
                message_text: input.message_text,
                status: "pending".to_string(),
                created_at: now,
                expires_at,
                responded_at: None,
            })
        })
    }

    pub fn upsert_synced_game_invite(
        &self,
        invite: &GameInviteRecord,
        embedded_session: Option<&XSessionRecord>,
    ) -> Result<GameInviteRecord, DomainError> {
        if let Some(sess) = embedded_session {
            let _ = self.upsert_synced_xsession(sess);
        }
        let sender_xuid = validate_xbox_xuid(&invite.sender_xuid)?;
        let recipient_xuid = validate_xbox_xuid(&invite.recipient_xuid)?;
        let title_id_hex = if invite.title_id_hex.trim().is_empty() {
            String::new()
        } else {
            validate_xbox_title_id(&invite.title_id_hex)?
        };
        let now = now_utc_rfc3339();
        let created_at = if invite.created_at.ends_with('Z') && invite.created_at.len() >= 20 {
            invite.created_at.clone()
        } else {
            now.clone()
        };
        let expires_at = if invite.expires_at.ends_with('Z') && invite.expires_at.len() >= 20 {
            invite.expires_at.clone()
        } else {
            future_utc_rfc3339(GAME_INVITE_DEFAULT_TTL_SECS)
        };
        let status = match invite.status.as_str() {
            "pending"
            | "accepted"
            | "declined"
            | "cancelled"
            | "expired"
            | "failed_full"
            | "failed_incompatible"
            | "failed_host_offline" => invite.status.as_str(),
            _ => "pending",
        };
        let sl_port = invite.host_system_link_port.max(1);

        self.db.with_connection(|conn| {
            conn.execute(
                "INSERT INTO xbox_live_game_invites (
                    id, session_id, title_id_hex, game_title, game_version,
                    sender_xuid, sender_gamertag, recipient_xuid, recipient_gamertag,
                    xnkid_hex, xnkey_hex, host_lan_ip, host_system_link_port,
                    relay_endpoint, message_text, status, created_at, expires_at, responded_at
                 ) VALUES (
                    ?1, ?2, ?3, ?4, ?5,
                    ?6, ?7, ?8, ?9,
                    ?10, ?11, ?12, ?13,
                    ?14, ?15, ?16, ?17, ?18, ?19
                 )
                 ON CONFLICT(id) DO UPDATE SET
                    host_lan_ip = CASE WHEN excluded.host_lan_ip != '' THEN excluded.host_lan_ip ELSE xbox_live_game_invites.host_lan_ip END,
                    relay_endpoint = CASE WHEN excluded.relay_endpoint != '' THEN excluded.relay_endpoint ELSE xbox_live_game_invites.relay_endpoint END,
                    status = excluded.status,
                    responded_at = COALESCE(excluded.responded_at, xbox_live_game_invites.responded_at)",
                params![
                    invite.id,
                    invite.session_id,
                    title_id_hex,
                    invite.game_title,
                    invite.game_version,
                    sender_xuid,
                    invite.sender_gamertag,
                    recipient_xuid,
                    invite.recipient_gamertag,
                    invite.xnkid_hex.to_ascii_uppercase(),
                    invite.xnkey_hex.to_ascii_uppercase(),
                    invite.host_lan_ip,
                    i64::from(sl_port),
                    invite.relay_endpoint,
                    invite.message_text,
                    status,
                    created_at,
                    expires_at,
                    invite.responded_at,
                ],
            )
            .map_err(|e| DomainError::Database(format!("upsert synced game invite: {e}")))?;

            conn.query_row(
                "SELECT id, session_id, title_id_hex, game_title, game_version,
                        sender_xuid, sender_gamertag, recipient_xuid, recipient_gamertag,
                        xnkid_hex, xnkey_hex, host_lan_ip, host_system_link_port,
                        relay_endpoint, message_text, status, created_at, expires_at, responded_at
                 FROM xbox_live_game_invites WHERE id = ?1",
                params![invite.id],
                Self::map_invite_row,
            )
            .map_err(|e| DomainError::Database(e.to_string()))
        })
    }

    pub fn list_game_invites_for_xuid(
        &self,
        xuid_raw: &str,
    ) -> Result<(Vec<GameInviteRecord>, Vec<GameInviteRecord>), DomainError> {
        let xuid = validate_xbox_xuid(xuid_raw)?;
        self.db.with_connection(|conn| {
            let _ = Self::prune_expired_tx(conn);
            let mut stmt_in = conn
                .prepare(
                    "SELECT id, session_id, title_id_hex, game_title, game_version,
                            sender_xuid, sender_gamertag, recipient_xuid, recipient_gamertag,
                            xnkid_hex, xnkey_hex, host_lan_ip, host_system_link_port,
                            relay_endpoint, message_text, status, created_at, expires_at, responded_at
                     FROM xbox_live_game_invites
                     WHERE upper(recipient_xuid) = upper(?1)
                     ORDER BY created_at DESC LIMIT 50",
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let incoming: Vec<GameInviteRecord> = stmt_in
                .query_map(params![xuid], Self::map_invite_row)
                .map_err(|e| DomainError::Database(e.to_string()))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| DomainError::Database(e.to_string()))?;

            let mut stmt_out = conn
                .prepare(
                    "SELECT id, session_id, title_id_hex, game_title, game_version,
                            sender_xuid, sender_gamertag, recipient_xuid, recipient_gamertag,
                            xnkid_hex, xnkey_hex, host_lan_ip, host_system_link_port,
                            relay_endpoint, message_text, status, created_at, expires_at, responded_at
                     FROM xbox_live_game_invites
                     WHERE upper(sender_xuid) = upper(?1)
                     ORDER BY created_at DESC LIMIT 50",
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let outgoing: Vec<GameInviteRecord> = stmt_out
                .query_map(params![xuid], Self::map_invite_row)
                .map_err(|e| DomainError::Database(e.to_string()))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| DomainError::Database(e.to_string()))?;

            Ok((incoming, outgoing))
        })
    }

    pub fn respond_game_invite(
        &self,
        invite_id: &str,
        responder_xuid_raw: &str,
        responder_gamertag: &str,
        responder_installation_id: &str,
        action: &str,
        client_game_version: Option<&str>,
    ) -> Result<RespondGameInviteOutcome, MultiplayerRuleError> {
        let responder_xuid =
            validate_xbox_xuid(responder_xuid_raw).map_err(MultiplayerRuleError::from)?;
        let now = now_utc_rfc3339();
        let clean_action = action.trim().to_ascii_lowercase();
        if !matches!(clean_action.as_str(), "accept" | "decline" | "cancel") {
            return Err(MultiplayerRuleError::Validation(format!(
                "Ação de convite inválida: '{action}' (use accept|decline|cancel)"
            )));
        }

        self.db
            .with_connection_mut(|conn| {
                let tx = conn
                    .transaction_with_behavior(TransactionBehavior::Immediate)
                    .map_err(|e| DomainError::Database(e.to_string()))?;

                Self::prune_expired_tx(&tx)?;

                let Some(mut invite) = tx
                    .query_row(
                        "SELECT id, session_id, title_id_hex, game_title, game_version,
                                sender_xuid, sender_gamertag, recipient_xuid, recipient_gamertag,
                                xnkid_hex, xnkey_hex, host_lan_ip, host_system_link_port,
                                relay_endpoint, message_text, status, created_at, expires_at, responded_at
                         FROM xbox_live_game_invites WHERE id = ?1",
                        params![invite_id],
                        Self::map_invite_row,
                    )
                    .optional()
                    .map_err(|e| DomainError::Database(e.to_string()))?
                else {
                    return Ok(Err(MultiplayerRuleError::NotFound(format!(
                        "Convite de jogo '{invite_id}' não encontrado"
                    ))));
                };

                // Enforce invite actor ownership BEFORE status checks (prevents IDOR & status oracle).
                match clean_action.as_str() {
                    "accept" | "decline" => {
                        if !responder_xuid.eq_ignore_ascii_case(&invite.recipient_xuid) {
                            return Ok(Err(MultiplayerRuleError::PrivacyDenied {
                                code: "FORBIDDEN",
                                message: "Apenas o destinatário pode responder a este convite"
                                    .to_string(),
                            }));
                        }
                    }
                    "cancel" => {
                        if !responder_xuid.eq_ignore_ascii_case(&invite.sender_xuid) {
                            return Ok(Err(MultiplayerRuleError::PrivacyDenied {
                                code: "FORBIDDEN",
                                message: "Apenas o remetente pode cancelar este convite"
                                    .to_string(),
                            }));
                        }
                    }
                    _ => unreachable!(),
                }

                if clean_action == "accept"
                    && (invite.status == "expired"
                        || (invite.status == "pending" && invite.expires_at < now))
                {
                    if invite.status != "expired" {
                        tx.execute(
                            "UPDATE xbox_live_game_invites
                             SET status = 'expired', responded_at = COALESCE(responded_at, ?1)
                             WHERE id = ?2",
                            params![now, invite.id],
                        )
                        .map_err(|e| DomainError::Database(e.to_string()))?;
                        invite.status = "expired".to_string();
                        invite.responded_at = Some(now);
                        tx.commit()
                            .map_err(|e| DomainError::Database(e.to_string()))?;
                    }
                    return Ok(Ok(RespondGameInviteOutcome::Expired { invite }));
                }

                if invite.status != "pending" {
                    return Ok(Ok(RespondGameInviteOutcome::NotPending { invite }));
                }

                if clean_action == "decline" {
                    tx.execute(
                        "UPDATE xbox_live_game_invites SET status = 'declined', responded_at = ?1 WHERE id = ?2",
                        params![now, invite.id],
                    )
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                    invite.status = "declined".to_string();
                    invite.responded_at = Some(now);
                    tx.commit()
                        .map_err(|e| DomainError::Database(e.to_string()))?;
                    return Ok(Ok(RespondGameInviteOutcome::Declined { invite }));
                }

                if clean_action == "cancel" {
                    tx.execute(
                        "UPDATE xbox_live_game_invites SET status = 'cancelled', responded_at = ?1 WHERE id = ?2",
                        params![now, invite.id],
                    )
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                    invite.status = "cancelled".to_string();
                    invite.responded_at = Some(now);
                    tx.commit()
                        .map_err(|e| DomainError::Database(e.to_string()))?;
                    return Ok(Ok(RespondGameInviteOutcome::Cancelled { invite }));
                }

                let session_opt = Self::resolve_session_id_tx(&tx, &invite.session_id)?
                    .or_else(|| {
                        if !invite.xnkid_hex.is_empty() {
                            Self::resolve_session_id_tx(&tx, &invite.xnkid_hex)
                                .ok()
                                .flatten()
                        } else {
                            None
                        }
                    })
                    .and_then(|sid| Self::load_session_by_id_tx(&tx, &sid).ok().flatten());

                let Some(session) = session_opt else {
                    tx.execute(
                        "UPDATE xbox_live_game_invites SET status = 'failed_host_offline', responded_at = ?1 WHERE id = ?2",
                        params![now, invite.id],
                    )
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                    invite.status = "failed_host_offline".to_string();
                    invite.responded_at = Some(now);
                    tx.commit()
                        .map_err(|e| DomainError::Database(e.to_string()))?;
                    return Ok(Ok(RespondGameInviteOutcome::HostDisconnected { invite }));
                };

                let lc = XSessionLifecycleState::parse(&session.lifecycle_state)
                    .unwrap_or(XSessionLifecycleState::Closed);
                if lc.is_terminal() {
                    tx.execute(
                        "UPDATE xbox_live_game_invites SET status = 'failed_host_offline', responded_at = ?1 WHERE id = ?2",
                        params![now, invite.id],
                    )
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                    invite.status = "failed_host_offline".to_string();
                    invite.responded_at = Some(now);
                    tx.commit()
                        .map_err(|e| DomainError::Database(e.to_string()))?;
                    return Ok(Ok(RespondGameInviteOutcome::HostDisconnected { invite }));
                }

                let host_ver = if !session.game_version.trim().is_empty() {
                    session.game_version.trim()
                } else {
                    invite.game_version.trim()
                };
                let client_ver = client_game_version.unwrap_or("").trim();
                if !versions_compatible(host_ver, client_ver) {
                    tx.execute(
                        "UPDATE xbox_live_game_invites SET status = 'failed_incompatible', responded_at = ?1 WHERE id = ?2",
                        params![now, invite.id],
                    )
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                    invite.status = "failed_incompatible".to_string();
                    invite.responded_at = Some(now);
                    let hv = host_ver.to_string();
                    let cv = client_ver.to_string();
                    tx.commit()
                        .map_err(|e| DomainError::Database(e.to_string()))?;
                    return Ok(Ok(RespondGameInviteOutcome::VersionMismatch {
                        invite,
                        host_version: hv,
                        client_version: cv,
                    }));
                }

                let already_active = session.participants.iter().any(|p| {
                    p.xuid.eq_ignore_ascii_case(&responder_xuid)
                        && XSessionParticipantState::parse(&p.join_state)
                            .is_ok_and(XSessionParticipantState::occupies_slot)
                });

                if !already_active
                    && session.open_public_slots == 0
                    && session.open_private_slots == 0
                {
                    tx.execute(
                        "UPDATE xbox_live_game_invites SET status = 'failed_full', responded_at = ?1 WHERE id = ?2",
                        params![now, invite.id],
                    )
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                    invite.status = "failed_full".to_string();
                    invite.responded_at = Some(now);
                    tx.commit()
                        .map_err(|e| DomainError::Database(e.to_string()))?;
                    return Ok(Ok(RespondGameInviteOutcome::SessionFull { invite }));
                }

                // Accept invite and insert participant strictly as 'joining' (NEVER 'connected'!).
                tx.execute(
                    "UPDATE xbox_live_game_invites SET status = 'accepted', responded_at = ?1 WHERE id = ?2",
                    params![now, invite.id],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
                invite.status = "accepted".to_string();
                invite.responded_at = Some(now.clone());

                if !already_active {
                    let slot_type = if session.open_public_slots > 0 {
                        "public"
                    } else {
                        "private"
                    };
                    let is_host = session.host_xuid.eq_ignore_ascii_case(&responder_xuid);
                    let initial_state = if is_host { "connected" } else { "joining" };
                    tx.execute(
                        "INSERT INTO xbox_live_xsession_participants (
                            session_id, xuid, gamertag, installation_id, slot_type, is_host,
                            join_state, confirmed_packets_rx, confirmed_packets_tx,
                            last_packet_at, joined_at, updated_at
                         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, 0, '', ?8, ?8)
                         ON CONFLICT(session_id, xuid) DO UPDATE SET
                            gamertag = excluded.gamertag,
                            installation_id = excluded.installation_id,
                            slot_type = excluded.slot_type,
                            join_state = excluded.join_state,
                            confirmed_packets_rx = 0,
                            confirmed_packets_tx = 0,
                            last_packet_at = '',
                            updated_at = excluded.updated_at",
                        params![
                            session.id,
                            responder_xuid,
                            responder_gamertag,
                            responder_installation_id,
                            slot_type,
                            i64::from(is_host),
                            initial_state,
                            now,
                        ],
                    )
                    .map_err(|e| {
                        DomainError::Database(format!("insert accepted invite participant: {e}"))
                    })?;
                }

                let updated_session = Self::recompute_and_persist_slots_tx(&tx, &session.id, &now)?;
                let invite_info = GameInviteConnectivityInfo {
                    invite_id: invite.id.clone(),
                    session_id: updated_session.id.clone(),
                    title_id_hex: updated_session
                        .title_id_hex
                        .clone()
                        .unwrap_or_else(|| invite.title_id_hex.clone()),
                    game_title: updated_session.game_title.clone(),
                    game_version: updated_session.game_version.clone(),
                    host_xuid: updated_session.host_xuid.clone(),
                    host_gamertag: updated_session.host_gamertag.clone(),
                    xnkid_hex: updated_session.xnkid_hex.clone(),
                    xnkey_hex: updated_session.xnkey_hex.clone(),
                    host_lan_ip: updated_session.host_lan_ip.clone(),
                    host_public_ip: updated_session.host_public_ip.clone(),
                    host_system_link_port: updated_session.system_link_port,
                    system_link_port: updated_session.system_link_port,
                    qos_port: updated_session.qos_port,
                    relay_endpoint: updated_session.relay_endpoint.clone(),
                    open_public_slots: updated_session.open_public_slots,
                    max_public_slots: updated_session.max_public_slots,
                    lifecycle_state: updated_session.lifecycle_state.clone(),
                };

                tx.commit()
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                Ok(Ok(RespondGameInviteOutcome::Accepted {
                    invite,
                    invite_info: Box::new(invite_info),
                    session: Box::new(updated_session),
                }))
            })
            .map_err(MultiplayerRuleError::from)?
    }
}

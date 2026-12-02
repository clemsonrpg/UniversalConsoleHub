use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::error::DomainError;

/// Canonical XSession lifecycle states for Universal Live Multiplayer (ETAPA 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum XSessionLifecycleState {
    Creating,
    Waiting,
    Joinable,
    InGame,
    Full,
    Closing,
    Closed,
}

impl XSessionLifecycleState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Creating => "creating",
            Self::Waiting => "waiting",
            Self::Joinable => "joinable",
            Self::InGame => "in_game",
            Self::Full => "full",
            Self::Closing => "closing",
            Self::Closed => "closed",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, DomainError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "creating" => Ok(Self::Creating),
            "waiting" => Ok(Self::Waiting),
            "joinable" | "open" => Ok(Self::Joinable),
            "in_game" | "playing" | "started" => Ok(Self::InGame),
            "full" => Ok(Self::Full),
            "closing" => Ok(Self::Closing),
            "closed" | "deleted" => Ok(Self::Closed),
            other => Err(DomainError::Validation(format!(
                "invalid XSession lifecycle_state: '{other}'"
            ))),
        }
    }

    /// Maps the rich ETAPA 3 lifecycle state onto legacy 3-state `status` (`open`|`in_game`|`closed`)
    /// so existing Phase 7 callers remain 100% compatible.
    pub fn to_legacy_status(self) -> &'static str {
        match self {
            Self::Creating | Self::Waiting | Self::Joinable | Self::Full => "open",
            Self::InGame => "in_game",
            Self::Closing | Self::Closed => "closed",
        }
    }

    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Closing | Self::Closed)
    }

    pub fn can_transition_to(self, target: Self) -> bool {
        if self == target {
            return true;
        }
        match self {
            Self::Creating => matches!(
                target,
                Self::Waiting | Self::Joinable | Self::Full | Self::Closing | Self::Closed
            ),
            Self::Waiting => matches!(
                target,
                Self::Joinable | Self::InGame | Self::Full | Self::Closing | Self::Closed
            ),
            Self::Joinable => matches!(
                target,
                Self::Waiting | Self::InGame | Self::Full | Self::Closing | Self::Closed
            ),
            Self::InGame => matches!(
                target,
                Self::Waiting | Self::Joinable | Self::Full | Self::Closing | Self::Closed
            ),
            Self::Full => matches!(
                target,
                Self::Waiting | Self::Joinable | Self::InGame | Self::Closing | Self::Closed
            ),
            Self::Closing => matches!(target, Self::Closed),
            Self::Closed => false,
        }
    }
}

/// Session privacy / access-control mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum XSessionPrivacyMode {
    Public,
    FriendsOnly,
    InviteOnly,
    Private,
}

impl XSessionPrivacyMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Public => "public",
            Self::FriendsOnly => "friends_only",
            Self::InviteOnly => "invite_only",
            Self::Private => "private",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, DomainError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "public" | "open" => Ok(Self::Public),
            "friends_only" | "friends" => Ok(Self::FriendsOnly),
            "invite_only" | "invite" => Ok(Self::InviteOnly),
            "private" | "closed" => Ok(Self::Private),
            other => Err(DomainError::Validation(format!(
                "invalid XSession privacy_mode: '{other}'"
            ))),
        }
    }
}

/// Real per-participant transport & connection state.
/// Honesty rule: remote joiners start in `Joining` and are NEVER promoted to `Connected`
/// without real bidirectional transport packet confirmation or explicit host confirmation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum XSessionParticipantState {
    Invited,
    Joining,
    TransportVerified,
    Connected,
    Left,
    Disconnected,
}

impl XSessionParticipantState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Invited => "invited",
            Self::Joining => "joining",
            Self::TransportVerified => "transport_verified",
            Self::Connected => "connected",
            Self::Left => "left",
            Self::Disconnected => "disconnected",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, DomainError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "invited" => Ok(Self::Invited),
            "joining" => Ok(Self::Joining),
            "transport_verified" => Ok(Self::TransportVerified),
            "connected" => Ok(Self::Connected),
            "left" => Ok(Self::Left),
            "disconnected" => Ok(Self::Disconnected),
            other => Err(DomainError::Validation(format!(
                "invalid participant join_state: '{other}'"
            ))),
        }
    }

    /// Only participants actively reserving or occupying a slot count against capacity.
    /// `Invited`, `Left`, and `Disconnected` do NOT consume active player slots.
    pub fn occupies_slot(self) -> bool {
        matches!(self, Self::Joining | Self::TransportVerified | Self::Connected)
    }
}

/// Game Invite lifecycle status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GameInviteStatus {
    Pending,
    Accepted,
    Declined,
    Cancelled,
    Expired,
    FailedFull,
    FailedIncompatible,
    FailedHostOffline,
}

impl GameInviteStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Accepted => "accepted",
            Self::Declined => "declined",
            Self::Cancelled => "cancelled",
            Self::Expired => "expired",
            Self::FailedFull => "failed_full",
            Self::FailedIncompatible => "failed_incompatible",
            Self::FailedHostOffline => "failed_host_offline",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, DomainError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "pending" => Ok(Self::Pending),
            "accepted" => Ok(Self::Accepted),
            "declined" => Ok(Self::Declined),
            "cancelled" => Ok(Self::Cancelled),
            "expired" => Ok(Self::Expired),
            "failed_full" => Ok(Self::FailedFull),
            "failed_incompatible" => Ok(Self::FailedIncompatible),
            "failed_host_offline" => Ok(Self::FailedHostOffline),
            other => Err(DomainError::Validation(format!(
                "invalid game invite status: '{other}'"
            ))),
        }
    }
}

/// Structured multiplayer rule error with canonical HTTP status and machine-readable code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MultiplayerRuleError {
    SessionClosed {
        code: &'static str,
        message: String,
    },
    SessionFull {
        message: String,
    },
    VersionMismatch {
        host_version: String,
        client_version: String,
        message: String,
    },
    PrivacyDenied {
        code: &'static str,
        message: String,
    },
    NotFound(String),
    Validation(String),
    Database(String),
}

impl MultiplayerRuleError {
    pub fn http_status(&self) -> (u16, &'static str) {
        match self {
            Self::SessionClosed { .. } => (410, "Gone"),
            Self::SessionFull { .. } | Self::VersionMismatch { .. } => (409, "Conflict"),
            Self::PrivacyDenied { .. } => (403, "Forbidden"),
            Self::NotFound(_) => (404, "Not Found"),
            Self::Validation(_) => (400, "Bad Request"),
            Self::Database(_) => (500, "Internal Server Error"),
        }
    }

    pub fn code(&self) -> &'static str {
        match self {
            Self::SessionClosed { code, .. } => code,
            Self::SessionFull { .. } => "SESSION_FULL",
            Self::VersionMismatch { .. } => "VERSION_MISMATCH",
            Self::PrivacyDenied { code, .. } => code,
            Self::NotFound(_) => "NOT_FOUND",
            Self::Validation(_) => "VALIDATION_ERROR",
            Self::Database(_) => "DATABASE_ERROR",
        }
    }

    pub fn message(&self) -> &str {
        match self {
            Self::SessionClosed { message, .. }
            | Self::SessionFull { message }
            | Self::VersionMismatch { message, .. }
            | Self::PrivacyDenied { message, .. }
            | Self::NotFound(message)
            | Self::Validation(message)
            | Self::Database(message) => message,
        }
    }
}

impl From<DomainError> for MultiplayerRuleError {
    fn from(value: DomainError) -> Self {
        match value {
            DomainError::NotFound(m) => Self::NotFound(m),
            DomainError::Validation(m) => Self::Validation(m),
            other => Self::Database(other.to_string()),
        }
    }
}

/// Result of join eligibility check, specifying which slot pool the player should occupy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinSlotDecision {
    AlreadyActive,
    UsePublicSlot,
    UsePrivateSlot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotAccounting {
    pub max_public_slots: i64,
    pub max_private_slots: i64,
    pub filled_public_slots: i64,
    pub filled_private_slots: i64,
    pub open_public_slots: i64,
    pub open_private_slots: i64,
    pub max_players: i64,
    pub recomputed_lifecycle: XSessionLifecycleState,
}

/// Pure function recomputing public/private slot counts and auto-updating `Full <-> Joinable`.
pub fn recompute_session_slots(
    max_public_slots: i64,
    max_private_slots: i64,
    current_lifecycle: XSessionLifecycleState,
    participants: &[XSessionParticipantRecord],
) -> SlotAccounting {
    let max_pub = max_public_slots.clamp(0, 16);
    let max_priv = max_private_slots.clamp(0, 16);
    let max_players = (max_pub + max_priv).clamp(2, 16);

    if current_lifecycle.is_terminal() {
        return SlotAccounting {
            max_public_slots: max_pub,
            max_private_slots: max_priv,
            filled_public_slots: 0,
            filled_private_slots: 0,
            open_public_slots: 0,
            open_private_slots: 0,
            max_players,
            recomputed_lifecycle: current_lifecycle,
        };
    }

    let mut filled_pub = 0i64;
    let mut filled_priv = 0i64;
    for p in participants {
        if let Ok(st) = XSessionParticipantState::parse(&p.join_state) {
            if st.occupies_slot() {
                if p.slot_type == "private" {
                    filled_priv += 1;
                } else {
                    filled_pub += 1;
                }
            }
        }
    }
    let filled_pub = filled_pub.min(max_pub);
    let filled_priv = filled_priv.min(max_priv);
    let open_pub = (max_pub - filled_pub).max(0);
    let open_priv = (max_priv - filled_priv).max(0);

    let recomputed_lifecycle = if open_pub == 0 && open_priv == 0 {
        if current_lifecycle == XSessionLifecycleState::InGame {
            XSessionLifecycleState::InGame
        } else {
            XSessionLifecycleState::Full
        }
    } else if current_lifecycle == XSessionLifecycleState::Full
        || current_lifecycle == XSessionLifecycleState::Creating
    {
        XSessionLifecycleState::Joinable
    } else {
        current_lifecycle
    };

    SlotAccounting {
        max_public_slots: max_pub,
        max_private_slots: max_priv,
        filled_public_slots: filled_pub,
        filled_private_slots: filled_priv,
        open_public_slots: open_pub,
        open_private_slots: open_priv,
        max_players,
        recomputed_lifecycle,
    }
}

/// Checks version compatibility: incompatible ONLY when BOTH versions are non-empty and differ.
pub fn versions_compatible(host_version: &str, client_version: &str) -> bool {
    let h = host_version.trim();
    let c = client_version.trim();
    if h.is_empty() || c.is_empty() {
        return true;
    }
    h.eq_ignore_ascii_case(c)
}

#[derive(Debug, Clone)]
pub struct JoinEligibilityInput<'a> {
    pub lifecycle_state: XSessionLifecycleState,
    pub privacy_mode: XSessionPrivacyMode,
    pub allow_join_in_progress: bool,
    pub allow_friends_join: bool,
    pub host_version: &'a str,
    pub client_version: &'a str,
    pub open_public_slots: i64,
    pub open_private_slots: i64,
    pub preferred_slot_type: &'a str,
    pub is_host: bool,
    pub is_friend: bool,
    pub has_invite: bool,
    pub already_active_participant: bool,
}

/// Pure join-rule evaluator enforcing session closure, version compatibility, privacy, JIP, and slot limits.
pub fn validate_join_eligibility(
    input: &JoinEligibilityInput<'_>,
) -> Result<JoinSlotDecision, MultiplayerRuleError> {
    if input.lifecycle_state.is_terminal() {
        return Err(MultiplayerRuleError::SessionClosed {
            code: "SESSION_CLOSED",
            message: "Sessão encerrada ou host desconectado".to_string(),
        });
    }

    if !versions_compatible(input.host_version, input.client_version) {
        return Err(MultiplayerRuleError::VersionMismatch {
            host_version: input.host_version.trim().to_string(),
            client_version: input.client_version.trim().to_string(),
            message: format!(
                "Versão incompatível: host '{}' vs cliente '{}'",
                input.host_version.trim(),
                input.client_version.trim()
            ),
        });
    }

    if input.already_active_participant {
        return Ok(JoinSlotDecision::AlreadyActive);
    }

    if input.lifecycle_state == XSessionLifecycleState::InGame
        && !input.allow_join_in_progress
        && !input.is_host
        && !input.has_invite
    {
        return Err(MultiplayerRuleError::PrivacyDenied {
            code: "JOIN_IN_PROGRESS_DISABLED",
            message: "Esta partida não permite entrada com o jogo em andamento".to_string(),
        });
    }

    if !input.is_host {
        match input.privacy_mode {
            XSessionPrivacyMode::Public => {}
            XSessionPrivacyMode::FriendsOnly => {
                if !input.has_invite && !(input.is_friend && input.allow_friends_join) {
                    return Err(MultiplayerRuleError::PrivacyDenied {
                        code: "PRIVACY_FRIENDS_ONLY",
                        message: "Sessão restrita a amigos ou convidados".to_string(),
                    });
                }
            }
            XSessionPrivacyMode::InviteOnly => {
                if !input.has_invite {
                    return Err(MultiplayerRuleError::PrivacyDenied {
                        code: "PRIVACY_INVITE_ONLY",
                        message: "Sessão somente por convite".to_string(),
                    });
                }
            }
            XSessionPrivacyMode::Private => {
                if !input.has_invite {
                    return Err(MultiplayerRuleError::PrivacyDenied {
                        code: "PRIVACY_PRIVATE",
                        message: "Sessão privada requer convite direto".to_string(),
                    });
                }
            }
        }
    }

    let prefer_private = input.preferred_slot_type.eq_ignore_ascii_case("private");
    if prefer_private && input.has_invite && input.open_private_slots > 0 {
        return Ok(JoinSlotDecision::UsePrivateSlot);
    }
    if input.open_public_slots > 0 {
        return Ok(JoinSlotDecision::UsePublicSlot);
    }
    if (input.has_invite || input.is_host) && input.open_private_slots > 0 {
        return Ok(JoinSlotDecision::UsePrivateSlot);
    }

    Err(MultiplayerRuleError::SessionFull {
        message: "Sessão lotada: não há vagas disponíveis".to_string(),
    })
}

/// Pure transport confirmation state-promotion evaluator.
/// Guarantees zero fake connected players:
/// - Never resurrects `Left` or `Disconnected` participants.
/// - Promotes to `Connected` ONLY when `(packets_rx > 0 && packets_tx > 0) || host_confirmed`.
/// - Promotes to `TransportVerified` when only one direction has confirmed packets.
/// - Remains `Joining` when zero packets have been exchanged and host has not confirmed.
pub fn evaluate_transport_promotion(
    current: XSessionParticipantState,
    packets_rx: i64,
    packets_tx: i64,
    host_confirmed: bool,
) -> XSessionParticipantState {
    if matches!(
        current,
        XSessionParticipantState::Left | XSessionParticipantState::Disconnected
    ) {
        return current;
    }
    if (packets_rx > 0 && packets_tx > 0) || host_confirmed {
        XSessionParticipantState::Connected
    } else if packets_rx > 0 || packets_tx > 0 {
        XSessionParticipantState::TransportVerified
    } else if current == XSessionParticipantState::Invited {
        XSessionParticipantState::Joining
    } else {
        current
    }
}

pub fn normalize_hex_fixed(
    raw: &str,
    expected_len: usize,
    label: &str,
) -> Result<String, DomainError> {
    let trimmed = raw.trim().trim_start_matches("0x").trim_start_matches("0X");
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if trimmed.len() != expected_len || !trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(DomainError::Validation(format!(
            "{label} inválido: esperado {expected_len} caracteres hexadecimais"
        )));
    }
    Ok(trimmed.to_ascii_uppercase())
}

pub fn generate_random_xnkid_hex() -> String {
    let bytes = *Uuid::new_v4().as_bytes();
    bytes[..8].iter().map(|b| format!("{b:02X}")).collect()
}

pub fn generate_random_xnkey_hex() -> String {
    let bytes = *Uuid::new_v4().as_bytes();
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

/// Real per-player participant record inside an XSession.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XSessionParticipantRecord {
    pub session_id: String,
    pub xuid: String,
    pub gamertag: String,
    pub installation_id: String,
    pub slot_type: String,
    pub is_host: bool,
    pub join_state: String,
    pub confirmed_packets_rx: i64,
    pub confirmed_packets_tx: i64,
    pub last_packet_at: String,
    pub joined_at: String,
    pub updated_at: String,
}

/// Connectivity block returned by `/xsession/details` and `/invites/respond`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XSessionConnectivityInfo {
    pub xnkid_hex: String,
    pub xnkey_hex: String,
    pub host_lan_ip: String,
    pub host_public_ip: String,
    pub system_link_port: u16,
    pub qos_port: u16,
    pub relay_endpoint: String,
}

/// Compact `activeSession` summary attached to each Friend in `GET /api/v1/console/friends`
/// and each Member in `GET /api/v1/console/party`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XSessionSummaryDto {
    pub session_id: String,
    pub xnkid_hex: String,
    pub xnkey_hex: String,
    pub title_id_hex: Option<String>,
    pub game_title: String,
    pub game_version: String,
    pub host_xuid: String,
    pub host_gamertag: String,
    pub host_lan_ip: String,
    pub system_link_port: u16,
    pub qos_port: u16,
    pub relay_endpoint: String,
    pub open_public_slots: i64,
    pub max_public_slots: i64,
    pub joinable: bool,
    pub lifecycle_state: String,
    pub privacy_mode: String,
}

/// Complete Universal Live XSession record persisted in `xbox_live_xsessions`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XSessionRecord {
    pub id: String,
    pub session_id: String,
    pub host_installation_id: String,
    pub host_xuid: String,
    pub host_gamertag: String,
    pub title_id_hex: Option<String>,
    pub game_title: String,
    pub game_version: String,
    pub session_mode: String,
    pub status: String,
    pub lifecycle_state: String,
    pub privacy_mode: String,
    pub flags: i64,
    pub max_public_slots: i64,
    pub max_private_slots: i64,
    pub open_public_slots: i64,
    pub open_private_slots: i64,
    pub filled_public_slots: i64,
    pub filled_private_slots: i64,
    pub max_players: i64,
    pub allow_join_in_progress: bool,
    pub allow_invites: bool,
    pub allow_friends_join: bool,
    pub join_code: String,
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
    pub last_heartbeat_at: String,
    pub expires_at: String,
    pub transport_packets_confirmed: i64,
    pub joinable: bool,
    pub participants: Vec<XSessionParticipantRecord>,
    pub created_at: String,
    pub updated_at: String,
}

impl XSessionRecord {
    pub fn compute_joinable(&self) -> bool {
        let state = XSessionLifecycleState::parse(&self.lifecycle_state)
            .unwrap_or(XSessionLifecycleState::Closed);
        if state.is_terminal() || state == XSessionLifecycleState::Full {
            return false;
        }
        if state == XSessionLifecycleState::InGame && !self.allow_join_in_progress {
            return false;
        }
        self.open_public_slots > 0 || self.open_private_slots > 0
    }

    pub fn connectivity_info(&self) -> XSessionConnectivityInfo {
        XSessionConnectivityInfo {
            xnkid_hex: self.xnkid_hex.clone(),
            xnkey_hex: self.xnkey_hex.clone(),
            host_lan_ip: self.host_lan_ip.clone(),
            host_public_ip: self.host_public_ip.clone(),
            system_link_port: self.system_link_port,
            qos_port: self.qos_port,
            relay_endpoint: self.relay_endpoint.clone(),
        }
    }

    pub fn to_summary_dto(&self) -> XSessionSummaryDto {
        XSessionSummaryDto {
            session_id: self.id.clone(),
            xnkid_hex: self.xnkid_hex.clone(),
            xnkey_hex: self.xnkey_hex.clone(),
            title_id_hex: self.title_id_hex.clone(),
            game_title: self.game_title.clone(),
            game_version: self.game_version.clone(),
            host_xuid: self.host_xuid.clone(),
            host_gamertag: self.host_gamertag.clone(),
            host_lan_ip: self.host_lan_ip.clone(),
            system_link_port: self.system_link_port,
            qos_port: self.qos_port,
            relay_endpoint: self.relay_endpoint.clone(),
            open_public_slots: self.open_public_slots,
            max_public_slots: self.max_public_slots,
            joinable: self.compute_joinable(),
            lifecycle_state: self.lifecycle_state.clone(),
            privacy_mode: self.privacy_mode.clone(),
        }
    }
}

/// Persisted Xbox 360 Game Invite (`xbox_live_game_invites`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameInviteRecord {
    pub id: String,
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
    pub status: String,
    pub created_at: String,
    pub expires_at: String,
    pub responded_at: Option<String>,
}

/// Full `XINVITE_INFO` connectivity payload returned on accepted Game Invite.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameInviteConnectivityInfo {
    pub invite_id: String,
    pub session_id: String,
    pub title_id_hex: String,
    pub game_title: String,
    pub game_version: String,
    pub host_xuid: String,
    pub host_gamertag: String,
    pub xnkid_hex: String,
    pub xnkey_hex: String,
    pub host_lan_ip: String,
    pub host_public_ip: String,
    pub host_system_link_port: u16,
    pub system_link_port: u16,
    pub qos_port: u16,
    pub relay_endpoint: String,
    pub open_public_slots: i64,
    pub max_public_slots: i64,
    pub lifecycle_state: String,
}

/// Honest network reachability scope for Universal Live Multiplayer & Diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetworkScope {
    LocalLoopback,
    SameLan,
    InternetRelay,
}

impl NetworkScope {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::LocalLoopback => "local_loopback",
            Self::SameLan => "same_lan",
            Self::InternetRelay => "internet_relay",
        }
    }
}

/// User-configured connectivity mode stored in `application_settings`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectivityMode {
    Auto,
    Lan,
    InternetRelay,
    LocalOnly,
}

impl ConnectivityMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Lan => "lan",
            Self::InternetRelay => "internet_relay",
            Self::LocalOnly => "local_only",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, DomainError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "auto" => Ok(Self::Auto),
            "lan" | "same_lan" => Ok(Self::Lan),
            "internet_relay" | "internet" | "relay" => Ok(Self::InternetRelay),
            "local_only" | "local" | "offline" => Ok(Self::LocalOnly),
            other => Err(DomainError::Validation(format!(
                "invalid universal_live connectivity mode: '{other}' (expected auto|lan|internet_relay|local_only)"
            ))),
        }
    }
}

/// Scheme supported for Hub-to-Hub pairing & signed LAN/Internet sync calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PeerEndpointScheme {
    Http,
    Https,
}

impl PeerEndpointScheme {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Https => "https",
        }
    }
}

/// Parsed & validated remote Hub endpoint supporting IPv4, DNS hostnames, custom ports,
/// and `http://` or `https://` reverse-proxy URLs with optional path prefix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedPeerEndpoint {
    pub scheme: PeerEndpointScheme,
    pub host: String,
    pub port: u16,
    pub base_path: String,
    pub scope: NetworkScope,
}

impl ParsedPeerEndpoint {
    /// Canonical string suitable for persistence in `xbox_lan_peers.last_ip`
    /// while staying 100% backwards-compatible with plain IPv4 rows.
    pub fn storage_host_value(&self) -> String {
        if self.scheme == PeerEndpointScheme::Https || !self.base_path.is_empty() {
            let default_port = if self.scheme == PeerEndpointScheme::Https {
                443
            } else {
                80
            };
            if self.port == default_port {
                format!("{}://{}{}", self.scheme.as_str(), self.host, self.base_path)
            } else {
                format!(
                    "{}://{}:{}{}",
                    self.scheme.as_str(),
                    self.host,
                    self.port,
                    self.base_path
                )
            }
        } else {
            self.host.clone()
        }
    }

    pub fn host_header(&self) -> String {
        let default_port = if self.scheme == PeerEndpointScheme::Https {
            443
        } else {
            80
        };
        if self.port == default_port {
            self.host.clone()
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }

    pub fn full_request_path(&self, api_path: &str) -> String {
        if self.base_path.is_empty() {
            api_path.to_string()
        } else {
            let suffix = if api_path.starts_with('/') {
                api_path.to_string()
            } else {
                format!("/{api_path}")
            };
            format!("{}{suffix}", self.base_path)
        }
    }

    pub fn display_url(&self, api_path: &str) -> String {
        format!(
            "{}://{}{}",
            self.scheme.as_str(),
            self.host_header(),
            self.full_request_path(api_path)
        )
    }
}

/// Classifies an IP literal or hostname honestly into `LocalLoopback`, `SameLan`, or `InternetRelay`.
pub fn classify_ip_scope(host_or_endpoint: &str) -> NetworkScope {
    let trimmed = host_or_endpoint.trim();
    if trimmed.is_empty() {
        return NetworkScope::LocalLoopback;
    }
    let without_scheme = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .unwrap_or(trimmed);
    let authority = without_scheme.split('/').next().unwrap_or(without_scheme);
    let host = if authority.starts_with('[') {
        authority
            .trim_start_matches('[')
            .split(']')
            .next()
            .unwrap_or("")
    } else {
        authority.split(':').next().unwrap_or(authority)
    };
    let lower = host.trim().to_ascii_lowercase();
    if lower.is_empty() || lower == "localhost" || lower == "::1" || lower == "0.0.0.0" {
        return NetworkScope::LocalLoopback;
    }
    if let Ok(ip) = lower.parse::<std::net::IpAddr>() {
        return match ip {
            std::net::IpAddr::V4(v4) => {
                if v4.is_loopback() || v4.is_unspecified() {
                    NetworkScope::LocalLoopback
                } else if v4.is_private() || v4.is_link_local() {
                    NetworkScope::SameLan
                } else {
                    // CGNAT (100.64.0.0/10, e.g., Tailscale/ISP CGNAT) is routed beyond same-LAN broadcast
                    NetworkScope::InternetRelay
                }
            }
            std::net::IpAddr::V6(v6) => {
                if v6.is_loopback() || v6.is_unspecified() {
                    NetworkScope::LocalLoopback
                } else {
                    NetworkScope::InternetRelay
                }
            }
        };
    }
    if lower.ends_with(".local") || lower.ends_with(".lan") || lower.ends_with(".home") {
        NetworkScope::SameLan
    } else {
        NetworkScope::InternetRelay
    }
}

/// Validates and parses a remote Hub endpoint (`IPv4`, `hostname`, `host:port`, `http://...`, or `https://...`).
/// Rejects CRLF injection, whitespace, unsupported schemes, and port 0.
pub fn parse_peer_endpoint_input(
    raw_input: &str,
    explicit_port: Option<u16>,
    default_http_port: u16,
) -> Result<ParsedPeerEndpoint, DomainError> {
    let raw = raw_input.trim();
    if raw.is_empty() {
        return Err(DomainError::Validation(
            "endereco remoto do peer nao pode ser vazio".to_string(),
        ));
    }
    if raw
        .bytes()
        .any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
    {
        return Err(DomainError::Validation(
            "endereco remoto contem caracteres de controle ou espacos invalidos".to_string(),
        ));
    }

    let (scheme, rest, had_explicit_scheme) = if let Some(r) = raw.strip_prefix("https://") {
        (PeerEndpointScheme::Https, r, true)
    } else if let Some(r) = raw.strip_prefix("http://") {
        (PeerEndpointScheme::Http, r, true)
    } else if raw.contains("://") {
        return Err(DomainError::Validation(
            "esquema de URL nao suportado (use http:// ou https://)".to_string(),
        ));
    } else {
        (PeerEndpointScheme::Http, raw, false)
    };

    let (authority, path_raw) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, ""),
    };
    if authority.is_empty() || authority.contains('@') {
        return Err(DomainError::Validation(
            "host remoto invalido (credenciais embutidas nao sao permitidas)".to_string(),
        ));
    }

    let (host, embedded_port) = if let Some(idx) = authority.rfind(':') {
        let h = &authority[..idx];
        let p_str = &authority[idx + 1..];
        let parsed_port = p_str.parse::<u16>().map_err(|_| {
            DomainError::Validation(format!("porta remota invalida em '{authority}'"))
        })?;
        (h, Some(parsed_port))
    } else {
        (authority, None)
    };

    let clean_host = host.trim();
    if clean_host.is_empty()
        || clean_host.len() > 253
        || !clean_host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
        || clean_host.starts_with('-')
        || clean_host.ends_with('-')
        || clean_host.starts_with('.')
    {
        return Err(DomainError::Validation(format!(
            "hostname ou IPv4 remoto invalido: '{clean_host}'"
        )));
    }

    let port = match (embedded_port, explicit_port) {
        (Some(p), _) => p,
        (None, Some(p)) if !(had_explicit_scheme && scheme == PeerEndpointScheme::Https && p == default_http_port) => p,
        (None, _) => {
            if scheme == PeerEndpointScheme::Https {
                443
            } else if had_explicit_scheme {
                80
            } else {
                default_http_port
            }
        }
    };
    if port == 0 {
        return Err(DomainError::Validation(
            "porta remota deve estar entre 1 e 65535".to_string(),
        ));
    }

    let base_path = path_raw.trim_end_matches('/').to_string();
    if !base_path.is_empty() && (base_path.contains("..") || base_path.contains('?')) {
        return Err(DomainError::Validation(
            "caminho base remoto invalido".to_string(),
        ));
    }

    let scope = classify_ip_scope(clean_host);
    Ok(ParsedPeerEndpoint {
        scheme,
        host: clean_host.to_string(),
        port,
        base_path,
        scope,
    })
}

/// Validates a UDP relay `host:port` endpoint (IPv4 or DNS hostname + non-zero port).
pub fn validate_relay_host_port(raw: &str) -> Result<(String, u16), DomainError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(DomainError::Validation(
            "endpoint de relay vazio".to_string(),
        ));
    }
    let parsed = parse_peer_endpoint_input(trimmed, None, 36093)?;
    if parsed.scheme != PeerEndpointScheme::Http || !parsed.base_path.is_empty() {
        return Err(DomainError::Validation(
            "endpoint UDP Relay deve estar no formato host:porta (sem http/https ou caminho)"
                .to_string(),
        ));
    }
    Ok((parsed.host, parsed.port))
}

/// Result of resolving the effective UDP Relay endpoint for remote cross-PC / Internet sessions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelayEndpointResolution {
    pub endpoint: String,
    pub source: String,
    pub scope: NetworkScope,
    pub is_remote_routable: bool,
}

/// Resolves the best reachable UDP Relay endpoint without ever misrepresenting `127.0.0.1`
/// as remotely routable.
///
/// Priority order:
/// 1. Configured public Relay (`UCH_PUBLIC_RELAY_ENDPOINT` / `application_settings`)
/// 2. Discovered NAT reflexive `ip:port` (from `UCHR` `ReflexiveQuery` / `ReflexiveReply`)
/// 3. Non-loopback local LAN IPv4 + local relay port
/// 4. Local loopback `127.0.0.1:<port>` ONLY when `allow_loopback_fallback` is true
pub fn resolve_effective_relay_endpoint(
    configured_public_relay: Option<&str>,
    discovered_reflexive: Option<&str>,
    lan_ipv4: Option<&str>,
    local_relay_port: Option<u16>,
    allow_loopback_fallback: bool,
) -> Option<RelayEndpointResolution> {
    // 1. Explicitly configured public Relay (e.g. `relay.example.com:36093` or `203.0.113.10:36093`)
    if let Some(cfg) = configured_public_relay
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if let Ok((host, port)) = validate_relay_host_port(cfg) {
            let scope = classify_ip_scope(&host);
            if scope != NetworkScope::LocalLoopback || allow_loopback_fallback {
                return Some(RelayEndpointResolution {
                    endpoint: format!("{host}:{port}"),
                    source: "configured_public_relay".to_string(),
                    scope,
                    is_remote_routable: scope != NetworkScope::LocalLoopback,
                });
            }
        }
    }

    // 2. Discovered reflexive NAT address (non-loopback)
    if let Some(refl) = discovered_reflexive
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if let Ok((host, port)) = validate_relay_host_port(refl) {
            let scope = classify_ip_scope(&host);
            if scope != NetworkScope::LocalLoopback {
                return Some(RelayEndpointResolution {
                    endpoint: format!("{host}:{port}"),
                    source: "reflexive_discovery".to_string(),
                    scope,
                    is_remote_routable: true,
                });
            }
        }
    }

    // 3. Non-loopback LAN IPv4 + local relay port
    if let Some(port) = local_relay_port.filter(|&p| p > 0) {
        if let Some(lan) = lan_ipv4.map(str::trim).filter(|s| !s.is_empty()) {
            let scope = classify_ip_scope(lan);
            if scope != NetworkScope::LocalLoopback {
                return Some(RelayEndpointResolution {
                    endpoint: format!("{lan}:{port}"),
                    source: "lan_ipv4".to_string(),
                    scope,
                    is_remote_routable: true,
                });
            }
        }

        // 4. Local loopback fallback (strictly marked non-remote-routable)
        if allow_loopback_fallback {
            return Some(RelayEndpointResolution {
                endpoint: format!("127.0.0.1:{port}"),
                source: "loopback_fallback".to_string(),
                scope: NetworkScope::LocalLoopback,
                is_remote_routable: false,
            });
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_participant(xuid: &str, state: &str, slot: &str, is_host: bool) -> XSessionParticipantRecord {
        XSessionParticipantRecord {
            session_id: "s-1".to_string(),
            xuid: xuid.to_string(),
            gamertag: "Tester".to_string(),
            installation_id: "hub-a".to_string(),
            slot_type: slot.to_string(),
            is_host,
            join_state: state.to_string(),
            confirmed_packets_rx: 0,
            confirmed_packets_tx: 0,
            last_packet_at: String::new(),
            joined_at: "2026-12-02T00:00:00Z".to_string(),
            updated_at: "2026-12-02T00:00:00Z".to_string(),
        }
    }

    #[test]
    fn lifecycle_state_machine_enforces_valid_and_terminal_transitions() {
        assert!(XSessionLifecycleState::Creating.can_transition_to(XSessionLifecycleState::Joinable));
        assert!(XSessionLifecycleState::Creating.can_transition_to(XSessionLifecycleState::Waiting));
        assert!(XSessionLifecycleState::Joinable.can_transition_to(XSessionLifecycleState::InGame));
        assert!(XSessionLifecycleState::InGame.can_transition_to(XSessionLifecycleState::Joinable));
        assert!(XSessionLifecycleState::Full.can_transition_to(XSessionLifecycleState::Joinable));
        assert!(XSessionLifecycleState::Closing.can_transition_to(XSessionLifecycleState::Closed));
        assert!(!XSessionLifecycleState::Closing.can_transition_to(XSessionLifecycleState::Joinable));
        assert!(!XSessionLifecycleState::Closed.can_transition_to(XSessionLifecycleState::Joinable));
        assert!(!XSessionLifecycleState::Closed.can_transition_to(XSessionLifecycleState::InGame));
    }

    #[test]
    fn slot_recomputation_transitions_joinable_to_full_and_back_while_ignoring_invited_and_left() {
        let host = mk_participant("E030000000000001", "connected", "public", true);
        let invited = mk_participant("E030000000000002", "invited", "public", false);
        let left = mk_participant("E030000000000003", "left", "public", false);

        // Max 2 public slots: only host occupies a slot; invited & left do NOT consume slots.
        let acc1 = recompute_session_slots(
            2,
            0,
            XSessionLifecycleState::Joinable,
            &[host.clone(), invited, left],
        );
        assert_eq!(acc1.filled_public_slots, 1);
        assert_eq!(acc1.open_public_slots, 1);
        assert_eq!(acc1.recomputed_lifecycle, XSessionLifecycleState::Joinable);

        // Second player starts joining -> fills last slot -> lifecycle transitions to Full.
        let joiner = mk_participant("E030000000000002", "joining", "public", false);
        let acc2 = recompute_session_slots(
            2,
            0,
            XSessionLifecycleState::Joinable,
            &[host.clone(), joiner],
        );
        assert_eq!(acc2.filled_public_slots, 2);
        assert_eq!(acc2.open_public_slots, 0);
        assert_eq!(acc2.recomputed_lifecycle, XSessionLifecycleState::Full);

        // Second player leaves -> opens slot -> transitions Full back to Joinable.
        let left_joiner = mk_participant("E030000000000002", "left", "public", false);
        let acc3 = recompute_session_slots(
            2,
            0,
            XSessionLifecycleState::Full,
            &[host, left_joiner],
        );
        assert_eq!(acc3.filled_public_slots, 1);
        assert_eq!(acc3.open_public_slots, 1);
        assert_eq!(acc3.recomputed_lifecycle, XSessionLifecycleState::Joinable);
    }

    #[test]
    fn join_eligibility_enforces_closed_version_privacy_jip_and_capacity() {
        let base = JoinEligibilityInput {
            lifecycle_state: XSessionLifecycleState::Joinable,
            privacy_mode: XSessionPrivacyMode::FriendsOnly,
            allow_join_in_progress: true,
            allow_friends_join: true,
            host_version: "TU74",
            client_version: "TU74",
            open_public_slots: 3,
            open_private_slots: 0,
            preferred_slot_type: "public",
            is_host: false,
            is_friend: true,
            has_invite: false,
            already_active_participant: false,
        };
        assert_eq!(
            validate_join_eligibility(&base),
            Ok(JoinSlotDecision::UsePublicSlot)
        );

        // Closed -> 410 SESSION_CLOSED
        let mut closed = base.clone();
        closed.lifecycle_state = XSessionLifecycleState::Closed;
        let err_closed = validate_join_eligibility(&closed).unwrap_err();
        assert_eq!(err_closed.http_status().0, 410);
        assert_eq!(err_closed.code(), "SESSION_CLOSED");

        // Version mismatch -> 409 VERSION_MISMATCH
        let mut mismatch = base.clone();
        mismatch.client_version = "TU19";
        let err_ver = validate_join_eligibility(&mismatch).unwrap_err();
        assert_eq!(err_ver.http_status().0, 409);
        assert_eq!(err_ver.code(), "VERSION_MISMATCH");

        // Empty client version stays compatible (legacy caller)
        let mut empty_ver = base.clone();
        empty_ver.client_version = "";
        assert_eq!(
            validate_join_eligibility(&empty_ver),
            Ok(JoinSlotDecision::UsePublicSlot)
        );

        // Friends-only denies stranger without invite -> 403
        let mut stranger = base.clone();
        stranger.is_friend = false;
        let err_priv = validate_join_eligibility(&stranger).unwrap_err();
        assert_eq!(err_priv.http_status().0, 403);
        assert_eq!(err_priv.code(), "PRIVACY_FRIENDS_ONLY");

        // Invite-only denies friend without invite -> 403, allows with invite -> Ok
        let mut inv_only = base.clone();
        inv_only.privacy_mode = XSessionPrivacyMode::InviteOnly;
        assert_eq!(
            validate_join_eligibility(&inv_only).unwrap_err().http_status().0,
            403
        );
        inv_only.has_invite = true;
        assert_eq!(
            validate_join_eligibility(&inv_only),
            Ok(JoinSlotDecision::UsePublicSlot)
        );

        // Join-in-progress disabled blocks non-invited join during InGame -> 403
        let mut no_jip = base.clone();
        no_jip.lifecycle_state = XSessionLifecycleState::InGame;
        no_jip.allow_join_in_progress = false;
        assert_eq!(
            validate_join_eligibility(&no_jip).unwrap_err().code(),
            "JOIN_IN_PROGRESS_DISABLED"
        );

        // Capacity full -> 409 SESSION_FULL
        let mut full = base.clone();
        full.open_public_slots = 0;
        let err_full = validate_join_eligibility(&full).unwrap_err();
        assert_eq!(err_full.http_status().0, 409);
        assert_eq!(err_full.code(), "SESSION_FULL");

        // Already active participant can re-join idempotently even when 0 open slots remain
        full.already_active_participant = true;
        assert_eq!(
            validate_join_eligibility(&full),
            Ok(JoinSlotDecision::AlreadyActive)
        );
    }

    #[test]
    fn transport_promotion_never_fakes_connected_without_bidirectional_packets_or_host_confirm() {
        assert_eq!(
            evaluate_transport_promotion(XSessionParticipantState::Joining, 0, 0, false),
            XSessionParticipantState::Joining
        );
        assert_eq!(
            evaluate_transport_promotion(XSessionParticipantState::Joining, 5, 0, false),
            XSessionParticipantState::TransportVerified
        );
        assert_eq!(
            evaluate_transport_promotion(XSessionParticipantState::Joining, 0, 3, false),
            XSessionParticipantState::TransportVerified
        );
        assert_eq!(
            evaluate_transport_promotion(XSessionParticipantState::TransportVerified, 5, 3, false),
            XSessionParticipantState::Connected
        );
        assert_eq!(
            evaluate_transport_promotion(XSessionParticipantState::Joining, 0, 0, true),
            XSessionParticipantState::Connected
        );
        // Terminal participant states must never be resurrected by late packets
        assert_eq!(
            evaluate_transport_promotion(XSessionParticipantState::Left, 10, 10, true),
            XSessionParticipantState::Left
        );
        assert_eq!(
            evaluate_transport_promotion(XSessionParticipantState::Disconnected, 10, 10, true),
            XSessionParticipantState::Disconnected
        );
    }

    #[test]
    fn peer_endpoint_parser_supports_ipv4_dns_custom_ports_and_https_reverse_proxy_while_blocking_injection() {
        let lan = parse_peer_endpoint_input("192.168.1.44", Some(36091), 36091).unwrap();
        assert_eq!(lan.scheme, PeerEndpointScheme::Http);
        assert_eq!(lan.host, "192.168.1.44");
        assert_eq!(lan.port, 36091);
        assert_eq!(lan.scope, NetworkScope::SameLan);
        assert_eq!(lan.storage_host_value(), "192.168.1.44");

        let dns_port =
            parse_peer_endpoint_input("friend-hub.duckdns.org:44091", None, 36091).unwrap();
        assert_eq!(dns_port.scheme, PeerEndpointScheme::Http);
        assert_eq!(dns_port.host, "friend-hub.duckdns.org");
        assert_eq!(dns_port.port, 44091);
        assert_eq!(dns_port.scope, NetworkScope::InternetRelay);

        let https_proxy =
            parse_peer_endpoint_input("https://live.example.net/uch-proxy/", Some(36091), 36091)
                .unwrap();
        assert_eq!(https_proxy.scheme, PeerEndpointScheme::Https);
        assert_eq!(https_proxy.host, "live.example.net");
        assert_eq!(https_proxy.port, 443);
        assert_eq!(https_proxy.base_path, "/uch-proxy");
        assert_eq!(https_proxy.scope, NetworkScope::InternetRelay);
        assert_eq!(
            https_proxy.storage_host_value(),
            "https://live.example.net/uch-proxy"
        );
        assert_eq!(
            https_proxy.full_request_path("/api/v1/lan/health"),
            "/uch-proxy/api/v1/lan/health"
        );

        let https_custom =
            parse_peer_endpoint_input("https://live.example.net:8443", None, 36091).unwrap();
        assert_eq!(https_custom.port, 8443);
        assert_eq!(
            https_custom.storage_host_value(),
            "https://live.example.net:8443"
        );

        // Security rejections
        assert!(parse_peer_endpoint_input("evil.com\r\nX-Injected: 1", None, 36091).is_err());
        assert!(parse_peer_endpoint_input("ftp://example.com:21", None, 36091).is_err());
        assert!(parse_peer_endpoint_input("user:pass@example.com:36091", None, 36091).is_err());
        assert!(parse_peer_endpoint_input("192.168.1.5:0", None, 36091).is_err());
        assert!(parse_peer_endpoint_input("https://example.com/../secret", None, 36091).is_err());
    }

    #[test]
    fn relay_endpoint_resolution_prioritizes_public_then_reflexive_then_lan_and_never_fakes_loopback_as_remote() {
        // Priority 1: configured public relay wins over reflexive and LAN
        let r1 = resolve_effective_relay_endpoint(
            Some("relay.uch-net.example:36093"),
            Some("203.0.113.55:51234"),
            Some("192.168.1.20"),
            Some(36093),
            false,
        )
        .unwrap();
        assert_eq!(r1.endpoint, "relay.uch-net.example:36093");
        assert_eq!(r1.source, "configured_public_relay");
        assert_eq!(r1.scope, NetworkScope::InternetRelay);
        assert!(r1.is_remote_routable);

        // Priority 2: discovered reflexive wins over LAN IPv4
        let r2 = resolve_effective_relay_endpoint(
            None,
            Some("203.0.113.55:51234"),
            Some("192.168.1.20"),
            Some(36093),
            false,
        )
        .unwrap();
        assert_eq!(r2.endpoint, "203.0.113.55:51234");
        assert_eq!(r2.source, "reflexive_discovery");
        assert_eq!(r2.scope, NetworkScope::InternetRelay);
        assert!(r2.is_remote_routable);

        // Priority 3: LAN IPv4 used when no public or reflexive address exists
        let r3 = resolve_effective_relay_endpoint(
            None,
            Some("127.0.0.1:51234"),
            Some("192.168.1.20"),
            Some(36093),
            false,
        )
        .unwrap();
        assert_eq!(r3.endpoint, "192.168.1.20:36093");
        assert_eq!(r3.source, "lan_ipv4");
        assert_eq!(r3.scope, NetworkScope::SameLan);
        assert!(r3.is_remote_routable);

        // Remote mode refuses loopback when only 127.0.0.1 is available
        let r_none = resolve_effective_relay_endpoint(
            None,
            Some("127.0.0.1:51234"),
            Some("127.0.0.1"),
            Some(36093),
            false,
        );
        assert!(r_none.is_none());

        // Local fallback marks scope=LocalLoopback and is_remote_routable=false
        let r_local = resolve_effective_relay_endpoint(
            None,
            None,
            Some("127.0.0.1"),
            Some(36093),
            true,
        )
        .unwrap();
        assert_eq!(r_local.endpoint, "127.0.0.1:36093");
        assert_eq!(r_local.source, "loopback_fallback");
        assert_eq!(r_local.scope, NetworkScope::LocalLoopback);
        assert!(!r_local.is_remote_routable);
    }
}

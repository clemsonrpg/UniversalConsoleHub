use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::error::DomainError;

/// Subscription states for the independent local Universal Xbox Live ecosystem.
/// Explicitly never claims equivalence to an official Microsoft Xbox Live Gold subscription.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum XboxSubscriptionState {
    Offline,
    LocalAccount,
    VirtualGoldActive,
    VirtualGoldInactive,
    ServicesUnavailable,
}

impl XboxSubscriptionState {
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Offline => "offline",
            Self::LocalAccount => "local_account",
            Self::VirtualGoldActive => "virtual_gold_active",
            Self::VirtualGoldInactive => "virtual_gold_inactive",
            Self::ServicesUnavailable => "services_unavailable",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, DomainError> {
        match raw.trim() {
            "offline" => Ok(Self::Offline),
            "local_account" => Ok(Self::LocalAccount),
            "virtual_gold_active" => Ok(Self::VirtualGoldActive),
            "virtual_gold_inactive" => Ok(Self::VirtualGoldInactive),
            "services_unavailable" => Ok(Self::ServicesUnavailable),
            other => Err(DomainError::Validation(format!(
                "estado de assinatura Universal Xbox Live inválido: '{other}'"
            ))),
        }
    }

    /// Virtual Gold enables local Universal Xbox Live social/session features.
    pub const fn enables_social_features(&self) -> bool {
        matches!(self, Self::VirtualGoldActive)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum XboxPresenceState {
    Online,
    Offline,
    Playing,
    InDashboard,
    Away,
}

impl XboxPresenceState {
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Online => "online",
            Self::Offline => "offline",
            Self::Playing => "playing",
            Self::InDashboard => "in_dashboard",
            Self::Away => "away",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, DomainError> {
        match raw.trim() {
            "online" => Ok(Self::Online),
            "offline" => Ok(Self::Offline),
            "playing" => Ok(Self::Playing),
            "in_dashboard" => Ok(Self::InDashboard),
            "away" => Ok(Self::Away),
            other => Err(DomainError::Validation(format!(
                "estado de presença Xbox Live inválido: '{other}'"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum XboxGamerZone {
    Recreation,
    Pro,
    Family,
    Underground,
}

impl XboxGamerZone {
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Recreation => "recreation",
            Self::Pro => "pro",
            Self::Family => "family",
            Self::Underground => "underground",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, DomainError> {
        match raw.trim() {
            "recreation" => Ok(Self::Recreation),
            "pro" => Ok(Self::Pro),
            "family" => Ok(Self::Family),
            "underground" => Ok(Self::Underground),
            other => Err(DomainError::Validation(format!(
                "Gamer Zone inválida: '{other}'"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum XboxNativeSyncStatus {
    SyncedXenia,
    PendingXeniaProvision,
    HubOnly,
    MissingOnDisk,
}

impl XboxNativeSyncStatus {
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::SyncedXenia => "synced_xenia",
            Self::PendingXeniaProvision => "pending_xenia_provision",
            Self::HubOnly => "hub_only",
            Self::MissingOnDisk => "missing_on_disk",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, DomainError> {
        match raw.trim() {
            "synced_xenia" => Ok(Self::SyncedXenia),
            "pending_xenia_provision" => Ok(Self::PendingXeniaProvision),
            "hub_only" => Ok(Self::HubOnly),
            "missing_on_disk" => Ok(Self::MissingOnDisk),
            other => Err(DomainError::Validation(format!(
                "status de sincronização nativa inválido: '{other}'"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum XboxAchievementOrigin {
    /// Read directly from native Xbox 360 `.gpd` (XDBF) files produced by Xenia Canary.
    Emulator,
    /// Explicitly recorded by the player inside Universal Console Hub — NEVER presented as native.
    Local,
}

impl XboxAchievementOrigin {
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Emulator => "emulator",
            Self::Local => "local",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, DomainError> {
        match raw.trim() {
            "emulator" => Ok(Self::Emulator),
            "local" => Ok(Self::Local),
            other => Err(DomainError::Validation(format!(
                "origem de conquista Xbox 360 inválida: '{other}'"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum XboxMessageType {
    Text,
    GameInvite,
    PartyInvite,
    System,
}

impl XboxMessageType {
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::GameInvite => "game_invite",
            Self::PartyInvite => "party_invite",
            Self::System => "system",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, DomainError> {
        match raw.trim() {
            "text" => Ok(Self::Text),
            "game_invite" => Ok(Self::GameInvite),
            "party_invite" => Ok(Self::PartyInvite),
            "system" => Ok(Self::System),
            other => Err(DomainError::Validation(format!(
                "tipo de mensagem inválido: '{other}'"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum XboxSessionMode {
    LocalParty,
    SystemLinkLan,
    NetplayApi,
}

impl XboxSessionMode {
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::LocalParty => "local_party",
            Self::SystemLinkLan => "system_link_lan",
            Self::NetplayApi => "netplay_api",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, DomainError> {
        match raw.trim() {
            "local_party" => Ok(Self::LocalParty),
            "system_link_lan" => Ok(Self::SystemLinkLan),
            "netplay_api" => Ok(Self::NetplayApi),
            other => Err(DomainError::Validation(format!(
                "modo de sessão multiplayer inválido: '{other}'"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum XboxSessionStatus {
    Open,
    InGame,
    Closed,
}

impl XboxSessionStatus {
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::InGame => "in_game",
            Self::Closed => "closed",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, DomainError> {
        match raw.trim() {
            "open" => Ok(Self::Open),
            "in_game" => Ok(Self::InGame),
            "closed" => Ok(Self::Closed),
            other => Err(DomainError::Validation(format!(
                "status de sessão inválido: '{other}'"
            ))),
        }
    }
}

/// Validates an authentic Xbox 360 Gamertag (1–15 ASCII characters, starts with a letter,
/// letters/digits/single spaces only — matching Xenia's `ProfileManager::IsGamertagValid`).
pub fn validate_xbox_gamertag(raw: &str) -> Result<String, DomainError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 15 {
        return Err(DomainError::Validation(
            "Gamertag Xbox 360 deve ter entre 1 e 15 caracteres.".to_string(),
        ));
    }
    let mut chars = trimmed.chars();
    let Some(first) = chars.next() else {
        return Err(DomainError::Validation(
            "Gamertag não pode estar vazia.".to_string(),
        ));
    };
    if !first.is_ascii_alphabetic() {
        return Err(DomainError::Validation(
            "Gamertag Xbox 360 deve começar com uma letra (A-Z).".to_string(),
        ));
    }
    let mut prev_space = false;
    for ch in trimmed.chars() {
        if ch == ' ' {
            if prev_space {
                return Err(DomainError::Validation(
                    "Gamertag Xbox 360 não pode conter espaços consecutivos.".to_string(),
                ));
            }
            prev_space = true;
        } else if ch.is_ascii_alphanumeric() {
            prev_space = false;
        } else {
            return Err(DomainError::Validation(format!(
                "Caractere inválido '{ch}' na Gamertag Xbox 360 (use apenas letras A-Z, números 0-9 e espaços simples)."
            )));
        }
    }
    Ok(trimmed.to_string())
}

/// Validates a 64-bit Xbox 360 XUID (16 uppercase hex characters, never all-zero).
/// Retail offline profiles use `E000...`, Xenia Guide LLE local profiles use `E030...`,
/// and online Xbox Live XUIDs use `0009...`.
pub fn validate_xbox_xuid(raw: &str) -> Result<String, DomainError> {
    let normalized = raw.trim().trim_start_matches("0x").trim_start_matches("0X");
    if normalized.len() != 16 || !normalized.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(DomainError::Validation(format!(
            "XUID inválido '{raw}': esperado identificador Xbox 360 de 16 dígitos hexadecimais."
        )));
    }
    let upper = normalized.to_ascii_uppercase();
    if upper == "0000000000000000" {
        return Err(DomainError::Validation(
            "XUID não pode ser 0000000000000000.".to_string(),
        ));
    }
    Ok(upper)
}

/// Returns `true` if `xuid` conforms to the offline/local Xbox 360 console XUID namespace
/// (`0xE000...` retail offline or `0xE030...` Xenia local profile format).
pub fn is_local_console_xuid(xuid: &str) -> bool {
    let upper = xuid.trim().to_ascii_uppercase();
    upper.len() == 16 && (upper.starts_with("E000") || upper.starts_with("E030"))
}

/// Validates an 8-character uppercase hexadecimal Xbox 360 Title ID (e.g. `584111F7`).
pub fn validate_xbox_title_id(raw: &str) -> Result<String, DomainError> {
    let normalized = raw.trim().trim_start_matches("0x").trim_start_matches("0X");
    if normalized.len() != 8 || !normalized.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(DomainError::Validation(format!(
            "Title ID Xbox 360 inválido '{raw}': esperado 8 dígitos hexadecimais (ex.: 584111F7)."
        )));
    }
    Ok(normalized.to_ascii_uppercase())
}

/// Deterministically derives a collision-free local Xbox 360 XUID in Xenia's `E0300000XXXXXXXX`
/// local namespace from `seed_label`, probing counters until absent from `existing_xuids`.
pub fn generate_unique_local_xuid(seed_label: &str, existing_xuids: &HashSet<String>) -> String {
    for attempt in 0u64..100_000 {
        let mut hasher = Sha256::new();
        hasher.update(b"universal-xbox-live-xuid-v1:");
        hasher.update(seed_label.trim().to_ascii_lowercase().as_bytes());
        hasher.update(b":");
        hasher.update(attempt.to_le_bytes());
        let digest = hasher.finalize();
        let low32 = u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]);
        if low32 == 0 {
            continue;
        }
        let candidate = format!("E0300000{low32:08X}");
        if !existing_xuids.contains(&candidate) {
            return candidate;
        }
    }
    // Unreachable in practice, but guarantees non-zero valid XUID without panic.
    "E0300000DEADBEEF".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XboxLiveProfile {
    pub id: String,
    pub xuid: String,
    pub gamertag: String,
    pub motto: String,
    pub bio: String,
    pub gamer_zone: XboxGamerZone,
    pub gamerpic_path: Option<String>,
    pub avatar_style_json: String,
    pub avatar_asset_pack_detected: bool,
    pub gamerscore: i64,
    pub native_gamerscore: i64,
    pub hub_manual_gamerscore: i64,
    pub reputation_stars: i64,
    pub subscription_state: XboxSubscriptionState,
    pub presence_state: XboxPresenceState,
    pub presence_activity_text: String,
    pub is_primary: bool,
    pub is_active: bool,
    pub native_sync_status: XboxNativeSyncStatus,
    pub native_profile_path: Option<String>,
    pub linked_hub_profile_id: Option<String>,
    pub settings_json: String,
    pub save_count: i64,
    pub titles_played_count: i64,
    pub achievements_unlocked_count: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XboxLiveTitleRecord {
    pub id: String,
    pub profile_id: String,
    pub title_id_hex: String,
    pub game_id: Option<String>,
    pub title_name: String,
    pub icon_path: Option<String>,
    pub achievements_unlocked: i64,
    pub achievements_total: i64,
    pub gamerscore_earned: i64,
    pub gamerscore_possible: i64,
    pub playtime_seconds: i64,
    pub last_played_at: Option<String>,
    pub source_origin: XboxAchievementOrigin,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XboxLiveAchievementRecord {
    pub id: String,
    pub profile_id: String,
    pub title_id_hex: String,
    pub title_name: String,
    pub achievement_id: i64,
    pub name: String,
    pub description: String,
    pub locked_description: String,
    pub gamerscore: i64,
    pub is_secret: bool,
    pub is_unlocked: bool,
    pub unlocked_at: Option<String>,
    pub icon_path: Option<String>,
    pub origin: XboxAchievementOrigin,
    pub rarity_label: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XboxLiveFriendRecord {
    pub id: String,
    pub owner_profile_id: String,
    pub friend_profile_id: Option<String>,
    pub friend_xuid: String,
    pub friend_gamertag: String,
    pub gamerpic_path: Option<String>,
    pub gamerscore: i64,
    pub presence_state: XboxPresenceState,
    pub current_activity: String,
    pub recent_games: Vec<String>,
    pub is_favorite: bool,
    pub notes: String,
    pub added_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XboxLiveGroupRecord {
    pub id: String,
    pub owner_profile_id: String,
    pub name: String,
    pub description: String,
    pub member_friend_ids: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XboxLiveMessageRecord {
    pub id: String,
    pub sender_profile_id: Option<String>,
    pub sender_gamertag: String,
    pub recipient_profile_id: String,
    pub recipient_gamertag: String,
    pub subject: String,
    pub body: String,
    pub message_type: XboxMessageType,
    pub is_read: bool,
    pub sent_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XboxLiveSessionRecord {
    pub id: String,
    pub host_profile_id: String,
    pub host_gamertag: String,
    pub title_id_hex: Option<String>,
    pub game_title: String,
    pub session_mode: XboxSessionMode,
    pub status: XboxSessionStatus,
    pub max_players: i64,
    pub join_code: String,
    pub endpoint_hint: String,
    pub participants: Vec<String>,
    pub notes: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XeniaNetplayCapabilityReport {
    pub xenia_configured: bool,
    pub build_variant: String,
    pub config_path: Option<String>,
    pub supports_netplay_api: bool,
    pub api_address: Option<String>,
    pub upnp_enabled: Option<bool>,
    pub supports_system_link_lan: bool,
    pub supports_native_guide_lle: bool,
    #[serde(default)]
    pub supports_uch_live_bridge: bool,
    pub avatar_asset_pack_detected: bool,
    pub avatar_asset_pack_path: Option<String>,
    pub configured_slot_0_xuid: Option<String>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XboxLiveCapabilityItem {
    pub key: String,
    pub label: String,
    pub classification: String,
    pub status: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XboxLiveSyncReport {
    pub profiles_discovered: usize,
    pub profiles_synced: usize,
    pub titles_synced: usize,
    pub native_achievements_synced: usize,
    pub native_unlocks_detected: usize,
    pub gamerpics_cached: usize,
    pub avatar_asset_pack_detected: bool,
    pub diagnostics: Vec<String>,
    pub synced_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XboxLiveProfileBackupReport {
    pub profile_id: String,
    pub xuid: String,
    pub gamertag: String,
    pub backup_dir: String,
    pub native_files_copied: usize,
    pub json_export_path: String,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XboxLiveProfileExportBundle {
    pub schema_version: u32,
    pub exported_at: String,
    pub source_note: String,
    pub xuid: String,
    pub gamertag: String,
    pub motto: String,
    pub bio: String,
    pub gamer_zone: XboxGamerZone,
    pub avatar_style_json: String,
    pub subscription_state: XboxSubscriptionState,
    pub settings_json: String,
    pub titles: Vec<XboxLiveTitleRecord>,
    pub achievements: Vec<XboxLiveAchievementRecord>,
    pub friends: Vec<XboxLiveFriendRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XboxLiveOverviewDto {
    pub profiles: Vec<XboxLiveProfile>,
    pub active_profile: Option<XboxLiveProfile>,
    pub titles: Vec<XboxLiveTitleRecord>,
    pub achievements: Vec<XboxLiveAchievementRecord>,
    pub friends: Vec<XboxLiveFriendRecord>,
    pub groups: Vec<XboxLiveGroupRecord>,
    pub messages: Vec<XboxLiveMessageRecord>,
    pub sessions: Vec<XboxLiveSessionRecord>,
    pub netplay_capabilities: XeniaNetplayCapabilityReport,
    pub capability_matrix: Vec<XboxLiveCapabilityItem>,
    pub live_session_active: bool,
    pub live_session_label: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_xbox_gamertags_according_to_xbox360_rules() {
        assert_eq!(
            validate_xbox_gamertag("  MasterChief117 ").unwrap(),
            "MasterChief117"
        );
        assert_eq!(
            validate_xbox_gamertag("Clemson RPG").unwrap(),
            "Clemson RPG"
        );
        assert!(validate_xbox_gamertag("").is_err());
        assert!(validate_xbox_gamertag("123StartsDigit").is_err());
        assert!(validate_xbox_gamertag("TooLongGamertag16").is_err());
        assert!(validate_xbox_gamertag("Double  Space").is_err());
        assert!(validate_xbox_gamertag("Bad_Symbol!").is_err());
    }

    #[test]
    fn validates_and_generates_collision_free_xuids() {
        assert_eq!(
            validate_xbox_xuid("e030000077ad8650").unwrap(),
            "E030000077AD8650"
        );
        assert!(validate_xbox_xuid("0000000000000000").is_err());
        assert!(validate_xbox_xuid("E030").is_err());
        assert!(validate_xbox_xuid("ZZZZ000077AD8650").is_err());
        assert!(is_local_console_xuid("E030000077AD8650"));
        assert!(is_local_console_xuid("E000123456789ABC"));
        assert!(!is_local_console_xuid("0009000012345678"));

        let mut used = HashSet::new();
        let x1 = generate_unique_local_xuid("PlayerOne", &used);
        assert!(is_local_console_xuid(&x1));
        used.insert(x1.clone());
        let x2 = generate_unique_local_xuid("PlayerOne", &used);
        assert_ne!(x1, x2);
        assert!(is_local_console_xuid(&x2));
    }

    #[test]
    fn subscription_state_gating_is_strictly_virtual_gold_active() {
        assert!(XboxSubscriptionState::VirtualGoldActive.enables_social_features());
        assert!(!XboxSubscriptionState::VirtualGoldInactive.enables_social_features());
        assert!(!XboxSubscriptionState::LocalAccount.enables_social_features());
        assert!(!XboxSubscriptionState::Offline.enables_social_features());
        assert!(!XboxSubscriptionState::ServicesUnavailable.enables_social_features());
    }
}

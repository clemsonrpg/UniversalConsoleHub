use serde::{Deserialize, Serialize};

use super::error::DomainError;

/// Exact 6-state honest classification required for every connected Xbox 360 feature.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectedFeatureStatus {
    NativeXenia,
    HubIntegration,
    AppOnly,
    SimulatedLocal,
    BlockedByXenia,
    PlannedNotImplemented,
}

impl ConnectedFeatureStatus {
    pub const fn label_pt_br(&self) -> &'static str {
        match self {
            Self::NativeXenia => "FUNCIONANDO NATIVAMENTE NO XENIA",
            Self::HubIntegration => "FUNCIONANDO POR INTEGRAÇÃO COM O HUB",
            Self::AppOnly => "FUNCIONANDO APENAS NO APLICATIVO",
            Self::SimulatedLocal => "SIMULADO LOCALMENTE",
            Self::BlockedByXenia => "BLOQUEADO POR LIMITAÇÃO DO XENIA",
            Self::PlannedNotImplemented => "PLANEJADO, AINDA NÃO IMPLEMENTADO",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetworkLayerKind {
    HostInternet,
    XeniaProcess,
    HubLocalApi,
    PeerLan,
}

impl NetworkLayerKind {
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::HostInternet => "host_internet",
            Self::XeniaProcess => "xenia_process",
            Self::HubLocalApi => "hub_local_api",
            Self::PeerLan => "peer_lan",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, DomainError> {
        match raw.trim() {
            "host_internet" => Ok(Self::HostInternet),
            "xenia_process" => Ok(Self::XeniaProcess),
            "hub_local_api" => Ok(Self::HubLocalApi),
            "peer_lan" => Ok(Self::PeerLan),
            other => Err(DomainError::Validation(format!(
                "camada de rede inválida: '{other}'"
            ))),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkLayerProbe {
    pub layer: NetworkLayerKind,
    pub title: String,
    pub connected: bool,
    pub status_label: String,
    pub endpoint: Option<String>,
    pub latency_ms: Option<i64>,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XboxNetworkStatusDto {
    pub checked_at: String,
    pub local_api_base_url: Option<String>,
    pub local_api_running: bool,
    pub host_internet: NetworkLayerProbe,
    pub xenia_process: NetworkLayerProbe,
    pub hub_local_api: NetworkLayerProbe,
    pub peer_lan: NetworkLayerProbe,
    pub recent_logs: Vec<XboxNetworkLogEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XboxNetworkLogEntry {
    pub id: String,
    pub timestamp: String,
    pub layer: NetworkLayerKind,
    pub method: String,
    pub endpoint: String,
    pub status_code: Option<i64>,
    pub latency_ms: Option<i64>,
    pub outcome: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XboxAuthSessionRecord {
    pub id: String,
    pub profile_id: String,
    pub token_prefix: String,
    pub device_label: String,
    pub is_revoked: bool,
    pub created_at: String,
    pub last_used_at: Option<String>,
    pub expires_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IssuedXboxAuthTokenDto {
    pub session: XboxAuthSessionRecord,
    /// Returned strictly once at creation so the client/local API caller can authenticate.
    pub bearer_token: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XboxAvatarProfileRecord {
    pub profile_id: String,
    pub body_type: String,
    pub skin_tone: String,
    pub hair_style: String,
    pub hair_color: String,
    pub eye_style: String,
    pub eye_color: String,
    pub facial_hair: String,
    pub outfit_style: String,
    pub outfit_color: String,
    pub bottom_style: String,
    pub bottom_color: String,
    pub accessory: String,
    pub accessory_color: String,
    pub expression: String,
    pub backdrop_theme: String,
    pub unlocked_items: Vec<String>,
    pub native_avatar_pack_detected: bool,
    pub native_avatar_editor_path: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XboxFriendRequestRecord {
    pub id: String,
    pub sender_profile_id: String,
    pub sender_gamertag: String,
    pub sender_xuid: String,
    pub recipient_profile_id: String,
    pub recipient_gamertag: String,
    pub recipient_xuid: String,
    pub message: String,
    pub status: String,
    pub created_at: String,
    pub responded_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XboxProfilePrivacyRecord {
    pub profile_id: String,
    pub online_status_visibility: String,
    pub friends_list_visibility: String,
    pub achievements_visibility: String,
    pub allow_messages_from: String,
    pub allow_session_invites: bool,
    pub network_mode: String,
    pub preferred_endpoint: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XboxProfileFavoriteTitle {
    pub profile_id: String,
    pub title_id_hex: String,
    pub game_id: Option<String>,
    pub title_name: String,
    pub added_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XboxAchievementComparisonEntry {
    pub title_id_hex: String,
    pub title_name: String,
    pub achievement_id: i64,
    pub name: String,
    pub gamerscore: i64,
    pub origin: String,
    pub profile_a_unlocked: bool,
    pub profile_a_unlocked_at: Option<String>,
    pub profile_b_unlocked: bool,
    pub profile_b_unlocked_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XboxAchievementComparisonDto {
    pub profile_a_id: String,
    pub profile_a_gamertag: String,
    pub profile_a_gamerscore: i64,
    pub profile_b_id: String,
    pub profile_b_gamertag: String,
    pub profile_b_gamerscore: i64,
    pub shared_titles_count: usize,
    pub entries: Vec<XboxAchievementComparisonEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarketplaceContentType {
    Game,
    Dlc,
    TitleUpdate,
    AvatarItem,
    Theme,
    Addon,
    SystemContent,
}

impl MarketplaceContentType {
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Game => "game",
            Self::Dlc => "dlc",
            Self::TitleUpdate => "title_update",
            Self::AvatarItem => "avatar_item",
            Self::Theme => "theme",
            Self::Addon => "addon",
            Self::SystemContent => "system_content",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, DomainError> {
        match raw.trim() {
            "game" => Ok(Self::Game),
            "dlc" => Ok(Self::Dlc),
            "title_update" => Ok(Self::TitleUpdate),
            "avatar_item" => Ok(Self::AvatarItem),
            "theme" => Ok(Self::Theme),
            "addon" => Ok(Self::Addon),
            "system_content" => Ok(Self::SystemContent),
            other => Err(DomainError::Validation(format!(
                "tipo de conteúdo Marketplace inválido: '{other}'"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadStatus {
    Queued,
    Preparing,
    Downloading,
    Paused,
    Verifying,
    Installing,
    Completed,
    Installed,
    Failed,
    Cancelled,
}

impl DownloadStatus {
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Preparing => "preparing",
            Self::Downloading => "downloading",
            Self::Paused => "paused",
            Self::Verifying => "verifying",
            Self::Installing => "installing",
            Self::Completed => "completed",
            Self::Installed => "installed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    pub const fn label_pt_br(&self) -> &'static str {
        match self {
            Self::Queued => "Aguardando",
            Self::Preparing => "Preparando",
            Self::Downloading => "Baixando",
            Self::Paused => "Pausado",
            Self::Verifying => "Verificando",
            Self::Installing => "Instalando",
            Self::Completed | Self::Installed => "Concluído",
            Self::Failed => "Falhou",
            Self::Cancelled => "Cancelado",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, DomainError> {
        match raw.trim() {
            "queued" => Ok(Self::Queued),
            "preparing" => Ok(Self::Preparing),
            "downloading" => Ok(Self::Downloading),
            "paused" => Ok(Self::Paused),
            "verifying" => Ok(Self::Verifying),
            "installing" => Ok(Self::Installing),
            "completed" => Ok(Self::Completed),
            "installed" => Ok(Self::Installed),
            "failed" => Ok(Self::Failed),
            "cancelled" => Ok(Self::Cancelled),
            other => Err(DomainError::Validation(format!(
                "status de download inválido: '{other}'"
            ))),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketplaceItemRecord {
    pub id: String,
    pub slug: String,
    pub title: String,
    pub subtitle: String,
    pub description: String,
    pub publisher: String,
    pub content_type: MarketplaceContentType,
    pub category: String,
    pub title_id_hex: Option<String>,
    pub media_id_hex: Option<String>,
    pub content_id_hex: Option<String>,
    pub stfs_content_type_hex: Option<String>,
    pub original_filename: Option<String>,
    pub dependencies: Vec<String>,
    pub compatibility_status: String,
    pub avatar_offer_id_hex: Option<String>,
    pub avatar_asset_guid: Option<String>,
    pub is_available: bool,
    pub version: String,
    pub price_label: String,
    pub is_free: bool,
    pub file_size_bytes: i64,
    pub sha256_expected: String,
    pub download_url: String,
    pub cover_path: Option<String>,
    pub screenshots: Vec<String>,
    pub xenia_compatibility_note: String,
    pub install_target_kind: String,
    pub source_origin: String,
    pub payload_metadata_json: String,
    pub owned_by_active_profile: bool,
    pub installed_version: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XboxDownloadRecord {
    pub id: String,
    pub profile_id: String,
    pub marketplace_item_id: String,
    pub title: String,
    pub content_type: MarketplaceContentType,
    pub source_url: String,
    pub local_temp_path: String,
    pub installed_path: Option<String>,
    pub backup_path: Option<String>,
    pub status: DownloadStatus,
    pub stage_label_pt: String,
    pub bytes_downloaded: i64,
    pub total_bytes: i64,
    pub speed_bytes_per_sec: i64,
    pub progress_percent: i64,
    pub resumable: bool,
    pub attempt_count: i64,
    pub expected_sha256: String,
    pub actual_sha256: Option<String>,
    pub integrity_verified: bool,
    pub error_message: Option<String>,
    pub started_at: String,
    pub updated_at: String,
    pub completed_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketplaceAcquisitionRecord {
    pub id: String,
    pub profile_id: String,
    pub item_key: String,
    pub marketplace_item_id: Option<String>,
    pub avatar_offer_id_hex: Option<String>,
    pub title: String,
    pub content_type: MarketplaceContentType,
    pub category: String,
    pub title_id_hex: Option<String>,
    pub media_id_hex: Option<String>,
    pub price_points: i64,
    pub price_label: String,
    pub acquisition_source: String,
    pub install_status: String,
    pub installed_path: Option<String>,
    pub sha256_verified: Option<String>,
    pub acquired_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledXboxPackageRecord {
    pub id: String,
    pub profile_id: Option<String>,
    pub marketplace_item_id: Option<String>,
    pub title_id_hex: String,
    pub media_id_hex: Option<String>,
    pub content_id_hex: String,
    pub stfs_content_type_hex: String,
    pub display_name: String,
    pub publisher: String,
    pub original_filename: String,
    pub installed_path: String,
    pub backup_path: Option<String>,
    pub file_size_bytes: i64,
    pub sha256: String,
    pub signature_kind: String,
    pub recognition_status: String,
    pub recognition_detail: String,
    pub installed_at: String,
    pub verified_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectedFeatureMatrixItem {
    pub key: String,
    pub title: String,
    pub status: ConnectedFeatureStatus,
    pub status_label: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XboxConnectedEcosystemDto {
    pub profile_id: Option<String>,
    pub network: XboxNetworkStatusDto,
    pub auth_sessions: Vec<XboxAuthSessionRecord>,
    pub avatar: Option<XboxAvatarProfileRecord>,
    pub privacy: Option<XboxProfilePrivacyRecord>,
    pub favorite_titles: Vec<XboxProfileFavoriteTitle>,
    pub friend_requests: Vec<XboxFriendRequestRecord>,
    pub marketplace_items: Vec<MarketplaceItemRecord>,
    pub downloads: Vec<XboxDownloadRecord>,
    pub feature_matrix: Vec<ConnectedFeatureMatrixItem>,
}

pub fn validate_hex_color(raw: &str, fallback: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() == 7
        && trimmed.starts_with('#')
        && trimmed[1..].chars().all(|c| c.is_ascii_hexdigit())
    {
        trimmed.to_ascii_uppercase()
    } else {
        fallback.to_string()
    }
}

pub fn validate_avatar_choice<'a>(
    raw: &'a str,
    allowed: &[&str],
    field: &str,
) -> Result<&'a str, DomainError> {
    let trimmed = raw.trim();
    if allowed.contains(&trimmed) {
        Ok(trimmed)
    } else {
        Err(DomainError::Validation(format!(
            "valor inválido '{trimmed}' para o campo de avatar '{field}'"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_hex_colors_and_connected_feature_labels() {
        assert_eq!(validate_hex_color("#52b043", "#107C10"), "#52B043");
        assert_eq!(
            validate_hex_color("javascript:alert(1)", "#107C10"),
            "#107C10"
        );
        assert_eq!(
            ConnectedFeatureStatus::NativeXenia.label_pt_br(),
            "FUNCIONANDO NATIVAMENTE NO XENIA"
        );
        assert_eq!(
            ConnectedFeatureStatus::BlockedByXenia.label_pt_br(),
            "BLOQUEADO POR LIMITAÇÃO DO XENIA"
        );
    }

    #[test]
    fn parses_all_seven_marketplace_content_types_strictly() {
        for raw in [
            "game",
            "dlc",
            "title_update",
            "avatar_item",
            "theme",
            "addon",
            "system_content",
        ] {
            assert_eq!(MarketplaceContentType::parse(raw).unwrap().as_str(), raw);
        }
        assert!(MarketplaceContentType::parse("pirated_rom").is_err());
    }
}

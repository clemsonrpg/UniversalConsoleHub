use std::collections::HashMap;

use chrono::{Duration as ChronoDuration, Utc};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::error::DomainError;
use crate::domain::player::now_utc_rfc3339;
use crate::domain::xbox_lan::{derive_independent_online_xuid, sha256_bytes_hex};
use crate::domain::xbox_live::{
    avatar_manifest_hex_to_base64, encode_base64_standard, encode_hex_upper_bytes,
    validate_xbox_title_id, validate_xbox_xuid,
};

use super::manager::DatabaseManager;

pub const MAX_XBOX360_PARTY_MEMBERS: usize = 8;
pub const X_AVATAR_METADATA_BYTES: usize = 1000;
pub const PARTY_MEMBER_DISCONNECT_TIMEOUT_SECS: i64 = 90;
pub const PARTY_MEMBER_PRUNE_TIMEOUT_SECS: i64 = 300;
pub const PARTY_INVITE_TTL_SECS: i64 = 1800;

fn default_connection_state() -> String {
    "connected".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartyDisbandError {
    NotLeader(String),
    Domain(DomainError),
}

impl From<DomainError> for PartyDisbandError {
    fn from(value: DomainError) -> Self {
        Self::Domain(value)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartyActionError {
    NotLeader(String),
    Forbidden(String),
    Conflict(String),
    Domain(DomainError),
}

impl std::fmt::Display for PartyActionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotLeader(msg) | Self::Forbidden(msg) | Self::Conflict(msg) => {
                write!(f, "{msg}")
            }
            Self::Domain(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for PartyActionError {}

impl From<DomainError> for PartyActionError {
    fn from(value: DomainError) -> Self {
        Self::Domain(value)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteAvatarManifestRecord {
    pub xuid: String,
    pub peer_installation_id: String,
    pub gamertag: String,
    pub manifest_hex: String,
    pub manifest_b64: String,
    pub manifest_sha256: String,
    pub body_type_code: i64,
    pub synced_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedAvatarManifest {
    pub xuid: String,
    pub manifest_hex: String,
    pub manifest_b64: String,
    pub manifest_sha256: String,
    pub body_type_code: i64,
    pub source: String,
    pub is_remote_lan: bool,
    pub peer_installation_id: Option<String>,
    pub synced_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XboxLiveNotificationRecord {
    pub id: String,
    pub recipient_xuid: String,
    pub category: String,
    pub notify_type: i64,
    pub text: String,
    pub party_id: Option<String>,
    pub actor_xuid: Option<String>,
    pub actor_gamertag: String,
    pub is_read: bool,
    pub created_at: String,
}

#[derive(Debug, Clone)]
pub struct RecordNotificationInput {
    pub recipient_xuid: String,
    pub category: String,
    pub notify_type: i64,
    pub text: String,
    pub party_id: Option<String>,
    pub actor_xuid: Option<String>,
    pub actor_gamertag: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AvatarBinaryManifestRecord {
    pub profile_id: String,
    pub xuid: String,
    pub manifest_hex: String,
    pub manifest_sha256: String,
    pub body_type_code: i64,
    pub source: String,
    pub avatar_asset_pack_sha256: String,
    pub gpd_path: String,
    pub synced_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AvatarInventoryItemRecord {
    pub id: String,
    pub profile_id: String,
    pub asset_id_hex: String,
    pub title_id_hex: String,
    pub category: String,
    pub subcategory: String,
    pub name: String,
    pub source_origin: String,
    pub stfs_path: Option<String>,
    pub is_equipped: bool,
    pub acquired_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UniversalPartyMemberRecord {
    pub party_id: String,
    pub member_xuid: String,
    pub online_xuid: String,
    pub member_gamertag: String,
    pub installation_id: String,
    pub role: String,
    pub presence_state: String,
    #[serde(default)]
    pub presence_activity_text: String,
    #[serde(default)]
    pub current_title_id_hex: Option<String>,
    #[serde(default = "default_connection_state")]
    pub connection_state: String,
    pub is_muted: bool,
    pub joined_at: String,
    pub last_heartbeat_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UniversalPartyRecord {
    pub id: String,
    pub leader_installation_id: String,
    pub leader_xuid: String,
    pub leader_gamertag: String,
    pub title_id_hex: Option<String>,
    pub game_title: String,
    pub max_members: i64,
    pub joinable: bool,
    pub status: String,
    pub voice_transport_state: String,
    pub members: Vec<UniversalPartyMemberRecord>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UniversalPartyInviteRecord {
    pub id: String,
    pub party_id: String,
    pub direction: String,
    pub local_profile_id: String,
    pub peer_installation_id: String,
    pub sender_xuid: String,
    pub sender_gamertag: String,
    pub recipient_xuid: String,
    pub recipient_gamertag: String,
    pub message: String,
    pub status: String,
    pub created_at: String,
    pub responded_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BeaconActivityRecord {
    pub id: String,
    pub profile_id: Option<String>,
    pub author_xuid: String,
    pub author_gamertag: String,
    pub installation_id: String,
    pub kind: String,
    pub title_id_hex: Option<String>,
    pub title_name: String,
    pub message: String,
    pub is_active: bool,
    pub created_at: String,
    pub expires_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockedUserRecord {
    pub owner_profile_id: String,
    pub blocked_xuid: String,
    pub blocked_gamertag: String,
    pub reason: String,
    pub blocked_at: String,
}

#[derive(Debug, Clone)]
pub struct UpsertAvatarManifestInput {
    pub profile_id: String,
    pub xuid: String,
    pub manifest_hex: String,
    pub manifest_sha256: String,
    pub body_type_code: i64,
    pub source: String,
    pub avatar_asset_pack_sha256: String,
    pub gpd_path: String,
}

#[derive(Debug, Clone)]
pub struct UpsertAvatarItemInput {
    pub profile_id: String,
    pub asset_id_hex: String,
    pub title_id_hex: String,
    pub category: String,
    pub subcategory: String,
    pub name: String,
    pub source_origin: String,
    pub stfs_path: Option<String>,
    pub is_equipped: bool,
}

#[derive(Debug, Clone)]
pub struct CreatePartyInput {
    pub id: Option<String>,
    pub leader_installation_id: String,
    pub leader_xuid: String,
    pub leader_gamertag: String,
    pub title_id_hex: Option<String>,
    pub game_title: String,
    pub max_members: Option<i64>,
    pub joinable: bool,
}

#[derive(Debug, Clone)]
pub struct RecordBeaconActivityInput {
    pub id: Option<String>,
    pub profile_id: Option<String>,
    pub author_xuid: String,
    pub author_gamertag: String,
    pub installation_id: String,
    pub kind: String,
    pub title_id_hex: Option<String>,
    pub title_name: String,
    pub message: String,
}

#[derive(Clone)]
pub struct XboxPhase7Repository {
    db: DatabaseManager,
}

impl XboxPhase7Repository {
    pub fn new(db: DatabaseManager) -> Self {
        Self { db }
    }

    // -------------------------------------------------------------------------
    // Avatar 3D Binary Manifest (XPROFILE_GAMERCARD_AVATAR_INFO_1 = 0x63E83FFF)
    // -------------------------------------------------------------------------

    pub fn upsert_avatar_manifest(
        &self,
        input: &UpsertAvatarManifestInput,
    ) -> Result<AvatarBinaryManifestRecord, DomainError> {
        let xuid = validate_xbox_xuid(&input.xuid)?;
        if input.manifest_hex.len() != 2000
            || !input.manifest_hex.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(DomainError::Validation(
                "manifesto binário de avatar Xbox 360 deve ter exatamente 1000 bytes (2000 hex)"
                    .into(),
            ));
        }
        if input.manifest_sha256.len() != 64 {
            return Err(DomainError::Validation(
                "SHA-256 do manifesto de avatar inválido".into(),
            ));
        }
        let body_type_code = input.body_type_code.clamp(0, 3);
        let source = match input.source.as_str() {
            "retail_avatar_editor" | "gpd_sync" | "hub_customizer" => input.source.as_str(),
            _ => "gpd_sync",
        };
        let now = now_utc_rfc3339();
        let hex_upper = input.manifest_hex.to_ascii_uppercase();
        let sha_upper = input.manifest_sha256.to_ascii_uppercase();

        self.db.with_connection(|conn| {
            conn.execute(
                "INSERT INTO xbox_live_avatar_manifests (
                    profile_id, xuid, manifest_hex, manifest_sha256, body_type_code,
                    source, avatar_asset_pack_sha256, gpd_path, synced_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)
                 ON CONFLICT(profile_id) DO UPDATE SET
                    xuid = excluded.xuid,
                    manifest_hex = excluded.manifest_hex,
                    manifest_sha256 = excluded.manifest_sha256,
                    body_type_code = excluded.body_type_code,
                    source = excluded.source,
                    avatar_asset_pack_sha256 = excluded.avatar_asset_pack_sha256,
                    gpd_path = excluded.gpd_path,
                    synced_at = excluded.synced_at,
                    updated_at = excluded.updated_at",
                params![
                    input.profile_id,
                    xuid,
                    hex_upper,
                    sha_upper,
                    body_type_code,
                    source,
                    input.avatar_asset_pack_sha256,
                    input.gpd_path,
                    now,
                ],
            )
            .map_err(|e| DomainError::Database(format!("upsert avatar manifest failed: {e}")))?;

            let _ = conn.execute(
                "UPDATE xbox_live_profiles SET avatar_asset_pack_detected = 1, updated_at = ?1 WHERE id = ?2",
                params![now, input.profile_id],
            );

            Ok(AvatarBinaryManifestRecord {
                profile_id: input.profile_id.clone(),
                xuid,
                manifest_hex: hex_upper,
                manifest_sha256: sha_upper,
                body_type_code,
                source: source.to_string(),
                avatar_asset_pack_sha256: input.avatar_asset_pack_sha256.clone(),
                gpd_path: input.gpd_path.clone(),
                synced_at: now.clone(),
                updated_at: now,
            })
        })
    }

    pub fn get_avatar_manifest(
        &self,
        profile_id: &str,
    ) -> Result<Option<AvatarBinaryManifestRecord>, DomainError> {
        self.db.with_connection(|conn| {
            conn.query_row(
                "SELECT profile_id, xuid, manifest_hex, manifest_sha256, body_type_code,
                        source, avatar_asset_pack_sha256, gpd_path, synced_at, updated_at
                 FROM xbox_live_avatar_manifests
                 WHERE profile_id = ?1",
                params![profile_id],
                |row| {
                    Ok(AvatarBinaryManifestRecord {
                        profile_id: row.get(0)?,
                        xuid: row.get(1)?,
                        manifest_hex: row.get(2)?,
                        manifest_sha256: row.get(3)?,
                        body_type_code: row.get(4)?,
                        source: row.get(5)?,
                        avatar_asset_pack_sha256: row.get(6)?,
                        gpd_path: row.get(7)?,
                        synced_at: row.get(8)?,
                        updated_at: row.get(9)?,
                    })
                },
            )
            .optional()
            .map_err(|e| DomainError::Database(format!("get avatar manifest failed: {e}")))
        })
    }

    pub fn upsert_remote_avatar_manifest(
        &self,
        peer_installation_id: &str,
        xuid_raw: &str,
        gamertag: &str,
        manifest_bytes: &[u8],
        body_type_code: Option<i64>,
    ) -> Result<RemoteAvatarManifestRecord, DomainError> {
        let xuid = validate_xbox_xuid(xuid_raw)?;
        if manifest_bytes.len() != X_AVATAR_METADATA_BYTES {
            return Err(DomainError::Validation(format!(
                "manifesto binário de avatar Xbox 360 deve ter exatamente {X_AVATAR_METADATA_BYTES} bytes (recebido: {})",
                manifest_bytes.len()
            )));
        }
        let manifest_hex = encode_hex_upper_bytes(manifest_bytes);
        let manifest_b64 = encode_base64_standard(manifest_bytes);
        let manifest_sha256 = sha256_bytes_hex(manifest_bytes).to_ascii_uppercase();
        let body_type = body_type_code
            .unwrap_or_else(|| (manifest_bytes[0] & 0x03) as i64)
            .clamp(0, 3);
        let now = now_utc_rfc3339();

        self.db.with_connection(|conn| {
            conn.execute(
                "INSERT INTO xbox_live_remote_avatar_manifests (
                    xuid, peer_installation_id, gamertag, manifest_hex, manifest_sha256,
                    body_type_code, synced_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)
                 ON CONFLICT(xuid) DO UPDATE SET
                    peer_installation_id = excluded.peer_installation_id,
                    gamertag = CASE
                        WHEN excluded.gamertag != '' THEN excluded.gamertag
                        ELSE xbox_live_remote_avatar_manifests.gamertag
                    END,
                    manifest_hex = excluded.manifest_hex,
                    manifest_sha256 = excluded.manifest_sha256,
                    body_type_code = excluded.body_type_code,
                    synced_at = excluded.synced_at,
                    updated_at = excluded.updated_at",
                params![
                    xuid,
                    peer_installation_id,
                    gamertag.trim(),
                    manifest_hex,
                    manifest_sha256,
                    body_type,
                    now,
                ],
            )
            .map_err(|e| {
                DomainError::Database(format!("upsert remote avatar manifest failed: {e}"))
            })?;

            Ok(RemoteAvatarManifestRecord {
                xuid,
                peer_installation_id: peer_installation_id.to_string(),
                gamertag: gamertag.trim().to_string(),
                manifest_hex,
                manifest_b64,
                manifest_sha256,
                body_type_code: body_type,
                synced_at: now.clone(),
                updated_at: now,
            })
        })
    }

    pub fn get_avatar_manifest_by_xuid(
        &self,
        xuid_raw: &str,
    ) -> Result<Option<ResolvedAvatarManifest>, DomainError> {
        let target_xuid = validate_xbox_xuid(xuid_raw)?;
        self.db.with_connection(|conn| {
            // 1. Direct match on local profile avatar manifests
            let local_direct = conn
                .query_row(
                    "SELECT xuid, manifest_hex, manifest_sha256, body_type_code, source, synced_at, updated_at
                     FROM xbox_live_avatar_manifests
                     WHERE upper(xuid) = ?1",
                    params![target_xuid],
                    |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, String>(2)?,
                            row.get::<_, i64>(3)?,
                            row.get::<_, String>(4)?,
                            row.get::<_, String>(5)?,
                            row.get::<_, String>(6)?,
                        ))
                    },
                )
                .optional()
                .map_err(|e| DomainError::Database(format!("get local avatar manifest by xuid: {e}")))?;

            if let Some((xuid, manifest_hex, manifest_sha256, body_type_code, source, synced_at, updated_at)) =
                local_direct
            {
                if let Some(manifest_b64) = avatar_manifest_hex_to_base64(&manifest_hex) {
                    return Ok(Some(ResolvedAvatarManifest {
                        xuid,
                        manifest_hex,
                        manifest_b64,
                        manifest_sha256,
                        body_type_code,
                        source,
                        is_remote_lan: false,
                        peer_installation_id: None,
                        synced_at,
                        updated_at,
                    }));
                }
            }

            // 2. Direct match on LAN-synced remote peer avatar manifests
            let remote_direct = conn
                .query_row(
                    "SELECT xuid, peer_installation_id, manifest_hex, manifest_sha256, body_type_code, synced_at, updated_at
                     FROM xbox_live_remote_avatar_manifests
                     WHERE upper(xuid) = ?1",
                    params![target_xuid],
                    |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, String>(2)?,
                            row.get::<_, String>(3)?,
                            row.get::<_, i64>(4)?,
                            row.get::<_, String>(5)?,
                            row.get::<_, String>(6)?,
                        ))
                    },
                )
                .optional()
                .map_err(|e| DomainError::Database(format!("get remote avatar manifest by xuid: {e}")))?;

            if let Some((xuid, peer_id, manifest_hex, manifest_sha256, body_type_code, synced_at, updated_at)) =
                remote_direct
            {
                if let Some(manifest_b64) = avatar_manifest_hex_to_base64(&manifest_hex) {
                    return Ok(Some(ResolvedAvatarManifest {
                        xuid,
                        manifest_hex,
                        manifest_b64,
                        manifest_sha256,
                        body_type_code,
                        source: "lan_peer".to_string(),
                        is_remote_lan: true,
                        peer_installation_id: Some(peer_id),
                        synced_at,
                        updated_at,
                    }));
                }
            }

            // 3. Fallback: support lookups by derived onlineXuid (`0009...`)
            {
                let mut stmt = conn
                    .prepare(
                        "SELECT xuid, manifest_hex, manifest_sha256, body_type_code, source, synced_at, updated_at
                         FROM xbox_live_avatar_manifests",
                    )
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                let rows = stmt
                    .query_map([], |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, String>(2)?,
                            row.get::<_, i64>(3)?,
                            row.get::<_, String>(4)?,
                            row.get::<_, String>(5)?,
                            row.get::<_, String>(6)?,
                        ))
                    })
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                for r in rows.flatten() {
                    if derive_independent_online_xuid(&r.0).eq_ignore_ascii_case(&target_xuid) {
                        if let Some(manifest_b64) = avatar_manifest_hex_to_base64(&r.1) {
                            return Ok(Some(ResolvedAvatarManifest {
                                xuid: r.0,
                                manifest_hex: r.1,
                                manifest_b64,
                                manifest_sha256: r.2,
                                body_type_code: r.3,
                                source: r.4,
                                is_remote_lan: false,
                                peer_installation_id: None,
                                synced_at: r.5,
                                updated_at: r.6,
                            }));
                        }
                    }
                }
            }
            {
                let mut stmt = conn
                    .prepare(
                        "SELECT xuid, peer_installation_id, manifest_hex, manifest_sha256, body_type_code, synced_at, updated_at
                         FROM xbox_live_remote_avatar_manifests",
                    )
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                let rows = stmt
                    .query_map([], |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, String>(2)?,
                            row.get::<_, String>(3)?,
                            row.get::<_, i64>(4)?,
                            row.get::<_, String>(5)?,
                            row.get::<_, String>(6)?,
                        ))
                    })
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                for r in rows.flatten() {
                    if derive_independent_online_xuid(&r.0).eq_ignore_ascii_case(&target_xuid) {
                        if let Some(manifest_b64) = avatar_manifest_hex_to_base64(&r.2) {
                            return Ok(Some(ResolvedAvatarManifest {
                                xuid: r.0,
                                manifest_hex: r.2,
                                manifest_b64,
                                manifest_sha256: r.3,
                                body_type_code: r.4,
                                source: "lan_peer".to_string(),
                                is_remote_lan: true,
                                peer_installation_id: Some(r.1),
                                synced_at: r.5,
                                updated_at: r.6,
                            }));
                        }
                    }
                }
            }

            Ok(None)
        })
    }

    /// Loads all known local & LAN-synced 1000-byte avatar manifests keyed by uppercase XUID
    /// (with local manifests taking precedence over LAN-synced manifests for the same XUID).
    pub fn list_avatar_manifest_b64_map(&self) -> Result<HashMap<String, String>, DomainError> {
        self.db.with_connection(|conn| {
            let mut map = HashMap::new();
            {
                let mut stmt = conn
                    .prepare("SELECT xuid, manifest_hex FROM xbox_live_remote_avatar_manifests")
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                let rows = stmt
                    .query_map([], |row| {
                        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                    })
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                for (xuid, hex) in rows.flatten() {
                    if let Some(b64) = avatar_manifest_hex_to_base64(&hex) {
                        let online = derive_independent_online_xuid(&xuid).to_ascii_uppercase();
                        map.entry(online).or_insert_with(|| b64.clone());
                        map.insert(xuid.to_ascii_uppercase(), b64);
                    }
                }
            }
            {
                let mut stmt = conn
                    .prepare("SELECT xuid, manifest_hex FROM xbox_live_avatar_manifests")
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                let rows = stmt
                    .query_map([], |row| {
                        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                    })
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                for (xuid, hex) in rows.flatten() {
                    if let Some(b64) = avatar_manifest_hex_to_base64(&hex) {
                        let online = derive_independent_online_xuid(&xuid).to_ascii_uppercase();
                        map.insert(online, b64.clone());
                        map.insert(xuid.to_ascii_uppercase(), b64);
                    }
                }
            }
            Ok(map)
        })
    }

    // -------------------------------------------------------------------------
    // Avatar Items Inventory (Hub catalog, Game Avatar Awards 0xB0071, STFS 0x00009000)
    // -------------------------------------------------------------------------

    pub fn upsert_avatar_inventory_item(
        &self,
        input: &UpsertAvatarItemInput,
    ) -> Result<AvatarInventoryItemRecord, DomainError> {
        let title_id = validate_xbox_title_id(&input.title_id_hex)?;
        let asset_id = input.asset_id_hex.trim().to_ascii_uppercase();
        if asset_id.is_empty() {
            return Err(DomainError::Validation("asset_id_hex vazio".into()));
        }
        let category = match input.category.as_str() {
            "costume" | "shirt" | "pants" | "shoes" | "hat" | "gloves" | "glasses" | "wrist"
            | "earrings" | "ring" | "prop" | "award" => input.category.as_str(),
            _ => "prop",
        };
        let source_origin = match input.source_origin.as_str() {
            "hub_catalog" | "game_award" | "local_stfs_9000" | "system_asset_pack" => {
                input.source_origin.as_str()
            }
            _ => "hub_catalog",
        };
        let now = now_utc_rfc3339();
        let id = Uuid::new_v4().to_string();

        self.db.with_connection(|conn| {
            conn.execute(
                "INSERT INTO xbox_live_avatar_inventory (
                    id, profile_id, asset_id_hex, title_id_hex, category, subcategory,
                    name, source_origin, stfs_path, is_equipped, acquired_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                 ON CONFLICT(profile_id, asset_id_hex) DO UPDATE SET
                    name = excluded.name,
                    subcategory = excluded.subcategory,
                    stfs_path = COALESCE(excluded.stfs_path, xbox_live_avatar_inventory.stfs_path)",
                params![
                    id,
                    input.profile_id,
                    asset_id,
                    title_id,
                    category,
                    input.subcategory,
                    input.name,
                    source_origin,
                    input.stfs_path,
                    if input.is_equipped { 1 } else { 0 },
                    now,
                ],
            )
            .map_err(|e| DomainError::Database(format!("upsert avatar item failed: {e}")))?;

            conn.query_row(
                "SELECT id, profile_id, asset_id_hex, title_id_hex, category, subcategory,
                        name, source_origin, stfs_path, is_equipped, acquired_at
                 FROM xbox_live_avatar_inventory
                 WHERE profile_id = ?1 AND asset_id_hex = ?2",
                params![input.profile_id, asset_id],
                |row| {
                    Ok(AvatarInventoryItemRecord {
                        id: row.get(0)?,
                        profile_id: row.get(1)?,
                        asset_id_hex: row.get(2)?,
                        title_id_hex: row.get(3)?,
                        category: row.get(4)?,
                        subcategory: row.get(5)?,
                        name: row.get(6)?,
                        source_origin: row.get(7)?,
                        stfs_path: row.get(8)?,
                        is_equipped: row.get::<_, i64>(9)? != 0,
                        acquired_at: row.get(10)?,
                    })
                },
            )
            .map_err(|e| DomainError::Database(format!("readback avatar item failed: {e}")))
        })
    }

    pub fn list_avatar_inventory(
        &self,
        profile_id: &str,
    ) -> Result<Vec<AvatarInventoryItemRecord>, DomainError> {
        self.db.with_connection(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, profile_id, asset_id_hex, title_id_hex, category, subcategory,
                            name, source_origin, stfs_path, is_equipped, acquired_at
                     FROM xbox_live_avatar_inventory
                     WHERE profile_id = ?1
                     ORDER BY is_equipped DESC, category ASC, name ASC",
                )
                .map_err(|e| DomainError::Database(format!("list avatar inventory: {e}")))?;
            let rows = stmt
                .query_map(params![profile_id], |row| {
                    Ok(AvatarInventoryItemRecord {
                        id: row.get(0)?,
                        profile_id: row.get(1)?,
                        asset_id_hex: row.get(2)?,
                        title_id_hex: row.get(3)?,
                        category: row.get(4)?,
                        subcategory: row.get(5)?,
                        name: row.get(6)?,
                        source_origin: row.get(7)?,
                        stfs_path: row.get(8)?,
                        is_equipped: row.get::<_, i64>(9)? != 0,
                        acquired_at: row.get(10)?,
                    })
                })
                .map_err(|e| DomainError::Database(format!("query avatar inventory: {e}")))?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r.map_err(|e| DomainError::Database(e.to_string()))?);
            }
            Ok(out)
        })
    }

    pub fn equip_avatar_item(
        &self,
        profile_id: &str,
        asset_id_hex: &str,
        equipped: bool,
    ) -> Result<AvatarInventoryItemRecord, DomainError> {
        let asset_id = asset_id_hex.trim().to_ascii_uppercase();
        self.db.with_connection(|conn| {
            let category: String = conn
                .query_row(
                    "SELECT category FROM xbox_live_avatar_inventory
                     WHERE profile_id = ?1 AND asset_id_hex = ?2",
                    params![profile_id, asset_id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|e| DomainError::Database(e.to_string()))?
                .ok_or_else(|| {
                    DomainError::NotFound(format!("item de avatar '{asset_id}' não encontrado"))
                })?;

            if equipped {
                conn.execute(
                    "UPDATE xbox_live_avatar_inventory SET is_equipped = 0
                     WHERE profile_id = ?1 AND category = ?2",
                    params![profile_id, category],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            }
            conn.execute(
                "UPDATE xbox_live_avatar_inventory SET is_equipped = ?1
                 WHERE profile_id = ?2 AND asset_id_hex = ?3",
                params![if equipped { 1 } else { 0 }, profile_id, asset_id],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;

            conn.query_row(
                "SELECT id, profile_id, asset_id_hex, title_id_hex, category, subcategory,
                        name, source_origin, stfs_path, is_equipped, acquired_at
                 FROM xbox_live_avatar_inventory
                 WHERE profile_id = ?1 AND asset_id_hex = ?2",
                params![profile_id, asset_id],
                |row| {
                    Ok(AvatarInventoryItemRecord {
                        id: row.get(0)?,
                        profile_id: row.get(1)?,
                        asset_id_hex: row.get(2)?,
                        title_id_hex: row.get(3)?,
                        category: row.get(4)?,
                        subcategory: row.get(5)?,
                        name: row.get(6)?,
                        source_origin: row.get(7)?,
                        stfs_path: row.get(8)?,
                        is_equipped: row.get::<_, i64>(9)? != 0,
                        acquired_at: row.get(10)?,
                    })
                },
            )
            .map_err(|e| DomainError::Database(e.to_string()))
        })
    }

    // -------------------------------------------------------------------------
    // Real Xbox 360 Party System (up to 8 members, leadership transfer, invites)
    // -------------------------------------------------------------------------

    fn load_party_members_tx(
        conn: &rusqlite::Connection,
        party_id: &str,
    ) -> Result<Vec<UniversalPartyMemberRecord>, DomainError> {
        let mut stmt = conn
            .prepare(
                "SELECT party_id, member_xuid, member_gamertag, installation_id, role,
                        presence_state, presence_activity_text, current_title_id_hex,
                        connection_state, is_muted, joined_at, last_heartbeat_at
                 FROM xbox_live_party_members
                 WHERE party_id = ?1
                 ORDER BY CASE role WHEN 'leader' THEN 0 ELSE 1 END, joined_at ASC",
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;
        let rows = stmt
            .query_map(params![party_id], |row| {
                let xuid: String = row.get(1)?;
                Ok(UniversalPartyMemberRecord {
                    party_id: row.get(0)?,
                    online_xuid: derive_independent_online_xuid(&xuid),
                    member_xuid: xuid,
                    member_gamertag: row.get(2)?,
                    installation_id: row.get(3)?,
                    role: row.get(4)?,
                    presence_state: row.get(5)?,
                    presence_activity_text: row.get(6)?,
                    current_title_id_hex: row.get(7)?,
                    connection_state: row.get(8)?,
                    is_muted: row.get::<_, i64>(9)? != 0,
                    joined_at: row.get(10)?,
                    last_heartbeat_at: row.get(11)?,
                })
            })
            .map_err(|e| DomainError::Database(e.to_string()))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| DomainError::Database(e.to_string()))?);
        }
        Ok(out)
    }

    fn load_party_tx(
        conn: &rusqlite::Connection,
        party_id: &str,
    ) -> Result<Option<UniversalPartyRecord>, DomainError> {
        let party_opt = conn
            .query_row(
                "SELECT id, leader_installation_id, leader_xuid, leader_gamertag,
                        title_id_hex, game_title, max_members, joinable, status,
                        voice_transport_state, created_at, updated_at
                 FROM xbox_live_parties
                 WHERE id = ?1",
                params![party_id],
                |row| {
                    Ok(UniversalPartyRecord {
                        id: row.get(0)?,
                        leader_installation_id: row.get(1)?,
                        leader_xuid: row.get(2)?,
                        leader_gamertag: row.get(3)?,
                        title_id_hex: row.get(4)?,
                        game_title: row.get(5)?,
                        max_members: row.get(6)?,
                        joinable: row.get::<_, i64>(7)? != 0,
                        status: row.get(8)?,
                        voice_transport_state: row.get(9)?,
                        members: Vec::new(),
                        created_at: row.get(10)?,
                        updated_at: row.get(11)?,
                    })
                },
            )
            .optional()
            .map_err(|e| DomainError::Database(e.to_string()))?;
        match party_opt {
            Some(mut party) => {
                party.members = Self::load_party_members_tx(conn, &party.id)?;
                Ok(Some(party))
            }
            None => Ok(None),
        }
    }

    fn expire_stale_party_invites_tx(
        conn: &rusqlite::Connection,
        now: &str,
    ) -> Result<usize, DomainError> {
        let cutoff = (Utc::now() - ChronoDuration::seconds(PARTY_INVITE_TTL_SECS))
            .format("%Y-%m-%dT%H:%M:%SZ")
            .to_string();
        let updated = conn
            .execute(
                "UPDATE xbox_live_party_invites
                 SET status = 'expired', responded_at = COALESCE(responded_at, ?1)
                 WHERE status = 'pending' AND created_at < ?2",
                params![now, cutoff],
            )
            .map_err(|e| DomainError::Database(format!("expire party invites: {e}")))?;
        Ok(updated)
    }

    pub fn create_party(
        &self,
        input: &CreatePartyInput,
    ) -> Result<UniversalPartyRecord, DomainError> {
        let leader_xuid = validate_xbox_xuid(&input.leader_xuid)?;
        let title_id = match input.title_id_hex.as_deref() {
            Some(raw) if !raw.trim().is_empty() => Some(validate_xbox_title_id(raw)?),
            _ => None,
        };
        let max_members = input
            .max_members
            .unwrap_or(MAX_XBOX360_PARTY_MEMBERS as i64)
            .clamp(2, MAX_XBOX360_PARTY_MEMBERS as i64);
        let now = now_utc_rfc3339();
        let party_id = input
            .id
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        let game_title = if input.game_title.trim().is_empty() {
            "Dashboard Xbox 360 (Metro 17559)".to_string()
        } else {
            input.game_title.trim().to_string()
        };

        self.db.with_connection_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .map_err(|e| DomainError::Database(e.to_string()))?;

            // Remove leader from any previous active party cleanly and promote/close atomically.
            let prev_ids: Vec<String> = {
                let mut s = tx
                    .prepare(
                        "SELECT party_id FROM xbox_live_party_members
                         WHERE upper(member_xuid) = upper(?1)",
                    )
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                let rows = s
                    .query_map(params![leader_xuid], |row| row.get::<_, String>(0))
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                rows.filter_map(|r| r.ok()).collect()
            };
            for pid in prev_ids {
                tx.execute(
                    "DELETE FROM xbox_live_party_members
                     WHERE party_id = ?1 AND upper(member_xuid) = upper(?2)",
                    params![pid, leader_xuid],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
                let remaining = Self::load_party_members_tx(&tx, &pid)?;
                if remaining.is_empty() {
                    tx.execute(
                        "UPDATE xbox_live_parties
                         SET status = 'closed', joinable = 0, updated_at = ?1
                         WHERE id = ?2",
                        params![now, pid],
                    )
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                } else if let Some(old_party) = Self::load_party_tx(&tx, &pid)? {
                    if old_party.leader_xuid.eq_ignore_ascii_case(&leader_xuid) {
                        let next_leader = remaining
                            .iter()
                            .find(|m| m.connection_state == "connected")
                            .unwrap_or(&remaining[0]);
                        tx.execute(
                            "UPDATE xbox_live_party_members SET role = 'leader'
                             WHERE party_id = ?1 AND member_xuid = ?2",
                            params![pid, next_leader.member_xuid],
                        )
                        .map_err(|e| DomainError::Database(e.to_string()))?;
                        tx.execute(
                            "UPDATE xbox_live_parties
                             SET leader_installation_id = ?1, leader_xuid = ?2, leader_gamertag = ?3, updated_at = ?4
                             WHERE id = ?5",
                            params![
                                next_leader.installation_id,
                                next_leader.member_xuid,
                                next_leader.member_gamertag,
                                now,
                                pid,
                            ],
                        )
                        .map_err(|e| DomainError::Database(e.to_string()))?;
                    }
                }
            }

            tx.execute(
                "INSERT INTO xbox_live_parties (
                    id, leader_installation_id, leader_xuid, leader_gamertag,
                    title_id_hex, game_title, max_members, joinable, status,
                    voice_transport_state, created_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'open', 'unavailable_no_xhv', ?9, ?9)",
                params![
                    party_id,
                    input.leader_installation_id,
                    leader_xuid,
                    input.leader_gamertag,
                    title_id,
                    game_title,
                    max_members,
                    if input.joinable { 1 } else { 0 },
                    now,
                ],
            )
            .map_err(|e| DomainError::Database(format!("create party failed: {e}")))?;

            tx.execute(
                "INSERT INTO xbox_live_party_members (
                    party_id, member_xuid, member_gamertag, installation_id, role,
                    presence_state, presence_activity_text, current_title_id_hex,
                    connection_state, is_muted, joined_at, last_heartbeat_at
                 ) VALUES (?1, ?2, ?3, ?4, 'leader', 'in_party', ?5, ?6, 'connected', 0, ?7, ?7)",
                params![
                    party_id,
                    leader_xuid,
                    input.leader_gamertag,
                    input.leader_installation_id,
                    game_title,
                    title_id,
                    now,
                ],
            )
            .map_err(|e| DomainError::Database(format!("insert party leader failed: {e}")))?;

            let saved = Self::load_party_tx(&tx, &party_id)?
                .ok_or_else(|| DomainError::Database("party desapareceu após criação".into()))?;
            tx.commit()
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(saved)
        })
    }

    pub fn upsert_synced_party(
        &self,
        party: &UniversalPartyRecord,
    ) -> Result<UniversalPartyRecord, DomainError> {
        let leader_xuid = validate_xbox_xuid(&party.leader_xuid)?;
        let now = now_utc_rfc3339();
        let max_members = party.max_members.clamp(2, MAX_XBOX360_PARTY_MEMBERS as i64);
        let status = match party.status.as_str() {
            "open" | "in_game" | "closed" => party.status.as_str(),
            _ => "open",
        };
        let voice_state = match party.voice_transport_state.as_str() {
            "unavailable_no_xhv" | "lan_audio_experimental" => party.voice_transport_state.as_str(),
            _ => "unavailable_no_xhv",
        };
        let created_at = if party.created_at.ends_with('Z') && party.created_at.len() >= 20 {
            party.created_at.clone()
        } else {
            now.clone()
        };
        let incoming_updated_at = if party.updated_at.ends_with('Z') && party.updated_at.len() >= 20
        {
            party.updated_at.clone()
        } else {
            now.clone()
        };

        // Pre-validate all member XUIDs BEFORE opening the write transaction so a malformed
        // member entry never partially mutates or wipes existing party members.
        let mut validated_members = Vec::new();
        if status != "closed" {
            for m in party.members.iter().take(MAX_XBOX360_PARTY_MEMBERS) {
                let mx = validate_xbox_xuid(&m.member_xuid)?;
                let role = if m.role == "leader" {
                    "leader"
                } else {
                    "member"
                };
                let pres = match m.presence_state.as_str() {
                    "online" | "offline" | "playing" | "in_dashboard" | "away" | "busy"
                    | "in_party" => m.presence_state.as_str(),
                    _ => "online",
                };
                let conn_state = match m.connection_state.as_str() {
                    "connected" | "disconnected" => m.connection_state.as_str(),
                    _ => "connected",
                };
                let clean_title_id = m
                    .current_title_id_hex
                    .as_deref()
                    .and_then(|t| validate_xbox_title_id(t).ok());
                validated_members.push((
                    mx,
                    m.member_gamertag.as_str(),
                    m.installation_id.as_str(),
                    role,
                    pres,
                    m.presence_activity_text.as_str(),
                    clean_title_id,
                    conn_state,
                    if m.is_muted { 1i64 } else { 0i64 },
                    if m.joined_at.is_empty() {
                        now.as_str()
                    } else {
                        m.joined_at.as_str()
                    },
                    if m.last_heartbeat_at.is_empty() {
                        now.as_str()
                    } else {
                        m.last_heartbeat_at.as_str()
                    },
                ));
            }
        }

        self.db.with_connection_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .map_err(|e| DomainError::Database(e.to_string()))?;

            // Monotonic `updated_at` guard: ignore stale out-of-order LAN sync snapshots.
            let existing_updated_at: Option<String> = tx
                .query_row(
                    "SELECT updated_at FROM xbox_live_parties WHERE id = ?1",
                    params![party.id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|e| DomainError::Database(e.to_string()))?;
            if let Some(ref cur_ts) = existing_updated_at {
                if incoming_updated_at < *cur_ts {
                    let cur = Self::load_party_tx(&tx, &party.id)?
                        .ok_or_else(|| DomainError::Database("synced party missing".into()))?;
                    tx.commit()
                        .map_err(|e| DomainError::Database(e.to_string()))?;
                    return Ok(cur);
                }
            }

            tx.execute(
                "INSERT INTO xbox_live_parties (
                    id, leader_installation_id, leader_xuid, leader_gamertag,
                    title_id_hex, game_title, max_members, joinable, status,
                    voice_transport_state, created_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
                 ON CONFLICT(id) DO UPDATE SET
                    leader_installation_id = excluded.leader_installation_id,
                    leader_xuid = excluded.leader_xuid,
                    leader_gamertag = excluded.leader_gamertag,
                    title_id_hex = excluded.title_id_hex,
                    game_title = excluded.game_title,
                    max_members = excluded.max_members,
                    joinable = excluded.joinable,
                    status = excluded.status,
                    updated_at = excluded.updated_at",
                params![
                    party.id,
                    party.leader_installation_id,
                    leader_xuid,
                    party.leader_gamertag,
                    party.title_id_hex,
                    party.game_title,
                    max_members,
                    if party.joinable { 1 } else { 0 },
                    status,
                    voice_state,
                    created_at,
                    incoming_updated_at,
                ],
            )
            .map_err(|e| DomainError::Database(format!("upsert synced party: {e}")))?;

            tx.execute(
                "DELETE FROM xbox_live_party_members WHERE party_id = ?1",
                params![party.id],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;

            for (
                mx,
                member_gamertag,
                installation_id,
                role,
                pres,
                activity_text,
                clean_title_id,
                conn_state,
                is_muted,
                joined_at,
                last_heartbeat_at,
            ) in validated_members
            {
                tx.execute(
                    "INSERT INTO xbox_live_party_members (
                        party_id, member_xuid, member_gamertag, installation_id, role,
                        presence_state, presence_activity_text, current_title_id_hex,
                        connection_state, is_muted, joined_at, last_heartbeat_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                    params![
                        party.id,
                        mx,
                        member_gamertag,
                        installation_id,
                        role,
                        pres,
                        activity_text,
                        clean_title_id,
                        conn_state,
                        is_muted,
                        joined_at,
                        last_heartbeat_at,
                    ],
                )
                .map_err(|e| {
                    DomainError::Database(format!("insert synced party member: {e}"))
                })?;
            }

            let saved = Self::load_party_tx(&tx, &party.id)?
                .ok_or_else(|| DomainError::Database("synced party missing".into()))?;
            tx.commit()
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(saved)
        })
    }

    pub fn get_active_party_for_xuid(
        &self,
        xuid_raw: &str,
    ) -> Result<Option<UniversalPartyRecord>, DomainError> {
        let xuid = validate_xbox_xuid(xuid_raw)?;
        self.db.with_connection(|conn| {
            let pid: Option<String> = conn
                .query_row(
                    "SELECT p.id
                     FROM xbox_live_parties p
                     INNER JOIN xbox_live_party_members m ON m.party_id = p.id
                     WHERE m.member_xuid = ?1 AND p.status != 'closed'
                     ORDER BY p.updated_at DESC
                     LIMIT 1",
                    params![xuid],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|e| DomainError::Database(e.to_string()))?;
            match pid {
                Some(id) => Self::load_party_tx(conn, &id),
                None => Ok(None),
            }
        })
    }

    pub fn get_party_by_id(
        &self,
        party_id: &str,
    ) -> Result<Option<UniversalPartyRecord>, DomainError> {
        self.db
            .with_connection(|conn| Self::load_party_tx(conn, party_id))
    }

    pub fn list_open_parties(&self) -> Result<Vec<UniversalPartyRecord>, DomainError> {
        self.db.with_connection(|conn| {
            let ids: Vec<String> = {
                let mut stmt = conn
                    .prepare(
                        "SELECT id FROM xbox_live_parties
                         WHERE status != 'closed'
                         ORDER BY updated_at DESC LIMIT 20",
                    )
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                let rows = stmt
                    .query_map([], |row| row.get::<_, String>(0))
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                rows.filter_map(|r| r.ok()).collect()
            };
            let mut out = Vec::new();
            for id in ids {
                if let Some(p) = Self::load_party_tx(conn, &id)? {
                    out.push(p);
                }
            }
            Ok(out)
        })
    }

    pub fn join_party(
        &self,
        party_id: &str,
        member_xuid_raw: &str,
        member_gamertag: &str,
        installation_id: &str,
    ) -> Result<UniversalPartyRecord, PartyActionError> {
        let member_xuid = validate_xbox_xuid(member_xuid_raw)?;
        let now = now_utc_rfc3339();
        let inner: Result<UniversalPartyRecord, PartyActionError> =
            self.db.with_connection_mut(|conn| {
                let tx = conn
                    .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                    .map_err(|e| DomainError::Database(e.to_string()))?;

                Self::expire_stale_party_invites_tx(&tx, &now)?;

                let Some(party) = Self::load_party_tx(&tx, party_id)? else {
                    return Ok(Err(PartyActionError::Domain(DomainError::NotFound(format!(
                        "Party '{party_id}' não encontrada"
                    )))));
                };
                if party.status == "closed" {
                    return Ok(Err(PartyActionError::Domain(DomainError::Validation(
                        "Esta Party já foi encerrada".into(),
                    ))));
                }

                // Respect bidirectional block list between leader and joining player.
                let is_blocked: i64 = tx
                    .query_row(
                        "SELECT COUNT(*) FROM xbox_live_blocked_users b
                         INNER JOIN xbox_live_profiles p ON p.id = b.owner_profile_id
                         WHERE (upper(p.xuid) = upper(?1) AND upper(b.blocked_xuid) = upper(?2))
                            OR (upper(p.xuid) = upper(?2) AND upper(b.blocked_xuid) = upper(?1))",
                        params![party.leader_xuid, member_xuid],
                        |row| row.get(0),
                    )
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                if is_blocked > 0 {
                    return Ok(Err(PartyActionError::Forbidden(
                        "Não é possível entrar nesta Party devido às configurações de bloqueio"
                            .into(),
                    )));
                }

                let already = party
                    .members
                    .iter()
                    .any(|m| m.member_xuid.eq_ignore_ascii_case(&member_xuid));
                let is_leader = party.leader_xuid.eq_ignore_ascii_case(&member_xuid);

                // Enforce invite-only (`joinable == false`) for non-members.
                if !already && !is_leader && !party.joinable {
                    let has_invite: i64 = tx
                        .query_row(
                            "SELECT COUNT(*) FROM xbox_live_party_invites
                             WHERE party_id = ?1
                               AND upper(recipient_xuid) = upper(?2)
                               AND status IN ('pending', 'accepted')",
                            params![party_id, member_xuid],
                            |row| row.get(0),
                        )
                        .map_err(|e| DomainError::Database(e.to_string()))?;
                    if has_invite == 0 {
                        return Ok(Err(PartyActionError::Forbidden(
                            "Esta Party está fechada (entrada somente por convite)".into(),
                        )));
                    }
                }

                if !already && party.members.len() >= party.max_members as usize {
                    return Ok(Err(PartyActionError::Domain(DomainError::Validation(
                        format!(
                            "Party cheia (limite máximo histórico Xbox 360: {} jogadores)",
                            party.max_members
                        ),
                    ))));
                }

                // Cleanly leave any OTHER active party before joining this one
                let other_party_ids: Vec<String> = {
                    let mut stmt = tx
                        .prepare(
                            "SELECT party_id FROM xbox_live_party_members
                             WHERE upper(member_xuid) = upper(?1) AND party_id != ?2",
                        )
                        .map_err(|e| DomainError::Database(e.to_string()))?;
                    let rows = stmt
                        .query_map(params![member_xuid, party_id], |row| row.get::<_, String>(0))
                        .map_err(|e| DomainError::Database(e.to_string()))?;
                    rows.filter_map(|r| r.ok()).collect()
                };
                for old_pid in other_party_ids {
                    tx.execute(
                        "DELETE FROM xbox_live_party_members
                         WHERE party_id = ?1 AND upper(member_xuid) = upper(?2)",
                        params![old_pid, member_xuid],
                    )
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                    let remaining = Self::load_party_members_tx(&tx, &old_pid)?;
                    if remaining.is_empty() {
                        tx.execute(
                            "UPDATE xbox_live_parties SET status = 'closed', joinable = 0, updated_at = ?1 WHERE id = ?2",
                            params![now, old_pid],
                        )
                        .map_err(|e| DomainError::Database(e.to_string()))?;
                    } else if let Some(old_party) = Self::load_party_tx(&tx, &old_pid)? {
                        if old_party.leader_xuid.eq_ignore_ascii_case(&member_xuid) {
                            let next_leader = remaining
                                .iter()
                                .find(|m| m.connection_state == "connected")
                                .unwrap_or(&remaining[0]);
                            tx.execute(
                                "UPDATE xbox_live_party_members SET role = 'leader'
                                 WHERE party_id = ?1 AND member_xuid = ?2",
                                params![old_pid, next_leader.member_xuid],
                            )
                            .map_err(|e| DomainError::Database(e.to_string()))?;
                            tx.execute(
                                "UPDATE xbox_live_parties
                                 SET leader_installation_id = ?1, leader_xuid = ?2, leader_gamertag = ?3, updated_at = ?4
                                 WHERE id = ?5",
                                params![
                                    next_leader.installation_id,
                                    next_leader.member_xuid,
                                    next_leader.member_gamertag,
                                    now,
                                    old_pid,
                                ],
                            )
                            .map_err(|e| DomainError::Database(e.to_string()))?;
                        }
                    }
                }

                tx.execute(
                    "INSERT INTO xbox_live_party_members (
                        party_id, member_xuid, member_gamertag, installation_id, role,
                        presence_state, presence_activity_text, current_title_id_hex,
                        connection_state, is_muted, joined_at, last_heartbeat_at
                     ) VALUES (?1, ?2, ?3, ?4, 'member', 'in_party', ?5, ?6, 'connected', 0, ?7, ?7)
                     ON CONFLICT(party_id, member_xuid) DO UPDATE SET
                        member_gamertag = excluded.member_gamertag,
                        installation_id = excluded.installation_id,
                        presence_state = 'in_party',
                        connection_state = 'connected',
                        last_heartbeat_at = excluded.last_heartbeat_at",
                    params![
                        party_id,
                        member_xuid,
                        member_gamertag,
                        installation_id,
                        party.game_title,
                        party.title_id_hex,
                        now,
                    ],
                )
                .map_err(|e| DomainError::Database(format!("join party failed: {e}")))?;
                tx.execute(
                    "UPDATE xbox_live_parties SET updated_at = ?1 WHERE id = ?2",
                    params![now, party_id],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;

                let saved = Self::load_party_tx(&tx, party_id)?.ok_or_else(|| {
                    DomainError::Database("party não encontrada após entrada".into())
                })?;
                tx.commit()
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                Ok(Ok(saved))
            })?;
        inner
    }

    pub fn leave_party(
        &self,
        party_id: &str,
        member_xuid_raw: &str,
    ) -> Result<UniversalPartyRecord, DomainError> {
        let member_xuid = validate_xbox_xuid(member_xuid_raw)?;
        let now = now_utc_rfc3339();
        self.db.with_connection_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .map_err(|e| DomainError::Database(e.to_string()))?;

            let party = Self::load_party_tx(&tx, party_id)?.ok_or_else(|| {
                DomainError::NotFound(format!("Party '{party_id}' não encontrada"))
            })?;
            tx.execute(
                "DELETE FROM xbox_live_party_members
                 WHERE party_id = ?1 AND upper(member_xuid) = upper(?2)",
                params![party_id, member_xuid],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;

            let remaining = Self::load_party_members_tx(&tx, party_id)?;
            if remaining.is_empty() {
                tx.execute(
                    "UPDATE xbox_live_parties
                     SET status = 'closed', joinable = 0, updated_at = ?1
                     WHERE id = ?2",
                    params![now, party_id],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            } else if party.leader_xuid.eq_ignore_ascii_case(&member_xuid) {
                let next_leader = remaining
                    .iter()
                    .find(|m| m.connection_state == "connected")
                    .unwrap_or(&remaining[0]);
                tx.execute(
                    "UPDATE xbox_live_party_members SET role = 'leader'
                     WHERE party_id = ?1 AND member_xuid = ?2",
                    params![party_id, next_leader.member_xuid],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
                tx.execute(
                    "UPDATE xbox_live_parties
                     SET leader_installation_id = ?1, leader_xuid = ?2, leader_gamertag = ?3, updated_at = ?4
                     WHERE id = ?5",
                    params![
                        next_leader.installation_id,
                        next_leader.member_xuid,
                        next_leader.member_gamertag,
                        now,
                        party_id,
                    ],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            } else {
                tx.execute(
                    "UPDATE xbox_live_parties SET updated_at = ?1 WHERE id = ?2",
                    params![now, party_id],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            }

            let saved = Self::load_party_tx(&tx, party_id)?
                .ok_or_else(|| DomainError::Database("party não encontrada após saída".into()))?;
            tx.commit()
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(saved)
        })
    }

    pub fn kick_party_member(
        &self,
        party_id: &str,
        requester_xuid_raw: &str,
        target_xuid_raw: &str,
    ) -> Result<UniversalPartyRecord, PartyActionError> {
        let requester_xuid = validate_xbox_xuid(requester_xuid_raw)?;
        let target_xuid = validate_xbox_xuid(target_xuid_raw)?;
        let now = now_utc_rfc3339();
        let inner: Result<UniversalPartyRecord, PartyActionError> =
            self.db.with_connection_mut(|conn| {
                let tx = conn
                    .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                    .map_err(|e| DomainError::Database(e.to_string()))?;

                let Some(party) = Self::load_party_tx(&tx, party_id)? else {
                    return Ok(Err(PartyActionError::Domain(DomainError::NotFound(format!(
                        "Party '{party_id}' não encontrada"
                    )))));
                };
                if party.status == "closed" {
                    return Ok(Err(PartyActionError::Domain(DomainError::Validation(
                        "Esta Party já foi encerrada".into(),
                    ))));
                }
                if !party.leader_xuid.eq_ignore_ascii_case(&requester_xuid) {
                    return Ok(Err(PartyActionError::NotLeader(
                        "Apenas o líder da Party pode remover participantes".into(),
                    )));
                }
                let target_is_member = party
                    .members
                    .iter()
                    .any(|m| m.member_xuid.eq_ignore_ascii_case(&target_xuid));
                if !target_is_member {
                    return Ok(Err(PartyActionError::Domain(DomainError::NotFound(
                        "Jogador alvo não pertence a esta Party".into(),
                    ))));
                }

                tx.execute(
                    "DELETE FROM xbox_live_party_members
                     WHERE party_id = ?1 AND upper(member_xuid) = upper(?2)",
                    params![party_id, target_xuid],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;

                let remaining = Self::load_party_members_tx(&tx, party_id)?;
                if remaining.is_empty() {
                    tx.execute(
                        "UPDATE xbox_live_parties
                         SET status = 'closed', joinable = 0, updated_at = ?1
                         WHERE id = ?2",
                        params![now, party_id],
                    )
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                } else if party.leader_xuid.eq_ignore_ascii_case(&target_xuid) {
                    let next_leader = remaining
                        .iter()
                        .find(|m| m.connection_state == "connected")
                        .unwrap_or(&remaining[0]);
                    tx.execute(
                        "UPDATE xbox_live_party_members SET role = 'leader'
                         WHERE party_id = ?1 AND member_xuid = ?2",
                        params![party_id, next_leader.member_xuid],
                    )
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                    tx.execute(
                        "UPDATE xbox_live_parties
                         SET leader_installation_id = ?1, leader_xuid = ?2, leader_gamertag = ?3, updated_at = ?4
                         WHERE id = ?5",
                        params![
                            next_leader.installation_id,
                            next_leader.member_xuid,
                            next_leader.member_gamertag,
                            now,
                            party_id,
                        ],
                    )
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                } else {
                    tx.execute(
                        "UPDATE xbox_live_parties SET updated_at = ?1 WHERE id = ?2",
                        params![now, party_id],
                    )
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                }

                let saved = Self::load_party_tx(&tx, party_id)?
                    .ok_or_else(|| DomainError::Database("party não encontrada após remoção".into()))?;
                tx.commit()
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                Ok(Ok(saved))
            })?;
        inner
    }

    pub fn transfer_party_leader(
        &self,
        party_id: &str,
        requester_xuid_raw: &str,
        new_leader_xuid_raw: &str,
    ) -> Result<UniversalPartyRecord, PartyActionError> {
        let requester_xuid = validate_xbox_xuid(requester_xuid_raw)?;
        let new_leader_xuid = validate_xbox_xuid(new_leader_xuid_raw)?;
        let now = now_utc_rfc3339();
        let inner: Result<UniversalPartyRecord, PartyActionError> =
            self.db.with_connection_mut(|conn| {
                let tx = conn
                    .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                    .map_err(|e| DomainError::Database(e.to_string()))?;

                let Some(party) = Self::load_party_tx(&tx, party_id)? else {
                    return Ok(Err(PartyActionError::Domain(DomainError::NotFound(format!(
                        "Party '{party_id}' não encontrada"
                    )))));
                };
                if party.status == "closed" {
                    return Ok(Err(PartyActionError::Domain(DomainError::Validation(
                        "Esta Party já foi encerrada".into(),
                    ))));
                }
                if !party.leader_xuid.eq_ignore_ascii_case(&requester_xuid) {
                    return Ok(Err(PartyActionError::NotLeader(
                        "Apenas o líder atual pode transferir a liderança da Party".into(),
                    )));
                }
                let Some(target) = party
                    .members
                    .iter()
                    .find(|m| m.member_xuid.eq_ignore_ascii_case(&new_leader_xuid))
                else {
                    return Ok(Err(PartyActionError::Domain(DomainError::NotFound(
                        "Jogador alvo não pertence a esta Party".into(),
                    ))));
                };

                tx.execute(
                    "UPDATE xbox_live_party_members SET role = 'member' WHERE party_id = ?1",
                    params![party_id],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
                tx.execute(
                    "UPDATE xbox_live_party_members SET role = 'leader'
                     WHERE party_id = ?1 AND member_xuid = ?2",
                    params![party_id, target.member_xuid],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
                tx.execute(
                    "UPDATE xbox_live_parties
                     SET leader_installation_id = ?1, leader_xuid = ?2, leader_gamertag = ?3, updated_at = ?4
                     WHERE id = ?5",
                    params![
                        target.installation_id,
                        target.member_xuid,
                        target.member_gamertag,
                        now,
                        party_id,
                    ],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;

                let saved = Self::load_party_tx(&tx, party_id)?
                    .ok_or_else(|| DomainError::Database("party sumiu na transferência".into()))?;
                tx.commit()
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                Ok(Ok(saved))
            })?;
        inner
    }

    /// Host-only explicit dissolve of a Party.
    /// Rejects non-leaders with `PartyDisbandError::NotLeader`, marks the party closed,
    /// removes all members, expires pending invites, and persists a `party_disband`
    /// native notification for every member who was in the Party.
    pub fn disband_party(
        &self,
        party_id: &str,
        requester_xuid_raw: &str,
    ) -> Result<(UniversalPartyRecord, Vec<UniversalPartyMemberRecord>), PartyDisbandError> {
        let requester_xuid = validate_xbox_xuid(requester_xuid_raw)?;
        let now = now_utc_rfc3339();
        let inner: Result<(UniversalPartyRecord, Vec<UniversalPartyMemberRecord>), PartyDisbandError> =
            self.db.with_connection_mut(|conn| {
                let tx = conn
                    .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                    .map_err(|e| DomainError::Database(e.to_string()))?;

                let party = Self::load_party_tx(&tx, party_id)?.ok_or_else(|| {
                    DomainError::NotFound(format!("Party '{party_id}' não encontrada"))
                })?;
                if party.status == "closed" {
                    return Err(DomainError::Validation(
                        "Esta Party já foi encerrada.".into(),
                    ));
                }
                if !party.leader_xuid.eq_ignore_ascii_case(&requester_xuid) {
                    return Ok(Err(PartyDisbandError::NotLeader(
                        "Apenas o líder do Grupo pode encerrar o Grupo.".into(),
                    )));
                }

                let prior_members = party.members.clone();
                let leader_gt = party.leader_gamertag.clone();

                tx.execute(
                    "UPDATE xbox_live_parties
                     SET status = 'closed', joinable = 0, updated_at = ?1
                     WHERE id = ?2",
                    params![now, party_id],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
                tx.execute(
                    "DELETE FROM xbox_live_party_members WHERE party_id = ?1",
                    params![party_id],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
                tx.execute(
                    "UPDATE xbox_live_party_invites
                     SET status = 'expired', responded_at = ?1
                     WHERE party_id = ?2 AND status = 'pending'",
                    params![now, party_id],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;

                let text = format!("O Grupo foi encerrado por {leader_gt}");
                for m in &prior_members {
                    Self::insert_notification_tx(
                        &tx,
                        &RecordNotificationInput {
                            recipient_xuid: m.member_xuid.clone(),
                            category: "party_disband".to_string(),
                            notify_type: 3,
                            text: text.clone(),
                            party_id: Some(party_id.to_string()),
                            actor_xuid: Some(requester_xuid.clone()),
                            actor_gamertag: leader_gt.clone(),
                        },
                        &now,
                    )?;
                }

                let disbanded = Self::load_party_tx(&tx, party_id)?
                    .ok_or_else(|| DomainError::Database("party sumiu ao encerrar".into()))?;
                tx.commit()
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                Ok(Ok((disbanded, prior_members)))
            })?;
        inner
    }

    /// Applies a signed LAN party disband broadcast from a paired peer host.
    pub fn apply_remote_party_disband(
        &self,
        party_id: &str,
        leader_xuid_raw: &str,
        leader_gamertag: &str,
    ) -> Result<usize, DomainError> {
        let leader_xuid = validate_xbox_xuid(leader_xuid_raw).ok();
        let now = now_utc_rfc3339();
        self.db.with_connection_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let Some(party) = Self::load_party_tx(&tx, party_id)? else {
                tx.commit()
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                return Ok(0);
            };
            let prior_members = party.members.clone();
            let actor_gt = if leader_gamertag.trim().is_empty() {
                party.leader_gamertag.clone()
            } else {
                leader_gamertag.trim().to_string()
            };

            tx.execute(
                "UPDATE xbox_live_parties
                 SET status = 'closed', joinable = 0, updated_at = ?1
                 WHERE id = ?2",
                params![now, party_id],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;
            tx.execute(
                "DELETE FROM xbox_live_party_members WHERE party_id = ?1",
                params![party_id],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;
            tx.execute(
                "UPDATE xbox_live_party_invites
                 SET status = 'expired', responded_at = ?1
                 WHERE party_id = ?2 AND status = 'pending'",
                params![now, party_id],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;

            let text = format!("O Grupo foi encerrado por {actor_gt}");
            let mut notified = 0usize;
            for m in &prior_members {
                Self::insert_notification_tx(
                    &tx,
                    &RecordNotificationInput {
                        recipient_xuid: m.member_xuid.clone(),
                        category: "party_disband".to_string(),
                        notify_type: 3,
                        text: text.clone(),
                        party_id: Some(party_id.to_string()),
                        actor_xuid: leader_xuid.clone(),
                        actor_gamertag: actor_gt.clone(),
                    },
                    &now,
                )?;
                notified += 1;
            }
            tx.commit()
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(notified)
        })
    }

    /// Updates a party member's heartbeat timestamp, connection state (`connected` | `disconnected`),
    /// and optional rich presence fields (`presenceState`, `presenceActivityText`, `currentTitleIdHex`).
    #[allow(clippy::too_many_arguments)]
    pub fn heartbeat_party_member(
        &self,
        party_id: &str,
        member_xuid_raw: &str,
        presence_state: Option<&str>,
        presence_activity_text: Option<&str>,
        current_title_id_hex: Option<&str>,
        disconnect: bool,
    ) -> Result<UniversalPartyRecord, DomainError> {
        let member_xuid = validate_xbox_xuid(member_xuid_raw)?;
        let clean_title = match current_title_id_hex {
            Some(t) if !t.trim().is_empty() => Some(validate_xbox_title_id(t)?),
            _ => None,
        };
        let clean_presence = presence_state.map(|raw| match raw.trim() {
            "online" | "offline" | "playing" | "in_dashboard" | "away" | "busy" | "in_party" => {
                raw.trim()
            }
            "in_game" => "playing",
            _ => "in_party",
        });
        let conn_state = if disconnect {
            "disconnected"
        } else {
            "connected"
        };
        let eff_presence = if disconnect {
            Some("offline")
        } else {
            clean_presence
        };
        let now = now_utc_rfc3339();

        self.db.with_connection(|conn| {
            let updated = conn
                .execute(
                    "UPDATE xbox_live_party_members
                     SET connection_state = ?1,
                         presence_state = COALESCE(?2, presence_state),
                         presence_activity_text = COALESCE(?3, presence_activity_text),
                         current_title_id_hex = COALESCE(?4, current_title_id_hex),
                         last_heartbeat_at = ?5
                     WHERE party_id = ?6 AND upper(member_xuid) = upper(?7)",
                    params![
                        conn_state,
                        eff_presence,
                        presence_activity_text.map(str::trim),
                        clean_title,
                        now,
                        party_id,
                        member_xuid,
                    ],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            if updated == 0 {
                return Err(DomainError::NotFound(format!(
                    "Membro '{member_xuid}' não encontrado na Party '{party_id}'"
                )));
            }
            let _ = conn.execute(
                "UPDATE xbox_live_parties SET updated_at = ?1 WHERE id = ?2",
                params![now, party_id],
            );
            Self::load_party_tx(conn, party_id)?
                .ok_or_else(|| DomainError::NotFound(format!("Party '{party_id}' não encontrada")))
        })
    }

    /// Refreshes `last_heartbeat_at` (`lastSeenAt`), `connection_state = 'connected'`, and optional
    /// presence metadata for `member_xuid` across any open Party they currently belong to.
    pub fn touch_member_heartbeat_and_presence(
        &self,
        member_xuid_raw: &str,
        presence_state: Option<&str>,
        activity_text: Option<&str>,
        title_id_hex: Option<&str>,
    ) -> Result<usize, DomainError> {
        let member_xuid = validate_xbox_xuid(member_xuid_raw)?;
        let clean_title = title_id_hex
            .filter(|t| !t.trim().is_empty())
            .and_then(|t| validate_xbox_title_id(t).ok());
        let clean_presence = presence_state.map(|raw| match raw.trim() {
            "online" | "offline" | "playing" | "in_dashboard" | "away" | "busy" | "in_party" => {
                raw.trim()
            }
            "in_game" => "playing",
            _ => "in_party",
        });
        let now = now_utc_rfc3339();
        self.db.with_connection(|conn| {
            let n = conn
                .execute(
                    "UPDATE xbox_live_party_members
                     SET connection_state = 'connected',
                         presence_state = COALESCE(?1, presence_state),
                         presence_activity_text = COALESCE(?2, presence_activity_text),
                         current_title_id_hex = COALESCE(?3, current_title_id_hex),
                         last_heartbeat_at = ?4
                     WHERE upper(member_xuid) = upper(?5)
                       AND party_id IN (SELECT id FROM xbox_live_parties WHERE status != 'closed')",
                    params![
                        clean_presence,
                        activity_text.map(str::trim),
                        clean_title,
                        now,
                        member_xuid,
                    ],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(n)
        })
    }

    /// Marks stale party members as `disconnected` after `disconnect_after_secs` and cleanly prunes
    /// dead members past `prune_after_secs` (promoting next connected member if leader is pruned,
    /// or closing party if empty). If `exclude_installation_id` is `Some(inst)`, members from the
    /// local installation are exempted from passive timeout sweeps.
    pub fn sweep_stale_party_members(
        &self,
        party_id: &str,
        exclude_installation_id: Option<&str>,
        disconnect_after_secs: i64,
        prune_after_secs: i64,
    ) -> Result<(usize, usize), DomainError> {
        let now_dt = Utc::now();
        let now = now_dt.format("%Y-%m-%dT%H:%M:%SZ").to_string();
        let disconnect_cutoff = (now_dt - ChronoDuration::seconds(disconnect_after_secs.max(1)))
            .format("%Y-%m-%dT%H:%M:%SZ")
            .to_string();
        let prune_cutoff = (now_dt - ChronoDuration::seconds(prune_after_secs.max(disconnect_after_secs.max(1))))
            .format("%Y-%m-%dT%H:%M:%SZ")
            .to_string();

        self.db.with_connection_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let Some(party) = Self::load_party_tx(&tx, party_id)? else {
                tx.commit()
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                return Ok((0, 0));
            };
            if party.status == "closed" {
                tx.commit()
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                return Ok((0, 0));
            }

            let marked_disconnected = tx
                .execute(
                    "UPDATE xbox_live_party_members
                     SET connection_state = 'disconnected', presence_state = 'offline'
                     WHERE party_id = ?1
                       AND connection_state != 'disconnected'
                       AND last_heartbeat_at < ?2
                       AND (?3 IS NULL OR installation_id != ?3)",
                    params![party_id, disconnect_cutoff, exclude_installation_id],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;

            let pruned_xuids: Vec<String> = {
                let mut stmt = tx
                    .prepare(
                        "SELECT member_xuid FROM xbox_live_party_members
                         WHERE party_id = ?1
                           AND last_heartbeat_at < ?2
                           AND (?3 IS NULL OR installation_id != ?3)",
                    )
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                let rows = stmt
                    .query_map(
                        params![party_id, prune_cutoff, exclude_installation_id],
                        |row| row.get::<_, String>(0),
                    )
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                rows.filter_map(|r| r.ok()).collect()
            };

            let pruned_count = pruned_xuids.len();
            if pruned_count > 0 {
                let leader_pruned = pruned_xuids
                    .iter()
                    .any(|x| x.eq_ignore_ascii_case(&party.leader_xuid));
                for mx in &pruned_xuids {
                    let _ = tx.execute(
                        "DELETE FROM xbox_live_party_members WHERE party_id = ?1 AND member_xuid = ?2",
                        params![party_id, mx],
                    );
                }
                let remaining = Self::load_party_members_tx(&tx, party_id)?;
                if remaining.is_empty() {
                    let _ = tx.execute(
                        "UPDATE xbox_live_parties SET status = 'closed', joinable = 0, updated_at = ?1 WHERE id = ?2",
                        params![now, party_id],
                    );
                } else if leader_pruned {
                    let next_leader = remaining
                        .iter()
                        .find(|m| m.connection_state == "connected")
                        .unwrap_or(&remaining[0]);
                    let _ = tx.execute(
                        "UPDATE xbox_live_party_members SET role = 'leader'
                         WHERE party_id = ?1 AND member_xuid = ?2",
                        params![party_id, next_leader.member_xuid],
                    );
                    let _ = tx.execute(
                        "UPDATE xbox_live_parties
                         SET leader_installation_id = ?1, leader_xuid = ?2, leader_gamertag = ?3, updated_at = ?4
                         WHERE id = ?5",
                        params![
                            next_leader.installation_id,
                            next_leader.member_xuid,
                            next_leader.member_gamertag,
                            now,
                            party_id,
                        ],
                    );
                }
            }

            tx.commit()
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok((marked_disconnected, pruned_count))
        })
    }

    // -------------------------------------------------------------------------
    // Native Persisted Notifications (`xbox_live_notifications`)
    // -------------------------------------------------------------------------

    fn insert_notification_tx(
        conn: &rusqlite::Connection,
        input: &RecordNotificationInput,
        created_at: &str,
    ) -> Result<XboxLiveNotificationRecord, DomainError> {
        let recipient_xuid = validate_xbox_xuid(&input.recipient_xuid)?;
        let actor_xuid = match input.actor_xuid.as_deref() {
            Some(raw) if !raw.trim().is_empty() => Some(validate_xbox_xuid(raw)?),
            _ => None,
        };
        let category = match input.category.as_str() {
            "party_invite"
            | "party_join"
            | "party_leave"
            | "party_kick"
            | "party_leader_transfer"
            | "party_disband"
            | "game_invite"
            | "session_join"
            | "session_leave"
            | "system"
            | "friend_online"
            | "friend_request"
            | "message" => input.category.as_str(),
            _ => "system",
        };
        let id = Uuid::new_v4().to_string();
        let notify_type = input.notify_type.max(0);
        conn.execute(
            "INSERT INTO xbox_live_notifications (
                id, recipient_xuid, category, notify_type, text, party_id,
                actor_xuid, actor_gamertag, is_read, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0, ?9)",
            params![
                id,
                recipient_xuid,
                category,
                notify_type,
                input.text.trim(),
                input.party_id,
                actor_xuid,
                input.actor_gamertag.trim(),
                created_at,
            ],
        )
        .map_err(|e| DomainError::Database(format!("insert xbox_live_notifications: {e}")))?;

        Ok(XboxLiveNotificationRecord {
            id,
            recipient_xuid,
            category: category.to_string(),
            notify_type,
            text: input.text.trim().to_string(),
            party_id: input.party_id.clone(),
            actor_xuid,
            actor_gamertag: input.actor_gamertag.trim().to_string(),
            is_read: false,
            created_at: created_at.to_string(),
        })
    }

    pub fn record_notification(
        &self,
        input: &RecordNotificationInput,
    ) -> Result<XboxLiveNotificationRecord, DomainError> {
        let now = now_utc_rfc3339();
        self.db
            .with_connection(|conn| Self::insert_notification_tx(conn, input, &now))
    }

    pub fn list_notifications_for_xuid(
        &self,
        recipient_xuid_raw: &str,
        limit: usize,
    ) -> Result<Vec<XboxLiveNotificationRecord>, DomainError> {
        let xuid = validate_xbox_xuid(recipient_xuid_raw)?;
        let cap = limit.clamp(1, 100) as i64;
        self.db.with_connection(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, recipient_xuid, category, notify_type, text, party_id,
                            actor_xuid, actor_gamertag, is_read, created_at
                     FROM xbox_live_notifications
                     WHERE upper(recipient_xuid) = upper(?1)
                     ORDER BY created_at DESC, rowid DESC
                     LIMIT ?2",
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let rows = stmt
                .query_map(params![xuid, cap], |row| {
                    Ok(XboxLiveNotificationRecord {
                        id: row.get(0)?,
                        recipient_xuid: row.get(1)?,
                        category: row.get(2)?,
                        notify_type: row.get(3)?,
                        text: row.get(4)?,
                        party_id: row.get(5)?,
                        actor_xuid: row.get(6)?,
                        actor_gamertag: row.get(7)?,
                        is_read: row.get::<_, i64>(8)? != 0,
                        created_at: row.get(9)?,
                    })
                })
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r.map_err(|e| DomainError::Database(e.to_string()))?);
            }
            Ok(out)
        })
    }

    pub fn mark_notification_read(&self, notification_id: &str) -> Result<bool, DomainError> {
        self.db.with_connection(|conn| {
            let updated = conn
                .execute(
                    "UPDATE xbox_live_notifications SET is_read = 1 WHERE id = ?1",
                    params![notification_id],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(updated > 0)
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_party_invite(
        &self,
        id: Option<&str>,
        party_id: &str,
        direction: &str,
        local_profile_id: &str,
        peer_installation_id: &str,
        sender_xuid: &str,
        sender_gamertag: &str,
        recipient_xuid: &str,
        recipient_gamertag: &str,
        message: &str,
    ) -> Result<UniversalPartyInviteRecord, DomainError> {
        let inv_id = id
            .filter(|s| !s.trim().is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        let dir = if direction == "incoming" {
            "incoming"
        } else {
            "outgoing"
        };
        let now = now_utc_rfc3339();
        self.db.with_connection(|conn| {
            conn.execute(
                "INSERT INTO xbox_live_party_invites (
                    id, party_id, direction, local_profile_id, peer_installation_id,
                    sender_xuid, sender_gamertag, recipient_xuid, recipient_gamertag,
                    message, status, created_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 'pending', ?11)
                 ON CONFLICT(id) DO UPDATE SET status = excluded.status",
                params![
                    inv_id,
                    party_id,
                    dir,
                    local_profile_id,
                    peer_installation_id,
                    sender_xuid,
                    sender_gamertag,
                    recipient_xuid,
                    recipient_gamertag,
                    message,
                    now,
                ],
            )
            .map_err(|e| DomainError::Database(format!("record party invite: {e}")))?;

            Ok(UniversalPartyInviteRecord {
                id: inv_id,
                party_id: party_id.to_string(),
                direction: dir.to_string(),
                local_profile_id: local_profile_id.to_string(),
                peer_installation_id: peer_installation_id.to_string(),
                sender_xuid: sender_xuid.to_string(),
                sender_gamertag: sender_gamertag.to_string(),
                recipient_xuid: recipient_xuid.to_string(),
                recipient_gamertag: recipient_gamertag.to_string(),
                message: message.to_string(),
                status: "pending".to_string(),
                created_at: now,
                responded_at: None,
            })
        })
    }

    pub fn list_party_invites(
        &self,
        local_profile_id: &str,
    ) -> Result<Vec<UniversalPartyInviteRecord>, DomainError> {
        let now = now_utc_rfc3339();
        self.db.with_connection(|conn| {
            Self::expire_stale_party_invites_tx(conn, &now)?;
            let mut stmt = conn
                .prepare(
                    "SELECT id, party_id, direction, local_profile_id, peer_installation_id,
                            sender_xuid, sender_gamertag, recipient_xuid, recipient_gamertag,
                            message, status, created_at, responded_at
                     FROM xbox_live_party_invites
                     WHERE local_profile_id = ?1
                     ORDER BY created_at DESC LIMIT 30",
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let rows = stmt
                .query_map(params![local_profile_id], |row| {
                    Ok(UniversalPartyInviteRecord {
                        id: row.get(0)?,
                        party_id: row.get(1)?,
                        direction: row.get(2)?,
                        local_profile_id: row.get(3)?,
                        peer_installation_id: row.get(4)?,
                        sender_xuid: row.get(5)?,
                        sender_gamertag: row.get(6)?,
                        recipient_xuid: row.get(7)?,
                        recipient_gamertag: row.get(8)?,
                        message: row.get(9)?,
                        status: row.get(10)?,
                        created_at: row.get(11)?,
                        responded_at: row.get(12)?,
                    })
                })
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r.map_err(|e| DomainError::Database(e.to_string()))?);
            }
            Ok(out)
        })
    }

    pub fn respond_party_invite(
        &self,
        invite_id: &str,
        actor_profile_id: &str,
        actor_xuid_raw: &str,
        accept: bool,
    ) -> Result<UniversalPartyInviteRecord, PartyActionError> {
        let actor_xuid = validate_xbox_xuid(actor_xuid_raw)?;
        let now = now_utc_rfc3339();
        let status = if accept { "accepted" } else { "declined" };
        let inner: Result<UniversalPartyInviteRecord, PartyActionError> =
            self.db.with_connection_mut(|conn| {
                let tx = conn
                    .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                    .map_err(|e| DomainError::Database(e.to_string()))?;

                Self::expire_stale_party_invites_tx(&tx, &now)?;

                let Some(mut invite) = tx
                    .query_row(
                        "SELECT id, party_id, direction, local_profile_id, peer_installation_id,
                                sender_xuid, sender_gamertag, recipient_xuid, recipient_gamertag,
                                message, status, created_at, responded_at
                         FROM xbox_live_party_invites
                         WHERE id = ?1",
                        params![invite_id],
                        |row| {
                            Ok(UniversalPartyInviteRecord {
                                id: row.get(0)?,
                                party_id: row.get(1)?,
                                direction: row.get(2)?,
                                local_profile_id: row.get(3)?,
                                peer_installation_id: row.get(4)?,
                                sender_xuid: row.get(5)?,
                                sender_gamertag: row.get(6)?,
                                recipient_xuid: row.get(7)?,
                                recipient_gamertag: row.get(8)?,
                                message: row.get(9)?,
                                status: row.get(10)?,
                                created_at: row.get(11)?,
                                responded_at: row.get(12)?,
                            })
                        },
                    )
                    .optional()
                    .map_err(|e| DomainError::Database(e.to_string()))?
                else {
                    return Ok(Err(PartyActionError::Domain(DomainError::NotFound(format!(
                        "convite de Party '{invite_id}' não encontrado"
                    )))));
                };

                // Enforce invite ownership BEFORE status check (prevents IDOR & status oracle).
                let is_recipient = invite.direction == "incoming"
                    && (invite.local_profile_id == actor_profile_id
                        || invite.recipient_xuid.eq_ignore_ascii_case(&actor_xuid));
                if !is_recipient {
                    return Ok(Err(PartyActionError::Forbidden(
                        "Apenas o destinatário do convite de Party pode responder".into(),
                    )));
                }

                if invite.status != "pending" {
                    return Ok(Err(PartyActionError::Conflict(format!(
                        "Convite de Party não está mais pendente (estado atual: {})",
                        invite.status
                    ))));
                }

                tx.execute(
                    "UPDATE xbox_live_party_invites
                     SET status = ?1, responded_at = ?2
                     WHERE id = ?3",
                    params![status, now, invite_id],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;

                invite.status = status.to_string();
                invite.responded_at = Some(now);
                tx.commit()
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                Ok(Ok(invite))
            })?;
        inner
    }

    // -------------------------------------------------------------------------
    // Beacons & Activity Feed (Independent replacement for Guide.Beacons.xex)
    // -------------------------------------------------------------------------

    pub fn record_beacon_or_activity(
        &self,
        input: &RecordBeaconActivityInput,
    ) -> Result<BeaconActivityRecord, DomainError> {
        let author_xuid = validate_xbox_xuid(&input.author_xuid)?;
        let title_id = match input.title_id_hex.as_deref() {
            Some(raw) if !raw.trim().is_empty() => Some(validate_xbox_title_id(raw)?),
            _ => None,
        };
        let kind = match input.kind.as_str() {
            "beacon" | "achievement" | "avatar_updated" | "session_started" | "party_created"
            | "friend_added" => input.kind.as_str(),
            _ => "beacon",
        };
        let now = now_utc_rfc3339();
        let id = input
            .id
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| Uuid::new_v4().to_string());

        self.db.with_connection(|conn| {
            if kind == "beacon" {
                // Only one active beacon per author/title at a time.
                let _ = conn.execute(
                    "UPDATE xbox_live_beacons_activity SET is_active = 0
                     WHERE author_xuid = ?1 AND kind = 'beacon' AND is_active = 1",
                    params![author_xuid],
                );
            }
            conn.execute(
                "INSERT INTO xbox_live_beacons_activity (
                    id, profile_id, author_xuid, author_gamertag, installation_id,
                    kind, title_id_hex, title_name, message, is_active, created_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 1, ?10)
                 ON CONFLICT(id) DO UPDATE SET
                    message = excluded.message,
                    title_name = excluded.title_name,
                    is_active = excluded.is_active",
                params![
                    id,
                    input.profile_id,
                    author_xuid,
                    input.author_gamertag,
                    input.installation_id,
                    kind,
                    title_id,
                    input.title_name,
                    input.message,
                    now,
                ],
            )
            .map_err(|e| DomainError::Database(format!("record beacon/activity: {e}")))?;

            Ok(BeaconActivityRecord {
                id,
                profile_id: input.profile_id.clone(),
                author_xuid,
                author_gamertag: input.author_gamertag.clone(),
                installation_id: input.installation_id.clone(),
                kind: kind.to_string(),
                title_id_hex: title_id,
                title_name: input.title_name.clone(),
                message: input.message.clone(),
                is_active: true,
                created_at: now,
                expires_at: None,
            })
        })
    }

    pub fn clear_active_beacons(&self, author_xuid_raw: &str) -> Result<usize, DomainError> {
        let author_xuid = validate_xbox_xuid(author_xuid_raw)?;
        self.db.with_connection(|conn| {
            conn.execute(
                "UPDATE xbox_live_beacons_activity SET is_active = 0
                 WHERE author_xuid = ?1 AND kind = 'beacon' AND is_active = 1",
                params![author_xuid],
            )
            .map_err(|e| DomainError::Database(e.to_string()))
        })
    }

    pub fn list_beacons_and_activity(
        &self,
        limit: i64,
    ) -> Result<Vec<BeaconActivityRecord>, DomainError> {
        let lim = limit.clamp(1, 100);
        self.db.with_connection(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, profile_id, author_xuid, author_gamertag, installation_id,
                            kind, title_id_hex, title_name, message, is_active, created_at, expires_at
                     FROM xbox_live_beacons_activity
                     WHERE is_active = 1
                     ORDER BY created_at DESC LIMIT ?1",
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let rows = stmt
                .query_map(params![lim], |row| {
                    Ok(BeaconActivityRecord {
                        id: row.get(0)?,
                        profile_id: row.get(1)?,
                        author_xuid: row.get(2)?,
                        author_gamertag: row.get(3)?,
                        installation_id: row.get(4)?,
                        kind: row.get(5)?,
                        title_id_hex: row.get(6)?,
                        title_name: row.get(7)?,
                        message: row.get(8)?,
                        is_active: row.get::<_, i64>(9)? != 0,
                        created_at: row.get(10)?,
                        expires_at: row.get(11)?,
                    })
                })
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r.map_err(|e| DomainError::Database(e.to_string()))?);
            }
            Ok(out)
        })
    }

    // -------------------------------------------------------------------------
    // Blocked Users Registry (Social Block / Unblock)
    // -------------------------------------------------------------------------

    pub fn block_user(
        &self,
        owner_profile_id: &str,
        blocked_xuid_raw: &str,
        blocked_gamertag: &str,
        reason: &str,
    ) -> Result<BlockedUserRecord, DomainError> {
        let blocked_xuid = validate_xbox_xuid(blocked_xuid_raw)?;
        let now = now_utc_rfc3339();
        self.db.with_connection(|conn| {
            conn.execute(
                "INSERT INTO xbox_live_blocked_users (
                    owner_profile_id, blocked_xuid, blocked_gamertag, reason, blocked_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(owner_profile_id, blocked_xuid) DO UPDATE SET
                    blocked_gamertag = excluded.blocked_gamertag,
                    reason = excluded.reason,
                    blocked_at = excluded.blocked_at",
                params![
                    owner_profile_id,
                    blocked_xuid,
                    blocked_gamertag,
                    reason,
                    now
                ],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;

            // Also remove from active friends list if present.
            let _ = conn.execute(
                "DELETE FROM xbox_live_friends WHERE owner_profile_id = ?1 AND friend_xuid = ?2",
                params![owner_profile_id, blocked_xuid],
            );

            Ok(BlockedUserRecord {
                owner_profile_id: owner_profile_id.to_string(),
                blocked_xuid,
                blocked_gamertag: blocked_gamertag.to_string(),
                reason: reason.to_string(),
                blocked_at: now,
            })
        })
    }

    pub fn unblock_user(
        &self,
        owner_profile_id: &str,
        blocked_xuid_raw: &str,
    ) -> Result<bool, DomainError> {
        let blocked_xuid = validate_xbox_xuid(blocked_xuid_raw)?;
        self.db.with_connection(|conn| {
            let deleted = conn
                .execute(
                    "DELETE FROM xbox_live_blocked_users
                     WHERE owner_profile_id = ?1 AND blocked_xuid = ?2",
                    params![owner_profile_id, blocked_xuid],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(deleted > 0)
        })
    }

    pub fn list_blocked_users(
        &self,
        owner_profile_id: &str,
    ) -> Result<Vec<BlockedUserRecord>, DomainError> {
        self.db.with_connection(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT owner_profile_id, blocked_xuid, blocked_gamertag, reason, blocked_at
                     FROM xbox_live_blocked_users
                     WHERE owner_profile_id = ?1
                     ORDER BY blocked_at DESC",
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let rows = stmt
                .query_map(params![owner_profile_id], |row| {
                    Ok(BlockedUserRecord {
                        owner_profile_id: row.get(0)?,
                        blocked_xuid: row.get(1)?,
                        blocked_gamertag: row.get(2)?,
                        reason: row.get(3)?,
                        blocked_at: row.get(4)?,
                    })
                })
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r.map_err(|e| DomainError::Database(e.to_string()))?);
            }
            Ok(out)
        })
    }

    pub fn is_user_blocked(
        &self,
        owner_profile_id: &str,
        xuid_raw: &str,
    ) -> Result<bool, DomainError> {
        let Ok(xuid) = validate_xbox_xuid(xuid_raw) else {
            return Ok(false);
        };
        self.db.with_connection(|conn| {
            let count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM xbox_live_blocked_users
                     WHERE owner_profile_id = ?1 AND blocked_xuid = ?2",
                    params![owner_profile_id, xuid],
                    |row| row.get(0),
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(count > 0)
        })
    }
}

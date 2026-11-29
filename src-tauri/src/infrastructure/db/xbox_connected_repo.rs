use std::collections::{BTreeMap, HashSet};

use chrono::{Duration as ChronoDuration, Utc};
use rusqlite::{params, OptionalExtension};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::domain::error::DomainError;
use crate::domain::player::now_utc_rfc3339;
use crate::domain::xbox_connected::{
    validate_avatar_choice, validate_hex_color, DownloadStatus, InstalledXboxPackageRecord,
    MarketplaceAcquisitionRecord, MarketplaceContentType, MarketplaceItemRecord, NetworkLayerKind,
    XboxAchievementComparisonDto, XboxAchievementComparisonEntry, XboxAuthSessionRecord,
    XboxAvatarProfileRecord, XboxDownloadRecord, XboxFriendRequestRecord, XboxNetworkLogEntry,
    XboxProfileFavoriteTitle, XboxProfilePrivacyRecord,
};
use crate::domain::xbox_live::validate_xbox_title_id;

use super::manager::DatabaseManager;

const BODY_TYPES: &[&str] = &["standard", "athletic", "compact", "tall"];
const HAIR_STYLES: &[&str] = &[
    "short_crop",
    "spiky",
    "long_wave",
    "mohawk",
    "curly",
    "ponytail",
    "buzz",
    "none",
];
const EYE_STYLES: &[&str] = &["classic", "sharp", "wide", "relaxed"];
const FACIAL_HAIRS: &[&str] = &["none", "stubble", "goatee", "full_beard", "mustache"];
const OUTFIT_STYLES: &[&str] = &[
    "hoodie",
    "jacket",
    "jersey",
    "tee",
    "visor_suit",
    "retro_polo",
];
const BOTTOM_STYLES: &[&str] = &["jeans", "cargo", "athletic", "tactical"];
const ACCESSORIES: &[&str] = &[
    "none",
    "headset",
    "glasses",
    "sunglasses",
    "cap",
    "beanie",
    "gold_crown",
];
const EXPRESSIONS: &[&str] = &["smile", "confident", "focused", "cheer"];
const BACKDROP_THEMES: &[&str] = &[
    "nxe_green",
    "metro_slate",
    "gold_vip",
    "blades_silver",
    "obsidian_grid",
];
const VISIBILITY_MODES: &[&str] = &["everyone", "friends_only", "nobody"];
const NETWORK_MODES: &[&str] = &["connected_hub", "offline_only", "lan_bridge"];
const INSTALL_TARGET_KINDS: &[&str] = &[
    "hub_avatar_item",
    "hub_theme_package",
    "xenia_title_update",
    "xenia_content_package",
    "xenia_game_folder",
    "metadata_only",
];
const SOURCE_ORIGINS: &[&str] = &["hub_catalog", "user_local_source", "authorized_http_source"];

#[derive(Debug, Clone)]
pub struct SaveXboxAvatarInput {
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
}

#[derive(Debug, Clone)]
pub struct SaveXboxPrivacyInput {
    pub profile_id: String,
    pub online_status_visibility: String,
    pub friends_list_visibility: String,
    pub achievements_visibility: String,
    pub allow_messages_from: String,
    pub allow_session_invites: bool,
    pub network_mode: String,
    pub preferred_endpoint: String,
}

#[derive(Debug, Clone)]
pub struct RegisterMarketplaceItemInput {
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
}

#[derive(Debug, Clone)]
pub struct RecordAcquisitionInput {
    pub profile_id: String,
    pub item_key: String,
    pub marketplace_item_id: Option<String>,
    pub avatar_offer_id_hex: Option<String>,
    pub title: String,
    pub content_type: MarketplaceContentType,
    pub category: String,
    pub title_id_hex: Option<String>,
    pub media_id_hex: Option<String>,
    pub acquisition_source: String,
    pub install_status: String,
    pub installed_path: Option<String>,
    pub sha256_verified: Option<String>,
}

#[derive(Debug, Clone)]
pub struct RecordInstalledPackageInput {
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
}

#[derive(Debug, Clone)]
pub struct CreateXboxDownloadInput {
    pub profile_id: String,
    pub marketplace_item_id: String,
    pub title: String,
    pub content_type: MarketplaceContentType,
    pub source_url: String,
    pub local_temp_path: String,
    pub total_bytes: i64,
    pub expected_sha256: String,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

/// Deterministic, 100% legal Hub-authored downloadable payloads served by our local loopback HTTP API
/// (`/api/v1/marketplace/files/<slug>`) so catalog SHA-256 digests and streamed bytes always match.
pub fn build_hub_catalog_payload(slug: &str) -> Option<(String, Vec<u8>)> {
    match slug {
        "avatar-visor-nxe" => {
            let body = r##"{
  "packageType": "hub_avatar_item",
  "slug": "avatar-visor-nxe",
  "name": "Traje Visor NXE + Headset",
  "unlockSlots": ["visor_suit", "headset"],
  "palette": { "outfit": "#107C10", "accessory": "#52B043" },
  "author": "Universal Console Hub",
  "license": "Hub Local Original Asset (Zero Microsoft Copyrighted Files)"
}
"##;
            Some((
                "avatar-visor-nxe.json".to_string(),
                body.as_bytes().to_vec(),
            ))
        }
        "avatar-coroa-gold" => {
            let body = r##"{
  "packageType": "hub_avatar_item",
  "slug": "avatar-coroa-gold",
  "name": "Coroa Virtual Gold",
  "unlockSlots": ["gold_crown"],
  "palette": { "accessory": "#D4AF37", "backdrop": "gold_vip" },
  "author": "Universal Console Hub",
  "license": "Hub Local Original Asset (Zero Microsoft Copyrighted Files)"
}
"##;
            Some((
                "avatar-coroa-gold.json".to_string(),
                body.as_bytes().to_vec(),
            ))
        }
        "theme-metro-17559" => {
            // Valid `ThemeManifest` accepted directly by `ThemePackageService::import_theme_package`.
            let body = r##"{
  "id": "xbox360-metro-17559",
  "name": "Xbox 360 Metro 17559 (Hub Local)",
  "author": "Universal Console Hub",
  "version": "1.0.0",
  "description": "Tema inspirado no painel Metro 17559 com contraste nítido verde/grafite para o Universal Console Hub.",
  "hubVersionRange": ">=0.1.0",
  "fonts": {
    "display": "'Segoe UI', 'Bahnschrift', system-ui, sans-serif",
    "body": "'Segoe UI', system-ui, sans-serif",
    "mono": "'Cascadia Mono', 'Consolas', monospace"
  },
  "palette": {
    "canvas": "#0E1217",
    "rail": "#131920",
    "surface": "#182028",
    "surfaceRaised": "#202A34",
    "input": "#12181F",
    "borderSubtle": "rgba(255, 255, 255, 0.08)",
    "borderStrong": "rgba(82, 176, 67, 0.45)",
    "textPrimary": "#F2F6FA",
    "textSecondary": "#B8C4D0",
    "textMuted": "#7D8B99",
    "accentPrimary": "#107C10",
    "accentHover": "#52B043",
    "accentMuted": "rgba(16, 124, 16, 0.22)",
    "accentSecondary": "#D4AF37",
    "focusRing": "#7FE36D"
  },
  "layout": {
    "shell": "topbar_blades",
    "libraryDefaultView": "grid",
    "cardAspect": "poster",
    "density": "comfortable"
  },
  "components": {
    "focusStyle": "glow_bar",
    "surfaceStyle": "beveled",
    "backdropBlur": true,
    "showHeroArt": true,
    "showClock": true,
    "radiusSm": 6,
    "radiusMd": 10,
    "radiusLg": 14
  },
  "motion": {
    "pageTransition": "fade",
    "durationMs": 180,
    "respectReducedMotion": true
  }
}
"##;
            Some(("theme.json".to_string(), body.as_bytes().to_vec()))
        }
        "addon-gamerpic-pack-local" => {
            let body = r##"{
  "packageType": "hub_addon",
  "slug": "addon-gamerpic-pack-local",
  "name": "Pacote de Perfis & Metadados NXE",
  "includes": ["nxe_ring_badge", "metro_tile_presets", "local_social_templates"],
  "author": "Universal Console Hub",
  "note": "Conteúdo local autoral sem nenhum arquivo proprietário da Microsoft."
}
"##;
            Some((
                "addon-gamerpic-pack-local.json".to_string(),
                body.as_bytes().to_vec(),
            ))
        }
        "homebrew-xex-catalog-sample" => {
            let body = r##"{
  "packageType": "homebrew_catalog_guide",
  "slug": "homebrew-xex-catalog-sample",
  "name": "Canal Homebrew & Dumps Legais (Xbox 360)",
  "supportedFormats": [".xex", ".iso", ".zar", "GOD/STFS"],
  "policy": "O Universal Console Hub nunca distribui ROMs, ISOs ou jogos comerciais protegidos. Use 'Registrar Conteúdo Autorizado' para adicionar seus próprios arquivos legais ou homebrew.",
  "author": "Universal Console Hub"
}
"##;
            Some((
                "homebrew-xex-catalog-sample.json".to_string(),
                body.as_bytes().to_vec(),
            ))
        }
        "title-update-local-channel" => {
            let body = r##"{
  "packageType": "title_update_guide",
  "slug": "title-update-local-channel",
  "name": "Canal de Title Updates (TU) — Xenia",
  "xeniaTargetRelativePath": "content/0000000000000000/<TitleID>/000B0000/",
  "backupPolicy": "Backup .bak.<timestamp> obrigatório antes de qualquer sobrescrita.",
  "author": "Universal Console Hub"
}
"##;
            Some((
                "title-update-local-channel.json".to_string(),
                body.as_bytes().to_vec(),
            ))
        }
        "dlc-local-channel" => {
            let body = r##"{
  "packageType": "dlc_local_guide",
  "slug": "dlc-local-channel",
  "name": "Canal de DLCs Autorizadas — Xenia",
  "xeniaTargetRelativePath": "content/0000000000000000/<TitleID>/00000002/",
  "backupPolicy": "Backup .bak.<timestamp> obrigatório antes de qualquer sobrescrita.",
  "author": "Universal Console Hub"
}
"##;
            Some((
                "dlc-local-channel.json".to_string(),
                body.as_bytes().to_vec(),
            ))
        }
        "system-avatar-asset-guide" => {
            let body = r##"{
  "packageType": "system_content_guide",
  "slug": "system-avatar-asset-guide",
  "name": "Guia de Conteúdo de Sistema (AvatarAssetPack & Dashboard)",
  "expectedUserFiles": [
    "systems/17559/dash.xex",
    "systems/17559/AvatarEditor.xex",
    "systems/17559/_packages/FFFE07DF00000002/AvatarAssetPack.toc"
  ],
  "policy": "Arquivos do sistema Xbox 360 devem ser fornecidos localmente pelo usuário a partir do seu próprio console.",
  "author": "Universal Console Hub"
}
"##;
            Some((
                "system-avatar-asset-guide.json".to_string(),
                body.as_bytes().to_vec(),
            ))
        }
        _ => None,
    }
}

#[derive(Clone)]
pub struct XboxConnectedRepository {
    db: DatabaseManager,
}

impl XboxConnectedRepository {
    pub fn new(db: DatabaseManager) -> Self {
        Self { db }
    }

    pub fn db_clone(&self) -> DatabaseManager {
        self.db.clone()
    }

    // -------------------------------------------------------------------------
    // Own Independent Hub Authentication Sessions (SHA-256 hashed Bearer tokens)
    // -------------------------------------------------------------------------

    pub fn create_auth_session(
        &self,
        profile_id: &str,
        raw_token: &str,
        device_label: &str,
        ttl_days: i64,
    ) -> Result<XboxAuthSessionRecord, DomainError> {
        let trimmed_label = device_label.trim();
        let final_label = if trimmed_label.is_empty() {
            "Universal Console Hub (Local)"
        } else {
            trimmed_label
        };
        let token_hash = sha256_hex(raw_token.as_bytes());
        let token_prefix: String = raw_token.chars().take(12).collect();
        let now = now_utc_rfc3339();
        let expires_at = (Utc::now() + ChronoDuration::days(ttl_days.clamp(1, 365)))
            .format("%Y-%m-%dT%H:%M:%SZ")
            .to_string();
        let id = Uuid::new_v4().to_string();

        self.db.with_connection_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .map_err(|e| DomainError::Database(e.to_string()))?;

            let exists: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM xbox_live_profiles WHERE id = ?1",
                    params![profile_id],
                    |r| r.get(0),
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            if exists == 0 {
                return Err(DomainError::NotFound(format!(
                    "perfil Xbox Live '{profile_id}' não encontrado"
                )));
            }

            tx.execute(
                "INSERT INTO xbox_live_auth_sessions (
                    id, profile_id, token_hash, token_prefix, device_label,
                    is_revoked, created_at, last_used_at, expires_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6, NULL, ?7)",
                params![
                    id,
                    profile_id,
                    token_hash,
                    token_prefix,
                    final_label,
                    now,
                    expires_at,
                ],
            )
            .map_err(|e| DomainError::Database(format!("create auth session failed: {e}")))?;

            tx.commit()
                .map_err(|e| DomainError::Database(e.to_string()))?;

            Ok(XboxAuthSessionRecord {
                id,
                profile_id: profile_id.to_string(),
                token_prefix,
                device_label: final_label.to_string(),
                is_revoked: false,
                created_at: now,
                last_used_at: None,
                expires_at,
            })
        })
    }

    pub fn verify_bearer_token(
        &self,
        raw_token: &str,
    ) -> Result<Option<XboxAuthSessionRecord>, DomainError> {
        let token_hash = sha256_hex(raw_token.trim().as_bytes());
        let now = now_utc_rfc3339();
        self.db.with_connection_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .map_err(|e| DomainError::Database(e.to_string()))?;

            let found: Option<XboxAuthSessionRecord> = tx
                .query_row(
                    "SELECT id, profile_id, token_prefix, device_label, is_revoked,
                            created_at, last_used_at, expires_at
                     FROM xbox_live_auth_sessions
                     WHERE token_hash = ?1 AND is_revoked = 0 AND expires_at > ?2",
                    params![token_hash, now],
                    Self::map_auth_session_row,
                )
                .optional()
                .map_err(|e| DomainError::Database(e.to_string()))?;

            if let Some(mut rec) = found {
                tx.execute(
                    "UPDATE xbox_live_auth_sessions SET last_used_at = ?1 WHERE id = ?2",
                    params![now, rec.id],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
                rec.last_used_at = Some(now);
                tx.commit()
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                Ok(Some(rec))
            } else {
                Ok(None)
            }
        })
    }

    pub fn list_auth_sessions(
        &self,
        profile_id: &str,
    ) -> Result<Vec<XboxAuthSessionRecord>, DomainError> {
        self.db.with_connection(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, profile_id, token_prefix, device_label, is_revoked,
                            created_at, last_used_at, expires_at
                     FROM xbox_live_auth_sessions
                     WHERE profile_id = ?1
                     ORDER BY created_at DESC
                     LIMIT 32",
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let rows = stmt
                .query_map(params![profile_id], Self::map_auth_session_row)
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row.map_err(|e| DomainError::Database(e.to_string()))?);
            }
            Ok(out)
        })
    }

    pub fn revoke_auth_session(&self, session_id: &str) -> Result<bool, DomainError> {
        self.db.with_connection_mut(|conn| {
            let changed = conn
                .execute(
                    "UPDATE xbox_live_auth_sessions SET is_revoked = 1 WHERE id = ?1",
                    params![session_id],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(changed > 0)
        })
    }

    // -------------------------------------------------------------------------
    // Interactive Avatar Profile Storage
    // -------------------------------------------------------------------------

    pub fn get_or_default_avatar(
        &self,
        profile_id: &str,
        native_avatar_pack_detected: bool,
        native_avatar_editor_path: Option<String>,
    ) -> Result<XboxAvatarProfileRecord, DomainError> {
        let now = now_utc_rfc3339();
        self.db.with_connection(|conn| {
            let row = conn
                .query_row(
                    "SELECT profile_id, body_type, skin_tone, hair_style, hair_color,
                            eye_style, eye_color, facial_hair, outfit_style, outfit_color,
                            bottom_style, bottom_color, accessory, accessory_color,
                            expression, backdrop_theme, unlocked_items_json, updated_at
                     FROM xbox_live_avatar_profiles
                     WHERE profile_id = ?1",
                    params![profile_id],
                    |r| {
                        let unlocked_raw: String = r.get(16)?;
                        let unlocked_items: Vec<String> =
                            serde_json::from_str(&unlocked_raw).unwrap_or_default();
                        Ok(XboxAvatarProfileRecord {
                            profile_id: r.get(0)?,
                            body_type: r.get(1)?,
                            skin_tone: r.get(2)?,
                            hair_style: r.get(3)?,
                            hair_color: r.get(4)?,
                            eye_style: r.get(5)?,
                            eye_color: r.get(6)?,
                            facial_hair: r.get(7)?,
                            outfit_style: r.get(8)?,
                            outfit_color: r.get(9)?,
                            bottom_style: r.get(10)?,
                            bottom_color: r.get(11)?,
                            accessory: r.get(12)?,
                            accessory_color: r.get(13)?,
                            expression: r.get(14)?,
                            backdrop_theme: r.get(15)?,
                            unlocked_items,
                            native_avatar_pack_detected,
                            native_avatar_editor_path: native_avatar_editor_path.clone(),
                            updated_at: r.get(17)?,
                        })
                    },
                )
                .optional()
                .map_err(|e| DomainError::Database(e.to_string()))?;

            Ok(row.unwrap_or_else(|| XboxAvatarProfileRecord {
                profile_id: profile_id.to_string(),
                body_type: "standard".to_string(),
                skin_tone: "#D8A47F".to_string(),
                hair_style: "short_crop".to_string(),
                hair_color: "#2B211A".to_string(),
                eye_style: "classic".to_string(),
                eye_color: "#2F6F4E".to_string(),
                facial_hair: "none".to_string(),
                outfit_style: "hoodie".to_string(),
                outfit_color: "#107C10".to_string(),
                bottom_style: "jeans".to_string(),
                bottom_color: "#26323D".to_string(),
                accessory: "none".to_string(),
                accessory_color: "#52B043".to_string(),
                expression: "smile".to_string(),
                backdrop_theme: "nxe_green".to_string(),
                unlocked_items: Vec::new(),
                native_avatar_pack_detected,
                native_avatar_editor_path,
                updated_at: now,
            }))
        })
    }

    pub fn upsert_avatar(
        &self,
        input: &SaveXboxAvatarInput,
        native_avatar_pack_detected: bool,
        native_avatar_editor_path: Option<String>,
    ) -> Result<XboxAvatarProfileRecord, DomainError> {
        let body_type = validate_avatar_choice(&input.body_type, BODY_TYPES, "body_type")?;
        let hair_style = validate_avatar_choice(&input.hair_style, HAIR_STYLES, "hair_style")?;
        let eye_style = validate_avatar_choice(&input.eye_style, EYE_STYLES, "eye_style")?;
        let facial_hair = validate_avatar_choice(&input.facial_hair, FACIAL_HAIRS, "facial_hair")?;
        let outfit_style =
            validate_avatar_choice(&input.outfit_style, OUTFIT_STYLES, "outfit_style")?;
        let bottom_style =
            validate_avatar_choice(&input.bottom_style, BOTTOM_STYLES, "bottom_style")?;
        let accessory = validate_avatar_choice(&input.accessory, ACCESSORIES, "accessory")?;
        let expression = validate_avatar_choice(&input.expression, EXPRESSIONS, "expression")?;
        let backdrop_theme =
            validate_avatar_choice(&input.backdrop_theme, BACKDROP_THEMES, "backdrop_theme")?;

        let skin_tone = validate_hex_color(&input.skin_tone, "#D8A47F");
        let hair_color = validate_hex_color(&input.hair_color, "#2B211A");
        let eye_color = validate_hex_color(&input.eye_color, "#2F6F4E");
        let outfit_color = validate_hex_color(&input.outfit_color, "#107C10");
        let bottom_color = validate_hex_color(&input.bottom_color, "#26323D");
        let accessory_color = validate_hex_color(&input.accessory_color, "#52B043");
        let now = now_utc_rfc3339();

        self.db.with_connection_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .map_err(|e| DomainError::Database(e.to_string()))?;

            let existing_unlocked: String = tx
                .query_row(
                    "SELECT unlocked_items_json FROM xbox_live_avatar_profiles WHERE profile_id = ?1",
                    params![input.profile_id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| DomainError::Database(e.to_string()))?
                .unwrap_or_else(|| "[]".to_string());

            tx.execute(
                "INSERT INTO xbox_live_avatar_profiles (
                    profile_id, body_type, skin_tone, hair_style, hair_color,
                    eye_style, eye_color, facial_hair, outfit_style, outfit_color,
                    bottom_style, bottom_color, accessory, accessory_color,
                    expression, backdrop_theme, unlocked_items_json, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)
                 ON CONFLICT(profile_id) DO UPDATE SET
                    body_type = excluded.body_type,
                    skin_tone = excluded.skin_tone,
                    hair_style = excluded.hair_style,
                    hair_color = excluded.hair_color,
                    eye_style = excluded.eye_style,
                    eye_color = excluded.eye_color,
                    facial_hair = excluded.facial_hair,
                    outfit_style = excluded.outfit_style,
                    outfit_color = excluded.outfit_color,
                    bottom_style = excluded.bottom_style,
                    bottom_color = excluded.bottom_color,
                    accessory = excluded.accessory,
                    accessory_color = excluded.accessory_color,
                    expression = excluded.expression,
                    backdrop_theme = excluded.backdrop_theme,
                    updated_at = excluded.updated_at",
                params![
                    input.profile_id,
                    body_type,
                    skin_tone,
                    hair_style,
                    hair_color,
                    eye_style,
                    eye_color,
                    facial_hair,
                    outfit_style,
                    outfit_color,
                    bottom_style,
                    bottom_color,
                    accessory,
                    accessory_color,
                    expression,
                    backdrop_theme,
                    existing_unlocked,
                    now,
                ],
            )
            .map_err(|e| DomainError::Database(format!("save avatar profile failed: {e}")))?;

            // Keep compact mirror in xbox_live_profiles.avatar_style_json for legacy consumers
            let style_json = serde_json::json!({
                "bodyType": body_type,
                "skinTone": skin_tone,
                "hairStyle": hair_style,
                "hairColor": hair_color,
                "outfitStyle": outfit_style,
                "outfitColor": outfit_color,
                "accessory": accessory,
                "backdropTheme": backdrop_theme,
            })
            .to_string();
            let _ = tx.execute(
                "UPDATE xbox_live_profiles SET avatar_style_json = ?1, updated_at = ?2 WHERE id = ?3",
                params![style_json, now, input.profile_id],
            );

            tx.commit()
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(())
        })?;

        self.get_or_default_avatar(
            &input.profile_id,
            native_avatar_pack_detected,
            native_avatar_editor_path,
        )
    }

    pub fn unlock_avatar_items(
        &self,
        profile_id: &str,
        item_slugs: &[String],
    ) -> Result<Vec<String>, DomainError> {
        let now = now_utc_rfc3339();
        self.db.with_connection_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .map_err(|e| DomainError::Database(e.to_string()))?;

            let existing_raw: Option<String> = tx
                .query_row(
                    "SELECT unlocked_items_json FROM xbox_live_avatar_profiles WHERE profile_id = ?1",
                    params![profile_id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| DomainError::Database(e.to_string()))?;

            let mut unlocked: Vec<String> = existing_raw
                .as_deref()
                .and_then(|s| serde_json::from_str(s).ok())
                .unwrap_or_default();
            for slug in item_slugs {
                let s = slug.trim();
                if !s.is_empty() && !unlocked.iter().any(|x| x == s) {
                    unlocked.push(s.to_string());
                }
            }
            let next_json = serde_json::to_string(&unlocked).unwrap_or_else(|_| "[]".to_string());

            if existing_raw.is_some() {
                tx.execute(
                    "UPDATE xbox_live_avatar_profiles SET unlocked_items_json = ?1, updated_at = ?2 WHERE profile_id = ?3",
                    params![next_json, now, profile_id],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            } else {
                tx.execute(
                    "INSERT INTO xbox_live_avatar_profiles (profile_id, unlocked_items_json, updated_at)
                     VALUES (?1, ?2, ?3)",
                    params![profile_id, next_json, now],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            }

            tx.commit()
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(unlocked)
        })
    }

    // -------------------------------------------------------------------------
    // Per-Profile Privacy & Network Preferences
    // -------------------------------------------------------------------------

    pub fn get_or_default_privacy(
        &self,
        profile_id: &str,
    ) -> Result<XboxProfilePrivacyRecord, DomainError> {
        let now = now_utc_rfc3339();
        self.db.with_connection(|conn| {
            let row = conn
                .query_row(
                    "SELECT profile_id, online_status_visibility, friends_list_visibility,
                            achievements_visibility, allow_messages_from, allow_session_invites,
                            network_mode, preferred_endpoint, updated_at
                     FROM xbox_live_profile_privacy
                     WHERE profile_id = ?1",
                    params![profile_id],
                    |r| {
                        Ok(XboxProfilePrivacyRecord {
                            profile_id: r.get(0)?,
                            online_status_visibility: r.get(1)?,
                            friends_list_visibility: r.get(2)?,
                            achievements_visibility: r.get(3)?,
                            allow_messages_from: r.get(4)?,
                            allow_session_invites: r.get::<_, i64>(5)? != 0,
                            network_mode: r.get(6)?,
                            preferred_endpoint: r.get(7)?,
                            updated_at: r.get(8)?,
                        })
                    },
                )
                .optional()
                .map_err(|e| DomainError::Database(e.to_string()))?;

            Ok(row.unwrap_or_else(|| XboxProfilePrivacyRecord {
                profile_id: profile_id.to_string(),
                online_status_visibility: "everyone".to_string(),
                friends_list_visibility: "friends_only".to_string(),
                achievements_visibility: "everyone".to_string(),
                allow_messages_from: "everyone".to_string(),
                allow_session_invites: true,
                network_mode: "connected_hub".to_string(),
                preferred_endpoint: String::new(),
                updated_at: now,
            }))
        })
    }

    pub fn upsert_privacy(
        &self,
        input: &SaveXboxPrivacyInput,
    ) -> Result<XboxProfilePrivacyRecord, DomainError> {
        let online_vis = validate_avatar_choice(
            &input.online_status_visibility,
            VISIBILITY_MODES,
            "online_status_visibility",
        )?;
        let friends_vis = validate_avatar_choice(
            &input.friends_list_visibility,
            VISIBILITY_MODES,
            "friends_list_visibility",
        )?;
        let ach_vis = validate_avatar_choice(
            &input.achievements_visibility,
            VISIBILITY_MODES,
            "achievements_visibility",
        )?;
        let msg_vis = validate_avatar_choice(
            &input.allow_messages_from,
            VISIBILITY_MODES,
            "allow_messages_from",
        )?;
        let net_mode = validate_avatar_choice(&input.network_mode, NETWORK_MODES, "network_mode")?;
        let preferred_endpoint = input.preferred_endpoint.trim();
        if preferred_endpoint.len() > 256 {
            return Err(DomainError::Validation(
                "preferred_endpoint excede 256 caracteres".to_string(),
            ));
        }
        let now = now_utc_rfc3339();

        self.db.with_connection_mut(|conn| {
            conn.execute(
                "INSERT INTO xbox_live_profile_privacy (
                    profile_id, online_status_visibility, friends_list_visibility,
                    achievements_visibility, allow_messages_from, allow_session_invites,
                    network_mode, preferred_endpoint, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT(profile_id) DO UPDATE SET
                    online_status_visibility = excluded.online_status_visibility,
                    friends_list_visibility = excluded.friends_list_visibility,
                    achievements_visibility = excluded.achievements_visibility,
                    allow_messages_from = excluded.allow_messages_from,
                    allow_session_invites = excluded.allow_session_invites,
                    network_mode = excluded.network_mode,
                    preferred_endpoint = excluded.preferred_endpoint,
                    updated_at = excluded.updated_at",
                params![
                    input.profile_id,
                    online_vis,
                    friends_vis,
                    ach_vis,
                    msg_vis,
                    i64::from(input.allow_session_invites),
                    net_mode,
                    preferred_endpoint,
                    now,
                ],
            )
            .map_err(|e| DomainError::Database(format!("save privacy failed: {e}")))?;
            Ok(())
        })?;

        self.get_or_default_privacy(&input.profile_id)
    }

    // -------------------------------------------------------------------------
    // Per-Profile Favorite Titles
    // -------------------------------------------------------------------------

    pub fn list_favorite_titles(
        &self,
        profile_id: &str,
    ) -> Result<Vec<XboxProfileFavoriteTitle>, DomainError> {
        self.db.with_connection(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT profile_id, title_id_hex, game_id, title_name, added_at
                     FROM xbox_live_profile_favorites
                     WHERE profile_id = ?1
                     ORDER BY added_at DESC, title_name ASC",
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let rows = stmt
                .query_map(params![profile_id], |r| {
                    Ok(XboxProfileFavoriteTitle {
                        profile_id: r.get(0)?,
                        title_id_hex: r.get(1)?,
                        game_id: r.get(2)?,
                        title_name: r.get(3)?,
                        added_at: r.get(4)?,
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

    pub fn toggle_favorite_title(
        &self,
        profile_id: &str,
        title_id_hex: &str,
        game_id: Option<&str>,
        title_name: &str,
    ) -> Result<bool, DomainError> {
        let valid_tid = validate_xbox_title_id(title_id_hex)?;
        let trimmed_name = title_name.trim();
        let final_name = if trimmed_name.is_empty() {
            &valid_tid
        } else {
            trimmed_name
        };
        let now = now_utc_rfc3339();

        self.db.with_connection_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .map_err(|e| DomainError::Database(e.to_string()))?;

            let existing: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM xbox_live_profile_favorites WHERE profile_id = ?1 AND title_id_hex = ?2",
                    params![profile_id, valid_tid],
                    |r| r.get(0),
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;

            let now_favorite = if existing > 0 {
                tx.execute(
                    "DELETE FROM xbox_live_profile_favorites WHERE profile_id = ?1 AND title_id_hex = ?2",
                    params![profile_id, valid_tid],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
                false
            } else {
                tx.execute(
                    "INSERT INTO xbox_live_profile_favorites (profile_id, title_id_hex, game_id, title_name, added_at)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![profile_id, valid_tid, game_id, final_name, now],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
                true
            };

            tx.commit()
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(now_favorite)
        })
    }

    // -------------------------------------------------------------------------
    // Friend Requests (Mutual Friend Creation on Accept)
    // -------------------------------------------------------------------------

    pub fn send_friend_request(
        &self,
        sender_profile_id: &str,
        recipient_profile_id: &str,
        message: &str,
    ) -> Result<XboxFriendRequestRecord, DomainError> {
        if sender_profile_id == recipient_profile_id {
            return Err(DomainError::Validation(
                "não é possível enviar pedido de amizade para o próprio perfil".to_string(),
            ));
        }
        let now = now_utc_rfc3339();
        let id = Uuid::new_v4().to_string();
        let clean_msg = message.trim();

        let req_id = self.db.with_connection_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .map_err(|e| DomainError::Database(e.to_string()))?;

            for pid in [sender_profile_id, recipient_profile_id] {
                let cnt: i64 = tx
                    .query_row(
                        "SELECT COUNT(*) FROM xbox_live_profiles WHERE id = ?1",
                        params![pid],
                        |r| r.get(0),
                    )
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                if cnt == 0 {
                    return Err(DomainError::NotFound(format!(
                        "perfil Xbox Live '{pid}' não encontrado"
                    )));
                }
            }

            tx.execute(
                "INSERT INTO xbox_live_friend_requests (
                    id, sender_profile_id, recipient_profile_id, message, status, created_at, responded_at
                 ) VALUES (?1, ?2, ?3, ?4, 'pending', ?5, NULL)
                 ON CONFLICT(sender_profile_id, recipient_profile_id) DO UPDATE SET
                    message = excluded.message,
                    status = 'pending',
                    created_at = excluded.created_at,
                    responded_at = NULL",
                params![id, sender_profile_id, recipient_profile_id, clean_msg, now],
            )
            .map_err(|e| DomainError::Database(format!("send friend request failed: {e}")))?;

            let actual_id: String = tx
                .query_row(
                    "SELECT id FROM xbox_live_friend_requests
                     WHERE sender_profile_id = ?1 AND recipient_profile_id = ?2",
                    params![sender_profile_id, recipient_profile_id],
                    |r| r.get(0),
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;

            tx.commit()
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(actual_id)
        })?;

        self.list_friend_requests(sender_profile_id)?
            .into_iter()
            .find(|r| r.id == req_id)
            .ok_or_else(|| DomainError::NotFound("pedido de amizade não encontrado".to_string()))
    }

    pub fn respond_friend_request(
        &self,
        request_id: &str,
        actor_profile_id: &str,
        action: &str,
    ) -> Result<XboxFriendRequestRecord, DomainError> {
        let next_status = match action.trim() {
            "accept" | "accepted" => "accepted",
            "decline" | "declined" => "declined",
            "cancel" | "cancelled" => "cancelled",
            other => {
                return Err(DomainError::Validation(format!(
                    "ação inválida para pedido de amizade: '{other}'"
                )));
            }
        };
        let now = now_utc_rfc3339();

        let target_profile_for_lookup = self.db.with_connection_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .map_err(|e| DomainError::Database(e.to_string()))?;

            let (sender_id, recipient_id): (String, String) = tx
                .query_row(
                    "SELECT sender_profile_id, recipient_profile_id
                     FROM xbox_live_friend_requests WHERE id = ?1",
                    params![request_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(|e| DomainError::Database(e.to_string()))?
                .ok_or_else(|| {
                    DomainError::NotFound(format!("pedido de amizade '{request_id}' não encontrado"))
                })?;

            if next_status == "cancelled" && actor_profile_id != sender_id {
                return Err(DomainError::Validation(
                    "apenas o remetente pode cancelar este pedido de amizade".to_string(),
                ));
            }
            if matches!(next_status, "accepted" | "declined") && actor_profile_id != recipient_id {
                return Err(DomainError::Validation(
                    "apenas o destinatário pode aceitar ou recusar este pedido".to_string(),
                ));
            }

            tx.execute(
                "UPDATE xbox_live_friend_requests
                 SET status = ?1, responded_at = ?2
                 WHERE id = ?3",
                params![next_status, now, request_id],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;

            if next_status == "accepted" {
                struct FriendProfileSnapshot {
                    xuid: String,
                    gamertag: String,
                    gamerpic: Option<String>,
                    gamerscore: i64,
                    presence: String,
                    activity: String,
                }
                let load_prof = |pid: &str| -> Result<FriendProfileSnapshot, DomainError> {
                    tx.query_row(
                        "SELECT xuid, gamertag, gamerpic_path, gamerscore, presence_state, presence_activity_text
                         FROM xbox_live_profiles WHERE id = ?1",
                        params![pid],
                        |r| {
                            Ok(FriendProfileSnapshot {
                                xuid: r.get(0)?,
                                gamertag: r.get(1)?,
                                gamerpic: r.get(2)?,
                                gamerscore: r.get(3)?,
                                presence: r.get(4)?,
                                activity: r.get(5)?,
                            })
                        },
                    )
                    .map_err(|e| DomainError::Database(e.to_string()))
                };
                let s = load_prof(&sender_id)?;
                let r = load_prof(&recipient_id)?;

                // Mutual insertion into xbox_live_friends (idempotent via INSERT OR IGNORE)
                tx.execute(
                    "INSERT OR IGNORE INTO xbox_live_friends (
                        id, owner_profile_id, friend_profile_id, friend_xuid, friend_gamertag,
                        gamerpic_path, gamerscore, presence_state, current_activity,
                        recent_games_json, is_favorite, notes, added_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, '[]', 0, 'Amizade aceita no Hub', ?10)",
                    params![
                        Uuid::new_v4().to_string(),
                        sender_id,
                        recipient_id,
                        r.xuid,
                        r.gamertag,
                        r.gamerpic,
                        r.gamerscore,
                        r.presence,
                        r.activity,
                        now,
                    ],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;

                tx.execute(
                    "INSERT OR IGNORE INTO xbox_live_friends (
                        id, owner_profile_id, friend_profile_id, friend_xuid, friend_gamertag,
                        gamerpic_path, gamerscore, presence_state, current_activity,
                        recent_games_json, is_favorite, notes, added_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, '[]', 0, 'Amizade aceita no Hub', ?10)",
                    params![
                        Uuid::new_v4().to_string(),
                        recipient_id,
                        sender_id,
                        s.xuid,
                        s.gamertag,
                        s.gamerpic,
                        s.gamerscore,
                        s.presence,
                        s.activity,
                        now,
                    ],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            }

            tx.commit()
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(recipient_id)
        })?;

        self.list_friend_requests(&target_profile_for_lookup)?
            .into_iter()
            .find(|r| r.id == request_id)
            .ok_or_else(|| DomainError::NotFound("pedido de amizade não encontrado".to_string()))
    }

    pub fn list_friend_requests(
        &self,
        profile_id: &str,
    ) -> Result<Vec<XboxFriendRequestRecord>, DomainError> {
        self.db.with_connection(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT r.id, r.sender_profile_id, sp.gamertag, sp.xuid,
                            r.recipient_profile_id, rp.gamertag, rp.xuid,
                            r.message, r.status, r.created_at, r.responded_at
                     FROM xbox_live_friend_requests r
                     JOIN xbox_live_profiles sp ON sp.id = r.sender_profile_id
                     JOIN xbox_live_profiles rp ON rp.id = r.recipient_profile_id
                     WHERE r.sender_profile_id = ?1 OR r.recipient_profile_id = ?1
                     ORDER BY CASE WHEN r.status = 'pending' THEN 0 ELSE 1 END, r.created_at DESC",
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let rows = stmt
                .query_map(params![profile_id], |r| {
                    Ok(XboxFriendRequestRecord {
                        id: r.get(0)?,
                        sender_profile_id: r.get(1)?,
                        sender_gamertag: r.get(2)?,
                        sender_xuid: r.get(3)?,
                        recipient_profile_id: r.get(4)?,
                        recipient_gamertag: r.get(5)?,
                        recipient_xuid: r.get(6)?,
                        message: r.get(7)?,
                        status: r.get(8)?,
                        created_at: r.get(9)?,
                        responded_at: r.get(10)?,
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

    // -------------------------------------------------------------------------
    // Head-to-Head Achievement Comparison Between Two Profiles
    // -------------------------------------------------------------------------

    pub fn compare_profile_achievements(
        &self,
        profile_a_id: &str,
        profile_b_id: &str,
    ) -> Result<XboxAchievementComparisonDto, DomainError> {
        self.db.with_connection(|conn| {
            let fetch_prof = |pid: &str| -> Result<(String, i64), DomainError> {
                conn.query_row(
                    "SELECT gamertag, gamerscore FROM xbox_live_profiles WHERE id = ?1",
                    params![pid],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(|e| DomainError::Database(e.to_string()))?
                .ok_or_else(|| {
                    DomainError::NotFound(format!("perfil Xbox Live '{pid}' não encontrado"))
                })
            };
            let (gt_a, gs_a) = fetch_prof(profile_a_id)?;
            let (gt_b, gs_b) = fetch_prof(profile_b_id)?;

            let mut map: BTreeMap<(String, String, String), XboxAchievementComparisonEntry> =
                BTreeMap::new();
            let mut titles_a = HashSet::new();
            let mut titles_b = HashSet::new();

            let mut stmt = conn
                .prepare(
                    "SELECT profile_id, title_id_hex, title_name, achievement_id, name,
                            gamerscore, origin, is_unlocked, unlocked_at
                     FROM xbox_live_profile_achievements
                     WHERE profile_id IN (?1, ?2)
                     ORDER BY title_name ASC, achievement_id ASC",
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;

            let rows = stmt
                .query_map(params![profile_a_id, profile_b_id], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, i64>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, i64>(5)?,
                        r.get::<_, String>(6)?,
                        r.get::<_, i64>(7)? != 0,
                        r.get::<_, Option<String>>(8)?,
                    ))
                })
                .map_err(|e| DomainError::Database(e.to_string()))?;

            for row in rows {
                let (pid, tid, tname, ach_id, name, gs, origin, unlocked, unlocked_at) =
                    row.map_err(|e| DomainError::Database(e.to_string()))?;
                if pid == profile_a_id {
                    titles_a.insert(tid.clone());
                } else {
                    titles_b.insert(tid.clone());
                }
                let match_key = if origin == "emulator" {
                    format!("id:{ach_id}")
                } else {
                    format!("name:{}", name.to_lowercase())
                };
                let entry = map
                    .entry((tid.clone(), origin.clone(), match_key))
                    .or_insert_with(|| XboxAchievementComparisonEntry {
                        title_id_hex: tid,
                        title_name: tname,
                        achievement_id: ach_id,
                        name,
                        gamerscore: gs,
                        origin,
                        profile_a_unlocked: false,
                        profile_a_unlocked_at: None,
                        profile_b_unlocked: false,
                        profile_b_unlocked_at: None,
                    });
                if pid == profile_a_id {
                    entry.profile_a_unlocked = unlocked;
                    entry.profile_a_unlocked_at = unlocked_at;
                } else {
                    entry.profile_b_unlocked = unlocked;
                    entry.profile_b_unlocked_at = unlocked_at;
                }
            }

            let shared_titles_count = titles_a.intersection(&titles_b).count();
            Ok(XboxAchievementComparisonDto {
                profile_a_id: profile_a_id.to_string(),
                profile_a_gamertag: gt_a,
                profile_a_gamerscore: gs_a,
                profile_b_id: profile_b_id.to_string(),
                profile_b_gamertag: gt_b,
                profile_b_gamerscore: gs_b,
                shared_titles_count,
                entries: map.into_values().collect(),
            })
        })
    }

    // -------------------------------------------------------------------------
    // Universal Marketplace Catalog, Entitlements & Resumable Downloads
    // -------------------------------------------------------------------------

    pub fn seed_default_hub_catalog(&self) -> Result<(), DomainError> {
        type MarketplaceSeedTuple = (
            &'static str,
            &'static str,
            &'static str,
            &'static str,
            &'static str,
            &'static str,
            &'static str,
            &'static str,
            &'static str,
        );
        let now = now_utc_rfc3339();
        let seeds: &[MarketplaceSeedTuple] = &[
            (
                "avatar-visor-nxe",
                "Traje Visor NXE + Headset",
                "Desbloqueia Traje Visor e Headset no Editor de Avatar",
                "Pacote autoral do Universal Console Hub que adiciona o traje futurista Visor NXE e o acessório Headset ao seu guarda-roupa de Avatar.",
                "avatar_item",
                "Avatares",
                "hub_avatar_item",
                "Aplicado ao Avatar do Universal Console Hub (e sincronizado com metadados do perfil).",
                r##"{"unlockItems":["visor_suit","headset"]}"##,
            ),
            (
                "avatar-coroa-gold",
                "Coroa Virtual Gold",
                "Acessório exclusivo do ecossistema Virtual Gold",
                "Desbloqueia o acessório Coroa Gold e o cenário Gold VIP no Editor Interativo de Avatar do Hub.",
                "avatar_item",
                "Avatares",
                "hub_avatar_item",
                "Aplicado ao Avatar do Universal Console Hub.",
                r##"{"unlockItems":["gold_crown"]}"##,
            ),
            (
                "theme-metro-17559",
                "Tema Metro 17559 (Hub)",
                "Tema instalável para o Universal Console Hub",
                "Baixa o manifesto theme.json assinado por SHA-256 e instala o tema Metro 17559 diretamente no gerenciador de temas do aplicativo.",
                "theme",
                "Temas",
                "hub_theme_package",
                "Instalado diretamente no ThemePackageService do Universal Console Hub (não altera a dashboard do console).",
                r##"{"themeId":"xbox360-metro-17559"}"##,
            ),
            (
                "addon-gamerpic-pack-local",
                "Pacote de Perfis & Metadados NXE",
                "Complemento autoral local para cartões de jogador",
                "Pacote de metadados locais do Hub para enriquecer perfis, grupos e histórico social sem dependência externa.",
                "addon",
                "Complementos",
                "metadata_only",
                "Complemento do ecossistema local do Hub.",
                r##"{"kind":"metadata_pack"}"##,
            ),
            (
                "homebrew-xex-catalog-sample",
                "Canal Homebrew & Dumps Legais (Xbox 360)",
                "Guia oficial de registro de jogos autorizados",
                "O Universal Console Hub nunca distribui jogos comerciais protegidos. Use este canal ou o botão 'Registrar Conteúdo Autorizado' para adicionar homebrew legal ou seus próprios dumps.",
                "game",
                "Jogos & Homebrew",
                "metadata_only",
                "Jogos XEX/ISO/ZAR/GOD registrados pelo usuário executam diretamente no Xenia Canary.",
                r##"{"policy":"user_legal_content_only"}"##,
            ),
            (
                "title-update-local-channel",
                "Canal Local de Title Updates (TU)",
                "Instalação segura de Title Updates com backup .bak",
                "Permite baixar/verificar via SHA-256 e instalar Title Updates legais fornecidos pelo usuário em content/0000000000000000/<TitleID>/000B0000/ com backup automático.",
                "title_update",
                "Atualizações",
                "metadata_only",
                "Compatível com a estrutura padrão 000B0000 do Xenia Canary quando o usuário fornece um arquivo TU legal.",
                r##"{"xeniaContentType":"000B0000"}"##,
            ),
            (
                "dlc-local-channel",
                "Canal Local de DLCs Autorizadas",
                "Entrega verificada de DLCs na pasta 00000002 do Xenia",
                "Estrutura de entrega e verificação SHA-256 para pacotes DLC legais registrados pelo usuário na pasta content/0000000000000000/<TitleID>/00000002/.",
                "dlc",
                "Expansões & DLC",
                "metadata_only",
                "Compatível com pacotes STFS de DLC legais na pasta 00000002 do Xenia Canary.",
                r##"{"xeniaContentType":"00000002"}"##,
            ),
            (
                "system-avatar-asset-guide",
                "Guia de Conteúdo de Sistema (AvatarAssetPack)",
                "Checklist de arquivos de sistema fornecidos pelo usuário",
                "Documenta a detecção nativa de dash.xex, AvatarEditor.xex e AvatarAssetPack.toc dentro de systems/17559/ sem jamais distribuir arquivos proprietários.",
                "system_content",
                "Sistema",
                "metadata_only",
                "O Hub detecta automaticamente AvatarEditor.xex e AvatarAssetPack.toc legais do usuário.",
                r##"{"systemFilesRequired":true}"##,
            ),
        ];

        self.db.with_connection_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .map_err(|e| DomainError::Database(e.to_string()))?;

            for (
                slug,
                title,
                subtitle,
                desc,
                content_type,
                category,
                install_target_kind,
                compat_note,
                payload_meta,
            ) in seeds
            {
                let (_, bytes) = build_hub_catalog_payload(slug).unwrap_or_default();
                let size = bytes.len() as i64;
                let digest = sha256_hex(&bytes);
                let download_url = format!("hub://catalog/{slug}");
                tx.execute(
                    "INSERT INTO xbox_live_marketplace_items (
                        id, slug, title, subtitle, description, publisher, content_type, category,
                        title_id_hex, version, price_label, is_free, file_size_bytes,
                        sha256_expected, download_url, cover_path, screenshots_json,
                        xenia_compatibility_note, install_target_kind, source_origin,
                        payload_metadata_json, created_at, updated_at
                     ) VALUES (
                        ?1, ?2, ?3, ?4, ?5, 'Universal Console Hub', ?6, ?7,
                        NULL, '1.0.0', 'Gratuito (Ecossistema Local)', 1, ?8,
                        ?9, ?10, NULL, '[]',
                        ?11, ?12, 'hub_catalog',
                        ?13, ?14, ?14
                     )
                     ON CONFLICT(slug) DO UPDATE SET
                        file_size_bytes = excluded.file_size_bytes,
                        sha256_expected = excluded.sha256_expected,
                        download_url = excluded.download_url,
                        install_target_kind = excluded.install_target_kind,
                        payload_metadata_json = excluded.payload_metadata_json",
                    params![
                        format!("mkt-{slug}"),
                        slug,
                        title,
                        subtitle,
                        desc,
                        content_type,
                        category,
                        size,
                        digest,
                        download_url,
                        compat_note,
                        install_target_kind,
                        payload_meta,
                        now,
                    ],
                )
                .map_err(|e| DomainError::Database(format!("seed marketplace '{slug}': {e}")))?;
            }

            tx.commit()
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(())
        })
    }

    const MARKETPLACE_SELECT_SQL: &'static str =
        "SELECT m.id, m.slug, m.title, m.subtitle, m.description, m.publisher,
                m.content_type, m.category, m.title_id_hex, m.version, m.price_label,
                m.is_free, m.file_size_bytes, m.sha256_expected, m.download_url,
                m.cover_path, m.screenshots_json, m.xenia_compatibility_note,
                m.install_target_kind, m.source_origin, m.payload_metadata_json,
                m.created_at, m.updated_at,
                e.marketplace_item_id IS NOT NULL AS owned,
                e.installed_version,
                m.media_id_hex, m.content_id_hex, m.stfs_content_type_hex,
                m.original_filename, m.dependencies_json, m.compatibility_status,
                m.avatar_offer_id_hex, m.avatar_asset_guid, m.is_available
         FROM xbox_live_marketplace_items m
         LEFT JOIN xbox_live_profile_entitlements e
           ON e.marketplace_item_id = m.id AND e.profile_id = ?1";

    const DOWNLOAD_SELECT_SQL: &'static str =
        "SELECT id, profile_id, marketplace_item_id, title, content_type,
                source_url, local_temp_path, installed_path, backup_path,
                status, bytes_downloaded, total_bytes, expected_sha256,
                actual_sha256, integrity_verified, error_message,
                started_at, updated_at, completed_at,
                speed_bytes_per_sec, stage_label_pt, resumable, attempt_count
         FROM xbox_live_downloads";

    pub fn list_marketplace_items(
        &self,
        active_profile_id: Option<&str>,
        content_type_filter: Option<MarketplaceContentType>,
        search_query: Option<&str>,
    ) -> Result<Vec<MarketplaceItemRecord>, DomainError> {
        let type_str = content_type_filter.map(|c| c.as_str().to_string());
        let search_like = search_query
            .map(str::trim)
            .filter(|q| !q.is_empty())
            .map(|q| format!("%{}%", q.to_lowercase()));

        let sql = format!(
            "{}
             WHERE (?2 IS NULL OR m.content_type = ?2)
               AND (?3 IS NULL
                    OR lower(m.title) LIKE ?3
                    OR lower(m.subtitle) LIKE ?3
                    OR lower(m.description) LIKE ?3
                    OR lower(m.category) LIKE ?3)
             ORDER BY CASE m.content_type
                        WHEN 'avatar_item' THEN 0
                        WHEN 'theme' THEN 1
                        WHEN 'title_update' THEN 2
                        WHEN 'dlc' THEN 3
                        WHEN 'game' THEN 4
                        WHEN 'addon' THEN 5
                        ELSE 6
                      END,
                      m.title ASC",
            Self::MARKETPLACE_SELECT_SQL
        );

        self.db.with_connection(|conn| {
            let mut stmt = conn
                .prepare(&sql)
                .map_err(|e| DomainError::Database(e.to_string()))?;

            let rows = stmt
                .query_map(
                    params![active_profile_id.unwrap_or(""), type_str, search_like],
                    Self::map_marketplace_row,
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;

            let mut out = Vec::new();
            for r in rows {
                out.push(r.map_err(|e| DomainError::Database(e.to_string()))??);
            }
            Ok(out)
        })
    }

    pub fn list_marketplace_items_for_title(
        &self,
        active_profile_id: Option<&str>,
        title_id_hex: &str,
    ) -> Result<Vec<MarketplaceItemRecord>, DomainError> {
        let valid_tid = validate_xbox_title_id(title_id_hex)?;
        let sql = format!(
            "{}
             WHERE upper(m.title_id_hex) = ?2
             ORDER BY m.content_type ASC, m.title ASC",
            Self::MARKETPLACE_SELECT_SQL
        );
        self.db.with_connection(|conn| {
            let mut stmt = conn
                .prepare(&sql)
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let rows = stmt
                .query_map(
                    params![active_profile_id.unwrap_or(""), valid_tid],
                    Self::map_marketplace_row,
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r.map_err(|e| DomainError::Database(e.to_string()))??);
            }
            Ok(out)
        })
    }

    pub fn get_marketplace_item(
        &self,
        item_id: &str,
        active_profile_id: Option<&str>,
    ) -> Result<MarketplaceItemRecord, DomainError> {
        let sql = format!("{} WHERE m.id = ?2", Self::MARKETPLACE_SELECT_SQL);
        self.db.with_connection(|conn| {
            conn.query_row(
                &sql,
                params![active_profile_id.unwrap_or(""), item_id],
                Self::map_marketplace_row,
            )
            .optional()
            .map_err(|e| DomainError::Database(e.to_string()))?
            .transpose()?
            .ok_or_else(|| {
                DomainError::NotFound(format!("item de Marketplace '{item_id}' não encontrado"))
            })
        })
    }

    pub fn get_marketplace_item_by_slug(
        &self,
        slug: &str,
        active_profile_id: Option<&str>,
    ) -> Result<Option<MarketplaceItemRecord>, DomainError> {
        let sql = format!(
            "{} WHERE lower(m.slug) = lower(?2)",
            Self::MARKETPLACE_SELECT_SQL
        );
        self.db.with_connection(|conn| {
            conn.query_row(
                &sql,
                params![active_profile_id.unwrap_or(""), slug.trim()],
                Self::map_marketplace_row,
            )
            .optional()
            .map_err(|e| DomainError::Database(e.to_string()))?
            .transpose()
        })
    }

    pub fn register_marketplace_item(
        &self,
        input: &RegisterMarketplaceItemInput,
    ) -> Result<MarketplaceItemRecord, DomainError> {
        let slug = input.slug.trim().to_ascii_lowercase();
        if slug.is_empty()
            || slug.len() > 80
            || !slug
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_'))
        {
            return Err(DomainError::Validation(
                "slug do item Marketplace deve conter apenas letras minúsculas, números, '-' ou '_'"
                    .to_string(),
            ));
        }
        if input.title.trim().is_empty() {
            return Err(DomainError::Validation(
                "título do item Marketplace não pode estar vazio".to_string(),
            ));
        }
        let target_kind = validate_avatar_choice(
            &input.install_target_kind,
            INSTALL_TARGET_KINDS,
            "install_target_kind",
        )?;
        let origin = validate_avatar_choice(&input.source_origin, SOURCE_ORIGINS, "source_origin")?;
        let valid_tid = match input.title_id_hex.as_deref() {
            Some(t) if !t.trim().is_empty() => Some(validate_xbox_title_id(t)?),
            _ => None,
        };
        let valid_mid = match input.media_id_hex.as_deref() {
            Some(m) if !m.trim().is_empty() => Some(validate_xbox_title_id(m)?),
            _ => None,
        };
        let valid_stfs_ct = match input.stfs_content_type_hex.as_deref() {
            Some(c) if !c.trim().is_empty() => Some(validate_xbox_title_id(c)?),
            _ => None,
        };
        let id = Uuid::new_v4().to_string();
        let now = now_utc_rfc3339();
        let shots_json =
            serde_json::to_string(&input.screenshots).unwrap_or_else(|_| "[]".to_string());
        let deps_json =
            serde_json::to_string(&input.dependencies).unwrap_or_else(|_| "[]".to_string());

        let final_id = self.db.with_connection_mut(|conn| {
            conn.execute(
                "INSERT INTO xbox_live_marketplace_items (
                    id, slug, title, subtitle, description, publisher, content_type, category,
                    title_id_hex, media_id_hex, content_id_hex, stfs_content_type_hex,
                    original_filename, dependencies_json, compatibility_status,
                    avatar_offer_id_hex, avatar_asset_guid, is_available,
                    version, price_label, is_free, file_size_bytes,
                    sha256_expected, download_url, cover_path, screenshots_json,
                    xenia_compatibility_note, install_target_kind, source_origin,
                    payload_metadata_json, created_at, updated_at
                 ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8,
                    ?9, ?10, ?11, ?12,
                    ?13, ?14, ?15,
                    ?16, ?17, ?18,
                    ?19, ?20, 1, ?21,
                    ?22, ?23, ?24, ?25,
                    ?26, ?27, ?28,
                    ?29, ?30, ?30
                 )",
                params![
                    id,
                    slug,
                    input.title.trim(),
                    input.subtitle.trim(),
                    input.description.trim(),
                    if input.publisher.trim().is_empty() {
                        "Fonte Autorizada do Usuário"
                    } else {
                        input.publisher.trim()
                    },
                    input.content_type.as_str(),
                    if input.category.trim().is_empty() {
                        "Geral"
                    } else {
                        input.category.trim()
                    },
                    valid_tid,
                    valid_mid,
                    input.content_id_hex,
                    valid_stfs_ct,
                    input.original_filename,
                    deps_json,
                    if input.compatibility_status.trim().is_empty() {
                        "compatible_hub"
                    } else {
                        input.compatibility_status.trim()
                    },
                    input.avatar_offer_id_hex,
                    input.avatar_asset_guid,
                    i64::from(input.is_available),
                    if input.version.trim().is_empty() {
                        "1.0.0"
                    } else {
                        input.version.trim()
                    },
                    if input.price_label.trim().is_empty() {
                        "Grátis (Universal Live)"
                    } else {
                        input.price_label.trim()
                    },
                    input.file_size_bytes.max(0),
                    input.sha256_expected.trim().to_ascii_lowercase(),
                    input.download_url.trim(),
                    input.cover_path,
                    shots_json,
                    input.xenia_compatibility_note.trim(),
                    target_kind,
                    origin,
                    if input.payload_metadata_json.trim().is_empty() {
                        "{}"
                    } else {
                        input.payload_metadata_json.trim()
                    },
                    now,
                ],
            )
            .map_err(|e| {
                let msg = e.to_string();
                if msg.contains("UNIQUE") {
                    DomainError::Conflict(format!("slug '{slug}' já existe no Marketplace"))
                } else {
                    DomainError::Database(msg)
                }
            })?;
            Ok(id)
        })?;

        self.get_marketplace_item(&final_id, None)
    }

    pub fn acquire_entitlement(
        &self,
        profile_id: &str,
        marketplace_item_id: &str,
    ) -> Result<(), DomainError> {
        let now = now_utc_rfc3339();
        self.db.with_connection_mut(|conn| {
            conn.execute(
                "INSERT INTO xbox_live_profile_entitlements (
                    profile_id, marketplace_item_id, installed_version, install_path, acquired_at, updated_at
                 ) VALUES (?1, ?2, NULL, NULL, ?3, ?3)
                 ON CONFLICT(profile_id, marketplace_item_id) DO UPDATE SET
                    updated_at = excluded.updated_at",
                params![profile_id, marketplace_item_id, now],
            )
            .map_err(|e| DomainError::Database(format!("acquire entitlement failed: {e}")))?;
            Ok(())
        })
    }

    pub fn mark_entitlement_installed(
        &self,
        profile_id: &str,
        marketplace_item_id: &str,
        installed_version: &str,
        install_path: &str,
    ) -> Result<(), DomainError> {
        let now = now_utc_rfc3339();
        self.db.with_connection_mut(|conn| {
            conn.execute(
                "INSERT INTO xbox_live_profile_entitlements (
                    profile_id, marketplace_item_id, installed_version, install_path, acquired_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?5)
                 ON CONFLICT(profile_id, marketplace_item_id) DO UPDATE SET
                    installed_version = excluded.installed_version,
                    install_path = excluded.install_path,
                    updated_at = excluded.updated_at",
                params![profile_id, marketplace_item_id, installed_version, install_path, now],
            )
            .map_err(|e| DomainError::Database(format!("mark entitlement installed failed: {e}")))?;
            Ok(())
        })
    }

    // -------------------------------------------------------------------------
    // Unified Free Acquisition / Purchase History ($0 / 0 MSP strictly enforced)
    // -------------------------------------------------------------------------

    pub fn record_acquisition(
        &self,
        input: &RecordAcquisitionInput,
    ) -> Result<MarketplaceAcquisitionRecord, DomainError> {
        let id = Uuid::new_v4().to_string();
        let now = now_utc_rfc3339();
        let valid_tid = match input.title_id_hex.as_deref() {
            Some(t) if !t.trim().is_empty() => Some(validate_xbox_title_id(t)?),
            _ => None,
        };
        let valid_mid = match input.media_id_hex.as_deref() {
            Some(m) if !m.trim().is_empty() => Some(validate_xbox_title_id(m)?),
            _ => None,
        };
        let src = match input.acquisition_source.trim() {
            "universal_live_marketplace"
            | "retail_avatar_editor"
            | "hub_local_import"
            | "game_marketplace_ui" => input.acquisition_source.trim(),
            _ => "universal_live_marketplace",
        };
        let ist = match input.install_status.trim() {
            "acquired" | "downloading" | "installed" | "failed" => input.install_status.trim(),
            _ => "acquired",
        };
        self.db.with_connection_mut(|conn| {
            conn.execute(
                "INSERT INTO xbox_live_marketplace_acquisitions (
                    id, profile_id, item_key, marketplace_item_id, avatar_offer_id_hex,
                    title, content_type, category, title_id_hex, media_id_hex,
                    price_points, price_label, acquisition_source, install_status,
                    installed_path, sha256_verified, acquired_at, updated_at
                 ) VALUES (
                    ?1, ?2, ?3, ?4, ?5,
                    ?6, ?7, ?8, ?9, ?10,
                    0, 'Grátis', ?11, ?12,
                    ?13, ?14, ?15, ?15
                 )
                 ON CONFLICT(profile_id, item_key) DO UPDATE SET
                    marketplace_item_id = COALESCE(excluded.marketplace_item_id, xbox_live_marketplace_acquisitions.marketplace_item_id),
                    avatar_offer_id_hex = COALESCE(excluded.avatar_offer_id_hex, xbox_live_marketplace_acquisitions.avatar_offer_id_hex),
                    title = excluded.title,
                    install_status = CASE
                        WHEN excluded.install_status = 'installed' THEN 'installed'
                        WHEN xbox_live_marketplace_acquisitions.install_status = 'installed' THEN 'installed'
                        ELSE excluded.install_status
                    END,
                    installed_path = COALESCE(excluded.installed_path, xbox_live_marketplace_acquisitions.installed_path),
                    sha256_verified = COALESCE(excluded.sha256_verified, xbox_live_marketplace_acquisitions.sha256_verified),
                    updated_at = excluded.updated_at",
                params![
                    id,
                    input.profile_id,
                    input.item_key,
                    input.marketplace_item_id,
                    input.avatar_offer_id_hex,
                    input.title.trim(),
                    input.content_type.as_str(),
                    if input.category.trim().is_empty() {
                        "Geral"
                    } else {
                        input.category.trim()
                    },
                    valid_tid,
                    valid_mid,
                    src,
                    ist,
                    input.installed_path,
                    input.sha256_verified,
                    now,
                ],
            )
            .map_err(|e| DomainError::Database(format!("record acquisition failed: {e}")))?;
            Ok(())
        })?;

        self.list_acquisitions(&input.profile_id)?
            .into_iter()
            .find(|a| a.item_key == input.item_key)
            .ok_or_else(|| DomainError::NotFound("registro de aquisição não encontrado".to_string()))
    }

    pub fn list_acquisitions(
        &self,
        profile_id: &str,
    ) -> Result<Vec<MarketplaceAcquisitionRecord>, DomainError> {
        self.db.with_connection(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, profile_id, item_key, marketplace_item_id, avatar_offer_id_hex,
                            title, content_type, category, title_id_hex, media_id_hex,
                            price_points, price_label, acquisition_source, install_status,
                            installed_path, sha256_verified, acquired_at, updated_at
                     FROM xbox_live_marketplace_acquisitions
                     WHERE profile_id = ?1
                     ORDER BY acquired_at DESC
                     LIMIT 256",
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let rows = stmt
                .query_map(params![profile_id], |r| {
                    let ct_raw: String = r.get(6)?;
                    Ok(MarketplaceContentType::parse(&ct_raw).map(|content_type| {
                        MarketplaceAcquisitionRecord {
                            id: r.get(0).unwrap_or_default(),
                            profile_id: r.get(1).unwrap_or_default(),
                            item_key: r.get(2).unwrap_or_default(),
                            marketplace_item_id: r.get(3).unwrap_or(None),
                            avatar_offer_id_hex: r.get(4).unwrap_or(None),
                            title: r.get(5).unwrap_or_default(),
                            content_type,
                            category: r.get(7).unwrap_or_default(),
                            title_id_hex: r.get(8).unwrap_or(None),
                            media_id_hex: r.get(9).unwrap_or(None),
                            price_points: r.get(10).unwrap_or(0),
                            price_label: r.get(11).unwrap_or_else(|_| "Grátis".into()),
                            acquisition_source: r.get(12).unwrap_or_default(),
                            install_status: r.get(13).unwrap_or_default(),
                            installed_path: r.get(14).unwrap_or(None),
                            sha256_verified: r.get(15).unwrap_or(None),
                            acquired_at: r.get(16).unwrap_or_default(),
                            updated_at: r.get(17).unwrap_or_default(),
                        }
                    }))
                })
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row.map_err(|e| DomainError::Database(e.to_string()))??);
            }
            Ok(out)
        })
    }

    // -------------------------------------------------------------------------
    // Verified Installed Xbox 360 Packages Registry
    // -------------------------------------------------------------------------

    pub fn record_installed_package(
        &self,
        input: &RecordInstalledPackageInput,
    ) -> Result<InstalledXboxPackageRecord, DomainError> {
        let id = Uuid::new_v4().to_string();
        let now = now_utc_rfc3339();
        let valid_tid = validate_xbox_title_id(&input.title_id_hex)?;
        let valid_mid = match input.media_id_hex.as_deref() {
            Some(m) if !m.trim().is_empty() => Some(validate_xbox_title_id(m)?),
            _ => None,
        };
        let valid_ct = validate_xbox_title_id(&input.stfs_content_type_hex)?;
        let sig = match input.signature_kind.as_str() {
            "CON " | "LIVE" | "PIRS" | "RAW" => input.signature_kind.as_str(),
            _ => "RAW",
        };
        let rec_status = match input.recognition_status.as_str() {
            "installed_unverified" | "recognized_by_xenia" | "recognized_in_game" | "blocked_by_drm" => {
                input.recognition_status.as_str()
            }
            _ => "installed_unverified",
        };

        self.db.with_connection_mut(|conn| {
            conn.execute(
                "INSERT INTO xbox_live_installed_packages (
                    id, profile_id, marketplace_item_id, title_id_hex, media_id_hex,
                    content_id_hex, stfs_content_type_hex, display_name, publisher,
                    original_filename, installed_path, backup_path, file_size_bytes,
                    sha256, signature_kind, recognition_status, recognition_detail,
                    installed_at, verified_at
                 ) VALUES (
                    ?1, ?2, ?3, ?4, ?5,
                    ?6, ?7, ?8, ?9,
                    ?10, ?11, ?12, ?13,
                    ?14, ?15, ?16, ?17,
                    ?18, NULL
                 )
                 ON CONFLICT(installed_path) DO UPDATE SET
                    profile_id = COALESCE(excluded.profile_id, xbox_live_installed_packages.profile_id),
                    marketplace_item_id = COALESCE(excluded.marketplace_item_id, xbox_live_installed_packages.marketplace_item_id),
                    content_id_hex = excluded.content_id_hex,
                    display_name = excluded.display_name,
                    backup_path = COALESCE(excluded.backup_path, xbox_live_installed_packages.backup_path),
                    file_size_bytes = excluded.file_size_bytes,
                    sha256 = excluded.sha256,
                    signature_kind = excluded.signature_kind,
                    recognition_status = excluded.recognition_status,
                    recognition_detail = excluded.recognition_detail,
                    installed_at = excluded.installed_at",
                params![
                    id,
                    input.profile_id,
                    input.marketplace_item_id,
                    valid_tid,
                    valid_mid,
                    input.content_id_hex,
                    valid_ct,
                    input.display_name,
                    input.publisher,
                    input.original_filename,
                    input.installed_path,
                    input.backup_path,
                    input.file_size_bytes.max(0),
                    input.sha256,
                    sig,
                    rec_status,
                    input.recognition_detail,
                    now,
                ],
            )
            .map_err(|e| DomainError::Database(format!("record installed package failed: {e}")))?;
            Ok(())
        })?;

        self.list_installed_packages(Some(&valid_tid))?
            .into_iter()
            .find(|p| p.installed_path == input.installed_path)
            .ok_or_else(|| DomainError::NotFound("pacote instalado não encontrado".to_string()))
    }

    pub fn update_installed_package_recognition(
        &self,
        installed_path: &str,
        recognition_status: &str,
        recognition_detail: &str,
    ) -> Result<bool, DomainError> {
        let valid_st = match recognition_status {
            "installed_unverified" | "recognized_by_xenia" | "recognized_in_game" | "blocked_by_drm" => {
                recognition_status
            }
            other => {
                return Err(DomainError::Validation(format!(
                    "status de reconhecimento inválido: '{other}'"
                )));
            }
        };
        let now = now_utc_rfc3339();
        self.db.with_connection_mut(|conn| {
            let changed = conn
                .execute(
                    "UPDATE xbox_live_installed_packages
                     SET recognition_status = ?1,
                         recognition_detail = ?2,
                         verified_at = ?3
                     WHERE installed_path = ?4",
                    params![valid_st, recognition_detail, now, installed_path],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(changed > 0)
        })
    }

    pub fn list_installed_packages(
        &self,
        title_id_hex: Option<&str>,
    ) -> Result<Vec<InstalledXboxPackageRecord>, DomainError> {
        let tid_norm = match title_id_hex {
            Some(t) if !t.trim().is_empty() => Some(validate_xbox_title_id(t)?),
            _ => None,
        };
        self.db.with_connection(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, profile_id, marketplace_item_id, title_id_hex, media_id_hex,
                            content_id_hex, stfs_content_type_hex, display_name, publisher,
                            original_filename, installed_path, backup_path, file_size_bytes,
                            sha256, signature_kind, recognition_status, recognition_detail,
                            installed_at, verified_at
                     FROM xbox_live_installed_packages
                     WHERE (?1 IS NULL OR upper(title_id_hex) = ?1)
                     ORDER BY installed_at DESC
                     LIMIT 256",
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let rows = stmt
                .query_map(params![tid_norm], |r| {
                    Ok(InstalledXboxPackageRecord {
                        id: r.get(0)?,
                        profile_id: r.get(1)?,
                        marketplace_item_id: r.get(2)?,
                        title_id_hex: r.get(3)?,
                        media_id_hex: r.get(4)?,
                        content_id_hex: r.get(5)?,
                        stfs_content_type_hex: r.get(6)?,
                        display_name: r.get(7)?,
                        publisher: r.get(8)?,
                        original_filename: r.get(9)?,
                        installed_path: r.get(10)?,
                        backup_path: r.get(11)?,
                        file_size_bytes: r.get(12)?,
                        sha256: r.get(13)?,
                        signature_kind: r.get(14)?,
                        recognition_status: r.get(15)?,
                        recognition_detail: r.get(16)?,
                        installed_at: r.get(17)?,
                        verified_at: r.get(18)?,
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

    // -------------------------------------------------------------------------
    // Download Manager Queue, Deduplication, Speed & Interrupted Recovery
    // -------------------------------------------------------------------------

    pub fn find_active_download(
        &self,
        profile_id: &str,
        marketplace_item_id: &str,
    ) -> Result<Option<XboxDownloadRecord>, DomainError> {
        let sql = format!(
            "{}
             WHERE profile_id = ?1
               AND marketplace_item_id = ?2
               AND status IN ('queued', 'preparing', 'downloading', 'paused', 'verifying', 'installing')
             ORDER BY updated_at DESC
             LIMIT 1",
            Self::DOWNLOAD_SELECT_SQL
        );
        self.db.with_connection(|conn| {
            conn.query_row(
                &sql,
                params![profile_id, marketplace_item_id],
                Self::map_download_row,
            )
            .optional()
            .map_err(|e| DomainError::Database(e.to_string()))?
            .transpose()
        })
    }

    /// Recovers any downloads that were mid-flight (`preparing`, `downloading`, `verifying`,
    /// `installing`) when the Hub restarted, marking them safely `paused` (if `.part` exists
    /// and is resumable) or `failed` with a clear recovery message.
    pub fn recover_interrupted_downloads(&self) -> Result<usize, DomainError> {
        let now = now_utc_rfc3339();
        let active_rows = self.list_downloads(None)?;
        let mut recovered = 0usize;
        for dl in active_rows {
            if !matches!(
                dl.status,
                DownloadStatus::Preparing
                    | DownloadStatus::Downloading
                    | DownloadStatus::Verifying
                    | DownloadStatus::Installing
            ) {
                continue;
            }
            let has_part = !dl.local_temp_path.is_empty()
                && std::path::Path::new(&dl.local_temp_path).is_file();
            let (next_status, err_msg) = if has_part && dl.resumable {
                (
                    DownloadStatus::Paused,
                    Some("Download interrompido recuperado após reinício — pronto para retomar."),
                )
            } else {
                (
                    DownloadStatus::Failed,
                    Some("Download interrompido antes de gravar dados recuperáveis — inicie novamente."),
                )
            };
            self.db.with_connection_mut(|conn| {
                conn.execute(
                    "UPDATE xbox_live_downloads
                     SET status = ?1,
                         stage_label_pt = ?2,
                         speed_bytes_per_sec = 0,
                         error_message = ?3,
                         updated_at = ?4
                     WHERE id = ?5",
                    params![
                        next_status.as_str(),
                        next_status.label_pt_br(),
                        err_msg,
                        now,
                        dl.id,
                    ],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
                Ok(())
            })?;
            recovered += 1;
        }
        Ok(recovered)
    }

    pub fn create_download(
        &self,
        input: &CreateXboxDownloadInput,
    ) -> Result<XboxDownloadRecord, DomainError> {
        let id = Uuid::new_v4().to_string();
        let now = now_utc_rfc3339();
        self.db.with_connection_mut(|conn| {
            conn.execute(
                "INSERT INTO xbox_live_downloads (
                    id, profile_id, marketplace_item_id, title, content_type,
                    source_url, local_temp_path, installed_path, backup_path,
                    status, bytes_downloaded, total_bytes, speed_bytes_per_sec,
                    stage_label_pt, resumable, attempt_count,
                    expected_sha256, actual_sha256, integrity_verified, error_message,
                    started_at, updated_at, completed_at
                 ) VALUES (
                    ?1, ?2, ?3, ?4, ?5,
                    ?6, ?7, NULL, NULL,
                    'queued', 0, ?8, 0,
                    'Aguardando', 1, 1,
                    ?9, NULL, 0, NULL,
                    ?10, ?10, NULL
                 )",
                params![
                    id,
                    input.profile_id,
                    input.marketplace_item_id,
                    input.title,
                    input.content_type.as_str(),
                    input.source_url,
                    input.local_temp_path,
                    input.total_bytes.max(0),
                    input.expected_sha256,
                    now,
                ],
            )
            .map_err(|e| DomainError::Database(format!("create download failed: {e}")))?;
            Ok(())
        })?;
        self.get_download(&id)
    }

    pub fn update_download_progress(
        &self,
        download_id: &str,
        status: DownloadStatus,
        bytes_downloaded: i64,
        total_bytes: i64,
        local_temp_path: Option<&str>,
    ) -> Result<(), DomainError> {
        self.update_download_progress_with_speed(
            download_id,
            status,
            bytes_downloaded,
            total_bytes,
            0,
            local_temp_path,
        )
    }

    pub fn update_download_progress_with_speed(
        &self,
        download_id: &str,
        status: DownloadStatus,
        bytes_downloaded: i64,
        total_bytes: i64,
        speed_bytes_per_sec: i64,
        local_temp_path: Option<&str>,
    ) -> Result<(), DomainError> {
        let now = now_utc_rfc3339();
        self.db.with_connection_mut(|conn| {
            conn.execute(
                "UPDATE xbox_live_downloads
                 SET status = ?1,
                     stage_label_pt = ?2,
                     bytes_downloaded = ?3,
                     total_bytes = MAX(total_bytes, ?4),
                     speed_bytes_per_sec = ?5,
                     local_temp_path = COALESCE(?6, local_temp_path),
                     error_message = NULL,
                     updated_at = ?7
                 WHERE id = ?8",
                params![
                    status.as_str(),
                    status.label_pt_br(),
                    bytes_downloaded.max(0),
                    total_bytes.max(0),
                    speed_bytes_per_sec.max(0),
                    local_temp_path,
                    now,
                    download_id,
                ],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(())
        })
    }

    pub fn increment_download_attempt(&self, download_id: &str) -> Result<(), DomainError> {
        let now = now_utc_rfc3339();
        self.db.with_connection_mut(|conn| {
            conn.execute(
                "UPDATE xbox_live_downloads
                 SET attempt_count = attempt_count + 1,
                     updated_at = ?1
                 WHERE id = ?2",
                params![now, download_id],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(())
        })
    }

    pub fn mark_download_completed(
        &self,
        download_id: &str,
        bytes_downloaded: i64,
        actual_sha256: &str,
        integrity_verified: bool,
    ) -> Result<XboxDownloadRecord, DomainError> {
        let now = now_utc_rfc3339();
        self.db.with_connection_mut(|conn| {
            conn.execute(
                "UPDATE xbox_live_downloads
                 SET status = 'completed',
                     stage_label_pt = 'Concluído',
                     bytes_downloaded = ?1,
                     total_bytes = MAX(total_bytes, ?1),
                     speed_bytes_per_sec = 0,
                     actual_sha256 = ?2,
                     integrity_verified = ?3,
                     error_message = NULL,
                     updated_at = ?4,
                     completed_at = ?4
                 WHERE id = ?5",
                params![
                    bytes_downloaded.max(0),
                    actual_sha256,
                    i64::from(integrity_verified),
                    now,
                    download_id,
                ],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(())
        })?;
        self.get_download(download_id)
    }

    pub fn mark_download_installed(
        &self,
        download_id: &str,
        installed_path: &str,
        backup_path: Option<&str>,
    ) -> Result<XboxDownloadRecord, DomainError> {
        let now = now_utc_rfc3339();
        self.db.with_connection_mut(|conn| {
            conn.execute(
                "UPDATE xbox_live_downloads
                 SET status = 'installed',
                     stage_label_pt = 'Concluído',
                     speed_bytes_per_sec = 0,
                     installed_path = ?1,
                     backup_path = ?2,
                     error_message = NULL,
                     updated_at = ?3
                 WHERE id = ?4",
                params![installed_path, backup_path, now, download_id],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(())
        })?;
        self.get_download(download_id)
    }

    pub fn mark_download_status(
        &self,
        download_id: &str,
        status: DownloadStatus,
        error_message: Option<&str>,
    ) -> Result<XboxDownloadRecord, DomainError> {
        let now = now_utc_rfc3339();
        self.db.with_connection_mut(|conn| {
            conn.execute(
                "UPDATE xbox_live_downloads
                 SET status = ?1,
                     stage_label_pt = ?2,
                     speed_bytes_per_sec = CASE WHEN ?1 IN ('downloading') THEN speed_bytes_per_sec ELSE 0 END,
                     error_message = ?3,
                     updated_at = ?4
                 WHERE id = ?5",
                params![
                    status.as_str(),
                    status.label_pt_br(),
                    error_message,
                    now,
                    download_id,
                ],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(())
        })?;
        self.get_download(download_id)
    }

    pub fn get_download(&self, download_id: &str) -> Result<XboxDownloadRecord, DomainError> {
        let sql = format!("{} WHERE id = ?1", Self::DOWNLOAD_SELECT_SQL);
        self.db.with_connection(|conn| {
            conn.query_row(&sql, params![download_id], Self::map_download_row)
                .optional()
                .map_err(|e| DomainError::Database(e.to_string()))?
                .transpose()?
                .ok_or_else(|| {
                    DomainError::NotFound(format!("download '{download_id}' não encontrado"))
                })
        })
    }

    pub fn list_downloads(
        &self,
        profile_id: Option<&str>,
    ) -> Result<Vec<XboxDownloadRecord>, DomainError> {
        let sql = format!(
            "{}
             WHERE (?1 IS NULL OR profile_id = ?1)
             ORDER BY updated_at DESC
             LIMIT 64",
            Self::DOWNLOAD_SELECT_SQL
        );
        self.db.with_connection(|conn| {
            let mut stmt = conn
                .prepare(&sql)
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let rows = stmt
                .query_map(params![profile_id], Self::map_download_row)
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row.map_err(|e| DomainError::Database(e.to_string()))??);
            }
            Ok(out)
        })
    }

    // -------------------------------------------------------------------------
    // Real Network Communication Audit Logs
    // -------------------------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    pub fn record_network_log(
        &self,
        layer: NetworkLayerKind,
        method: &str,
        endpoint: &str,
        status_code: Option<i64>,
        latency_ms: Option<i64>,
        outcome: &str,
        detail: &str,
    ) -> Result<XboxNetworkLogEntry, DomainError> {
        let id = Uuid::new_v4().to_string();
        let timestamp = now_utc_rfc3339();
        let entry = XboxNetworkLogEntry {
            id: id.clone(),
            timestamp: timestamp.clone(),
            layer,
            method: method.to_string(),
            endpoint: endpoint.to_string(),
            status_code,
            latency_ms,
            outcome: outcome.to_string(),
            detail: detail.to_string(),
        };

        let _ = self.db.with_connection_mut(|conn| {
            conn.execute(
                "INSERT INTO xbox_live_network_logs (
                    id, timestamp, layer, method, endpoint, status_code, latency_ms, outcome, detail
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    id,
                    timestamp,
                    layer.as_str(),
                    method,
                    endpoint,
                    status_code,
                    latency_ms.map(|v| v.max(0)),
                    outcome,
                    detail,
                ],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;

            // Keep audit table bounded to latest 200 entries
            let _ = conn.execute(
                "DELETE FROM xbox_live_network_logs
                 WHERE id NOT IN (
                    SELECT id FROM xbox_live_network_logs ORDER BY timestamp DESC LIMIT 200
                 )",
                [],
            );
            Ok(())
        });

        Ok(entry)
    }

    pub fn list_network_logs(&self, limit: i64) -> Result<Vec<XboxNetworkLogEntry>, DomainError> {
        self.db.with_connection(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, timestamp, layer, method, endpoint, status_code, latency_ms, outcome, detail
                     FROM xbox_live_network_logs
                     ORDER BY timestamp DESC
                     LIMIT ?1",
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let rows = stmt
                .query_map(params![limit.clamp(1, 200)], |r| {
                    let layer_raw: String = r.get(2)?;
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        layer_raw,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, Option<i64>>(5)?,
                        r.get::<_, Option<i64>>(6)?,
                        r.get::<_, String>(7)?,
                        r.get::<_, String>(8)?,
                    ))
                })
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                let (id, timestamp, layer_raw, method, endpoint, status_code, latency_ms, outcome, detail) =
                    row.map_err(|e| DomainError::Database(e.to_string()))?;
                let layer = NetworkLayerKind::parse(&layer_raw)?;
                out.push(XboxNetworkLogEntry {
                    id,
                    timestamp,
                    layer,
                    method,
                    endpoint,
                    status_code,
                    latency_ms,
                    outcome,
                    detail,
                });
            }
            Ok(out)
        })
    }

    // -------------------------------------------------------------------------
    // Row Mappers
    // -------------------------------------------------------------------------

    fn map_auth_session_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<XboxAuthSessionRecord> {
        Ok(XboxAuthSessionRecord {
            id: row.get(0)?,
            profile_id: row.get(1)?,
            token_prefix: row.get(2)?,
            device_label: row.get(3)?,
            is_revoked: row.get::<_, i64>(4)? != 0,
            created_at: row.get(5)?,
            last_used_at: row.get(6)?,
            expires_at: row.get(7)?,
        })
    }

    fn map_marketplace_row(
        row: &rusqlite::Row<'_>,
    ) -> rusqlite::Result<Result<MarketplaceItemRecord, DomainError>> {
        let ct_raw: String = row.get(6)?;
        let shots_raw: String = row.get(16)?;
        let screenshots: Vec<String> = serde_json::from_str(&shots_raw).unwrap_or_default();
        let deps_raw: String = row.get(29).unwrap_or_else(|_| "[]".to_string());
        let dependencies: Vec<String> = serde_json::from_str(&deps_raw).unwrap_or_default();
        Ok(
            MarketplaceContentType::parse(&ct_raw).map(|content_type| MarketplaceItemRecord {
                id: row.get(0).unwrap_or_default(),
                slug: row.get(1).unwrap_or_default(),
                title: row.get(2).unwrap_or_default(),
                subtitle: row.get(3).unwrap_or_default(),
                description: row.get(4).unwrap_or_default(),
                publisher: row.get(5).unwrap_or_default(),
                content_type,
                category: row.get(7).unwrap_or_default(),
                title_id_hex: row.get(8).unwrap_or(None),
                media_id_hex: row.get(25).unwrap_or(None),
                content_id_hex: row.get(26).unwrap_or(None),
                stfs_content_type_hex: row.get(27).unwrap_or(None),
                original_filename: row.get(28).unwrap_or(None),
                dependencies,
                compatibility_status: row
                    .get(30)
                    .unwrap_or_else(|_| "compatible_hub".to_string()),
                avatar_offer_id_hex: row.get(31).unwrap_or(None),
                avatar_asset_guid: row.get(32).unwrap_or(None),
                is_available: row.get::<_, i64>(33).unwrap_or(1) != 0,
                version: row.get(9).unwrap_or_default(),
                price_label: row.get(10).unwrap_or_default(),
                is_free: row.get::<_, i64>(11).unwrap_or(1) != 0,
                file_size_bytes: row.get(12).unwrap_or(0),
                sha256_expected: row.get(13).unwrap_or_default(),
                download_url: row.get(14).unwrap_or_default(),
                cover_path: row.get(15).unwrap_or(None),
                screenshots,
                xenia_compatibility_note: row.get(17).unwrap_or_default(),
                install_target_kind: row.get(18).unwrap_or_default(),
                source_origin: row.get(19).unwrap_or_default(),
                payload_metadata_json: row.get(20).unwrap_or_default(),
                created_at: row.get(21).unwrap_or_default(),
                updated_at: row.get(22).unwrap_or_default(),
                owned_by_active_profile: row.get::<_, i64>(23).unwrap_or(0) != 0,
                installed_version: row.get(24).unwrap_or(None),
            }),
        )
    }

    fn map_download_row(
        row: &rusqlite::Row<'_>,
    ) -> rusqlite::Result<Result<XboxDownloadRecord, DomainError>> {
        let ct_raw: String = row.get(4)?;
        let st_raw: String = row.get(9)?;
        let downloaded: i64 = row.get(10)?;
        let total: i64 = row.get(11)?;
        let progress_percent = if total > 0 {
            ((downloaded.saturating_mul(100)) / total).clamp(0, 100)
        } else if matches!(st_raw.as_str(), "completed" | "installed") {
            100
        } else {
            0
        };
        let parsed = MarketplaceContentType::parse(&ct_raw).and_then(|content_type| {
            DownloadStatus::parse(&st_raw).map(|status| XboxDownloadRecord {
                id: row.get(0).unwrap_or_default(),
                profile_id: row.get(1).unwrap_or_default(),
                marketplace_item_id: row.get(2).unwrap_or_default(),
                title: row.get(3).unwrap_or_default(),
                content_type,
                source_url: row.get(5).unwrap_or_default(),
                local_temp_path: row.get(6).unwrap_or_default(),
                installed_path: row.get(7).unwrap_or(None),
                backup_path: row.get(8).unwrap_or(None),
                status,
                stage_label_pt: row
                    .get(20)
                    .unwrap_or_else(|_| status.label_pt_br().to_string()),
                bytes_downloaded: downloaded,
                total_bytes: total,
                speed_bytes_per_sec: row.get(19).unwrap_or(0),
                progress_percent,
                resumable: row.get::<_, i64>(21).unwrap_or(1) != 0,
                attempt_count: row.get(22).unwrap_or(1),
                expected_sha256: row.get(12).unwrap_or_default(),
                actual_sha256: row.get(13).unwrap_or(None),
                integrity_verified: row.get::<_, i64>(14).unwrap_or(0) != 0,
                error_message: row.get(15).unwrap_or(None),
                started_at: row.get(16).unwrap_or_default(),
                updated_at: row.get(17).unwrap_or_default(),
                completed_at: row.get(18).unwrap_or(None),
            })
        });
        Ok(parsed)
    }
}

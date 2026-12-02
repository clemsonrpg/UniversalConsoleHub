use std::collections::{BTreeMap, HashSet};

use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

use crate::domain::error::DomainError;
use crate::domain::player::{now_utc_rfc3339, validate_utc_timestamp};
use crate::domain::xbox_live::{
    validate_xbox_gamertag, validate_xbox_title_id, validate_xbox_xuid, XboxAchievementOrigin,
    XboxGamerZone, XboxLiveAchievementRecord, XboxLiveFriendRecord, XboxLiveGroupRecord,
    XboxLiveMessageRecord, XboxLiveProfile, XboxLiveSessionRecord, XboxLiveTitleRecord,
    XboxMessageType, XboxNativeSyncStatus, XboxPresenceState, XboxSessionMode, XboxSessionStatus,
    XboxSubscriptionState,
};

use super::manager::DatabaseManager;

#[derive(Debug, Clone)]
pub struct CreateXboxLiveProfileInput {
    pub xuid: String,
    pub gamertag: String,
    pub motto: String,
    pub bio: String,
    pub gamer_zone: XboxGamerZone,
    pub gamerpic_path: Option<String>,
    pub avatar_style_json: String,
    pub avatar_asset_pack_detected: bool,
    pub subscription_state: XboxSubscriptionState,
    pub native_sync_status: XboxNativeSyncStatus,
    pub native_profile_path: Option<String>,
    pub linked_hub_profile_id: Option<String>,
    pub set_active: bool,
    pub set_primary: bool,
}

#[derive(Debug, Clone)]
pub struct UpsertSyncedXboxProfileInput {
    pub xuid: String,
    pub gamertag: String,
    pub gamerpic_path: Option<String>,
    pub avatar_asset_pack_detected: bool,
    pub native_profile_path: Option<String>,
    pub linked_hub_profile_id: Option<String>,
}

#[derive(Debug, Clone)]
pub struct UpsertXboxTitleInput {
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
}

#[derive(Debug, Clone)]
pub struct UpsertXboxAchievementInput {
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
}

#[derive(Debug, Clone)]
pub struct AddXboxFriendInput {
    pub owner_profile_id: String,
    pub friend_profile_id: Option<String>,
    pub friend_xuid: String,
    pub friend_gamertag: String,
    pub gamerpic_path: Option<String>,
    pub gamerscore: i64,
    pub presence_state: XboxPresenceState,
    pub current_activity: String,
    pub recent_games: Vec<String>,
    pub notes: String,
}

#[derive(Debug, Clone)]
pub struct SendXboxMessageInput {
    pub sender_profile_id: Option<String>,
    pub sender_gamertag: String,
    pub recipient_profile_id: String,
    pub recipient_gamertag: String,
    pub subject: String,
    pub body: String,
    pub message_type: XboxMessageType,
}

#[derive(Debug, Clone)]
pub struct CreateXboxSessionInput {
    pub host_profile_id: String,
    pub title_id_hex: Option<String>,
    pub game_title: String,
    pub session_mode: XboxSessionMode,
    pub max_players: i64,
    pub join_code: String,
    pub endpoint_hint: String,
    pub participants: Vec<String>,
    pub notes: String,
}

#[derive(Clone)]
pub struct XboxLiveRepository {
    db: DatabaseManager,
}

impl XboxLiveRepository {
    pub fn new(db: DatabaseManager) -> Self {
        Self { db }
    }

    pub fn list_existing_xuids(&self) -> Result<HashSet<String>, DomainError> {
        self.db.with_connection(|conn| {
            let mut stmt = conn
                .prepare("SELECT xuid FROM xbox_live_profiles")
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let rows = stmt
                .query_map([], |r| r.get::<_, String>(0))
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let mut set = HashSet::new();
            for row in rows {
                set.insert(row.map_err(|e| DomainError::Database(e.to_string()))?);
            }
            Ok(set)
        })
    }

    pub fn list_profiles(&self) -> Result<Vec<XboxLiveProfile>, DomainError> {
        self.db.with_connection(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT p.id, p.xuid, p.gamertag, p.motto, p.bio, p.gamer_zone,
                            p.gamerpic_path, p.avatar_style_json, p.avatar_asset_pack_detected,
                            p.gamerscore, p.reputation_stars, p.subscription_state,
                            p.presence_state, p.presence_activity_text,
                            p.is_primary, p.is_active, p.native_sync_status,
                            p.native_profile_path, p.linked_hub_profile_id, p.settings_json,
                            p.created_at, p.updated_at,
                            COALESCE((SELECT SUM(a.gamerscore) FROM xbox_live_profile_achievements a
                                      WHERE a.profile_id = p.id AND a.is_unlocked = 1 AND a.origin = 'emulator'), 0) AS native_gs,
                            COALESCE((SELECT SUM(a.gamerscore) FROM xbox_live_profile_achievements a
                                      WHERE a.profile_id = p.id AND a.is_unlocked = 1 AND a.origin = 'local'), 0) AS hub_gs,
                            (SELECT COUNT(*) FROM xbox_live_profile_titles t WHERE t.profile_id = p.id) AS titles_cnt,
                            (SELECT COUNT(*) FROM xbox_live_profile_achievements a
                             WHERE a.profile_id = p.id AND a.is_unlocked = 1) AS ach_unlocked_cnt
                     FROM xbox_live_profiles p
                     ORDER BY p.is_active DESC, p.is_primary DESC, p.created_at ASC",
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;

            let rows = stmt
                .query_map([], Self::map_profile_row)
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row.map_err(|e| DomainError::Database(e.to_string()))??);
            }
            Ok(out)
        })
    }

    pub fn get_profile(&self, profile_id: &str) -> Result<XboxLiveProfile, DomainError> {
        self.list_profiles()?
            .into_iter()
            .find(|p| p.id == profile_id)
            .ok_or_else(|| {
                DomainError::NotFound(format!("perfil Xbox Live '{profile_id}' não encontrado"))
            })
    }

    pub fn get_profile_by_xuid(&self, xuid: &str) -> Result<Option<XboxLiveProfile>, DomainError> {
        let valid_xuid = validate_xbox_xuid(xuid)?;
        Ok(self
            .list_profiles()?
            .into_iter()
            .find(|p| p.xuid.eq_ignore_ascii_case(&valid_xuid)))
    }

    pub fn get_active_profile(&self) -> Result<Option<XboxLiveProfile>, DomainError> {
        let profiles = self.list_profiles()?;
        Ok(profiles
            .iter()
            .find(|p| p.is_active)
            .or_else(|| profiles.iter().find(|p| p.is_primary))
            .or_else(|| profiles.first())
            .cloned())
    }

    pub fn create_profile(
        &self,
        input: &CreateXboxLiveProfileInput,
    ) -> Result<XboxLiveProfile, DomainError> {
        let valid_xuid = validate_xbox_xuid(&input.xuid)?;
        let valid_gamertag = validate_xbox_gamertag(&input.gamertag)?;
        let now = now_utc_rfc3339();
        let id = Uuid::new_v4().to_string();

        self.db.with_connection_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .map_err(|e| DomainError::Database(e.to_string()))?;

            let xuid_taken: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM xbox_live_profiles WHERE upper(xuid) = upper(?1)",
                    params![valid_xuid],
                    |r| r.get(0),
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            if xuid_taken > 0 {
                return Err(DomainError::Conflict(format!(
                    "XUID '{valid_xuid}' já está em uso por outro perfil Xbox 360."
                )));
            }

            let gt_taken: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM xbox_live_profiles WHERE lower(gamertag) = lower(?1)",
                    params![valid_gamertag],
                    |r| r.get(0),
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            if gt_taken > 0 {
                return Err(DomainError::Conflict(format!(
                    "Gamertag '{valid_gamertag}' já existe neste computador."
                )));
            }

            let existing_count: i64 = tx
                .query_row("SELECT COUNT(*) FROM xbox_live_profiles", [], |r| r.get(0))
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let should_be_active = input.set_active || existing_count == 0;
            let should_be_primary = input.set_primary || existing_count == 0;

            if should_be_active {
                tx.execute("UPDATE xbox_live_profiles SET is_active = 0", [])
                    .map_err(|e| DomainError::Database(e.to_string()))?;
            }
            if should_be_primary {
                tx.execute("UPDATE xbox_live_profiles SET is_primary = 0", [])
                    .map_err(|e| DomainError::Database(e.to_string()))?;
            }

            let initial_presence = match input.subscription_state {
                XboxSubscriptionState::Offline => XboxPresenceState::Offline,
                _ => XboxPresenceState::Online,
            };

            tx.execute(
                "INSERT INTO xbox_live_profiles (
                    id, xuid, gamertag, motto, bio, gamer_zone, gamerpic_path,
                    avatar_style_json, avatar_asset_pack_detected, gamerscore, reputation_stars,
                    subscription_state, presence_state, presence_activity_text,
                    is_primary, is_active, native_sync_status, native_profile_path,
                    linked_hub_profile_id, settings_json, created_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0, 5, ?10, ?11, '', ?12, ?13, ?14, ?15, ?16, '{}', ?17, ?17)",
                params![
                    id,
                    valid_xuid,
                    valid_gamertag,
                    input.motto.trim(),
                    input.bio.trim(),
                    input.gamer_zone.as_str(),
                    input.gamerpic_path,
                    if input.avatar_style_json.trim().is_empty() {
                        "{}"
                    } else {
                        input.avatar_style_json.trim()
                    },
                    i64::from(input.avatar_asset_pack_detected),
                    input.subscription_state.as_str(),
                    initial_presence.as_str(),
                    i64::from(should_be_primary),
                    i64::from(should_be_active),
                    input.native_sync_status.as_str(),
                    input.native_profile_path,
                    input.linked_hub_profile_id,
                    now,
                ],
            )
            .map_err(|e| DomainError::Database(format!("falha ao criar perfil Xbox Live: {e}")))?;

            tx.commit()
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(())
        })?;

        self.get_profile(&id)
    }

    pub fn upsert_synced_profile(
        &self,
        input: &UpsertSyncedXboxProfileInput,
    ) -> Result<XboxLiveProfile, DomainError> {
        let valid_xuid = validate_xbox_xuid(&input.xuid)?;
        let now = now_utc_rfc3339();

        let id = self.db.with_connection_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .map_err(|e| DomainError::Database(e.to_string()))?;

            let existing: Option<(String, String)> = tx
                .query_row(
                    "SELECT id, gamertag FROM xbox_live_profiles WHERE upper(xuid) = upper(?1)",
                    params![valid_xuid],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(|e| DomainError::Database(e.to_string()))?;

            let profile_id = if let Some((existing_id, existing_gt)) = existing {
                // Only replace fallback/placeholder gamertags with a newly detected real gamertag
                let should_update_gt = !input.gamertag.trim().is_empty()
                    && !input.gamertag.starts_with("Perfil Xbox 360")
                    && (existing_gt.starts_with("Perfil Xbox 360")
                        || existing_gt.starts_with("Player"));
                let next_gt = if should_update_gt {
                    Self::ensure_unique_gamertag(&tx, &input.gamertag, Some(&existing_id))?
                } else {
                    existing_gt
                };

                tx.execute(
                    "UPDATE xbox_live_profiles
                     SET gamertag = ?1,
                         gamerpic_path = COALESCE(gamerpic_path, ?2),
                         avatar_asset_pack_detected = ?3,
                         native_sync_status = 'synced_xenia',
                         native_profile_path = COALESCE(?4, native_profile_path),
                         updated_at = ?5
                     WHERE id = ?6",
                    params![
                        next_gt,
                        input.gamerpic_path,
                        i64::from(input.avatar_asset_pack_detected),
                        input.native_profile_path,
                        now,
                        existing_id,
                    ],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
                existing_id
            } else {
                // Check if there is a pending profile with the same Gamertag awaiting native XUID binding
                let pending_match: Option<String> = tx
                    .query_row(
                        "SELECT id FROM xbox_live_profiles
                         WHERE lower(gamertag) = lower(?1) AND native_sync_status = 'pending_xenia_provision'",
                        params![input.gamertag.trim()],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(|e| DomainError::Database(e.to_string()))?;

                if let Some(pending_id) = pending_match {
                    tx.execute(
                        "UPDATE xbox_live_profiles
                         SET xuid = ?1,
                             gamerpic_path = COALESCE(gamerpic_path, ?2),
                             avatar_asset_pack_detected = ?3,
                             native_sync_status = 'synced_xenia',
                             native_profile_path = COALESCE(?4, native_profile_path),
                             updated_at = ?5
                         WHERE id = ?6",
                        params![
                            valid_xuid,
                            input.gamerpic_path,
                            i64::from(input.avatar_asset_pack_detected),
                            input.native_profile_path,
                            now,
                            pending_id,
                        ],
                    )
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                    pending_id
                } else {
                    let existing_count: i64 = tx
                        .query_row("SELECT COUNT(*) FROM xbox_live_profiles", [], |r| r.get(0))
                        .map_err(|e| DomainError::Database(e.to_string()))?;
                    let is_first = i64::from(existing_count == 0);
                    let unique_gt = Self::ensure_unique_gamertag(&tx, &input.gamertag, None)?;
                    let new_id = Uuid::new_v4().to_string();
                    tx.execute(
                        "INSERT INTO xbox_live_profiles (
                            id, xuid, gamertag, motto, bio, gamer_zone, gamerpic_path,
                            avatar_style_json, avatar_asset_pack_detected, gamerscore, reputation_stars,
                            subscription_state, presence_state, presence_activity_text,
                            is_primary, is_active, native_sync_status, native_profile_path,
                            linked_hub_profile_id, settings_json, created_at, updated_at
                         ) VALUES (?1, ?2, ?3, '', '', 'recreation', ?4, '{}', ?5, 0, 5, 'local_account', 'online', '', ?6, ?6, 'synced_xenia', ?7, ?8, '{}', ?9, ?9)",
                        params![
                            new_id,
                            valid_xuid,
                            unique_gt,
                            input.gamerpic_path,
                            i64::from(input.avatar_asset_pack_detected),
                            is_first,
                            input.native_profile_path,
                            input.linked_hub_profile_id,
                            now,
                        ],
                    )
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                    new_id
                }
            };

            tx.commit()
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(profile_id)
        })?;

        self.get_profile(&id)
    }

    pub fn mark_unseen_native_profiles_missing(
        &self,
        seen_xuids: &HashSet<String>,
    ) -> Result<usize, DomainError> {
        let now = now_utc_rfc3339();
        self.db.with_connection_mut(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, xuid FROM xbox_live_profiles WHERE native_sync_status = 'synced_xenia'",
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let rows: Vec<(String, String)> = stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .map_err(|e| DomainError::Database(e.to_string()))?
                .filter_map(Result::ok)
                .collect();
            drop(stmt);

            let mut changed = 0usize;
            for (id, xuid) in rows {
                if !seen_xuids.contains(&xuid.to_ascii_uppercase()) {
                    conn.execute(
                        "UPDATE xbox_live_profiles SET native_sync_status = 'missing_on_disk', updated_at = ?1 WHERE id = ?2",
                        params![now, id],
                    )
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                    changed += 1;
                }
            }
            Ok(changed)
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_profile_identity(
        &self,
        profile_id: &str,
        gamertag: &str,
        motto: &str,
        bio: &str,
        gamer_zone: XboxGamerZone,
        avatar_style_json: Option<&str>,
        settings_json: Option<&str>,
    ) -> Result<XboxLiveProfile, DomainError> {
        let valid_gt = validate_xbox_gamertag(gamertag)?;
        let now = now_utc_rfc3339();
        self.db.with_connection_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .map_err(|e| DomainError::Database(e.to_string()))?;

            let existing: Option<(String, String, i64)> = tx
                .query_row(
                    "SELECT xuid, gamertag, is_primary FROM xbox_live_profiles WHERE id = ?1",
                    params![profile_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let Some((profile_xuid, old_gamertag, is_primary)) = existing else {
                return Err(DomainError::NotFound(format!(
                    "perfil Xbox Live '{profile_id}' não encontrado"
                )));
            };

            let local_conflict: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM xbox_live_profiles
                     WHERE lower(gamertag) = lower(?1)
                       AND id != ?2
                       AND upper(xuid) != upper(?3)",
                    params![valid_gt, profile_id, profile_xuid],
                    |r| r.get(0),
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            if local_conflict > 0 {
                return Err(DomainError::Conflict(format!(
                    "Gamertag '{valid_gt}' já está em uso por outro perfil local."
                )));
            }

            let lan_conflict: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM xbox_lan_peers
                     WHERE trust_status = 'paired'
                       AND trim(active_gamertag) != ''
                       AND lower(active_gamertag) = lower(?1)
                       AND upper(active_profile_xuid) != upper(?2)",
                    params![valid_gt, profile_xuid],
                    |r| r.get(0),
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            if lan_conflict > 0 {
                return Err(DomainError::Conflict(format!(
                    "Gamertag '{valid_gt}' já está em uso por um jogador LAN pareado."
                )));
            }

            let updated = tx
                .execute(
                    "UPDATE xbox_live_profiles
                     SET gamertag = ?1,
                         motto = ?2,
                         bio = ?3,
                         gamer_zone = ?4,
                         avatar_style_json = COALESCE(?5, avatar_style_json),
                         settings_json = COALESCE(?6, settings_json),
                         updated_at = ?7
                     WHERE id = ?8",
                    params![
                        valid_gt,
                        motto.trim(),
                        bio.trim(),
                        gamer_zone.as_str(),
                        avatar_style_json,
                        settings_json,
                        now,
                        profile_id,
                    ],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            if updated == 0 {
                return Err(DomainError::NotFound(format!(
                    "perfil Xbox Live '{profile_id}' não encontrado"
                )));
            }

            // Propagate Gamertag rename atomically across active Party memberships,
            // cached Friends display rows, and primary LAN identity.
            if old_gamertag != valid_gt {
                let _ = tx.execute(
                    "UPDATE xbox_live_party_members
                     SET member_gamertag = ?1
                     WHERE upper(member_xuid) = upper(?2)
                       AND party_id IN (SELECT id FROM xbox_live_parties WHERE status != 'closed')",
                    params![valid_gt, profile_xuid],
                );
                let _ = tx.execute(
                    "UPDATE xbox_live_parties
                     SET leader_gamertag = ?1, updated_at = ?2
                     WHERE upper(leader_xuid) = upper(?3) AND status != 'closed'",
                    params![valid_gt, now, profile_xuid],
                );
                let _ = tx.execute(
                    "UPDATE xbox_live_friends
                     SET friend_gamertag = ?1
                     WHERE upper(friend_xuid) = upper(?2) OR friend_profile_id = ?3",
                    params![valid_gt, profile_xuid, profile_id],
                );
                if is_primary != 0 {
                    let _ = tx.execute(
                        "UPDATE xbox_lan_identity
                         SET display_name = ?1, updated_at = ?2
                         WHERE id = 1",
                        params![valid_gt, now],
                    );
                }
            }
            tx.commit()
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(())
        })?;
        self.get_profile(profile_id)
    }

    pub fn update_profile_gamerpic(
        &self,
        profile_id: &str,
        gamerpic_path: Option<&str>,
    ) -> Result<XboxLiveProfile, DomainError> {
        let now = now_utc_rfc3339();
        self.db.with_connection_mut(|conn| {
            let updated = conn
                .execute(
                    "UPDATE xbox_live_profiles SET gamerpic_path = ?1, updated_at = ?2 WHERE id = ?3",
                    params![gamerpic_path, now, profile_id],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            if updated == 0 {
                return Err(DomainError::NotFound(format!(
                    "perfil Xbox Live '{profile_id}' não encontrado"
                )));
            }
            Ok(())
        })?;
        self.get_profile(profile_id)
    }

    pub fn update_profile_native_binding(
        &self,
        profile_id: &str,
        new_xuid: &str,
        status: XboxNativeSyncStatus,
        native_profile_path: Option<&str>,
    ) -> Result<XboxLiveProfile, DomainError> {
        let valid_xuid = validate_xbox_xuid(new_xuid)?;
        let now = now_utc_rfc3339();
        self.db.with_connection_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let conflict: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM xbox_live_profiles WHERE upper(xuid) = upper(?1) AND id != ?2",
                    params![valid_xuid, profile_id],
                    |r| r.get(0),
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            if conflict > 0 {
                return Err(DomainError::Conflict(format!(
                    "XUID '{valid_xuid}' já pertence a outro perfil."
                )));
            }
            let updated = tx
                .execute(
                    "UPDATE xbox_live_profiles
                     SET xuid = ?1,
                         native_sync_status = ?2,
                         native_profile_path = COALESCE(?3, native_profile_path),
                         updated_at = ?4
                     WHERE id = ?5",
                    params![valid_xuid, status.as_str(), native_profile_path, now, profile_id],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            if updated == 0 {
                return Err(DomainError::NotFound(format!(
                    "perfil Xbox Live '{profile_id}' não encontrado"
                )));
            }
            tx.commit()
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(())
        })?;
        self.get_profile(profile_id)
    }

    pub fn set_active_profile(&self, profile_id: &str) -> Result<XboxLiveProfile, DomainError> {
        let now = now_utc_rfc3339();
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
            tx.execute("UPDATE xbox_live_profiles SET is_active = 0", [])
                .map_err(|e| DomainError::Database(e.to_string()))?;
            tx.execute(
                "UPDATE xbox_live_profiles SET is_active = 1, updated_at = ?1 WHERE id = ?2",
                params![now, profile_id],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;
            tx.commit()
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(())
        })?;
        self.get_profile(profile_id)
    }

    pub fn set_primary_profile(&self, profile_id: &str) -> Result<XboxLiveProfile, DomainError> {
        let now = now_utc_rfc3339();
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
            tx.execute("UPDATE xbox_live_profiles SET is_primary = 0", [])
                .map_err(|e| DomainError::Database(e.to_string()))?;
            tx.execute(
                "UPDATE xbox_live_profiles SET is_primary = 1, updated_at = ?1 WHERE id = ?2",
                params![now, profile_id],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;
            tx.commit()
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(())
        })?;
        self.get_profile(profile_id)
    }

    pub fn set_subscription_state(
        &self,
        profile_id: &str,
        state: XboxSubscriptionState,
    ) -> Result<XboxLiveProfile, DomainError> {
        let now = now_utc_rfc3339();
        self.db.with_connection_mut(|conn| {
            let updated = if state == XboxSubscriptionState::Offline {
                conn.execute(
                    "UPDATE xbox_live_profiles
                     SET subscription_state = ?1, presence_state = 'offline', presence_activity_text = '', updated_at = ?2
                     WHERE id = ?3",
                    params![state.as_str(), now, profile_id],
                )
            } else {
                conn.execute(
                    "UPDATE xbox_live_profiles
                     SET subscription_state = ?1,
                         presence_state = CASE WHEN presence_state = 'offline' THEN 'online' ELSE presence_state END,
                         updated_at = ?2
                     WHERE id = ?3",
                    params![state.as_str(), now, profile_id],
                )
            }
            .map_err(|e| DomainError::Database(e.to_string()))?;

            if updated == 0 {
                return Err(DomainError::NotFound(format!(
                    "perfil Xbox Live '{profile_id}' não encontrado"
                )));
            }
            Ok(())
        })?;
        self.get_profile(profile_id)
    }

    pub fn set_presence_state(
        &self,
        profile_id: &str,
        state: XboxPresenceState,
        activity_text: &str,
    ) -> Result<XboxLiveProfile, DomainError> {
        let now = now_utc_rfc3339();
        self.db.with_connection_mut(|conn| {
            let updated = conn
                .execute(
                    "UPDATE xbox_live_profiles
                     SET presence_state = ?1, presence_activity_text = ?2, updated_at = ?3
                     WHERE id = ?4",
                    params![state.as_str(), activity_text.trim(), now, profile_id],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            if updated == 0 {
                return Err(DomainError::NotFound(format!(
                    "perfil Xbox Live '{profile_id}' não encontrado"
                )));
            }
            Ok(())
        })?;
        self.get_profile(profile_id)
    }

    pub fn delete_profile(&self, profile_id: &str) -> Result<(), DomainError> {
        let now = now_utc_rfc3339();
        self.db.with_connection_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .map_err(|e| DomainError::Database(e.to_string()))?;

            let target: Option<(i64, i64)> = tx
                .query_row(
                    "SELECT is_active, is_primary FROM xbox_live_profiles WHERE id = ?1",
                    params![profile_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(|e| DomainError::Database(e.to_string()))?;

            let Some((was_active, was_primary)) = target else {
                return Err(DomainError::NotFound(format!(
                    "perfil Xbox Live '{profile_id}' não encontrado"
                )));
            };

            tx.execute(
                "DELETE FROM xbox_live_profiles WHERE id = ?1",
                params![profile_id],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;

            if was_active != 0 {
                if let Some(replacement) = tx
                    .query_row(
                        "SELECT id FROM xbox_live_profiles ORDER BY is_primary DESC, created_at ASC LIMIT 1",
                        [],
                        |r| r.get::<_, String>(0),
                    )
                    .optional()
                    .map_err(|e| DomainError::Database(e.to_string()))?
                {
                    tx.execute(
                        "UPDATE xbox_live_profiles SET is_active = 1, updated_at = ?1 WHERE id = ?2",
                        params![now, replacement],
                    )
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                }
            }

            if was_primary != 0 {
                if let Some(replacement) = tx
                    .query_row(
                        "SELECT id FROM xbox_live_profiles ORDER BY is_active DESC, created_at ASC LIMIT 1",
                        [],
                        |r| r.get::<_, String>(0),
                    )
                    .optional()
                    .map_err(|e| DomainError::Database(e.to_string()))?
                {
                    tx.execute(
                        "UPDATE xbox_live_profiles SET is_primary = 1, updated_at = ?1 WHERE id = ?2",
                        params![now, replacement],
                    )
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                }
            }

            tx.commit()
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(())
        })
    }

    pub fn upsert_profile_title(
        &self,
        input: &UpsertXboxTitleInput,
    ) -> Result<XboxLiveTitleRecord, DomainError> {
        let title_id = validate_xbox_title_id(&input.title_id_hex)?;
        if let Some(ts) = input.last_played_at.as_deref() {
            validate_utc_timestamp(ts)?;
        }
        let now = now_utc_rfc3339();
        let new_id = Uuid::new_v4().to_string();

        self.db.with_connection_mut(|conn| {
            conn.execute(
                "INSERT INTO xbox_live_profile_titles (
                    id, profile_id, title_id_hex, game_id, title_name, icon_path,
                    achievements_unlocked, achievements_total, gamerscore_earned, gamerscore_possible,
                    playtime_seconds, last_played_at, source_origin, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
                 ON CONFLICT(profile_id, title_id_hex) DO UPDATE SET
                    game_id = COALESCE(excluded.game_id, xbox_live_profile_titles.game_id),
                    title_name = CASE
                        WHEN length(trim(excluded.title_name)) > 0 THEN excluded.title_name
                        ELSE xbox_live_profile_titles.title_name
                    END,
                    icon_path = COALESCE(excluded.icon_path, xbox_live_profile_titles.icon_path),
                    achievements_unlocked = MAX(xbox_live_profile_titles.achievements_unlocked, excluded.achievements_unlocked),
                    achievements_total = MAX(xbox_live_profile_titles.achievements_total, excluded.achievements_total),
                    gamerscore_earned = MAX(xbox_live_profile_titles.gamerscore_earned, excluded.gamerscore_earned),
                    gamerscore_possible = MAX(xbox_live_profile_titles.gamerscore_possible, excluded.gamerscore_possible),
                    playtime_seconds = MAX(xbox_live_profile_titles.playtime_seconds, excluded.playtime_seconds),
                    last_played_at = COALESCE(
                        CASE
                            WHEN xbox_live_profile_titles.last_played_at IS NULL THEN excluded.last_played_at
                            WHEN excluded.last_played_at IS NULL THEN xbox_live_profile_titles.last_played_at
                            WHEN excluded.last_played_at > xbox_live_profile_titles.last_played_at THEN excluded.last_played_at
                            ELSE xbox_live_profile_titles.last_played_at
                        END,
                        xbox_live_profile_titles.last_played_at
                    ),
                    updated_at = excluded.updated_at",
                params![
                    new_id,
                    input.profile_id,
                    title_id,
                    input.game_id,
                    input.title_name.trim(),
                    input.icon_path,
                    input.achievements_unlocked.max(0),
                    input.achievements_total.max(0),
                    input.gamerscore_earned.max(0),
                    input.gamerscore_possible.max(0),
                    input.playtime_seconds.max(0),
                    input.last_played_at,
                    input.source_origin.as_str(),
                    now,
                ],
            )
            .map_err(|e| DomainError::Database(format!("upsert xbox title failed: {e}")))?;

            conn.query_row(
                "SELECT id, profile_id, title_id_hex, game_id, title_name, icon_path,
                        achievements_unlocked, achievements_total, gamerscore_earned, gamerscore_possible,
                        playtime_seconds, last_played_at, source_origin, updated_at
                 FROM xbox_live_profile_titles
                 WHERE profile_id = ?1 AND title_id_hex = ?2",
                params![input.profile_id, title_id],
                Self::map_title_row,
            )
            .map_err(|e| DomainError::Database(e.to_string()))?
        })
    }

    pub fn list_profile_titles(
        &self,
        profile_id: &str,
    ) -> Result<Vec<XboxLiveTitleRecord>, DomainError> {
        self.db.with_connection(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, profile_id, title_id_hex, game_id, title_name, icon_path,
                            achievements_unlocked, achievements_total, gamerscore_earned, gamerscore_possible,
                            playtime_seconds, last_played_at, source_origin, updated_at
                     FROM xbox_live_profile_titles
                     WHERE profile_id = ?1
                     ORDER BY last_played_at DESC, gamerscore_earned DESC, title_name ASC",
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let rows = stmt
                .query_map(params![profile_id], Self::map_title_row)
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row.map_err(|e| DomainError::Database(e.to_string()))??);
            }
            Ok(out)
        })
    }

    /// Idempotently upserts an Xbox 360 achievement for `profile_id`.
    /// Never regresses an already-unlocked achievement back to locked, preserves the earliest
    /// unlock timestamp, and never mutates `origin` (enforced both here and by SQLite trigger).
    pub fn upsert_profile_achievement(
        &self,
        input: &UpsertXboxAchievementInput,
    ) -> Result<(XboxLiveAchievementRecord, bool), DomainError> {
        let title_id = validate_xbox_title_id(&input.title_id_hex)?;
        if input.name.trim().is_empty() {
            return Err(DomainError::Validation(
                "nome da conquista não pode estar vazio".to_string(),
            ));
        }
        if let Some(ts) = input.unlocked_at.as_deref() {
            validate_utc_timestamp(ts)?;
        }
        let now = now_utc_rfc3339();
        let new_id = Uuid::new_v4().to_string();

        self.db.with_connection_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .map_err(|e| DomainError::Database(e.to_string()))?;

            let prev: Option<(String, i64, Option<String>)> = tx
                .query_row(
                    "SELECT id, is_unlocked, unlocked_at
                     FROM xbox_live_profile_achievements
                     WHERE profile_id = ?1 AND title_id_hex = ?2 AND achievement_id = ?3 AND origin = ?4",
                    params![
                        input.profile_id,
                        title_id,
                        input.achievement_id,
                        input.origin.as_str(),
                    ],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()
                .map_err(|e| DomainError::Database(e.to_string()))?;

            let (newly_unlocked, final_unlocked, final_ts) = match prev {
                None => (
                    input.is_unlocked,
                    input.is_unlocked,
                    if input.is_unlocked {
                        input.unlocked_at.clone().or_else(|| Some(now.clone()))
                    } else {
                        None
                    },
                ),
                Some((_, was_unlocked, prev_ts)) => {
                    let was_u = was_unlocked != 0;
                    let became_u = !was_u && input.is_unlocked;
                    let next_u = was_u || input.is_unlocked;
                    let next_ts = if next_u {
                        match (prev_ts, input.unlocked_at.clone()) {
                            (Some(a), Some(b)) => Some(if b < a { b } else { a }),
                            (Some(a), None) => Some(a),
                            (None, Some(b)) => Some(b),
                            (None, None) => Some(now.clone()),
                        }
                    } else {
                        None
                    };
                    (became_u, next_u, next_ts)
                }
            };

            tx.execute(
                "INSERT INTO xbox_live_profile_achievements (
                    id, profile_id, title_id_hex, title_name, achievement_id, name,
                    description, locked_description, gamerscore, is_secret, is_unlocked,
                    unlocked_at, icon_path, origin, rarity_label, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
                 ON CONFLICT(profile_id, title_id_hex, achievement_id, origin) DO UPDATE SET
                    title_name = CASE WHEN length(trim(excluded.title_name)) > 0 THEN excluded.title_name ELSE xbox_live_profile_achievements.title_name END,
                    name = excluded.name,
                    description = excluded.description,
                    locked_description = excluded.locked_description,
                    gamerscore = excluded.gamerscore,
                    is_secret = excluded.is_secret,
                    is_unlocked = excluded.is_unlocked,
                    unlocked_at = excluded.unlocked_at,
                    icon_path = COALESCE(excluded.icon_path, xbox_live_profile_achievements.icon_path),
                    rarity_label = COALESCE(excluded.rarity_label, xbox_live_profile_achievements.rarity_label),
                    updated_at = excluded.updated_at",
                params![
                    new_id,
                    input.profile_id,
                    title_id,
                    input.title_name.trim(),
                    input.achievement_id.max(0),
                    input.name.trim(),
                    input.description.trim(),
                    input.locked_description.trim(),
                    input.gamerscore.max(0),
                    i64::from(input.is_secret),
                    i64::from(final_unlocked),
                    final_ts,
                    input.icon_path,
                    input.origin.as_str(),
                    input.rarity_label,
                    now,
                ],
            )
            .map_err(|e| DomainError::Database(format!("upsert xbox achievement failed: {e}")))?;

            let rec = tx
                .query_row(
                    "SELECT id, profile_id, title_id_hex, title_name, achievement_id, name,
                            description, locked_description, gamerscore, is_secret, is_unlocked,
                            unlocked_at, icon_path, origin, rarity_label, updated_at
                     FROM xbox_live_profile_achievements
                     WHERE profile_id = ?1 AND title_id_hex = ?2 AND achievement_id = ?3 AND origin = ?4",
                    params![
                        input.profile_id,
                        title_id,
                        input.achievement_id,
                        input.origin.as_str(),
                    ],
                    Self::map_achievement_row,
                )
                .map_err(|e| DomainError::Database(e.to_string()))??;

            tx.commit()
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok((rec, newly_unlocked))
        })
    }

    pub fn list_profile_achievements(
        &self,
        profile_id: &str,
        title_id_hex: Option<&str>,
    ) -> Result<Vec<XboxLiveAchievementRecord>, DomainError> {
        let normalized_title = match title_id_hex {
            Some(t) if !t.trim().is_empty() => Some(validate_xbox_title_id(t)?),
            _ => None,
        };
        self.db.with_connection(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, profile_id, title_id_hex, title_name, achievement_id, name,
                            description, locked_description, gamerscore, is_secret, is_unlocked,
                            unlocked_at, icon_path, origin, rarity_label, updated_at
                     FROM xbox_live_profile_achievements
                     WHERE profile_id = ?1
                       AND (?2 IS NULL OR title_id_hex = ?2)
                     ORDER BY is_unlocked DESC, unlocked_at DESC, title_name ASC, achievement_id ASC",
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let rows = stmt
                .query_map(params![profile_id, normalized_title], Self::map_achievement_row)
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row.map_err(|e| DomainError::Database(e.to_string()))??);
            }
            Ok(out)
        })
    }

    /// Recomputes per-title counters and total Gamerscore for `profile_id` from real unlocked rows.
    pub fn recompute_profile_gamerscore(&self, profile_id: &str) -> Result<i64, DomainError> {
        let now = now_utc_rfc3339();
        self.db.with_connection_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .map_err(|e| DomainError::Database(e.to_string()))?;

            // Aggregate per-title achievements
            let mut stmt = tx
                .prepare(
                    "SELECT title_id_hex,
                            COUNT(*) AS total_cnt,
                            SUM(CASE WHEN is_unlocked = 1 THEN 1 ELSE 0 END) AS unlocked_cnt,
                            COALESCE(SUM(gamerscore), 0) AS possible_gs,
                            COALESCE(SUM(CASE WHEN is_unlocked = 1 THEN gamerscore ELSE 0 END), 0) AS earned_gs
                     FROM xbox_live_profile_achievements
                     WHERE profile_id = ?1
                     GROUP BY title_id_hex",
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let title_aggs: Vec<(String, i64, i64, i64, i64)> = stmt
                .query_map(params![profile_id], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
                })
                .map_err(|e| DomainError::Database(e.to_string()))?
                .filter_map(Result::ok)
                .collect();
            drop(stmt);

            let mut titles_with_rows: HashSet<String> = HashSet::new();
            let mut total_gs = 0i64;
            for (tid, total_cnt, unlocked_cnt, possible_gs, earned_gs) in title_aggs {
                titles_with_rows.insert(tid.clone());
                total_gs += earned_gs;
                tx.execute(
                    "UPDATE xbox_live_profile_titles
                     SET achievements_unlocked = ?1,
                         achievements_total = MAX(achievements_total, ?2),
                         gamerscore_earned = ?3,
                         gamerscore_possible = MAX(gamerscore_possible, ?4),
                         updated_at = ?5
                     WHERE profile_id = ?6 AND title_id_hex = ?7",
                    params![
                        unlocked_cnt,
                        total_cnt,
                        earned_gs,
                        possible_gs,
                        now,
                        profile_id,
                        tid,
                    ],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            }

            // Include native FFFE07D1.gpd title Gamerscore for titles without individual achievement rows
            let mut tstmt = tx
                .prepare(
                    "SELECT title_id_hex, gamerscore_earned
                     FROM xbox_live_profile_titles
                     WHERE profile_id = ?1",
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let extra_titles: Vec<(String, i64)> = tstmt
                .query_map(params![profile_id], |r| Ok((r.get(0)?, r.get(1)?)))
                .map_err(|e| DomainError::Database(e.to_string()))?
                .filter_map(Result::ok)
                .collect();
            drop(tstmt);

            for (tid, earned) in extra_titles {
                if !titles_with_rows.contains(&tid) {
                    total_gs += earned.max(0);
                }
            }

            tx.execute(
                "UPDATE xbox_live_profiles SET gamerscore = ?1, updated_at = ?2 WHERE id = ?3",
                params![total_gs, now, profile_id],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;

            let _ = tx.execute(
                "UPDATE xbox_live_friends
                 SET gamerscore = ?1
                 WHERE friend_profile_id = ?2
                    OR upper(friend_xuid) = (SELECT upper(xuid) FROM xbox_live_profiles WHERE id = ?2)",
                params![total_gs, profile_id],
            );

            tx.commit()
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(total_gs)
        })
    }

    pub fn add_friend(
        &self,
        input: &AddXboxFriendInput,
    ) -> Result<XboxLiveFriendRecord, DomainError> {
        let valid_xuid = validate_xbox_xuid(&input.friend_xuid)?;
        let valid_gt = validate_xbox_gamertag(&input.friend_gamertag)?;
        let now = now_utc_rfc3339();
        let id = Uuid::new_v4().to_string();
        let recent_json =
            serde_json::to_string(&input.recent_games).unwrap_or_else(|_| "[]".to_string());

        self.db.with_connection_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .map_err(|e| DomainError::Database(e.to_string()))?;

            let owner_xuid: String = tx
                .query_row(
                    "SELECT xuid FROM xbox_live_profiles WHERE id = ?1",
                    params![input.owner_profile_id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| DomainError::Database(e.to_string()))?
                .ok_or_else(|| {
                    DomainError::NotFound(format!(
                        "perfil Xbox Live '{}' não encontrado",
                        input.owner_profile_id
                    ))
                })?;
            if owner_xuid.eq_ignore_ascii_case(&valid_xuid) {
                return Err(DomainError::Validation(
                    "não é possível adicionar o próprio perfil como amigo".to_string(),
                ));
            }

            let linked_profile_id: Option<String> = input.friend_profile_id.clone().or_else(|| {
                tx.query_row(
                    "SELECT id FROM xbox_live_profiles WHERE upper(xuid) = upper(?1)",
                    params![valid_xuid],
                    |r| r.get(0),
                )
                .optional()
                .ok()
                .flatten()
            });

            tx.execute(
                "INSERT INTO xbox_live_friends (
                    id, owner_profile_id, friend_profile_id, friend_xuid, friend_gamertag,
                    gamerpic_path, gamerscore, presence_state, current_activity,
                    recent_games_json, is_favorite, notes, added_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 0, ?11, ?12)",
                params![
                    id,
                    input.owner_profile_id,
                    linked_profile_id,
                    valid_xuid,
                    valid_gt,
                    input.gamerpic_path,
                    input.gamerscore.max(0),
                    input.presence_state.as_str(),
                    input.current_activity.trim(),
                    recent_json,
                    input.notes.trim(),
                    now,
                ],
            )
            .map_err(|e| {
                let msg = e.to_string();
                if msg.contains("UNIQUE") {
                    DomainError::Conflict(format!(
                        "'{valid_gt}' ({valid_xuid}) já está na sua lista de amigos."
                    ))
                } else {
                    DomainError::Database(msg)
                }
            })?;

            tx.commit()
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(())
        })?;

        self.list_friends(&input.owner_profile_id)?
            .into_iter()
            .find(|f| f.id == id)
            .ok_or_else(|| {
                DomainError::NotFound("amigo recém-adicionado não encontrado".to_string())
            })
    }

    pub fn remove_friend(
        &self,
        owner_profile_id: &str,
        friend_id: &str,
    ) -> Result<(), DomainError> {
        self.db.with_connection_mut(|conn| {
            let deleted = conn
                .execute(
                    "DELETE FROM xbox_live_friends WHERE id = ?1 AND owner_profile_id = ?2",
                    params![friend_id, owner_profile_id],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            if deleted == 0 {
                return Err(DomainError::NotFound(format!(
                    "amigo '{friend_id}' não encontrado para este perfil"
                )));
            }
            Ok(())
        })
    }

    pub fn list_friends(
        &self,
        owner_profile_id: &str,
    ) -> Result<Vec<XboxLiveFriendRecord>, DomainError> {
        self.db.with_connection(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT f.id, f.owner_profile_id, f.friend_profile_id, f.friend_xuid,
                            COALESCE(lp.gamertag, f.friend_gamertag) AS gt,
                            COALESCE(lp.gamerpic_path, f.gamerpic_path) AS gp,
                            COALESCE(lp.gamerscore, f.gamerscore) AS gs,
                            COALESCE(lp.presence_state, f.presence_state) AS pres,
                            COALESCE(NULLIF(lp.presence_activity_text, ''), f.current_activity) AS act,
                            f.recent_games_json, f.is_favorite, f.notes, f.added_at
                     FROM xbox_live_friends f
                     LEFT JOIN xbox_live_profiles lp ON lp.id = f.friend_profile_id
                     WHERE f.owner_profile_id = ?1
                     ORDER BY f.is_favorite DESC, gt ASC",
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;

            struct RawFriendRow {
                id: String,
                owner_profile_id: String,
                friend_profile_id: Option<String>,
                friend_xuid: String,
                friend_gamertag: String,
                gamerpic_path: Option<String>,
                gamerscore: i64,
                presence_state: String,
                current_activity: String,
                recent_games_json: String,
                is_favorite: i64,
                notes: String,
                added_at: String,
            }

            let raw_rows: Vec<RawFriendRow> = stmt
                .query_map(params![owner_profile_id], |r| {
                    Ok(RawFriendRow {
                        id: r.get(0)?,
                        owner_profile_id: r.get(1)?,
                        friend_profile_id: r.get(2)?,
                        friend_xuid: r.get(3)?,
                        friend_gamertag: r.get(4)?,
                        gamerpic_path: r.get(5)?,
                        gamerscore: r.get(6)?,
                        presence_state: r.get(7)?,
                        current_activity: r.get(8)?,
                        recent_games_json: r.get(9)?,
                        is_favorite: r.get(10)?,
                        notes: r.get(11)?,
                        added_at: r.get(12)?,
                    })
                })
                .map_err(|e| DomainError::Database(e.to_string()))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| DomainError::Database(e.to_string()))?;
            drop(stmt);

            let mut out = Vec::with_capacity(raw_rows.len());
            for row in raw_rows {
                let recent_games = if let Some(ref linked_id) = row.friend_profile_id {
                    let mut tstmt = conn
                        .prepare(
                            "SELECT title_name FROM xbox_live_profile_titles
                             WHERE profile_id = ?1
                             ORDER BY last_played_at DESC, updated_at DESC
                             LIMIT 4",
                        )
                        .map_err(|e| DomainError::Database(e.to_string()))?;
                    let titles: Vec<String> = tstmt
                        .query_map(params![linked_id], |r| r.get(0))
                        .map_err(|e| DomainError::Database(e.to_string()))?
                        .filter_map(Result::ok)
                        .collect();
                    if titles.is_empty() {
                        serde_json::from_str::<Vec<String>>(&row.recent_games_json)
                            .unwrap_or_default()
                    } else {
                        titles
                    }
                } else {
                    serde_json::from_str::<Vec<String>>(&row.recent_games_json).unwrap_or_default()
                };

                out.push(XboxLiveFriendRecord {
                    id: row.id,
                    owner_profile_id: row.owner_profile_id,
                    friend_profile_id: row.friend_profile_id,
                    friend_xuid: row.friend_xuid,
                    friend_gamertag: row.friend_gamertag,
                    gamerpic_path: row.gamerpic_path,
                    gamerscore: row.gamerscore,
                    presence_state: XboxPresenceState::parse(&row.presence_state)?,
                    current_activity: row.current_activity,
                    recent_games,
                    is_favorite: row.is_favorite != 0,
                    notes: row.notes,
                    added_at: row.added_at,
                });
            }
            Ok(out)
        })
    }

    pub fn create_group(
        &self,
        owner_profile_id: &str,
        name: &str,
        description: &str,
    ) -> Result<XboxLiveGroupRecord, DomainError> {
        let trimmed = name.trim();
        if trimmed.is_empty() || trimmed.len() > 48 {
            return Err(DomainError::Validation(
                "nome do grupo local deve ter entre 1 e 48 caracteres".to_string(),
            ));
        }
        let now = now_utc_rfc3339();
        let id = Uuid::new_v4().to_string();
        self.db.with_connection_mut(|conn| {
            conn.execute(
                "INSERT INTO xbox_live_groups (id, owner_profile_id, name, description, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
                params![id, owner_profile_id, trimmed, description.trim(), now],
            )
            .map_err(|e| {
                if e.to_string().contains("UNIQUE") {
                    DomainError::Conflict(format!("grupo '{trimmed}' já existe neste perfil."))
                } else {
                    DomainError::Database(e.to_string())
                }
            })?;
            Ok(XboxLiveGroupRecord {
                id,
                owner_profile_id: owner_profile_id.to_string(),
                name: trimmed.to_string(),
                description: description.trim().to_string(),
                member_friend_ids: Vec::new(),
                created_at: now.clone(),
                updated_at: now,
            })
        })
    }

    pub fn delete_group(&self, owner_profile_id: &str, group_id: &str) -> Result<(), DomainError> {
        self.db.with_connection_mut(|conn| {
            let deleted = conn
                .execute(
                    "DELETE FROM xbox_live_groups WHERE id = ?1 AND owner_profile_id = ?2",
                    params![group_id, owner_profile_id],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            if deleted == 0 {
                return Err(DomainError::NotFound(format!(
                    "grupo '{group_id}' não encontrado"
                )));
            }
            Ok(())
        })
    }

    pub fn set_group_membership(
        &self,
        owner_profile_id: &str,
        group_id: &str,
        friend_id: &str,
        is_member: bool,
    ) -> Result<(), DomainError> {
        let now = now_utc_rfc3339();
        self.db.with_connection_mut(|conn| {
            let group_ok: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM xbox_live_groups WHERE id = ?1 AND owner_profile_id = ?2",
                    params![group_id, owner_profile_id],
                    |r| r.get(0),
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            if group_ok == 0 {
                return Err(DomainError::NotFound(format!(
                    "grupo '{group_id}' não encontrado"
                )));
            }
            if is_member {
                conn.execute(
                    "INSERT OR IGNORE INTO xbox_live_group_members (group_id, friend_id, joined_at)
                     VALUES (?1, ?2, ?3)",
                    params![group_id, friend_id, now],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            } else {
                conn.execute(
                    "DELETE FROM xbox_live_group_members WHERE group_id = ?1 AND friend_id = ?2",
                    params![group_id, friend_id],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            }
            Ok(())
        })
    }

    pub fn list_groups(
        &self,
        owner_profile_id: &str,
    ) -> Result<Vec<XboxLiveGroupRecord>, DomainError> {
        self.db.with_connection(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, owner_profile_id, name, description, created_at, updated_at
                     FROM xbox_live_groups
                     WHERE owner_profile_id = ?1
                     ORDER BY name ASC",
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let groups: Vec<(String, String, String, String, String, String)> = stmt
                .query_map(params![owner_profile_id], |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                    ))
                })
                .map_err(|e| DomainError::Database(e.to_string()))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| DomainError::Database(e.to_string()))?;
            drop(stmt);

            let mut mstmt = conn
                .prepare(
                    "SELECT gm.group_id, gm.friend_id
                     FROM xbox_live_group_members gm
                     JOIN xbox_live_groups g ON g.id = gm.group_id
                     WHERE g.owner_profile_id = ?1",
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let mut members_by_group: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for pair in mstmt
                .query_map(params![owner_profile_id], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
                })
                .map_err(|e| DomainError::Database(e.to_string()))?
                .filter_map(Result::ok)
            {
                members_by_group.entry(pair.0).or_default().push(pair.1);
            }

            Ok(groups
                .into_iter()
                .map(|g| XboxLiveGroupRecord {
                    member_friend_ids: members_by_group.remove(&g.0).unwrap_or_default(),
                    id: g.0,
                    owner_profile_id: g.1,
                    name: g.2,
                    description: g.3,
                    created_at: g.4,
                    updated_at: g.5,
                })
                .collect())
        })
    }

    pub fn send_message(
        &self,
        input: &SendXboxMessageInput,
    ) -> Result<XboxLiveMessageRecord, DomainError> {
        let body = input.body.trim();
        if body.is_empty() || body.len() > 1000 {
            return Err(DomainError::Validation(
                "corpo da mensagem deve ter entre 1 e 1000 caracteres".to_string(),
            ));
        }
        let now = now_utc_rfc3339();
        let id = Uuid::new_v4().to_string();
        self.db.with_connection_mut(|conn| {
            conn.execute(
                "INSERT INTO xbox_live_messages (
                    id, sender_profile_id, sender_gamertag, recipient_profile_id,
                    recipient_gamertag, subject, body, message_type, is_read, sent_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0, ?9)",
                params![
                    id,
                    input.sender_profile_id,
                    input.sender_gamertag.trim(),
                    input.recipient_profile_id,
                    input.recipient_gamertag.trim(),
                    input.subject.trim(),
                    body,
                    input.message_type.as_str(),
                    now,
                ],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(XboxLiveMessageRecord {
                id,
                sender_profile_id: input.sender_profile_id.clone(),
                sender_gamertag: input.sender_gamertag.trim().to_string(),
                recipient_profile_id: input.recipient_profile_id.clone(),
                recipient_gamertag: input.recipient_gamertag.trim().to_string(),
                subject: input.subject.trim().to_string(),
                body: body.to_string(),
                message_type: input.message_type,
                is_read: false,
                sent_at: now,
            })
        })
    }

    pub fn mark_message_read(&self, profile_id: &str, message_id: &str) -> Result<(), DomainError> {
        self.db.with_connection_mut(|conn| {
            conn.execute(
                "UPDATE xbox_live_messages SET is_read = 1 WHERE id = ?1 AND recipient_profile_id = ?2",
                params![message_id, profile_id],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(())
        })
    }

    pub fn delete_message(&self, profile_id: &str, message_id: &str) -> Result<(), DomainError> {
        self.db.with_connection_mut(|conn| {
            let deleted = conn
                .execute(
                    "DELETE FROM xbox_live_messages WHERE id = ?1 AND (recipient_profile_id = ?2 OR sender_profile_id = ?2)",
                    params![message_id, profile_id],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            if deleted == 0 {
                return Err(DomainError::NotFound(format!(
                    "mensagem '{message_id}' não encontrada"
                )));
            }
            Ok(())
        })
    }

    pub fn list_messages(
        &self,
        profile_id: &str,
    ) -> Result<Vec<XboxLiveMessageRecord>, DomainError> {
        self.db.with_connection(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, sender_profile_id, sender_gamertag, recipient_profile_id,
                            recipient_gamertag, subject, body, message_type, is_read, sent_at
                     FROM xbox_live_messages
                     WHERE recipient_profile_id = ?1 OR sender_profile_id = ?1
                     ORDER BY sent_at DESC
                     LIMIT 100",
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let rows = stmt
                .query_map(params![profile_id], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, Option<String>>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, String>(5)?,
                        r.get::<_, String>(6)?,
                        r.get::<_, String>(7)?,
                        r.get::<_, i64>(8)? != 0,
                        r.get::<_, String>(9)?,
                    ))
                })
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                let r = row.map_err(|e| DomainError::Database(e.to_string()))?;
                out.push(XboxLiveMessageRecord {
                    id: r.0,
                    sender_profile_id: r.1,
                    sender_gamertag: r.2,
                    recipient_profile_id: r.3,
                    recipient_gamertag: r.4,
                    subject: r.5,
                    body: r.6,
                    message_type: XboxMessageType::parse(&r.7)?,
                    is_read: r.8,
                    sent_at: r.9,
                });
            }
            Ok(out)
        })
    }

    pub fn create_session(
        &self,
        input: &CreateXboxSessionInput,
    ) -> Result<XboxLiveSessionRecord, DomainError> {
        if input.game_title.trim().is_empty() {
            return Err(DomainError::Validation(
                "título do jogo da sessão não pode estar vazio".to_string(),
            ));
        }
        let max_p = input.max_players.clamp(2, 16);
        let title_id = match input.title_id_hex.as_deref() {
            Some(raw) if !raw.trim().is_empty() => Some(validate_xbox_title_id(raw)?),
            _ => None,
        };
        let now = now_utc_rfc3339();
        let id = Uuid::new_v4().to_string();
        let participants_json =
            serde_json::to_string(&input.participants).unwrap_or_else(|_| "[]".to_string());

        self.db.with_connection_mut(|conn| {
            conn.execute(
                "INSERT INTO xbox_live_sessions (
                    id, host_profile_id, title_id_hex, game_title, session_mode,
                    status, max_players, join_code, endpoint_hint, participants_json,
                    notes, created_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, 'open', ?6, ?7, ?8, ?9, ?10, ?11, ?11)",
                params![
                    id,
                    input.host_profile_id,
                    title_id,
                    input.game_title.trim(),
                    input.session_mode.as_str(),
                    max_p,
                    input.join_code.trim(),
                    input.endpoint_hint.trim(),
                    participants_json,
                    input.notes.trim(),
                    now,
                ],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(())
        })?;

        self.list_sessions()?
            .into_iter()
            .find(|s| s.id == id)
            .ok_or_else(|| DomainError::NotFound("sessão recém-criada não encontrada".to_string()))
    }

    pub fn join_session(
        &self,
        session_id: &str,
        participant_gamertag: &str,
    ) -> Result<XboxLiveSessionRecord, DomainError> {
        let now = now_utc_rfc3339();
        self.db.with_connection_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .map_err(|e| DomainError::Database(e.to_string()))?;

            let row: Option<(String, i64, String)> = tx
                .query_row(
                    "SELECT status, max_players, participants_json FROM xbox_live_sessions WHERE id = ?1",
                    params![session_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let Some((status, max_players, raw_participants)) = row else {
                return Err(DomainError::NotFound(format!(
                    "sessão '{session_id}' não encontrada"
                )));
            };
            if status == "closed" {
                return Err(DomainError::Validation(
                    "não é possível entrar em uma sessão encerrada".to_string(),
                ));
            }
            let mut participants: Vec<String> =
                serde_json::from_str(&raw_participants).unwrap_or_default();
            if !participants
                .iter()
                .any(|p| p.eq_ignore_ascii_case(participant_gamertag))
            {
                if participants.len() as i64 >= max_players {
                    return Err(DomainError::Conflict(
                        "sessão atingiu o limite máximo de jogadores".to_string(),
                    ));
                }
                participants.push(participant_gamertag.trim().to_string());
            }
            let updated_json =
                serde_json::to_string(&participants).unwrap_or_else(|_| "[]".to_string());
            tx.execute(
                "UPDATE xbox_live_sessions SET participants_json = ?1, updated_at = ?2 WHERE id = ?3",
                params![updated_json, now, session_id],
            )
            .map_err(|e| DomainError::Database(e.to_string()))?;
            tx.commit()
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(())
        })?;

        self.list_sessions()?
            .into_iter()
            .find(|s| s.id == session_id)
            .ok_or_else(|| DomainError::NotFound(format!("sessão '{session_id}' não encontrada")))
    }

    pub fn update_session_status(
        &self,
        session_id: &str,
        status: XboxSessionStatus,
    ) -> Result<XboxLiveSessionRecord, DomainError> {
        let now = now_utc_rfc3339();
        self.db.with_connection_mut(|conn| {
            let updated = conn
                .execute(
                    "UPDATE xbox_live_sessions SET status = ?1, updated_at = ?2 WHERE id = ?3",
                    params![status.as_str(), now, session_id],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            if updated == 0 {
                return Err(DomainError::NotFound(format!(
                    "sessão '{session_id}' não encontrada"
                )));
            }
            Ok(())
        })?;
        self.list_sessions()?
            .into_iter()
            .find(|s| s.id == session_id)
            .ok_or_else(|| DomainError::NotFound(format!("sessão '{session_id}' não encontrada")))
    }

    pub fn list_sessions(&self) -> Result<Vec<XboxLiveSessionRecord>, DomainError> {
        self.db.with_connection(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT s.id, s.host_profile_id, p.gamertag, s.title_id_hex, s.game_title,
                            s.session_mode, s.status, s.max_players, s.join_code, s.endpoint_hint,
                            s.participants_json, s.notes, s.created_at, s.updated_at
                     FROM xbox_live_sessions s
                     JOIN xbox_live_profiles p ON p.id = s.host_profile_id
                     ORDER BY CASE s.status WHEN 'open' THEN 0 WHEN 'in_game' THEN 1 ELSE 2 END,
                              s.updated_at DESC
                     LIMIT 50",
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let rows = stmt
                .query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, Option<String>>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, String>(5)?,
                        r.get::<_, String>(6)?,
                        r.get::<_, i64>(7)?,
                        r.get::<_, String>(8)?,
                        r.get::<_, String>(9)?,
                        r.get::<_, String>(10)?,
                        r.get::<_, String>(11)?,
                        r.get::<_, String>(12)?,
                        r.get::<_, String>(13)?,
                    ))
                })
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                let r = row.map_err(|e| DomainError::Database(e.to_string()))?;
                out.push(XboxLiveSessionRecord {
                    id: r.0,
                    host_profile_id: r.1,
                    host_gamertag: r.2,
                    title_id_hex: r.3,
                    game_title: r.4,
                    session_mode: XboxSessionMode::parse(&r.5)?,
                    status: XboxSessionStatus::parse(&r.6)?,
                    max_players: r.7,
                    join_code: r.8,
                    endpoint_hint: r.9,
                    participants: serde_json::from_str(&r.10).unwrap_or_default(),
                    notes: r.11,
                    created_at: r.12,
                    updated_at: r.13,
                });
            }
            Ok(out)
        })
    }

    fn ensure_unique_gamertag(
        conn: &Connection,
        desired: &str,
        exclude_id: Option<&str>,
    ) -> Result<String, DomainError> {
        let base = validate_xbox_gamertag(desired).unwrap_or_else(|_| {
            let cleaned: String = desired
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == ' ')
                .collect();
            let trimmed = cleaned.trim();
            if trimmed
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic())
            {
                trimmed.chars().take(15).collect()
            } else {
                "XboxPlayer".to_string()
            }
        });
        for suffix in 0u32..500 {
            let candidate = if suffix == 0 {
                base.clone()
            } else {
                let s = suffix.to_string();
                let prefix: String = base.chars().take(15usize.saturating_sub(s.len())).collect();
                format!("{}{}", prefix.trim_end(), s)
            };
            let count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM xbox_live_profiles
                     WHERE lower(gamertag) = lower(?1) AND (?2 IS NULL OR id != ?2)",
                    params![candidate, exclude_id],
                    |r| r.get(0),
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            if count == 0 {
                return Ok(candidate);
            }
        }
        Ok(format!(
            "Player{}",
            Uuid::new_v4()
                .simple()
                .to_string()
                .chars()
                .take(8)
                .collect::<String>()
        ))
    }

    fn map_profile_row(
        row: &rusqlite::Row<'_>,
    ) -> rusqlite::Result<Result<XboxLiveProfile, DomainError>> {
        let gamer_zone_raw: String = row.get(5)?;
        let sub_raw: String = row.get(11)?;
        let pres_raw: String = row.get(12)?;
        let sync_raw: String = row.get(16)?;
        let stored_gs: i64 = row.get(9)?;
        let native_gs: i64 = row.get(22)?;
        let hub_gs: i64 = row.get(23)?;
        let computed_gs = stored_gs.max(native_gs + hub_gs);

        let mapped = (|| {
            Ok(XboxLiveProfile {
                id: row
                    .get(0)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                xuid: row
                    .get(1)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                gamertag: row
                    .get(2)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                motto: row
                    .get(3)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                bio: row
                    .get(4)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                gamer_zone: XboxGamerZone::parse(&gamer_zone_raw)?,
                gamerpic_path: row
                    .get(6)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                avatar_style_json: row
                    .get(7)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                avatar_asset_pack_detected: row
                    .get::<_, i64>(8)
                    .map_err(|e| DomainError::Database(e.to_string()))?
                    != 0,
                gamerscore: computed_gs,
                native_gamerscore: native_gs,
                hub_manual_gamerscore: hub_gs,
                reputation_stars: row
                    .get(10)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                subscription_state: XboxSubscriptionState::parse(&sub_raw)?,
                presence_state: XboxPresenceState::parse(&pres_raw)?,
                presence_activity_text: row
                    .get(13)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                is_primary: row
                    .get::<_, i64>(14)
                    .map_err(|e| DomainError::Database(e.to_string()))?
                    != 0,
                is_active: row
                    .get::<_, i64>(15)
                    .map_err(|e| DomainError::Database(e.to_string()))?
                    != 0,
                native_sync_status: XboxNativeSyncStatus::parse(&sync_raw)?,
                native_profile_path: row
                    .get(17)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                linked_hub_profile_id: row
                    .get(18)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                settings_json: row
                    .get(19)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                save_count: 0,
                titles_played_count: row
                    .get(24)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                achievements_unlocked_count: row
                    .get(25)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                created_at: row
                    .get(20)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                updated_at: row
                    .get(21)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
            })
        })();
        Ok(mapped)
    }

    fn map_title_row(
        row: &rusqlite::Row<'_>,
    ) -> rusqlite::Result<Result<XboxLiveTitleRecord, DomainError>> {
        let origin_raw: String = row.get(12)?;
        let mapped = (|| {
            Ok(XboxLiveTitleRecord {
                id: row
                    .get(0)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                profile_id: row
                    .get(1)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                title_id_hex: row
                    .get(2)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                game_id: row
                    .get(3)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                title_name: row
                    .get(4)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                icon_path: row
                    .get(5)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                achievements_unlocked: row
                    .get(6)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                achievements_total: row
                    .get(7)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                gamerscore_earned: row
                    .get(8)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                gamerscore_possible: row
                    .get(9)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                playtime_seconds: row
                    .get(10)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                last_played_at: row
                    .get(11)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                source_origin: XboxAchievementOrigin::parse(&origin_raw)?,
                updated_at: row
                    .get(13)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
            })
        })();
        Ok(mapped)
    }

    fn map_achievement_row(
        row: &rusqlite::Row<'_>,
    ) -> rusqlite::Result<Result<XboxLiveAchievementRecord, DomainError>> {
        let origin_raw: String = row.get(13)?;
        let mapped = (|| {
            Ok(XboxLiveAchievementRecord {
                id: row
                    .get(0)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                profile_id: row
                    .get(1)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                title_id_hex: row
                    .get(2)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                title_name: row
                    .get(3)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                achievement_id: row
                    .get(4)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                name: row
                    .get(5)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                description: row
                    .get(6)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                locked_description: row
                    .get(7)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                gamerscore: row
                    .get(8)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                is_secret: row
                    .get::<_, i64>(9)
                    .map_err(|e| DomainError::Database(e.to_string()))?
                    != 0,
                is_unlocked: row
                    .get::<_, i64>(10)
                    .map_err(|e| DomainError::Database(e.to_string()))?
                    != 0,
                unlocked_at: row
                    .get(11)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                icon_path: row
                    .get(12)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                origin: XboxAchievementOrigin::parse(&origin_raw)?,
                rarity_label: row
                    .get(14)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
                updated_at: row
                    .get(15)
                    .map_err(|e| DomainError::Database(e.to_string()))?,
            })
        })();
        Ok(mapped)
    }
}

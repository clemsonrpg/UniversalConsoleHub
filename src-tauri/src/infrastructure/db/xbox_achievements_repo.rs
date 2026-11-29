use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::adapters::trophies::xenia_gpd_reader::discover_xenia_profile_gpds;
use crate::domain::error::DomainError;
use crate::domain::player::{now_utc_rfc3339, validate_utc_timestamp};
use crate::domain::xbox_connected::{XboxAchievementComparisonDto, XboxAchievementComparisonEntry};
use crate::domain::xbox_live::{
    validate_xbox_title_id, validate_xbox_xuid, XboxAchievementOrigin, XboxLiveAchievementRecord,
};
use crate::infrastructure::db::manager::DatabaseManager;
use crate::infrastructure::db::xbox_live_repo::{
    UpsertXboxAchievementInput, UpsertXboxTitleInput, XboxLiveRepository,
};
use crate::infrastructure::db::xbox_phase7_repo::{
    RecordBeaconActivityInput, XboxPhase7Repository,
};
use crate::infrastructure::system::cover_cache::CoverCache;

pub const MAX_SINGLE_ACHIEVEMENT_GAMERSCORE: i64 = 1000;
pub const MAX_UNVERIFIED_TITLE_GAMERSCORE: i64 = 2000;
pub const MAX_ACHIEVEMENT_ID: i64 = 65_535;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AchievementCatalogEntry {
    pub title_id_hex: String,
    pub achievement_id: i64,
    pub title_name: String,
    pub name: String,
    pub unlocked_description: String,
    pub locked_description: String,
    pub gamerscore: i64,
    pub image_id: i64,
    pub is_secret: bool,
    pub icon_path: Option<String>,
    pub metadata_source: String,
    pub title_total_achievements: i64,
    pub title_total_gamerscore: i64,
    pub updated_at: String,
}

#[derive(Debug, Clone)]
pub struct UpsertCatalogAchievementInput {
    pub title_id_hex: String,
    pub achievement_id: i64,
    pub title_name: String,
    pub name: String,
    pub unlocked_description: String,
    pub locked_description: String,
    pub gamerscore: i64,
    pub image_id: i64,
    pub is_secret: bool,
    pub icon_path: Option<String>,
    pub metadata_source: String, // "gpd" | "spa"
    pub title_total_achievements: i64,
    pub title_total_gamerscore: i64,
}

#[derive(Debug, Clone)]
pub struct ValidatedUnlockInput {
    pub event_key: Option<String>,
    pub profile_id: String,
    pub xuid: String,
    pub gamertag: String,
    pub title_id_hex: String,
    pub title_name: String,
    pub achievement_id: i64,
    pub client_name: String,
    pub client_description: String,
    pub client_locked_description: String,
    pub client_gamerscore: i64,
    pub client_is_secret: bool,
    pub unlocked_at: Option<String>,
    pub icon_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ValidatedUnlockOutcome {
    pub event_key: String,
    pub validation_status: String,
    pub newly_unlocked: bool,
    pub total_gamerscore: i64,
    pub title_achievements_unlocked: i64,
    pub title_achievements_total: i64,
    pub title_gamerscore_earned: i64,
    pub title_gamerscore_possible: i64,
    pub achievement: XboxLiveAchievementRecord,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AchievementSyncEventRecord {
    pub id: String,
    pub event_key: String,
    pub profile_id: String,
    pub xuid: String,
    pub title_id_hex: String,
    pub achievement_id: i64,
    pub gamerscore_applied: i64,
    pub validation_status: String,
    pub sync_status: String,
    pub retry_count: i64,
    pub last_error: Option<String>,
    pub unlocked_at: String,
    pub created_at: String,
    pub synced_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemotePeerAchievementInput {
    pub title_id_hex: String,
    pub title_name: String,
    pub achievement_id: i64,
    pub name: String,
    pub gamerscore: i64,
    pub is_unlocked: bool,
    pub unlocked_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GpdSyncSummary {
    pub profiles_scanned: usize,
    pub titles_reconciled: usize,
    pub catalog_entries_upserted: usize,
    pub achievements_reconciled: usize,
    pub newly_unlocked_count: usize,
    pub icons_cached: usize,
    pub active_gamerscore: i64,
    pub active_titles_played: usize,
    pub active_achievements_unlocked: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FriendTitleComparisonSummary {
    pub title_id_hex: String,
    pub title_name: String,
    pub profile_a_unlocked: i64,
    pub profile_a_gamerscore: i64,
    pub profile_b_unlocked: i64,
    pub profile_b_gamerscore: i64,
    pub total_achievements: i64,
    pub possible_gamerscore: i64,
    pub is_shared: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetailedFriendComparisonDto {
    pub comparison: XboxAchievementComparisonDto,
    pub target_is_remote_lan: bool,
    pub target_xuid: String,
    pub shared_titles: Vec<FriendTitleComparisonSummary>,
    pub friend_recent_unlocks: Vec<XboxAchievementComparisonEntry>,
}

#[derive(Clone)]
pub struct XboxAchievementsRepository {
    db: DatabaseManager,
}

impl XboxAchievementsRepository {
    pub fn new(db: DatabaseManager) -> Self {
        Self { db }
    }

    pub fn canonical_event_key(xuid: &str, title_id_hex: &str, achievement_id: i64) -> String {
        format!(
            "{}:{}:{achievement_id}",
            xuid.trim().to_ascii_uppercase(),
            title_id_hex.trim().to_ascii_uppercase()
        )
    }

    pub fn upsert_catalog_entries(
        &self,
        entries: &[UpsertCatalogAchievementInput],
    ) -> Result<usize, DomainError> {
        if entries.is_empty() {
            return Ok(0);
        }
        let now = now_utc_rfc3339();
        self.db.with_connection_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let mut count = 0usize;
            for item in entries {
                let Ok(tid) = validate_xbox_title_id(&item.title_id_hex) else {
                    continue;
                };
                if tid == "00000000"
                    || item.achievement_id < 1
                    || item.achievement_id > MAX_ACHIEVEMENT_ID
                    || item.name.trim().is_empty()
                {
                    continue;
                }
                let src = match item.metadata_source.as_str() {
                    "spa" => "spa",
                    _ => "gpd",
                };
                let gs = item.gamerscore.clamp(0, MAX_SINGLE_ACHIEVEMENT_GAMERSCORE);
                let title_name = if item.title_name.trim().is_empty() {
                    format!("Xbox 360 Title {tid}")
                } else {
                    item.title_name.trim().to_string()
                };
                tx.execute(
                    "INSERT INTO xbox_live_achievement_catalog (
                        title_id_hex, achievement_id, title_name, name,
                        unlocked_description, locked_description, gamerscore,
                        image_id, is_secret, icon_path, metadata_source,
                        title_total_achievements, title_total_gamerscore, updated_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
                     ON CONFLICT(title_id_hex, achievement_id) DO UPDATE SET
                        title_name = CASE WHEN length(trim(excluded.title_name)) > 0 THEN excluded.title_name ELSE xbox_live_achievement_catalog.title_name END,
                        name = excluded.name,
                        unlocked_description = CASE WHEN length(trim(excluded.unlocked_description)) > 0 THEN excluded.unlocked_description ELSE xbox_live_achievement_catalog.unlocked_description END,
                        locked_description = CASE WHEN length(trim(excluded.locked_description)) > 0 THEN excluded.locked_description ELSE xbox_live_achievement_catalog.locked_description END,
                        gamerscore = excluded.gamerscore,
                        image_id = CASE WHEN excluded.image_id > 0 THEN excluded.image_id ELSE xbox_live_achievement_catalog.image_id END,
                        is_secret = excluded.is_secret,
                        icon_path = COALESCE(excluded.icon_path, xbox_live_achievement_catalog.icon_path),
                        metadata_source = CASE WHEN excluded.metadata_source = 'spa' THEN 'spa' ELSE xbox_live_achievement_catalog.metadata_source END,
                        title_total_achievements = MAX(xbox_live_achievement_catalog.title_total_achievements, excluded.title_total_achievements),
                        title_total_gamerscore = MAX(xbox_live_achievement_catalog.title_total_gamerscore, excluded.title_total_gamerscore),
                        updated_at = excluded.updated_at",
                    params![
                        tid,
                        item.achievement_id,
                        title_name,
                        item.name.trim(),
                        item.unlocked_description.trim(),
                        item.locked_description.trim(),
                        gs,
                        item.image_id.max(0),
                        i64::from(item.is_secret),
                        item.icon_path,
                        src,
                        item.title_total_achievements.max(0),
                        item.title_total_gamerscore.max(0),
                        now,
                    ],
                )
                .map_err(|e| DomainError::Database(format!("upsert achievement catalog: {e}")))?;
                count += 1;
            }
            tx.commit()
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(count)
        })
    }

    pub fn get_catalog_entry(
        &self,
        title_id_hex: &str,
        achievement_id: i64,
    ) -> Result<Option<AchievementCatalogEntry>, DomainError> {
        let tid = validate_xbox_title_id(title_id_hex)?;
        self.db.with_connection(|conn| {
            conn.query_row(
                "SELECT title_id_hex, achievement_id, title_name, name,
                        unlocked_description, locked_description, gamerscore,
                        image_id, is_secret, icon_path, metadata_source,
                        title_total_achievements, title_total_gamerscore, updated_at
                 FROM xbox_live_achievement_catalog
                 WHERE title_id_hex = ?1 AND achievement_id = ?2",
                params![tid, achievement_id],
                Self::map_catalog_row,
            )
            .optional()
            .map_err(|e| DomainError::Database(e.to_string()))
        })
    }

    pub fn list_catalog_for_title(
        &self,
        title_id_hex: &str,
    ) -> Result<Vec<AchievementCatalogEntry>, DomainError> {
        let tid = validate_xbox_title_id(title_id_hex)?;
        self.db.with_connection(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT title_id_hex, achievement_id, title_name, name,
                            unlocked_description, locked_description, gamerscore,
                            image_id, is_secret, icon_path, metadata_source,
                            title_total_achievements, title_total_gamerscore, updated_at
                     FROM xbox_live_achievement_catalog
                     WHERE title_id_hex = ?1
                     ORDER BY achievement_id ASC",
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let rows = stmt
                .query_map(params![tid], Self::map_catalog_row)
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row.map_err(|e| DomainError::Database(e.to_string()))?);
            }
            Ok(out)
        })
    }

    /// Validates, deduplicates, persists, and recalculates Gamerscore authoritatively for a real
    /// Xbox 360 achievement unlock event originating from Xenia / LLE `xam.xex` / GPD.
    pub fn process_validated_unlock(
        &self,
        input: &ValidatedUnlockInput,
    ) -> Result<ValidatedUnlockOutcome, DomainError> {
        let tid = validate_xbox_title_id(&input.title_id_hex)?;
        if tid == "00000000" {
            return Err(DomainError::Validation(
                "Title ID 00000000 não é válido para conquistas Xbox 360".to_string(),
            ));
        }
        let xuid = validate_xbox_xuid(&input.xuid)?;
        if input.achievement_id < 1 || input.achievement_id > MAX_ACHIEVEMENT_ID {
            return Err(DomainError::Validation(format!(
                "achievementId {} inválido (esperado entre 1 e {})",
                input.achievement_id, MAX_ACHIEVEMENT_ID
            )));
        }
        if let Some(ts) = input.unlocked_at.as_deref() {
            validate_utc_timestamp(ts)?;
        }

        let live_repo = XboxLiveRepository::new(self.db.clone());
        let profile = live_repo.get_profile(&input.profile_id)?;
        if !profile.xuid.eq_ignore_ascii_case(&xuid) {
            return Err(DomainError::Validation(format!(
                "XUID '{}' não corresponde ao perfil ativo '{}'",
                xuid, profile.xuid
            )));
        }

        let now = now_utc_rfc3339();
        let unlock_ts = input.unlocked_at.clone().unwrap_or_else(|| now.clone());
        let event_key = input
            .event_key
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| Self::canonical_event_key(&xuid, &tid, input.achievement_id));

        // 1. Authoritative metadata resolution against canonical SPA/GPD catalog
        let catalog_entries = self.list_catalog_for_title(&tid)?;
        let catalog_match = catalog_entries
            .iter()
            .find(|c| c.achievement_id == input.achievement_id)
            .cloned();

        let (
            validation_status,
            final_title_name,
            final_name,
            final_desc,
            final_locked_desc,
            final_gs,
            final_secret,
            final_icon,
            title_total_ach,
            title_total_gs,
        ) = if let Some(cat) = catalog_match {
            let status = if cat.metadata_source == "spa" {
                "verified_spa"
            } else {
                "verified_gpd"
            };
            let title_tot_cnt = cat
                .title_total_achievements
                .max(catalog_entries.len() as i64);
            let title_tot_gs = cat
                .title_total_gamerscore
                .max(catalog_entries.iter().map(|c| c.gamerscore).sum());
            (
                status.to_string(),
                cat.title_name,
                cat.name,
                if !cat.unlocked_description.is_empty() {
                    cat.unlocked_description
                } else {
                    input.client_description.trim().to_string()
                },
                if !cat.locked_description.is_empty() {
                    cat.locked_description
                } else {
                    input.client_locked_description.trim().to_string()
                },
                // STRICT AUTHORITY: always use canonical SPA/GPD Gamerscore, never arbitrary client score!
                cat.gamerscore.clamp(0, MAX_SINGLE_ACHIEVEMENT_GAMERSCORE),
                cat.is_secret,
                cat.icon_path.or_else(|| input.icon_path.clone()),
                title_tot_cnt,
                title_tot_gs,
            )
        } else if !catalog_entries.is_empty() {
            // Complete canonical catalog is known for this title, and this achievement_id does NOT exist!
            self.record_sync_event_row(
                &format!("rejected:{event_key}:{}", Uuid::new_v4().simple()),
                &profile.id,
                &xuid,
                &tid,
                input.achievement_id,
                0,
                "rejected",
                "failed",
                Some("achievementId inexistente no catálogo canônico SPA/GPD deste título"),
                &unlock_ts,
                None,
            );
            return Err(DomainError::Validation(format!(
                "conquista #{} não existe no catálogo SPA/GPD verificado do título {}",
                input.achievement_id, tid
            )));
        } else {
            // Honest fallback when no SPA/GPD catalog is available yet for this title.
            let safe_gs = input
                .client_gamerscore
                .clamp(0, MAX_SINGLE_ACHIEVEMENT_GAMERSCORE);
            // Guard total unverified Gamerscore for this title to prevent unbounded inflation.
            let existing_title_gs: i64 = live_repo
                .list_profile_achievements(&profile.id, Some(&tid))?
                .into_iter()
                .filter(|a| a.is_unlocked && a.achievement_id != input.achievement_id)
                .map(|a| a.gamerscore)
                .sum();
            let bounded_gs =
                safe_gs.min((MAX_UNVERIFIED_TITLE_GAMERSCORE - existing_title_gs).max(0));
            let safe_title = if input.title_name.trim().is_empty() {
                format!("Xbox 360 Title {tid}")
            } else {
                input.title_name.trim().to_string()
            };
            let safe_name = if input.client_name.trim().is_empty() {
                format!("Conquista #{}", input.achievement_id)
            } else {
                input.client_name.trim().to_string()
            };
            (
                "unverified_no_metadata".to_string(),
                safe_title,
                safe_name,
                input.client_description.trim().to_string(),
                input.client_locked_description.trim().to_string(),
                bounded_gs,
                input.client_is_secret,
                input.icon_path.clone(),
                0i64,
                0i64,
            )
        };

        // 2. Ensure title exists in xbox_live_profile_titles with updated last_played_at
        let _ = live_repo.upsert_profile_title(&UpsertXboxTitleInput {
            profile_id: profile.id.clone(),
            title_id_hex: tid.clone(),
            game_id: None,
            title_name: final_title_name.clone(),
            icon_path: None,
            achievements_unlocked: 0,
            achievements_total: title_total_ach,
            gamerscore_earned: 0,
            gamerscore_possible: title_total_gs,
            playtime_seconds: 0,
            last_played_at: Some(unlock_ts.clone()),
            source_origin: XboxAchievementOrigin::Emulator,
        })?;

        // 3. Idempotent monotonic upsert of the achievement unlock
        let (record, newly_unlocked) =
            live_repo.upsert_profile_achievement(&UpsertXboxAchievementInput {
                profile_id: profile.id.clone(),
                title_id_hex: tid.clone(),
                title_name: final_title_name.clone(),
                achievement_id: input.achievement_id,
                name: final_name.clone(),
                description: final_desc,
                locked_description: final_locked_desc,
                gamerscore: final_gs,
                is_secret: final_secret,
                is_unlocked: true,
                unlocked_at: Some(unlock_ts.clone()),
                icon_path: final_icon,
                origin: XboxAchievementOrigin::Emulator,
                rarity_label: Some(classify_gamerscore_tier_label(final_gs).to_string()),
            })?;

        // 4. Authoritative Gamerscore recomputation + propagate to local friends table
        let total_gamerscore = live_repo.recompute_profile_gamerscore(&profile.id)?;
        self.sync_friend_gamerscore_for_profile(&profile.id, &xuid, total_gamerscore);

        let title_row = live_repo
            .list_profile_titles(&profile.id)?
            .into_iter()
            .find(|t| t.title_id_hex == tid);

        // 5. Idempotent event ledger entry
        self.record_sync_event_row(
            &event_key,
            &profile.id,
            &xuid,
            &tid,
            input.achievement_id,
            final_gs,
            &validation_status,
            "synced",
            None,
            record.unlocked_at.as_deref().unwrap_or(&unlock_ts),
            Some(&now),
        );

        // 6. Real Activity Feed entry when newly unlocked (natural Xbox console wording)
        if newly_unlocked {
            let phase7 = XboxPhase7Repository::new(self.db.clone());
            let _ = phase7.record_beacon_or_activity(&RecordBeaconActivityInput {
                id: None,
                profile_id: Some(profile.id.clone()),
                author_xuid: xuid,
                author_gamertag: if input.gamertag.trim().is_empty() {
                    profile.gamertag.clone()
                } else {
                    input.gamertag.clone()
                },
                installation_id: String::new(),
                kind: "achievement".to_string(),
                title_id_hex: Some(tid),
                title_name: final_title_name,
                message: format!("Desbloqueou \"{final_name}\" ({final_gs}G)"),
            });
        }

        Ok(ValidatedUnlockOutcome {
            event_key,
            validation_status,
            newly_unlocked,
            total_gamerscore,
            title_achievements_unlocked: title_row
                .as_ref()
                .map(|t| t.achievements_unlocked)
                .unwrap_or(1),
            title_achievements_total: title_row
                .as_ref()
                .map(|t| t.achievements_total)
                .unwrap_or(title_total_ach.max(1)),
            title_gamerscore_earned: title_row
                .as_ref()
                .map(|t| t.gamerscore_earned)
                .unwrap_or(final_gs),
            title_gamerscore_possible: title_row
                .as_ref()
                .map(|t| t.gamerscore_possible)
                .unwrap_or(title_total_gs.max(final_gs)),
            achievement: record,
        })
    }

    /// Reads all local Xenia / LLE `xam.xex` GPD files strictly read-only, updates canonical
    /// catalog + PNG icons, reconciles unlocked/locked achievements & Gamerscore idempotently.
    pub fn sync_profile_gpds_from_disk(
        &self,
        emulator_root_dir: &Path,
        cover_cache_dir: Option<&Path>,
        xuid_filter: Option<&str>,
    ) -> Result<GpdSyncSummary, DomainError> {
        let live_repo = XboxLiveRepository::new(self.db.clone());
        let gpd_profiles = discover_xenia_profile_gpds(emulator_root_dir);
        let all_profiles = live_repo.list_profiles()?;
        let normalized_filter = xuid_filter
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_ascii_uppercase());

        let mut summary = GpdSyncSummary {
            profiles_scanned: 0,
            titles_reconciled: 0,
            catalog_entries_upserted: 0,
            achievements_reconciled: 0,
            newly_unlocked_count: 0,
            icons_cached: 0,
            active_gamerscore: 0,
            active_titles_played: 0,
            active_achievements_unlocked: 0,
        };

        for gpd in &gpd_profiles {
            if let Some(ref f) = normalized_filter {
                if !gpd.xuid.eq_ignore_ascii_case(f) {
                    continue;
                }
            }
            let Some(profile) = all_profiles
                .iter()
                .find(|p| p.xuid.eq_ignore_ascii_case(&gpd.xuid))
            else {
                continue;
            };
            summary.profiles_scanned += 1;

            let mut dash_title_names: BTreeMap<String, String> = BTreeMap::new();
            if let Some(dash) = gpd.dashboard_gpd.as_ref() {
                for t in &dash.titles {
                    dash_title_names.insert(t.title_id_hex.clone(), t.title_name.clone());
                    let _ = live_repo.upsert_profile_title(&UpsertXboxTitleInput {
                        profile_id: profile.id.clone(),
                        title_id_hex: t.title_id_hex.clone(),
                        game_id: None,
                        title_name: t.title_name.clone(),
                        icon_path: None,
                        achievements_unlocked: t.achievements_earned,
                        achievements_total: t.achievements_possible,
                        gamerscore_earned: t.gamerscore_earned,
                        gamerscore_possible: t.gamerscore_possible,
                        playtime_seconds: 0,
                        last_played_at: t.last_played_at_utc.clone(),
                        source_origin: XboxAchievementOrigin::Emulator,
                    });
                    summary.titles_reconciled += 1;
                }
            }

            for (tid, title_gpd) in &gpd.title_gpds {
                if title_gpd.achievements.is_empty() {
                    continue;
                }
                let title_name = title_gpd
                    .title_string
                    .clone()
                    .or_else(|| dash_title_names.get(tid).cloned())
                    .unwrap_or_else(|| format!("Xbox 360 Title {tid}"));
                let title_icon_path = cover_cache_dir.and_then(|dir| {
                    title_gpd.images.get(&0x8000).and_then(|png| {
                        CoverCache::import_image_bytes(png, dir).ok().map(|p| {
                            summary.icons_cached += 1;
                            p.to_string_lossy().to_string()
                        })
                    })
                });

                let total_ach = title_gpd.achievements.len() as i64;
                let total_gs: i64 = title_gpd.achievements.iter().map(|a| a.gamerscore).sum();
                let earned_cnt = title_gpd
                    .achievements
                    .iter()
                    .filter(|a| a.is_unlocked)
                    .count() as i64;
                let earned_gs: i64 = title_gpd
                    .achievements
                    .iter()
                    .filter(|a| a.is_unlocked)
                    .map(|a| a.gamerscore)
                    .sum();

                let mut catalog_batch = Vec::with_capacity(title_gpd.achievements.len());
                let mut cached_icons_by_ach: BTreeMap<u32, Option<String>> = BTreeMap::new();
                for ach in &title_gpd.achievements {
                    let ach_icon = cover_cache_dir.and_then(|dir| {
                        title_gpd
                            .images
                            .get(&u64::from(ach.image_id))
                            .and_then(|png| {
                                CoverCache::import_image_bytes(png, dir).ok().map(|p| {
                                    summary.icons_cached += 1;
                                    p.to_string_lossy().to_string()
                                })
                            })
                    });
                    cached_icons_by_ach.insert(ach.achievement_id, ach_icon.clone());
                    catalog_batch.push(UpsertCatalogAchievementInput {
                        title_id_hex: tid.clone(),
                        achievement_id: i64::from(ach.achievement_id),
                        title_name: title_name.clone(),
                        name: ach.name.clone(),
                        unlocked_description: ach.unlocked_description.clone(),
                        locked_description: ach.locked_description.clone(),
                        gamerscore: ach.gamerscore,
                        image_id: i64::from(ach.image_id),
                        is_secret: ach.is_secret,
                        icon_path: ach_icon,
                        metadata_source: "gpd".to_string(),
                        title_total_achievements: total_ach,
                        title_total_gamerscore: total_gs,
                    });
                }
                summary.catalog_entries_upserted += self.upsert_catalog_entries(&catalog_batch)?;

                let _ = live_repo.upsert_profile_title(&UpsertXboxTitleInput {
                    profile_id: profile.id.clone(),
                    title_id_hex: tid.clone(),
                    game_id: None,
                    title_name: title_name.clone(),
                    icon_path: title_icon_path,
                    achievements_unlocked: earned_cnt,
                    achievements_total: total_ach,
                    gamerscore_earned: earned_gs,
                    gamerscore_possible: total_gs,
                    playtime_seconds: 0,
                    last_played_at: None,
                    source_origin: XboxAchievementOrigin::Emulator,
                });

                let now = now_utc_rfc3339();
                for ach in &title_gpd.achievements {
                    let ach_icon = cached_icons_by_ach
                        .get(&ach.achievement_id)
                        .cloned()
                        .flatten();
                    let (rec, newly) =
                        live_repo.upsert_profile_achievement(&UpsertXboxAchievementInput {
                            profile_id: profile.id.clone(),
                            title_id_hex: tid.clone(),
                            title_name: title_name.clone(),
                            achievement_id: i64::from(ach.achievement_id),
                            name: ach.name.clone(),
                            description: ach.unlocked_description.clone(),
                            locked_description: ach.locked_description.clone(),
                            gamerscore: ach.gamerscore,
                            is_secret: ach.is_secret,
                            is_unlocked: ach.is_unlocked,
                            unlocked_at: ach.unlocked_at_utc.clone(),
                            icon_path: ach_icon,
                            origin: XboxAchievementOrigin::Emulator,
                            rarity_label: Some(
                                classify_gamerscore_tier_label(ach.gamerscore).to_string(),
                            ),
                        })?;
                    summary.achievements_reconciled += 1;
                    if ach.is_unlocked {
                        let ekey = Self::canonical_event_key(
                            &profile.xuid,
                            tid,
                            i64::from(ach.achievement_id),
                        );
                        self.record_sync_event_row(
                            &ekey,
                            &profile.id,
                            &profile.xuid,
                            tid,
                            i64::from(ach.achievement_id),
                            ach.gamerscore,
                            "verified_gpd",
                            "synced",
                            None,
                            rec.unlocked_at.as_deref().unwrap_or(&now),
                            Some(&now),
                        );
                    }
                    if newly {
                        summary.newly_unlocked_count += 1;
                        let phase7 = XboxPhase7Repository::new(self.db.clone());
                        let _ = phase7.record_beacon_or_activity(&RecordBeaconActivityInput {
                            id: None,
                            profile_id: Some(profile.id.clone()),
                            author_xuid: profile.xuid.clone(),
                            author_gamertag: profile.gamertag.clone(),
                            installation_id: String::new(),
                            kind: "achievement".to_string(),
                            title_id_hex: Some(tid.clone()),
                            title_name: title_name.clone(),
                            message: format!("Desbloqueou \"{}\" ({}G)", ach.name, ach.gamerscore),
                        });
                    }
                }
            }

            let recomputed = live_repo.recompute_profile_gamerscore(&profile.id)?;
            self.sync_friend_gamerscore_for_profile(&profile.id, &profile.xuid, recomputed);
        }

        // Populate active profile snapshot counters
        let active_prof = normalized_filter
            .as_deref()
            .and_then(|x| live_repo.get_profile_by_xuid(x).ok().flatten())
            .or_else(|| live_repo.get_active_profile().ok().flatten());
        if let Some(p) = active_prof {
            summary.active_gamerscore = p.gamerscore;
            summary.active_titles_played = live_repo
                .list_profile_titles(&p.id)
                .map(|v| v.len())
                .unwrap_or(0);
            summary.active_achievements_unlocked = p.achievements_unlocked_count;
        }

        Ok(summary)
    }

    pub fn upsert_remote_peer_achievements(
        &self,
        peer_installation_id: &str,
        remote_xuid: &str,
        remote_gamertag: &str,
        remote_gamerscore: Option<i64>,
        items: &[RemotePeerAchievementInput],
    ) -> Result<usize, DomainError> {
        let valid_xuid = validate_xbox_xuid(remote_xuid)?;
        let clean_gt = remote_gamertag.trim();
        let final_gt = if clean_gt.is_empty() {
            "Amigo LAN"
        } else {
            clean_gt
        };
        let now = now_utc_rfc3339();

        self.db.with_connection_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .map_err(|e| DomainError::Database(e.to_string()))?;

            let mut upserted = 0usize;
            let mut recent_titles: Vec<String> = Vec::new();
            for item in items {
                let Ok(tid) = validate_xbox_title_id(&item.title_id_hex) else {
                    continue;
                };
                if tid == "00000000"
                    || item.achievement_id < 1
                    || item.achievement_id > MAX_ACHIEVEMENT_ID
                    || item.name.trim().is_empty()
                {
                    continue;
                }
                let unlocked_ts = match item.unlocked_at.as_deref() {
                    Some(ts) if validate_utc_timestamp(ts).is_ok() => Some(ts.to_string()),
                    _ => None,
                };
                let tname = if item.title_name.trim().is_empty() {
                    format!("Xbox 360 Title {tid}")
                } else {
                    item.title_name.trim().to_string()
                };
                if !recent_titles.contains(&tname) && recent_titles.len() < 8 {
                    recent_titles.push(tname.clone());
                }
                tx.execute(
                    "INSERT INTO xbox_live_remote_peer_achievements (
                        peer_installation_id, remote_xuid, remote_gamertag,
                        title_id_hex, title_name, achievement_id, name,
                        gamerscore, is_unlocked, unlocked_at, synced_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                     ON CONFLICT(peer_installation_id, remote_xuid, title_id_hex, achievement_id) DO UPDATE SET
                        remote_gamertag = excluded.remote_gamertag,
                        title_name = excluded.title_name,
                        name = excluded.name,
                        gamerscore = excluded.gamerscore,
                        is_unlocked = MAX(xbox_live_remote_peer_achievements.is_unlocked, excluded.is_unlocked),
                        unlocked_at = COALESCE(xbox_live_remote_peer_achievements.unlocked_at, excluded.unlocked_at),
                        synced_at = excluded.synced_at",
                    params![
                        peer_installation_id,
                        valid_xuid,
                        final_gt,
                        tid,
                        tname,
                        item.achievement_id,
                        item.name.trim(),
                        item.gamerscore.clamp(0, MAX_SINGLE_ACHIEVEMENT_GAMERSCORE),
                        i64::from(item.is_unlocked),
                        unlocked_ts,
                        now,
                    ],
                )
                .map_err(|e| DomainError::Database(format!("upsert remote peer ach: {e}")))?;
                upserted += 1;
            }

            // Recompute remote peer's real unlocked Gamerscore from synced rows
            let computed_gs: i64 = tx
                .query_row(
                    "SELECT COALESCE(SUM(gamerscore), 0)
                     FROM xbox_live_remote_peer_achievements
                     WHERE upper(remote_xuid) = upper(?1) AND is_unlocked = 1",
                    params![valid_xuid],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            let final_gs = remote_gamerscore.unwrap_or(0).max(computed_gs).max(0);
            let recent_json =
                serde_json::to_string(&recent_titles).unwrap_or_else(|_| "[]".to_string());

            let _ = tx.execute(
                "UPDATE xbox_live_friends
                 SET gamerscore = ?1,
                     recent_games_json = CASE WHEN ?2 != '[]' THEN ?2 ELSE recent_games_json END
                 WHERE upper(friend_xuid) = upper(?3)",
                params![final_gs, recent_json, valid_xuid],
            );
            let _ = tx.execute(
                "UPDATE xbox_lan_peers
                 SET active_gamerscore = ?1
                 WHERE installation_id = ?2 AND upper(active_profile_xuid) = upper(?3)",
                params![final_gs, peer_installation_id, valid_xuid],
            );

            tx.commit()
                .map_err(|e| DomainError::Database(e.to_string()))?;
            Ok(upserted)
        })
    }

    /// Compares a local profile's real achievements against EITHER another local Hub profile
    /// OR a paired LAN friend (`xbox_live_remote_peer_achievements`), computing shared titles,
    /// per-title Gamerscore progress, and recent friend unlocks strictly from real data.
    pub fn compare_profile_with_target(
        &self,
        profile_a_id: &str,
        target_key: &str,
    ) -> Result<DetailedFriendComparisonDto, DomainError> {
        let live_repo = XboxLiveRepository::new(self.db.clone());
        let profile_a = live_repo.get_profile(profile_a_id)?;
        let all_profiles = live_repo.list_profiles()?;
        let clean_target = target_key.trim();

        let local_target = all_profiles.into_iter().find(|p| {
            p.id == clean_target
                || p.xuid.eq_ignore_ascii_case(clean_target)
                || p.gamertag.eq_ignore_ascii_case(clean_target)
        });

        let rows_a = live_repo.list_profile_achievements(&profile_a.id, None)?;

        type ComparisonSourceRow = (
            String,
            String,
            i64,
            String,
            i64,
            String,
            bool,
            Option<String>,
        );
        let (target_id, target_xuid, target_gt, target_gs, is_remote_lan, rows_b) =
            if let Some(pb) = local_target {
                let b_rows = live_repo.list_profile_achievements(&pb.id, None)?;
                let mapped: Vec<ComparisonSourceRow> = b_rows
                    .into_iter()
                    .map(|r| {
                        (
                            r.title_id_hex,
                            r.title_name,
                            r.achievement_id,
                            r.name,
                            r.gamerscore,
                            r.origin.as_str().to_string(),
                            r.is_unlocked,
                            r.unlocked_at,
                        )
                    })
                    .collect();
                (pb.id, pb.xuid, pb.gamertag, pb.gamerscore, false, mapped)
            } else {
                // Look up friend entry + remote LAN peer achievements
                let friends = live_repo.list_friends(&profile_a.id)?;
                let friend_row = friends.into_iter().find(|f| {
                    f.friend_xuid.eq_ignore_ascii_case(clean_target)
                        || f.friend_gamertag.eq_ignore_ascii_case(clean_target)
                        || f.id == clean_target
                });
                let resolved_xuid = friend_row
                    .as_ref()
                    .map(|f| f.friend_xuid.clone())
                    .unwrap_or_else(|| clean_target.to_ascii_uppercase());
                let (remote_rows, inferred_gt) = self.db.with_connection(|conn| {
                    let mut stmt = conn
                        .prepare(
                            "SELECT title_id_hex, title_name, achievement_id, name,
                                    gamerscore, is_unlocked, unlocked_at, remote_gamertag
                             FROM xbox_live_remote_peer_achievements
                             WHERE upper(remote_xuid) = upper(?1)
                             ORDER BY title_name ASC, achievement_id ASC",
                        )
                        .map_err(|e| DomainError::Database(e.to_string()))?;
                    let mut out = Vec::new();
                    let mut gt = None;
                    let mapped = stmt
                        .query_map(params![resolved_xuid], |r| {
                            Ok((
                                r.get::<_, String>(0)?,
                                r.get::<_, String>(1)?,
                                r.get::<_, i64>(2)?,
                                r.get::<_, String>(3)?,
                                r.get::<_, i64>(4)?,
                                "emulator".to_string(),
                                r.get::<_, i64>(5)? != 0,
                                r.get::<_, Option<String>>(6)?,
                                r.get::<_, String>(7)?,
                            ))
                        })
                        .map_err(|e| DomainError::Database(e.to_string()))?;
                    for r in mapped {
                        let (tid, tn, aid, nm, gs, orig, unl, uts, rgt) =
                            r.map_err(|e| DomainError::Database(e.to_string()))?;
                        if gt.is_none() && !rgt.is_empty() {
                            gt = Some(rgt);
                        }
                        out.push((tid, tn, aid, nm, gs, orig, unl, uts));
                    }
                    Ok((out, gt))
                })?;

                if friend_row.is_none() && remote_rows.is_empty() {
                    return Err(DomainError::NotFound(format!(
                        "perfil ou amigo '{clean_target}' não encontrado para comparação"
                    )));
                }
                let unlocked_sum: i64 = remote_rows.iter().filter(|r| r.6).map(|r| r.4).sum();
                let gt_b = friend_row
                    .as_ref()
                    .map(|f| f.friend_gamertag.clone())
                    .or(inferred_gt)
                    .unwrap_or_else(|| resolved_xuid.clone());
                let gs_b = friend_row
                    .as_ref()
                    .map(|f| f.gamerscore.max(unlocked_sum))
                    .unwrap_or(unlocked_sum);
                (
                    format!("remote:{resolved_xuid}"),
                    resolved_xuid,
                    gt_b,
                    gs_b,
                    true,
                    remote_rows,
                )
            };

        let mut map: BTreeMap<(String, String, String), XboxAchievementComparisonEntry> =
            BTreeMap::new();
        let mut titles_a = HashSet::new();
        let mut titles_b = HashSet::new();

        for r in rows_a {
            titles_a.insert(r.title_id_hex.clone());
            let orig = r.origin.as_str().to_string();
            let key = if orig == "emulator" {
                format!("id:{}", r.achievement_id)
            } else {
                format!("name:{}", r.name.to_lowercase())
            };
            let entry = map
                .entry((r.title_id_hex.clone(), orig.clone(), key))
                .or_insert_with(|| XboxAchievementComparisonEntry {
                    title_id_hex: r.title_id_hex,
                    title_name: r.title_name,
                    achievement_id: r.achievement_id,
                    name: r.name,
                    gamerscore: r.gamerscore,
                    origin: orig,
                    profile_a_unlocked: false,
                    profile_a_unlocked_at: None,
                    profile_b_unlocked: false,
                    profile_b_unlocked_at: None,
                });
            entry.profile_a_unlocked = r.is_unlocked;
            entry.profile_a_unlocked_at = r.unlocked_at;
        }

        for (tid, tname, aid, name, gs, orig, unlocked, unlocked_at) in rows_b {
            titles_b.insert(tid.clone());
            let key = if orig == "emulator" {
                format!("id:{aid}")
            } else {
                format!("name:{}", name.to_lowercase())
            };
            let entry = map
                .entry((tid.clone(), orig.clone(), key))
                .or_insert_with(|| XboxAchievementComparisonEntry {
                    title_id_hex: tid,
                    title_name: tname,
                    achievement_id: aid,
                    name,
                    gamerscore: gs,
                    origin: orig,
                    profile_a_unlocked: false,
                    profile_a_unlocked_at: None,
                    profile_b_unlocked: false,
                    profile_b_unlocked_at: None,
                });
            entry.profile_b_unlocked = unlocked;
            entry.profile_b_unlocked_at = unlocked_at;
        }

        let entries: Vec<XboxAchievementComparisonEntry> = map.into_values().collect();
        let mut per_title: BTreeMap<String, FriendTitleComparisonSummary> = BTreeMap::new();
        for e in &entries {
            let slot = per_title.entry(e.title_id_hex.clone()).or_insert_with(|| {
                FriendTitleComparisonSummary {
                    title_id_hex: e.title_id_hex.clone(),
                    title_name: e.title_name.clone(),
                    profile_a_unlocked: 0,
                    profile_a_gamerscore: 0,
                    profile_b_unlocked: 0,
                    profile_b_gamerscore: 0,
                    total_achievements: 0,
                    possible_gamerscore: 0,
                    is_shared: titles_a.contains(&e.title_id_hex)
                        && titles_b.contains(&e.title_id_hex),
                }
            });
            slot.total_achievements += 1;
            slot.possible_gamerscore += e.gamerscore;
            if e.profile_a_unlocked {
                slot.profile_a_unlocked += 1;
                slot.profile_a_gamerscore += e.gamerscore;
            }
            if e.profile_b_unlocked {
                slot.profile_b_unlocked += 1;
                slot.profile_b_gamerscore += e.gamerscore;
            }
        }

        let mut shared_titles: Vec<FriendTitleComparisonSummary> =
            per_title.into_values().collect();
        shared_titles.sort_by(|a, b| {
            b.is_shared
                .cmp(&a.is_shared)
                .then_with(|| {
                    (b.profile_a_gamerscore + b.profile_b_gamerscore)
                        .cmp(&(a.profile_a_gamerscore + a.profile_b_gamerscore))
                })
                .then_with(|| a.title_name.cmp(&b.title_name))
        });

        let mut friend_recent_unlocks: Vec<XboxAchievementComparisonEntry> = entries
            .iter()
            .filter(|e| e.profile_b_unlocked)
            .cloned()
            .collect();
        friend_recent_unlocks.sort_by(|a, b| b.profile_b_unlocked_at.cmp(&a.profile_b_unlocked_at));
        friend_recent_unlocks.truncate(10);

        let shared_titles_count = titles_a.intersection(&titles_b).count();
        Ok(DetailedFriendComparisonDto {
            comparison: XboxAchievementComparisonDto {
                profile_a_id: profile_a.id,
                profile_a_gamertag: profile_a.gamertag,
                profile_a_gamerscore: profile_a.gamerscore,
                profile_b_id: target_id,
                profile_b_gamertag: target_gt,
                profile_b_gamerscore: target_gs,
                shared_titles_count,
                entries,
            },
            target_is_remote_lan: is_remote_lan,
            target_xuid,
            shared_titles,
            friend_recent_unlocks,
        })
    }

    pub fn list_sync_events(
        &self,
        profile_id: &str,
        limit: i64,
    ) -> Result<Vec<AchievementSyncEventRecord>, DomainError> {
        self.db.with_connection(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, event_key, profile_id, xuid, title_id_hex, achievement_id,
                            gamerscore_applied, validation_status, sync_status, retry_count,
                            last_error, unlocked_at, created_at, synced_at
                     FROM xbox_live_achievement_sync_events
                     WHERE profile_id = ?1
                     ORDER BY created_at DESC
                     LIMIT ?2",
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let rows = stmt
                .query_map(params![profile_id, limit.clamp(1, 200)], |r| {
                    Ok(AchievementSyncEventRecord {
                        id: r.get(0)?,
                        event_key: r.get(1)?,
                        profile_id: r.get(2)?,
                        xuid: r.get(3)?,
                        title_id_hex: r.get(4)?,
                        achievement_id: r.get(5)?,
                        gamerscore_applied: r.get(6)?,
                        validation_status: r.get(7)?,
                        sync_status: r.get(8)?,
                        retry_count: r.get(9)?,
                        last_error: r.get(10)?,
                        unlocked_at: r.get(11)?,
                        created_at: r.get(12)?,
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

    fn sync_friend_gamerscore_for_profile(&self, profile_id: &str, xuid: &str, gamerscore: i64) {
        let _ = self.db.with_connection_mut(|conn| {
            let _ = conn.execute(
                "UPDATE xbox_live_friends
                 SET gamerscore = ?1
                 WHERE friend_profile_id = ?2 OR upper(friend_xuid) = upper(?3)",
                params![gamerscore.max(0), profile_id, xuid],
            );
            Ok(())
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn record_sync_event_row(
        &self,
        event_key: &str,
        profile_id: &str,
        xuid: &str,
        title_id_hex: &str,
        achievement_id: i64,
        gamerscore_applied: i64,
        validation_status: &str,
        sync_status: &str,
        last_error: Option<&str>,
        unlocked_at: &str,
        synced_at: Option<&str>,
    ) {
        let now = now_utc_rfc3339();
        let _ = self.db.with_connection_mut(|conn| {
            let _ = conn.execute(
                "INSERT INTO xbox_live_achievement_sync_events (
                    id, event_key, profile_id, xuid, title_id_hex, achievement_id,
                    gamerscore_applied, validation_status, sync_status, retry_count,
                    last_error, unlocked_at, created_at, synced_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0, ?10, ?11, ?12, ?13)
                 ON CONFLICT(event_key) DO UPDATE SET
                    validation_status = CASE
                        WHEN xbox_live_achievement_sync_events.validation_status IN ('verified_gpd', 'verified_spa')
                        THEN xbox_live_achievement_sync_events.validation_status
                        ELSE excluded.validation_status
                    END,
                    sync_status = excluded.sync_status,
                    last_error = excluded.last_error,
                    synced_at = COALESCE(excluded.synced_at, xbox_live_achievement_sync_events.synced_at)",
                params![
                    Uuid::new_v4().to_string(),
                    event_key,
                    profile_id,
                    xuid,
                    title_id_hex,
                    achievement_id.max(0),
                    gamerscore_applied.clamp(0, MAX_SINGLE_ACHIEVEMENT_GAMERSCORE),
                    validation_status,
                    sync_status,
                    last_error,
                    unlocked_at,
                    now,
                    synced_at,
                ],
            );
            Ok(())
        });
    }

    fn map_catalog_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<AchievementCatalogEntry> {
        Ok(AchievementCatalogEntry {
            title_id_hex: row.get(0)?,
            achievement_id: row.get(1)?,
            title_name: row.get(2)?,
            name: row.get(3)?,
            unlocked_description: row.get(4)?,
            locked_description: row.get(5)?,
            gamerscore: row.get(6)?,
            image_id: row.get(7)?,
            is_secret: row.get::<_, i64>(8)? != 0,
            icon_path: row.get(9)?,
            metadata_source: row.get(10)?,
            title_total_achievements: row.get(11)?,
            title_total_gamerscore: row.get(12)?,
            updated_at: row.get(13)?,
        })
    }
}

pub fn classify_gamerscore_tier_label(gamerscore: i64) -> &'static str {
    if gamerscore >= 100 {
        "Marco Epico (100G+)"
    } else if gamerscore >= 50 {
        "Conquista Maior (50G+)"
    } else if gamerscore >= 20 {
        "Conquista Media (20G+)"
    } else {
        "Conquista Padrao"
    }
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;
    use crate::domain::xbox_live::{XboxGamerZone, XboxNativeSyncStatus, XboxSubscriptionState};
    use crate::infrastructure::db::xbox_live_repo::CreateXboxLiveProfileInput;

    fn open_test_repo() -> (
        TempDir,
        DatabaseManager,
        XboxLiveRepository,
        XboxAchievementsRepository,
    ) {
        let dir = TempDir::new().expect("tempdir");
        let db = DatabaseManager::open(&dir.path().join("ach_unit.db")).expect("open db");
        let live = XboxLiveRepository::new(db.clone());
        let ach = XboxAchievementsRepository::new(db.clone());
        (dir, db, live, ach)
    }

    fn create_profile(
        live: &XboxLiveRepository,
        xuid: &str,
        gamertag: &str,
        active: bool,
    ) -> crate::domain::xbox_live::XboxLiveProfile {
        live.create_profile(&CreateXboxLiveProfileInput {
            xuid: xuid.to_string(),
            gamertag: gamertag.to_string(),
            motto: "Teste".to_string(),
            bio: "Bio".to_string(),
            gamer_zone: XboxGamerZone::Pro,
            gamerpic_path: None,
            avatar_style_json: "{}".to_string(),
            avatar_asset_pack_detected: false,
            subscription_state: XboxSubscriptionState::VirtualGoldActive,
            native_sync_status: XboxNativeSyncStatus::HubOnly,
            native_profile_path: None,
            linked_hub_profile_id: None,
            set_active: active,
            set_primary: active,
        })
        .expect("create profile")
    }

    #[test]
    fn canonical_event_key_and_tier_labels_are_deterministic() {
        assert_eq!(
            XboxAchievementsRepository::canonical_event_key("e030000077ad8650", "584111f7", 1),
            "E030000077AD8650:584111F7:1"
        );
        assert_eq!(classify_gamerscore_tier_label(10), "Conquista Padrao");
        assert_eq!(classify_gamerscore_tier_label(25), "Conquista Media (20G+)");
        assert_eq!(classify_gamerscore_tier_label(50), "Conquista Maior (50G+)");
        assert_eq!(classify_gamerscore_tier_label(100), "Marco Epico (100G+)");
    }

    #[test]
    fn enforces_canonical_spa_gamerscore_rejects_unknown_id_and_is_idempotent() {
        let (_dir, _db, live, ach) = open_test_repo();
        let profile = create_profile(&live, "E030000077AD8650", "HeroUnit", true);

        let upserted = ach
            .upsert_catalog_entries(&[
                UpsertCatalogAchievementInput {
                    title_id_hex: "584111F7".to_string(),
                    achievement_id: 1,
                    title_name: "Minecraft".to_string(),
                    name: "Taking Inventory".to_string(),
                    unlocked_description: "Open your inventory.".to_string(),
                    locked_description: "Open your inventory.".to_string(),
                    gamerscore: 10,
                    image_id: 1001,
                    is_secret: false,
                    icon_path: None,
                    metadata_source: "spa".to_string(),
                    title_total_achievements: 2,
                    title_total_gamerscore: 30,
                },
                UpsertCatalogAchievementInput {
                    title_id_hex: "584111F7".to_string(),
                    achievement_id: 2,
                    title_name: "Minecraft".to_string(),
                    name: "Getting Wood".to_string(),
                    unlocked_description: "Punch a tree.".to_string(),
                    locked_description: "Punch a tree.".to_string(),
                    gamerscore: 20,
                    image_id: 1002,
                    is_secret: false,
                    icon_path: None,
                    metadata_source: "spa".to_string(),
                    title_total_achievements: 2,
                    title_total_gamerscore: 30,
                },
            ])
            .expect("upsert catalog");
        assert_eq!(upserted, 2);

        // Client attempts to spoof 999G for canonical 10G achievement #1 -> backend enforces 10G!
        let first = ach
            .process_validated_unlock(&ValidatedUnlockInput {
                event_key: None,
                profile_id: profile.id.clone(),
                xuid: profile.xuid.clone(),
                gamertag: profile.gamertag.clone(),
                title_id_hex: "584111F7".to_string(),
                title_name: "Tampered Title".to_string(),
                achievement_id: 1,
                client_name: "Fake Name".to_string(),
                client_description: "Fake".to_string(),
                client_locked_description: "Fake".to_string(),
                client_gamerscore: 999,
                client_is_secret: true,
                unlocked_at: Some("2026-11-29T10:00:00Z".to_string()),
                icon_path: None,
            })
            .expect("validated unlock");
        assert_eq!(first.validation_status, "verified_spa");
        assert!(first.newly_unlocked);
        assert_eq!(first.achievement.gamerscore, 10);
        assert_eq!(first.achievement.name, "Taking Inventory");
        assert_eq!(first.total_gamerscore, 10);
        assert_eq!(first.title_achievements_unlocked, 1);
        assert_eq!(first.title_achievements_total, 2);
        assert_eq!(first.title_gamerscore_earned, 10);
        assert_eq!(first.title_gamerscore_possible, 30);

        // Duplicate unlock must NOT double-increment Gamerscore and preserves earliest unlocked_at
        let dup = ach
            .process_validated_unlock(&ValidatedUnlockInput {
                event_key: None,
                profile_id: profile.id.clone(),
                xuid: profile.xuid.clone(),
                gamertag: profile.gamertag.clone(),
                title_id_hex: "584111F7".to_string(),
                title_name: "Minecraft".to_string(),
                achievement_id: 1,
                client_name: "Taking Inventory".to_string(),
                client_description: "Open your inventory.".to_string(),
                client_locked_description: "Open your inventory.".to_string(),
                client_gamerscore: 10,
                client_is_secret: false,
                unlocked_at: Some("2026-11-29T12:00:00Z".to_string()),
                icon_path: None,
            })
            .expect("duplicate idempotent");
        assert!(!dup.newly_unlocked);
        assert_eq!(dup.total_gamerscore, 10);
        assert_eq!(
            dup.achievement.unlocked_at.as_deref(),
            Some("2026-11-29T10:00:00Z")
        );

        // Non-existent achievement_id against complete catalog must be rejected and audited
        let rejected = ach.process_validated_unlock(&ValidatedUnlockInput {
            event_key: None,
            profile_id: profile.id.clone(),
            xuid: profile.xuid.clone(),
            gamertag: profile.gamertag.clone(),
            title_id_hex: "584111F7".to_string(),
            title_name: "Minecraft".to_string(),
            achievement_id: 99,
            client_name: "Ghost".to_string(),
            client_description: "".to_string(),
            client_locked_description: "".to_string(),
            client_gamerscore: 100,
            client_is_secret: false,
            unlocked_at: None,
            icon_path: None,
        });
        assert!(rejected.is_err());
        assert_eq!(live.get_profile(&profile.id).unwrap().gamerscore, 10);

        // Unverified title without metadata is honestly labeled and capped safely
        let unverified = ach
            .process_validated_unlock(&ValidatedUnlockInput {
                event_key: None,
                profile_id: profile.id.clone(),
                xuid: profile.xuid.clone(),
                gamertag: profile.gamertag.clone(),
                title_id_hex: "4D5307E6".to_string(),
                title_name: "Halo 3".to_string(),
                achievement_id: 7,
                client_name: "Landfall".to_string(),
                client_description: "Finish mission 1.".to_string(),
                client_locked_description: "Finish mission 1.".to_string(),
                client_gamerscore: 5000, // clamped to MAX_SINGLE_ACHIEVEMENT_GAMERSCORE (1000)
                client_is_secret: false,
                unlocked_at: None,
                icon_path: None,
            })
            .expect("unverified fallback");
        assert_eq!(unverified.validation_status, "unverified_no_metadata");
        assert_eq!(
            unverified.achievement.gamerscore,
            MAX_SINGLE_ACHIEVEMENT_GAMERSCORE
        );
        assert_eq!(
            unverified.total_gamerscore,
            10 + MAX_SINGLE_ACHIEVEMENT_GAMERSCORE
        );
    }

    #[test]
    fn rejects_invalid_title_id_achievement_id_and_mismatched_xuid() {
        let (_dir, _db, live, ach) = open_test_repo();
        let profile = create_profile(&live, "E030000077AD8650", "GuardUnit", true);

        for (xuid, tid, aid) in [
            ("E030000077AD8650", "00000000", 1),
            ("E030000077AD8650", "INVALID!", 1),
            ("E030000077AD8650", "584111F7", 0),
            ("E030000077AD8650", "584111F7", -5),
            ("E030000077AD8650", "584111F7", 70_000),
            ("E030000099999999", "584111F7", 1), // mismatched XUID
        ] {
            let res = ach.process_validated_unlock(&ValidatedUnlockInput {
                event_key: None,
                profile_id: profile.id.clone(),
                xuid: xuid.to_string(),
                gamertag: profile.gamertag.clone(),
                title_id_hex: tid.to_string(),
                title_name: "Test".to_string(),
                achievement_id: aid,
                client_name: "X".to_string(),
                client_description: "".to_string(),
                client_locked_description: "".to_string(),
                client_gamerscore: 10,
                client_is_secret: false,
                unlocked_at: None,
                icon_path: None,
            });
            assert!(
                res.is_err(),
                "expected validation failure for ({xuid}, {tid}, {aid})"
            );
        }
    }
}

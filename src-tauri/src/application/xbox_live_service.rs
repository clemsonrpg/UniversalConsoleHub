use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::params;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::adapters::profiles::xenia_canary_profile::XeniaCanaryProfileProvider;
use crate::adapters::trophies::xenia_gpd_reader::discover_xenia_profile_gpds;
use crate::adapters::xenia_canary::{XeniaCanaryAdapter, XeniaConfigApplyReport};
use crate::domain::console_profile::ConsoleProfileProvider;
use crate::domain::error::DomainError;
use crate::domain::player::now_utc_rfc3339;
use crate::domain::session::{ActiveSessionPhase, ActiveSessionSnapshot, LaunchTarget};
use crate::domain::xbox_live::{
    generate_unique_local_xuid, validate_xbox_gamertag, validate_xbox_title_id, validate_xbox_xuid,
    XboxAchievementOrigin, XboxGamerZone, XboxLiveAchievementRecord, XboxLiveCapabilityItem,
    XboxLiveFriendRecord, XboxLiveGroupRecord, XboxLiveMessageRecord, XboxLiveOverviewDto,
    XboxLiveProfile, XboxLiveProfileBackupReport, XboxLiveProfileExportBundle,
    XboxLiveSessionRecord, XboxLiveSyncReport, XboxMessageType, XboxNativeSyncStatus,
    XboxPresenceState, XboxSessionMode, XboxSessionStatus, XboxSubscriptionState,
    XeniaNetplayCapabilityReport,
};
use crate::infrastructure::db::manager::DatabaseManager;
use crate::infrastructure::db::repositories::SqliteRepositories;
use crate::infrastructure::db::xbox_live_repo::{
    AddXboxFriendInput, CreateXboxLiveProfileInput, CreateXboxSessionInput, SendXboxMessageInput,
    UpsertSyncedXboxProfileInput, UpsertXboxAchievementInput, UpsertXboxTitleInput,
    XboxLiveRepository,
};
use crate::infrastructure::system::cover_cache::CoverCache;
use crate::infrastructure::system::security::SecurityManager;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateXboxProfileRequest {
    pub gamertag: String,
    pub custom_xuid: Option<String>,
    pub motto: Option<String>,
    pub bio: Option<String>,
    pub gamer_zone: Option<XboxGamerZone>,
    pub subscription_state: Option<XboxSubscriptionState>,
    pub provision_in_xenia: Option<bool>,
    pub set_active: Option<bool>,
    pub set_primary: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateXboxProfileRequest {
    pub profile_id: String,
    pub gamertag: String,
    pub motto: String,
    pub bio: String,
    pub gamer_zone: XboxGamerZone,
    pub avatar_style_json: Option<String>,
    pub settings_json: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordManualXboxAchievementRequest {
    pub profile_id: String,
    pub title_id_hex: String,
    pub title_name: String,
    pub name: String,
    pub description: String,
    pub gamerscore: i64,
    pub is_secret: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddXboxFriendRequest {
    pub owner_profile_id: String,
    pub friend_gamertag: String,
    pub friend_xuid: Option<String>,
    pub gamerscore: Option<i64>,
    pub presence_state: Option<XboxPresenceState>,
    pub current_activity: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SendXboxMessageRequest {
    pub sender_profile_id: String,
    pub recipient_profile_id: String,
    pub subject: String,
    pub body: String,
    pub message_type: Option<XboxMessageType>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateXboxSessionRequest {
    pub host_profile_id: String,
    pub title_id_hex: Option<String>,
    pub game_title: String,
    pub session_mode: XboxSessionMode,
    pub max_players: Option<i64>,
    pub endpoint_hint: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XeniaLaunchProfileBinding {
    pub profile_id: String,
    pub gamertag: String,
    pub xuid: String,
    pub cli_args: Vec<String>,
    pub config_backup_path: Option<String>,
}

#[derive(Clone)]
pub struct XboxLiveService {
    db: DatabaseManager,
    repos: SqliteRepositories,
    xbox_repo: XboxLiveRepository,
    cover_cache_dir: PathBuf,
    backup_dir: PathBuf,
}

impl XboxLiveService {
    pub fn new(db: DatabaseManager, cover_cache_dir: PathBuf, backup_dir: PathBuf) -> Self {
        Self {
            repos: SqliteRepositories::new(db.clone()),
            xbox_repo: XboxLiveRepository::new(db.clone()),
            db,
            cover_cache_dir,
            backup_dir,
        }
    }

    pub fn repository(&self) -> &XboxLiveRepository {
        &self.xbox_repo
    }

    fn resolve_xenia_exe_and_root(&self) -> Option<(PathBuf, PathBuf)> {
        let emu = self
            .repos
            .list_emulators()
            .ok()?
            .into_iter()
            .find(|e| e.slug == "xenia-canary" || e.console_slug == "xbox360")?;
        let exe = PathBuf::from(emu.executable_path?);
        if !exe.is_file() {
            return None;
        }
        let root = exe.parent()?.to_path_buf();
        Some((exe, root))
    }

    /// Scans Xenia Canary / Guide LLE storage strictly read-only, syncing discovered Xbox 360
    /// profiles, STFS/GPD Gamerpics, played title history (`FFFE07D1.gpd`), and native
    /// achievements + Gamerscore (`<TitleID>.gpd`) idempotently into SQLite.
    pub fn sync_from_xenia(&self) -> Result<XboxLiveSyncReport, DomainError> {
        let synced_at = now_utc_rfc3339();
        let Some((exe_path, root_dir)) = self.resolve_xenia_exe_and_root() else {
            return Ok(XboxLiveSyncReport {
                profiles_discovered: 0,
                profiles_synced: 0,
                titles_synced: 0,
                native_achievements_synced: 0,
                native_unlocks_detected: 0,
                gamerpics_cached: 0,
                avatar_asset_pack_detected: false,
                diagnostics: vec![
                    "Xenia Canary não configurado ou executável ausente. O Universal Xbox Live continua operacional offline com todos os dados locais preservados."
                        .to_string(),
                ],
                synced_at,
            });
        };

        let mut diagnostics = Vec::new();
        let caps = XeniaCanaryAdapter::detect_netplay_and_avatar_capabilities(
            Some(&root_dir),
            Some(&exe_path),
        );
        let layout = XeniaCanaryAdapter::resolve_storage_layout(&root_dir);
        let log_info = XeniaCanaryAdapter::inspect_xenia_log_analysis(&root_dir);
        let profile_provider = XeniaCanaryProfileProvider::new();
        let native_snap = profile_provider.collect_native_snapshot(Some(&exe_path));
        let gpd_profiles = discover_xenia_profile_gpds(&root_dir);

        let linked_hub_profile_id = self.repos.get_active_profile().ok().map(|p| p.id);

        // Merge XUIDs from both profile container scan and GPD scan
        let mut discovered_meta: BTreeMap<String, (String, PathBuf)> = BTreeMap::new();
        for user in native_snap.local_users {
            if let Ok(valid_xuid) = validate_xbox_xuid(&user.native_user_key) {
                discovered_meta.insert(valid_xuid, (user.display_name, user.source_path));
            }
        }
        let mut gpd_by_xuid = BTreeMap::new();
        for gpd_prof in gpd_profiles {
            if let Ok(valid_xuid) = validate_xbox_xuid(&gpd_prof.xuid) {
                discovered_meta
                    .entry(valid_xuid.clone())
                    .or_insert_with(|| {
                        let gt = log_info
                            .detected_gamertags
                            .get(&valid_xuid)
                            .cloned()
                            .unwrap_or_else(|| format!("Xbox360 {}", &valid_xuid[12..]));
                        (gt, gpd_prof.profile_dir.clone())
                    });
                gpd_by_xuid.insert(valid_xuid, gpd_prof);
            }
        }

        // Index Hub Xbox 360 games for linking played titles cleanly
        let hub_xbox_games: Vec<(String, String)> = self
            .repos
            .get_active_profile()
            .ok()
            .and_then(|p| self.repos.list_games(&p.id).ok())
            .unwrap_or_default()
            .into_iter()
            .filter(|g| g.console_slug == "xbox360")
            .map(|g| (g.id, g.title))
            .collect();

        let mut seen_xuids: HashSet<String> = HashSet::new();
        let mut profiles_synced = 0usize;
        let mut titles_synced = 0usize;
        let mut native_achievements_synced = 0usize;
        let mut native_unlocks_detected = 0usize;
        let mut gamerpics_cached = 0usize;

        for (xuid, (raw_gamertag, source_path)) in &discovered_meta {
            seen_xuids.insert(xuid.clone());
            let gpd_data = gpd_by_xuid.get(xuid);

            // Try extracting Gamerpic PNG read-only from FFFE07D1.gpd image 0x8000 or STFS profile header
            let mut cached_gamerpic: Option<String> = None;
            let raw_gamerpic_png = gpd_data
                .and_then(|d| d.dashboard_gpd.as_ref())
                .and_then(|dash| dash.images.get(&0x8000).cloned())
                .or_else(|| {
                    layout.virtual_hdd_content_dir.as_deref().and_then(|dir| {
                        XeniaCanaryProfileProvider::extract_profile_gamerpic_png(dir, xuid)
                    })
                })
                .or_else(|| {
                    XeniaCanaryProfileProvider::extract_profile_gamerpic_png(
                        &layout.content_dir,
                        xuid,
                    )
                });
            if let Some(png_bytes) = raw_gamerpic_png {
                if let Ok(cached) =
                    CoverCache::import_image_bytes(&png_bytes, &self.cover_cache_dir)
                {
                    cached_gamerpic = Some(cached.to_string_lossy().to_string());
                    gamerpics_cached += 1;
                }
            }

            let resolved_gamertag = log_info
                .detected_gamertags
                .get(xuid)
                .cloned()
                .unwrap_or_else(|| raw_gamertag.clone());

            let profile = self
                .xbox_repo
                .upsert_synced_profile(&UpsertSyncedXboxProfileInput {
                    xuid: xuid.clone(),
                    gamertag: resolved_gamertag,
                    gamerpic_path: cached_gamerpic,
                    avatar_asset_pack_detected: caps.avatar_asset_pack_detected,
                    native_profile_path: Some(source_path.to_string_lossy().to_string()),
                    linked_hub_profile_id: linked_hub_profile_id.clone(),
                })?;
            profiles_synced += 1;

            if let Some(gpd) = gpd_data {
                diagnostics.extend(gpd.diagnostics.clone());
                let mut dash_title_names: BTreeMap<String, String> = BTreeMap::new();

                if let Some(dash) = gpd.dashboard_gpd.as_ref() {
                    for t in &dash.titles {
                        dash_title_names.insert(t.title_id_hex.clone(), t.title_name.clone());
                        let matched_game_id = hub_xbox_games
                            .iter()
                            .find(|(_, gt)| gt.eq_ignore_ascii_case(&t.title_name))
                            .map(|(gid, _)| gid.clone());
                        let _ = self.xbox_repo.upsert_profile_title(&UpsertXboxTitleInput {
                            profile_id: profile.id.clone(),
                            title_id_hex: t.title_id_hex.clone(),
                            game_id: matched_game_id,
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
                        titles_synced += 1;
                    }
                }

                for (title_id_hex, title_gpd) in &gpd.title_gpds {
                    let title_name = title_gpd
                        .title_string
                        .clone()
                        .or_else(|| dash_title_names.get(title_id_hex).cloned())
                        .unwrap_or_else(|| format!("Xbox 360 Title {title_id_hex}"));

                    let title_icon_path = title_gpd.images.get(&0x8000).and_then(|png| {
                        CoverCache::import_image_bytes(png, &self.cover_cache_dir)
                            .ok()
                            .map(|p| p.to_string_lossy().to_string())
                    });

                    let total_possible_gs: i64 =
                        title_gpd.achievements.iter().map(|a| a.gamerscore).sum();
                    let earned_gs: i64 = title_gpd
                        .achievements
                        .iter()
                        .filter(|a| a.is_unlocked)
                        .map(|a| a.gamerscore)
                        .sum();
                    let unlocked_cnt = title_gpd
                        .achievements
                        .iter()
                        .filter(|a| a.is_unlocked)
                        .count() as i64;
                    let matched_game_id = hub_xbox_games
                        .iter()
                        .find(|(_, gt)| gt.eq_ignore_ascii_case(&title_name))
                        .map(|(gid, _)| gid.clone());

                    let _ = self.xbox_repo.upsert_profile_title(&UpsertXboxTitleInput {
                        profile_id: profile.id.clone(),
                        title_id_hex: title_id_hex.clone(),
                        game_id: matched_game_id,
                        title_name: title_name.clone(),
                        icon_path: title_icon_path,
                        achievements_unlocked: unlocked_cnt,
                        achievements_total: title_gpd.achievements.len() as i64,
                        gamerscore_earned: earned_gs,
                        gamerscore_possible: total_possible_gs,
                        playtime_seconds: 0,
                        last_played_at: None,
                        source_origin: XboxAchievementOrigin::Emulator,
                    });
                    if !dash_title_names.contains_key(title_id_hex) {
                        titles_synced += 1;
                    }

                    let ach_repo = crate::infrastructure::db::xbox_achievements_repo::XboxAchievementsRepository::new(self.db.clone());
                    let mut catalog_batch = Vec::with_capacity(title_gpd.achievements.len());
                    for ach in &title_gpd.achievements {
                        let ach_icon =
                            title_gpd
                                .images
                                .get(&u64::from(ach.image_id))
                                .and_then(|png| {
                                    CoverCache::import_image_bytes(png, &self.cover_cache_dir)
                                        .ok()
                                        .map(|p| p.to_string_lossy().to_string())
                                });
                        catalog_batch.push(
                            crate::infrastructure::db::xbox_achievements_repo::UpsertCatalogAchievementInput {
                                title_id_hex: title_id_hex.clone(),
                                achievement_id: i64::from(ach.achievement_id),
                                title_name: title_name.clone(),
                                name: ach.name.clone(),
                                unlocked_description: ach.unlocked_description.clone(),
                                locked_description: ach.locked_description.clone(),
                                gamerscore: ach.gamerscore,
                                image_id: i64::from(ach.image_id),
                                is_secret: ach.is_secret,
                                icon_path: ach_icon.clone(),
                                metadata_source: "gpd".to_string(),
                                title_total_achievements: title_gpd.achievements.len() as i64,
                                title_total_gamerscore: total_possible_gs,
                            },
                        );
                        let rarity_label = classify_gamerscore_tier(ach.gamerscore);
                        let (_, newly_unlocked) = self.xbox_repo.upsert_profile_achievement(
                            &UpsertXboxAchievementInput {
                                profile_id: profile.id.clone(),
                                title_id_hex: title_id_hex.clone(),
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
                                rarity_label: Some(rarity_label.to_string()),
                            },
                        )?;
                        native_achievements_synced += 1;
                        if newly_unlocked {
                            native_unlocks_detected += 1;
                        }
                    }
                    let _ = ach_repo.upsert_catalog_entries(&catalog_batch);
                }
            }

            let _ = self.xbox_repo.recompute_profile_gamerscore(&profile.id);
        }

        let _ = self
            .xbox_repo
            .mark_unseen_native_profiles_missing(&seen_xuids);

        if native_unlocks_detected > 0 {
            self.record_hub_activity(
                "xbox_live_achievements_synced",
                "xbox360",
                &format!(
                    "{native_unlocks_detected} conquista(s) nativa(s) Xbox 360 sincronizada(s) via XDBF/GPD."
                ),
            );
        }

        Ok(XboxLiveSyncReport {
            profiles_discovered: discovered_meta.len(),
            profiles_synced,
            titles_synced,
            native_achievements_synced,
            native_unlocks_detected,
            gamerpics_cached,
            avatar_asset_pack_detected: caps.avatar_asset_pack_detected,
            diagnostics,
            synced_at,
        })
    }

    pub fn create_profile(
        &self,
        req: CreateXboxProfileRequest,
    ) -> Result<XboxLiveProfile, DomainError> {
        let valid_gt = validate_xbox_gamertag(&req.gamertag)?;
        let existing_xuids = self.xbox_repo.list_existing_xuids()?;
        let xuid = match req.custom_xuid.as_deref() {
            Some(raw) if !raw.trim().is_empty() => validate_xbox_xuid(raw)?,
            _ => generate_unique_local_xuid(&valid_gt, &existing_xuids),
        };

        let xenia_info = self.resolve_xenia_exe_and_root();
        let caps = match xenia_info.as_ref() {
            Some((exe, root)) => {
                XeniaCanaryAdapter::detect_netplay_and_avatar_capabilities(Some(root), Some(exe))
            }
            None => XeniaCanaryAdapter::detect_netplay_and_avatar_capabilities(None, None),
        };
        let wants_xenia_provision = req.provision_in_xenia.unwrap_or(true) && xenia_info.is_some();
        let native_sync_status = if wants_xenia_provision {
            XboxNativeSyncStatus::PendingXeniaProvision
        } else {
            XboxNativeSyncStatus::HubOnly
        };

        let linked_hub_profile_id = self.repos.get_active_profile().ok().map(|p| p.id);
        let profile = self.xbox_repo.create_profile(&CreateXboxLiveProfileInput {
            xuid,
            gamertag: valid_gt,
            motto: req.motto.unwrap_or_default(),
            bio: req.bio.unwrap_or_default(),
            gamer_zone: req.gamer_zone.unwrap_or(XboxGamerZone::Recreation),
            gamerpic_path: None,
            avatar_style_json: r##"{"theme":"NXE Classic","accent":"#107C10"}"##.to_string(),
            avatar_asset_pack_detected: caps.avatar_asset_pack_detected,
            subscription_state: req
                .subscription_state
                .unwrap_or(XboxSubscriptionState::LocalAccount),
            native_sync_status,
            native_profile_path: None,
            linked_hub_profile_id,
            set_active: req.set_active.unwrap_or(false),
            set_primary: req.set_primary.unwrap_or(false),
        })?;

        if profile.is_active {
            let _ = self.apply_profile_to_xenia_config(&profile);
        }

        self.record_hub_activity(
            "xbox_live_profile_created",
            &profile.id,
            &format!(
                "Perfil Universal Xbox Live '{}' (XUID {}) criado.",
                profile.gamertag, profile.xuid
            ),
        );

        Ok(self.sanitize_profile(profile))
    }

    pub fn update_profile(
        &self,
        req: UpdateXboxProfileRequest,
    ) -> Result<XboxLiveProfile, DomainError> {
        let updated = self.xbox_repo.update_profile_identity(
            &req.profile_id,
            &req.gamertag,
            &req.motto,
            &req.bio,
            req.gamer_zone,
            req.avatar_style_json.as_deref(),
            req.settings_json.as_deref(),
        )?;
        Ok(self.sanitize_profile(updated))
    }

    pub fn set_profile_gamerpic(
        &self,
        profile_id: &str,
        image_path: &str,
    ) -> Result<XboxLiveProfile, DomainError> {
        let trimmed = image_path.trim();
        if trimmed.is_empty() {
            return Err(DomainError::Validation(
                "caminho da imagem Gamerpic não pode estar vazio".to_string(),
            ));
        }
        let cached = CoverCache::import_local_image(Path::new(trimmed), &self.cover_cache_dir)?;
        let updated = self
            .xbox_repo
            .update_profile_gamerpic(profile_id, Some(&cached.to_string_lossy()))?;
        Ok(self.sanitize_profile(updated))
    }

    pub fn set_active_profile(&self, profile_id: &str) -> Result<XboxLiveProfile, DomainError> {
        let active = self.xbox_repo.set_active_profile(profile_id)?;
        let _ = self.apply_profile_to_xenia_config(&active);
        Ok(self.sanitize_profile(active))
    }

    pub fn set_primary_profile(&self, profile_id: &str) -> Result<XboxLiveProfile, DomainError> {
        let primary = self.xbox_repo.set_primary_profile(profile_id)?;
        Ok(self.sanitize_profile(primary))
    }

    pub fn delete_profile(&self, profile_id: &str) -> Result<(), DomainError> {
        let existing = self.xbox_repo.get_profile(profile_id)?;
        self.xbox_repo.delete_profile(profile_id)?;
        if let Ok(Some(next_active)) = self.xbox_repo.get_active_profile() {
            let _ = self.apply_profile_to_xenia_config(&next_active);
        }
        self.record_hub_activity(
            "xbox_live_profile_deleted",
            profile_id,
            &format!(
                "Perfil Universal Xbox Live '{}' (XUID {}) removido do Hub (arquivos nativos no disco do Xenia preservados).",
                existing.gamertag, existing.xuid
            ),
        );
        Ok(())
    }

    pub fn set_subscription_state(
        &self,
        profile_id: &str,
        state: XboxSubscriptionState,
    ) -> Result<XboxLiveProfile, DomainError> {
        let updated = self.xbox_repo.set_subscription_state(profile_id, state)?;
        self.record_hub_activity(
            "xbox_live_subscription_changed",
            profile_id,
            &format!(
                "Status Universal Xbox Live de '{}' alterado para '{}'.",
                updated.gamertag,
                state.as_str()
            ),
        );
        Ok(self.sanitize_profile(updated))
    }

    pub fn set_presence_state(
        &self,
        profile_id: &str,
        state: XboxPresenceState,
        activity_text: &str,
    ) -> Result<XboxLiveProfile, DomainError> {
        let updated = self
            .xbox_repo
            .set_presence_state(profile_id, state, activity_text)?;
        Ok(self.sanitize_profile(updated))
    }

    /// Explicitly records a user-entered manual achievement inside the Hub.
    /// STRICTLY tagged `origin = 'local'` so it is NEVER presented as a native Xenia unlock.
    pub fn record_manual_achievement(
        &self,
        req: RecordManualXboxAchievementRequest,
    ) -> Result<XboxLiveAchievementRecord, DomainError> {
        let _ = self.xbox_repo.get_profile(&req.profile_id)?;
        let title_id = validate_xbox_title_id(&req.title_id_hex)?;
        let title_name = req.title_name.trim();
        if title_name.is_empty() {
            return Err(DomainError::Validation(
                "título do jogo não pode estar vazio".to_string(),
            ));
        }
        let name = req.name.trim();
        if name.is_empty() {
            return Err(DomainError::Validation(
                "nome da conquista não pode estar vazio".to_string(),
            ));
        }
        if req.gamerscore < 0 || req.gamerscore > 1000 {
            return Err(DomainError::Validation(
                "Gamerscore da conquista deve estar entre 0G e 1000G".to_string(),
            ));
        }

        let existing = self
            .xbox_repo
            .list_profile_achievements(&req.profile_id, Some(&title_id))?;
        let next_manual_id = existing
            .iter()
            .filter(|a| a.origin == XboxAchievementOrigin::Local)
            .map(|a| a.achievement_id)
            .max()
            .unwrap_or(9000)
            + 1;

        let now = now_utc_rfc3339();
        let _ = self.xbox_repo.upsert_profile_title(&UpsertXboxTitleInput {
            profile_id: req.profile_id.clone(),
            title_id_hex: title_id.clone(),
            game_id: None,
            title_name: title_name.to_string(),
            icon_path: None,
            achievements_unlocked: 0,
            achievements_total: 0,
            gamerscore_earned: 0,
            gamerscore_possible: 0,
            playtime_seconds: 0,
            last_played_at: Some(now.clone()),
            source_origin: XboxAchievementOrigin::Local,
        })?;

        let (rec, _) = self
            .xbox_repo
            .upsert_profile_achievement(&UpsertXboxAchievementInput {
                profile_id: req.profile_id.clone(),
                title_id_hex: title_id,
                title_name: title_name.to_string(),
                achievement_id: next_manual_id,
                name: name.to_string(),
                description: req.description.trim().to_string(),
                locked_description: req.description.trim().to_string(),
                gamerscore: req.gamerscore,
                is_secret: req.is_secret.unwrap_or(false),
                is_unlocked: true,
                unlocked_at: Some(now),
                icon_path: None,
                origin: XboxAchievementOrigin::Local,
                rarity_label: Some("Registro Manual do Hub".to_string()),
            })?;

        let _ = self
            .xbox_repo
            .recompute_profile_gamerscore(&req.profile_id)?;
        Ok(rec)
    }

    pub fn add_friend(
        &self,
        req: AddXboxFriendRequest,
    ) -> Result<XboxLiveFriendRecord, DomainError> {
        let owner = self.xbox_repo.get_profile(&req.owner_profile_id)?;
        let valid_gt = validate_xbox_gamertag(&req.friend_gamertag)?;

        // Match an existing local Xbox Live profile by Gamertag or XUID first
        let all_profiles = self.xbox_repo.list_profiles()?;
        let matched_local = all_profiles.into_iter().find(|p| {
            p.id != owner.id
                && (p.gamertag.eq_ignore_ascii_case(&valid_gt)
                    || req
                        .friend_xuid
                        .as_deref()
                        .is_some_and(|x| p.xuid.eq_ignore_ascii_case(x.trim())))
        });

        let (friend_profile_id, friend_xuid, friend_gt, gamerpic, gs, pres, act) =
            if let Some(lp) = matched_local {
                (
                    Some(lp.id),
                    lp.xuid,
                    lp.gamertag,
                    lp.gamerpic_path,
                    lp.gamerscore,
                    lp.presence_state,
                    lp.presence_activity_text,
                )
            } else {
                let mut used = self.xbox_repo.list_existing_xuids()?;
                for f in self.xbox_repo.list_friends(&owner.id)? {
                    used.insert(f.friend_xuid);
                }
                let xuid = match req.friend_xuid.as_deref() {
                    Some(raw) if !raw.trim().is_empty() => validate_xbox_xuid(raw)?,
                    _ => generate_unique_local_xuid(&format!("friend:{valid_gt}"), &used),
                };
                (
                    None,
                    xuid,
                    valid_gt,
                    None,
                    req.gamerscore.unwrap_or(0).max(0),
                    req.presence_state.unwrap_or(XboxPresenceState::Offline),
                    req.current_activity.unwrap_or_default(),
                )
            };

        let mut friend = self.xbox_repo.add_friend(&AddXboxFriendInput {
            owner_profile_id: owner.id,
            friend_profile_id,
            friend_xuid,
            friend_gamertag: friend_gt,
            gamerpic_path: gamerpic,
            gamerscore: gs,
            presence_state: pres,
            current_activity: act,
            recent_games: Vec::new(),
            notes: req.notes.unwrap_or_default(),
        })?;
        friend.gamerpic_path = CoverCache::sanitize_cover_for_frontend(
            friend.gamerpic_path.as_deref(),
            &self.cover_cache_dir,
        );
        Ok(friend)
    }

    pub fn remove_friend(
        &self,
        owner_profile_id: &str,
        friend_id: &str,
    ) -> Result<(), DomainError> {
        self.xbox_repo.remove_friend(owner_profile_id, friend_id)
    }

    pub fn create_group(
        &self,
        owner_profile_id: &str,
        name: &str,
        description: &str,
    ) -> Result<XboxLiveGroupRecord, DomainError> {
        let owner = self.xbox_repo.get_profile(owner_profile_id)?;
        if !owner.subscription_state.enables_social_features() {
            return Err(DomainError::Validation(
                "Ative o Gold Virtual (ecossistema local Universal Xbox Live) neste perfil para criar grupos locais de jogadores."
                    .to_string(),
            ));
        }
        self.xbox_repo
            .create_group(owner_profile_id, name, description)
    }

    pub fn delete_group(&self, owner_profile_id: &str, group_id: &str) -> Result<(), DomainError> {
        self.xbox_repo.delete_group(owner_profile_id, group_id)
    }

    pub fn set_group_membership(
        &self,
        owner_profile_id: &str,
        group_id: &str,
        friend_id: &str,
        is_member: bool,
    ) -> Result<(), DomainError> {
        self.xbox_repo
            .set_group_membership(owner_profile_id, group_id, friend_id, is_member)
    }

    pub fn send_message(
        &self,
        req: SendXboxMessageRequest,
    ) -> Result<XboxLiveMessageRecord, DomainError> {
        let sender = self.xbox_repo.get_profile(&req.sender_profile_id)?;
        if !sender.subscription_state.enables_social_features() {
            return Err(DomainError::Validation(
                "Ative o Gold Virtual (ecossistema local Universal Xbox Live) neste perfil para enviar mensagens e convites locais."
                    .to_string(),
            ));
        }
        let recipient = self.xbox_repo.get_profile(&req.recipient_profile_id)?;
        self.xbox_repo.send_message(&SendXboxMessageInput {
            sender_profile_id: Some(sender.id),
            sender_gamertag: sender.gamertag,
            recipient_profile_id: recipient.id,
            recipient_gamertag: recipient.gamertag,
            subject: req.subject,
            body: req.body,
            message_type: req.message_type.unwrap_or(XboxMessageType::Text),
        })
    }

    pub fn mark_message_read(&self, profile_id: &str, message_id: &str) -> Result<(), DomainError> {
        self.xbox_repo.mark_message_read(profile_id, message_id)
    }

    pub fn delete_message(&self, profile_id: &str, message_id: &str) -> Result<(), DomainError> {
        self.xbox_repo.delete_message(profile_id, message_id)
    }

    pub fn create_session(
        &self,
        req: CreateXboxSessionRequest,
    ) -> Result<XboxLiveSessionRecord, DomainError> {
        let host = self.xbox_repo.get_profile(&req.host_profile_id)?;
        if !host.subscription_state.enables_social_features() {
            return Err(DomainError::Validation(
                "Ative o Gold Virtual (ecossistema local Universal Xbox Live) neste perfil para criar sessões multiplayer ou grupos locais."
                    .to_string(),
            ));
        }

        let caps = self.detect_current_netplay_capabilities();
        if matches!(
            req.session_mode,
            XboxSessionMode::NetplayApi | XboxSessionMode::SystemLinkLan
        ) && !caps.supports_netplay_api
            && !caps.supports_system_link_lan
        {
            return Err(DomainError::Validation(format!(
                "O executável atual ({}) não possui suporte a Netplay/System Link (`api_address` ausente no .toml). Use o modo 'local_party' (Grupo Local) ou configure um build Xenia Canary Netplay compatível.",
                caps.build_variant
            )));
        }

        let join_code = format!(
            "UXL-{}",
            Uuid::new_v4()
                .simple()
                .to_string()
                .chars()
                .take(6)
                .collect::<String>()
                .to_ascii_uppercase()
        );
        self.xbox_repo.create_session(&CreateXboxSessionInput {
            host_profile_id: host.id,
            title_id_hex: req.title_id_hex,
            game_title: req.game_title,
            session_mode: req.session_mode,
            max_players: req.max_players.unwrap_or(4),
            join_code,
            endpoint_hint: req.endpoint_hint.or(caps.api_address).unwrap_or_default(),
            participants: vec![host.gamertag],
            notes: req.notes.unwrap_or_default(),
        })
    }

    pub fn join_session(
        &self,
        session_id: &str,
        profile_id: &str,
    ) -> Result<XboxLiveSessionRecord, DomainError> {
        let profile = self.xbox_repo.get_profile(profile_id)?;
        if !profile.subscription_state.enables_social_features() {
            return Err(DomainError::Validation(
                "Ative o Gold Virtual neste perfil para entrar em sessões sociais locais."
                    .to_string(),
            ));
        }
        self.xbox_repo.join_session(session_id, &profile.gamertag)
    }

    pub fn update_session_status(
        &self,
        session_id: &str,
        status: XboxSessionStatus,
    ) -> Result<XboxLiveSessionRecord, DomainError> {
        self.xbox_repo.update_session_status(session_id, status)
    }

    /// Creates a safe local backup of both the Hub profile export JSON and (when present on disk)
    /// a read-only copy of the profile's native Xenia directory under `<backup_dir>/xbox360_profiles/`.
    pub fn backup_profile(
        &self,
        profile_id: &str,
    ) -> Result<XboxLiveProfileBackupReport, DomainError> {
        let profile = self.xbox_repo.get_profile(profile_id)?;
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let target_dir = self
            .backup_dir
            .join("xbox360_profiles")
            .join(format!("{}_{ts}", profile.xuid));
        fs::create_dir_all(&target_dir).map_err(|e| DomainError::Io(e.to_string()))?;

        let export_json = self.export_profile_json(profile_id)?;
        let json_path = target_dir.join("profile_export.json");
        fs::write(&json_path, export_json).map_err(|e| DomainError::Io(e.to_string()))?;

        let mut native_files_copied = 0usize;
        if let Some(native_path_str) = profile.native_profile_path.as_deref() {
            let native_path = Path::new(native_path_str);
            if native_path.exists() {
                let native_dest = target_dir.join("native");
                fs::create_dir_all(&native_dest).map_err(|e| DomainError::Io(e.to_string()))?;
                if native_path.is_file() {
                    if let Some(name) = native_path.file_name() {
                        fs::copy(native_path, native_dest.join(name))
                            .map_err(|e| DomainError::Io(e.to_string()))?;
                        native_files_copied += 1;
                    }
                    // Also copy sibling `<XUID>.stfs` directory if present
                    let sibling_stfs = native_path
                        .parent()
                        .map(|p| p.join(format!("{}.stfs", profile.xuid)));
                    if let Some(stfs_dir) = sibling_stfs.filter(|d| d.is_dir()) {
                        native_files_copied += copy_dir_recursive_safe(
                            &stfs_dir,
                            &native_dest.join(format!("{}.stfs", profile.xuid)),
                        )?;
                    }
                } else if native_path.is_dir() {
                    native_files_copied += copy_dir_recursive_safe(native_path, &native_dest)?;
                }
            }
        }

        Ok(XboxLiveProfileBackupReport {
            profile_id: profile.id,
            xuid: profile.xuid,
            gamertag: profile.gamertag,
            backup_dir: target_dir.to_string_lossy().to_string(),
            native_files_copied,
            json_export_path: json_path.to_string_lossy().to_string(),
            created_at: now_utc_rfc3339(),
        })
    }

    pub fn export_profile_json(&self, profile_id: &str) -> Result<String, DomainError> {
        let profile = self.xbox_repo.get_profile(profile_id)?;
        let titles = self.xbox_repo.list_profile_titles(profile_id)?;
        let achievements = self.xbox_repo.list_profile_achievements(profile_id, None)?;
        let friends = self.xbox_repo.list_friends(profile_id)?;

        let bundle = XboxLiveProfileExportBundle {
            schema_version: 1,
            exported_at: now_utc_rfc3339(),
            source_note: "Universal Xbox Live (ecossistema local independente; sem chaves ou arquivos proprietários Microsoft)."
                .to_string(),
            xuid: profile.xuid,
            gamertag: profile.gamertag,
            motto: profile.motto,
            bio: profile.bio,
            gamer_zone: profile.gamer_zone,
            avatar_style_json: profile.avatar_style_json,
            subscription_state: profile.subscription_state,
            settings_json: profile.settings_json,
            titles,
            achievements,
            friends,
        };
        serde_json::to_string_pretty(&bundle)
            .map_err(|e| DomainError::Validation(format!("falha ao serializar perfil: {e}")))
    }

    pub fn import_profile_json(&self, raw_json: &str) -> Result<XboxLiveProfile, DomainError> {
        let bundle: XboxLiveProfileExportBundle = serde_json::from_str(raw_json).map_err(|e| {
            DomainError::Validation(format!(
                "JSON de importação Universal Xbox Live inválido: {e}"
            ))
        })?;
        if bundle.schema_version == 0 {
            return Err(DomainError::Validation(
                "versão de esquema de exportação inválida".to_string(),
            ));
        }

        let existing_xuids = self.xbox_repo.list_existing_xuids()?;
        let validated_xuid = validate_xbox_xuid(&bundle.xuid)
            .unwrap_or_else(|_| generate_unique_local_xuid(&bundle.gamertag, &existing_xuids));
        let final_xuid = if existing_xuids.contains(&validated_xuid) {
            generate_unique_local_xuid(&format!("import:{}", bundle.gamertag), &existing_xuids)
        } else {
            validated_xuid
        };

        let base_gt = validate_xbox_gamertag(&bundle.gamertag)?;
        let all_existing = self.xbox_repo.list_profiles()?;
        let final_gt = if all_existing
            .iter()
            .any(|p| p.gamertag.eq_ignore_ascii_case(&base_gt))
        {
            let mut chosen = None;
            for n in 2..=99 {
                let suffix = n.to_string();
                let prefix: String = base_gt
                    .chars()
                    .take(15usize.saturating_sub(suffix.len()))
                    .collect();
                let cand = format!("{}{}", prefix.trim_end(), suffix);
                if !all_existing
                    .iter()
                    .any(|p| p.gamertag.eq_ignore_ascii_case(&cand))
                {
                    chosen = Some(cand);
                    break;
                }
            }
            chosen.unwrap_or_else(|| format!("Imp{}", &final_xuid[10..]))
        } else {
            base_gt
        };

        let linked_hub_profile_id = self.repos.get_active_profile().ok().map(|p| p.id);
        let created = self.xbox_repo.create_profile(&CreateXboxLiveProfileInput {
            xuid: final_xuid,
            gamertag: final_gt,
            motto: bundle.motto,
            bio: bundle.bio,
            gamer_zone: bundle.gamer_zone,
            gamerpic_path: None,
            avatar_style_json: bundle.avatar_style_json,
            avatar_asset_pack_detected: false,
            subscription_state: bundle.subscription_state,
            native_sync_status: XboxNativeSyncStatus::HubOnly,
            native_profile_path: None,
            linked_hub_profile_id,
            set_active: false,
            set_primary: false,
        })?;

        for t in bundle.titles {
            let _ = self.xbox_repo.upsert_profile_title(&UpsertXboxTitleInput {
                profile_id: created.id.clone(),
                title_id_hex: t.title_id_hex,
                game_id: None,
                title_name: t.title_name,
                icon_path: None,
                achievements_unlocked: t.achievements_unlocked,
                achievements_total: t.achievements_total,
                gamerscore_earned: t.gamerscore_earned,
                gamerscore_possible: t.gamerscore_possible,
                playtime_seconds: t.playtime_seconds,
                last_played_at: t.last_played_at,
                source_origin: t.source_origin,
            });
        }
        for a in bundle.achievements {
            let _ = self
                .xbox_repo
                .upsert_profile_achievement(&UpsertXboxAchievementInput {
                    profile_id: created.id.clone(),
                    title_id_hex: a.title_id_hex,
                    title_name: a.title_name,
                    achievement_id: a.achievement_id,
                    name: a.name,
                    description: a.description,
                    locked_description: a.locked_description,
                    gamerscore: a.gamerscore,
                    is_secret: a.is_secret,
                    is_unlocked: a.is_unlocked,
                    unlocked_at: a.unlocked_at,
                    icon_path: None,
                    origin: a.origin,
                    rarity_label: a.rarity_label,
                });
        }
        for f in bundle.friends {
            let _ = self.xbox_repo.add_friend(&AddXboxFriendInput {
                owner_profile_id: created.id.clone(),
                friend_profile_id: None,
                friend_xuid: f.friend_xuid,
                friend_gamertag: f.friend_gamertag,
                gamerpic_path: None,
                gamerscore: f.gamerscore,
                presence_state: f.presence_state,
                current_activity: f.current_activity,
                recent_games: f.recent_games,
                notes: f.notes,
            });
        }

        let _ = self.xbox_repo.recompute_profile_gamerscore(&created.id);
        let refreshed = self.xbox_repo.get_profile(&created.id)?;
        Ok(self.sanitize_profile(refreshed))
    }

    /// Prepares the active Xbox 360 profile immediately before Xenia Canary / Guide LLE launches:
    /// updates `logged_profile_slot_0_xuid` (or `create_profile_gamertag` for pending profiles) in
    /// `xenia-canary.config.toml` WITH mandatory `.bak` backup, and returns exact safe CLI args.
    pub fn prepare_xenia_launch_profile(
        &self,
        xenia_root_dir: &Path,
    ) -> Result<Option<XeniaLaunchProfileBinding>, DomainError> {
        let Some(active) = self.xbox_repo.get_active_profile()? else {
            return Ok(None);
        };
        let layout = XeniaCanaryAdapter::resolve_storage_layout(xenia_root_dir);
        let mut cli_args = Vec::new();
        let mut config_backup_path = None;

        match active.native_sync_status {
            XboxNativeSyncStatus::PendingXeniaProvision => {
                cli_args.push(format!("--create_profile_gamertag={}", active.gamertag));
                if let Some(cfg) = layout.config_path.as_deref() {
                    if let Ok(rep) = XeniaCanaryAdapter::set_logged_profile_slot_0(
                        cfg,
                        None,
                        Some(&active.gamertag),
                    ) {
                        if !rep.backup_path.is_empty() {
                            config_backup_path = Some(rep.backup_path);
                        }
                    }
                }
            }
            XboxNativeSyncStatus::SyncedXenia => {
                cli_args.push(format!("--logged_profile_slot_0_xuid={}", active.xuid));
                if let Some(cfg) = layout.config_path.as_deref() {
                    if let Ok(rep) =
                        XeniaCanaryAdapter::set_logged_profile_slot_0(cfg, Some(&active.xuid), None)
                    {
                        if !rep.backup_path.is_empty() {
                            config_backup_path = Some(rep.backup_path);
                        }
                    }
                }
            }
            XboxNativeSyncStatus::HubOnly | XboxNativeSyncStatus::MissingOnDisk => {
                // Do not overwrite user's Xenia slot 0 with a non-native Hub-only XUID
            }
        }

        Ok(Some(XeniaLaunchProfileBinding {
            profile_id: active.id,
            gamertag: active.gamertag,
            xuid: active.xuid,
            cli_args,
            config_backup_path,
        }))
    }

    pub fn on_xbox360_session_started(&self, target: &LaunchTarget, game_title: Option<&str>) {
        if let Ok(Some(active)) = self.xbox_repo.get_active_profile() {
            if active.subscription_state == XboxSubscriptionState::Offline {
                return;
            }
            let (state, activity) = match target {
                LaunchTarget::SystemBoot { .. } => (
                    XboxPresenceState::InDashboard,
                    "Na Dashboard Xbox 360".to_string(),
                ),
                LaunchTarget::DirectGameBoot { .. } => (
                    XboxPresenceState::Playing,
                    format!("Jogando {}", game_title.unwrap_or("Título Xbox 360")),
                ),
            };
            let _ = self
                .xbox_repo
                .set_presence_state(&active.id, state, &activity);
        }
    }

    pub fn on_xbox360_session_exited(&self) {
        let _ = self.sync_from_xenia();
        if let Ok(Some(active)) = self.xbox_repo.get_active_profile() {
            let next_presence = if active.subscription_state == XboxSubscriptionState::Offline {
                XboxPresenceState::Offline
            } else {
                XboxPresenceState::Online
            };
            let _ = self
                .xbox_repo
                .set_presence_state(&active.id, next_presence, "");
        }
    }

    pub fn detect_current_netplay_capabilities(&self) -> XeniaNetplayCapabilityReport {
        match self.resolve_xenia_exe_and_root() {
            Some((exe, root)) => {
                XeniaCanaryAdapter::detect_netplay_and_avatar_capabilities(Some(&root), Some(&exe))
            }
            None => XeniaCanaryAdapter::detect_netplay_and_avatar_capabilities(None, None),
        }
    }

    pub fn apply_profile_to_xenia_config(
        &self,
        profile: &XboxLiveProfile,
    ) -> Result<Option<XeniaConfigApplyReport>, DomainError> {
        let Some((_, root)) = self.resolve_xenia_exe_and_root() else {
            return Ok(None);
        };
        let layout = XeniaCanaryAdapter::resolve_storage_layout(&root);
        let Some(cfg) = layout.config_path.as_deref() else {
            return Ok(None);
        };
        match profile.native_sync_status {
            XboxNativeSyncStatus::SyncedXenia => Ok(Some(
                XeniaCanaryAdapter::set_logged_profile_slot_0(cfg, Some(&profile.xuid), None)?,
            )),
            XboxNativeSyncStatus::PendingXeniaProvision => Ok(Some(
                XeniaCanaryAdapter::set_logged_profile_slot_0(cfg, None, Some(&profile.gamertag))?,
            )),
            _ => Ok(None),
        }
    }

    pub fn get_overview(
        &self,
        selected_profile_id: Option<&str>,
        active_session: &ActiveSessionSnapshot,
    ) -> Result<XboxLiveOverviewDto, DomainError> {
        let xenia_root = self.resolve_xenia_exe_and_root().map(|(_, root)| root);
        let netplay_capabilities = self.detect_current_netplay_capabilities();

        let live_xbox_running = matches!(
            active_session.phase,
            ActiveSessionPhase::Running | ActiveSessionPhase::Launching
        ) && active_session.console_slug.as_deref() == Some("xbox360");

        let live_label = if live_xbox_running {
            match active_session.target.as_ref() {
                Some(LaunchTarget::SystemBoot { .. }) => Some("Na Dashboard Xbox 360".to_string()),
                Some(LaunchTarget::DirectGameBoot { .. }) => Some(format!(
                    "Jogando {}",
                    active_session.game_title.as_deref().unwrap_or("Xbox 360")
                )),
                None => None,
            }
        } else {
            None
        };

        let mut profiles: Vec<XboxLiveProfile> = self
            .xbox_repo
            .list_profiles()?
            .into_iter()
            .map(|mut p| {
                if let Some(root) = xenia_root.as_deref() {
                    p.save_count = XeniaCanaryAdapter::count_profile_saves_on_disk(root, &p.xuid);
                }
                p.avatar_asset_pack_detected = netplay_capabilities.avatar_asset_pack_detected;
                if live_xbox_running
                    && p.is_active
                    && p.subscription_state != XboxSubscriptionState::Offline
                {
                    match active_session.target.as_ref() {
                        Some(LaunchTarget::SystemBoot { .. }) => {
                            p.presence_state = XboxPresenceState::InDashboard;
                            p.presence_activity_text = "Na Dashboard Xbox 360".to_string();
                        }
                        Some(LaunchTarget::DirectGameBoot { .. }) => {
                            p.presence_state = XboxPresenceState::Playing;
                            p.presence_activity_text = live_label.clone().unwrap_or_default();
                        }
                        None => {}
                    }
                }
                self.sanitize_profile(p)
            })
            .collect();

        let active_profile = selected_profile_id
            .and_then(|sid| profiles.iter().find(|p| p.id == sid).cloned())
            .or_else(|| profiles.iter().find(|p| p.is_active).cloned())
            .or_else(|| profiles.first().cloned());

        // Keep active_profile sorted to top if needed, but preserve stable order in `profiles`
        let (titles, achievements, friends, groups, messages) =
            if let Some(ref prof) = active_profile {
                let mut titles = self.xbox_repo.list_profile_titles(&prof.id)?;
                for t in &mut titles {
                    t.icon_path = CoverCache::sanitize_cover_for_frontend(
                        t.icon_path.as_deref(),
                        &self.cover_cache_dir,
                    );
                }
                let mut achievements = self.xbox_repo.list_profile_achievements(&prof.id, None)?;
                for a in &mut achievements {
                    a.icon_path = CoverCache::sanitize_cover_for_frontend(
                        a.icon_path.as_deref(),
                        &self.cover_cache_dir,
                    );
                }
                let mut friends = self.xbox_repo.list_friends(&prof.id)?;
                for f in &mut friends {
                    f.gamerpic_path = CoverCache::sanitize_cover_for_frontend(
                        f.gamerpic_path.as_deref(),
                        &self.cover_cache_dir,
                    );
                }
                let groups = self.xbox_repo.list_groups(&prof.id)?;
                let messages = self.xbox_repo.list_messages(&prof.id)?;
                (titles, achievements, friends, groups, messages)
            } else {
                (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new())
            };

        let sessions = self.xbox_repo.list_sessions()?;
        let capability_matrix = build_capability_matrix(&netplay_capabilities);

        // Keep borrow clean
        let _ = &mut profiles;

        Ok(XboxLiveOverviewDto {
            profiles,
            active_profile,
            titles,
            achievements,
            friends,
            groups,
            messages,
            sessions,
            netplay_capabilities,
            capability_matrix,
            live_session_active: live_xbox_running,
            live_session_label: live_label,
        })
    }

    fn sanitize_profile(&self, mut profile: XboxLiveProfile) -> XboxLiveProfile {
        profile.gamerpic_path = CoverCache::sanitize_cover_for_frontend(
            profile.gamerpic_path.as_deref(),
            &self.cover_cache_dir,
        );
        profile
    }

    fn record_hub_activity(&self, event_type: &str, entity_id: &str, summary: &str) {
        if let Ok(hub_profile) = self.repos.get_active_profile() {
            let now = now_utc_rfc3339();
            let _ = self.db.with_connection_mut(|conn| {
                conn.execute(
                    "INSERT INTO activity_history (id, profile_id, event_type, entity_type, entity_id, summary, occurred_at)
                     VALUES (?1, ?2, ?3, 'xbox_live', ?4, ?5, ?6)",
                    params![
                        Uuid::new_v4().to_string(),
                        hub_profile.id,
                        event_type,
                        entity_id,
                        summary,
                        now,
                    ],
                )
                .map_err(|e| DomainError::Database(e.to_string()))?;
                Ok(())
            });
        }
    }
}

fn classify_gamerscore_tier(gs: i64) -> &'static str {
    match gs {
        0..=15 => "Padrão (≤15G)",
        16..=30 => "Incomum (≤30G)",
        31..=50 => "Rara (≤50G)",
        _ => "Especial (>50G)",
    }
}

fn copy_dir_recursive_safe(src: &Path, dst: &Path) -> Result<usize, DomainError> {
    fs::create_dir_all(dst).map_err(|e| DomainError::Io(e.to_string()))?;
    let mut copied = 0usize;
    let entries = fs::read_dir(src).map_err(|e| DomainError::Io(e.to_string()))?;
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        let path = entry.path();
        let target = SecurityManager::ensure_within_base(dst, Path::new(&entry.file_name()))?;
        if ft.is_dir() {
            copied += copy_dir_recursive_safe(&path, &target)?;
        } else if ft.is_file() {
            fs::copy(&path, &target).map_err(|e| DomainError::Io(e.to_string()))?;
            copied += 1;
        }
    }
    Ok(copied)
}

fn build_capability_matrix(netplay: &XeniaNetplayCapabilityReport) -> Vec<XboxLiveCapabilityItem> {
    vec![
        XboxLiveCapabilityItem {
            key: "profiles_xuid".to_string(),
            label: "Perfis Múltiplos, XUID Compatível e Seleção Automática".to_string(),
            classification: "implemented_tested".to_string(),
            status: "Operacional".to_string(),
            detail: "Persistência SQLite v5 isolada por perfil, XUID E030/E000 sem colisão, backup .bak antes de atualizar logged_profile_slot_0_xuid e provisionamento via --create_profile_gamertag.".to_string(),
        },
        XboxLiveCapabilityItem {
            key: "gpd_achievements".to_string(),
            label: "Leitura Nativa de Conquistas & Gamerscore (XDBF / .gpd)".to_string(),
            classification: "implemented_tested".to_string(),
            status: "Operacional (Somente leitura)".to_string(),
            detail: "Parser XDBF lê FFFE07D1.gpd e <TitleID>.gpd (conquistas, pontos G, timestamps FILETIME e ícones PNG) com separação estrita de registros manuais do Hub.".to_string(),
        },
        XboxLiveCapabilityItem {
            key: "xbox_guide_lle".to_string(),
            label: "Dashboard Original & Xbox Guide (xam.xex / hud.xex)".to_string(),
            classification: if netplay.supports_native_guide_lle {
                "implemented_tested".to_string()
            } else {
                "xenia_dependent".to_string()
            },
            status: if netplay.supports_native_guide_lle {
                "Xenia Guide LLE Detectado".to_string()
            } else {
                "Requer build Xenia Guide LLE".to_string()
            },
            detail: "Perfil ativo do Slot 0, Gamertag, Gamerpic STFS, Gamerscore e conquistas .gpd aparecem diretamente dentro do Xbox Guide original sem substituir a interface do console.".to_string(),
        },
        XboxLiveCapabilityItem {
            key: "avatars_3d".to_string(),
            label: "Sistema de Avatares 3D & Identidade Visual".to_string(),
            classification: if netplay.avatar_asset_pack_detected {
                "implemented_partial".to_string()
            } else {
                "xenia_dependent".to_string()
            },
            status: if netplay.avatar_asset_pack_detected {
                "Pacote AvatarAssetPack Detectado".to_string()
            } else {
                "Cartão/Gamerpic no Hub (pacote 3D ausente)".to_string()
            },
            detail: "Edição 3D nativa ocorre dentro da Dashboard original usando o pacote legal do usuário (FFFE07DF00000002); o Hub complementa com Gamerpics, Gamer Zone e estilo de cartão sem distribuir ativos Microsoft.".to_string(),
        },
        XboxLiveCapabilityItem {
            key: "virtual_gold_social".to_string(),
            label: "Gold Virtual, Amigos, Grupos, Mensagens e Presença Real".to_string(),
            classification: "simulated_local".to_string(),
            status: "Ecossistema Local Independente".to_string(),
            detail: "Assinatura Gold Virtual local habilita grupos, mensagens e sessões no Hub; presença reflete em tempo real o estado das sessões do Xenia. Não representa nem falsifica Xbox Live Gold oficial da Microsoft.".to_string(),
        },
        XboxLiveCapabilityItem {
            key: "multiplayer_netplay".to_string(),
            label: "Multiplayer System Link LAN / Xenia Canary Netplay".to_string(),
            classification: if netplay.supports_netplay_api {
                "implemented_partial".to_string()
            } else {
                "xenia_dependent".to_string()
            },
            status: if netplay.supports_netplay_api {
                "Fork Netplay Detectado (api_address)".to_string()
            } else {
                "Requer fork Xenia Canary Netplay".to_string()
            },
            detail: "Xenia Guide LLE não implementa api_address/XOnline em rede; sessões de grupo local funcionam no Hub, enquanto System Link/Netplay em rede requer um build Xenia Canary Netplay.".to_string(),
        },
        XboxLiveCapabilityItem {
            key: "official_ms_xbox_live".to_string(),
            label: "Servidores Oficiais Microsoft Xbox Live / Chaves Account".to_string(),
            classification: "not_implemented".to_string(),
            status: "Não suportado (Restrição Legal)".to_string(),
            detail: "Nenhum acesso, autenticação ou falsificação de servidores oficiais da Microsoft nem chaves proprietárias de descriptografia retail.".to_string(),
        },
    ]
}

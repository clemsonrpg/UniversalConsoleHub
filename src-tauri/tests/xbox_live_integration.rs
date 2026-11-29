use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use tempfile::TempDir;
use universal_console_hub_lib::adapters::registry::AdapterRegistry;
use universal_console_hub_lib::adapters::trophies::xenia_gpd_reader::{
    build_synthetic_xdbf_gpd, ParsedGpdAchievement, ParsedGpdTitle,
};
use universal_console_hub_lib::adapters::xenia_canary::XeniaCanaryAdapter;
use universal_console_hub_lib::application::services::AppServices;
use universal_console_hub_lib::application::xbox_live_service::{
    AddXboxFriendRequest, CreateXboxProfileRequest, CreateXboxSessionRequest,
    RecordManualXboxAchievementRequest, SendXboxMessageRequest, UpdateXboxProfileRequest,
};
use universal_console_hub_lib::domain::session::ActiveSessionSnapshot;
use universal_console_hub_lib::domain::xbox_live::{
    XboxAchievementOrigin, XboxGamerZone, XboxMessageType, XboxNativeSyncStatus, XboxPresenceState,
    XboxSessionMode, XboxSessionStatus, XboxSubscriptionState,
};
use universal_console_hub_lib::infrastructure::db::manager::DatabaseManager;

const SQL_0001: &str = include_str!("../src/infrastructure/db/sql/0001_initial_schema.sql");
const SQL_0002: &str = include_str!("../src/infrastructure/db/sql/0002_console_environments.sql");
const SQL_0003: &str =
    include_str!("../src/infrastructure/db/sql/0003_console_profiles_and_runtime.sql");
const SQL_0004: &str = include_str!("../src/infrastructure/db/sql/0004_trophy_sets_and_hidden.sql");

const TINY_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
];

fn build_v4_database(path: &Path) {
    let conn = rusqlite::Connection::open(path).expect("open raw v4 db");
    conn.pragma_update(None, "journal_mode", "WAL").unwrap();
    conn.pragma_update(None, "foreign_keys", "ON").unwrap();
    conn.execute_batch(SQL_0001).unwrap();
    conn.execute_batch(SQL_0002).unwrap();
    conn.execute_batch(SQL_0003).unwrap();
    conn.execute_batch(SQL_0004).unwrap();
    conn.pragma_update(None, "user_version", 4).unwrap();
}

#[test]
fn upgrades_v4_to_v5_with_33_strict_tables_and_enforces_immutable_xbox_achievement_origin() {
    let tmp = TempDir::new().expect("tempdir");
    let db_path = tmp.path().join("upgrade_v4_to_v5.db");
    build_v4_database(&db_path);

    let db = DatabaseManager::open(&db_path).expect("upgrade v4 -> v5");
    assert!(db.verify_integrity().expect("integrity check"));

    db.with_connection(|conn| {
        let ver: i64 = conn
            .query_row("PRAGMA user_version;", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ver, 10, "schema must upgrade to v10");

        let mut stmt = conn
            .prepare(
                "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
            )
            .unwrap();
        let tables: BTreeSet<String> = stmt
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(tables.len(), 61, "expected 61 STRICT tables at v10");
        for expected in [
            "xbox_live_profiles",
            "xbox_live_profile_titles",
            "xbox_live_profile_achievements",
            "xbox_live_friends",
            "xbox_live_groups",
            "xbox_live_group_members",
            "xbox_live_messages",
            "xbox_live_sessions",
        ] {
            assert!(tables.contains(expected), "missing v5 table {expected}");
        }
        Ok(())
    })
    .unwrap();

    // Verify immutable origin trigger on xbox_live_profile_achievements
    let services = AppServices::with_dirs(
        db.clone(),
        AdapterRegistry::with_default_adapters(),
        tmp.path().join("backups"),
        tmp.path().join("covers"),
    );
    let prof = services
        .xbox_live_service()
        .create_profile(CreateXboxProfileRequest {
            gamertag: "OriginGuard".to_string(),
            custom_xuid: None,
            motto: None,
            bio: None,
            gamer_zone: None,
            subscription_state: None,
            provision_in_xenia: Some(false),
            set_active: Some(true),
            set_primary: Some(true),
        })
        .expect("create profile");

    let manual = services
        .xbox_live_service()
        .record_manual_achievement(RecordManualXboxAchievementRequest {
            profile_id: prof.id.clone(),
            title_id_hex: "584111F7".to_string(),
            title_name: "Synthetic 360".to_string(),
            name: "Hub Tracked Goal".to_string(),
            description: "Recorded manually in Hub".to_string(),
            gamerscore: 30,
            is_secret: Some(false),
        })
        .expect("record manual achievement");
    assert_eq!(manual.origin, XboxAchievementOrigin::Local);

    db.with_connection(|conn| {
        let mut_res = conn.execute(
            "UPDATE xbox_live_profile_achievements SET origin = 'emulator' WHERE id = ?1",
            rusqlite::params![manual.id],
        );
        assert!(
            mut_res.is_err(),
            "trg_xbox_live_achievements_immutable_origin must block turning manual Hub achievements into native emulator unlocks"
        );
        Ok(())
    })
    .unwrap();
}

#[test]
fn universal_xbox_live_full_16_point_acceptance_and_xenia_gpd_integration() {
    let tmp = TempDir::new().expect("tempdir");
    let db_path = tmp.path().join("xbox_live_e2e.db");
    let backup_dir = tmp.path().join("backups");
    let cover_dir = tmp.path().join("covers");

    // Prepare a synthetic portable Xenia Guide LLE layout on disk (ZERO proprietary assets)
    let xenia_root = tmp.path().join("XENIA_GUIDE_HUD");
    let xuid_native = "E030000077AD8650";
    let stfs_dir = xenia_root
        .join("hdd")
        .join("Partition1")
        .join("Content")
        .join(xuid_native)
        .join("FFFE07D1")
        .join("00010000")
        .join(format!("{xuid_native}.stfs"));
    let avatar_pkg_dir = xenia_root
        .join("systems")
        .join("17559")
        .join("_packages")
        .join("FFFE07DF00000002");
    let save_dir = xenia_root
        .join("hdd")
        .join("Partition1")
        .join("Content")
        .join(xuid_native)
        .join("584111F7")
        .join("00000001");

    for d in [&stfs_dir, &avatar_pkg_dir, &save_dir] {
        fs::create_dir_all(d).unwrap();
    }
    let exe_path = xenia_root.join("xenia_canary.exe");
    fs::write(&exe_path, b"synthetic-xenia-guide-lle").unwrap();
    fs::write(xenia_root.join("portable.txt"), b"").unwrap();
    fs::write(avatar_pkg_dir.join("AvatarAssetPack.toc"), b"synthetic-toc").unwrap();
    fs::write(save_dir.join("world_slot_01.sav"), b"synthetic-save").unwrap();

    let original_toml = "\
# Original Xenia Guide LLE config\n\
[Guide]\n\
guide_system_updates_folder = true\n\
[Kernel]\n\
kernel_boot_via_xam = true\n\
[Profiles]\n\
create_profile_gamertag = \"\"\n\
logged_profile_slot_0_xuid = \"\"\n";
    let cfg_path = xenia_root.join("xenia-canary.config.toml");
    fs::write(&cfg_path, original_toml).unwrap();
    fs::write(
        xenia_root.join("xenia.log"),
        "i> 00000001 Build: canary_experimental@9090088\n\
         i> 00000002 Loaded NativeHero (GUID: E030000077AD8650) to slot 0\n",
    )
    .unwrap();

    // Write real binary synthetic XDBF/GPD files (FFFE07D1.gpd + 584111F7.gpd + corrupt.gpd)
    let dash_gpd = build_synthetic_xdbf_gpd(
        Some("Xbox 360 Dashboard"),
        &[],
        &[ParsedGpdTitle {
            title_id_hex: "584111F7".to_string(),
            title_name: "BlockCraft 360".to_string(),
            achievements_earned: 1,
            achievements_possible: 2,
            gamerscore_earned: 20,
            gamerscore_possible: 60,
            last_played_at_utc: None,
        }],
        &[(0x8000, TINY_PNG)],
    );
    fs::write(stfs_dir.join("FFFE07D1.gpd"), &dash_gpd).unwrap();

    let title_gpd_run1 = build_synthetic_xdbf_gpd(
        Some("BlockCraft 360"),
        &[
            ParsedGpdAchievement {
                achievement_id: 1,
                image_id: 101,
                gamerscore: 20,
                flags: 0x0001_0008, // Unlocked offline + show unachieved
                is_unlocked: true,
                is_secret: false,
                unlocked_at_utc: None,
                name: "Taking Inventory".to_string(),
                unlocked_description: "Opened your inventory.".to_string(),
                locked_description: "Open your inventory.".to_string(),
            },
            ParsedGpdAchievement {
                achievement_id: 2,
                image_id: 102,
                gamerscore: 40,
                flags: 0x0000_0008, // Locked
                is_unlocked: false,
                is_secret: false,
                unlocked_at_utc: None,
                name: "Getting Wood".to_string(),
                unlocked_description: "Punched a tree.".to_string(),
                locked_description: "Punch a tree until wood drops.".to_string(),
            },
        ],
        &[],
        &[(0x8000, TINY_PNG), (101, TINY_PNG)],
    );
    fs::write(stfs_dir.join("584111F7.gpd"), &title_gpd_run1).unwrap();
    // Corrupt GPD must be ignored safely with diagnostic, never crashing sync
    fs::write(stfs_dir.join("DEADBEEF.gpd"), b"CORRUPTED_BINARY_GPD").unwrap();

    let db = DatabaseManager::open(&db_path).expect("open v5 db");
    let services = AppServices::with_dirs(
        db.clone(),
        AdapterRegistry::with_default_adapters(),
        backup_dir.clone(),
        cover_dir.clone(),
    );
    services
        .configure_emulator_path("xenia-canary", &exe_path.to_string_lossy())
        .expect("configure xenia");

    // Sync real Xenia profile + GPDs into both Universal Xbox Live & Trophy Center
    let sync1 = services
        .xbox_live_service()
        .sync_from_xenia()
        .expect("sync from xenia");
    assert_eq!(sync1.profiles_discovered, 1);
    assert_eq!(sync1.profiles_synced, 1);
    assert_eq!(sync1.native_achievements_synced, 2);
    assert_eq!(sync1.native_unlocks_detected, 1);
    assert!(sync1.avatar_asset_pack_detected);
    assert!(
        sync1.diagnostics.iter().any(|d| d.contains("DEADBEEF.gpd")),
        "corrupt GPD must be reported honestly in diagnostics"
    );

    let trophy_sync = services
        .trophy_sync_service()
        .sync_console_trophies("xbox360")
        .expect("sync xbox360 into universal trophy center");
    assert_eq!(trophy_sync.sets_synced, 1);
    assert_eq!(trophy_sync.trophies_synced, 2);
    assert_eq!(trophy_sync.unlocks_recorded, 1);

    // Criterion 1: Create a second independent profile & reject duplicate Gamertag/XUID
    let prof2 = services
        .xbox_live_service()
        .create_profile(CreateXboxProfileRequest {
            gamertag: "SpartanTwo".to_string(),
            custom_xuid: None,
            motto: Some("Ready for LAN".to_string()),
            bio: Some("Secondary local Xbox 360 profile".to_string()),
            gamer_zone: Some(XboxGamerZone::Pro),
            subscription_state: Some(XboxSubscriptionState::LocalAccount),
            provision_in_xenia: Some(true),
            set_active: Some(false),
            set_primary: Some(false),
        })
        .expect("create second profile");
    assert_eq!(
        prof2.native_sync_status,
        XboxNativeSyncStatus::PendingXeniaProvision
    );
    assert_ne!(prof2.xuid, xuid_native);

    // Collision guard
    assert!(services
        .xbox_live_service()
        .create_profile(CreateXboxProfileRequest {
            gamertag: "SpartanTwo".to_string(),
            custom_xuid: None,
            motto: None,
            bio: None,
            gamer_zone: None,
            subscription_state: None,
            provision_in_xenia: Some(false),
            set_active: None,
            set_primary: None,
        })
        .is_err());

    let overview1 = services
        .xbox_live_service()
        .get_overview(None, &ActiveSessionSnapshot::idle())
        .expect("overview 1");
    assert_eq!(overview1.profiles.len(), 2);
    let native_prof = overview1.active_profile.expect("active native profile");
    assert_eq!(native_prof.gamertag, "NativeHero");
    assert_eq!(native_prof.xuid, xuid_native);
    assert_eq!(native_prof.gamerscore, 20);
    assert_eq!(native_prof.native_gamerscore, 20);
    assert_eq!(native_prof.hub_manual_gamerscore, 0);
    assert_eq!(native_prof.save_count, 1);
    assert!(native_prof.gamerpic_path.is_some());

    // Criterion 3–5: Activate native profile -> updates logged_profile_slot_0_xuid with mandatory .bak backup
    services
        .xbox_live_service()
        .set_active_profile(&native_prof.id)
        .expect("set active profile");
    let binding = services
        .xbox_live_service()
        .prepare_xenia_launch_profile(&xenia_root)
        .expect("prepare launch binding")
        .expect("binding present");
    assert_eq!(binding.xuid, xuid_native);
    assert_eq!(
        binding.cli_args,
        vec![format!("--logged_profile_slot_0_xuid={xuid_native}")]
    );
    let updated_toml = fs::read_to_string(&cfg_path).unwrap();
    assert_eq!(
        XeniaCanaryAdapter::parse_toml_string_key(&updated_toml, "logged_profile_slot_0_xuid")
            .as_deref(),
        Some(xuid_native)
    );
    let bak_files: Vec<_> = fs::read_dir(&xenia_root)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().contains(".bak."))
        .collect();
    assert!(
        !bak_files.is_empty(),
        "mandatory .bak backup must exist before mutating xenia-canary.config.toml"
    );
    assert_eq!(
        fs::read_to_string(bak_files[0].path()).unwrap(),
        original_toml,
        "backup must match original .toml byte-for-byte"
    );

    // Criterion 8–11: Unlock second achievement in GPD -> re-sync -> Gamerscore updates 20G -> 60G idempotently
    let title_gpd_run2 = build_synthetic_xdbf_gpd(
        Some("BlockCraft 360"),
        &[
            ParsedGpdAchievement {
                achievement_id: 1,
                image_id: 101,
                gamerscore: 20,
                flags: 0x0001_0008,
                is_unlocked: true,
                is_secret: false,
                unlocked_at_utc: None,
                name: "Taking Inventory".to_string(),
                unlocked_description: "Opened your inventory.".to_string(),
                locked_description: "Open your inventory.".to_string(),
            },
            ParsedGpdAchievement {
                achievement_id: 2,
                image_id: 102,
                gamerscore: 40,
                flags: 0x0001_0008, // Now unlocked!
                is_unlocked: true,
                is_secret: false,
                unlocked_at_utc: None,
                name: "Getting Wood".to_string(),
                unlocked_description: "Punched a tree.".to_string(),
                locked_description: "Punch a tree until wood drops.".to_string(),
            },
        ],
        &[],
        &[(0x8000, TINY_PNG), (101, TINY_PNG)],
    );
    fs::write(stfs_dir.join("584111F7.gpd"), &title_gpd_run2).unwrap();

    let sync2 = services
        .xbox_live_service()
        .sync_from_xenia()
        .expect("re-sync after unlock");
    assert_eq!(sync2.native_unlocks_detected, 1);
    let sync3 = services
        .xbox_live_service()
        .sync_from_xenia()
        .expect("idempotent re-sync");
    assert_eq!(sync3.native_unlocks_detected, 0);

    // Also record one explicit Hub manual achievement (origin = local, 15G)
    services
        .xbox_live_service()
        .record_manual_achievement(RecordManualXboxAchievementRequest {
            profile_id: native_prof.id.clone(),
            title_id_hex: "584111F7".to_string(),
            title_name: "BlockCraft 360".to_string(),
            name: "Hub Challenge".to_string(),
            description: "Manual Hub record".to_string(),
            gamerscore: 15,
            is_secret: Some(false),
        })
        .expect("manual hub achievement");

    let refreshed_native = services
        .xbox_live_service()
        .repository()
        .get_profile(&native_prof.id)
        .unwrap();
    assert_eq!(refreshed_native.native_gamerscore, 60);
    assert_eq!(refreshed_native.hub_manual_gamerscore, 15);
    assert_eq!(refreshed_native.gamerscore, 75);

    // Criterion 14 & 15: Virtual Gold gating, Friends (linked local profile), Groups, Messages, Sessions
    // Without Virtual Gold Active -> sending message & creating session must be rejected cleanly
    assert!(services
        .xbox_live_service()
        .send_message(SendXboxMessageRequest {
            sender_profile_id: native_prof.id.clone(),
            recipient_profile_id: prof2.id.clone(),
            subject: "Hi".to_string(),
            body: "Join game?".to_string(),
            message_type: Some(XboxMessageType::Text),
        })
        .is_err());
    assert!(services
        .xbox_live_service()
        .create_session(CreateXboxSessionRequest {
            host_profile_id: native_prof.id.clone(),
            title_id_hex: Some("584111F7".to_string()),
            game_title: "BlockCraft 360".to_string(),
            session_mode: XboxSessionMode::LocalParty,
            max_players: Some(4),
            endpoint_hint: None,
            notes: None,
        })
        .is_err());

    // Activate Virtual Gold on both profiles
    services
        .xbox_live_service()
        .set_subscription_state(&native_prof.id, XboxSubscriptionState::VirtualGoldActive)
        .expect("enable virtual gold p1");
    services
        .xbox_live_service()
        .set_subscription_state(&prof2.id, XboxSubscriptionState::VirtualGoldActive)
        .expect("enable virtual gold p2");

    // Add SpartanTwo as friend of NativeHero -> links automatically to real local profile
    let friend = services
        .xbox_live_service()
        .add_friend(AddXboxFriendRequest {
            owner_profile_id: native_prof.id.clone(),
            friend_gamertag: "SpartanTwo".to_string(),
            friend_xuid: None,
            gamerscore: None,
            presence_state: None,
            current_activity: None,
            notes: Some("Co-op partner".to_string()),
        })
        .expect("add friend");
    assert_eq!(friend.friend_profile_id.as_deref(), Some(prof2.id.as_str()));

    let grp = services
        .xbox_live_service()
        .create_group(&native_prof.id, "Noite 360", "Grupo local de co-op")
        .expect("create group");
    services
        .xbox_live_service()
        .set_group_membership(&native_prof.id, &grp.id, &friend.id, true)
        .expect("add member to group");

    let msg = services
        .xbox_live_service()
        .send_message(SendXboxMessageRequest {
            sender_profile_id: native_prof.id.clone(),
            recipient_profile_id: prof2.id.clone(),
            subject: "Convite".to_string(),
            body: "Bora jogar BlockCraft 360!".to_string(),
            message_type: Some(XboxMessageType::GameInvite),
        })
        .expect("send message with Virtual Gold active");
    assert!(!msg.is_read);

    // Netplay session blocked honestly on Xenia Guide LLE (no api_address); local_party succeeds
    assert!(services
        .xbox_live_service()
        .create_session(CreateXboxSessionRequest {
            host_profile_id: native_prof.id.clone(),
            title_id_hex: Some("584111F7".to_string()),
            game_title: "BlockCraft 360".to_string(),
            session_mode: XboxSessionMode::NetplayApi,
            max_players: Some(4),
            endpoint_hint: None,
            notes: None,
        })
        .is_err());

    let party = services
        .xbox_live_service()
        .create_session(CreateXboxSessionRequest {
            host_profile_id: native_prof.id.clone(),
            title_id_hex: Some("584111F7".to_string()),
            game_title: "BlockCraft 360".to_string(),
            session_mode: XboxSessionMode::LocalParty,
            max_players: Some(4),
            endpoint_hint: None,
            notes: Some("Sala local".to_string()),
        })
        .expect("create local party session");
    let joined = services
        .xbox_live_service()
        .join_session(&party.id, &prof2.id)
        .expect("p2 joins party");
    assert_eq!(joined.participants.len(), 2);
    services
        .xbox_live_service()
        .update_session_status(&party.id, XboxSessionStatus::Closed)
        .expect("close session");

    // Criterion 12–13: Switch to prof2 & verify strict profile isolation
    services
        .xbox_live_service()
        .set_active_profile(&prof2.id)
        .expect("switch to prof2");
    let prof2_overview = services
        .xbox_live_service()
        .get_overview(Some(&prof2.id), &ActiveSessionSnapshot::idle())
        .expect("prof2 overview");
    assert_eq!(
        prof2_overview.active_profile.as_ref().unwrap().gamerscore,
        0
    );
    assert!(
        prof2_overview.achievements.is_empty(),
        "prof2 must NEVER see prof1's achievements"
    );
    assert!(
        prof2_overview.friends.is_empty(),
        "prof2 must NEVER see prof1's friends list"
    );
    assert_eq!(
        prof2_overview.messages.len(),
        1,
        "prof2 must see the inbox message sent by prof1"
    );

    // Criterion 16: Backup, JSON Export/Import & Corruption Rejection
    let backup = services
        .xbox_live_service()
        .backup_profile(&native_prof.id)
        .expect("backup native profile");
    assert!(backup.native_files_copied >= 2);
    assert!(Path::new(&backup.json_export_path).is_file());

    let exported_json = services
        .xbox_live_service()
        .export_profile_json(&native_prof.id)
        .expect("export profile json");
    assert!(services
        .xbox_live_service()
        .import_profile_json("{not valid json")
        .is_err());

    let imported = services
        .xbox_live_service()
        .import_profile_json(&exported_json)
        .expect("import profile json with collision-free re-keying");
    assert_ne!(imported.xuid, native_prof.xuid);
    assert_ne!(imported.gamertag, native_prof.gamertag);
    assert_eq!(imported.gamerscore, 75);

    // Update identity & presence
    services
        .xbox_live_service()
        .update_profile(UpdateXboxProfileRequest {
            profile_id: prof2.id.clone(),
            gamertag: "SpartanTwo".to_string(),
            motto: "Finish the Fight".to_string(),
            bio: "Updated bio".to_string(),
            gamer_zone: XboxGamerZone::Underground,
            avatar_style_json: None,
            settings_json: None,
        })
        .expect("update profile identity");
    services
        .xbox_live_service()
        .set_presence_state(&prof2.id, XboxPresenceState::Away, "Ausente no Hub")
        .expect("set presence away");

    // Criterion 2: Drop & reopen SQLite from disk to confirm complete durability
    drop(services);
    drop(db);

    let reopened_db = DatabaseManager::open(&db_path).expect("reopen persisted v5 db");
    let reopened_services = AppServices::with_dirs(
        reopened_db,
        AdapterRegistry::with_default_adapters(),
        backup_dir,
        cover_dir,
    );
    let persisted = reopened_services
        .xbox_live_service()
        .get_overview(Some(&native_prof.id), &ActiveSessionSnapshot::idle())
        .expect("overview after reopen");
    assert_eq!(persisted.profiles.len(), 3);
    assert_eq!(persisted.active_profile.unwrap().gamerscore, 75);
    assert_eq!(persisted.achievements.len(), 3);
    assert_eq!(persisted.friends.len(), 1);
    assert_eq!(persisted.groups.len(), 1);
    assert_eq!(persisted.sessions.len(), 1);
}

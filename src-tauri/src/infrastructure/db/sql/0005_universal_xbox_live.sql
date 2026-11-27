-- Universal Console Hub 3.0 — Universal Xbox Live Ecosystem Schema (Migration 0005)
-- Strictly additive & non-destructive over Migration 0004 (25 -> 33 STRICT tables).

-- Additive Gamerscore / points column on `trophies` (#11), preserving all existing rows & origin triggers.
ALTER TABLE trophies
    ADD COLUMN points INTEGER NOT NULL DEFAULT 0 CHECK (points >= 0);

UPDATE achievement_providers
SET notes = 'Leitura somente leitura de troféus locais RPCS3 (TROPCONF.SFM/TROPUSR.DAT) e conquistas nativas Xbox 360 Xenia Canary (XDBF/GPD). Sem sincronização oficial PSN/Xbox Live.'
WHERE slug = 'emulator';

-- Table #26: Universal Xbox Live Local Profiles (Xbox 360 identities with collision-free XUIDs)
CREATE TABLE xbox_live_profiles (
    id TEXT PRIMARY KEY NOT NULL,
    xuid TEXT NOT NULL UNIQUE CHECK (length(xuid) = 16 AND xuid != '0000000000000000'),
    gamertag TEXT NOT NULL UNIQUE,
    motto TEXT NOT NULL DEFAULT '',
    bio TEXT NOT NULL DEFAULT '',
    gamer_zone TEXT NOT NULL DEFAULT 'recreation' CHECK (
        gamer_zone IN ('recreation', 'pro', 'family', 'underground')
    ),
    gamerpic_path TEXT,
    avatar_style_json TEXT NOT NULL DEFAULT '{}',
    avatar_asset_pack_detected INTEGER NOT NULL DEFAULT 0 CHECK (avatar_asset_pack_detected IN (0, 1)),
    gamerscore INTEGER NOT NULL DEFAULT 0 CHECK (gamerscore >= 0),
    reputation_stars INTEGER NOT NULL DEFAULT 5 CHECK (reputation_stars BETWEEN 1 AND 5),
    subscription_state TEXT NOT NULL DEFAULT 'local_account' CHECK (
        subscription_state IN (
            'offline',
            'local_account',
            'virtual_gold_active',
            'virtual_gold_inactive',
            'services_unavailable'
        )
    ),
    presence_state TEXT NOT NULL DEFAULT 'online' CHECK (
        presence_state IN ('online', 'offline', 'playing', 'in_dashboard', 'away')
    ),
    presence_activity_text TEXT NOT NULL DEFAULT '',
    is_primary INTEGER NOT NULL DEFAULT 0 CHECK (is_primary IN (0, 1)),
    is_active INTEGER NOT NULL DEFAULT 0 CHECK (is_active IN (0, 1)),
    native_sync_status TEXT NOT NULL DEFAULT 'hub_only' CHECK (
        native_sync_status IN (
            'synced_xenia',
            'pending_xenia_provision',
            'hub_only',
            'missing_on_disk'
        )
    ),
    native_profile_path TEXT,
    linked_hub_profile_id TEXT REFERENCES profiles(id) ON DELETE SET NULL,
    settings_json TEXT NOT NULL DEFAULT '{}',
    created_at TEXT NOT NULL CHECK (created_at LIKE '____-__-__T__:__:__%Z'),
    updated_at TEXT NOT NULL CHECK (updated_at LIKE '____-__-__T__:__:__%Z')
) STRICT;

-- Table #27: Per-Profile Xbox 360 Played Titles & Statistics
CREATE TABLE xbox_live_profile_titles (
    id TEXT PRIMARY KEY NOT NULL,
    profile_id TEXT NOT NULL REFERENCES xbox_live_profiles(id) ON DELETE CASCADE,
    title_id_hex TEXT NOT NULL CHECK (length(title_id_hex) = 8),
    game_id TEXT REFERENCES games(id) ON DELETE SET NULL,
    title_name TEXT NOT NULL,
    icon_path TEXT,
    achievements_unlocked INTEGER NOT NULL DEFAULT 0 CHECK (achievements_unlocked >= 0),
    achievements_total INTEGER NOT NULL DEFAULT 0 CHECK (achievements_total >= 0),
    gamerscore_earned INTEGER NOT NULL DEFAULT 0 CHECK (gamerscore_earned >= 0),
    gamerscore_possible INTEGER NOT NULL DEFAULT 0 CHECK (gamerscore_possible >= 0),
    playtime_seconds INTEGER NOT NULL DEFAULT 0 CHECK (playtime_seconds >= 0),
    last_played_at TEXT CHECK (last_played_at IS NULL OR last_played_at LIKE '____-__-__T__:__:__%Z'),
    source_origin TEXT NOT NULL DEFAULT 'emulator' CHECK (source_origin IN ('emulator', 'local')),
    updated_at TEXT NOT NULL CHECK (updated_at LIKE '____-__-__T__:__:__%Z'),
    UNIQUE(profile_id, title_id_hex)
) STRICT;

-- Table #28: Per-Profile Xbox 360 Achievements (strictly separated by origin: 'emulator' GPD vs 'local' Hub manual)
CREATE TABLE xbox_live_profile_achievements (
    id TEXT PRIMARY KEY NOT NULL,
    profile_id TEXT NOT NULL REFERENCES xbox_live_profiles(id) ON DELETE CASCADE,
    title_id_hex TEXT NOT NULL CHECK (length(title_id_hex) = 8),
    title_name TEXT NOT NULL DEFAULT '',
    achievement_id INTEGER NOT NULL CHECK (achievement_id >= 0),
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    locked_description TEXT NOT NULL DEFAULT '',
    gamerscore INTEGER NOT NULL DEFAULT 0 CHECK (gamerscore >= 0),
    is_secret INTEGER NOT NULL DEFAULT 0 CHECK (is_secret IN (0, 1)),
    is_unlocked INTEGER NOT NULL DEFAULT 0 CHECK (is_unlocked IN (0, 1)),
    unlocked_at TEXT CHECK (unlocked_at IS NULL OR unlocked_at LIKE '____-__-__T__:__:__%Z'),
    icon_path TEXT,
    origin TEXT NOT NULL CHECK (origin IN ('emulator', 'local')),
    rarity_label TEXT,
    updated_at TEXT NOT NULL CHECK (updated_at LIKE '____-__-__T__:__:__%Z'),
    UNIQUE(profile_id, title_id_hex, achievement_id, origin)
) STRICT;

-- Table #29: Per-Profile Local Friends List
CREATE TABLE xbox_live_friends (
    id TEXT PRIMARY KEY NOT NULL,
    owner_profile_id TEXT NOT NULL REFERENCES xbox_live_profiles(id) ON DELETE CASCADE,
    friend_profile_id TEXT REFERENCES xbox_live_profiles(id) ON DELETE SET NULL,
    friend_xuid TEXT NOT NULL CHECK (length(friend_xuid) = 16 AND friend_xuid != '0000000000000000'),
    friend_gamertag TEXT NOT NULL,
    gamerpic_path TEXT,
    gamerscore INTEGER NOT NULL DEFAULT 0 CHECK (gamerscore >= 0),
    presence_state TEXT NOT NULL DEFAULT 'offline' CHECK (
        presence_state IN ('online', 'offline', 'playing', 'in_dashboard', 'away')
    ),
    current_activity TEXT NOT NULL DEFAULT '',
    recent_games_json TEXT NOT NULL DEFAULT '[]',
    is_favorite INTEGER NOT NULL DEFAULT 0 CHECK (is_favorite IN (0, 1)),
    notes TEXT NOT NULL DEFAULT '',
    added_at TEXT NOT NULL CHECK (added_at LIKE '____-__-__T__:__:__%Z'),
    UNIQUE(owner_profile_id, friend_xuid)
) STRICT;

-- Table #30: Local Player Groups / Parties
CREATE TABLE xbox_live_groups (
    id TEXT PRIMARY KEY NOT NULL,
    owner_profile_id TEXT NOT NULL REFERENCES xbox_live_profiles(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL CHECK (created_at LIKE '____-__-__T__:__:__%Z'),
    updated_at TEXT NOT NULL CHECK (updated_at LIKE '____-__-__T__:__:__%Z'),
    UNIQUE(owner_profile_id, name)
) STRICT;

-- Table #31: Local Group Memberships
CREATE TABLE xbox_live_group_members (
    group_id TEXT NOT NULL REFERENCES xbox_live_groups(id) ON DELETE CASCADE,
    friend_id TEXT NOT NULL REFERENCES xbox_live_friends(id) ON DELETE CASCADE,
    joined_at TEXT NOT NULL CHECK (joined_at LIKE '____-__-__T__:__:__%Z'),
    PRIMARY KEY (group_id, friend_id)
) STRICT;

-- Table #32: Local Messages & Invites
CREATE TABLE xbox_live_messages (
    id TEXT PRIMARY KEY NOT NULL,
    sender_profile_id TEXT REFERENCES xbox_live_profiles(id) ON DELETE SET NULL,
    sender_gamertag TEXT NOT NULL,
    recipient_profile_id TEXT NOT NULL REFERENCES xbox_live_profiles(id) ON DELETE CASCADE,
    recipient_gamertag TEXT NOT NULL,
    subject TEXT NOT NULL DEFAULT '',
    body TEXT NOT NULL,
    message_type TEXT NOT NULL DEFAULT 'text' CHECK (
        message_type IN ('text', 'game_invite', 'party_invite', 'system')
    ),
    is_read INTEGER NOT NULL DEFAULT 0 CHECK (is_read IN (0, 1)),
    sent_at TEXT NOT NULL CHECK (sent_at LIKE '____-__-__T__:__:__%Z')
) STRICT;

-- Table #33: Local LAN / Party / Netplay Sessions
CREATE TABLE xbox_live_sessions (
    id TEXT PRIMARY KEY NOT NULL,
    host_profile_id TEXT NOT NULL REFERENCES xbox_live_profiles(id) ON DELETE CASCADE,
    title_id_hex TEXT,
    game_title TEXT NOT NULL,
    session_mode TEXT NOT NULL CHECK (
        session_mode IN ('local_party', 'system_link_lan', 'netplay_api')
    ),
    status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'in_game', 'closed')),
    max_players INTEGER NOT NULL DEFAULT 4 CHECK (max_players BETWEEN 2 AND 16),
    join_code TEXT NOT NULL,
    endpoint_hint TEXT NOT NULL DEFAULT '',
    participants_json TEXT NOT NULL DEFAULT '[]',
    notes TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL CHECK (created_at LIKE '____-__-__T__:__:__%Z'),
    updated_at TEXT NOT NULL CHECK (updated_at LIKE '____-__-__T__:__:__%Z')
) STRICT;

-- Indexes for fast profile-scoped lookups
CREATE INDEX IF NOT EXISTS idx_xbox_live_profiles_active
    ON xbox_live_profiles(is_active, is_primary);
CREATE INDEX IF NOT EXISTS idx_xbox_live_titles_profile
    ON xbox_live_profile_titles(profile_id, last_played_at DESC);
CREATE INDEX IF NOT EXISTS idx_xbox_live_achievements_profile_title
    ON xbox_live_profile_achievements(profile_id, title_id_hex, is_unlocked DESC);
CREATE INDEX IF NOT EXISTS idx_xbox_live_friends_owner
    ON xbox_live_friends(owner_profile_id, is_favorite DESC, friend_gamertag ASC);
CREATE INDEX IF NOT EXISTS idx_xbox_live_groups_owner
    ON xbox_live_groups(owner_profile_id, name ASC);
CREATE INDEX IF NOT EXISTS idx_xbox_live_messages_recipient
    ON xbox_live_messages(recipient_profile_id, sent_at DESC);
CREATE INDEX IF NOT EXISTS idx_xbox_live_sessions_host
    ON xbox_live_sessions(host_profile_id, status, updated_at DESC);

-- Immutable achievement origin guard (never disguise manual Hub entries as native Xenia unlocks)
CREATE TRIGGER trg_xbox_live_achievements_immutable_origin
BEFORE UPDATE OF origin ON xbox_live_profile_achievements
WHEN NEW.origin != OLD.origin
BEGIN
    SELECT RAISE(ABORT, 'xbox live achievement origin is immutable and cannot be modified');
END;

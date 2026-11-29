-- Universal Console Hub 3.0 — Phase B Authentic Xbox 360 Achievements System (Migration 0009)
-- Strictly additive & non-destructive over Migration 0008 (56 -> 59 STRICT tables).

-- Table #57: Canonical Xbox 360 Achievement Metadata Catalog (extracted read-only from real SPA / GPD)
CREATE TABLE xbox_live_achievement_catalog (
    title_id_hex TEXT NOT NULL CHECK (length(title_id_hex) = 8 AND title_id_hex != '00000000'),
    achievement_id INTEGER NOT NULL CHECK (achievement_id BETWEEN 1 AND 65535),
    title_name TEXT NOT NULL,
    name TEXT NOT NULL,
    unlocked_description TEXT NOT NULL DEFAULT '',
    locked_description TEXT NOT NULL DEFAULT '',
    gamerscore INTEGER NOT NULL DEFAULT 0 CHECK (gamerscore BETWEEN 0 AND 1000),
    image_id INTEGER NOT NULL DEFAULT 0 CHECK (image_id >= 0),
    is_secret INTEGER NOT NULL DEFAULT 0 CHECK (is_secret IN (0, 1)),
    icon_path TEXT,
    metadata_source TEXT NOT NULL DEFAULT 'gpd' CHECK (
        metadata_source IN ('gpd', 'spa')
    ),
    title_total_achievements INTEGER NOT NULL DEFAULT 0 CHECK (title_total_achievements >= 0),
    title_total_gamerscore INTEGER NOT NULL DEFAULT 0 CHECK (title_total_gamerscore >= 0),
    updated_at TEXT NOT NULL CHECK (updated_at LIKE '____-__-__T__:__:__%Z'),
    PRIMARY KEY (title_id_hex, achievement_id)
) STRICT;

-- Table #58: Idempotent Achievement Unlock & Sync Event Ledger (Offline Queue + LAN Retry)
CREATE TABLE xbox_live_achievement_sync_events (
    id TEXT PRIMARY KEY NOT NULL,
    event_key TEXT NOT NULL UNIQUE,
    profile_id TEXT NOT NULL REFERENCES xbox_live_profiles(id) ON DELETE CASCADE,
    xuid TEXT NOT NULL CHECK (length(xuid) = 16 AND xuid != '0000000000000000'),
    title_id_hex TEXT NOT NULL CHECK (length(title_id_hex) = 8 AND title_id_hex != '00000000'),
    achievement_id INTEGER NOT NULL CHECK (achievement_id >= 0),
    gamerscore_applied INTEGER NOT NULL DEFAULT 0 CHECK (gamerscore_applied BETWEEN 0 AND 1000),
    validation_status TEXT NOT NULL CHECK (
        validation_status IN ('verified_gpd', 'verified_spa', 'unverified_no_metadata', 'rejected')
    ),
    sync_status TEXT NOT NULL DEFAULT 'synced' CHECK (
        sync_status IN ('synced', 'pending_lan_sync', 'failed')
    ),
    retry_count INTEGER NOT NULL DEFAULT 0 CHECK (retry_count >= 0),
    last_error TEXT,
    unlocked_at TEXT NOT NULL CHECK (unlocked_at LIKE '____-__-__T__:__:__%Z'),
    created_at TEXT NOT NULL CHECK (created_at LIKE '____-__-__T__:__:__%Z'),
    synced_at TEXT CHECK (synced_at IS NULL OR synced_at LIKE '____-__-__T__:__:__%Z')
) STRICT;

-- Table #59: Real Achievements Synced from Paired LAN Hub Peers (for authentic friend comparison)
CREATE TABLE xbox_live_remote_peer_achievements (
    peer_installation_id TEXT NOT NULL,
    remote_xuid TEXT NOT NULL CHECK (length(remote_xuid) = 16 AND remote_xuid != '0000000000000000'),
    remote_gamertag TEXT NOT NULL,
    title_id_hex TEXT NOT NULL CHECK (length(title_id_hex) = 8 AND title_id_hex != '00000000'),
    title_name TEXT NOT NULL,
    achievement_id INTEGER NOT NULL CHECK (achievement_id BETWEEN 1 AND 65535),
    name TEXT NOT NULL,
    gamerscore INTEGER NOT NULL DEFAULT 0 CHECK (gamerscore BETWEEN 0 AND 1000),
    is_unlocked INTEGER NOT NULL DEFAULT 0 CHECK (is_unlocked IN (0, 1)),
    unlocked_at TEXT CHECK (unlocked_at IS NULL OR unlocked_at LIKE '____-__-__T__:__:__%Z'),
    synced_at TEXT NOT NULL CHECK (synced_at LIKE '____-__-__T__:__:__%Z'),
    PRIMARY KEY (peer_installation_id, remote_xuid, title_id_hex, achievement_id)
) STRICT;

-- Performance indexes
CREATE INDEX IF NOT EXISTS idx_xbox_ach_catalog_title
    ON xbox_live_achievement_catalog(title_id_hex, achievement_id ASC);
CREATE INDEX IF NOT EXISTS idx_xbox_ach_sync_events_profile
    ON xbox_live_achievement_sync_events(profile_id, sync_status, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_xbox_remote_peer_ach_xuid
    ON xbox_live_remote_peer_achievements(remote_xuid, title_id_hex, is_unlocked DESC);

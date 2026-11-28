-- Universal Console Hub 3.0 — Phase 7 Complete Original Xbox 360 Experience (Migration 0008)
-- Strictly additive & non-destructive over Migration 0007 (49 -> 56 STRICT tables).

-- Table #50: Real Binary Xbox 360 3D Avatar Manifests (XPROFILE_GAMERCARD_AVATAR_INFO_1 = 0x63E83FFF, 1000 bytes)
CREATE TABLE xbox_live_avatar_manifests (
    profile_id TEXT PRIMARY KEY NOT NULL REFERENCES xbox_live_profiles(id) ON DELETE CASCADE,
    xuid TEXT NOT NULL CHECK (length(xuid) = 16 AND xuid != '0000000000000000'),
    manifest_hex TEXT NOT NULL CHECK (length(manifest_hex) = 2000),
    manifest_sha256 TEXT NOT NULL CHECK (length(manifest_sha256) = 64),
    body_type_code INTEGER NOT NULL DEFAULT 1 CHECK (body_type_code IN (0, 1, 2, 3)),
    source TEXT NOT NULL DEFAULT 'retail_avatar_editor' CHECK (
        source IN ('retail_avatar_editor', 'gpd_sync', 'hub_customizer')
    ),
    avatar_asset_pack_sha256 TEXT NOT NULL DEFAULT '',
    gpd_path TEXT NOT NULL DEFAULT '',
    synced_at TEXT NOT NULL CHECK (synced_at LIKE '____-__-__T__:__:__%Z'),
    updated_at TEXT NOT NULL CHECK (updated_at LIKE '____-__-__T__:__:__%Z')
) STRICT;

-- Table #51: Per-Profile Avatar Items Inventory (Hub legal items, Game Avatar Awards 0xB0071, User local STFS 0x00009000)
CREATE TABLE xbox_live_avatar_inventory (
    id TEXT PRIMARY KEY NOT NULL,
    profile_id TEXT NOT NULL REFERENCES xbox_live_profiles(id) ON DELETE CASCADE,
    asset_id_hex TEXT NOT NULL,
    title_id_hex TEXT NOT NULL DEFAULT 'FFFE07DF' CHECK (length(title_id_hex) = 8),
    category TEXT NOT NULL CHECK (
        category IN ('costume', 'shirt', 'pants', 'shoes', 'hat', 'gloves', 'glasses', 'wrist', 'earrings', 'ring', 'prop', 'award')
    ),
    subcategory TEXT NOT NULL DEFAULT 'general',
    name TEXT NOT NULL,
    source_origin TEXT NOT NULL DEFAULT 'hub_catalog' CHECK (
        source_origin IN ('hub_catalog', 'game_award', 'local_stfs_9000', 'system_asset_pack')
    ),
    stfs_path TEXT,
    is_equipped INTEGER NOT NULL DEFAULT 0 CHECK (is_equipped IN (0, 1)),
    acquired_at TEXT NOT NULL CHECK (acquired_at LIKE '____-__-__T__:__:__%Z'),
    UNIQUE(profile_id, asset_id_hex)
) STRICT;

-- Table #52: Universal Live Parties (historic Xbox 360 max 8 members; honest VoIP state)
CREATE TABLE xbox_live_parties (
    id TEXT PRIMARY KEY NOT NULL,
    leader_installation_id TEXT NOT NULL,
    leader_xuid TEXT NOT NULL CHECK (length(leader_xuid) = 16 AND leader_xuid != '0000000000000000'),
    leader_gamertag TEXT NOT NULL,
    title_id_hex TEXT CHECK (title_id_hex IS NULL OR length(title_id_hex) = 8),
    game_title TEXT NOT NULL DEFAULT 'Dashboard Xbox 360 (Metro 17559)',
    max_members INTEGER NOT NULL DEFAULT 8 CHECK (max_members BETWEEN 2 AND 8),
    joinable INTEGER NOT NULL DEFAULT 1 CHECK (joinable IN (0, 1)),
    status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'in_game', 'closed')),
    voice_transport_state TEXT NOT NULL DEFAULT 'unavailable_no_xhv' CHECK (
        voice_transport_state IN ('unavailable_no_xhv', 'lan_audio_experimental')
    ),
    created_at TEXT NOT NULL CHECK (created_at LIKE '____-__-__T__:__:__%Z'),
    updated_at TEXT NOT NULL CHECK (updated_at LIKE '____-__-__T__:__:__%Z')
) STRICT;

-- Table #53: Universal Live Party Roster (up to 8 participants, leader transfer supported)
CREATE TABLE xbox_live_party_members (
    party_id TEXT NOT NULL REFERENCES xbox_live_parties(id) ON DELETE CASCADE,
    member_xuid TEXT NOT NULL CHECK (length(member_xuid) = 16 AND member_xuid != '0000000000000000'),
    member_gamertag TEXT NOT NULL,
    installation_id TEXT NOT NULL,
    role TEXT NOT NULL DEFAULT 'member' CHECK (role IN ('leader', 'member')),
    presence_state TEXT NOT NULL DEFAULT 'online' CHECK (
        presence_state IN ('online', 'offline', 'playing', 'in_dashboard', 'away', 'busy', 'in_party')
    ),
    is_muted INTEGER NOT NULL DEFAULT 0 CHECK (is_muted IN (0, 1)),
    joined_at TEXT NOT NULL CHECK (joined_at LIKE '____-__-__T__:__:__%Z'),
    last_heartbeat_at TEXT NOT NULL CHECK (last_heartbeat_at LIKE '____-__-__T__:__:__%Z'),
    PRIMARY KEY (party_id, member_xuid)
) STRICT;

-- Table #54: Universal Live Party Invites (Local & Cross-Hub LAN)
CREATE TABLE xbox_live_party_invites (
    id TEXT PRIMARY KEY NOT NULL,
    party_id TEXT NOT NULL REFERENCES xbox_live_parties(id) ON DELETE CASCADE,
    direction TEXT NOT NULL CHECK (direction IN ('incoming', 'outgoing')),
    local_profile_id TEXT NOT NULL REFERENCES xbox_live_profiles(id) ON DELETE CASCADE,
    peer_installation_id TEXT NOT NULL DEFAULT '',
    sender_xuid TEXT NOT NULL,
    sender_gamertag TEXT NOT NULL,
    recipient_xuid TEXT NOT NULL,
    recipient_gamertag TEXT NOT NULL,
    message TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'pending' CHECK (
        status IN ('pending', 'accepted', 'declined', 'expired')
    ),
    created_at TEXT NOT NULL CHECK (created_at LIKE '____-__-__T__:__:__%Z'),
    responded_at TEXT CHECK (responded_at IS NULL OR responded_at LIKE '____-__-__T__:__:__%Z')
) STRICT;

-- Table #55: Beacons & Activity Feed (Independent replacement for absent Guide.Beacons.xex)
CREATE TABLE xbox_live_beacons_activity (
    id TEXT PRIMARY KEY NOT NULL,
    profile_id TEXT REFERENCES xbox_live_profiles(id) ON DELETE CASCADE,
    author_xuid TEXT NOT NULL CHECK (length(author_xuid) = 16 AND author_xuid != '0000000000000000'),
    author_gamertag TEXT NOT NULL,
    installation_id TEXT NOT NULL DEFAULT '',
    kind TEXT NOT NULL CHECK (
        kind IN ('beacon', 'achievement', 'avatar_updated', 'session_started', 'party_created', 'friend_added')
    ),
    title_id_hex TEXT CHECK (title_id_hex IS NULL OR length(title_id_hex) = 8),
    title_name TEXT NOT NULL DEFAULT '',
    message TEXT NOT NULL DEFAULT '',
    is_active INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    created_at TEXT NOT NULL CHECK (created_at LIKE '____-__-__T__:__:__%Z'),
    expires_at TEXT CHECK (expires_at IS NULL OR expires_at LIKE '____-__-__T__:__:__%Z')
) STRICT;

-- Table #56: Per-Profile Blocked Users Registry (Social Block/Unblock)
CREATE TABLE xbox_live_blocked_users (
    owner_profile_id TEXT NOT NULL REFERENCES xbox_live_profiles(id) ON DELETE CASCADE,
    blocked_xuid TEXT NOT NULL CHECK (length(blocked_xuid) = 16 AND blocked_xuid != '0000000000000000'),
    blocked_gamertag TEXT NOT NULL,
    reason TEXT NOT NULL DEFAULT '',
    blocked_at TEXT NOT NULL CHECK (blocked_at LIKE '____-__-__T__:__:__%Z'),
    PRIMARY KEY (owner_profile_id, blocked_xuid)
) STRICT;

-- Indexes
CREATE INDEX IF NOT EXISTS idx_xbox_avatar_inventory_profile
    ON xbox_live_avatar_inventory(profile_id, is_equipped DESC, category ASC);
CREATE INDEX IF NOT EXISTS idx_xbox_parties_status
    ON xbox_live_parties(status, updated_at DESC);
CREATE INDEX IF NOT EXISTS idx_xbox_party_members_xuid
    ON xbox_live_party_members(member_xuid);
CREATE INDEX IF NOT EXISTS idx_xbox_party_invites_local
    ON xbox_live_party_invites(local_profile_id, status, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_xbox_beacons_active
    ON xbox_live_beacons_activity(is_active DESC, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_xbox_blocked_owner
    ON xbox_live_blocked_users(owner_profile_id, blocked_at DESC);

-- Universal Console Hub 3.0 — Universal Xbox 360 Connected Ecosystem Schema (Migration 0006)
-- Strictly additive & non-destructive over Migration 0005 (33 -> 42 STRICT tables).

-- Table #34: Own Independent Hub Authentication Sessions (SHA-256 token hashes; zero Microsoft auth)
CREATE TABLE xbox_live_auth_sessions (
    id TEXT PRIMARY KEY NOT NULL,
    profile_id TEXT NOT NULL REFERENCES xbox_live_profiles(id) ON DELETE CASCADE,
    token_hash TEXT NOT NULL UNIQUE,
    token_prefix TEXT NOT NULL,
    device_label TEXT NOT NULL DEFAULT 'Universal Console Hub (Local)',
    is_revoked INTEGER NOT NULL DEFAULT 0 CHECK (is_revoked IN (0, 1)),
    created_at TEXT NOT NULL CHECK (created_at LIKE '____-__-__T__:__:__%Z'),
    last_used_at TEXT CHECK (last_used_at IS NULL OR last_used_at LIKE '____-__-__T__:__:__%Z'),
    expires_at TEXT NOT NULL CHECK (expires_at LIKE '____-__-__T__:__:__%Z')
) STRICT;

-- Table #35: Interactive Per-Profile Avatar Configuration & Native Xenia Avatar Bridge
CREATE TABLE xbox_live_avatar_profiles (
    profile_id TEXT PRIMARY KEY NOT NULL REFERENCES xbox_live_profiles(id) ON DELETE CASCADE,
    body_type TEXT NOT NULL DEFAULT 'standard' CHECK (
        body_type IN ('standard', 'athletic', 'compact', 'tall')
    ),
    skin_tone TEXT NOT NULL DEFAULT '#D8A47F',
    hair_style TEXT NOT NULL DEFAULT 'short_crop' CHECK (
        hair_style IN ('short_crop', 'spiky', 'long_wave', 'mohawk', 'curly', 'ponytail', 'buzz', 'none')
    ),
    hair_color TEXT NOT NULL DEFAULT '#2B211A',
    eye_style TEXT NOT NULL DEFAULT 'classic' CHECK (
        eye_style IN ('classic', 'sharp', 'wide', 'relaxed')
    ),
    eye_color TEXT NOT NULL DEFAULT '#2F6F4E',
    facial_hair TEXT NOT NULL DEFAULT 'none' CHECK (
        facial_hair IN ('none', 'stubble', 'goatee', 'full_beard', 'mustache')
    ),
    outfit_style TEXT NOT NULL DEFAULT 'hoodie' CHECK (
        outfit_style IN ('hoodie', 'jacket', 'jersey', 'tee', 'visor_suit', 'retro_polo')
    ),
    outfit_color TEXT NOT NULL DEFAULT '#107C10',
    bottom_style TEXT NOT NULL DEFAULT 'jeans' CHECK (
        bottom_style IN ('jeans', 'cargo', 'athletic', 'tactical')
    ),
    bottom_color TEXT NOT NULL DEFAULT '#26323D',
    accessory TEXT NOT NULL DEFAULT 'none' CHECK (
        accessory IN ('none', 'headset', 'glasses', 'sunglasses', 'cap', 'beanie', 'gold_crown')
    ),
    accessory_color TEXT NOT NULL DEFAULT '#52B043',
    expression TEXT NOT NULL DEFAULT 'smile' CHECK (
        expression IN ('smile', 'confident', 'focused', 'cheer')
    ),
    backdrop_theme TEXT NOT NULL DEFAULT 'nxe_green' CHECK (
        backdrop_theme IN ('nxe_green', 'metro_slate', 'gold_vip', 'blades_silver', 'obsidian_grid')
    ),
    unlocked_items_json TEXT NOT NULL DEFAULT '[]',
    updated_at TEXT NOT NULL CHECK (updated_at LIKE '____-__-__T__:__:__%Z')
) STRICT;

-- Table #36: Friend Requests (Pending / Accepted / Declined / Cancelled)
CREATE TABLE xbox_live_friend_requests (
    id TEXT PRIMARY KEY NOT NULL,
    sender_profile_id TEXT NOT NULL REFERENCES xbox_live_profiles(id) ON DELETE CASCADE,
    recipient_profile_id TEXT NOT NULL REFERENCES xbox_live_profiles(id) ON DELETE CASCADE,
    message TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'pending' CHECK (
        status IN ('pending', 'accepted', 'declined', 'cancelled')
    ),
    created_at TEXT NOT NULL CHECK (created_at LIKE '____-__-__T__:__:__%Z'),
    responded_at TEXT CHECK (responded_at IS NULL OR responded_at LIKE '____-__-__T__:__:__%Z'),
    CHECK (sender_profile_id != recipient_profile_id),
    UNIQUE(sender_profile_id, recipient_profile_id)
) STRICT;

-- Table #37: Per-Profile Privacy & Network Preferences
CREATE TABLE xbox_live_profile_privacy (
    profile_id TEXT PRIMARY KEY NOT NULL REFERENCES xbox_live_profiles(id) ON DELETE CASCADE,
    online_status_visibility TEXT NOT NULL DEFAULT 'everyone' CHECK (
        online_status_visibility IN ('everyone', 'friends_only', 'nobody')
    ),
    friends_list_visibility TEXT NOT NULL DEFAULT 'friends_only' CHECK (
        friends_list_visibility IN ('everyone', 'friends_only', 'nobody')
    ),
    achievements_visibility TEXT NOT NULL DEFAULT 'everyone' CHECK (
        achievements_visibility IN ('everyone', 'friends_only', 'nobody')
    ),
    allow_messages_from TEXT NOT NULL DEFAULT 'everyone' CHECK (
        allow_messages_from IN ('everyone', 'friends_only', 'nobody')
    ),
    allow_session_invites INTEGER NOT NULL DEFAULT 1 CHECK (allow_session_invites IN (0, 1)),
    network_mode TEXT NOT NULL DEFAULT 'connected_hub' CHECK (
        network_mode IN ('connected_hub', 'offline_only', 'lan_bridge')
    ),
    preferred_endpoint TEXT NOT NULL DEFAULT '',
    updated_at TEXT NOT NULL CHECK (updated_at LIKE '____-__-__T__:__:__%Z')
) STRICT;

-- Table #38: Per-Profile Favorite Xbox 360 Titles
CREATE TABLE xbox_live_profile_favorites (
    profile_id TEXT NOT NULL REFERENCES xbox_live_profiles(id) ON DELETE CASCADE,
    title_id_hex TEXT NOT NULL CHECK (length(title_id_hex) = 8),
    game_id TEXT REFERENCES games(id) ON DELETE SET NULL,
    title_name TEXT NOT NULL,
    added_at TEXT NOT NULL CHECK (added_at LIKE '____-__-__T__:__:__%Z'),
    PRIMARY KEY (profile_id, title_id_hex)
) STRICT;

-- Table #39: Universal Marketplace Content Catalog (strictly legal / Hub-authored / user-authorized sources)
CREATE TABLE xbox_live_marketplace_items (
    id TEXT PRIMARY KEY NOT NULL,
    slug TEXT NOT NULL UNIQUE,
    title TEXT NOT NULL,
    subtitle TEXT NOT NULL DEFAULT '',
    description TEXT NOT NULL DEFAULT '',
    publisher TEXT NOT NULL DEFAULT 'Universal Console Hub',
    content_type TEXT NOT NULL CHECK (
        content_type IN ('game', 'dlc', 'title_update', 'avatar_item', 'theme', 'addon', 'system_content')
    ),
    category TEXT NOT NULL DEFAULT 'Geral',
    title_id_hex TEXT CHECK (title_id_hex IS NULL OR length(title_id_hex) = 8),
    version TEXT NOT NULL DEFAULT '1.0.0',
    price_label TEXT NOT NULL DEFAULT 'Gratuito (Ecossistema Local)',
    is_free INTEGER NOT NULL DEFAULT 1 CHECK (is_free IN (0, 1)),
    file_size_bytes INTEGER NOT NULL DEFAULT 0 CHECK (file_size_bytes >= 0),
    sha256_expected TEXT NOT NULL DEFAULT '',
    download_url TEXT NOT NULL DEFAULT '',
    cover_path TEXT,
    screenshots_json TEXT NOT NULL DEFAULT '[]',
    xenia_compatibility_note TEXT NOT NULL DEFAULT '',
    install_target_kind TEXT NOT NULL DEFAULT 'metadata_only' CHECK (
        install_target_kind IN (
            'hub_avatar_item',
            'hub_theme_package',
            'xenia_title_update',
            'xenia_content_package',
            'xenia_game_folder',
            'metadata_only'
        )
    ),
    source_origin TEXT NOT NULL DEFAULT 'hub_catalog' CHECK (
        source_origin IN ('hub_catalog', 'user_local_source', 'authorized_http_source')
    ),
    payload_metadata_json TEXT NOT NULL DEFAULT '{}',
    created_at TEXT NOT NULL CHECK (created_at LIKE '____-__-__T__:__:__%Z'),
    updated_at TEXT NOT NULL CHECK (updated_at LIKE '____-__-__T__:__:__%Z')
) STRICT;

-- Table #40: Per-Profile Marketplace Library & Installed Entitlements
CREATE TABLE xbox_live_profile_entitlements (
    profile_id TEXT NOT NULL REFERENCES xbox_live_profiles(id) ON DELETE CASCADE,
    marketplace_item_id TEXT NOT NULL REFERENCES xbox_live_marketplace_items(id) ON DELETE CASCADE,
    installed_version TEXT,
    install_path TEXT,
    acquired_at TEXT NOT NULL CHECK (acquired_at LIKE '____-__-__T__:__:__%Z'),
    updated_at TEXT NOT NULL CHECK (updated_at LIKE '____-__-__T__:__:__%Z'),
    PRIMARY KEY (profile_id, marketplace_item_id)
) STRICT;

-- Table #41: Real Resumable Download & Content Delivery Queue / History
CREATE TABLE xbox_live_downloads (
    id TEXT PRIMARY KEY NOT NULL,
    profile_id TEXT NOT NULL REFERENCES xbox_live_profiles(id) ON DELETE CASCADE,
    marketplace_item_id TEXT NOT NULL REFERENCES xbox_live_marketplace_items(id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    content_type TEXT NOT NULL CHECK (
        content_type IN ('game', 'dlc', 'title_update', 'avatar_item', 'theme', 'addon', 'system_content')
    ),
    source_url TEXT NOT NULL,
    local_temp_path TEXT NOT NULL DEFAULT '',
    installed_path TEXT,
    backup_path TEXT,
    status TEXT NOT NULL DEFAULT 'queued' CHECK (
        status IN ('queued', 'downloading', 'paused', 'verifying', 'completed', 'installed', 'failed', 'cancelled')
    ),
    bytes_downloaded INTEGER NOT NULL DEFAULT 0 CHECK (bytes_downloaded >= 0),
    total_bytes INTEGER NOT NULL DEFAULT 0 CHECK (total_bytes >= 0),
    expected_sha256 TEXT NOT NULL DEFAULT '',
    actual_sha256 TEXT,
    integrity_verified INTEGER NOT NULL DEFAULT 0 CHECK (integrity_verified IN (0, 1)),
    error_message TEXT,
    started_at TEXT NOT NULL CHECK (started_at LIKE '____-__-__T__:__:__%Z'),
    updated_at TEXT NOT NULL CHECK (updated_at LIKE '____-__-__T__:__:__%Z'),
    completed_at TEXT CHECK (completed_at IS NULL OR completed_at LIKE '____-__-__T__:__:__%Z')
) STRICT;

-- Table #42: Real Network & Local HTTP API Communication Audit Log
CREATE TABLE xbox_live_network_logs (
    id TEXT PRIMARY KEY NOT NULL,
    timestamp TEXT NOT NULL CHECK (timestamp LIKE '____-__-__T__:__:__%Z'),
    layer TEXT NOT NULL CHECK (
        layer IN ('host_internet', 'xenia_process', 'hub_local_api', 'peer_lan')
    ),
    method TEXT NOT NULL,
    endpoint TEXT NOT NULL,
    status_code INTEGER,
    latency_ms INTEGER CHECK (latency_ms IS NULL OR latency_ms >= 0),
    outcome TEXT NOT NULL,
    detail TEXT NOT NULL DEFAULT ''
) STRICT;

-- Performance indexes
CREATE INDEX IF NOT EXISTS idx_xbox_live_auth_profile
    ON xbox_live_auth_sessions(profile_id, is_revoked, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_xbox_live_friend_req_recipient
    ON xbox_live_friend_requests(recipient_profile_id, status, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_xbox_live_marketplace_type
    ON xbox_live_marketplace_items(content_type, category, title ASC);
CREATE INDEX IF NOT EXISTS idx_xbox_live_downloads_profile
    ON xbox_live_downloads(profile_id, updated_at DESC);
CREATE INDEX IF NOT EXISTS idx_xbox_live_net_logs_ts
    ON xbox_live_network_logs(timestamp DESC);

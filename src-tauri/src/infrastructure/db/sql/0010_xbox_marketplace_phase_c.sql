-- Universal Console Hub 3.0 — Phase C: Authentic Xbox 360 Marketplace + Universal Live (Migration 0010)
-- Strictly additive & non-destructive over Migration 0009 (59 -> 61 STRICT tables).

-- 1. Enrich xbox_live_marketplace_items with authentic Xbox 360 STFS / XContent & unified Avatar metadata
ALTER TABLE xbox_live_marketplace_items ADD COLUMN media_id_hex TEXT CHECK (media_id_hex IS NULL OR length(media_id_hex) = 8);
ALTER TABLE xbox_live_marketplace_items ADD COLUMN content_id_hex TEXT;
ALTER TABLE xbox_live_marketplace_items ADD COLUMN stfs_content_type_hex TEXT CHECK (stfs_content_type_hex IS NULL OR length(stfs_content_type_hex) = 8);
ALTER TABLE xbox_live_marketplace_items ADD COLUMN original_filename TEXT;
ALTER TABLE xbox_live_marketplace_items ADD COLUMN dependencies_json TEXT NOT NULL DEFAULT '[]';
ALTER TABLE xbox_live_marketplace_items ADD COLUMN compatibility_status TEXT NOT NULL DEFAULT 'compatible_hub';
ALTER TABLE xbox_live_marketplace_items ADD COLUMN avatar_offer_id_hex TEXT;
ALTER TABLE xbox_live_marketplace_items ADD COLUMN avatar_asset_guid TEXT;
ALTER TABLE xbox_live_marketplace_items ADD COLUMN is_available INTEGER NOT NULL DEFAULT 1 CHECK (is_available IN (0, 1));

-- 2. Upgrade xbox_live_downloads (preserving all existing rows) to support full Xbox 360 download lifecycle:
--    queued (Aguardando), preparing (Preparando), downloading (Baixando), paused (Pausado),
--    verifying (Verificando), installing (Instalando), completed/installed (Concluído),
--    failed (Falhou), cancelled (Cancelado), plus transfer speed, resumability, and retry count.
ALTER TABLE xbox_live_downloads RENAME TO xbox_live_downloads_v9_bak;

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
        status IN (
            'queued',
            'preparing',
            'downloading',
            'paused',
            'verifying',
            'installing',
            'completed',
            'installed',
            'failed',
            'cancelled'
        )
    ),
    bytes_downloaded INTEGER NOT NULL DEFAULT 0 CHECK (bytes_downloaded >= 0),
    total_bytes INTEGER NOT NULL DEFAULT 0 CHECK (total_bytes >= 0),
    speed_bytes_per_sec INTEGER NOT NULL DEFAULT 0 CHECK (speed_bytes_per_sec >= 0),
    stage_label_pt TEXT NOT NULL DEFAULT 'Aguardando',
    resumable INTEGER NOT NULL DEFAULT 1 CHECK (resumable IN (0, 1)),
    attempt_count INTEGER NOT NULL DEFAULT 1 CHECK (attempt_count >= 1),
    expected_sha256 TEXT NOT NULL DEFAULT '',
    actual_sha256 TEXT,
    integrity_verified INTEGER NOT NULL DEFAULT 0 CHECK (integrity_verified IN (0, 1)),
    error_message TEXT,
    started_at TEXT NOT NULL CHECK (started_at LIKE '____-__-__T__:__:__%Z'),
    updated_at TEXT NOT NULL CHECK (updated_at LIKE '____-__-__T__:__:__%Z'),
    completed_at TEXT CHECK (completed_at IS NULL OR completed_at LIKE '____-__-__T__:__:__%Z')
) STRICT;

INSERT INTO xbox_live_downloads (
    id, profile_id, marketplace_item_id, title, content_type,
    source_url, local_temp_path, installed_path, backup_path,
    status, bytes_downloaded, total_bytes, speed_bytes_per_sec,
    stage_label_pt, resumable, attempt_count,
    expected_sha256, actual_sha256, integrity_verified, error_message,
    started_at, updated_at, completed_at
)
SELECT
    id, profile_id, marketplace_item_id, title, content_type,
    source_url, local_temp_path, installed_path, backup_path,
    status, bytes_downloaded, total_bytes, 0,
    CASE status
        WHEN 'queued' THEN 'Aguardando'
        WHEN 'downloading' THEN 'Baixando'
        WHEN 'paused' THEN 'Pausado'
        WHEN 'verifying' THEN 'Verificando'
        WHEN 'completed' THEN 'Concluído'
        WHEN 'installed' THEN 'Concluído'
        WHEN 'failed' THEN 'Falhou'
        WHEN 'cancelled' THEN 'Cancelado'
        ELSE 'Aguardando'
    END,
    1,
    1,
    expected_sha256, actual_sha256, integrity_verified, error_message,
    started_at, updated_at, completed_at
FROM xbox_live_downloads_v9_bak;

DROP TABLE xbox_live_downloads_v9_bak;

-- 3. Table #60: Unified Per-Profile Marketplace & Avatar Store Free Acquisition History ($0 / 0 MSP enforced!)
CREATE TABLE xbox_live_marketplace_acquisitions (
    id TEXT PRIMARY KEY NOT NULL,
    profile_id TEXT NOT NULL REFERENCES xbox_live_profiles(id) ON DELETE CASCADE,
    item_key TEXT NOT NULL,
    marketplace_item_id TEXT REFERENCES xbox_live_marketplace_items(id) ON DELETE SET NULL,
    avatar_offer_id_hex TEXT,
    title TEXT NOT NULL,
    content_type TEXT NOT NULL CHECK (
        content_type IN ('game', 'dlc', 'title_update', 'avatar_item', 'theme', 'addon', 'system_content')
    ),
    category TEXT NOT NULL DEFAULT 'Geral',
    title_id_hex TEXT CHECK (title_id_hex IS NULL OR length(title_id_hex) = 8),
    media_id_hex TEXT CHECK (media_id_hex IS NULL OR length(media_id_hex) = 8),
    price_points INTEGER NOT NULL DEFAULT 0 CHECK (price_points = 0),
    price_label TEXT NOT NULL DEFAULT 'Grátis',
    acquisition_source TEXT NOT NULL DEFAULT 'universal_live_marketplace' CHECK (
        acquisition_source IN (
            'universal_live_marketplace',
            'retail_avatar_editor',
            'hub_local_import',
            'game_marketplace_ui'
        )
    ),
    install_status TEXT NOT NULL DEFAULT 'acquired' CHECK (
        install_status IN ('acquired', 'downloading', 'installed', 'failed')
    ),
    installed_path TEXT,
    sha256_verified TEXT,
    acquired_at TEXT NOT NULL CHECK (acquired_at LIKE '____-__-__T__:__:__%Z'),
    updated_at TEXT NOT NULL CHECK (updated_at LIKE '____-__-__T__:__:__%Z'),
    UNIQUE(profile_id, item_key)
) STRICT;

-- 4. Table #61: Verified Installed Xbox 360 Content Packages Registry (DLC / TU / Theme / Avatar / Demo / Game)
CREATE TABLE xbox_live_installed_packages (
    id TEXT PRIMARY KEY NOT NULL,
    profile_id TEXT REFERENCES xbox_live_profiles(id) ON DELETE SET NULL,
    marketplace_item_id TEXT REFERENCES xbox_live_marketplace_items(id) ON DELETE SET NULL,
    title_id_hex TEXT NOT NULL CHECK (length(title_id_hex) = 8),
    media_id_hex TEXT CHECK (media_id_hex IS NULL OR length(media_id_hex) = 8),
    content_id_hex TEXT NOT NULL DEFAULT '',
    stfs_content_type_hex TEXT NOT NULL CHECK (length(stfs_content_type_hex) = 8),
    display_name TEXT NOT NULL,
    publisher TEXT NOT NULL DEFAULT '',
    original_filename TEXT NOT NULL,
    installed_path TEXT NOT NULL UNIQUE,
    backup_path TEXT,
    file_size_bytes INTEGER NOT NULL DEFAULT 0 CHECK (file_size_bytes >= 0),
    sha256 TEXT NOT NULL DEFAULT '',
    signature_kind TEXT NOT NULL DEFAULT 'RAW' CHECK (
        signature_kind IN ('CON ', 'LIVE', 'PIRS', 'RAW')
    ),
    recognition_status TEXT NOT NULL DEFAULT 'installed_unverified' CHECK (
        recognition_status IN (
            'installed_unverified',
            'recognized_by_xenia',
            'recognized_in_game',
            'blocked_by_drm'
        )
    ),
    recognition_detail TEXT NOT NULL DEFAULT '',
    installed_at TEXT NOT NULL CHECK (installed_at LIKE '____-__-__T__:__:__%Z'),
    verified_at TEXT CHECK (verified_at IS NULL OR verified_at LIKE '____-__-__T__:__:__%Z')
) STRICT;

-- Performance indexes
CREATE INDEX IF NOT EXISTS idx_xbox_live_downloads_profile
    ON xbox_live_downloads(profile_id, updated_at DESC);
CREATE INDEX IF NOT EXISTS idx_xbox_live_downloads_active_dedup
    ON xbox_live_downloads(profile_id, marketplace_item_id, status);
CREATE INDEX IF NOT EXISTS idx_xbox_live_marketplace_title_id
    ON xbox_live_marketplace_items(title_id_hex, content_type);
CREATE INDEX IF NOT EXISTS idx_xbox_live_acquisitions_profile
    ON xbox_live_marketplace_acquisitions(profile_id, acquired_at DESC);
CREATE INDEX IF NOT EXISTS idx_xbox_live_installed_pkgs_title
    ON xbox_live_installed_packages(title_id_hex, stfs_content_type_hex);

-- Universal Console Hub 3.0 — ETAPA 1 Cross-Hub 3D Avatar Sync, Party Lifecycle & Native Notifications (Migration 0011)
-- Strictly additive & non-destructive over Migration 0010 (61 -> 63 STRICT tables).

-- Additive rich member presence & connection tracking on `xbox_live_party_members` (#53)
ALTER TABLE xbox_live_party_members
    ADD COLUMN presence_activity_text TEXT NOT NULL DEFAULT '';
ALTER TABLE xbox_live_party_members
    ADD COLUMN current_title_id_hex TEXT CHECK (
        current_title_id_hex IS NULL OR length(current_title_id_hex) = 8
    );
ALTER TABLE xbox_live_party_members
    ADD COLUMN connection_state TEXT NOT NULL DEFAULT 'connected' CHECK (
        connection_state IN ('connected', 'disconnected')
    );

-- Table #62: Cross-Hub LAN Synced 3D Avatar Manifests (1000-byte X_AVATAR_METADATA from paired peers)
CREATE TABLE xbox_live_remote_avatar_manifests (
    xuid TEXT PRIMARY KEY NOT NULL CHECK (length(xuid) = 16 AND xuid != '0000000000000000'),
    peer_installation_id TEXT NOT NULL REFERENCES xbox_lan_peers(installation_id) ON DELETE CASCADE,
    gamertag TEXT NOT NULL DEFAULT '',
    manifest_hex TEXT NOT NULL CHECK (length(manifest_hex) = 2000),
    manifest_sha256 TEXT NOT NULL CHECK (length(manifest_sha256) = 64),
    body_type_code INTEGER NOT NULL DEFAULT 1 CHECK (body_type_code IN (0, 1, 2, 3)),
    synced_at TEXT NOT NULL CHECK (synced_at LIKE '____-__-__T__:__:__%Z'),
    updated_at TEXT NOT NULL CHECK (updated_at LIKE '____-__-__T__:__:__%Z')
) STRICT;

-- Table #63: Persisted Native Xbox 360 Notifications (Party lifecycle & social events)
CREATE TABLE xbox_live_notifications (
    id TEXT PRIMARY KEY NOT NULL,
    recipient_xuid TEXT NOT NULL CHECK (length(recipient_xuid) = 16 AND recipient_xuid != '0000000000000000'),
    category TEXT NOT NULL CHECK (
        category IN (
            'party_invite',
            'party_join',
            'party_leave',
            'party_kick',
            'party_leader_transfer',
            'party_disband',
            'system',
            'friend_online',
            'friend_request',
            'message'
        )
    ),
    notify_type INTEGER NOT NULL DEFAULT 3 CHECK (notify_type >= 0),
    text TEXT NOT NULL,
    party_id TEXT,
    actor_xuid TEXT CHECK (
        actor_xuid IS NULL OR (length(actor_xuid) = 16 AND actor_xuid != '0000000000000000')
    ),
    actor_gamertag TEXT NOT NULL DEFAULT '',
    is_read INTEGER NOT NULL DEFAULT 0 CHECK (is_read IN (0, 1)),
    created_at TEXT NOT NULL CHECK (created_at LIKE '____-__-__T__:__:__%Z')
) STRICT;

CREATE INDEX IF NOT EXISTS idx_xbox_live_remote_avatar_peer
    ON xbox_live_remote_avatar_manifests(peer_installation_id);
CREATE INDEX IF NOT EXISTS idx_xbox_live_notifications_recipient
    ON xbox_live_notifications(recipient_xuid, is_read ASC, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_xbox_live_notifications_party
    ON xbox_live_notifications(party_id, created_at DESC);

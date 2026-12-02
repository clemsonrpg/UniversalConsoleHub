-- Universal Console Hub 3.0 — ETAPA 3 Universal Live Multiplayer: Game Sessions, Participants, Game Invites & Relay Metadata (Migration 0012)
-- Strictly additive & non-destructive over Migration 0011 (63 -> 66 STRICT tables).

-- 1. Upgrade `xbox_live_notifications` CHECK constraint to include multiplayer categories (`game_invite`, `session_join`, `session_leave`)
--    preserving all existing rows and indexes via SQLite's transactional shadow-table rebuild.
ALTER TABLE xbox_live_notifications RENAME TO xbox_live_notifications_v11_bak;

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
            'game_invite',
            'session_join',
            'session_leave',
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

INSERT INTO xbox_live_notifications (
    id, recipient_xuid, category, notify_type, text, party_id,
    actor_xuid, actor_gamertag, is_read, created_at
)
SELECT
    id, recipient_xuid, category, notify_type, text, party_id,
    actor_xuid, actor_gamertag, is_read, created_at
FROM xbox_live_notifications_v11_bak;

DROP TABLE xbox_live_notifications_v11_bak;

CREATE INDEX IF NOT EXISTS idx_xbox_live_notifications_recipient
    ON xbox_live_notifications(recipient_xuid, is_read ASC, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_xbox_live_notifications_party
    ON xbox_live_notifications(party_id, created_at DESC);

-- 2. Table #64: Universal Live XSession Multiplayer Registry (XSessionCreate / XSessionSearchEx / XSessionSearchByIDs / LAN Sync / UDP Relay)
CREATE TABLE xbox_live_xsessions (
    id TEXT PRIMARY KEY NOT NULL,
    host_installation_id TEXT NOT NULL DEFAULT 'local-hub',
    host_xuid TEXT NOT NULL CHECK (length(host_xuid) = 16 AND host_xuid != '0000000000000000'),
    host_gamertag TEXT NOT NULL,
    title_id_hex TEXT CHECK (title_id_hex IS NULL OR length(title_id_hex) = 8),
    game_title TEXT NOT NULL DEFAULT 'Xbox 360 Match',
    game_version TEXT NOT NULL DEFAULT '',
    session_mode TEXT NOT NULL DEFAULT 'system_link_lan' CHECK (
        session_mode IN ('system_link_lan', 'xsession_matchmaking', 'lan_party', 'relay')
    ),
    status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'in_game', 'closed')),
    lifecycle_state TEXT NOT NULL DEFAULT 'joinable' CHECK (
        lifecycle_state IN ('creating', 'waiting', 'joinable', 'in_game', 'full', 'closing', 'closed')
    ),
    privacy_mode TEXT NOT NULL DEFAULT 'friends_only' CHECK (
        privacy_mode IN ('public', 'friends_only', 'invite_only', 'private')
    ),
    flags INTEGER NOT NULL DEFAULT 0 CHECK (flags >= 0),
    max_public_slots INTEGER NOT NULL DEFAULT 8 CHECK (max_public_slots BETWEEN 0 AND 16),
    max_private_slots INTEGER NOT NULL DEFAULT 0 CHECK (max_private_slots BETWEEN 0 AND 16),
    open_public_slots INTEGER NOT NULL DEFAULT 7 CHECK (open_public_slots BETWEEN 0 AND 16),
    open_private_slots INTEGER NOT NULL DEFAULT 0 CHECK (open_private_slots BETWEEN 0 AND 16),
    filled_public_slots INTEGER NOT NULL DEFAULT 1 CHECK (filled_public_slots BETWEEN 0 AND 16),
    filled_private_slots INTEGER NOT NULL DEFAULT 0 CHECK (filled_private_slots BETWEEN 0 AND 16),
    max_players INTEGER NOT NULL DEFAULT 8 CHECK (max_players BETWEEN 2 AND 16),
    allow_join_in_progress INTEGER NOT NULL DEFAULT 1 CHECK (allow_join_in_progress IN (0, 1)),
    allow_invites INTEGER NOT NULL DEFAULT 1 CHECK (allow_invites IN (0, 1)),
    allow_friends_join INTEGER NOT NULL DEFAULT 1 CHECK (allow_friends_join IN (0, 1)),
    join_code TEXT NOT NULL DEFAULT '',
    xnkid_hex TEXT NOT NULL DEFAULT '',
    xnkey_hex TEXT NOT NULL DEFAULT '',
    host_lan_ip TEXT NOT NULL DEFAULT '127.0.0.1',
    host_public_ip TEXT NOT NULL DEFAULT '',
    system_link_port INTEGER NOT NULL DEFAULT 3074 CHECK (system_link_port BETWEEN 1 AND 65535),
    qos_port INTEGER NOT NULL DEFAULT 3074 CHECK (qos_port BETWEEN 1 AND 65535),
    relay_endpoint TEXT NOT NULL DEFAULT '',
    qos_payload_hex TEXT NOT NULL DEFAULT '',
    properties_json TEXT NOT NULL DEFAULT '{}',
    contexts_json TEXT NOT NULL DEFAULT '{}',
    last_heartbeat_at TEXT NOT NULL DEFAULT '',
    expires_at TEXT NOT NULL DEFAULT '',
    transport_packets_confirmed INTEGER NOT NULL DEFAULT 0 CHECK (transport_packets_confirmed >= 0),
    created_at TEXT NOT NULL CHECK (created_at LIKE '____-__-__T__:__:__%Z'),
    updated_at TEXT NOT NULL CHECK (updated_at LIKE '____-__-__T__:__:__%Z')
) STRICT;

-- 3. Table #65: Real Per-Player XSession Participants & Transport Confirmation Ledger
--    Honesty invariant: remote joiners start in 'joining' and are NEVER promoted to 'connected'
--    until bidirectional transport packets (RX > 0 AND TX > 0) or explicit host confirmation arrive.
CREATE TABLE xbox_live_xsession_participants (
    session_id TEXT NOT NULL REFERENCES xbox_live_xsessions(id) ON DELETE CASCADE,
    xuid TEXT NOT NULL CHECK (length(xuid) = 16 AND xuid != '0000000000000000'),
    gamertag TEXT NOT NULL DEFAULT '',
    installation_id TEXT NOT NULL DEFAULT '',
    slot_type TEXT NOT NULL DEFAULT 'public' CHECK (slot_type IN ('public', 'private')),
    is_host INTEGER NOT NULL DEFAULT 0 CHECK (is_host IN (0, 1)),
    join_state TEXT NOT NULL DEFAULT 'joining' CHECK (
        join_state IN ('invited', 'joining', 'transport_verified', 'connected', 'left', 'disconnected')
    ),
    confirmed_packets_rx INTEGER NOT NULL DEFAULT 0 CHECK (confirmed_packets_rx >= 0),
    confirmed_packets_tx INTEGER NOT NULL DEFAULT 0 CHECK (confirmed_packets_tx >= 0),
    last_packet_at TEXT NOT NULL DEFAULT '',
    joined_at TEXT NOT NULL CHECK (joined_at LIKE '____-__-__T__:__:__%Z'),
    updated_at TEXT NOT NULL CHECK (updated_at LIKE '____-__-__T__:__:__%Z'),
    PRIMARY KEY (session_id, xuid)
) STRICT;

-- 4. Table #66: Native Xbox 360 Game Invites (`XINVITE_INFO` / Cross-Hub LAN HMAC Sync)
CREATE TABLE xbox_live_game_invites (
    id TEXT PRIMARY KEY NOT NULL,
    session_id TEXT NOT NULL,
    title_id_hex TEXT NOT NULL DEFAULT '' CHECK (title_id_hex = '' OR length(title_id_hex) = 8),
    game_title TEXT NOT NULL DEFAULT '',
    game_version TEXT NOT NULL DEFAULT '',
    sender_xuid TEXT NOT NULL CHECK (length(sender_xuid) = 16 AND sender_xuid != '0000000000000000'),
    sender_gamertag TEXT NOT NULL DEFAULT '',
    recipient_xuid TEXT NOT NULL CHECK (length(recipient_xuid) = 16 AND recipient_xuid != '0000000000000000'),
    recipient_gamertag TEXT NOT NULL DEFAULT '',
    xnkid_hex TEXT NOT NULL DEFAULT '',
    xnkey_hex TEXT NOT NULL DEFAULT '',
    host_lan_ip TEXT NOT NULL DEFAULT '',
    host_system_link_port INTEGER NOT NULL DEFAULT 3074 CHECK (host_system_link_port BETWEEN 1 AND 65535),
    relay_endpoint TEXT NOT NULL DEFAULT '',
    message_text TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'pending' CHECK (
        status IN (
            'pending',
            'accepted',
            'declined',
            'cancelled',
            'expired',
            'failed_full',
            'failed_incompatible',
            'failed_host_offline'
        )
    ),
    created_at TEXT NOT NULL CHECK (created_at LIKE '____-__-__T__:__:__%Z'),
    expires_at TEXT NOT NULL CHECK (expires_at LIKE '____-__-__T__:__:__%Z'),
    responded_at TEXT CHECK (responded_at IS NULL OR responded_at LIKE '____-__-__T__:__:__%Z')
) STRICT;

-- Performance indexes for Matchmaking, XSessionSearchByIDs, Friends/Party activeSession, and Game Invites
CREATE INDEX IF NOT EXISTS idx_xbox_live_xsessions_xnkid
    ON xbox_live_xsessions(xnkid_hex);
CREATE INDEX IF NOT EXISTS idx_xbox_live_xsessions_state_title
    ON xbox_live_xsessions(lifecycle_state, title_id_hex, updated_at DESC);
CREATE INDEX IF NOT EXISTS idx_xbox_live_xsessions_host
    ON xbox_live_xsessions(host_xuid, lifecycle_state);
CREATE INDEX IF NOT EXISTS idx_xbox_live_xsession_participants_xuid
    ON xbox_live_xsession_participants(xuid, join_state);
CREATE INDEX IF NOT EXISTS idx_xbox_live_game_invites_recipient
    ON xbox_live_game_invites(recipient_xuid, status, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_xbox_live_game_invites_session
    ON xbox_live_game_invites(session_id, status);

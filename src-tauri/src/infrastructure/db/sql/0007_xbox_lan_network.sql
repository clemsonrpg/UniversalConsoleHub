-- Universal Console Hub 3.0 — Phase 5 Universal Xbox Live LAN Network & System Link Schema (Migration 0007)
-- Strictly additive & non-destructive over Migration 0006 (42 -> 49 STRICT tables).

-- Table #43: Cryptographic Installation Identity & LAN Configuration (strictly separated from player profiles)
CREATE TABLE xbox_lan_identity (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    installation_id TEXT NOT NULL UNIQUE,
    display_name TEXT NOT NULL,
    secret_seed_hex TEXT NOT NULL CHECK (length(secret_seed_hex) = 64),
    identity_fingerprint TEXT NOT NULL CHECK (length(identity_fingerprint) = 64),
    lan_enabled INTEGER NOT NULL DEFAULT 1 CHECK (lan_enabled IN (0, 1)),
    lan_http_port INTEGER NOT NULL DEFAULT 36091 CHECK (lan_http_port BETWEEN 1024 AND 65535),
    discovery_port INTEGER NOT NULL DEFAULT 36092 CHECK (discovery_port BETWEEN 1024 AND 65535),
    system_link_port INTEGER NOT NULL DEFAULT 3074 CHECK (system_link_port BETWEEN 1024 AND 65535),
    pairing_code TEXT NOT NULL CHECK (length(pairing_code) = 6),
    pairing_code_expires_at TEXT NOT NULL CHECK (pairing_code_expires_at LIKE '____-__-__T__:__:__%Z'),
    created_at TEXT NOT NULL CHECK (created_at LIKE '____-__-__T__:__:__%Z'),
    updated_at TEXT NOT NULL CHECK (updated_at LIKE '____-__-__T__:__:__%Z')
) STRICT;

-- Table #44: Discovered & Paired LAN Hub Installations (Mutual Auth + Revocation)
CREATE TABLE xbox_lan_peers (
    installation_id TEXT PRIMARY KEY NOT NULL,
    display_name TEXT NOT NULL,
    identity_fingerprint TEXT NOT NULL,
    last_ip TEXT NOT NULL,
    lan_http_port INTEGER NOT NULL CHECK (lan_http_port BETWEEN 1 AND 65535),
    system_link_port INTEGER NOT NULL DEFAULT 3074 CHECK (system_link_port BETWEEN 1 AND 65535),
    active_profile_xuid TEXT NOT NULL DEFAULT '',
    active_gamertag TEXT NOT NULL DEFAULT '',
    active_gamerscore INTEGER NOT NULL DEFAULT 0 CHECK (active_gamerscore >= 0),
    presence_state TEXT NOT NULL DEFAULT 'offline' CHECK (
        presence_state IN ('online', 'offline', 'playing', 'in_dashboard', 'away')
    ),
    current_title_id_hex TEXT,
    current_game_title TEXT NOT NULL DEFAULT '',
    trust_status TEXT NOT NULL DEFAULT 'discovered' CHECK (
        trust_status IN ('discovered', 'pairing_pending_in', 'pairing_pending_out', 'paired', 'revoked')
    ),
    shared_secret_hex TEXT,
    inbound_token_hash TEXT,
    outbound_session_token TEXT,
    session_token_expires_at TEXT CHECK (
        session_token_expires_at IS NULL OR session_token_expires_at LIKE '____-__-__T__:__:__%Z'
    ),
    pending_pairing_nonce TEXT,
    is_online INTEGER NOT NULL DEFAULT 0 CHECK (is_online IN (0, 1)),
    last_seen_at TEXT NOT NULL CHECK (last_seen_at LIKE '____-__-__T__:__:__%Z'),
    paired_at TEXT CHECK (paired_at IS NULL OR paired_at LIKE '____-__-__T__:__:__%Z'),
    revoked_at TEXT CHECK (revoked_at IS NULL OR revoked_at LIKE '____-__-__T__:__:__%Z'),
    created_at TEXT NOT NULL CHECK (created_at LIKE '____-__-__T__:__:__%Z'),
    updated_at TEXT NOT NULL CHECK (updated_at LIKE '____-__-__T__:__:__%Z')
) STRICT;

-- Table #45: Anti-Replay Nonce Registry for Signed Peer-to-Peer LAN Requests
CREATE TABLE xbox_lan_sync_nonces (
    peer_installation_id TEXT NOT NULL REFERENCES xbox_lan_peers(installation_id) ON DELETE CASCADE,
    nonce TEXT NOT NULL,
    received_at TEXT NOT NULL CHECK (received_at LIKE '____-__-__T__:__:__%Z'),
    PRIMARY KEY (peer_installation_id, nonce)
) STRICT;

-- Table #46: Cross-Installation Friend Requests Between Independent Hub Databases
CREATE TABLE xbox_lan_remote_friend_requests (
    id TEXT PRIMARY KEY NOT NULL,
    direction TEXT NOT NULL CHECK (direction IN ('incoming', 'outgoing')),
    local_profile_id TEXT NOT NULL REFERENCES xbox_live_profiles(id) ON DELETE CASCADE,
    peer_installation_id TEXT NOT NULL REFERENCES xbox_lan_peers(installation_id) ON DELETE CASCADE,
    remote_xuid TEXT NOT NULL CHECK (length(remote_xuid) = 16 AND remote_xuid != '0000000000000000'),
    remote_gamertag TEXT NOT NULL,
    remote_gamerscore INTEGER NOT NULL DEFAULT 0 CHECK (remote_gamerscore >= 0),
    message TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'pending' CHECK (
        status IN ('pending', 'accepted', 'declined', 'cancelled')
    ),
    created_at TEXT NOT NULL CHECK (created_at LIKE '____-__-__T__:__:__%Z'),
    responded_at TEXT CHECK (responded_at IS NULL OR responded_at LIKE '____-__-__T__:__:__%Z'),
    updated_at TEXT NOT NULL CHECK (updated_at LIKE '____-__-__T__:__:__%Z'),
    UNIQUE(local_profile_id, peer_installation_id, remote_xuid)
) STRICT;

-- Table #47: Cross-Installation Synced Messages (Canonical UUID Dedup Across Independent DBs)
CREATE TABLE xbox_lan_remote_messages (
    id TEXT PRIMARY KEY NOT NULL,
    local_profile_id TEXT NOT NULL REFERENCES xbox_live_profiles(id) ON DELETE CASCADE,
    peer_installation_id TEXT NOT NULL REFERENCES xbox_lan_peers(installation_id) ON DELETE CASCADE,
    direction TEXT NOT NULL CHECK (direction IN ('incoming', 'outgoing')),
    sender_xuid TEXT NOT NULL,
    sender_gamertag TEXT NOT NULL,
    recipient_xuid TEXT NOT NULL,
    recipient_gamertag TEXT NOT NULL,
    subject TEXT NOT NULL DEFAULT '',
    body TEXT NOT NULL,
    message_type TEXT NOT NULL DEFAULT 'text' CHECK (
        message_type IN ('text', 'game_invite', 'party_invite', 'system')
    ),
    is_read INTEGER NOT NULL DEFAULT 0 CHECK (is_read IN (0, 1)),
    sent_at TEXT NOT NULL CHECK (sent_at LIKE '____-__-__T__:__:__%Z'),
    synced_at TEXT NOT NULL CHECK (synced_at LIKE '____-__-__T__:__:__%Z')
) STRICT;

-- Table #48: Cross-Installation LAN & System Link Multiplayer Sessions
CREATE TABLE xbox_lan_sessions (
    id TEXT PRIMARY KEY NOT NULL,
    host_installation_id TEXT NOT NULL,
    host_xuid TEXT NOT NULL,
    host_gamertag TEXT NOT NULL,
    title_id_hex TEXT,
    game_title TEXT NOT NULL,
    session_mode TEXT NOT NULL DEFAULT 'system_link_lan' CHECK (
        session_mode IN ('lan_party', 'system_link_lan')
    ),
    status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'in_game', 'closed')),
    max_players INTEGER NOT NULL DEFAULT 8 CHECK (max_players BETWEEN 2 AND 16),
    join_code TEXT NOT NULL,
    host_lan_ip TEXT NOT NULL DEFAULT '',
    system_link_port INTEGER NOT NULL DEFAULT 3074 CHECK (system_link_port BETWEEN 1 AND 65535),
    xnkid_hex TEXT NOT NULL DEFAULT '',
    xnkey_hex TEXT NOT NULL DEFAULT '',
    qos_payload_hex TEXT NOT NULL DEFAULT '',
    participants_json TEXT NOT NULL DEFAULT '[]',
    last_heartbeat_at TEXT NOT NULL CHECK (last_heartbeat_at LIKE '____-__-__T__:__:__%Z'),
    created_at TEXT NOT NULL CHECK (created_at LIKE '____-__-__T__:__:__%Z'),
    updated_at TEXT NOT NULL CHECK (updated_at LIKE '____-__-__T__:__:__%Z')
) STRICT;

-- Table #49: Cross-Installation Session Invites
CREATE TABLE xbox_lan_session_invites (
    id TEXT PRIMARY KEY NOT NULL,
    session_id TEXT NOT NULL REFERENCES xbox_lan_sessions(id) ON DELETE CASCADE,
    direction TEXT NOT NULL CHECK (direction IN ('incoming', 'outgoing')),
    local_profile_id TEXT NOT NULL REFERENCES xbox_live_profiles(id) ON DELETE CASCADE,
    peer_installation_id TEXT NOT NULL REFERENCES xbox_lan_peers(installation_id) ON DELETE CASCADE,
    sender_xuid TEXT NOT NULL,
    sender_gamertag TEXT NOT NULL,
    recipient_xuid TEXT NOT NULL,
    recipient_gamertag TEXT NOT NULL,
    title_id_hex TEXT,
    game_title TEXT NOT NULL,
    join_code TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending' CHECK (
        status IN ('pending', 'accepted', 'declined', 'expired')
    ),
    created_at TEXT NOT NULL CHECK (created_at LIKE '____-__-__T__:__:__%Z'),
    responded_at TEXT CHECK (responded_at IS NULL OR responded_at LIKE '____-__-__T__:__:__%Z')
) STRICT;

-- Indexes for fast LAN peer, social, and System Link lookups
CREATE INDEX IF NOT EXISTS idx_xbox_lan_peers_trust
    ON xbox_lan_peers(trust_status, is_online DESC, last_seen_at DESC);
CREATE INDEX IF NOT EXISTS idx_xbox_lan_nonces_time
    ON xbox_lan_sync_nonces(received_at);
CREATE INDEX IF NOT EXISTS idx_xbox_lan_friend_reqs_local
    ON xbox_lan_remote_friend_requests(local_profile_id, status, updated_at DESC);
CREATE INDEX IF NOT EXISTS idx_xbox_lan_messages_local
    ON xbox_lan_remote_messages(local_profile_id, sent_at DESC);
CREATE INDEX IF NOT EXISTS idx_xbox_lan_sessions_status
    ON xbox_lan_sessions(status, updated_at DESC);
CREATE INDEX IF NOT EXISTS idx_xbox_lan_invites_local
    ON xbox_lan_session_invites(local_profile_id, status, created_at DESC);

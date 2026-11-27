use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::domain::error::DomainError;

pub const DEFAULT_LAN_HTTP_PORT: u16 = 36091;
pub const DEFAULT_LAN_DISCOVERY_PORT: u16 = 36092;
pub const DEFAULT_SYSTEM_LINK_PORT: u16 = 3074;
pub const LAN_MULTICAST_GROUP: &str = "239.255.36.92";
pub const LAN_REPLAY_WINDOW_SECS: i64 = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LanTrustStatus {
    Discovered,
    PairingPendingIn,
    PairingPendingOut,
    Paired,
    Revoked,
}

impl LanTrustStatus {
    pub fn as_db_str(self) -> &'static str {
        match self {
            Self::Discovered => "discovered",
            Self::PairingPendingIn => "pairing_pending_in",
            Self::PairingPendingOut => "pairing_pending_out",
            Self::Paired => "paired",
            Self::Revoked => "revoked",
        }
    }

    pub fn from_db_str(s: &str) -> Result<Self, DomainError> {
        match s {
            "discovered" => Ok(Self::Discovered),
            "pairing_pending_in" => Ok(Self::PairingPendingIn),
            "pairing_pending_out" => Ok(Self::PairingPendingOut),
            "paired" => Ok(Self::Paired),
            "revoked" => Ok(Self::Revoked),
            other => Err(DomainError::Validation(format!(
                "invalid lan trust_status '{other}'"
            ))),
        }
    }
}

/// Cryptographic identity for this Universal Console Hub installation.
/// Strictly separated from individual Xbox 360 player profiles (`xbox_live_profiles`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LanInstallationIdentity {
    pub installation_id: String,
    pub display_name: String,
    pub identity_fingerprint: String,
    pub lan_enabled: bool,
    pub lan_http_port: u16,
    pub discovery_port: u16,
    pub system_link_port: u16,
    pub pairing_code: String,
    pub pairing_code_expires_at: String,
    pub local_lan_ip: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LanPeerRecord {
    pub installation_id: String,
    pub display_name: String,
    pub identity_fingerprint: String,
    pub last_ip: String,
    pub lan_http_port: u16,
    pub system_link_port: u16,
    pub active_profile_xuid: String,
    pub active_gamertag: String,
    pub active_gamerscore: i64,
    pub presence_state: String,
    pub current_title_id_hex: Option<String>,
    pub current_game_title: String,
    pub trust_status: LanTrustStatus,
    pub is_online: bool,
    pub last_seen_at: String,
    pub paired_at: Option<String>,
    pub revoked_at: Option<String>,
    pub session_token_expires_at: Option<String>,
}

/// Secret credentials for a paired peer — strictly server-side, NEVER serialized to UI/IPC/logs.
#[derive(Debug, Clone)]
pub struct LanPeerAuthMaterial {
    pub peer: LanPeerRecord,
    pub shared_secret_hex: Option<String>,
    pub inbound_token_hash: Option<String>,
    pub outbound_session_token: Option<String>,
    pub pending_pairing_nonce: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LanRemoteFriendRequestRecord {
    pub id: String,
    pub direction: String,
    pub local_profile_id: String,
    pub peer_installation_id: String,
    pub peer_display_name: String,
    pub remote_xuid: String,
    pub remote_gamertag: String,
    pub remote_gamerscore: i64,
    pub message: String,
    pub status: String,
    pub created_at: String,
    pub responded_at: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LanRemoteMessageRecord {
    pub id: String,
    pub local_profile_id: String,
    pub peer_installation_id: String,
    pub direction: String,
    pub sender_xuid: String,
    pub sender_gamertag: String,
    pub recipient_xuid: String,
    pub recipient_gamertag: String,
    pub subject: String,
    pub body: String,
    pub message_type: String,
    pub is_read: bool,
    pub sent_at: String,
    pub synced_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LanSessionParticipant {
    pub installation_id: String,
    pub xuid: String,
    pub gamertag: String,
    pub joined_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LanSessionRecord {
    pub id: String,
    pub host_installation_id: String,
    pub host_xuid: String,
    pub host_gamertag: String,
    pub title_id_hex: Option<String>,
    pub game_title: String,
    pub session_mode: String,
    pub status: String,
    pub max_players: i64,
    pub join_code: String,
    pub host_lan_ip: String,
    pub system_link_port: u16,
    pub xnkid_hex: String,
    pub xnkey_hex: String,
    pub qos_payload_hex: String,
    pub participants: Vec<LanSessionParticipant>,
    pub last_heartbeat_at: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LanSessionInviteRecord {
    pub id: String,
    pub session_id: String,
    pub direction: String,
    pub local_profile_id: String,
    pub peer_installation_id: String,
    pub sender_xuid: String,
    pub sender_gamertag: String,
    pub recipient_xuid: String,
    pub recipient_gamertag: String,
    pub title_id_hex: Option<String>,
    pub game_title: String,
    pub join_code: String,
    pub status: String,
    pub created_at: String,
    pub responded_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemLinkPeerEndpoint {
    pub installation_id: String,
    pub display_name: String,
    pub lan_ip: String,
    pub system_link_port: u16,
    pub virtual_ipv4: String,
    pub mac_hex: String,
    pub active_xuid: String,
    pub active_gamertag: String,
    pub current_title_id_hex: Option<String>,
    pub current_game_title: String,
    pub is_online: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XboxLanNetworkOverviewDto {
    pub identity: LanInstallationIdentity,
    pub lan_server_running: bool,
    pub discovery_running: bool,
    pub peers: Vec<LanPeerRecord>,
    pub remote_friend_requests: Vec<LanRemoteFriendRequestRecord>,
    pub remote_messages: Vec<LanRemoteMessageRecord>,
    pub lan_sessions: Vec<LanSessionRecord>,
    pub session_invites: Vec<LanSessionInviteRecord>,
    pub system_link_peers: Vec<SystemLinkPeerEndpoint>,
}

/// Pure RFC 2104 HMAC-SHA256 implemented over `sha2::Sha256` (zero external dependencies).
pub fn hmac_sha256_hex(key: &[u8], message: &[u8]) -> String {
    const BLOCK_SIZE: usize = 64;
    let mut normalized_key = [0u8; BLOCK_SIZE];
    if key.len() > BLOCK_SIZE {
        let mut hasher = Sha256::new();
        hasher.update(key);
        let digest = hasher.finalize();
        normalized_key[..32].copy_from_slice(&digest);
    } else {
        normalized_key[..key.len()].copy_from_slice(key);
    }

    let mut ipad = [0x36u8; BLOCK_SIZE];
    let mut opad = [0x5cu8; BLOCK_SIZE];
    for i in 0..BLOCK_SIZE {
        ipad[i] ^= normalized_key[i];
        opad[i] ^= normalized_key[i];
    }

    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(message);
    let inner_hash = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_hash);
    let final_hash = outer.finalize();
    bytes_to_hex(&final_hash)
}

pub fn sha256_bytes_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    bytes_to_hex(&hasher.finalize())
}

pub fn bytes_to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Constant-time equality comparison to prevent timing side-channels on HMAC/token checks.
pub fn constant_time_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (&x, &y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Canonical signing payload for peer-to-peer LAN requests.
pub fn sign_lan_request(
    shared_secret_hex: &str,
    method: &str,
    path: &str,
    timestamp_unix: i64,
    nonce: &str,
    body: &[u8],
) -> String {
    let body_hash = sha256_bytes_hex(body);
    let canonical = format!(
        "{}\n{}\n{}\n{}\n{}",
        method.to_ascii_uppercase(),
        path,
        timestamp_unix,
        nonce,
        body_hash
    );
    hmac_sha256_hex(shared_secret_hex.as_bytes(), canonical.as_bytes())
}

/// Derives a deterministic, symmetric 256-bit pair secret from pairing code + sorted installation IDs + nonces.
pub fn derive_pair_shared_secret(
    pairing_code: &str,
    id_a: &str,
    id_b: &str,
    nonce_a: &str,
    nonce_b: &str,
) -> String {
    let (first_id, second_id, first_n, second_n) = if id_a <= id_b {
        (id_a, id_b, nonce_a, nonce_b)
    } else {
        (id_b, id_a, nonce_b, nonce_a)
    };
    let material = format!("uch-lan-pair-v1|{pairing_code}|{first_id}|{second_id}|{first_n}|{second_n}");
    sha256_bytes_hex(material.as_bytes())
}

/// Derives a collision-resistant locally-administered 6-byte MAC (`02:xx:xx:xx:xx:xx`) and virtual `10.36.x.y` IPv4
/// from an installation ID so even two instances on the same PC have distinct Xbox 360 XNADDR identities.
pub fn derive_system_link_identity(installation_id: &str) -> (String, String) {
    let mut hasher = Sha256::new();
    hasher.update(b"uch-systemlink-v1:");
    hasher.update(installation_id.as_bytes());
    let d = hasher.finalize();
    let mac = format!(
        "{:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}",
        (d[0] & 0xFE) | 0x02,
        d[1],
        d[2],
        d[3],
        d[4],
        d[5]
    );
    let oct3 = if d[6] == 0 { 1 } else { d[6] };
    let oct4 = match d[7] {
        0 => 2,
        255 => 254,
        v => v,
    };
    let vip = format!("10.36.{oct3}.{oct4}");
    (vip, mac)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hmac_sha256_matches_rfc4231_test_vector_2() {
        // RFC 4231 Test Case 2: key = "Jefe", data = "what do ya want for nothing?"
        let tag = hmac_sha256_hex(b"Jefe", b"what do ya want for nothing?");
        assert_eq!(
            tag,
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[test]
    fn pair_secret_derivation_is_symmetric_and_constant_time_verifies() {
        let s1 = derive_pair_shared_secret("482910", "inst-alpha", "inst-beta", "n1", "n2");
        let s2 = derive_pair_shared_secret("482910", "inst-beta", "inst-alpha", "n2", "n1");
        assert_eq!(s1, s2);
        let sig_a = sign_lan_request(&s1, "POST", "/api/v1/lan/sync/message", 1_700_000_000, "abc", b"{}");
        let sig_b = sign_lan_request(&s2, "POST", "/api/v1/lan/sync/message", 1_700_000_000, "abc", b"{}");
        assert!(constant_time_eq(&sig_a, &sig_b));
        assert!(!constant_time_eq(&sig_a, "0000"));
    }

    #[test]
    fn system_link_identity_is_deterministic_and_distinct() {
        let (ip1, mac1) = derive_system_link_identity("hub-pc-a");
        let (ip2, mac2) = derive_system_link_identity("hub-pc-b");
        assert_ne!(ip1, ip2);
        assert_ne!(mac1, mac2);
        assert!(ip1.starts_with("10.36."));
    }
}

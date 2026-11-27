# ADR 0008 — Phase 5: Universal Xbox Live LAN Network & Xenia System Link Multiplayer Infrastructure

- **Status**: Accepted
- **Date**: 2026-11-27
- **Extends**: [ADR 0007 — Phase 4 Native Xbox Guide Integration](./0007-native-xbox-guide-phase4-integration.md)

## 1. Context

Phase 4 established an authenticated in-console Universal Xbox Live ecosystem inside Retail Xbox 360 Dashboard (`dash.xex`) and Xbox Guide (`hud.xex`), but every profile, friendship, message, presence record, and session remained isolated inside a single local Universal Console Hub SQLite database. Phase 5 expands the architecture into a **decentralized multi-PC LAN Xbox 360 network** where two or more independent Universal Console Hub installations (each with its own isolated SQLite database, profile, and Xenia instance) discover each other over LAN, pair cryptographically, synchronize social/presence/session state natively inside the Xbox 360 Guide, and expose a real Winsock2-backed XNet + System Link UDP/VDP transport inside Xenia — with **zero official Microsoft Xbox Live contact** and **zero shared databases**.

## 2. Architectural Decisions

### 2.1 SQLite Schema Migration v7 (`42 -> 49 STRICT` tables)
Added `src-tauri/src/infrastructure/db/sql/0007_xbox_lan_network.sql` (`LATEST_SCHEMA_VERSION = 7`) with 7 `STRICT` tables preserving full backward compatibility with v6:
1. `xbox_lan_identity` — persistent `installation_id`, `display_name`, rotating 6-digit `pairing_code`, `lan_http_port` (`36091`), `discovery_udp_port` (`36092`), `system_link_udp_port` (`3074`), and deterministic `local_mac_hex` (`02:36:xx:xx:xx:xx`).
2. `xbox_lan_peers` — discovered, paired, or revoked remote Hubs with `shared_secret_hex`, `session_token`, `token_expires_at`, last known LAN IP, System Link port, remote Gamertag/XUID, live presence, and current title.
3. `xbox_lan_sync_nonces` — replay-protection ledger indexed by `(peer_installation_id, nonce)` so replayed signed requests are rejected with `409 Conflict`.
4. `xbox_lan_remote_friend_requests` — incoming and outgoing cross-Hub friend requests with remote identity metadata and status transitions.
5. `xbox_lan_remote_messages` — cross-Hub direct messages persisted locally and merged into `/api/v1/console/messages`.
6. `xbox_lan_sessions` — local and remote LAN / System Link sessions (host XUID, Gamertag, LAN IP, System Link UDP port, `xnkid_hex`, `xnkey_hex`, join code, participant roster, and heartbeat expiry).
7. `xbox_lan_session_invites` — cross-Hub game session invites with accept/decline workflow and native `XNotifyQueueUI` delivery.

### 2.2 Clean Hexagonal Boundary (`XboxLanBridge` Port)
To prevent circular coupling between `infrastructure::system::xbox_live_http_server` and `application::xbox_lan_service`, `xbox_live_http_server.rs` defines a trait port `pub trait XboxLanBridge: Send + Sync` implemented by `XboxLanService`. All `/api/v1/console/*` routes remain strictly loopback-only (`127.0.0.1`) for Xenia while seamlessly merging remote LAN friends, requests, messages, sessions, invites, notifications, and System Link peer lists.

### 2.3 Dedicated LAN Transport & Cryptographic Security
- **UDP Discovery (`239.255.36.92:36092` multicast + `255.255.255.255` broadcast + same-PC localhost fallback)**: Announces non-sensitive discovery beacons (`installationId`, `displayName`, `lanHttpPort`, `systemLinkUdpPort`, `activeGamertag`, `activeXuid`, `presenceState`) using `SO_REUSEADDR` so multiple instances can coexist cleanly on the same host during testing and across separate PCs on real LANs.
- **Dedicated LAN Peer HTTP/1.1 Server (`0.0.0.0:36091`)**: Physically separated from the loopback console bridge (`127.0.0.1:36090`). Exposes `/api/v1/lan/{health,pair/request,pair/revoke,sync/*}`.
- **6-Digit PIN Mutual Pairing + 4-Factor Request Authentication**:
  - Pairing requires the target Hub's live 6-digit PIN (`pairingCode`), rejecting invalid PINs with `400 Bad Request`.
  - On valid PIN, both Hubs derive a shared 256-bit secret via HMAC-SHA256 (`derive_pair_shared_secret`) and issue expiring `X-UCH-Session-Token` credentials.
  - Every `/api/v1/lan/sync/*` and `/api/v1/lan/pair/revoke` request is verified against **four factors**: (1) `X-UCH-Peer-Id` paired trust status, (2) valid unexpired `X-UCH-Session-Token`, (3) `X-UCH-Timestamp` within ±120s skew window + unique `X-UCH-Nonce` (`409 Conflict` on replay), and (4) constant-time RFC 2104 HMAC-SHA256 signature (`X-UCH-Signature`) over `METHOD\nPATH\nTIMESTAMP\nNONCE\nSHA256(BODY)`.
- **Multi-Instance Isolation Overrides**: Environment variables `UCH_DATA_DIR`, `UCH_HTTP_PORT`, `UCH_LAN_PORT`, `UCH_DISCOVERY_PORT`, `UCH_SYSTEM_LINK_PORT`, and `UCH_HUB_NAME` allow running multiple independent Hub + Xenia stacks on one machine without ever sharing a database or mutating user data.

### 2.4 Real XNet + System Link Engine in Xenia (`uch_xnet_lan.{h,cc}`)
- **LLE + HLE Dual Coverage**: Under Retail Metro 17559 with `lle_xam = "SYS:\\xam.xex"`, games resolve `NetDll_*` imports against LLE `xam.xex` rather than HLE `xam_net.cc`. `uch_live_bridge.cc` now arms up to 58 `NetDll_*` hooks (`HookKind::kXNetLanDispatch`, `kMaxHookSlots = 512`) on game modules when `--uch_xnet_lan_enabled=true`, while `xam_net.cc` and `xsocket.cc` also delegate to `uch_xnet_lan` for HLE fallback and fix big-endian IPv4/port handling in `XSocket::SendTo`.
- **Real LAN Addressing & Port Virtualization**:
  - `XNetStartup` queries local LAN IPv4, parses the Hub's colon-separated `localMacHex` (`02:36:xx:xx:xx:xx`) into the 6-byte `XNADDR::abEnet` MAC, and spawns a real Winsock2 UDP QoS responder on `sl_port + 100`.
  - Virtualizes Xbox 360 logical System Link ports (`3074` / `1000` / `XNetSetSystemLinkPort`) onto the host OS port (`--uch_xnet_system_link_port`, default `3074`, configurable per instance e.g. `30750` / `30751`), translating outbound broadcasts into unicast + LAN broadcast fan-out toward all paired peers' actual `(lastIp, systemLinkUdpPort)` endpoints returned by `/api/v1/console/systemlink/peers`.
  - Implements CSPRNG `XNetCreateKey`, `XNetRegisterKey`/`UnregisterKey`, virtual `10.36.x.y` NAT mapping (`XNetXnAddrToInAddr`/`XNetInAddrToXnAddr`/`XNetInAddrToString`), `XNetConnect`/`GetConnectStatus`, real UDP `XNetQosListen`/`XNetQosLookup`/`XNetQosRelease`, and full Winsock2 UDP/VDP/TCP socket table (`socket`, `bind`, `sendto`, `WSASendTo`, `recvfrom`, `WSARecvFrom`, `select`, `WSAEventSelect`, `ioctlsocket`, `setsockopt`).
- **Critical Retail 17559 `XNetGetTitleXnAddr` Flag Separation**:
  - Live testing revealed that returning `XNET_GET_XNADDR_ONLINE | XNET_GET_XNADDR_DNS | XNET_GET_XNADDR_GATEWAY` while on the Metro Dashboard (`0xFFFE07D1`) causes retail `signin.xex` to attempt automatic Microsoft Xbox Live logon and display `"Your console can't connect to Xbox Live"` / `Status Code: d000000f`.
  - `HleXNetGetTitleXnAddr` therefore returns pure LAN `XNET_GET_XNADDR_ETHERNET | XNET_GET_XNADDR_STATIC` on Dashboard (`0xFFFE07D1`) and full `ETHERNET | STATIC | GATEWAY | DNS | ONLINE` inside games.

### 2.5 Native Xbox 360 Guide LAN Blades & Presence Fix
- **`Join Xbox Live` Clean Handoff**: Retail 17559 `hud.xex` triggers `XamShowLiveUpsellUIEx` / `XamUserLogon` when selecting `Join Xbox Live`. Hooking both on `hud` cleanly dismisses the Guide's `0x5` System UI lock and opens the authenticated `Universal Xbox Live - Conectado` portal with zero Microsoft contact and zero `d000000f`.
- **In-Console LAN Management**: Added `RunLanNetworkBlade` (`Rede LAN & Pareamento` with live PIN display, paired/discovered peers, virtual keyboard PIN entry, PIN rotation, and peer revocation) and upgraded `RunSessionsBlade` (`Sessoes & Convites` with cross-Hub invite Accept/Decline and LAN System Link session Create/Join/Leave/Invite).
- **`g_in_game` Presence Preservation**: Fixed `StartBackgroundBridge` so booting a game directly never overwrites `"playing"` (`titleIdHex`/`titleName`) with `"in_dashboard"` when `hud.xex` initializes in the background.

## 3. Consequences & Honest Scope Boundaries

- Two or more independent Hub instances discover each other on LAN, authenticate via PIN + HMAC-SHA256 + anti-replay nonces, and synchronize friends, messages, presence, sessions, invites, and native `XNotifyQueueUI` toasts directly inside Retail Xbox 360 Dashboard & Guide.
- Two simultaneous `xenia_canary.exe` processes run cleanly with distinct MAC addresses, distinct virtualized System Link/QoS UDP ports, 70 armed LLE `xam.xex` hooks each, and live cross-Hub `playing` presence synchronization.
- **Honest Physical & Title Boundary**: End-to-end validation in this single-PC development environment confirmed automated Rust/Vitest/Playwright suites and two-process same-machine live runs (`2x universal-console-hub.exe` + `2x xenia_canary.exe` with `Minecraft_Xbox360_584111F7.iso`). A live match between **two separate physical PCs** running a classic **System Link lobby title** (e.g. Halo 3, Call of Duty, Gears of War) requires a second physical machine on the same LAN and a user-supplied System Link game title (Minecraft Xbox 360 Edition is an XBLA title relying on Xbox Live `XSession*` matchmaking rather than classic System Link lobby browsing).

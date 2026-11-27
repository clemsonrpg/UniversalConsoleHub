# ADR 0009 — Phase 5.1: Retail 17559 Xbox Guide Online State Unification & System Link XNet Hardening

- **Status**: Accepted
- **Date**: 2026-11-27
- **Extends**: [ADR 0008 — Phase 5 Universal Xbox Live LAN Network & System Link](./0008-universal-xbox-live-lan-and-system-link.md)

## 1. Context

After Phase 5 (`dc0cddb`), the independent Universal Xbox Live Portal opened cleanly from the Xbox Guide without `Status Code: d000000f`, and Hub-to-Hub LAN discovery/pairing/sync worked between independent Hub instances. However, two high-priority gaps remained:

1. **Xbox Guide (`hud.xex`) Online Recognition**: Retail 17559 `hud.xex` still rendered the disconnected menu (`Xbox Home` / `Join Xbox Live` / `Open Tray`) even when the Universal Console Hub profile was authenticated and connected to the independent network.
2. **XNet / System Link Real-World Edge Cases & Observability**: Static audit of `uch_xnet_lan.cc` revealed 5 concrete bugs that would break real System Link lobby discovery, QoS probing, or event-driven Winsock2 loops in games (`FillGuestFromAddr`, `HleXNetQosLookup`, `NetDll_getsockname`, `NetDll_WSAWaitForMultipleEvents` + missing `WSAEnumNetworkEvents`, and same-host dual-instance broadcast fan-out), plus a need for structured packet telemetry.

## 2. Root-Cause Diagnosis of Retail 17559 `hud.xex`

Instrumented live traces (`--uch_live_trace_hud=true`, `[UCH-HUD-TRACE]`) against Retail 17559 `hud.xex` proved the exact gate governing the connected Guide layout (`0x913EA594..0x913EA78C`):

1. `XamUserGetXUID(0, mask=3)` (`1 | 2`, offline or online XUID) -> returns local XUID `E030000077AD8650` (`S_OK`).
2. `XamUserGetSigninState(0)` -> expects **`2`** (`eXUserSigninState_SignedInToLive`).
3. `XamUserGetXUID(0, mask=4)` -> checks **Guest/Sponsor XUID** (`0x4 = XUID_TYPE_GUEST`). It **must** remain `0x80070525` (`E_NO_SUCH_USER`) for non-guest profiles; returning `S_OK` for `mask=4` causes `hud.xex` to classify user 0 as a Guest and lock the Xbox Guide with *"Sign in with your own profile to enable the Xbox Guide"*. Online XUID (`00090000...`) is supplied strictly when `mask == 2` (`XUID_TYPE_ONLINE`) or `XamUserGetSigninInfo` with `ONLINE_XUID_ONLY`.
4. `XMsgInProcessCall(0xFC /* XLiveBase */, 0x00058003 /* XLiveBaseLogonGetHR */, 0, 0)` -> previously returned `0x80151000` (`XONLINE_E_LOGON_NO_NETWORK_CONNECTION`); returning **`0x001510F0`** (`XONLINE_S_LOGON_CONNECTION_ESTABLISHED`) unlocks the full online Retail 17559 Guide (`Friends`, `Party`, `Messages`, `Beacons & Activity`, `Chat`).
5. `XamUserIsOnlineEnabled(0)` -> expects **`1`**.

**Critical Module-Isolation Finding**: Exposing `XLiveBaseLogonGetHR = 0x001510F0` to `Xam.Community.xex` or `dash.xex` triggers background Microsoft Xbox Live community fetches that fail with `Status Code: d000000f`. Online Guide hooks are therefore strictly scoped to `IsHudSystemModule` (`hud` / `hud.xex`) plus game modules (`is_game`), while `dash.xex`, `Xam.Community.xex`, `gamerprofile.xex`, and `signin.xex` keep their UI blade and Microsoft-blocking hooks without receiving `0x001510F0`.

## 3. Architectural Decisions

### 3.1 Single Source of Truth for Connection State (Hub + Xenia)
- **Rust Hub (`src-tauri/src/domain/xbox_lan.rs` + `xbox_live_http_server.rs`)**:
  - Added canonical `XboxLiveConnectionState` struct (`hubAvailable`, `profileSelected`, `profileId`, `gamertag`, `xuid`, `onlineXuid`, `authState`, `authVerified`, `isConnectedToUniversalLive`, `isOffline`, `virtualGoldActive`, `presenceState`, `lanModeActive`, `lanPeersDiscoveredCount`, `lanPeersPairedCount`, `friendsOnlineCount`, `socialServiceState`, `sessionsServiceState`, `achievementsServiceState`, `gameConnectionState`, `activeTitleIdHex`, `activeTitleName`, `statusReason`, `updatedAt`).
  - Added deterministic independent `derive_independent_online_xuid(local_xuid)` generating `00090000XXXXXXXX` via SHA-256 (zero Microsoft XUIDs, zero Xbox Live dependency).
  - Exposed loopback `GET /api/v1/console/connection-state` and embedded `connectionState` + `profile.onlineXuid` inside `GET /api/v1/console/bootstrap`.
  - Enabled `--uch_live_guide_online_mode=true` by default in `LiveSessionOrchestrator` and Xenia `kernel_flags.cc`.
- **Xenia Bridge (`uch_live_bridge.{h,cc}`, `xam_user.cc`, `xlivebase_app.cc`)**:
  - Added centralized `UchConnectionState` snapshot (`GetConnectionStateSnapshot`, `IsOnlineForGuide`, `IsOnlineForGames`, `GetActiveOnlineXuid`, `GetActiveLocalXuid`) with atomic state transition logging (`ConnectionState [<trigger>]`).
  - Unified both **LLE `xam.xex` hooks** (`XamUserGetSigninState`, `XamUserIsOnlineEnabled`, `XamUserGetXUID`, `XamUserGetIndexFromXUID`, `XamUserGetSigninInfo`, `XMsgInProcessCall`) and **HLE fallbacks** (`xam_user.cc`, `xlivebase_app.cc`) onto the same connection state.
  - Added sign-out debouncing in `kGetSigninState` (`>= 1500ms` window + streak guard) to prevent cross-module transient `0` reads during sign-in from flapping state or duplicating the welcome toast.
  - Mid-session Hub disconnect immediately flips `UchConnectionState` to offline (Guide cleanly reverts to `Join Xbox Live`, zero crash); Hub restart automatically reconnects, fires native toast `Universal Xbox Live reconectado`, and restores the connected Guide (`Friends`, `Party`, `Messages`, `Beacons & Activity`, `Chat`).

### 3.2 Five XNet / System Link Fixes & Wire Telemetry (`uch_xnet_lan.cc` + Hub)
1. **`FillGuestFromAddr`**: Also resolves `hub_peers` (including loopback `127.0.0.1` for same-host dual-instance runs) so initial System Link broadcasts arriving prior to `XNetXnAddrToInAddr` restore real LAN IPv4 and logical System Link port (`3074`/`1000`).
2. **`HleXNetQosLookup`**: Resolves both `cxna` (via `ab_enet` MAC lookup in `hub_peers`) and `cina` (virtual `10.36.x.y` via `virt_to_nat` / `hub_peers`, translating same-host different-port peers to `127.0.0.1`).
3. **`NetDll_getsockname`**: Queries `::getsockname` on implicitly bound UDP sockets and reverse-maps host OS port to guest logical port.
4. **`NetDll_WSAWaitForMultipleEvents` + `NetDll_WSAEnumNetworkEvents`**: Actively polls `WSAEventSelect`-bound sockets via non-blocking `::select` in 15ms slices, signals guest `XEvent` objects, and exposes `FD_READ`/`FD_WRITE`/`FD_ACCEPT`/`FD_CONNECT`/`FD_CLOSE` network event masks.
5. **Same-PC Dual-Instance Broadcast Fan-Out + Diagnostic QoS Echo**: `SendDatagramWithSystemLink` fans out broadcasts to distinct OS ports via `127.0.0.1` without dropping peers sharing the host's LAN IPv4; `EnsureQosResponderStarted` echoes `UCHR` for zero-`xnkid` diagnostic QoS probes while preserving strict `xnkid` listener matching for live game sessions.
6. **Structured Telemetry**: Added atomic `XNetTelemetryCounters`, bounded `[UCH-XNet-PKT]` logs (`--uch_xnet_log_packets=true`), and loopback `POST /api/v1/console/systemlink/telemetry` persisting wire summaries into SQLite `xbox_live_network_logs`.

## 4. Verification & Honest Scope Boundaries

- **Automated Verification**: `rustfmt --edition 2021 --check` (modified files), `cargo clippy --all-targets -- -D warnings` (0 warnings), `cargo test` (36 unit + 20 real SQLite/HTTP/LAN integration suites including `phase51_centralized_connection_state_lifecycle_and_systemlink_telemetry`), `tsc --noEmit`, Vitest (`18/18` files, `44/44` tests), Playwright (`8/8` tests), Release Hub build, and Release Xenia D3D12 build (`/WX`, 0 warnings).
- **Live Single-PC Verification (Chronological Captures `phase51_final_00..17.png`)**:
  - Verified Retail 17559 `hud.xex` opens in **ONLINE** state (`Friends`, `Party`, `Messages`, `Beacons & Activity`, `Chat`), selecting `Friends` opens native `Universal Xbox Live - Amigos` showing paired friend `BetaLive360 [online] 350G`, cross-Hub message toast delivers natively, Hub kill cleanly reverts Guide to `Join Xbox Live` without crashing, and Hub restart auto-reconnects with toast `Universal Xbox Live reconectado` and restores the online Guide — with **zero `d000000f`**.
  - Verified two simultaneous live `xenia_canary.exe` processes (`sl_port=30750/30751`, QoS `30850/30851`, distinct MACs, 74 armed LLE hooks each) answering real UDP `UCHQ`/`UCHR` QoS probes (`0.74ms` / `0.76ms` RTT) with `[UCH-XNet-PKT]` logs and cross-Hub `/systemlink/peers` + `/systemlink/telemetry` persistence.
- **Honest Physical & Title Boundary**: This environment has a single Windows PC and `Minecraft_Xbox360_584111F7.iso` (an XBLA title using `XSession*` matchmaking rather than classic System Link lobbies). A playable System Link match across **two separate physical PCs** running a classic System Link game (e.g., *Halo 3*, *Call of Duty*, *Gears of War*, *Borderlands*) remains a physical field-validation step requiring a second PC and a user-supplied System Link title.

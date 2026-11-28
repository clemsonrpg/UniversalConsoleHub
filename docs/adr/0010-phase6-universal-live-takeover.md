# ADR 0010 — Phase 6: Universal Live Takeover for Retail Xbox 360 Metro 17559 Dashboard, Guide & Games

- **Status**: Accepted
- **Date**: 2026-11-28
- **Extends**: [ADR 0009 — Phase 5.1 Retail 17559 Xbox Guide Online State & System Link Hardening](./0009-guide-online-state-and-system-link-hardening.md)

## 1. Context

After Phase 5.1 (`c57cd76`), the Retail 17559 **Xbox Guide (`hud.xex`)** recognized Universal Console Hub's online state natively (`Friends`, `Party`, `Messages`, `Beacons & Activity`, `Chat`), Hub-to-Hub LAN pairing and social sync worked over HMAC-SHA256, and XNet/System Link UDP/VDP + QoS ran in games. However, the **Retail 17559 Metro Dashboard (`dash.xex`)** itself remained visually offline:

- The **Home** tab showed the legacy offline banner *"Connect your Xbox 360 to the Internet to explore games, entertainment, and more"* (`dashhome-offline.xml`).
- The **Social** tab loaded `BuiltIn.Social.Lua.Offline.xzp` (*"You're not connected to Xbox Live"*).
- Tabs such as **Games**, **Movies & TV**, and **Apps** fell back to offline placeholders because `dash.xex` had no local EPIX manifest server, no local `NetDll_XHttp*` implementation matching the Xbox 360 XDK `xhttp.h` ABI, no local `XamVerifyXSignerSignature` acceptance path for loopback manifests, and no unified Universal Live state propagation to `dash.xex`.

The non-negotiable goal of **Phase 6 (Universal Live Takeover)** is to make **Universal Console Hub** the primary network and content backend behind the authentic Retail Metro 17559 Dashboard (`dash.xex`), authentic Xbox Guide (`hud.xex`), and Xbox 360 games — **without** building a fake web/React clone, **without** hacking/hiding offline strings, and with **100% isolation from official Microsoft Xbox Live servers**.

## 2. Reverse-Engineered Retail `dash.xex` 17559 Online EPIX Pipeline

Live instrumentation (`--uch_live_trace_dash=true`) and disassembly of Retail 17559 `dash.xex` (`92000000..92960000`) established the exact end-to-end contract that turns the authentic Metro Dashboard online:

1. **Connectivity & Logon State (`dash.xex`)**:
   - `XamUserGetSigninState(0)` → `2` (`SignedInToLive`) once user 0 signs in locally and the Hub reports `isConnectedToUniversalLive = true`.
   - `XMsgInProcessCall(0xFC, 0x58003)` (`XLiveBaseLogonGetHR`) → `0x001510F0` (`XONLINE_S_LOGON_CONNECTION_ESTABLISHED`).
   - `XNotifyGetNext` translates legacy offline notification `0x001510F1` / `0x80151000` into `0x001510F0` when Universal Live is online, and broadcasts authentic `XN_LIVE_CONNECTIONCHANGED` (`0x02000001`) + `XN_LIVE_LINK_STATE_CHANGED` (`0x02000003`) on online/offline transitions (strictly gated on `g_user0_signed_in.load()` so `XNotifyBroadcast` never deadlocks `hud.xex` `DllMain` during cold boot).
2. **Live Hive Endpoint Discovery (`XamQueryLiveHiveW` / `XamQueryLiveHiveA`)**:
   - `dash.xex` queries `EpixXManUriRoot`, `EpixXManManifestUriPath`, `GameImageAssetUriRoot`, `EpixShallowEnabled`, `EpixFailSafeEnabled`, `EpixPollFrequencyInMinutes`, and `EpixBusyWatchDogInSeconds`.
   - Redirecting these exclusively to `http://127.0.0.1:<hub_port>/api/v1/universal-live/...` makes `dash.xex` request manifests and assets directly from the local Hub instead of `epix.xbox.com` / `download.xbox.com`.
3. **Xbox 360 XDK `NetDll_XHttp*` ABI (18 Exports — Distinct from Windows WinHTTP)**:
   - Disassembly of `dash.xex` (`9288C2E8` et al.) proved that Xbox 360 XDK `xhttp.h` uses distinct constants and structures from desktop WinHTTP:
     - `XHTTP_CALLBACK_STATUS_HEADERS_AVAILABLE = 0x00020000`, `READ_COMPLETE = 0x00080000`, `WRITE_COMPLETE = 0x00100000`, `REQUEST_ERROR = 0x00200000`, `SENDREQUEST_COMPLETE = 0x00400000`.
     - `XHTTP_QUERY_STATUS_CODE = 0xFFFE`, `XHTTP_QUERY_CONTENT_LENGTH = 0x0009` (supporting both 4-byte `u32` and 8-byte `u64` big-endian output buffers), `XHTTP_QUERY_FLAG_SYSTEMTIME = 0x40000000`, and `0x29` (`X-Err`) returning `ERROR_HTTP_HEADER_NOT_FOUND (12150)` on HTTP 200 responses.
     - `URL_COMPONENTS` is 60 bytes (`0x3C`) with `nScheme` at `+0x0C` (`1` = HTTP, `2` = HTTPS) and big-endian `uint16_t nPort` at `+0x18`; both copy-buffer and in-place pointer modes are required in `NetDll_XHttpCrackUrl` / `NetDll_XHttpCrackUrlW` because intercepting `XHttpStartup` leaves `xam.xex`'s internal `XHTTPY` state uninitialized.
4. **Manifest Verification (`XamVerifyXSignerSignature`, Ordinal `0xB4A`)**:
   - After reading `dashhome.xml` and shallow images, `dash.xex` calls `XamVerifyXSignerSignature`. Returning `S_OK` with `*pcbHeaderSize = 0` and a deterministic 20-byte digest strictly for payloads served by the local loopback Hub (`127.0.0.1`) allows unsigned local Universal Live manifests and PNG assets to load natively with **zero proprietary Microsoft signing keys**.
5. **EPIX XML & Shallow-Image Constraints**:
   - `dash.xex`'s XML parser rejects unescaped bare `&` (`ERROR_BAD_FORMAT = 0x8007000B`) and expects `<manifest>` root without an `<?xml ...?>` prolog (matching `dashhome-offline.xml`).
   - `<shallowimg>` URLs must end cleanly in `.png` (no query string) and stay compact (`< 32 KB`) so `dash.xex`'s DDQ image decoder accepts them immediately after reading `Content-Length` (uncompressed 318 KB PNGs are rejected before `ReadData`).
   - Replacing `BuiltIn.Social.Lua.Offline.xzp` with an online `Template4HD.xur` `<channeldef>` (`<description>social</description>`) eliminates the hardcoded offline Social panel cleanly while preserving all 6 Metro tabs (`home`, `social`, `games`, `movies & tv`, `apps`, `settings`).

## 3. Architectural Decisions

### 3.1 Hub Backend — Universal Live EPIX, Dynamic PNG Renderer & Network Isolation Audit
- **`src-tauri/src/infrastructure/system/universal_live_epix.rs`** (new isolated module):
  - Generates real-time EPIX XML manifests (`build_dashhome_manifest_xml`, `build_marketplace_submanifest_xml`, `build_lan_submanifest_xml`) hydrated directly from SQLite v7 (active profile, Gamertag, Gamerscore, Virtual Gold tier, online friends, unread messages, paired LAN peers, active LAN sessions, legal Marketplace catalog count, and Microsoft isolation audit counters).
  - Implements a zero-dependency pure-Rust **RFC 1951 Fixed-Huffman LZ77 RGB PNG encoder** (`420x252` HD Metro tiles compressed from ~318 KB down to ~13–18 KB, well below `< 32 KB`) with a dedicated 68px bottom caption band for `dash.xex`'s native Segoe UI tile captions.
- **`src-tauri/src/infrastructure/system/xbox_live_http_server.rs` & `domain/xbox_lan.rs`**:
  - Added `/api/v1/universal-live/epix/*`, `/api/v1/universal-live/assets/*`, `/api/v1/universal-live/catalog`, `/api/v1/universal-live/proxy/*`, `/api/v1/console/presence/friends`, `/api/v1/console/party`, and `GET/POST /api/v1/console/network-audit`.
  - Extended `XboxLiveConnectionState` with Universal Live Dashboard readiness (`dashboardManifestReady`, `officialMicrosoftLive: false`, `externalServicesBlockedCount`, `redirectedRequestsCount`, `lanConnected`, `lanInstallationId`).
- **`src-tauri/src/application/live_session_orchestrator.rs`**:
  - Propagates `--uch_live_dash_online_mode=true` alongside `--uch_live_guide_online_mode=true` and `UCH_LIVE_BRIDGE_TOKEN` when launching Xenia Guide HUD.

### 3.2 Xenia Fork — `uch_xhttp_bridge` & 3-Way Microsoft Isolation Policy
- **`src/xenia/kernel/uch_xhttp_bridge.{h,cc}`** (new isolated module):
  - Implements all 18 `NetDll_XHttp*` exports + `NetDll_XNetDnsLookup/Release` over local WinHTTP strictly targeting `127.0.0.1:<hub_port>` with async callback dispatch via `NetDll_XHttpDoWork`.
  - Enforces a strict **3-way network isolation policy** on every guest HTTP/DNS request:
    1. **Loopback Hub (`127.0.0.1` / `localhost` / `::1`)**: allowed directly.
    2. **Legacy EPIX / Catalog / Title Asset Hosts** (e.g. `epix.xbox.com`, `catalog.xboxlive.com`, `download.xbox.com`): deterministically redirected to `127.0.0.1:<hub_port>/api/v1/universal-live/proxy/...` and logged as redirected.
    3. **Microsoft Auth, Billing, Telemetry & Arbitrary External Hosts** (e.g. `login.live.com`, `xsts.auth.xboxlive.com`, `billing.microsoft.com`, telemetry): **strictly blocked** before any socket leaves the machine, emitting `[UCH-NetAudit]` and reporting to `POST /api/v1/console/network-audit`.
- **`src/xenia/kernel/uch_live_bridge.{h,cc}`, `kernel_flags.cc`, `xam_net.cc`, `xlivebase_app.cc`, `xgi_app.cc`**:
  - Added `--uch_live_dash_online_mode` (default `true` when `--uch_live_enabled=true`), `--uch_live_trace_dash`, 66 LLE hooks on `dash`, 18 on `hud`, 11 on `Xam.Community`, and 78 on games (including `XamQueryLiveHiveW/A`, `XamVerifyXSignerSignature`, `XamRequestToken/FreeToken`, `NetDll_XHttp*`, and `NetDll_XNet*`).
  - Added HLE `XGI` (`xgi_app.cc`) and `XLiveBase` (`xlivebase_app.cc`) alignment onto `uch::GetConnectionStateSnapshot()`.

## 4. Verification & Honest Scope Boundaries

- **Automated Verification (3 Explicitly Separated Layers)**:
  - **Layer 1 (Unit)**: Rust `38/38` passed (`cargo test --lib`, including 2 new `universal_live_epix` tests), Vitest `18/18` files / `44/44` tests passed, `tsc --noEmit` (0 errors), `rustfmt --edition 2021 --check` (0 diffs), `cargo clippy --all-targets -- -D warnings` (0 warnings).
  - **Layer 2 (Real Backend Integration)**: `20` integration suites / `70/70` tests passed (`cargo test --test '*'`, real SQLite v7 + real loopback & LAN HTTP/UDP servers), including `phase6_universal_live_epix_dynamic_tiles_isolation_audit_and_party_presence`.
  - **Layer 3 (UI E2E — Playwright with injected transport)**: `8/8` passed (`npm.cmd run test:e2e`).
- **Live Visual & Runtime Verification (Real Retail 17559 `dash.xex` + `hud.xex` + `Minecraft_Xbox360_584111F7.iso`)**:
  - **Test A (Before vs. After)**: Eliminated offline Home & Social cards across all 6 Metro tabs (`home`, `social`, `games`, `movies & tv`, `apps`, `settings`) + Xbox Guide ONLINE + native toast; `21/21` HTTP 200 on `127.0.0.1` (1–7 ms), `officialMicrosoftLive: false`, `externalServicesBlockedCount: 0`.
  - **Test B (Disconnect / Auto-Reconnect)**: Killing the Hub mid-session cleanly transitioned Metro Home to coherent OFFLINE fallback (`XN_LIVE_CONNECTIONCHANGED(001510F1)`) with zero hang/crash; restarting the Hub automatically reconnected and restored online Home + online Xbox Guide.
  - **Test C (Dual-Hub LAN Pairing + Live Social Tiles)**: Two independent Hub instances paired via 6-digit PIN exchanged friend request/accept (`PlayerTwoLAN`), cross-Hub message, and LAN session — reflected live directly inside Metro 17559 tiles (`AMIGOS: 1  MSGS: 1  LAN: 1`, `ONLINE: PLAYERTWOLAN`, `PEERS: 1 (1 ON) | SESSOES: 1 | UDP 30850`).
  - **Test D (Game Integration)**: Armed `78` LLE hooks on `Minecraft` (`584111F7`), updated Hub presence (`playing` / `in_game_online` / `Jogando Minecraft`), initialized `XNetStartup` + UDP QoS responder (`:3174`), displayed `Play Minecraft` in both Metro Home and online Xbox Guide alongside native local Title Update toast.
  - **Test E (Microsoft Isolation)**: Confirmed `0` outbound Microsoft connections across all live logs and Hub `/api/v1/console/network-audit`.
- **Honest Limitations**:
  - Real playable **System Link match between two separate physical PCs** requires a second physical machine on the LAN and a user-supplied classic System Link title (e.g. *Halo 3*, *Call of Duty*, *Gears of War*, *Borderlands*).
  - **Voice Chat (XHV / VoIP)** is not implemented in Xenia or Universal Live and remains honestly classified as unsupported.
  - Full Xbox Live **`XSession*` Matchmaking / TrueSkill / Leaderboards** for titles without classic System Link lobbies remain outside Phase 6 scope.
  - Commercial Microsoft Store purchases, DRM licenses, and encrypted retail `Account` decryption are intentionally excluded (zero proprietary keys/assets).

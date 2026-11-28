# Xenia Guide HUD Fork — Universal Live Takeover, Xbox Guide Online & LAN/System Link (`uch_live_bridge` + `uch_xhttp_bridge` + `uch_xnet_lan`)

This directory documents the clean, minimal C++ patchset applied locally to [`c373z/xenia-guide-hud`](https://github.com/c373z/xenia-guide-hud) (branch `xam-lle-dashboard`, base commit `9498cff93c4e7fba45d96e64d76c6f35e69318bd`) to deliver the **Phase 6 Universal Live Takeover** — replacing the legacy Microsoft Xbox Live backend behind the authentic **Xbox 360 Metro 17559 Dashboard (`dash.xex`)**, **Xbox Guide (`hud.xex`)**, and **Xbox 360 games** with local Universal Console Hub EPIX/HTTP services, Hub-to-Hub LAN networking, and XNet/System Link UDP/VDP infrastructure.

> **Zero Binaries / Zero Proprietary Assets Policy**: No emulator executables (`.exe`), PDBs, console firmware, BIOS, NAND, XEX files, Microsoft signing keys, or copyrighted game assets are ever committed to this repository.

## Architecture

```
Xbox 360 Dashboard (dash.xex 17559), Xbox Guide (hud.xex 17559) & Games
       │  (Hardware Guide button 0x0400 -> kernel_xinputd -> hud.xex
       │   + 66 LLE dash.xex hooks [LiveHive, XSigner loopback, 18 NetDll_XHttp*, XNotify, XUser]
       │   + 18 LLE hud.xex Guide online/blade hooks + 11 Xam.Community hooks
       │   + 78 LLE game hooks [social/privilege + 59 NetDll_* XNet/System Link]
       │   + HLE xam_user / xam_net / xsocket / xlivebase_app / xgi_app unification
       │   + AchievementManager::EarnAchievement + native XNotifyQueueUI /
       │     XamShowMessageBoxUI / XamShowKeyboardUI)
       ▼
Xenia Guide HUD + uch_live_bridge + uch_xhttp_bridge + uch_xnet_lan
  (src/xenia/kernel/uch_live_bridge.{h,cc}, uch_xhttp_bridge.{h,cc}, uch_xnet_lan.{h,cc})
       ├── Loopback HTTP/1.1 http://127.0.0.1:36090 (Bearer UCH_LIVE_BRIDGE_TOKEN)
       │     -> Universal Console Hub Local Server (SQLite v7 / 49 STRICT tables)
       │        ├─ Universal Live EPIX XML (/api/v1/universal-live/epix/en-US/dashhome.xml)
       │        ├─ RFC-1951 Dynamic Metro PNG Tiles (/api/v1/universal-live/assets/*.png)
       │        ├─ 3-Way Microsoft Isolation Audit (/api/v1/console/network-audit)
       │        └─ Authenticated LAN Peer HTTP (0.0.0.0:36091, HMAC-SHA256) + UDP Discovery (36092)
       └── Winsock2 System Link UDP/VDP (:3074 / virtualized OS port) + UDP QoS Responder (:3174)
             -> Direct unicast fan-out to paired LAN peers + LAN broadcast
```

## Security & Authenticity Boundaries

1. **3-Way Microsoft Isolation & Loopback-Only Control Plane**: `uch_live_bridge.cc` rejects any Hub URL whose host is not `127.0.0.1`, `localhost`, or `::1`. `uch_xhttp_bridge.cc` enforces a strict 3-way policy on every guest `NetDll_XHttp*` / `NetDll_XNetDnsLookup` call: (1) local Hub loopback allowed; (2) legacy EPIX/catalog hosts deterministically redirected to `127.0.0.1:<port>/api/v1/universal-live/proxy/...`; (3) Microsoft auth/billing/telemetry and arbitrary external hosts strictly blocked before any socket opens, emitting `[UCH-NetAudit]` and reporting to `/api/v1/console/network-audit`.
2. **Process-Private Bearer Authentication**: Universal Console Hub generates a 24-hour SHA-256-hashed session token in `xbox_live_auth_sessions` and passes the raw token to Xenia exclusively via child environment variable `UCH_LIVE_BRIDGE_TOKEN` (never on CLI arguments, never logged).
3. **Zero Proprietary Keys**: `XamVerifyXSignerSignature` (`0xB4A`) returns `S_OK` (`*pcbHeaderSize = 0`) strictly for unsigned local loopback Universal Live EPIX manifests/assets (`127.0.0.1`), never embedding or bypassing Microsoft RSA keys.
4. **Authentic Console Rendering Only**: Every Metro 17559 tab (`dash.xex`), Guide tab (`hud.xex`), toast (`XNotifyQueueUI`, ordinal `0x290`), interactive blade (`XamShowMessageBoxUI`, ordinal `0x2CA`), and virtual keyboard (`XamShowKeyboardUI`, ordinal `0x2C1`) is rendered by the console's own LLE system modules and controlled exclusively with the Xbox 360 gamepad.
5. **Non-Destructive Backup**: Before deploying a custom-built `xenia_canary.exe` into `emulators/XENIA_GUIDE_HUD/`, the original executable is always preserved at `emulators/XENIA_GUIDE_HUD/xenia_canary.exe.orig.bak`.

## Modified / Added Files in Upstream `c373z/xenia-guide-hud`

All **23** modified/added source files are captured as a clean bit-exact UTF-8 patch (`0` binary hunks) in [`uch_live_bridge.patch`](./uch_live_bridge.patch):

- `src/xenia/kernel/uch_xhttp_bridge.h` / `src/xenia/kernel/uch_xhttp_bridge.cc` *(Phase 6 — new)* — Full 18-export Xbox 360 XDK `NetDll_XHttp*` + `NetDll_XNetDnsLookup/Release` adapter matching exact 360 XDK ABI (`URL_COMPONENTS` 60-byte copy & in-place modes in `CrackUrl`/`CrackUrlW`, `XHTTP_CALLBACK_STATUS_*` async dispatch via `DoWork`, `XHTTP_QUERY_STATUS_CODE = 0xFFFE`, 32/64-bit big-endian `CONTENT_LENGTH = 0x0009`, `0x29` -> `ERROR_HTTP_HEADER_NOT_FOUND`), plus 3-way Microsoft isolation policy and `[UCH-NetAudit]` reporting.
- `src/xenia/kernel/uch_live_bridge.h` / `src/xenia/kernel/uch_live_bridge.cc` — Centralized `UchConnectionState` single source of truth synchronized with `/api/v1/console/connection-state` and `/bootstrap`, deterministic independent online XUID (`00090000...`), Retail 17559 **`dash.xex` Universal Live online takeover** (`XamQueryLiveHiveW/A` redirected to local Hub EPIX/assets, `XamVerifyXSignerSignature` local loopback acceptance, `XamRequestToken/FreeToken`, `XN_LIVE_CONNECTIONCHANGED 0x02000001` & `XN_LIVE_LINK_STATE_CHANGED 0x02000003` gated on `g_user0_signed_in` to avoid `hud.xex` `DllMain` deadlock, `XNotifyGetNext` translation of `0x001510F1`/`0x80151000` -> `0x001510F0`), Retail 17559 `hud.xex` online recognition (`XamUserGetSigninState = 2` with anti-flap debounce, `mask=4` Guest preserved as `E_NO_SUCH_USER`, `XLiveBaseLogonGetHR = 0x001510F0`), 66 `dash` / 18 `hud` / 11 `Xam.Community` / 78 game hooks (`kMaxHookSlots = 512`), full interactive native blades, and mid-session Hub disconnect/auto-reconnect.
- `src/xenia/kernel/uch_xnet_lan.h` / `src/xenia/kernel/uch_xnet_lan.cc` — Real Winsock2-backed XNet + System Link UDP/VDP + QoS engine (59 `NetDll_*` hooks, real LAN IPv4 + unique colon-parsed MAC, CSPRNG `XNetCreateKey`, virtual `10.36.x.y` NAT, port virtualization, paired-peer unicast broadcast fan-out, UDP QoS responder `sl_port + 100`, structured `[UCH-XNet-PKT]` wire telemetry + `/api/v1/console/systemlink/telemetry`).
- `src/xenia/kernel/xam/xam_user.cc`, `xam/apps/xlivebase_app.cc`, `xam/apps/xgi_app.cc` — HLE fallbacks unified onto `uch::GetConnectionStateSnapshot()` / `IsOnlineForGames()` / `GetActiveOnlineXuid()`.
- `src/xenia/kernel/xam/xam_net.cc` / `src/xenia/kernel/xsocket.cc` — HLE fallback delegation to `uch_xnet_lan` and `uch_xhttp_bridge`, real HLE `NetDll_WSARecvFrom`, missing `XNet*`/`XHttp*` exports, and IPv4/port endian fix in `XSocket::SendTo`.
- `src/xenia/kernel/kernel_flags.{h,cc}` — Adds `--uch_live_enabled`, `--uch_live_api_url`, `--uch_live_profile_xuid`, `--uch_live_override_signin_state`, `--uch_live_guide_online_mode`, `--uch_live_dash_online_mode`, `--uch_live_trace_hud`, `--uch_live_trace_dash`, `--uch_live_hook_games`, `--uch_live_poll_interval_seconds`, `--uch_xnet_lan_enabled`, `--uch_xnet_lan_ip`, `--uch_xnet_system_link_port`, and `--uch_xnet_log_packets`.
- `src/xenia/kernel/xam/achievement_manager.cc` — Hooks `AchievementManager::EarnAchievement` to forward real unlocked Xbox 360 achievements to `uch::NotifyAchievementUnlocked`.
- `src/xenia/kernel/CMakeLists.txt` — Links `winhttp` and `ws2_32` on Windows and registers `uch_xhttp_bridge.{h,cc}`.
- `src/xenia/emulator.cc` — Chains `uch::InstallModuleXamHooks`, `uch::NotifyTitleLoaded`, hardware Guide button deduplication (`0x0400`), `LB + RB + Back` (`0x0320`) fast portal chord, `uch::StartBackgroundBridge`, and clean shutdown.
- `CMakeLists.txt`, `src/xenia/CMakeLists.txt`, `src/xenia/gpu/CMakeLists.txt`, `src/xenia/gpu/null/CMakeLists.txt`, `src/xenia/app/CMakeLists.txt`, `src/xenia/gpu/null/null_graphics_system.cc`, `src/xenia/app/xenia_main.cc` — Optional `-DXENIA_ENABLE_VULKAN=OFF` support for clean Windows D3D12 builds with Visual Studio BuildTools + Windows SDK `fxc.exe`.

## In-Console Controller Access

- **Authentic Xbox Guide Button (`0x0400`)**: Press the Xbox Guide button on your Xbox 360 controller in the Dashboard or inside games to open the real Retail 17559 Xbox 360 Guide (`hud.xex`). When authenticated with Universal Console Hub, the Guide opens directly in **ONLINE** mode exposing **`Friends`**, **`Party`**, **`Messages`**, **`Beacons & Activity`**, and **`Chat`** (opening the native Hub blades directly — e.g. `Universal Xbox Live - Amigos` with live paired LAN friends). When the Hub is offline or disconnected, the Guide cleanly reverts to **`Join Xbox Live`** without crashing and automatically reconnects when the Hub returns.
- **Fast Portal Chord (anywhere inside Dashboard, Guide, or Game)**: Hold **`LB + RB + Back`** to open the native **Universal Xbox Live** Portal directly, navigated with `D-Pad`, `A`, and `B`.

## Reproducing the Local Windows D3D12 Build

```bat
git clone --depth 1 --branch xam-lle-dashboard https://github.com/c373z/xenia-guide-hud.git emulators/xenia-guide-hud-src
cd emulators/xenia-guide-hud-src
git submodule update --init --depth 1
git apply ..\..\docs\xenia-fork\uch_live_bridge.patch
cmake -S . -B build -G "Ninja Multi-Config" -DXENIA_ENABLE_VULKAN=OFF -DXENIA_BUILD_TESTS=OFF -DXENIA_BUILD_MISC=OFF -DCMAKE_POLICY_DEFAULT_CMP0141=NEW -DCMAKE_MSVC_DEBUG_INFORMATION_FORMAT=Embedded
cmake --build build --config Release --target xenia-app
```

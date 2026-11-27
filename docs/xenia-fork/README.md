# Xenia Guide HUD Fork — Universal Console Hub In-Console Xbox Live & LAN/System Link Bridge (`uch_live_bridge` + `uch_xnet_lan`)

This directory documents the clean, minimal C++ patchset applied locally to [`c373z/xenia-guide-hud`](https://github.com/c373z/xenia-guide-hud) (branch `xam-lle-dashboard`, base commit `9498cff93c4e7fba45d96e64d76c6f35e69318bd`) to deliver **Universal Xbox Live, Hub-to-Hub LAN networking, and XNet/System Link UDP/VDP infrastructure directly inside the original Xbox 360 Metro 17559 Dashboard (`dash.xex`), Xbox Guide (`hud.xex`), and Xbox 360 games**.

> **Zero Binaries / Zero Proprietary Assets Policy**: No emulator executables (`.exe`), PDBs, console firmware, BIOS, NAND, XEX files, or copyrighted game assets are ever committed to this repository.

## Architecture

```
Xbox 360 Dashboard (dash.xex 17559), Xbox Guide (hud.xex 17559) & Games
       │  (Hardware Guide button 0x0400 -> kernel_xinputd -> hud.xex
       │   + 53 LLE xam.xex social/Guide thunks + 58 LLE NetDll_* XNet/System Link thunks
       │   + HLE xam_user / xam_net / xsocket fallbacks
       │   + AchievementManager::EarnAchievement + native XNotifyQueueUI /
       │     XamShowMessageBoxUI / XamShowKeyboardUI)
       ▼
Xenia Guide HUD + uch_live_bridge + uch_xnet_lan
  (src/xenia/kernel/uch_live_bridge.{h,cc} & src/xenia/kernel/uch_xnet_lan.{h,cc})
       ├── Loopback HTTP/1.1 http://127.0.0.1:36090 (Bearer UCH_LIVE_BRIDGE_TOKEN)
       │     -> Universal Console Hub Local Server (SQLite v7 / 49 STRICT tables)
       │        -> Authenticated LAN Peer HTTP (0.0.0.0:36091, HMAC-SHA256) + UDP Discovery (36092)
       └── Winsock2 System Link UDP/VDP (:3074 / virtualized OS port) + UDP QoS Responder (:3174)
             -> Direct unicast fan-out to paired LAN peers + LAN broadcast
```

## Security & Authenticity Boundaries

1. **Loopback-Only Control Plane & Zero Microsoft Traffic**: `uch_live_bridge.cc` rejects any Hub URL whose host is not `127.0.0.1`, `localhost`, or `::1`, intercepts `NetDll_XHttpConnect`, and reports pure LAN `ETHERNET | STATIC` (without `ONLINE/DNS/GATEWAY`) on Dashboard `0xFFFE07D1` so `signin.xex` never attempts automatic Microsoft Xbox Live authentication or triggers `Status Code: d000000f`.
2. **Process-Private Bearer Authentication**: Universal Console Hub generates a 24-hour SHA-256-hashed session token in `xbox_live_auth_sessions` and passes the raw token to Xenia exclusively via child environment variable `UCH_LIVE_BRIDGE_TOKEN` (never on CLI arguments, never logged).
3. **Authentic Console Rendering Only**: Every Guide tab (`hud.xex`), toast (`XNotifyQueueUI`, ordinal `0x290`), interactive blade (`XamShowMessageBoxUI`, ordinal `0x2CA`), and virtual keyboard (`XamShowKeyboardUI`, ordinal `0x2C1`) is rendered by the console's own LLE `xam.xex` / `hud.xex` / `huduiskin.xex` / `ximecore.xex` and controlled exclusively with the Xbox 360 gamepad.
4. **Guide System UI Lock Handoff**: When an online action (`Join Xbox Live`, `Profile`, `Friends`, `Messages`, `Marketplace`, etc.) is triggered inside the open Xbox Guide (`hud.xex`), `ShowNativeMessageBoxBlocking` / `ShowNativeKeyboardBlocking` detect XAM's `ERROR_ACCESS_DENIED (0x5)` lock, dismiss `hud.xex` via `GuideDeliverXenonButton(0x10000000u, 0u, 0u)`, and open the requested native Hub blade seamlessly.
5. **Non-Destructive Backup**: Before deploying a custom-built `xenia_canary.exe` into `emulators/XENIA_GUIDE_HUD/`, the original executable is always preserved at `emulators/XENIA_GUIDE_HUD/xenia_canary.exe.orig.bak`.

## Modified / Added Files in Upstream `c373z/xenia-guide-hud`

All 20 modified/added source files are captured as a clean UTF-8 patch in [`uch_live_bridge.patch`](./uch_live_bridge.patch):

- `src/xenia/kernel/uch_live_bridge.h` / `src/xenia/kernel/uch_live_bridge.cc` — Centralized `UchConnectionState` single source of truth synchronized with `/api/v1/console/connection-state` and `/bootstrap`, deterministic independent online XUID (`00090000...`), Retail 17559 `hud.xex` online recognition (`IsHudSystemModule` strictly isolated from `Xam.Community`/`dash`, `XamUserGetSigninState = 2` with anti-flap sign-out debounce, `XamUserGetXUID` preserving `mask=4` Guest as `E_NO_SUCH_USER` while answering `mask=2` Online, `XamUserGetSigninInfo` handling `ONLINE_XUID_ONLY`, `XMsgInProcessCall(0xFC, 0x58003) = 0x001510F0`, `XamUserIsOnlineEnabled = 1`), Loopback WinHTTP client with `UCH_LIVE_BRIDGE_TOKEN` Bearer auth, `g_in_game` presence preservation, real achievement sync, native `xam.xex` toasts/dialogs/virtual keyboard, system/Guide `xam.xex` import hooks plus 59 game `NetDll_*` hooks (`kMaxHookSlots = 512`), full interactive blades (`Perfil & Conquistas`, `Amigos & Pedidos`, `Mensagens`, `Marketplace`, `Sessoes & Convites`, `Rede LAN & Pareamento`, `Offline + Reconectar`), and mid-session Hub disconnect/auto-reconnect handling.
- `src/xenia/kernel/uch_xnet_lan.h` / `src/xenia/kernel/uch_xnet_lan.cc` — Real Winsock2-backed XNet + System Link UDP/VDP engine: real LAN IPv4 + unique colon-parsed MAC from Hub `localMacHex`, CSPRNG `XNetCreateKey`, `XNetRegisterKey`/`UnregisterKey`, virtual `10.36.x.y` NAT table, logical-to-OS System Link port virtualization (`3074`/`1000` <-> `--uch_xnet_system_link_port`), paired-peer unicast broadcast fan-out (including same-PC loopback port isolation) via `/api/v1/console/systemlink/{peers,announce}`, real UDP QoS responder (`sl_port + 100`, including zero-`xnkid` diagnostic ping) + `XNetQosListen`/`Lookup`/`Release` (`cxna` + `cina` MAC/VIP resolution), `FillGuestFromAddr` `hub_peers` pre-NAT resolution, `NetDll_getsockname` implicit UDP port reverse-mapping, active `::select` polling in `NetDll_WSAWaitForMultipleEvents` + `NetDll_WSAEnumNetworkEvents`, structured `[UCH-XNet-PKT]` wire telemetry + `/api/v1/console/systemlink/telemetry` reporting, and Dashboard vs. Game `XNetGetTitleXnAddr` flags.
- `src/xenia/kernel/xam/xam_user.cc` / `src/xenia/kernel/xam/apps/xlivebase_app.cc` — HLE fallbacks unified onto `uch::GetConnectionStateSnapshot()` / `IsOnlineForGames()` / `GetActiveOnlineXuid()` (`XamUserGetXUID` `mask=2`, `XamUserGetIndexFromXUID`, `XamUserGetSigninState`, `XamUserGetSigninInfo`, `XamUserCheckPrivilege`, `XamUserAreUsersFriends`, and `XLiveBaseLogonGetHR = 0x001510F0`).
- `src/xenia/kernel/xam/xam_net.cc` / `src/xenia/kernel/xsocket.cc` — HLE fallback delegation to `uch_xnet_lan`, real HLE `NetDll_WSARecvFrom`, missing `XNet*` exports, and IPv4/port endian fix in `XSocket::SendTo`.
- `src/xenia/kernel/kernel_flags.{h,cc}` — Adds `--uch_live_enabled`, `--uch_live_api_url`, `--uch_live_profile_xuid`, `--uch_live_override_signin_state`, `--uch_live_guide_online_mode` (default `true`), `--uch_live_trace_hud` (default `false`), `--uch_live_hook_games` (default `true`), `--uch_live_poll_interval_seconds`, `--uch_xnet_lan_enabled`, `--uch_xnet_lan_ip`, `--uch_xnet_system_link_port`, and `--uch_xnet_log_packets` (default `true`).
- `src/xenia/kernel/xam/achievement_manager.cc` — Hooks `AchievementManager::EarnAchievement` to forward real unlocked Xbox 360 achievements to `uch::NotifyAchievementUnlocked`.
- `src/xenia/kernel/CMakeLists.txt` — Links `winhttp` and `ws2_32` on Windows.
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

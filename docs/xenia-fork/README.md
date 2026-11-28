# Xenia Guide HUD Fork — Phase 7 Complete Xbox 360 17559 Experience & Universal Live Takeover (`uch_live_bridge` + `uch_xhttp_bridge` + `uch_xnet_lan`)

This directory documents the clean, incremental C++ patchset applied locally to [`c373z/xenia-guide-hud`](https://github.com/c373z/xenia-guide-hud) (branch `xam-lle-dashboard`, base commit `9498cff93c4e7fba45d96e64d76c6f35e69318bd`) delivering **Phase 6 (Universal Live Takeover)** and **Phase 7 (Complete Original Xbox 360 17559 Experience — Authentic `gamerprofile.xex`, 3D `AvatarEditor.xex` launch & GPD `0x63E83FFF` sync, Party 8-max, Beacons & Activity, LiveHive HLE/LLE unification, Avatar Awards & XSession)**.

> **Zero Binaries / Zero Proprietary Assets Policy**: No emulator executables (`.exe`), PDBs, console firmware, BIOS, NAND, Hypervisor images (`se_17489_hv_kernel.bin`), XEX files, Microsoft RSA keys, or copyrighted game assets are ever committed to this repository.

## Architecture

```
Xbox 360 Metro 17559 (dash.xex), Xbox Guide (hud.xex), gamerprofile.xex, AvatarEditor.xex (584D07D1) & Games
       │  (Hardware Guide button 0x0400 -> kernel_xinputd -> hud.xex
       │   + 70 LLE dash.xex hooks [LiveHive, XSigner loopback, 18 NetDll_XHttp*, XNotify, XUser, Presence, XamUserReadProfileSettings[Ex] (ExecuteRaw 10-arg PPC ABI), XamLaunchAvatarEditor]
│   + In-RAM-only Lua 5.1.4 big-endian bytecode upgrade on Retail 17559 soclua HubChannel.lub (dash.xex untouched on disk; zero proprietary bytecode in Git)
       │   + 19 LLE hud.xex Guide hooks [Party 8-max, Beacons, Friends/Block, Messages, Pass-through gamerprofile.xex]
       │   + 12 LLE Xam.Community hooks + 8 gamerprofile.xex hooks
       │   + 78 LLE game hooks [social/privilege + 59 NetDll_* XNet/System Link]
       │   + HLE xam_avatar (XamUserValidateAvatarManifest 0x207 + GPD sync) /
       │     xam_info (XamQueryLiveHiveA/W + XamGetLiveHiveValueA/W) /
       │     xam_party / xam_user / xam_net / xsocket / xlivebase_app /
       │     xgi_app (XSessionCreate/Delete/Start/End + XUserAwardAvatarAssets 0xB0071)
       │   + AchievementManager::EarnAchievement + native XNotifyQueueUI /
       │     XamShowMessageBoxUI / XamShowKeyboardUI / XamLoaderLaunchTitleEx)
       ▼
Xenia Guide HUD + uch_live_bridge + uch_xhttp_bridge + uch_xnet_lan
  (src/xenia/kernel/uch_live_bridge.{h,cc}, uch_xhttp_bridge.{h,cc}, uch_xnet_lan.{h,cc})
       ├── Loopback HTTP/1.1 http://127.0.0.1:36090 (Bearer UCH_LIVE_BRIDGE_TOKEN)
       │     -> Universal Console Hub Local Server (SQLite v8 / 56 STRICT tables)
       │        ├─ Universal Live EPIX XML (/api/v1/universal-live/epix/en-US/dashhome.xml)
       │        ├─ RFC-1951 Dynamic Metro PNG Tiles (/api/v1/universal-live/assets/*.png)
       │        ├─ Avatar 3D GPD 0x63E83FFF Sync & Inventory (/api/v1/console/avatar/*)
       │        ├─ Party (max 8), Beacons/Activity, Block/Unblock & XSession (/api/v1/console/{party,beacons,friends/block,xsession}/*)
       │        ├─ 3-Way Microsoft Isolation Audit (/api/v1/console/network-audit)
       │        └─ Authenticated LAN Peer HTTP (0.0.0.0:36091, HMAC-SHA256) + UDP Discovery (36092)
       └── Winsock2 System Link UDP/VDP (:3074 / virtualized OS port) + UDP QoS Responder (:3174)
             -> Direct unicast fan-out to paired LAN peers + LAN broadcast
```

## Security & Authenticity Boundaries

1. **3-Way Microsoft Isolation & Loopback-Only Control Plane**: `uch_live_bridge.cc` rejects any Hub URL whose host is not `127.0.0.1`, `localhost`, or `::1`. `uch_xhttp_bridge.cc` enforces a strict 3-way policy on every guest `NetDll_XHttp*` / `NetDll_XNetDnsLookup` call: (1) local Hub loopback allowed; (2) legacy EPIX/catalog hosts deterministically redirected to `127.0.0.1:<port>/api/v1/universal-live/proxy/...`; (3) Microsoft auth/billing/telemetry and arbitrary external hosts strictly blocked before any socket opens, emitting `[UCH-NetAudit]` and reporting to `/api/v1/console/network-audit`.
2. **Process-Private Bearer Authentication**: Universal Console Hub generates a 24-hour SHA-256-hashed session token in `xbox_live_auth_sessions` and passes the raw token to Xenia exclusively via child environment variable `UCH_LIVE_BRIDGE_TOKEN` (never on CLI arguments, never logged).
3. **Zero Proprietary Keys & Honest Cryptographic Boundaries**: `XamVerifyXSignerSignature` (`0xB4A`) returns `S_OK` (`*pcbHeaderSize = 0`) strictly for unsigned local loopback Universal Live EPIX manifests/assets (`127.0.0.1`). `XeKeysVerifyRSASignature` is never bypassed with embedded keys; verifying retail Microsoft PIRS signatures (`system.manifest`, `AvatarAssetPack`) inside `AvatarEditor.xex` requires the user's own legally obtained HV image at `support/se_17489_hv_kernel.bin`.
4. **Authentic Console Rendering Only**: Every Metro 17559 tab (`dash.xex`), Guide tab (`hud.xex`), `gamerprofile.xex` (`XamShowGamerCardUI` pass-through for user 0), `AvatarEditor.xex` (`584D07D1`), toast (`XNotifyQueueUI`, ordinal `0x290`), interactive blade (`XamShowMessageBoxUI`, ordinal `0x2CA`), and virtual keyboard (`XamShowKeyboardUI`, ordinal `0x2C1`) is rendered by the console's own LLE system modules and controlled exclusively with the Xbox 360 gamepad.
5. **Non-Destructive Backup**: Before deploying a custom-built `xenia_canary.exe` into `emulators/XENIA_GUIDE_HUD/`, the original executable is always preserved at `emulators/XENIA_GUIDE_HUD/xenia_canary.exe.orig.bak`.

## Modified / Added Files in Upstream `c373z/xenia-guide-hud`

All **28** modified/added source files are captured as a clean bit-exact UTF-8 patch (`0` binary hunks) in [`uch_live_bridge.patch`](./uch_live_bridge.patch):

- `src/xenia/kernel/uch_live_bridge.h` / `src/xenia/kernel/uch_live_bridge.cc` — Centralized `UchConnectionState`, Retail 17559 `dash.xex` (8-tab PT-BR Metro NXE: `bing`, `início`, `social`, `jogos`, `filmes e tv`, `música`, `apps`, `configurações`) & `hud.xex` Universal Live takeover, in-RAM-only Lua 5.1.4 big-endian bytecode upgrader for Retail `soclua` `HubChannel.lub` (`20096 -> 17756 B`, 5 protos upgraded), `HookKind::kGetLanguageTypefacePatch` (loads unmodified Retail 17559 `xenonjklatin.xttp` / `xenonclatin.xttp` restoring authentic `U+E00A` `Ⓖ` Gamerscore glyph), `HookKind::kReadProfileSettings` (`XamUserReadProfileSettings[Ex]` using `ExecuteRaw` preserving 10-arg PPC stack ABI + local-XUID Gamerscore enrichment for `MiniGamerCardScene`), `XMsgInProcessCall(0xFC, 0x58020/0x58024)` + `HookKind::kXamEnumerate` (real online friends & unread message counts in both `MiniGamerCardScene` and Retail `hud.xex` Guide), authentic PT-BR native Guide blades (`Amigos` with integrated `Rede Local (LAN)`, `Grupo (Party)` up to 8 members, `Mensagens`, `Feed de Atividades`, `Loja Xbox`, `Perfil`) with natural console toasts only, 1-arg `XamShowGamerCardUI` pass-through to authentic Retail `gamerprofile.xex`, `LaunchNativeAvatarEditor`, automatic `FFFE07D1.gpd` (`0x63E83FFF`) sync, `XamSetUserPresetPresenceState` (`0x214`) sync, shared `ResolveLiveHiveValue(...)`, `NotifyAvatarAwardUnlocked`, and `NotifyXSessionCreated`/`NotifyXSessionStateChanged`.
- `src/xenia/kernel/xconfig.cc` & `src/xenia/kernel/kernel_flags.{h,cc}` — Adds `--uch_console_locale` (`pt-BR` default via Hub orchestrator) applying native Retail 17559 Portuguese (`XLanguage::kPortuguese = 9`, `XOnlineCountry::kBrazil = 13`) in memory.
- `src/xenia/vfs/virtual_file_system.cc` — Font open/lookup diagnostics + `.xttp1`/`.xttp2` → `.xttp` and `SYS:` fallback so Retail 17559 font patches resolve without modifying any system file on disk.
- `src/xenia/kernel/uch_xhttp_bridge.h` / `src/xenia/kernel/uch_xhttp_bridge.cc` — Full 18-export Xbox 360 XDK `NetDll_XHttp*` + `NetDll_XNetDnsLookup/Release` adapter + 3-way Microsoft isolation policy and `[UCH-NetAudit]` reporting.
- `src/xenia/kernel/uch_xnet_lan.h` / `src/xenia/kernel/uch_xnet_lan.cc` — Real Winsock2-backed XNet + System Link UDP/VDP + QoS engine (59 `NetDll_*` hooks, virtual `10.36.x.y` NAT, port virtualization, paired-peer unicast fan-out, UDP QoS responder `sl_port + 100`, structured telemetry).
- `src/xenia/kernel/xam/xam_avatar.cc` *(Phase 7)* — Real validation in `XamUserValidateAvatarManifest` (`0x207`, never blind `S_OK`), body-type inspection in `XamAvatarManifestGetBodyType`, and automatic `TriggerAvatarGpdSyncAsync()` in `XamAvatarSetManifest`.
- `src/xenia/kernel/xam/xam_info.cc` *(Phase 7)* — Unifies HLE `XamQueryLiveHiveA/W` and `XamGetLiveHiveValueA/W` onto `uch::ResolveLiveHiveValue(...)`.
- `src/xenia/kernel/xam/xam_party.cc` *(Phase 7)* — Logs active Universal Live Party count while safely preserving `0x807D0003` to avoid unverified XHV binary ABI memory writes.
- `src/xenia/kernel/xam/apps/xgi_app.cc` *(Phase 6 & 7)* — Wires `XSessionCreate/Delete/Start/End` (`0xB0010/11/14/15`) to `/api/v1/console/xsession/{create,state}` and `XUserAwardAvatarAssets` (`0xB0071`) to `uch::NotifyAvatarAwardUnlocked` + native toast.
- `src/xenia/kernel/xam/xam_user.cc`, `xam/apps/xlivebase_app.cc`, `xam/xam_net.cc`, `xsocket.cc`, `xam/achievement_manager.cc`, `kernel_flags.{h,cc}`, `CMakeLists.txt`, `emulator.cc`, and optional `-DXENIA_ENABLE_VULKAN=OFF` build files.

## In-Console Controller Access

- **Authentic Xbox Guide Button (`0x0400`)**: Opens real Retail 17559 Xbox 360 Guide (`hud.xex`) in ONLINE mode exposing `Friends`, `Party` (`RunPartyBlade`, 8 max), `Messages`, `Beacons & Activity` (`RunBeaconsBlade`), `Games & Apps → Awards`, and `Settings → Profile` (real Retail `gamerprofile.xex`).
- **Fast Portal Chord (anywhere inside Dashboard, Guide, or Game)**: Hold **`LB + RB + Back`** to open the native **Universal Xbox Live** Portal (`Perfil & Conquistas → Editar Avatar 3D`, `Amigos & Pedidos`, `Party & Beacons`, `Mensagens & Marketplace`, `LAN & Avatar 3D`).

## Reproducing the Local Windows D3D12 Build

```bat
git clone --depth 1 --branch xam-lle-dashboard https://github.com/c373z/xenia-guide-hud.git emulators/xenia-guide-hud-src
cd emulators/xenia-guide-hud-src
git submodule update --init --depth 1
git apply ..\..\docs\xenia-fork\uch_live_bridge.patch
cmake -S . -B build -G "Ninja Multi-Config" -DXENIA_ENABLE_VULKAN=OFF -DXENIA_BUILD_TESTS=OFF -DXENIA_BUILD_MISC=OFF -DCMAKE_POLICY_DEFAULT_CMP0141=NEW -DCMAKE_MSVC_DEBUG_INFORMATION_FORMAT=Embedded
cmake --build build --config Release --target xenia-app
```

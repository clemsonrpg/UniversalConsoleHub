# Xenia Guide HUD Fork — Universal Console Hub In-Console Xbox Live Bridge (`uch_live_bridge`)

This directory documents the clean, minimal C++ patchset applied locally to [`c373z/xenia-guide-hud`](https://github.com/c373z/xenia-guide-hud) (branch `xam-lle-dashboard`, base commit `9498cff93c4e7fba45d96e64d76c6f35e69318bd`) to deliver **Universal Xbox Live directly inside the original Xbox 360 Metro 17559 Dashboard (`dash.xex`) and Xbox Guide (`hud.xex`)**.

> **Zero Binaries / Zero Proprietary Assets Policy**: No emulator executables (`.exe`), PDBs, console firmware, BIOS, NAND, XEX files, or copyrighted game assets are ever committed to this repository.

## Architecture

```
Xbox 360 Dashboard (dash.xex 17559) & Xbox Guide (hud.xex 17559)
       │  (LLE xam.xex import thunks + native XNotifyQueueUI / XamShowMessageBoxUI / XamShowKeyboardUI)
       ▼
Xenia Guide HUD + uch_live_bridge (src/xenia/kernel/uch_live_bridge.{h,cc})
       │  (Strictly loopback HTTP/1.1 http://127.0.0.1:36090, header X-UCH-Console-Bridge: xenia-guide-hud)
       ▼
Universal Console Hub Local Server (src-tauri/src/infrastructure/system/xbox_live_http_server.rs)
       │  (SQLite v6 / 42 STRICT tables, SHA-256 resumable downloader, audit layer = 'xenia_process')
       ▼
Native Xbox 360 UI Response Rendered Inside the Console
```

## Security & Authenticity Boundaries

1. **Loopback-Only Enforcement**: `uch_live_bridge.cc` rejects any URL whose host is not `127.0.0.1`, `localhost`, or `::1`, and intercepts `NetDll_XHttpConnect` so zero requests ever contact official Microsoft Xbox Live servers.
2. **Authentic Console Rendering Only**: Every toast (`XNotifyQueueUI`, ordinal `0x290`), interactive dialog (`XamShowMessageBoxUI`, ordinal `0x2CA`), and virtual keyboard (`XamShowKeyboardUI`, ordinal `0x2C1`) is rendered by the console's own LLE `xam.xex` / `huduiskin.xex` / `ximecore.xex` and controlled exclusively with the Xbox 360 gamepad.
3. **Non-Destructive Backup**: Before deploying a custom-built `xenia_canary.exe` into `emulators/XENIA_GUIDE_HUD/`, the original executable is always preserved at `emulators/XENIA_GUIDE_HUD/xenia_canary.exe.orig.bak`.

## Modified / Added Files in Upstream `c373z/xenia-guide-hud`

All 13 modified/added source files are captured as a clean UTF-8 patch in [`uch_live_bridge.patch`](./uch_live_bridge.patch):

- `src/xenia/kernel/uch_live_bridge.h` / `src/xenia/kernel/uch_live_bridge.cc` — Loopback WinHTTP client, `hud.xex` readiness barrier (`NotifyHudLoaded`), native `xam.xex` toast (`XNotifyQueueUI`, `areas=0`) / dialog (`XamShowMessageBoxUI` with `ERROR_ACCESS_DENIED` fade-out retry for chained blades) / virtual keyboard (`XamShowKeyboardUI`) invokers, 36 runtime-verified `xam.xex` import thunk trampolines across `dash.xex` (20), `Xam.Community.xex` (5), and `hud.xex` (11) (`XamShowFriendsUI`, `XamShowMessagesUI`, `XamShowMarketplaceUIEx`, `XamShowPartyUI`, `XamShowLiveSignupUI`, `XamUserGetMembershipTier`, `XamUserCheckPrivilege`, `XamUserIsOnlineEnabled`, `NetDll_XNetGetEthernetLinkStatus`, `NetDll_XHttpConnect`, etc.), interactive in-console Portal (`Amigos`, `Marketplace`, `Mensagens`, `Sessoes`, `Perfil & Status`), and background Hub notification poller.
- `src/xenia/kernel/kernel_flags.{h,cc}` — Adds `--uch_live_enabled`, `--uch_live_api_url`, `--uch_live_profile_xuid`, `--uch_live_override_signin_state`, `--uch_live_poll_interval_seconds`.
- `src/xenia/kernel/CMakeLists.txt` — Links `winhttp` on Windows.
- `src/xenia/emulator.cc` — Chains `uch::InstallModuleXamHooks` onto `user_module_loaded_hook` and `hud.xex` loading, invokes `uch::NotifyHudLoaded()`, wires the `LB + RB + Back` (`0x0320`) controller shortcut in `GuideInputPump` to open the native Universal Xbox Live Portal from anywhere inside Xbox 360, starts `uch::StartBackgroundBridge`, and calls `uch::Shutdown` in `Emulator::PowerOff`.
- `CMakeLists.txt`, `src/xenia/CMakeLists.txt`, `src/xenia/gpu/CMakeLists.txt`, `src/xenia/gpu/null/CMakeLists.txt`, `src/xenia/app/CMakeLists.txt`, `src/xenia/gpu/null/null_graphics_system.cc`, `src/xenia/app/xenia_main.cc` — Adds optional `-DXENIA_ENABLE_VULKAN=OFF` so Windows D3D12 builds cleanly with Visual Studio BuildTools + Windows SDK `fxc.exe` without requiring an external Vulkan SDK download.

## In-Console Controller Access

- **Universal Shortcut (anywhere inside Dashboard, Guide, or Game)**: Hold **`LB + RB + Back`** on the Xbox 360 controller to open the native **Universal Xbox Live** blade (`Amigos`, `Marketplace`, `Mensagens`, `Sessoes`, `Perfil & Status`), navigated with `D-Pad`, `A`, and `B`.
- **Native Dashboard/Guide Blades**: Opening Friends, Messages, Marketplace, Party, or Live Signup hooks directly into `uch_live_bridge` and queries the local Hub server (`http://127.0.0.1:36090`).

## Reproducing the Local Windows D3D12 Build

```bat
git clone --depth 1 --branch xam-lle-dashboard https://github.com/c373z/xenia-guide-hud.git emulators/xenia-guide-hud-src
cd emulators/xenia-guide-hud-src
git submodule update --init --depth 1
git apply ..\..\docs\xenia-fork\uch_live_bridge.patch
cmake -S . -B build -G "Ninja Multi-Config" -DXENIA_ENABLE_VULKAN=OFF -DXENIA_BUILD_TESTS=OFF -DXENIA_BUILD_MISC=OFF -DCMAKE_POLICY_DEFAULT_CMP0141=NEW -DCMAKE_MSVC_DEBUG_INFORMATION_FORMAT=Embedded
cmake --build build --config Release --target xenia-app
```

# Xenia Guide HUD Fork — Universal Console Hub In-Console Xbox Live Bridge (`uch_live_bridge`)

This directory documents the clean, minimal C++ patchset applied locally to [`c373z/xenia-guide-hud`](https://github.com/c373z/xenia-guide-hud) (branch `xam-lle-dashboard`, base commit `9498cff93c4e7fba45d96e64d76c6f35e69318bd`) to deliver **Universal Xbox Live directly inside the original Xbox 360 Metro 17559 Dashboard (`dash.xex`), Xbox Guide (`hud.xex`), and Xbox 360 games**.

> **Zero Binaries / Zero Proprietary Assets Policy**: No emulator executables (`.exe`), PDBs, console firmware, BIOS, NAND, XEX files, or copyrighted game assets are ever committed to this repository.

## Architecture

```
Xbox 360 Dashboard (dash.xex 17559), Xbox Guide (hud.xex 17559) & Games
       │  (Hardware Guide button 0x0400 -> kernel_xinputd -> hud.xex
       │   + 52+ LLE xam.xex import thunks + HLE xam_user fallback
       │   + AchievementManager::EarnAchievement + native XNotifyQueueUI /
       │     XamShowMessageBoxUI / XamShowKeyboardUI)
       ▼
Xenia Guide HUD + uch_live_bridge (src/xenia/kernel/uch_live_bridge.{h,cc})
       │  (Strictly loopback HTTP/1.1 http://127.0.0.1:36090,
       │   header X-UCH-Console-Bridge: xenia-guide-hud,
       │   Authorization: Bearer <UCH_LIVE_BRIDGE_TOKEN> from process-private env var)
       ▼
Universal Console Hub Local Server (src-tauri/src/infrastructure/system/xbox_live_http_server.rs)
       │  (SQLite v6 / 42 STRICT tables, SHA-256 Bearer session verification,
       │   SHA-256 resumable downloader, audit layer = 'xenia_process')
       ▼
Native Xbox 360 UI Response Rendered Inside the Console
```

## Security & Authenticity Boundaries

1. **Loopback-Only Enforcement & Zero Microsoft Traffic**: `uch_live_bridge.cc` rejects any URL whose host is not `127.0.0.1`, `localhost`, or `::1`, and intercepts `NetDll_XHttpConnect` so zero requests ever contact official Microsoft Xbox Live servers.
2. **Process-Private Bearer Authentication**: Universal Console Hub generates a 24-hour SHA-256-hashed session token in `xbox_live_auth_sessions` and passes the raw token to Xenia exclusively via child environment variable `UCH_LIVE_BRIDGE_TOKEN` (never on CLI arguments, never logged).
3. **Authentic Console Rendering Only**: Every Guide tab (`hud.xex`), toast (`XNotifyQueueUI`, ordinal `0x290`), interactive blade (`XamShowMessageBoxUI`, ordinal `0x2CA`), and virtual keyboard (`XamShowKeyboardUI`, ordinal `0x2C1`) is rendered by the console's own LLE `xam.xex` / `hud.xex` / `huduiskin.xex` / `ximecore.xex` and controlled exclusively with the Xbox 360 gamepad.
4. **Guide System UI Lock Handoff**: When an online action is triggered inside the open Xbox Guide (`hud.xex`), `ShowNativeMessageBoxBlocking` / `ShowNativeKeyboardBlocking` detect XAM's `ERROR_ACCESS_DENIED (0x5)` lock, automatically dismiss `hud.xex` via `GuideDeliverXenonButton(0x10000000u, 0u, 0u)`, and open the requested native Hub blade seamlessly.
5. **Non-Destructive Backup**: Before deploying a custom-built `xenia_canary.exe` into `emulators/XENIA_GUIDE_HUD/`, the original executable is always preserved at `emulators/XENIA_GUIDE_HUD/xenia_canary.exe.orig.bak`.

## Modified / Added Files in Upstream `c373z/xenia-guide-hud`

All 15 modified/added source files are captured as a clean UTF-8 patch in [`uch_live_bridge.patch`](./uch_live_bridge.patch):

- `src/xenia/kernel/uch_live_bridge.h` / `src/xenia/kernel/uch_live_bridge.cc` — Loopback WinHTTP client with `UCH_LIVE_BRIDGE_TOKEN` Bearer auth, `hud.xex` readiness barrier (`NotifyHudLoaded`), title presence reporting (`NotifyTitleLoaded`), real achievement sync (`NotifyAchievementUnlocked`), native `xam.xex` toast (`XNotifyQueueUI` gated on user-0 sign-in + return check) / dialog (`XamShowMessageBoxUI` with automatic Guide `0x5` lock handoff) / virtual keyboard (`XamShowKeyboardUI`), 52 runtime-verified `xam.xex` import thunk trampolines across `dash.xex` (26), `Xam.Community.xex` (6), `hud.xex` (13), and `signin.xex` (7) plus safe game module hooking (`--uch_live_hook_games=true`), full interactive blades (`Perfil & Conquistas`, `Amigos & Pedidos` with add/accept/decline/remove, `Mensagens` inbox/sent/conversations/compose, `Marketplace`, `Grupos & Presenca`, `Offline + Reconectar`), and background notification poller with exponential backoff reconnection.
- `src/xenia/kernel/kernel_flags.{h,cc}` — Adds `--uch_live_enabled`, `--uch_live_api_url`, `--uch_live_profile_xuid`, `--uch_live_override_signin_state`, `--uch_live_guide_online_mode` (default `false` so retail 17559 `hud.xex` preserves its crisp 4-tab layout), `--uch_live_hook_games` (default `true`), `--uch_live_poll_interval_seconds`.
- `src/xenia/kernel/xam/achievement_manager.cc` — Hooks `AchievementManager::EarnAchievement` to forward real unlocked Xbox 360 achievements to `uch::NotifyAchievementUnlocked` (native console toast + `POST /api/v1/console/achievements/unlock`).
- `src/xenia/kernel/xam/xam_user.cc` — HLE fallbacks for `XamUserCheckPrivilege_entry` and `XamUserAreUsersFriends_entry` aligned with Universal Xbox Live Hub state.
- `src/xenia/kernel/CMakeLists.txt` — Links `winhttp` on Windows.
- `src/xenia/emulator.cc` — Chains `uch::InstallModuleXamHooks` onto `user_module_loaded_hook` and `hud.xex` loading, calls `uch::NotifyTitleLoaded` on title launch, deduplicates hardware Guide button `0x0400` with `kernel_xinputd`, preserves `LB + RB + Back` (`0x0320`) fast portal chord, starts `uch::StartBackgroundBridge`, and calls `uch::Shutdown` in `Emulator::PowerOff`.
- `CMakeLists.txt`, `src/xenia/CMakeLists.txt`, `src/xenia/gpu/CMakeLists.txt`, `src/xenia/gpu/null/CMakeLists.txt`, `src/xenia/app/CMakeLists.txt`, `src/xenia/gpu/null/null_graphics_system.cc`, `src/xenia/app/xenia_main.cc` — Adds optional `-DXENIA_ENABLE_VULKAN=OFF` for clean Windows D3D12 builds with Visual Studio BuildTools + Windows SDK `fxc.exe`.

## In-Console Controller Access

- **Authentic Xbox Guide Button (`0x0400`)**: Press the Xbox Guide button on your Xbox 360 controller in the Dashboard or inside games to open/close the real Xbox 360 Guide (`hud.xex`). Inside the Guide, selecting **`Join Xbox Live`**, **`Profile`**, **`Achievements`**, **`Friends`**, **`Messages`**, **`Party`**, or **`Marketplace`** hands off seamlessly into the corresponding Universal Xbox Live native blade backed by `127.0.0.1:36090`.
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

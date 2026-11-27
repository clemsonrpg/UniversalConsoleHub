# ADR 0007 — Phase 4: Native Xbox 360 Guide (`hud.xex`) Integration, Bearer Auth, and Game `XAM`/`XUser` Hooks

- **Status**: Accepted
- **Date**: 2026-11-27
- **Extends**: [ADR 0006 — In-Console Universal Xbox Live Architecture](./0006-in-console-xbox-live-architecture.md)

## 1. Context

ADR 0006 moved Universal Xbox Live inside the emulated Xbox 360 Metro 17559 Dashboard (`dash.xex`) and Xbox Guide (`hud.xex`) via `uch_live_bridge`. Phase 4 deepens this integration so the **real Xbox 360 Guide (`hud.xex`) opened via the physical Xbox 360 Guide button (`0x0400`)** acts as the central controller-driven hub of the independent local Xbox Live ecosystem — across both the Dashboard and running Xbox 360 games — with real Bearer session authentication, honest Gamerscore separation, full real friends/messages/notifications flows, and mid-session Hub disconnect resilience.

## 2. Technical Audit & Key Findings

1. **Hardware Guide Button Deduplication**:
   - With `kernel_xinputd = true` in `emulators/XENIA_GUIDE_HUD/xenia-canary.config.toml`, `xboxkrnl::RgcThread` (`src/xenia/kernel/xboxkrnl/xboxkrnl_xinputd.cc`) polls physical controller bit `0x0400` (`XINPUT_GAMEPAD_GUIDE`) via `XInputGetStateEx` / SDL and delivers `DrvXenonButtonPressed` straight to `hud.xex`.
   - `Emulator::GuideInputPump` previously risked duplicate delivery if `0x0400` were forwarded twice; in Phase 4 `GuideInputPump` yields `0x0400` to `kernel_xinputd` when enabled, while keyboard `on_guide_button_pressed` (`Home` / `F9`) continues routing cleanly through `GuideDeliverXenonButton(0x10000000 | user_index, 0, 0)`.
   - Universal Console Hub's `gamepad_service` already enforces `should_intercept_guide_button("xbox360") == false`, guaranteeing the physical Guide button passes directly to Xenia without triggering Hub UI.
2. **Retail 17559 `hud.xex` Center Tab Rendering (`uch_live_guide_online_mode`)**:
   - Live GPU frame inspection proved that overriding `XamUserGetSigninState` to `SignedInToLive (2)` inside retail `hud.xex` causes `hud.xex` to attempt an unpopulated `XONLINE` layout on its center tab, leaving the center blade blank while `Media` and `Settings` remain visible.
   - Keeping `uch_live_guide_online_mode = false` by default preserves all four authentic Xbox 360 Guide tabs (`Games & Apps | <Gamertag> [Xbox Home, Join Xbox Live, Open Tray] | Media | Settings`) at 100% visual fidelity while 13 hooked `xam.xex` imports on `hud.xex` (`XamShowLiveSignupUI`, `XamShowGamerCardUI`, `XamShowAchievementsUI`, `XamShowFriendsUI`, `XamShowMessagesUI`, `XamShowMarketplaceUIEx`, `XamShowPartyUI`, etc.) route every online action directly to Universal Console Hub.
3. **XAM System UI Exclusive Lock (`0x00000005 ERROR_ACCESS_DENIED`)**:
   - While `hud.xex` is open on screen, `xam.xex` holds the System UI mutex; invoking `XamShowMessageBoxUI` (`0x2CA`) or `XamShowKeyboardUI` (`0x2C1`) directly from inside a `hud.xex` hook returns `ERROR_ACCESS_DENIED (0x00000005)`.
   - **Solution**: `SpawnConsoleBlade(..., from_hud_module)` records `g_blade_from_hud = true` exclusively when triggered from a `hud.xex` import hook. When `ShowNativeMessageBoxBlocking` or `ShowNativeKeyboardBlocking` receives `0x00000005` while `g_blade_from_hud` is `true` and `GuideSysReqCallback() != 0`, it atomically clears `g_blade_from_hud` (`exchange(false)`), dismisses the open Guide overlay once via `kernel::xboxkrnl::GuideDeliverXenonButton(0x10000000u, 0u, 0u)`, waits `600ms` for XAM to release the System UI lock, and retries seamlessly — allowing direct clicks (`Settings -> Profile`, `Games & Apps -> Achievements`, etc.) inside the real Xbox Guide to transition straight into authentic Xbox 360 Hub blades without interfering with the ~400ms close animation of chained `XamShowMessageBoxUI` child dialogs.
4. **Pre-Sign-In `XNotifyQueueUI` Pool Initialization**:
   - Polling `/api/v1/console/notifications` before `user 0` completes sign-in caused `XNotifyQueueUI` to return `0x8007000E` (`E_OUTOFMEMORY`).
   - **Solution**: `QueueNativeToast` now waits for completion and returns `bool` (`rc == 0`), background notification delivery waits for `g_user0_signed_in == true`, and notification IDs are only added to `delivered_notification_ids` once `XNotifyQueueUI` returns `ERROR_SUCCESS`.

## 3. Architecture & Security Decisions

1. **Process-Private Bearer Token Authentication (`UCH_LIVE_BRIDGE_TOKEN`)**:
   - `LaunchCommand` gains `#[serde(skip)] pub env_vars: Vec<(String, String)>` (`src-tauri/src/domain/emulator.rs`), passed directly to `tokio::process::Command::env` in `live_runner.rs` and `process_manager.rs` so secrets are never serialized to IPC, UI, or CLI argument logs.
   - `LiveSessionOrchestrator::append_uch_live_bridge_args` issues a 24-hour session token stored strictly as a SHA-256 hash in `xbox_live_auth_sessions` (`device_label = 'Xenia Guide HUD Console Bridge'`) and injects the raw token exclusively via child env var `UCH_LIVE_BRIDGE_TOKEN`.
   - `uch_live_bridge.cc` reads `UCH_LIVE_BRIDGE_TOKEN` once via `GetEnvironmentVariableW` (never logging it) and sends `Authorization: Bearer <token>` over loopback WinHTTP (`127.0.0.1` / `localhost` / `::1` only).
   - `xbox_live_http_server.rs` validates the Bearer token on all `/api/v1/console/*` routes via `verify_console_auth`, returning `401 Unauthorized` on invalid, revoked, or expired tokens, updating `last_used_at`, and reporting `authVerified: true` in `/api/v1/console/bootstrap`.
2. **Honest Gamerscore Separation & Real Friends Only**:
   - `/api/v1/console/profile` and `/api/v1/console/bootstrap` explicitly separate `emulatorGamerscore` (unlocked via real `.gpd` / `AchievementManager::EarnAchievement`) from `localGamerscore` (Hub-local entries), never fabricating Gamerscore or fake friends.
   - `/api/v1/console/friends` exposes only real profiles in `xbox_live_profiles`, mutual friendships in `xbox_live_friends`, and incoming/outgoing requests in `xbox_live_friend_requests` (`/friends/request`, `/friends/respond`, `/friends/remove`, `/friends/check`).
3. **Xbox 360 Game Integration (`uch_live_hook_games = true`)**:
   - `uch::InstallModuleXamHooks` safely hooks non-excluded game modules (`is_game = true`, skipping low-level system DLLs and skipping `NetDll_XNetGetEthernetLinkStatus` to avoid breaking offline title init), covering identity, privilege, membership tier, `XamUserAreUsersFriends`, Guide UI blades, and `NetDll_XHttpConnect` blocking.
   - `Emulator::LaunchXexFile` / title boot invokes `uch::NotifyTitleLoaded(title_id, title_name)` to switch Hub presence to `playing` (with `titleIdHex` / `titleName`) and return to `in_dashboard` on Dashboard boot.
   - `AchievementManager::EarnAchievement` (`src/xenia/kernel/xam/achievement_manager.cc`) invokes `uch::NotifyAchievementUnlocked(...)`, displaying an authentic native Xbox 360 achievement toast (`notifyType = 27`) and posting `origin = Emulator` to `POST /api/v1/console/achievements/unlock`.
   - HLE fallbacks in `src/xenia/kernel/xam/xam_user.cc` (`XamUserCheckPrivilege_entry`, `XamUserAreUsersFriends_entry`) ensure titles running outside LLE `xam.xex` also honor Universal Xbox Live Gold privileges and real Hub friendships.
4. **Offline Mode & Disconnect Resilience**:
   - If the Universal Console Hub server stops mid-session, `uch_live_bridge` catches WinHTTP failure cleanly with exponential backoff (`base_interval .. 18s`), displays a native Xbox 360 `Universal Xbox Live - Offline` blade with a `Reconectar` option when online blades are invoked, keeps `hud.xex` and running games 100% responsive, and automatically reconnects + pops `Universal Xbox Live reconectado` when the Hub returns.

## 4. Consequences

- Players open the authentic Xbox 360 Guide via the controller Guide button (`0x0400`) in Dashboard and games, click directly into Universal Xbox Live blades (`Perfil & Conquistas`, `Amigos & Pedidos`, `Mensagens`, `Marketplace`, `Grupos & Presenca`), and control every interaction with the Xbox 360 controller (`D-Pad`, `A`, `B`, `LB`, `RB`, virtual keyboard).
- Zero Microsoft servers are contacted (`NetDll_XHttpConnect` blocked + loopback-only enforcement), zero secrets leak to CLI args or logs, and all state persists across Xenia restarts in SQLite v6.

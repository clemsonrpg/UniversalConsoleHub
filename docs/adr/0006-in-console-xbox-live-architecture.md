# ADR 0006 — In-Console Universal Xbox Live Architecture (`dash.xex` / `hud.xex` / `xam.xex` ↔ Xenia Guide HUD Fork ↔ Universal Console Hub)

- **Status**: Accepted (Course Correction)
- **Date**: 2026-11-27
- **Supersedes (UI Direction)**: Reclassifies the React views introduced in commits `cf52c2d`, `01fb5c1`, and `19080ab` strictly as Hub Server Administration / Companion Panels, NOT as the Xbox Live user experience.

## 1. Context & Mandatory Direction

Universal Console Hub runs the real Xbox 360 Metro 17559 Dashboard (`dash.xex`), real LLE `xam.xex`, real Xbox Guide (`hud.xex`), `Xam.Community.xex`, `gamerprofile.xex`, and `AvatarEditor.xex` via `c373z/xenia-guide-hud` (`xam-lle-dashboard`).

Previous commits built genuine backend infrastructure (SQLite v6 / 42 `STRICT` tables, loopback HTTP/1.1 API on `127.0.0.1:36090`, SHA-256 resumable downloader, `.gpd` live watcher), but exposed most interactions through React screens inside the Hub app rather than **inside the emulated Xbox 360 environment**.

### Non-Negotiable Constraints
1. **Primary Experience Lives Inside Xbox 360**: Users navigate Metro 17559 Dashboard (`dash.xex`) and Xbox Guide (`hud.xex`) exclusively with the Xbox 360 controller — never minimizing Xenia to use React pages for Xbox Live features.
2. **Zero Official Microsoft Xbox Live**: Never connect to Microsoft servers, never implement Microsoft login, never bypass proprietary DRM or official authentication, and never commit proprietary firmware/BIOS/XEX/ROMs/keys.
3. **End-to-End Proof Requirement**: Every feature claimed to work inside the console must execute the real path:
   `DASHBOARD XBOX 360 (dash.xex / hud.xex / xam.xex) → XENIA (uch_live_bridge) → HUB SERVICES (127.0.0.1:36090 + SQLite v6) → RESPOSTA VISÍVEL DENTRO DO XBOX 360`.

## 2. Audit of Prior Commits (`cf52c2d`, `01fb5c1`, `19080ab`)

| Component | Disposition | Reason |
|---|---|---|
| SQLite v6 schema (`0006_xbox_connected_ecosystem.sql`), `xbox_live_repo.rs`, `xbox_connected_repo.rs` | **KEEP & REUSE** | Core persistent server storage for profiles, friends, messages, sessions, catalog, downloads, auth, and audit logs. |
| `XboxLiveHttpServer` (`127.0.0.1:36090`) | **KEEP & EXTEND** | Add console-facing `/api/v1/console/*` endpoints directly queried by Xenia (`layer = 'xenia_process'`). |
| `XboxConnectedService` (downloader with HTTP `Range`, SHA-256 verification, `.bak` safe Xenia installer) | **KEEP & WIRE TO CONSOLE** | Invoked directly when the player triggers downloads from inside the Xbox 360 console. |
| `LiveSessionOrchestrator` (`.gpd` watcher, profile slot-0 sync, `AvatarEditor.xex` launcher) | **KEEP & EXTEND** | Pass `--uch_live_api_url` / `--uch_live_enabled` / `--uch_live_profile_xuid` to Xenia automatically. |
| React UI (`XboxAvatarRenderer.tsx`, `XboxConnectedPanels.tsx`, `UniversalXboxLivePage.tsx`) | **RECLASSIFY AS ADMIN/COMPANION** | Strictly labeled as Hub Server Control / Companion Console; never presented as the in-console Xbox Live experience. |

## 3. Technical Investigation Findings (`c373z/xenia-guide-hud` + Retail 17559 LLE)

Live boot tracing (`live_auth_probe.log`) and source inspection of `c373z/xenia-guide-hud` (`xam-lle-dashboard`, commit `9498cff9`) established:

1. **Real LLE `xam.xex` Binding**: With `lle_xam = "SYS:\\xam.xex"` and blank `lle_xam_scope`, `dash.xex`, `hud.xex`, and `Xam.Community.xex` bind directly to real PowerPC `xam.xex` (mapped at `0x815F0000..0x81C00000`), bypassing HLE `xam_net.cc` and `xam_user.cc`.
2. **Why `xam.xex` Currently Reports Offline**: `xboxkrnl::NicAttach` (`src/xenia/kernel/xboxkrnl/xboxkrnl_misc.cc`) intentionally reports `(wired, no cable)`, so `xam.xex`'s internal `XNETY`/`XHTTPY` stack never brings up a link.
3. **Proven Safe Interception Mechanism Already in `xenia-guide-hud`**:
   - **Import Thunk Interception** (`Emulator::GuideInstallXamImportTrace` in `src/xenia/emulator.cc:876–955`): Replaces any loaded module's `xam.xex` import thunk (`lis r11, hi; ori r11, r11, lo`) with `0x44000042` (`extern-call`) + `0x4E800020` (`blr`) and binds a host C++ `GuestFunction::ExternHandler` while preserving the original LLE target address (`im.real`).
   - **Native Console Notifications** (`Emulator` calling real `xam.xex` ordinal `0x290` `XNotifyQueueUI` on a guest `XHostThread`): Renders authentic Xbox 360 green system toasts with chime and UTF-16BE text directly inside Metro 17559, Guide, and games.
   - **Native Console Dialogs & Keyboard** (`xam.xex` ordinals `0x2CA` `XamShowMessageBoxUI` / `0x2C1` `XamShowKeyboardUI` / `0x2E9` `XamShowMessageBox`): Native controller-driven Xbox 360 system UI rendered by `xam.xex` + `huduiskin.xex` + `ximecore.xex` (zero React, zero ImGui).
   - **Direct `winhttp` + `rapidjson` Linking**: `xenia_canary.exe` already links `winhttp` and bundles `rapidjson` for host HTTP/JSON calls (`src/xenia/app/game_library_art.cc`).
   - **D3D12 Windows Native Build**: Local Visual Studio 18 BuildTools (MSVC 14.52) + Windows SDK `10.0.26100.0` (`fxc.exe`) + CMake + Ninja can compile `xenia_canary.exe` locally with optional `-DXENIA_ENABLE_VULKAN=OFF` (matching user's active `gpu = "d3d12"` config).

## 4. Target Staged Architecture (`uch_live_bridge`)

A clean, modular C++ bridge (`src/xenia/kernel/uch_live_bridge.{h,cc}` in our local fork of `c373z/xenia-guide-hud`, documented as clean patches under `docs/xenia-fork/` without committing any binaries or proprietary assets) connects Xbox 360 runtime execution directly to Universal Console Hub's loopback API (`http://127.0.0.1:<port>`):

### Strict Security & Authenticity Guardrails
- **Loopback-Only Enforcement**: `uch_live_bridge` strictly validates that `--uch_live_api_url` targets `127.0.0.1` or `localhost` only; refuses any Microsoft or arbitrary remote host.
- **No Fake React Shells**: Every interactive social/marketplace/session screen inside Xenia uses real Xbox 360 system software (`dash.xex`, `hud.xex`, `xam.xex` `XNotifyQueueUI`, `XamShowMessageBoxUI`, `XamShowKeyboardUI`, `AvatarEditor.xex`, and `hdd\Partition1\Content` + `BoxArt`).

### Staged Implementation Plan
1. **Stage 1 — Live End-to-End Integration Proof (`DASHBOARD → XENIA → HUB → CONSOLE`)**:
   - Hub exposes `/api/v1/console/bootstrap`, `/api/v1/console/notifications`, `/api/v1/console/friends`, `/api/v1/console/messages`, `/api/v1/console/marketplace`, `/api/v1/console/marketplace/download`, `/api/v1/console/sessions`, `/api/v1/console/sessions/create`, `/api/v1/console/presence`, recording every console request in SQLite `xbox_live_network_logs` with `layer = 'xenia_process'`.
   - `uch_live_bridge` connects to Hub at dashboard boot, logs `[UCH-Live]` traffic in `xenia.log`, and dispatches real Hub-sourced notifications via real `xam.xex` `XNotifyQueueUI` (ordinal `0x290`) directly inside Metro 17559!
2. **Stage 2 — In-Console Identity & Live State**:
   - Hooks `dash.xex` / `hud.xex` / `Xam.Community.xex` `xam.xex` imports (`XamUserGetSigninState`, `XamUserGetMembershipTier`, `XamUserGetMembershipTierFromXUID`, `XamUserCheckPrivilege`, `XamUserIsOnlineEnabled`, `NetDll_XNetGetEthernetLinkStatus`) backed by real Hub session state, while keeping native virtual HDD profile sign-in (`hdd\Partition1\Content\<XUID>`) intact.
3. **Stage 3 — In-Console Xbox Guide Social (`Friends`, `Messages`, `GamerCard`, `Presence`, `Notifications`)**:
   - Hooks `XamShowFriendsUI` (`0x2BF`), `XamShowMessagesUI` (`0x2C0`), `XamShowPartyUI` (`0x305`), `XamShowCommunitySessionsUI` (`0x30B`) on `dash.xex` and `hud.xex` so selecting **Amigos**, **Mensagens**, or **Grupo** inside the Xbox Guide queries `127.0.0.1:36090` live and presents real Hub friends/presence/messages/sessions inside native controller-driven Xbox 360 Guide dialogs (`XamShowMessageBoxUI` + `XamShowKeyboardUI` for sending messages & creating sessions), plus periodic background polling of Hub notifications pushed to native `XNotifyQueueUI` toasts!
4. **Stage 4 — In-Console Avatar Customization**:
   - Real native `AvatarEditor.xex` launched from inside Metro 17559 (`XamLaunchAvatarEditor`) using user's local `AvatarAssetPack.toc`, saving directly to virtual HDD profile (`hdd\Partition1\Content\<XUID>`).
5. **Stage 5 — In-Console Marketplace Backed by Hub Catalog & Downloader**:
   - Hooks `XamShowMarketplaceUIEx` (`0x2E8`) / `XamShowMarketplaceUI` (`0x2C7`) so accessing Marketplace from the Dashboard or Guide queries `GET /api/v1/console/marketplace`, lets the player browse & trigger real SHA-256 verified downloads via `POST /api/v1/console/marketplace/download`, installs into Xenia HDD (`Content` / `BoxArt`), and pushes a native Xbox 360 `XNotifyQueueUI` download-complete notification!
6. **Stage 6 — Expanded XHTTP / EPIX Telemetry & Online Services**:
   - Instruments `NetDll_XHttp*` imports on `dash.xex` so any HTTP traffic attempted by Metro 17559 is strictly prevented from contacting Microsoft servers and redirected/logged through Universal Console Hub's local API.

## 5. Consequences
- Users experience Universal Xbox Live **directly inside Metro 17559 and Xbox Guide using their Xbox 360 controller**.
- Universal Console Hub acts honestly as the **independent local Xbox Live server & infrastructure**, with real observable `xenia_process` logs in SQLite and `[UCH-Live]` logs in `xenia.log`.
- Original `emulators/XENIA_GUIDE_HUD/xenia_canary.exe` is always backed up as `xenia_canary.exe.orig.bak` before deploying a custom-built `xenia_canary.exe`; zero emulator binaries or proprietary files are ever committed to Git.

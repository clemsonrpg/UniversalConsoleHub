# Universal Console Hub — Confirmed Technical Findings (Shared Memory)

> **Rule**: Only **runtime-verified or disassembled/measured facts** belong here. Never record hypotheses as facts. Every specialist MUST check this file before running diagnostic Python/PowerShell scripts or re-reading large files.

---

## 1. Retail 17559 `dash.xex` / `dash.bin` Memory Map & Archive Formats
- **Cached dump**: `dash.bin` (base VA `0x92000000`) is cached in session scratch; never re-dump unnecessarily.
- **Confirmed `dash.xex` XUIZ sections (in guest RAM)**:
  - `luaxbox`: `0x92A81080` (`77,654 B`, file offset `0xA81080`)
  - `socxzp`: `0x92AC2680` (file offset `0xAC2680`, 302 files — XUI scenes/textures for Social)
  - `soclua`: `0x92ADE280` (`241,452 B`, file offset `0xADE280`, 43 files — Social Lua 5.1.4 bytecode)
  - `dashlua`: `0x92FD1E80` (`149,634 B`, file offset `0xFD1E80`)
- **XUIZ container binary format**:
  - Header (22 bytes, big-endian): `magic("XUIZ")`, `ver(u32)`, `fsize(u32)`, `hdr_extra(u32)`, `dir_size(u32)`, `nfiles(u16)`.
  - Data region starts at `base + 22 + dir_size`.
  - Directory entries start at `base + 22`: `size(u32 BE)`, `offset(u32 BE)`, `name_len(u8)`, followed by **`name_len` ASCII bytes** (NOT UTF-16BE).
- **XUR5 (`*.xur`) string table**: element/object IDs inside `STRN` are ASCII.
- **Built-in Retail 17559 Lua exception tracer** (zero rebuild needed):
  - Pass `--trace_dash_lua=928E4A00,928F6DE0,928E47D0` to `xenia_canary.exe` (`luaD_throw`, `Sleep`, `lua_yield` VAs for Retail 17559). Logs exact `GuideLua: throw #N ... chainlr ...` with C++ return addresses.

---

## 2. Retail 17559 Lua 5.1.4 & `soclua` Runtime Rules (CRITICAL — Saves Hours)
1. **Coroutine Requirement for `Xbox.System.GetLiveHiveValue`** (`luaxbox.cpp` @ `0x928FDCB4` → `luautil.cpp` @ `0x928F3C24` `"This function must be called from a coroutine"`):
   - Calling `Xbox.System.GetLiveHiveValue(...)` synchronously inside a XUI `Press` handler throws a silent Lua error.
   - ALWAYS call `GetLiveHiveValue` inside a scene coroutine (`self._scene:Start(coro)` or `UpdateUserData()`).
2. **`SlotContainer` Permanent `lua_State*` Lifetime Rule**:
   - `Xbox.PamDash.CreateSlotContainer(...)` (invoked via `_NewButton` during `MeViewScene:Initialize()`) binds the calling `lua_State*` for future button `Execute()` callbacks.
   - **NEVER** call `MeViewScene:New():Initialize()` inside a temporary `Start(...)` coroutine that exits afterward — pressing any button on that scene later causes a `GUEST CRASH` at `0x928DFDFC` (`fault_addr 0x10000154`, dead coroutine `L->ci == NULL`).
   - Always run `MeViewScene:New():Initialize()` and `Driver.HandleNavigateForward(self._scene, s._scene)` on the **permanent main `lua_State*`** (matching authentic Retail `MeViewScene[10]` `l1=112..116`), and defer `GetLiveHiveValue` queries into `UpdateUserData()`'s scene coroutine (`self._scene:Start(coro)`).
3. **Same-App `PamDash.Navigate` Rejection**:
   - Calling `App.UI.NavigateToApp("builtin.social.lua.offline.xzp", ...)` while `soclua` is already active causes `dash.xex` to show modal `: 80004005` (`E_FAIL`) before `CreateMainScene` runs.
   - Use authentic intra-app scene navigation: `Delegate(self, fn)` (`MeViewScene[14]` PC 41–51) + `Driver.HandleNavigateForward(self._scene, s._scene)` (`MeViewScene[10]`) + automatic `B` back via `MeViewScene[26]` (`self._scene:NavigateBack()`).
4. **Lua 5.1.4 Register Preservation Across `OP_CALL`**:
   - Keep all live locals strictly in registers `< OP_CALL` base register (`R0..R2` live, calls at `R3+`), because Lua `OP_CALL` clobbers registers at and above its function register.
5. **`soclua` In-Place Bytecode Budget**:
   - `MeViewScene.lub` original size is `16,892 B`; debug-stripping adjacent `MeYouAvatarSlotBase.lub` (`11,119 -> 7,139 B`) reclaims `+3,980 B` slack (`budget = 20,872 B`). Current patched size: `17,839 B` (`3,033 B` remaining headroom).
6. **`Xbox.System` Lazy Require**:
   - `MeViewScene[0]` (`LoadModules`) does NOT `require("Xbox.System")` (only `ButtonSlotScene` requires it later). Any custom Lua routine reading `Xbox.System` before `ButtonSlotScene` loads MUST call `require("Xbox.System")` first.

---

## 3. Verified Retail 17559 Social, Friends, Parties, Profile & Marketplace Facts
- **`FriendsLayout1.xur`** (`socxzp`): root `FriendsTemplate1`, slots `"1"` (`Grupos`), `"2"` (`Avisos & Atividades`), `"3"` (`Adicionar Amigo`), `"4"`/`"5"`/`"6"` (3D friend avatars), `"Diorama1"`, `"Diorama2"`, `"NoFriendsScene"`.
- **`PartiesLayout1.xur`** (`socxzp`): root `PartiesTemplate1`, children `"1"` (`Iniciar Grupo` / `Gerenciar Grupo`, updated dynamically via `HubSlot:SetButtonName(Util.GetString(81))`), `"2"` (Party Leader 3D avatar `"0.1"`), `"Diorama1"`, `"Diorama2"`, `"PartyPrompt"` (`imagePartiesDisbanded`, `txtNoParties1`, `txtNoParties2`, `imageIcon`).
- **`BubbleR` & `LeaderIcon`**: `UchFriendOnline:<slot>` returns `"0"` (offline/sleeping avatar), `"1"` (online), `"2"` (Party Leader → enables `LeaderIcon` glyph in `BubbleR`).
- **`Theme1` Day & Dioramas**: `DashReadThematicSkin` defaults to `dashpack://Theme1` when `DASHUSER:\ThematicSkin` is absent; VFS symlink resolution fixed; `Diorama1` (wooden crates) and `Diorama2` (brick shopfront) confirmed working in both `FriendsLayout1.xur` and `PartiesLayout1.xur`.
- **Gamertag Rename (`P1.4`)**: Native Retail `vk.xex` invoked via LLE `XamShowKeyboardUI` (`0x2C1`), hooked from `gamerprofile.xex` (`0x9010D030`), validated (`1..15` chars), persisted to SQLite (`POST /api/v1/console/profile/settings`) + local STFS `Account` via LLE `XamProfileRenameAccount` (`00000000`). Use `XNotifyQueueUI` type **`3u`** (`XNOTIFY_GENERIC`) — type `2u` appends friend-request text.
- **Party API JSON Schema (`P1.2`)**: `GET /api/v1/console/party?xuid=...` returns **top-level** fields (`inParty`, `partyId`, `isLeader`, `leaderGamertag`, `leaderXuid`, `members[]` with `role: "leader"`, `maxMembers`, `gameTitle`, `pendingInvites`, `openParties`, `voiceChatSupported: false`). Both top-level and legacy nested `"party"` forms are parsed by `uch_live_bridge.cc`.
- **DLC / STFS Tile Fallback (`P1.5`)**: `xbox_package_inspector.rs` enforces `is_valid_decodable_image` (PNG sig + 13B `IHDR` + `32..=2048` dims + `IDAT` + `IEND`, or JPEG `>= 256 B`). Invalid/missing covers in `universal_live_epix.rs` emit native `<deepasset><format>EpixScene</format><path>EsLiveTile</path><param>common://ico_64x_gameaddon.png</param></deepasset>`.
- **Already Completed & Verified (DO NOT Re-Audit Unless Directly Modified)**: `P0.1`, `P0.2`, `P1.1` (`Theme1` + Dioramas + VFS symlinks + `U+E00A` glyph), `P1.2` (`PartiesLayout1.xur` + Universal Live Party 3D stage), `P1.3` (`XuiGamerCard` + `XOVERLAPPED` + Guide Gamerpic + `BubbleR`), `P1.4` (`vk.xex` Gamertag rename), `P1.5` (DLC native fallback visual).

---

## 4. Windows Build & Runtime Environment Facts
- **Visual Studio Toolchain**: `C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools` (NOT VS 2022!) with Ninja Multi-Config (`CMake\Ninja`) and `emulators/xenia-guide-hud-src/build_uch.bat`.
- **Xenia Release binary deploy path**: `emulators/xenia-guide-hud-src/build/bin/Windows/Release/xenia_canary.exe` → `emulators/XENIA_GUIDE_HUD/xenia_canary.exe`.
- **Rust Release binary**: `src-tauri/target/release/universal-console-hub.exe` (built with `cargo build --release --features custom-protocol`).
- **Compiler caches**: `sccache`, `ccache`, `lld-link`, `fastbuild` are NOT currently installed on this workstation.
- **Cold-boot Windows Defender scan delta**: The first launch of `xenia_canary.exe` immediately after overwriting the binary takes ~1–3s longer at Sign-In; capture scripts use `25s`/`27s` Sign-In offsets to pass reliably on the first post-build run.

---

## 5. Confirmed Findings From FASE 6 Multi-Agent Audit (`2026-12-01`)
- **EPIX Branding Hygiene (`uch-research-authenticity`, `universal_live_epix.rs` L1–3710)**: Static audit confirmed **zero** `"Universal Live"` or `"UCH"` strings appear in any visible EPIX `<name>` or `<description>` tag across all 5 XML builders (`dashhome`, `marketplace`, `category`, `item_detail`, `lan`). `/api/v1/universal-live` appears strictly inside internal loopback HTTP URLs (`L219`, `L1414`, `L1591`, `L1782`, `L2491`).
- **`uch_live_bridge.cc` Section & Split Map (`uch-performance-build`, 11,333 lines / 475,885 bytes)**:
  - `L91–L1577` (1,487L): State, WinHTTP loopback client, RapidJSON/UTF-16 helpers, XAM blocking dialogs, Phase B Achievement Outbox/SPA/GPD sync.
  - `L1579–L4051` (2,473L): Interactive native Console Blades (`Friends`, `Messages`, `Marketplace`, `LAN`, `Sessions`, `EditGamertag`, `Party`, `Beacons`, `HubPortal`).
  - `L4053–L8034` (3,982L): LLE `xam.xex` import thunk hooks (`DispatchThunkHook` alone is `L4161–L7695` = 3,535L).
  - `L8036–L8891` (856L): Public Bridge API + `ResolveLiveHiveValue` (`L8274–L8614`).
  - `L8893–L11094` (2,202L): `InstallModuleXamHooks` + Retail 17559 `soclua` Lua 5.1.4 RAM patcher (`L9258–L11094` = 1,837L).
  - `L11096–L11333` (238L): `StartBackgroundBridge` + `Shutdown`.
  - **CMake auto-discovery**: `emulators/xenia-guide-hud-src/src/xenia/kernel/CMakeLists.txt:2` uses `xe_platform_sources(... RECURSIVE)` (`cmake/XeniaHelpers.cmake:17–35` `GLOB_RECURSE` without `CONFIGURE_DEPENDS`), so a 4-TU split (`uch_live_http_state.cc`, `uch_live_console_blades.cc`, `uch_live_xam_hooks.cc`, `uch_live_social_lua_patcher.cc`) needs zero `CMakeLists.txt` edits — only a one-time CMake reconfigure.
- **Tier-1 Targeted Rust Unit Test Speed (`uch-testing-qa`)**: `cargo test --lib xbox_package_inspector` (4/4) completed in `12.03s` and `cargo test --lib universal_live_epix` (5/5, warm) completed in `1.50s` (`13.53s` combined vs `87.0s` baseline `cargo test` average).

---

## 6. Confirmed Findings From Multi-Agent Batch 1 (`2026-12-01`)
- **Retail 17559 `common://` (`dashcomm`) Icon Catalog (`uch-marketplace-content`, `dash.bin @0xD27680`, Read-Only)**:
  - `dashcomm` XUIZ v3 (`994,473 B`, 493 unique files, 166 `ico_*` PNGs) is the Retail 17559 `common://` archive; lookup is proven case-insensitive by Retail `dashhome-offline.xml` and `dash.bin`.
  - Contains **28 `ico_96x_*` PNGs** (including `ico_96x_gameaddon.png`, `ico_96x_gamedemo.png`, `ico_96x_changeTheme.png`, `ico_96x_CustomizeAvatar.png`, `ico_96x_installedgame.png`, `ico_96x_controller.png`, `ico_96x_gond.png`) and **68 unique `ico_64x_*` PNGs** (including `ico_64x_privacy.png`, `ico_64x_network.png`, `ico_64x_globe.png`, `ico_64x_cancel.png`, `ico_64x_games.png`, `ico_64x_Marketplace.png`, `ico_64x_gameAddOn.png`).
  - `ico_64x_gameextensions.png` exists ONLY in `SharedUI` (`@0xF08F80`, NOT `common://`) and `ico_96x_marketplace.png` does NOT exist anywhere in Retail 17559 `dash.bin` — both were replaced with verified `common://` assets in `universal_live_epix.rs` and guarded by `all_emitted_common_icons_exist_in_verified_retail_17559_dashcomm_catalog` (`8/8` unit tests pass, `0` Clippy warnings, `11/11` Tier-3 integration tests pass).
- **`uch_live_bridge.cc` 4-TU Structural Split Complete & `.ninja_log` Bottleneck Breakdown (`uch-xenia-lowlevel`)**:
  - Original 11,333-line monolith removed and replaced cleanly (11,333 / 11,333 lines preserved, zero functional changes, `uch_live_bridge.h` 100% unchanged) with `uch_live_bridge_internal.h` (264L), `uch_live_http_state.cc` (2,617L), `uch_live_console_blades.cc` (2,540L), `uch_live_xam_hooks.cc` (4,427L), and `uch_live_social_lua_patcher.cc` (1,856L).
  - First-try Release build via `scripts/uch_build.ps1 -Target xenia -Config Release -Reconfigure`: **`322.55s`**, `0` code/linker warnings, deployed `xenia_canary.exe` SHA-256 `FC15E56CB6F8290FB8DDDC717D986D9C02AF109E1C28BF1E4D526BDA5B8226F3`.
  - **Measured `.ninja_log` breakdown**: `uch_live_social_lua_patcher.cc.obj` = `7.34s`, `uch_live_console_blades.cc.obj` = `9.33s`, `uch_live_http_state.cc.obj` = `9.92s`, `uch_live_xam_hooks.cc.obj` = `10.18s` (all 4 parallel = **`10.72s`**), `xenia-kernel.lib` = `8.39s`, final `xenia_canary.exe` link (`/LTCG` + `/INCREMENTAL:NO`) = **`292.10s` (`93.9%` of total Xenia Release build time)**.

---

## 7. Confirmed Findings From LOTE 2 (`2026-12-01`)
- **Xenia Linker Bottleneck Root Cause & `RelWithDebInfo` Dev-Fast Solution (`uch-performance-build`)**:
  - `link.exe /TIME` on distribution `Release` (`3.24 GB` of `/GL` CIL libs across 44 static libraries) proved **`/LTCG` whole-program codegen is `99.77%` (`328.31s` / `329.08s`)** of link time (`OptRef` `0.08s`, `OptIcf` `0.49s`, PDB emit `0.77s`). `/CGTHREADS:8` saved only `-1.6%` (`-5.29s`) — rejected; distribution `Release` remains 100% byte-for-byte untouched.
  - **VS 18 `link.exe 14.52.37029.0` removed `/DEBUG:FASTLINK`** (`warning LNK4315`, falls back to `/DEBUG:FULL`); use standard `/debug` cleanly instead.
  - Added 4th Ninja Multi-Config **`RelWithDebInfo`** in `emulators/xenia-guide-hud-src/CMakeLists.txt` (`/O2 /Ob2 /DNDEBUG -MD -Z7`, NO `/GL`/`/LTCG`, `/debug /INCREMENTAL`) + `scripts/uch_build.ps1 -Target xenia -Config RelWithDebInfo` (never overwrites `XENIA_GUIDE_HUD/xenia_canary.exe` unless `-DeployDev` is passed).
  - **Measured Speedup**: Warm 1-TU link dropped from **`292.10s` -> `0.97s`–`1.03s`** (**`283x–301x` faster**); end-to-end 1-TU build dropped from **`322.55s` -> `22.78s`** (**`14.2x` faster**). Verified Release CRT (`-MD`) via `dumpbin /dependents` and live D3D12 Retail 17559 boot (`0` crashes, `0` warnings).
- **Retail 17559 Native Party Architecture (`uch-xbox-dashboard`, `socxzp @0xAC2680` & `soclua @0xADE280`)**:
  - `PartiesLayout1.xur` (`865×398`) holds Slot `"1"` (`174×130` button) + Slot `"2"` (`379×269` Party #1 overview) + `PartyPrompt` + `Diorama1`/`Diorama2`; `PartiesLayout2.xur` (`865×398`) is Page 2 overflow for Party #2 & #3 (`Slot "1"` & `Slot "2"` `379×269`, no button, no `PartyPrompt`).
  - Individual 2–8 Party Member roster uses **`partydetails.xur`** + **`partydetailsbuttons.xur`** (`265×398`, 3 stacked `174×130` Metro buttons: Slots `"1"`/`"2"`/`"3"`) + **`friendslayout2.xur`** ×2 (`865×398`, 4 `222×274` 3D avatar slots `"2"`..`"5"` per panel = **8 simultaneous 3D avatars**, natively scrollable via `MeViewScene[15]/[16]/[27]`).
  - `AvatarSlotScene.xur` (`3,578 B`) has `BubbleR`/`LeaderIcon` (`Leader.png`)/`txtGamertag`/`txtPresence`/`GameIcon` and **no mic/voice icon**.
  - Verified PT-BR `socxzp/strings.xus` (`XUIS v0x0202`) Party IDs: `65`/`108` `"Entrar no Grupo"`, `66` `"Convidar ao Grupo"`, `69` `"Deseja sair do seu grupo?"`, `70` `"Entrar no Jogo"`, `76`, `77`/`78` `"Sair do Grupo"`, `81` `"Gerenciar Grupo"`, `104`–`106`, `112` `"Grupos"`, `147` `"Iniciar Grupo"`, `155` `"grupos"`, `156` `"detalhes do grupo"`, `161` `"Mostrar Grupo"`.
  - No standalone `party.xex`/`Guide.Party.xex` exists in `systems/17559/`; online `PartiesScene.lub` lived in `L.Dash.Social.lex`.
- **Retail 17559 `epix/lan.xml` Template Geometry (`uch-testing-qa` + `uch-marketplace-content`)**:
  - `Template20HD.xur` (Slot 1 = `707 px` wide) caused ~20 px focus-zoom overlap over Slots 2–4 captions in `Settings -> Online Safety`; switched to authentic Retail `SETTINGS` template **`epix://Template6HD.xur`** (`800×398`, uniform `197×197` grid with `4 px` gutters, Slots `1..4` clean top row).
  - Live D3D12 smoke boot confirmed **zero regressions** from the 4-TU `uch_live_bridge` split (`89` `dash` XAM hooks, `soclua` RAM patches, HTTP 200 loopback, Home/Friends/Parties 3D stage, Product Detail `OVERVIEW`).

---

## 8. Confirmed Findings From Game Launch & Avatar Store Crash Fix Batch (`2026-12-01`)
- **Universal `TitleSwitch` Crash Root Cause (Call of Duty BO3 `4156091D`, Minecraft `584111F7`, ANY game, and `dash.xex -> AvatarEditor.xex`)**:
  - Confirmed bit-for-bit across user's Call of Duty BO3 log (`emulators/XENIA_GUIDE_HUD/xenia.log:20038`) and live Minecraft repro (`L20704`): `GUEST CRASH` at `PC 00000000` (`host A0000202`, `thread ''`, `fault_addr 0x45DFFFFFF0`) followed by re-entrant `HOST FAULT` inside `xe::Emulator::ExceptionCallback` (`src/xenia/emulator.cc:4815`, `ectx->lr` at `+0x130` → `0x45E0000130`) on an already-destroyed `XThread`.
  - **Exact Mechanism**: `ExTerminateTitleProcess` closed ~300–320 title handles via `ObjectTable::CloseHandlesOwnedBy(X_PROCTYPE_TITLE)`. `ObjectTable::FindFreeSlot` (`object_table.cc:59–77`) never advanced `last_free_entry_`, immediately recycling the lowest closed title slot (`F80002D4` / `F8000300`) when `VdEngines: graphics notification 5` spawned XAM's persisted-display system worker `XThread` 2 ms later. XAM's later `notify 81696328` title-terminate callback closed that stale handle ID via `NtClose()`. Because `XThread::Create()` only called `RetainHandle()` without holding an `XObject` pointer reference (`Retain()`), that stale `NtClose()` destroyed the running `XThread` (`~XThread()` freed `thread_state_` and unmapped its guest stack). On the new title's `VdEngines: graphics notification 4`, the freed thread executed `VdShutdownEngines`, returned to JIT thunk `0xA0000202`, and crashed Xenia with a fatal modal dialog.
  - **Root-Cause Fixes**:
    1. `xthread.h` / `xthread.cc`: `XThread::Create()` and `XThread::Restore()` acquire BOTH `Retain()` + `RetainHandle()` guarded by atomic `self_ref_held_`, released once via `ReleaseSelfReference()` on exit/termination/failure; `~XThread()` nulls `thread_state_`.
    2. `object_table.cc`: `FindFreeSlot()` advances rotating cursors (`last_free_entry_` / `last_free_host_entry_`) across the 16,384-slot handle table, eliminating immediate handle-ABA recycling after `ExTerminateTitleProcess`.
    3. `xobject.h` / `xobject.cc`: guarded `handle()`, `RetainHandle()`, `ReleaseHandle()`, and `Delete()` against empty `handles_`.
    4. `emulator.cc`: null-safe `early_thread->thread_state()` check in `ExceptionCallback`.
    5. `uch_live_xam_hooks.cc`: reuse existing `g_slots` entries for `DashGetCachedUserAvatarMetadata` (`0x9225C158`) and `DashReadThematicSkin` (`0x92182268`) on `dash.xex` reload across title switches.
- **Avatar Store `FindGames` (`Estilos de Jogos` / `storelist:alltitles`) UUID Prefix Fix**:
  - `universal_live_avatar_store.rs:520` previously emitted bare `<id>{mid}</id>` in `FindGames`, whereas Retail 17559 `AvatarEditor.bin` expects `urn:uuid:` (matching `FindGameOffers` and `PurchaseHistory`). Fixed to `<id>urn:uuid:{mid}</id>` and guarded by unit test `catalog_find_games_emits_urn_uuid_prefix_for_avatar_editor`.
- **Verified Distribution `Release` Binaries (`2026-12-01`)**:
  - `emulators/XENIA_GUIDE_HUD/xenia_canary.exe` (`/O2 /Ob3 /GL /LTCG`): `SHA-256 = 37BD772A056115A036EB4EA4E8131F1CF38E2F4D23C5B5D5A17392B2A1B8A115`.
  - `src-tauri/target/release/universal-console-hub.exe`: `SHA-256 = 3B3568B7CAEDE0291876DCFA6CE962CA4A59187A94DDEB048CD79B3358521043`.
  - Live D3D12 verification (`REAL_FAULT_COUNT=0`): **Minecraft (`584111F7`)** (`crashfix_minecraft.png`), **Call of Duty: Black Ops III (`4156091D`)** (`crashfix_cod_bo3.png`), and **Avatar Marketplace (`Loja Xbox Avatar` -> `Adquirir (Grátis)` -> `Todos` -> `Para a Parte Superior` -> 3D Try-on)** on final distribution `Release` binaries (`crashfix_avatar_store_home.png`, `crashfix_avatar_store_buy.png`, `crashfix_avatar_store_tryon.png`).

---

## 9. Confirmed Findings From ETAPAS 1–4 (Native Party 3D + Real Xbox 360 Multiplayer, `2026-12-02`)
- **Retail 17559 `FriendsLayout2.xur` Exact Child IDs (`socxzp`)**:
  - Actual child slot IDs are **`"1"`, `"2"`, `"3"`, `"4"`** (at `x = 0, 222, 444, 666`), plus `"Diorama1"` / `"Diorama2"`. The string `"5"` in `STRN` is ONLY a `NavRight` target property, NOT a child object ID.
  - Confirmed live in D3D12 with 4 simultaneous 3D Party Avatars across `partydetails.xur` + `partydetailsbuttons.xur` + `FriendsLayout2.xur` ×2 (`etapa2_partydetails_4avatars_leader.png`, `etapa2_partydetails_4avatars_member.png`, `etapa2_partydetails_panel2_offline.png`, `REAL_FAULT_COUNT=0`).
- **LLE `XamSessionCreateHandle` / `XamSessionRefObjByHandle` Pass-Through Requirement**:
  - Game XDK wrappers invoke `ObDereferenceObject(pObj)` directly on the object pointer returned by `XamSessionRefObjByHandle` (e.g., right after `XSessionJoinLocal 0x000B0012`). Returning a fake unmapped pointer (`0x55430001`) causes an immediate `HOST FAULT`. Passing both exports through to real LLE `xam.xex` (`slot->real_addr` via `ExecuteRaw`) yields genuine kernel `OBJECT_HEADER` objects (`0x00015DD0` / `0xF80018EC`) with zero faults; `UchLiveSession` keys directly on that real `obj_ptr`.
- **Minecraft: Xbox 360 Edition (`584111F7`) Exact QNet / XSession / QoS Contract (Disassembled & Live-Verified)**:
  - Uses QNet over **VDP (`IPPROTO_VDP = 254`) on logical port `1000` (`0x3E8`)**, plus `XFriendsCreateEnumerator (0xFC/0x58020)`, `XSessionSearchByIDs (0xFB/0x000B0060, 92B 0x5C stride)`, `XNetQosListen`, `XNetQosLookup` (**13-arg PPC ABI** — `cProbes` is arg 8!), `XSessionCreate/JoinLocal/JoinRemote/Start/Modify/Leave/MigrateHost/Delete`, and `XInviteGetAcceptedInfo (0xFC/0x58023, 84B 0x54 BE)`.
  - **`XNetStartupParams` Default Filling (`0x824890F8`)**: `IQNet::SetOpt(QNET_OPTION_QOS_DATA_BUFFER, pbData, 232)` calls `NetDll_XNetGetOpt(1, 1, &params, &13)` and verifies `cbData <= params[8] * 4` (`cfgQosDataLimitDiv4`). `HleXNetStartup` / `HleXNetGetOpt(1)` MUST fill zero bytes in `XNetStartupParams` with real Xbox 360 defaults (`[0]=13`, `[8]=255` → `1020 B`), otherwise `SetOpt` fails `0x800710F0` and `XNetQosListen` transmits `0 B`.
  - **`Entrar no Jogo` Filter (`0x8225D288..0x8225D600`)**: requires `dwOpenPublicSlots >= 1`, matching `sessionID`, `XNQOSINFO.bFlags & 0x02` (`TARGET_CONTACTED`), `(bFlags & 0x04) == 0` (`!TARGET_DISABLED`), `cbData == 232` (`GameSessionData`: `netVersion == 0x003E` at `+0x00`, `isJoinable != 0` at `+0xE0`).
  - **Winsock2 `WSA_IO_PENDING` Stack Safety (`0x824B4F38/0x824B4F58`)**: Minecraft QNet passes stack locals for `lpNumberOfBytesRecvd` and `lpFlags` to `WSARecvFrom(..., lpOverlapped)` and returns on `WSA_IO_PENDING`. Async `CompletePendingOverlappedOp` MUST NEVER write to `op.num_recv_ptr` or `op.flags_ptr` (only `op.bufs`, `op.from_ptr`, `op.fromlen_ptr`, `op.ovl_ptr`, `completed_overlapped`, and `XEvent::Set`), or it corrupts the main thread's stack (`PC=8243A238`, `XM_GET_BOUNDS`).
  - **Multi-Client `RegisterSessionRoute` Rule**: Never overwrite `virt_to_nat` entries solely by matching `xnkid` (up to 8 clients share one `XNKID`!); only update remote-host NAT entries by MAC or exact `(ip, port)` and skip when `route` points to our own local host endpoint.
  - **Live Dual-Xenia Proof (`2026-12-02`)**: Two independent Xenia instances + two paired Hubs (`v12`, `66 STRICT` tables, built-in `UCHR` UDP Relay `:36093`) connected `clemson rpg` (Host) and `Spartan117` (Client) into the **same 3D Minecraft world**, exchanging **`4,016` confirmed real bidirectional VDP port `1000` packets (`tx=1029 rx=979` ↔ `tx=979 rx=1029`, 0% loss)**, both showing `joinState=connected` (`2/8`) and BOTH Gamertags rendered in native `"Jogadores no jogo"` on both consoles with `FAULTS=0` (`etapa4_minecraft_*.png`).
- **Call of Duty Per-Title Findings (`uch-cod-specialist` + Live BO3 Test)**:
  - **Black Ops III (`4156091D`)**: Live-verified on 2 instances (`bind logical=1000 -> os=28676/28677`, `FAULTS=0`); base Xbox 360 disc has no Campaign/System Link and requires an official Xbox Live Compatibility Pack + Demonware LSP (`etapa4_cod_bo3_mandatory_update_proof.png`).
  - **BO2 (`415608C3`), MW3 (`415608CB`), BO1 (`41560855`), MW2 (`41560817`)**: Native **System Link** uses UDP/VDP ports `1000` & `3074`, broadcast discovery + QoS + `XNetXnAddrToInAddr` (now fully supported in `uch_xnet_lan`, with clean offline `XNetTsAddrToInAddr` for Demonware LSP probes); Xbox Live public matchmaking requires proprietary Demonware servers.
- **Verified Final Distribution `Release` Binaries (`2026-12-02`)**:
  - `emulators/XENIA_GUIDE_HUD/xenia_canary.exe` (`/O2 /Ob3 /GL /LTCG`, `405.56s`): `SHA-256 = 24954F9B600BA7FACF3BA4E74425D157B4B6B252D3823F24A7AE39F25F612AB6`.
  - `src-tauri/target/release/universal-console-hub.exe` (`--release --features custom-protocol`, `109.42s`): `SHA-256 = 96DEA5412CB016AEC981257EE516DCF4A7C65E357388A71A21A4240126F83D6C`.

---

## 9. Overnight Mission Hardening, Cross-PC/Internet Multiplayer, CoD Forensics & 10-Minute Live Soak (`2026-12-02`)
1. **Cross-PC & Internet Multiplayer Architecture (`universal_live_udp_relay.rs`, `xbox_lan_network.rs`, `xbox_lan_service.rs`, `universal_live_network_diag.rs`)**:
   - `UCHR` UDP Relay upgraded with `ReflexiveQuery (0x05)` -> `ReflexiveReply (0x06)` (STUN-like NAT/reflexive discovery with zero external dependencies), optional HMAC-SHA256 `AUTH1` 45-byte Relay tickets (`UCH_RELAY_AUTH_SECRET`), source-`SocketAddr` anti-hijack binding, zero-reflection `Ping` (replies `Pong` ONLY to registered `(xnkid, sender_xuid)` matching `src_addr`), `MAX_ROOMS = 64`, `MAX_PEERS_PER_ROOM = 16`, `MAX_RELAY_PAYLOAD_BYTES = 2048`, and per-IP rate limiting.
   - `send_peer_http_json` & `pair_with_peer` support IPv4, DNS hostnames, custom ports, `http://`, and native Windows WinHTTP `https://` reverse-proxy URLs with `WINHTTP_OPTION_REDIRECT_POLICY_NEVER` and bounded response reads; network settings persisted in `application_settings` (stays on SQLite `v12`).
   - Automated diagnostics & field-test engine wired to both Console HTTP (`/api/v1/console/network/{diagnostics,field-test,config}`) and Tauri IPC / Hub `Rede & API` UI (`XboxNetworkAndApiPanel`), strictly separating `local_loopback` vs `same_lan` vs `internet_relay`.
2. **Universal Live Security & Reliability Hardening (`C1–C5`, `H1–H7`, `M1–M5`, `L2–L3`)**:
   - Fail-closed Bearer auth on all `/api/v1/console/*` routes + `Origin` anti-CSRF (`403`) + strict profile/host/leader ownership across XSession, Game Invites, Party Invites, Party actions, Friends, Messages, and LAN sync (`/lan/sync/*` bound strictly to `peer_auth.peer.installation_id`).
   - Unbiased PIN generation (10-min TTL), per-IP brute-force rate limiting (`429 Retry-After` + PIN auto-rotation after 5 failures and after pairing), paired-peer protection against unauthenticated UDP beacons/wrong-PIN downgrades, RFC3339 fail-closed LAN token expiry + 7-day clamping, SSRF guard (`169.254.0.0/16`, multicast, unspecified, local console port), HTTP concurrency semaphores (`64` console / `32` LAN) & strict `413`/`400`/`501` framing, path confinement (`SecurityManager::ensure_within_base`) + console path sanitization (`SYS:\`, `HDD:\`), redacted `Debug` on `LanPeerAuthMaterial` / `RelayConfig`, and SQLite WAL unclean-shutdown recovery (`SQLITE_READONLY_RECOVERY` fallback + `journal_size_limit` + `quick_check` + `Drop` checkpoint).
   - `uch_xhttp_bridge.cc` hardened with `WINHTTP_OPTION_REDIRECT_POLICY_NEVER`, Bearer token pinned strictly to `hub_port`, path traversal (`..`, `%2e`, `\`, control chars) rejected, 16 MB response cap, 4-worker bounded thread pool joined in `Shutdown()`, `QueryHeaders` race fixed, `WriteData` short-write fixed, and query/userinfo log redaction.
   - **Verified by 10/10 real negative security & WAL recovery integration tests** (`src-tauri/tests/xbox_security_negative_integration.rs`) + `76/76` Rust unit tests + `93/93` Layer-2 integration tests + `cargo clippy --all-targets -- -D warnings` (0 warnings) + `44/44` Vitest tests.
3. **Minecraft `584111F7` Full Flows & 10-Minute Live Dual-Xenia Soak (`scripts/uch_minecraft_soak_test.ps1`)**:
   - Binary-verified `invite_only` (`[✓] Só convidados`) hiding (`XamEnumerate` omits `0x10`/`0x100`), live `PollIncomingGameInvites` firing `XN_LIVE_INVITE_ACCEPTED (0x02000002)` -> `XInviteGetAcceptedInfo (0xFC/58023)`, in-game `(X) Convidar Amigos` (`XamShowFriendsUI`) routing to `RunGameInviteSendBlade`, synchronous `XSessionDelete` + `XNetQosListen(RELEASE)`, synchronous `XSessionCreate` error mapping (`403`/`409`/`410`/`VERSION_MISMATCH`), and Party `BubbleR` / `"Convidar Grupo p/ Jogo"` / `"Entrar na Sessão do Grupo"`.
   - **Live 10-Minute Dual-Xenia Soak Proven (`810.29s` dual Xenia, `20/20` consecutive 30s samples)**: Live invite-accept dispatch (`XN_LIVE_INVITE_ACCEPTED`), `20/20` samples `sessionState="in_game"`, `filledSlots=2`, `connectedParticipants=2`, `faultsA=0, faultsB=0`, `earlyA=False, earlyB=False`, zero memory leak (`XeniaA delta = -88.1 MB`, `XeniaB delta = -79.1 MB`, `HubA = 46.3–47.9 MB`, `HubB = 35.5–37.0 MB`), D3D12 sunset proof screenshots (`overnight_soak_10m_host_a.png` / `overnight_soak_10m_client_b.png`), `REM_RAW=0 REM_PROC=0`.
4. **Call of Duty Forensics & System Link Hardening**:
   - **BO3 (`4156091D`) Definitive Proof**: Unpatched retail Xbox 360 disc (`532` files, `70` `.ff` files) contains ZERO playable MP or Zombies map `.ff` FastFiles (`mp_frontend`/`mp_*`/`zm_zod` ship exclusively via mandatory Compatibility Packs `DLC_COMPATIBILITY_PACK_1..4` + TU0 gated by `Engine.DoWeNeedCompatibilityPacks` at `0x82ACE7BC`).
   - **BO2/MW3/BO1/MW2 System Link Fixes Landed**: Fixed `NetDll_XNetReplaceKey` real `(XNKID*, XNKID*)` ABI migrating NAT/routes/QoS, `HleXNetServerToInAddr` offline `WSAHOST_NOT_FOUND`, `HleXNetGetConnectStatus` private/mapped-only `Connected`, `FillGuestFromAddr` Pass 4 covering `logical_system_link_port (3074)`, `NetDll_XNetQosServiceLookup` immediate-offline stub, and binary-verified `XTitleServerCreateEnumerator` (`0xFC / 0x00058039`) immediate 0-entry offline completion in `uch_live_xam_hooks.cc`.
5. **Windows Distribution & Field-Test Tooling**:
   - `src-tauri/tauri.conf.json` schema-verified NSIS config (`resources: []`, zero proprietary assets, `allowDowrades: false`), `scripts/build_windows_installer.ps1` (`-DryRun` & `-VerifyOnly` passing with legal + capability audits), `scripts/uch_field_test_multiplayer.ps1` (live `UCHR` probe + `SECRET_LEAK_CHECK=PASS`), and `scripts/uch_minecraft_soak_test.ps1`.

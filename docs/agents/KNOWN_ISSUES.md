# Universal Console Hub — Confirmed Known Issues & Structural Limitations

> Only confirmed issues, architectural bottlenecks, or real emulator limitations are tracked here. Move items to `KNOWN_FINDINGS.md` once resolved and verified.

---

## 1. Workflow & Build Bottlenecks (High Impact)
1. **Distribution `Release` Final Link (`/LTCG` = `292.10s`–`329.08s`) — SOLVED FOR LOCAL DEV ITERATION (`2026-12-01`)**
   - **Status**: **Solved for dev iteration** via `RelWithDebInfo` (`/O2 /Ob2 /DNDEBUG -MD -Z7`, no `/GL`/`/LTCG`, `/debug /INCREMENTAL`): warm 1-TU link is **`0.97s`–`1.03s`** (`283x–301x` faster) and end-to-end 1-TU build is **`22.78s`** (`14.2x` faster).
   - **Distribution `Release` (`/LTCG`)** remains intentionally untouched (`~322s`) and is ONLY needed for final distribution / release builds.
2. **`xbox_live_http_server.rs` (7,156 lines / 303.9 KB) & `universal_live_epix.rs` (3,885 lines) Monoliths**
   - **Measured Impact**: Read `139x` and `59x` respectively; high merge-conflict risk if two backend agents edit concurrently.
   - **Mitigation Now**: Single-owner file discipline (`FILE_OWNERSHIP.md`) and targeted line-range reads via `Select-String`.
3. **No Compiler Cache / `lld-link` Installed + Ninja `/showIncludes` Mojibake**
   - `sccache`/`ccache`/`lld-link.exe` are not installed (low priority now that `RelWithDebInfo` warm 1-TU build is `22.78s`).
   - Minor hygiene note: `build/CMakeFiles/rules.ninja` has CP850/UTF-8 mojibake in `msvc_deps_prefix` (`Observa├º├úo: incluindo arquivo: `), echoing `/showIncludes` lines on cold builds (fixable later via `VSLANG=1033` / `chcp 65001` in `uch_build.ps1`).

---

## 2. Emulator & Retail 17559 Structural Limitations
1. **Party Voice Chat (XHV / VoIP) Unavailable in Xenia**
   - **Status**: Confirmed upstream Xenia limitation (`voiceChatSupported: false`, `voiceChatStatus: "unavailable_in_xenia"`). Explicitly and honestly surfaced inside `RunPartyBlade` and Hub `Rede & API`; external voice alternatives (Discord / Mumble) are documented without faking XHV.
2. **~~Multi-Member 3D Party Avatars (`>= 2` LAN peers) in `PartiesLayout1.xur`~~ — SOLVED (`2026-12-02`)**
   - **Status**: Resolved via native Retail 17559 `partydetails.xur` + `partydetailsbuttons.xur` + `FriendsLayout2.xur` ×2 (`"1".."4"` child IDs) supporting 2–8 simultaneous 3D Party Avatars, visually proven in D3D12 with 4 simultaneous 3D avatars (`etapa2_partydetails_4avatars_*.png`).
3. **Call of Duty: Black Ops III (`4156091D`) Unpatched Disc Has Zero Playable MP/Zombies Maps**
   - **Status**: Definitively proven via XDVDFS disc inventory (`70` `.ff` files = core/UI stubs only) + `default.xex` disassembly (`Engine.DoWeNeedCompatibilityPacks` at `0x82ACE7BC`) + live runtime (`etapa4_cod_bo3_mandatory_update_proof.png`, `FAULTS=0`): unpatched retail disc requires user-supplied legal Xbox Live Compatibility Packs (`DLC_COMPATIBILITY_PACK_1..4`) + TU0 (`tu00000005`) to unlock any MP/Zombies maps, and online matchmaking requires Demonware LSP (`ops3-xbox360-auth3` / `ops3-360-lobby`). No fake bypass or fake Demonware is implemented.
4. **Call of Duty Classic Titles (`BO2 415608C3`, `MW3 415608CB`, `BO1 41560855`, `MW2 41560817`)**
   - **Status**: All 5 System Link / XNet / XLiveBase compatibility fixes (`XNetReplaceKey`, `XNetServerToInAddr`, `XNetGetConnectStatus`, `FillGuestFromAddr` port `3074`, `XNetQosServiceLookup`, `XTitleServerCreateEnumerator` `0x00058039`) are implemented and compiled cleanly. Live dual-Xenia field testing of those 4 titles awaits user-supplied legal ISOs (not present on this workstation).
5. **Two-Physical-PC LAN & Internet Field Validation Pending Second Physical PC**
   - **Status**: Verified across 76 unit tests, 93 Layer-2 real multi-Hub SQLite/HTTP/HMAC/Relay integration tests (including 10 security negative tests), and a live 10-minute 2-instance dual-Xenia Minecraft soak on this workstation (`local_loopback_2_xenia`). End-to-end validation between **two distinct physical PCs** on LAN and over the Internet awaits running `scripts/uch_field_test_multiplayer.ps1` on a second physical Windows PC.
6. **Windows Installer Toolchain & Code Signing**
   - **Status**: `src-tauri/tauri.conf.json` and `scripts/build_windows_installer.ps1` are schema-verified (`-DryRun` & `-VerifyOnly` passing, zero proprietary assets). Local workstation does not have `makensis.exe` pre-installed (Tauri v2 auto-downloads portable NSIS on first online `tauri build --bundles nsis`) and no Authenticode code-signing certificate is configured yet (unsigned installer).
7. **Cold-Boot Timing Drift After Replacing `xenia_canary.exe`**
   - **Cause**: Windows Defender real-time scan delays initial process startup by ~1–3s on freshly copied executables.
   - **Mitigation**: Capture scripts use `25s`/`28s` Sign-In margin (or warm start).

---

## 3. Retail 17559 Authenticity Gaps Discovered by `uch-research-authenticity` (FASE 6)
- **All 3 FASE 6 EPIX gaps + LOTE 2 `DEFECT-1` resolved (`2026-12-01`)**:
  1. ~~Off-Home Diagnostic UI in `epix/lan.xml`~~ → replaced with authentic Retail 17559 `EsLiveTile` + verified `common://` icons and PT-BR copy; `Template20HD.xur` focus-zoom clipping (`DEFECT-1`) switched to `epix://Template6HD.xur` (`197×197` balanced 4-column top row).
  2. ~~Hardcoded `"Avaliação 5/5"` in Product Detail `OVERVIEW` Slot 4~~ → replaced with real catalog `Categoria` metadata (`type_label`), visually verified in `lote2_product_overview.png`.
  3. ~~Unverified `common://ico_96x_*` & `gameAddOn` casing~~ → verified against `dash.bin @0xD27680` (`dashcomm`), removed missing `ico_64x_gameextensions.png` & `ico_96x_marketplace.png`, normalized `ico_64x_gameaddon.png`, visually verified in D3D12.

---

## 4. Uncommitted Workspace Hygiene Note
- Untracked helper files observed in `emulators/xenia-guide-hud-src`: `build_uch.bat` and `xboxkrnl_strings.cc`. Do not delete or commit without explicit user instruction.

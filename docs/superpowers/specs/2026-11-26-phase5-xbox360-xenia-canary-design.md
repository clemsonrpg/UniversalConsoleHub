# Phase 5.1 Design Specification — Multi-Emulator Foundation & Xbox 360 (Xenia Canary)

**Date:** 2026-11-26  
**Branch:** `main` (post `2e48b57` — Visual Redesign V3 + Seamless Console Entry)  
**Scope:** Multi-console backend/frontend generalization + first Phase 5 playable console (**Xbox 360 via Xenia Canary**)

---

## 1. Intent & Why

Universal Console Hub 3.0 currently runs **PlayStation 3 (RPCS3)** end-to-end with real console profiles, automated library discovery, seamless Win32 borderless fullscreen entry/return, couch gamepad exit chord (`View + Menu` 1.8 s), playtime sessions, and local trophy sync.

Phase 5 expands the Hub into a true multi-console playable platform—**one console at a time, with real local validation**. The user selected **Xbox 360 (Xenia Canary)** as the first Phase 5 console, choosing **Approach A (Multi-Emulator Foundation + Complete Xbox 360 Integration)** so the shared inspection, emulator configuration, and multi-console launch pipelines are cleanly generalized once and immediately reusable for PlayStation 2 (PCSX2), Nintendo Wii (Dolphin), Original Xbox (xemu), and PlayStation 4 (shadPS4).

---

## 2. Approaches Considered

| Approach | Summary | Trade-offs | Decision |
|---|---|---|---|
| **Approach A (Chosen)** | Generalize emulator inspection (`inspect_emulator`), `EmulatorsPage`, and multi-console launch wiring across Home/Library/Details/Environment, AND deliver full Xbox 360 / Xenia Canary support (`XeniaCanaryAdapter`, `Xbox360GameDiscovery` with `XEX2` + STFS/GOD parsing, `XeniaCanaryProfileProvider`, optional `dash.xex` partial dashboard). | Higher initial investment in multi-emulator UI/IPC foundation, but eliminates PS3 hardcoding across the codebase and makes the remaining 4 Phase 5 consoles straightforward plug-ins. | **Selected by user** |
| **Approach B (Rejected)** | Minimal `XeniaCanaryAdapter` for `.xex`/`.iso` + second hardcoded form in `EmulatorsPage`, reusing `PlatformExtensionDiscovery` without `XEX2`/STFS parsing or native profile reading. | Faster short-term, but every extracted `default.xex` game imports as `"default"`, GOD/XBLA packages go undiscovered, and PS3-specific branching keeps duplicating for every future console. | Rejected |

---

## 3. Goals, Non-Goals & Anti-Goals

### Goals
1. **Multi-Emulator Foundation (Zero PS3 Regression):** Generalize emulator inspection, executable/system-file configuration, and seamless game/system launching so any registered `EmulatorAdapter` works natively across backend and UI while keeping all 46 existing Tauri commands and Phase 1–4 tests 100% green.
2. **Real Playable Xbox 360 via Xenia Canary (`xenia-canary`):**
   - Configure and inspect `xenia_canary.exe` / `xenia-canary.exe` locally (read-only version detection from `xenia.log`, portable `portable.txt` vs `%USERPROFILE%\Documents\Xenia` resolution, non-destructive read-only `xenia-canary.config.toml` inspection).
   - Discover real Xbox 360 titles across **extracted folders (`default.xex` / `*.xex`)**, **disc images (`.iso`, `.zar`)**, and **GOD / XBLA STFS packages (`CON ` / `LIVE` / `PIRS`)** with bounds-checked binary parsing for Title ID, UTF-16BE title, and embedded PNG thumbnails (cached via `CoverCache`).
   - Synchronize real read-only Xenia Canary profile metadata (detected `E000...` local profile files/directories + `logged_profile_slot_*` from config, real save count under `Content/<TitleID>/00000001`).
   - Launch Xbox 360 games directly without shell (`Command::new(exe).args(...)`) with seamless fullscreen handoff (`ConsoleBootCurtain`, Win32 borderless promotion, 60 s session heartbeat, `View + Menu` 1.8 s exit chord, automatic focus return and post-session profile sync).
   - Support optional user-supplied `dash.xex` validation (`XEX2` magic + SHA-256) and launch explicitly classified as **`PARTIAL_DASHBOARD`**.
3. **Honest UX & Multi-Capability Fidelity:** Keep the permanent **Ambiente Integrado do Hub** banner on Xbox 360 (`integrated_alternative_only`), clearly differentiate `DIRECT_GAME_ONLY` (primary stable mode) from `PARTIAL_DASHBOARD` (`dash.xex`, optional/limited), and never claim `runtime_confirmed` before real user execution.

### Non-Goals
- Implementing PCSX2, Dolphin, xemu, or shadPS4 adapters in this phase slice (they follow one-by-one after Xbox 360).
- Parsing Xbox 360 GPD achievement binaries into the Trophy Center (Xenia Canary GPD completeness varies heavily by build/title; we only detect presence honestly and leave local Xbox 360 achievement decoding out of scope for Phase 5.1).
- Modifying or overwriting the user's `xenia-canary.config.toml`.
- Changing Visual Redesign V3 (`7d9cb30`) layout structure or bumping SQLite schema beyond `user_version = 4` (existing 25 `STRICT` tables already cover all Phase 5 needs).

### Anti-Goals (Failure Modes to Prevent)
- **Zero Proprietary Assets:** Never bundle, download, or commit `dash.xex`, Xbox 360 NAND/kernel files, XEX binaries, STFS game dumps, or manufacturer logos/boot animations anywhere in code or tests (tests use strictly synthetic byte headers only).
- **Never Invent Data:** Never fabricate Xbox 360 local profiles/XUIDs, gamertags, achievements, or runtime confirmation states.
- **No Shell Execution:** Never spawn `xenia_canary.exe` through `cmd.exe` or PowerShell; always pass discrete argument arrays handling spaces and Unicode Windows paths safely.
- **No `default` Title Bug:** Never import every unpacked `default.xex` title as `"default"` and never import `dash.xex` as a playable game in the library.

---

## 4. Global Constraints

- **Stack:** Tauri 2 + Rust (`x86_64-pc-windows-msvc`) + SQLite (`rusqlite`, WAL, `STRICT`, `user_version = 4`, 25 tables unchanged) + React 19 + TypeScript strict + Vite 7.
- **Clean Architecture:** Each emulator lives in its own isolated adapter module (`src-tauri/src/adapters/xenia_canary.rs`); domain traits remain independent of Tauri IPC, SQLite, and React.
- **Canonical Emulator Slug:** `"xenia-canary"` (matching existing `seed.rs` row `id = 'emu-xenia-canary'`, `slug = 'xenia-canary'`; fixes existing `"xenia_canary"` typo in `adapters/profiles/mod.rs`).
- **Backward Compatibility:** Preserve `inspect_rpcs3`, `AdapterRegistry::with_phase_one_adapters()`, `PlatformExtensionDiscovery::for_xbox360()`, `HubBootstrapDto.rpcs3Inspection`, `ConsoleEnvironmentDto.rpcs3Inspection`, and all existing Phase 1–4 + Redesign tests.
- **Language:** Portuguese (PT-BR) for all user-facing UI labels, diagnostics, and messages; English for code identifiers, file paths, and canonical capability tokens (`DIRECT_GAME_ONLY`, `PARTIAL_DASHBOARD`, etc.).

---

## 5. Architecture & Detailed Design

### 5.1 Multi-Emulator Backend Foundation

1. **Adapter Registry (`src-tauri/src/adapters/registry.rs`)**
   - Keep `AdapterRegistry::with_phase_one_adapters()` intact for Phase 1–4 integration tests.
   - Add `AdapterRegistry::with_default_adapters()` registering `Rpcs3Adapter` (`"rpcs3"`) and `XeniaCanaryAdapter` (`"xenia-canary"`).
   - Switch `src-tauri/src/lib.rs` to initialize `AppServices` with `AdapterRegistry::with_default_adapters()`.

2. **Generalized Emulator Inspection (`src-tauri/src/application/services.rs`, `environment_service.rs`, `ipc/commands.rs`, `lib.rs`)**
   - Define `EmulatorInspectionDto` (or extend with `emulatorSlug` and `consoleSlug` alongside `configured`, `installation`, `readiness`, `diagnostic`, `runtimeConfirmedFeature` / `bootModeLabel`) while preserving `Rpcs3InspectionDto` unchanged for full API/test backward compatibility.
   - Add `AppServices::inspect_emulator(&self, emulator_slug: &str) -> Result<EmulatorInspectionDto, DomainError>`:
     - Works for any registered adapter (`rpcs3`, `xenia-canary`, and future Phase 5 adapters).
     - Reads latest `console_firmware` record for `(console_slug, emulator_slug)` and passes it to `adapter.evaluate_boot_readiness(&install, fw_report.as_ref())`.
     - Checks `console_runtime_verifications` for `OriginalDashboard` (`RuntimeConfirmed`) to update `readiness.xmb_runtime_confirmed` truthfully (never assuming runtime confirmation from file presence).
     - For emulators without a registered adapter yet (PS2/Wii/Xbox/PS4), returns an honest unimplemented/planned `EmulatorInspectionDto` without failing.
   - Add `emulator_inspections: BTreeMap<String, EmulatorInspectionDto>` (keyed by emulator slug) to `HubBootstrapDto` and `emulator_inspection: Option<EmulatorInspectionDto>` to `ConsoleEnvironmentDto` (keeping `rpcs3_inspection` populated identically!).
   - Expose new Tauri command `inspect_emulator(slug: String)` (total **47** Tauri commands).

3. **Idempotent Phase Status Sync (`src-tauri/src/infrastructure/db/seed.rs`)**
   - Update `priority_consoles()` for `ps3`/`rpcs3` (`phase_status` / `integration_phase` = `"phase_3_playable"`) and `xbox360`/`xenia-canary` (`"phase_5_live"`, `DirectGameBoot` availability = `Available`).
   - Inside `seed_defaults`, run idempotent `UPDATE` statements **only** where existing rows still hold older placeholder statuses (`planned_phase_5` for `xbox360`/`xenia-canary` → `phase_5_live`; `phase_2_console_environment` for `ps3`/`rpcs3` → `phase_3_playable`), updating their `capabilities_json` for `xbox360`/`xenia-canary` as well without touching any user-configured `executable_path`, `config_path`, games, sessions, or verifications.
   - Keep `LATEST_SCHEMA_VERSION = 4` (zero migration needed; all existing SQLite v1→v4 upgrade & live-restore tests remain untouched and green).

4. **Multi-Console Launch & Seamless Fullscreen Awareness (`src-tauri/src/application/live_session_orchestrator.rs`, `domain/emulator.rs`)**
   - In `EmulatorAdapter`: add a default method `build_game_boot_command_with_options(&self, installation, game_path, fullscreen: bool) -> Result<LaunchCommand, DomainError>` (defaulting to `self.build_game_boot_command(installation, game_path)`) and `build_system_boot_command_with_options(&self, installation, system_file: Option<&Path>, fullscreen: bool) -> Result<LaunchCommand, DomainError>` (defaulting to `self.build_system_boot_command(installation)`), plus `system_boot_display_title(&self) -> &'static str` (defaulting to `"Sistema Original do Console"`, overridden to `"Sistema Original do Console (XMB)"` in `Rpcs3Adapter` and `"Dashboard Parcial Xbox 360 (dash.xex)"` in `XeniaCanaryAdapter`).
   - In `LiveSessionOrchestrator`:
     - `prepare_and_spawn_game`: passes `wants_fullscreen_promotion(console_slug)` into `build_game_boot_command_with_options(...)`.
     - `prepare_and_spawn_system`: looks up the latest validated `console_firmware` file for `(console_slug, emu.slug)` (so `XeniaCanaryAdapter` can receive the user's registered `dash.xex` path safely!) and passes it along with `wants_fullscreen_promotion(console_slug)` into `build_system_boot_command_with_options(...)`, using `adapter.system_boot_display_title()` for the session snapshot instead of hardcoded `"Sistema Original do Console (XMB)"`.
     - Keep `Rpcs3Adapter::build_game_boot_command` and `build_system_boot_command` strictly at `["--no-gui", "<path>"]` so all existing RPCS3 tests pass unchanged!
     - Keep `window_manager.rs` Win32 borderless promotion & `ExitChordTracker` active for all consoles automatically; extend `is_transient_progress_title` if needed to also ignore Xenia transient dialogs (if any) without skipping `"Xenia"` game viewport windows (`width >= 480 && height >= 280`).

---

### 5.2 `XeniaCanaryAdapter` (`src-tauri/src/adapters/xenia_canary.rs`)

- **Identifiers:** `slug() = "xenia-canary"`, `display_name() = "Xenia Canary"`, `console_slug() = "xbox360"`.
- **Capabilities (Honest Multi-Capability):**
  - `supported_states`: `[DirectGameOnly, PartialDashboard]`
  - `DirectGameBoot`: `[DirectGameOnly]`, `Available`, `DocumentedUpstream` — direct launch of `.xex`, `.iso`, `.zar`, and STFS/GOD packages.
  - `OriginalDashboard`: `[PartialDashboard]`, `Partial`, `DocumentedUpstream` — optional user-supplied `dash.xex`; not a full out-of-the-box system boot.
  - `LocalTrophies`: `[Experimental]`, `Experimental`, `DocumentedUpstream` — local GPD/achievement files vary by Canary build; read-only parsing not yet active in Phase 5.1.
  - `OnlineServices`: `[Unsupported]`, `Unsupported`, `DocumentedUpstream` — Xbox Live unavailable.
- **Installation & Version Detection (Read-Only):**
  - Validates file exists via `SecurityManager::validate_existing_file`.
  - Accepts `xenia_canary.exe` or `xenia-canary.exe` cleanly (warns in `issues` on unexpected filename without blocking custom build names).
  - Reads bounded `xenia.log` (first 4 KB) in `root_dir` (or resolved storage dir) looking for `Build:` / commit hash line to populate `detected_version` without spawning the binary.
- **Storage & Config Resolution (`resolve_storage_paths(root_dir)` — Pure & Testable):**
  - If `<root_dir>/portable.txt` exists (or `<root_dir>/xenia-canary.config.toml` exists alongside `<root_dir>/content`), treat as **Portable Mode** (`storage_root = root_dir`).
  - Otherwise check `%USERPROFILE%\Documents\Xenia` (read-only).
  - If `xenia-canary.config.toml` exists in the resolved storage root, parse `content_root = "..."` / `storage_root = "..."` safely via simple line-based TOML key extraction (never mutating the file, ignoring comments and malformed lines) to locate the active `content` directory.
- **Optional `dash.xex` Validation (`validate_firmware_package`):**
  - Validates existing non-empty file, computes streaming SHA-256 via `SecurityManager::compute_sha256_streaming`.
  - Checks first 4 bytes against **`XEX2`** (`b"XEX2"`).
  - If valid: `header_valid = true`, `validation_status = "xex2_header_and_hash_validated"`, clear note explaining that this validates a local Xbox 360 executable (`dash.xex`) for **`PARTIAL_DASHBOARD`** launch and does NOT confirm runtime stability.
  - If invalid: `header_valid = false`, `validation_status = "unrecognized_xex2_header"`, clear note requesting a legitimate user-dumped `dash.xex`.
- **System Files & Boot Readiness (`validate_system_files` / `evaluate_boot_readiness`):**
  - Checks for optional `dash.xex` either via the registered `firmware_report` (validated `XEX2`) OR `<root_dir>/dash.xex` / `<storage_root>/dash.xex` (if present and `XEX2` magic matches).
  - `system_files_present` reflects whether a valid `dash.xex` is ready for optional `PARTIAL_DASHBOARD` boot; notes ALWAYS clarify that **direct game boot works immediately without `dash.xex`** as soon as `xenia_canary.exe` is configured!
  - `xmb_runtime_confirmed` (used generically as `dashboardRuntimeConfirmed` in readiness) always defaults to `false` until confirmed in `console_runtime_verifications`.
- **Safe Command Generation (Zero Shell):**
  - Direct Game Boot: `LaunchCommand::new(exe, [valid_game_path, ("--fullscreen=true" if fullscreen)], Some(root_dir))` — validates file exists first (supports `.xex`, `.iso`, `.zar`, and extensionless STFS/GOD containers).
  - Partial Dashboard Boot (`build_system_boot_command_with_options`): requires a valid `dash.xex` (`XEX2` verified) either passed from registered firmware record or present in root/storage dir; constructs `[dash_xex_path, ("--fullscreen=true" if fullscreen)]`. If missing, returns `DomainError::FirmwareMissing(...)` explaining that `dash.xex` is optional for partial dashboard and games can be launched directly without it.
- **Exit Status Diagnostics (`parse_exit_status`):** Clear PT-BR messages distinguishing code `0`, non-zero exit with stderr tail, and forced termination.

---

### 5.3 Dedicated Xbox 360 Binary Parser & Scanner (`src-tauri/src/adapters/discovery/xex_stfs.rs` & `xbox360_scanner.rs`)

All binary parsers use checked arithmetic (`checked_add`, `.get(...)`) and bounded reads (`MAX_HEADER_PROBE_BYTES = 128 KB`), with **zero `unwrap()` / `panic!`** on malformed or truncated inputs:

1. **`parse_xex2_metadata(&[u8]) -> Option<Xex2Metadata>` (`xex_stfs.rs`)**
   - Verifies `magic == b"XEX2"` (`len >= 24`).
   - Reads big-endian `header_count` at offset `20` (capped safely at `256`).
   - Scans 8-byte optional header entries starting at offset `24` for key `0x00040006` (Execution Info).
   - Reads the 4-byte `offset` to Execution Info (`media_id`, `version`, `base_version`, `title_id` at `+12..+16`).
   - Formats `title_id` as uppercase 8-char hex (e.g., `"4D5307E6"` for Halo 3) when non-zero.

2. **`parse_stfs_metadata(&[u8]) -> Option<StfsMetadata>` (`xex_stfs.rs`)**
   - Verifies magic at offset `0..4` is one of `b"CON "`, `b"LIVE"`, or `b"PIRS"`.
   - Reads `content_type` (u32 BE at `0x344`): only treats actual launchable title packages as games—**Games on Demand (`0x00007000`)**, **Xbox Live Arcade (`0x000D0000`)**, **Xbox 360 Title (`0x00004000`)**, or **Demo (`0x00080000`)**—explicitly skipping Profiles (`0x00010000`), Saved Games (`0x00000001`), DLC (`0x00000002`), and Title Updates (`0x000B0000`)!
   - Reads `title_id` (u32 BE at `0x360`) → 8-char uppercase hex.
   - Reads UTF-16BE `display_name` (`0x411`, up to 128 bytes / 64 UTF-16 code units, stopping at first `0x0000`) and fallback `title_name` (`0x1691`, up to 128 bytes).
   - Optionally locates embedded thumbnail PNG (`icon_size` u32 BE at `0x1712` capped at `16384` bytes, payload at `0x171A..`, verified to start with PNG magic `\x89PNG\r\n\x1A\n`) so `XeniaCanaryProfileProvider` can cache real STFS cover/icon art safely via `CoverCache`!

3. **`Xbox360GameDiscovery` (`xbox360_scanner.rs`)**
   - Wired for `"xbox360"` in `adapters/discovery/mod.rs` (keeping `PlatformExtensionDiscovery::for_xbox360()` exported for backward compatibility).
   - Walks configured directories up to depth 16, ignoring symlinks and skipping `.data` subdirectories of GOD packages (which contain raw split data chunks `Data0000`, `Data0001`—NOT launchable executables!).
   - Recognition rules:
     - **`.xex` files**: skips `dash.xex` (dashboard system executable, not a game); prefers `default.xex` when a directory contains both `default.xex` and auxiliary `.xex` files (e.g., `mp.xex`, `updater.xex`) to avoid duplicate clutter; parses `XEX2` Title ID; derives title from **parent folder name** when filename is `default.xex` (falling back to filename stem otherwise); sets `metadata_source = "xbox360_xex2"` (or `"filesystem_filename_scan"` if header unreadable).
     - **`.iso` and `.zar` files**: derives clean title from filename stem; `metadata_source = "filesystem_filename_scan"`.
     - **Extensionless files (STFS / GOD / XBLA packages)**: probes first 4 bytes; only if `CON `/`LIVE`/`PIRS` AND launchable title `content_type` (`0x00007000`, `0x000D0000`, `0x00004000`, `0x00080000`), extracts Title ID + UTF-16BE Display Name and imports with `metadata_source = "xbox360_stfs"`.
   - Fully idempotent on rescans and safe on Windows paths with spaces and Unicode accents.

---

### 5.4 `XeniaCanaryProfileProvider` (`src-tauri/src/adapters/profiles/xenia_canary_profile.rs`)

- Wired for `"xbox360"` in `adapters/profiles/mod.rs` (replacing the `"xenia_canary"` typo!).
- Strictly **read-only**—never creates, modifies, or deletes any Xenia Canary file.
- When `xenia_canary.exe` is configured and exists:
  - Resolves portable vs Documents `storage_root` & `content_dir` (same helper as `XeniaCanaryAdapter`).
  - Reads `detected_emulator_version` from `xenia.log`.
  - Scans real local Xbox 360 profile files/directories across all upstream Xenia Canary layouts (`<content_dir>/FFFE07D1/00010000/` (`kProfile`), `<content_dir>/FFFE07D1/00000001/`, and `<content_dir>/<XUID>/FFFE07D1/00010000/`, matching 16-hex-char `E000...` files or `.dir` folders, deduplicated by uppercase XUID key). Also checks `logged_profile_slot_*` in `xenia-canary.config.toml` strictly as metadata enrichment (never fabricating a user if no real file/folder exists on disk!). Because retail Xbox 360 `Account` files use proprietary encryption keys (strictly prohibited by project legal rules), we NEVER include decryption keys: we only read unencrypted plaintext / `CON ` STFS display names when present, falling back honestly to `Perfil Xbox 360 (E000...)` tied to the real XUID key.
  - Counts real title save directories across both upstream per-XUID (`<content_dir>/<16-hex-XUID>/<8-hex-TitleID>/00000001/` including `0000000000000000`) and flat (`<content_dir>/<8-hex-TitleID>/00000001/`) layouts (always excluding system `FFFE07D1`, counting child save files/folders).
  - Detects native game scan directory `<content_dir>` safely (since `Xbox360GameDiscovery` filters strictly by launchable STFS `content_type` `00007000`/`000D0000`/`00004000`/`00080000`, profiles/saves/DLC are automatically skipped!).
  - Checks if `.gpd` files exist in profile `.dir` folders, recording `gpdFilesDetected` in `native_metadata_json` while keeping `trophy_sync_readiness = TrophySyncReadiness::Unavailable`. In `ConsoleProfileSyncService::get_console_profile_overview`, `xbox360` emits an honest note (`"Leitura local experimental de conquistas Xbox 360 (.gpd) ainda não ativada na Fase 5.1."`) rather than claiming Xbox 360 lacks an achievement system.
  - `find_native_artwork_for_game(game_file_path)`: checks for adjacent `cover.png`/`cover.jpg`/`cover.webp`/`icon.png` next to `.xex`/`.iso`, OR extracts verified embedded PNG thumbnail from STFS/GOD files into a deterministic temp/cache handoff for `CoverCache::import_local_image` (zero external network calls!).

---

### 5.5 Frontend Multi-Emulator & Xbox 360 Experience

Preserves Visual Redesign V3 (`7d9cb30`) styling, spatial gamepad navigation, and every existing test contract:

1. **Types & IPC (`src/types/domain.ts`, `src/api/tauriClient.ts`, `src/utils/formatters.ts`)**
   - Add `EmulatorInspectionDto` (extending/matching `Rpcs3InspectionDto` with `emulatorSlug`, `consoleSlug`), `emulatorInspections?: Record<string, EmulatorInspectionDto>` on `HubBootstrapDto`, `emulatorInspection?: EmulatorInspectionDto | null` on `ConsoleEnvironmentDto`, and `inspectEmulator(slug)` on `HubClient`.
   - Add PT-BR formatters for `'phase_5_live'` (`'Fase 5 · Jogável'`), `'xex2_header_and_hash_validated'` (`'Cabeçalho XEX2 e SHA-256 validados'`), `'unrecognized_xex2_header'` (`'Cabeçalho XEX2 não reconhecido'`), `'xbox360_xex2'` (`'XEX2 (Xbox 360)'`), and `'xbox360_stfs'` (`'Pacote STFS/GOD (Xbox 360)'`).

2. **Multi-Emulator Configuration (`src/pages/EmulatorsPage.tsx`)**
   - Keep the **RPCS3 (PlayStation 3)** setup section intact (preserving all labels/selectors tested in Phase 1–4 E2E!).
   - Add an interactive **Emulador Selecionado** selector (pills/tabs at the top of the configuration card: **PlayStation 3 · RPCS3** and **Xbox 360 · Xenia Canary** — with remaining Phase 5 emulators visible in the catalog table below).
   - When **Xbox 360 · Xenia Canary** is selected:
     - Native Windows file picker (`FilePathField`) for `xenia_canary.exe` (`Validar e Salvar Xenia Canary` + `Reinspecionar Disco`).
     - Clear diagnostic banner showing Portable vs Documents mode, `xenia-canary.config.toml` detection, and stating plainly that **jogos `.xex`, `.iso`, `.zar` e GOD/XBLA já podem ser iniciados diretamente sem precisar de firmware**.
     - Optional file picker for user-supplied `dash.xex` (`Validar dash.xex (Opcional · Dashboard Parcial)`) with honest `PARTIAL_DASHBOARD` explanation and generalized `ReadinessTracker` (optional `variant`/`consoleSlug` prop defaulting to PS3 so existing `ReadinessTracker.test.tsx` remains unchanged, rendering Xbox 360 `dash.xex` / `PARTIAL_DASHBOARD` 4-stage labels when `consoleSlug === 'xbox360'`).

3. **Live Console Environment (`src/pages/ConsoleEnvironmentPage.tsx`)**
   - Replace `isPs3Playable = consoleRecord.slug === 'ps3'` with capability-driven logic:
     - `isConsoleLive = emulator != null && (consoleRecord.slug === 'ps3' || consoleRecord.slug === 'xbox360' || emulator.integrationPhase === 'phase_3_playable' || emulator.integrationPhase === 'phase_5_live')`
     - `activeInspection = environment.emulatorInspection ?? environment.rpcs3Inspection`
     - `emulatorConfigured = Boolean(activeInspection?.configured && activeInspection.installation?.isValid) || Boolean(emulator?.executablePath && consoleProfile?.emulatorStatus.value === 'available')`
     - `systemBootReady = Boolean(activeInspection?.readiness?.systemFilesPresent && activeInspection?.readiness?.commandBuildable)`
   - For **Xbox 360**:
     - Always shows the permanent **`Ambiente Integrado do Hub — Este não é o dashboard original do console`** banner (`integrated_alternative_only`), updated dynamically to note live Phase 5 direct game boot.
     - Every available Xbox 360 game shows the working **`Jogar`** button (launching seamlessly via `XeniaCanaryAdapter`!).
     - If and ONLY if the user validated a local `dash.xex` (`systemBootReady`), shows a secondary button **`Dashboard Parcial (dash.xex)`** clearly marked `PARTIAL_DASHBOARD`.
     - Uses `emulator.name` dynamically in feedback messages and verification buttons (no hardcoded `"RPCS3"` when on Xbox 360!).
     - Hides PS3-only trophy sync action cleanly on Xbox 360 where `trophyReadiness === 'unavailable'`.

4. **Home, Library, Game Details & Boot Curtain (`HomePage.tsx`, `LibraryPage.tsx`, `GameDetailsPage.tsx`, `ConsoleBootCurtain.tsx`, `App.tsx`)**
   - Replace single `rpcs3Ready: boolean` with `readyConsoleSlugs: ReadonlySet<string>` (keeping `rpcs3Ready?: boolean` optional prop for backward compatibility with existing unit tests!).
   - `App.tsx` computes `readyConsoleSlugs` from `bootstrap.emulatorInspections` (plus `rpcs3Inspection` fallback) and passes it to `HomePage`, `LibraryPage`, and `GameDetailsPage`.
   - **HomePage**:
     - Hero **`Jogar`** works for BOTH PS3 and Xbox 360 games!
     - `Meus consoles` card for **Xbox 360** displays status **`Pronto para jogar`** (emerald glow) once `xenia-canary` is configured (or `Configurar emulador` / `Fase 5 · Jogável` before configuration), keeping `Perfil >` as primary action (since Xbox 360 is `DIRECT_GAME_ONLY` rather than `FULL_SYSTEM_BOOT`!).
   - **LibraryPage & GameDetailsPage**:
     - **`Jogar`** button enabled for BOTH PS3 and Xbox 360 available titles, showing the real emulator name (`Xenia Canary` / `RPCS3`) in launch feedback.
   - **ConsoleBootCurtain**:
     - Displays Xbox 360 emerald glow + studio artwork / game cover, `XENIA CANARY · PID ...`, and honest subtitle (`Iniciando jogo em tela cheia...` or `Iniciando dashboard parcial (dash.xex)...`).

---

## 6. Left to the Builder & Verification Plan

### Builder Discretion
- Exact CSS spacing/visual polish of the emulator selector pills in `EmulatorsPage.tsx` matching existing Obsidian Hardware / V3 theme tokens.
- Helper decomposition inside `xex_stfs.rs` and `xenia_canary_profile.rs`.
- Exact synthetic binary fixture builders in Rust integration tests (strictly zero copyrighted bytes!).

### Mandatory Verification (All 3 Layers + Standalone `.exe`)
1. **Unit Tests:**
   - Rust (`cargo test --lib`): `XEX2` & `STFS` binary parser bounds/truncation/magic tests, `XeniaCanaryAdapter` CLI & capabilities tests, `EmulatorInspectionDto` serialization.
   - Frontend (`npm run test` — Vitest): updated `EmulatorsPage`, `ConsoleEnvironmentPage` (Xbox 360 live direct boot + permanent alternative banner + optional `dash.xex`), `LibraryPage`/`HomePage`/`GameDetailsPage` multi-console launch, `formatters.test.ts`.
   - Static checks: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `npx tsc --noEmit`.
2. **Real Backend Integration Tests (`cargo test --test '*'`):**
   - New `xenia_canary_integration.rs`: real filesystem synthetic Xenia Canary directory (Unicode + spaces), portable vs config TOML resolution, `xenia.log` version extraction, `XEX2` `default.xex` + `dash.xex` + `STFS/GOD` scanning + embedded PNG cover extraction via `CoverCache`, real `E000...` profile & save counting (idempotent + `missing_on_disk` preservation), real OS stand-in process launch via `LiveSessionOrchestrator` recording `game_sessions`, playtime, and independent `console_runtime_verifications`!
   - All existing Phase 1–4 integration tests preserved 100% green.
3. **UI E2E Tests (Playwright):**
   - New `tests/e2e/phase5-xbox360-xenia.spec.ts` covering Xbox 360 emulator configuration, optional `dash.xex` validation, library/environment direct game launch with `ConsoleBootCurtain`, and permanent Alternative Mode banner honesty—plus all 6 existing E2E suites green.
4. **Standalone Release `.exe` Visual & Runtime Audit:**
   - Rebuild `universal-console-hub.exe` (`--release --features custom-protocol`), audit real WebView2 + SQLite state with safe snapshot/restore, and capture real screenshots of `EmulatorsPage` (Xbox 360 tab), `HomePage` (showing PS3 + Xbox 360 live), and `ConsoleEnvironmentPage` (Xbox 360).

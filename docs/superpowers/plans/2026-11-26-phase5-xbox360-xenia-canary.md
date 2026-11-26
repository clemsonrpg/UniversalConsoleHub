# Phase 5.1 — Multi-Emulator Foundation & Xbox 360 (Xenia Canary) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use `superpowers:subagent-driven-development` or `superpowers:executing-plans` to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Generalize Universal Console Hub's backend/frontend emulator inspection and launch pipelines for multi-console execution and deliver **Xbox 360 via Xenia Canary (`xenia-canary`)** as the first playable Phase 5 console with real binary/config/profile discovery and seamless Win32 fullscreen launching.

**Architecture:** Isolate all Xenia Canary specifics inside `src-tauri/src/adapters/xenia_canary.rs`, `src-tauri/src/adapters/discovery/{xex_stfs,xbox360_scanner}.rs`, and `src-tauri/src/adapters/profiles/xenia_canary_profile.rs`. Generalize inspection via `EmulatorInspectionDto` + `inspect_emulator` (47th Tauri command) while preserving all 46 existing commands, SQLite `user_version = 4` (25 `STRICT` tables), and every Phase 1–4 + Redesign V3 test contract.

**Tech Stack:** Tauri 2, Rust (`x86_64-pc-windows-msvc`), SQLite (`rusqlite` bundled, WAL + `STRICT`), React 19, TypeScript strict, Vite 7, Vitest, Playwright.

**Spec:** [2026-11-26-phase5-xbox360-xenia-canary-design.md](../specs/2026-11-26-phase5-xbox360-xenia-canary-design.md)

## Global Constraints

- Zero proprietary firmware, BIOS, decryption keys (never decrypt retail `Account` files with key `0x19`), `dash.xex`, ROMs, ISOs, or vendor logos anywhere in repo or tests.
- Zero shell invocation (`cmd.exe`, `powershell.exe`): every launch command uses `LaunchCommand::new(exe, args, working_dir)` with discrete arguments supporting spaces and Unicode Windows paths.
- Canonical emulator slug is `"xenia-canary"` (hyphenated, matching `seed.rs` `emu-xenia-canary`).
- Preserve SQLite `LATEST_SCHEMA_VERSION = 4` (25 `STRICT` tables) and all 46 existing Tauri commands + Phase 1–4 test compatibility (`with_phase_one_adapters`, `inspect_rpcs3`, `rpcs3Inspection`, `PlatformExtensionDiscovery::for_xbox360`).
- Never fabricate Xbox 360 local profiles, achievements, or runtime confirmation states; keep permanent **Ambiente Integrado do Hub** banner on Xbox 360 (`DIRECT_GAME_ONLY` primary + optional `PARTIAL_DASHBOARD` for user-supplied `dash.xex`).
- Preserve Visual Redesign V3 (`7d9cb30`) styling and spatial gamepad navigation.
- All user-facing copy in PT-BR; code identifiers and canonical capability states in English; commit locally per task (never `git push`).

## Review Focus

1. **Unpacked `default.xex` + sibling auxiliary `.xex` + `dash.xex` in the same folder tree**: `Xbox360GameDiscovery` must derive title from parent folder (never `"default"`), ignore sibling auxiliary `.xex` when `default.xex` exists in the same folder, and never import `dash.xex` as a game (pinned in Task 2).
2. **GOD `.data` split chunk directories & non-game STFS files (profiles `0x00010000`, saves `0x00000001`, DLC `0x00000002`, Title Updates `0x000B0000`)**: Scanner must skip `.data` folders and reject non-game STFS content types without panicking on truncated/corrupt binary headers (pinned in Task 2).
3. **Both upstream Xenia Canary profile/save directory layouts + encrypted `Account` files**: `XeniaCanaryProfileProvider` must detect profiles under both `FFFE07D1/00010000/` and `FFFE07D1/00000001/` (and `<XUID>/FFFE07D1/00010000/`), count saves under both `<XUID>/<TitleID>/00000001/` and `<TitleID>/00000001/`, and fall back to `Perfil Xbox 360 (E000...)` when `Account` bytes are encrypted/unreadable without ever using proprietary keys (pinned in Task 3).
4. **Windows Unicode paths with spaces & non-destructive `xenia-canary.config.toml` reading**: `XeniaCanaryAdapter` must never modify `xenia-canary.config.toml`, must handle portable (`portable.txt`) vs `Documents\Xenia`, and must pass `--fullscreen=true` only when `console_settings.fullscreen != "false"` (pinned in Tasks 1 & 4).
5. **Backward compatibility of `ReadinessTracker`, `EmulatorsPage`, `ConsoleEnvironmentPage`, `HomePage`, `LibraryPage`, and `GameDetailsPage`**: Existing PS3 tests, mock transports without `emulatorInspections`, and Phase 1–4 E2E suites must continue passing untouched while Xbox 360 gets full live setup & launch (pinned in Tasks 5, 6 & 7).

---

### Task 1: Multi-Emulator Adapter Foundation, Seed Sync & `XeniaCanaryAdapter`

**Files:**
- Modify: `src-tauri/src/domain/emulator.rs`
- Modify: `src-tauri/src/adapters/rpcs3.rs`
- Create: `src-tauri/src/adapters/xenia_canary.rs`
- Modify: `src-tauri/src/adapters/mod.rs`
- Modify: `src-tauri/src/adapters/registry.rs`
- Modify: `src-tauri/src/infrastructure/db/seed.rs`
- Modify: `src-tauri/src/lib.rs` (switch `AdapterRegistry::with_default_adapters()`)
- Test: `src-tauri/tests/xenia_canary_adapter_integration.rs`

**Interfaces:**
- Produces on `EmulatorAdapter`:
  - `fn build_game_boot_command_with_options(&self, installation: &EmulatorInstallation, game_path: &Path, fullscreen: bool) -> Result<LaunchCommand, DomainError>`
  - `fn build_system_boot_command_with_options(&self, installation: &EmulatorInstallation, system_file: Option<&Path>, fullscreen: bool) -> Result<LaunchCommand, DomainError>`
  - `fn system_boot_display_title(&self) -> &'static str`
- Produces `XeniaCanaryAdapter` (`slug = "xenia-canary"`, `console_slug = "xbox360"`), `XeniaStorageLayout { portable_mode, storage_root, content_dir, config_path }`, and `XeniaCanaryAdapter::resolve_storage_layout(&Path) -> XeniaStorageLayout`.
- Produces `AdapterRegistry::with_default_adapters() -> Self` (registers `rpcs3` + `xenia-canary`).

- [ ] **Step 1: Write failing tests** in `src-tauri/tests/xenia_canary_adapter_integration.rs` covering registry lookup (`"xenia-canary"`), `xenia.log` `Build:` version detection, portable vs TOML `content_root` resolution without mutating config, `--fullscreen=true` / `false` direct game CLI on Unicode path with spaces, `XEX2` `dash.xex` validation & `PARTIAL_DASHBOARD` command generation, and rejection of invalid `dash.xex` / missing files.
- [ ] **Step 2: Run test to verify RED** (`cargo test --manifest-path src-tauri/Cargo.toml --test xenia_canary_adapter_integration`).
- [ ] **Step 3: Implement** trait extensions in `domain/emulator.rs`, `Rpcs3Adapter::system_boot_display_title`, `XeniaCanaryAdapter` in `adapters/xenia_canary.rs`, `AdapterRegistry::with_default_adapters()`, idempotent phase updates in `seed.rs`, and `lib.rs` wiring.
- [ ] **Step 4: Verify GREEN** (`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --manifest-path src-tauri/Cargo.toml`).
- [ ] **Step 5: Commit** locally on `main` (`feat(adapters): add XeniaCanaryAdapter and multi-emulator registry foundation`).

---

### Task 2: Xbox 360 Binary Parsers (`XEX2` + `STFS/GOD`) & `Xbox360GameDiscovery`

**Files:**
- Create: `src-tauri/src/adapters/discovery/xex_stfs.rs`
- Create: `src-tauri/src/adapters/discovery/xbox360_scanner.rs`
- Modify: `src-tauri/src/adapters/discovery/mod.rs`
- Test: unit tests in `xex_stfs.rs` + integration tests in `src-tauri/tests/xenia_canary_integration.rs`

**Interfaces:**
- Produces in `xex_stfs.rs`:
  - `pub struct Xex2Metadata { pub title_id: Option<String> }`
  - `pub struct StfsMetadata { pub content_type: u32, pub title_id: Option<String>, pub display_name: Option<String>, pub title_name: Option<String>, pub icon_png: Option<Vec<u8>> }`
  - `pub fn parse_xex2_metadata(bytes: &[u8]) -> Option<Xex2Metadata>`
  - `pub fn parse_stfs_metadata(bytes: &[u8]) -> Option<StfsMetadata>`
  - `pub fn is_launchable_stfs_content_type(content_type: u32) -> bool` (`0x00007000`, `0x000D0000`, `0x00004000`, `0x00080000`)
- Produces `Xbox360GameDiscovery` implementing `GameDiscoveryPort` (`console_slug = "xbox360"`), wired in `discovery_for_console("xbox360")`.

- [ ] **Step 1: Write failing unit & integration tests** covering synthetic `XEX2` Title ID extraction, synthetic `CON `/`LIVE`/`PIRS` STFS UTF-16BE title + Title ID + embedded PNG extraction, filtering out saves/profiles/DLC/TUs, truncated/corrupt byte safety (zero panic), `default.xex` parent-directory naming + sibling `.xex` deduplication, `dash.xex` exclusion, `.data` directory skipping, `.iso`/`.zar` detection, and idempotent Unicode scan.
- [ ] **Step 2: Run tests to verify RED**.
- [ ] **Step 3: Implement** `xex_stfs.rs`, `xbox360_scanner.rs`, and wire `discovery/mod.rs`.
- [ ] **Step 4: Verify GREEN** (`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`).
- [ ] **Step 5: Commit** locally (`feat(discovery): add bounds-checked XEX2/STFS parser and Xbox360GameDiscovery`).

---

### Task 3: Read-Only `XeniaCanaryProfileProvider` & Honest Achievement Copy

**Files:**
- Create: `src-tauri/src/adapters/profiles/xenia_canary_profile.rs`
- Modify: `src-tauri/src/adapters/profiles/mod.rs` (route `"xbox360"` -> `XeniaCanaryProfileProvider`, fixing `"xenia_canary"` typo)
- Modify: `src-tauri/src/application/console_profile_sync_service.rs` (honest `xbox360` copy for `TrophySyncReadiness::Unavailable` + safe cached extraction of STFS embedded PNG thumbnails)
- Test: extend `src-tauri/tests/xenia_canary_integration.rs`

**Interfaces:**
- Produces `XeniaCanaryProfileProvider` implementing `ConsoleProfileProvider` (`console_slug = "xbox360"`, `emulator_slug = Some("xenia-canary")`).
- Consumes `XeniaCanaryAdapter::resolve_storage_layout`, `xex_stfs::parse_stfs_metadata`, and `CoverCache::import_local_image`.

- [ ] **Step 1: Write failing integration tests** verifying both upstream Xenia profile layouts (`FFFE07D1/00010000/` + `<XUID>/FFFE07D1/00010000/` + `FFFE07D1/00000001/`), encrypted/opaque `Account` fallback (`Perfil Xbox 360 (E000...)`) with zero fabricated users when empty, save counting across `<XUID>/<TitleID>/00000001/` and `<TitleID>/00000001/` (excluding `FFFE07D1`), `.gpd` detection metadata, `missing_on_disk` preservation, STFS embedded PNG cover import into `CoverCache`, and honest `xbox360` `trophy_readiness.notes`.
- [ ] **Step 2: Run tests to verify RED**.
- [ ] **Step 3: Implement** `xenia_canary_profile.rs`, update `profiles/mod.rs`, and update `console_profile_sync_service.rs`.
- [ ] **Step 4: Verify GREEN** (`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`).
- [ ] **Step 5: Commit** locally (`feat(profile): add read-only XeniaCanaryProfileProvider and STFS cover import`).

---

### Task 4: Multi-Emulator Inspection, Live Multi-Console Launch & `inspect_emulator` IPC

**Files:**
- Modify: `src-tauri/src/application/services.rs`
- Modify: `src-tauri/src/application/environment_service.rs`
- Modify: `src-tauri/src/application/live_session_orchestrator.rs`
- Modify: `src-tauri/src/ipc/commands.rs`
- Modify: `src-tauri/src/lib.rs` (register `inspect_emulator` — 47th command)
- Test: extend `src-tauri/tests/xenia_canary_integration.rs` with real OS stand-in process execution

**Interfaces:**
- Produces `EmulatorInspectionDto { emulator_slug, console_slug, configured, installation, readiness, diagnostic }` (serializes camelCase), `AppServices::inspect_emulator(&self, slug: &str) -> Result<EmulatorInspectionDto, DomainError>`, `HubBootstrapDto.emulator_inspections: BTreeMap<String, EmulatorInspectionDto>`, `ConsoleEnvironmentDto.emulator_inspection: Option<EmulatorInspectionDto>`, and Tauri command `inspect_emulator(slug: String)`.
- Updates `LiveSessionOrchestrator` to pass `fullscreen` + optional validated `dash.xex` into adapter `*_with_options` methods, use `adapter.system_boot_display_title()`, and only run RPCS3 trophy sync for `ps3`.

- [ ] **Step 1: Write failing integration tests** verifying `inspect_emulator("xenia-canary")`, `get_bootstrap().emulator_inspections`, `get_console_environment("xbox360").emulator_inspection`, real OS stand-in process launch for Xbox 360 direct game (`game_sessions` + playtime + `console_runtime_verifications`) and optional `dash.xex` (`system_boot`), and preservation of `inspect_rpcs3()` & `rpcs3_inspection`.
- [ ] **Step 2: Run tests to verify RED**.
- [ ] **Step 3: Implement** backend inspection generalization, orchestrator multi-console options, and `inspect_emulator` command registration.
- [ ] **Step 4: Verify GREEN** (`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`).
- [ ] **Step 5: Commit** locally (`feat(runtime): generalize inspect_emulator and multi-console live session launching`).

---

### Task 5: Frontend Contracts, Formatters, `ReadinessTracker`, `ConsoleBootCurtain` & Multi-Emulator `EmulatorsPage`

**Files:**
- Modify: `src/types/domain.ts`
- Modify: `src/api/tauriClient.ts`
- Modify: `src/utils/formatters.ts` & `src/utils/formatters.test.ts`
- Modify: `src/components/ReadinessTracker.tsx` & `src/components/ReadinessTracker.test.tsx`
- Modify: `src/components/ConsoleBootCurtain.tsx` & `src/components/ConsoleBootCurtain.test.tsx`
- Modify: `src/pages/EmulatorsPage.tsx` & create `src/pages/EmulatorsPage.test.tsx`

**Interfaces:**
- Produces `EmulatorInspectionDto`, optional `emulatorInspections?: Record<string, EmulatorInspectionDto>` on `HubBootstrapDto`, optional `emulatorInspection?: EmulatorInspectionDto | null` on `ConsoleEnvironmentDto`, `HubApiClient.inspectEmulator(slug)`, `ReadinessTrackerProps.consoleSlug?: string`, and `EmulatorsPageProps.emulatorInspections?` / `onInspectEmulator?`.

- [ ] **Step 1: Write failing Vitest tests** in `formatters.test.ts`, `ReadinessTracker.test.tsx` (Xbox 360 `dash.xex` / `PARTIAL_DASHBOARD` labels while keeping PS3 default green), `ConsoleBootCurtain.test.tsx` (Xbox 360 direct game & `dash.xex` copy), and `EmulatorsPage.test.tsx` (switching to Xbox 360 · Xenia Canary, configuring executable, validating optional `dash.xex`, preserving RPCS3 form).
- [ ] **Step 2: Run Vitest to verify RED**.
- [ ] **Step 3: Implement** frontend types, client method, formatters, `ReadinessTracker`, `ConsoleBootCurtain`, and multi-emulator `EmulatorsPage`.
- [ ] **Step 4: Verify GREEN** (`npx tsc --noEmit`, `npm run test`).
- [ ] **Step 5: Commit** locally (`feat(ui): add multi-emulator EmulatorsPage and Xbox 360 readiness/boot curtain support`).

---

### Task 6: Multi-Console Launch Wiring Across `App.tsx`, `HomePage`, `LibraryPage`, `GameDetailsPage` & `ConsoleEnvironmentPage`

**Files:**
- Modify: `src/App.tsx`
- Modify: `src/pages/ConsoleEnvironmentPage.tsx` & `src/pages/ConsoleEnvironmentPage.test.tsx`
- Modify: `src/pages/HomePage.tsx`
- Modify: `src/pages/LibraryPage.tsx` & `src/pages/LibraryPage.test.tsx`
- Modify: `src/pages/GameDetailsPage.tsx` & `src/pages/Phase2Pages.test.tsx`

**Interfaces:**
- Produces `readyConsoleSlugs?: ReadonlySet<string>` prop (with backward-compatible `rpcs3Ready?: boolean` fallback) on `HomePage`, `LibraryPage`, and `GameDetailsPage`.
- `ConsoleEnvironmentPage` drives playability from `consoleRecord.slug`, `emulator.integrationPhase`, and `emulatorInspection ?? rpcs3Inspection`, preserving permanent **Ambiente Integrado do Hub** banner on Xbox 360 and showing **`Dashboard Parcial (dash.xex)`** only when validated.

- [ ] **Step 1: Write failing Vitest tests** covering Xbox 360 live direct game launch + permanent alternative banner + optional `dash.xex` button in `ConsoleEnvironmentPage.test.tsx`, multi-console Xbox 360 `Jogar` in `LibraryPage.test.tsx`, and Xbox 360 direct launch in `GameDetailsPage` (`Phase2Pages.test.tsx`).
- [ ] **Step 2: Run Vitest to verify RED**.
- [ ] **Step 3: Implement** `App.tsx`, `ConsoleEnvironmentPage.tsx`, `HomePage.tsx`, `LibraryPage.tsx`, and `GameDetailsPage.tsx`.
- [ ] **Step 4: Verify GREEN** (`npx tsc --noEmit`, `npm run test`, `npm run build`).
- [ ] **Step 5: Commit** locally (`feat(ui): enable seamless Xbox 360 game launch across Home, Library, Details, and Console Environment`).

---

### Task 7: Playwright E2E, Full 3-Layer QA, Standalone `.exe` Visual Audit & Docs Sync

**Files:**
- Modify: `src/test/mockTransport.ts`
- Create: `tests/e2e/phase5-xbox360-xenia.spec.ts`
- Modify: `docs/ROADMAP.md`, `docs/COMPATIBILITY_MATRIX.md`, `docs/EMULATOR_INTEGRATION.md`, `README.md`

- [ ] **Step 1: Add** `inspect_emulator` handler to `src/test/mockTransport.ts` and write `tests/e2e/phase5-xbox360-xenia.spec.ts` covering Xbox 360 setup in `EmulatorsPage`, optional `dash.xex` validation, Xbox 360 environment permanent Alternative Mode banner, and launching an Xbox 360 game into `ConsoleBootCurtain`.
- [ ] **Step 2: Update** project docs honestly recording Phase 5.1 (Xbox 360 / Xenia Canary) implementation and clearly noting that live runtime execution on real `xenia_canary.exe` remains awaiting user hardware confirmation.
- [ ] **Step 3: Run full 3-layer verification + production `.exe` build** (`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `npx tsc --noEmit`, `npm run test`, `npm run build`, `npm run test:e2e`, `cargo build --release --features custom-protocol`).
- [ ] **Step 4: Capture & visually inspect real `.exe` screenshots** (with safe SQLite snapshot/restore: `EmulatorsPage` Xbox 360 tab, `HomePage` multi-console view, and `ConsoleEnvironmentPage` Xbox 360).
- [ ] **Step 5: Run whole-branch review**, fix any issues found, and commit locally (`feat(phase5): complete Xbox 360 (Xenia Canary) E2E tests, docs, and verified release build`).

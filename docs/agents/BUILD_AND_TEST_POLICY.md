# Universal Console Hub — Build, Test & Capture Optimization Policy

> **Goal**: Cut measured build/test/capture wall-clock overhead (baseline: **14.97 hours** across 126 Xenia builds, 101 Cargo builds, 169 Cargo tests, 158 live captures) **without disabling any test, Clippy `-D warnings`, security check, or visual verification**.

---

## 1. Golden Build Rules
1. **Never build after a single small edit**: Group all related edits for a task/subtask before running ONE build. (Baseline wasted 80/126 Xenia builds after `<= 2` edits at `310.9s` avg = ~6.9h!)
2. **Always use the lock-protected unified builder**:
   ```powershell
   # Fast local Xenia dev iteration (~22.8s warm 1-TU build, ~1.0s link; add -DeployDev to test in XENIA_GUIDE_HUD):
   powershell -ExecutionPolicy Bypass -File scripts/uch_build.ps1 -Target xenia -Config RelWithDebInfo
   # Distribution Xenia Release build (~322s /LTCG, always run for final release sign-off):
   powershell -ExecutionPolicy Bypass -File scripts/uch_build.ps1 -Target xenia -Config Release
   powershell -ExecutionPolicy Bypass -File scripts/uch_build.ps1 -Target rust -Config Release
   powershell -ExecutionPolicy Bypass -File scripts/uch_build.ps1 -Target frontend
   ```
   - Automatically acquires `.uch_build.lock` (prevents concurrent Ninja/Cargo collisions).
   - Uses VS 18 BuildTools (`C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools`) + Ninja Multi-Config directly (eliminates failed VS 2022 / missing `cmake` retries).
   - `RelWithDebInfo` uses `/O2 /Ob2 /DNDEBUG -MD -Z7` + `/debug /INCREMENTAL` (no `/GL`/`/LTCG`, no deprecated `/DEBUG:FASTLINK`) and **never overwrites `XENIA_GUIDE_HUD/xenia_canary.exe`** unless `-DeployDev` is explicitly passed.
   - Logs exact wall-clock duration and SHA-256 of built/deployed binaries.
3. **Skip untouched toolchains**:
   - Rust-only change → DO NOT rebuild `xenia-app`.
   - Xenia C++-only change → DO NOT rebuild `universal-console-hub.exe` (reuse existing Release binary).
   - Docs/agent/script-only change → ZERO builds.
4. **Static Verification BEFORE Expensive C++ Release Builds**:
   - Before compiling `uch_live_bridge.cc` (~5 min), statically verify Lua 5.1.4 register liveness (`live locals < OP_CALL base`), jump offsets, constant indices, `maxstack`, and `soclua` bytecode budget (`<= 20,872 B`).
   - When diagnosing guest Lua failures, use `--trace_dash_lua=928E4A00,928F6DE0,928E47D0` on the **existing** `xenia_canary.exe` FIRST (zero rebuild!).

---

## 2. Proportional Testing Ladder (Strict Order)
Run tests from fastest/narrowest to broadest, stopping early on failure:

| Tier | Scope | Command | When Required |
|---|---|---|---|
| **Tier 1 (Targeted Unit)** | Single modified module | `cargo test --manifest-path src-tauri/Cargo.toml --lib <module>` / `npx vitest run <file>` | Every code edit in Rust/TS |
| **Tier 2 (Static Analysis)** | Type safety & lint | `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` / `npx tsc --noEmit` | Once per completed feature batch (before build) |
| **Tier 3 (Targeted Integration)** | Directly affected DB/HTTP/LAN test file | `cargo test --manifest-path src-tauri/Cargo.toml --test <test_name>` | When persistence, HTTP API, IPC, or LAN contracts change |
| **Tier 4 (Live Visual Capture)** | Single focused D3D12 capture for changed console screen | Reusable capture script (never duplicate scratch scripts for identical flows) | Only when console-rendered UI/XUI/XUR/Epix/Avatar/Party visuals changed |
| **Tier 5 (Full Regression)** | Complete Rust + Vitest + Playwright suite | Full suite | Only before release sign-off or shared core architecture/IPC/DB changes |

- **Never re-run passing suites** whose source files and dependencies were not modified.
- **Explicit 3-Layer Reporting**: Always separate (1) Unit tests, (2) Real backend integration tests, (3) UI E2E / Live D3D12 visual captures.

---

## 3. Process Timeout & Orphan Hygiene
- Every background build/capture/script MUST set `NotificationTimeoutSeconds`:
  - Xenia incremental Release build: `420s` (use `-Reconfigure` when adding/removing `.cc` files)
  - Rust Release build: `360s`
  - Targeted `cargo test`: `180s`
  - Live Xenia visual capture: `180s`
  - Auxiliary Python / PowerShell analysis scripts: `60s` (prevents silent infinite loops from stalling subagents)
- Every live capture script MUST wrap execution in `try { ... } finally { ... }` to:
  1. Kill spawned `xenia_canary.exe` and `universal-console-hub.exe` processes cleanly.
  2. Remove temporary directory junctions (`systems`).
  3. Delete all `emulators/XENIA_GUIDE_HUD/guide_capture_*.raw` files immediately after PNG conversion.
- **Zero polling loops**: Never call `manage_task(status)` repeatedly (baseline had `128` polls!). Rely on Antigravity's reactive background task notifications.
- If a process times out, inspect the last lines of its log to explain the concrete root cause before killing or retrying.

---

## 4. Reusable Tooling Over Disposable Scripts
- Baseline created **`345` one-off scratch scripts** (`.py`: 245, `.ps1`: 85, `.mjs`: 14).
- Before writing a new diagnostic script, check `docs/agents/KNOWN_FINDINGS.md` and `scripts/`.
- Promote recurring diagnostics (build, metrics, binary inspection) into reusable repo scripts under `scripts/`.

---

## 5. Tier-3 Targeted Integration Test Lookup (`src-tauri/tests/`, 22 files / 11,044 lines)
Run ONLY the integration test file(s) covering the modified subsystem (`cargo test --manifest-path src-tauri/Cargo.toml --test <name>`):
- **Xbox Live / Social / LAN / Parties**: `xbox_live_integration`, `xbox_lan_network_integration`, `xbox_connected_ecosystem_integration`, `console_profile_sync_integration`, `live_session_integration`, `live_runner_integration`
- **Xbox Marketplace / Achievements**: `xbox_marketplace_phase_c_integration`, `xbox_achievements_phase_b_integration`
- **Xenia Adapter**: `xenia_canary_adapter_integration`, `xenia_canary_integration`
- **SQLite / Repos / Covers / Scanner**: `sqlite_integration`, `cover_and_repo_integration`, `scanner_integration`, `application_integration`, `phase2_services_integration`
- **Trophies / PS3 / RPCS3 / Theme & Gamepad**: `trophy_db_integration`, `trophy_sync_integration`, `ps3_profile_integration`, `rpcs3_adapter_integration`, `rpcs3_trophy_reader_integration`, `theme_and_gamepad_integration`, `system_integration`

# Universal Console Hub — File & Subsystem Ownership Matrix

> **Anti-Conflict Rule (Category C)**: Only ONE specialist agent may modify a given file during any parallel turn. If another specialist needs a change inside a file owned by someone else, it must return an explicit contract/patch brief to the **Agent Coordinator**, who sequences the edit to the owning specialist.

---

## 1. File Ownership Table

| File / Path Pattern | Primary Owner | Secondary (Read / Contract Only) | Conflict Risk |
|---|---|---|---|
| `emulators/xenia-guide-hud-src/src/xenia/kernel/uch_live_bridge_internal.h`, `uch_live_http_state.cc`, `uch_live_console_blades.cc`, `uch_live_xam_hooks.cc`, `uch_live_social_lua_patcher.cc` (split 4-TU bridge) | `uch-xenia-lowlevel` | `uch-xbox-dashboard` (`uch_live_social_lua_patcher.cc` specs), `uch-avatar-profile-social` (`uch_live_console_blades.cc` specs) | Medium–High (isolated by TU; `uch_live_bridge_internal.h` strictly 1 writer) |
| `emulators/xenia-guide-hud-src/src/xenia/kernel/uch_live_bridge.h`, `uch_xhttp_bridge.*`, `uch_xnet_lan.*`, `src/xenia/vfs/*`, `src/xenia/kernel/xam/*` | `uch-xenia-lowlevel` | `uch-universal-live-backend` | High |
| `src-tauri/src/infrastructure/system/xbox_live_http_server.rs` | `uch-universal-live-backend` | `uch-avatar-profile-social`, `uch-marketplace-content` | **CRITICAL** (7,156-line monolith — strictly 1 writer at a time) |
| `src-tauri/src/application/xbox_connected_service.rs`, `live_session_orchestrator.rs`, `src-tauri/src/infrastructure/persistence/*` | `uch-universal-live-backend` | `uch-avatar-profile-social` | High |
| `src-tauri/src/infrastructure/system/universal_live_epix.rs`, `xbox_package_inspector.rs` | `uch-marketplace-content` | `uch-xbox-dashboard` (Epix template fidelity) | High (3,710 lines) |
| `src-tauri/src/application/services.rs`, profile/social domain services | `uch-avatar-profile-social` | `uch-universal-live-backend` | Medium |
| `src-tauri/tests/*`, `src/**/*.test.ts*`, `e2e/*`, live capture scripts (`capture_*.ps1`) | `uch-testing-qa` | Owning feature specialist (may add unit tests for own module) | Low |
| `scripts/uch_build.ps1`, `scripts/uch_metrics.py`, `emulators/xenia-guide-hud-src/build_uch.bat`, CMake/Cargo build configs | `uch-performance-build` | `uch-xenia-lowlevel` (CMakeLists file lists) | Medium |
| `docs/agents/ARCHITECTURE.md`, `AGENT_RESPONSIBILITIES.md`, `FILE_OWNERSHIP.md`, `GEMINI.md`, `.agents/plugins/uch-specialist-team/*` | **Agent Coordinator** | All specialists (propose updates via handoff) | Low |
| `docs/agents/KNOWN_FINDINGS.md`, `KNOWN_ISSUES.md` | **Agent Coordinator** (curated merge) | `uch-research-authenticity` (evidence), all specialists (confirmed facts) | Low |
| `docs/agents/BUILD_AND_TEST_POLICY.md`, `WORKFLOW_METRICS.md` | `uch-performance-build` / **Agent Coordinator** | `uch-testing-qa` | Low |
| `systems/17559/*` (Retail firmware/dashboard binaries) | **IMMUTABLE — NOBODY** | Read-only inspection only | **FORBIDDEN TO WRITE** |

---

## 2. Shared Resource & Artifact Locks (Category C)

| Shared Resource | Lock / Isolation Rule |
|---|---|
| `emulators/xenia-guide-hud-src/build` & `emulators/XENIA_GUIDE_HUD/xenia_canary.exe` | Exclusive lock `.uch_build.lock` via `scripts/uch_build.ps1`. Never run two Xenia builds simultaneously. |
| `src-tauri/target/` | Exclusive lock `.uch_build.lock` for `cargo build` / `cargo test` writes. Never run overlapping Cargo builds. |
| `emulators/XENIA_GUIDE_HUD/guide_capture_*.raw` & loopback port `36939` | Only ONE live Xenia capture may run at a time (owned by `uch-testing-qa`); delete `guide_capture_*.raw` immediately after PNG conversion. |
| Parallel code exploration / risky multi-file edits | Use `invoke_subagent(..., Workspace="share")` or `"branch"` so each writer gets an isolated working tree; Coordinator reviews and integrates diffs. |

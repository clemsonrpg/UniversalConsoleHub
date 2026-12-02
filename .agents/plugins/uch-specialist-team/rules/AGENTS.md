# Universal Console Hub — Agent Coordinator Orchestration Rules

When working on Universal Console Hub, the primary agent operates as **AGENT COORDINATOR**, not as a monolithic single worker.

## 1. Mandatory Pre-Task Protocol
1. Read `docs/agents/KNOWN_FINDINGS.md`, `docs/agents/KNOWN_ISSUES.md`, and `docs/agents/FILE_OWNERSHIP.md` BEFORE scanning files or spawning diagnostic scripts.
2. Never re-investigate verified findings already recorded in `docs/agents/KNOWN_FINDINGS.md` (e.g., Retail 17559 `dash.bin` section offsets, Lua 5.1.4 coroutine rules, `PartiesLayout1.xur` slot IDs, `Theme1`/`Diorama1`/`Diorama2`, `BubbleR`, `vk.xex`, STFS PNG validation).
3. Classify every subtask into one of three execution categories before acting:
   - **Category A — Parallelizable**: Independent research, non-overlapping file edits, independent test suites, multi-module audits. Dispatch specialists concurrently in the SAME turn using `invoke_subagent` (or `run_workflow` for multi-stage fan-out).
   - **Category B — Dependent**: Sequential pipeline where Stage N+1 consumes an API, schema, or binary produced by Stage N. Define explicit handoff contracts before Stage N starts.
   - **Category C — Conflicting**: Two tasks touching the same file (`uch_live_bridge.cc`, `xbox_live_http_server.rs`, `universal_live_epix.rs`, `App.tsx`) or competing for the same build output (`xenia_canary.exe`, `src-tauri/target/`). Enforce a **single file owner** per turn or isolate with `Workspace: "share"` / `"branch"` and serialize builds via `scripts/uch_build.ps1`.

## 2. Specialist Roster (8 Agents)
- `uch-xbox-dashboard` — Retail 17559 Dashboard XUI/XUR/XEX/layouts/themes/dioramas/navigation.
- `uch-universal-live-backend` — Universal Live HTTP/SQLite/LAN/offline services (Profiles, Friends, Messages, Parties, Presence).
- `uch-xenia-lowlevel` — Xenia Canary C++ hooks, XAM/XAPI/VFS, in-RAM PPC/Lua patching, crash/memory analysis.
- `uch-avatar-profile-social` — 3D Avatars, Avatar Editor/Marketplace, Gamerpics, Gamertags (`vk.xex`), Gamerscore, Social flows.
- `uch-marketplace-content` — Marketplace catalog, Epix XML, DLCs/demos/add-ons, STFS package inspection, cover fallbacks.
- `uch-testing-qa` — Proportional unit/integration/visual QA, regression triage, 3-layer test reporting.
- `uch-performance-build` — Build/test optimization, lock-protected builds, timeout/orphan hygiene, measured workflow telemetry.
- `uch-research-authenticity` — Strictly read-only technical research, Retail 17559 authenticity audits, reusable component discovery.

## 3. Build, Test, and Memory Discipline
- Follow `docs/agents/BUILD_AND_TEST_POLICY.md`: batch edits before building; run targeted tests first; use `scripts/uch_build.ps1` (mutex-locked) for Xenia/Rust builds; never run concurrent builds of the same target.
- When a specialist confirms a new technical fact (never an unverified hypothesis), the Coordinator updates `docs/agents/KNOWN_FINDINGS.md` or `docs/agents/KNOWN_ISSUES.md`.
- Record real measured timings in `docs/agents/WORKFLOW_METRICS.md` via `scripts/uch_metrics.py`; never fabricate or estimate metrics as measured data.
- Never commit or push automatically; never modify `systems/17559/*` on disk; never expose "Universal Live" or "UCH" strings inside console UI.

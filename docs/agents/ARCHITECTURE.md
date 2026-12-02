# Universal Console Hub — Multi-Agent Development Architecture

## 1. Purpose
This document defines the permanent multi-agent engineering architecture for **Universal Console Hub (UCH)**, specifically optimized for high-velocity, authentic **Xbox 360 Retail Dashboard `2.0.17559.0` + Xenia Canary + Universal Live (Rust/Tauri/SQLite)** development.

Baseline telemetry from `transcript.jsonl` (17,341 steps / 61.08h active work) proved that monolithic single-agent execution spent:
- **426.7 min** on Xenia C++ builds (`80/126` builds after `<= 2` edits to the 11,333-line `uch_live_bridge.cc` monolith),
- **442.9 min** on ad-hoc Python/PowerShell re-inspection (`1,113` Python + `839` PowerShell commands, `345` disposable scratch scripts),
- **402.5 min** on Rust builds/tests/clippy, and
- **0.01%** subagent delegation (`2` `invoke_subagent` calls, `0` `define_subagent`, `0` `run_workflow`).

The specialist architecture eliminates those bottlenecks through **persistent domain subagents**, **structured parallel execution**, **strict file ownership**, **mutex-locked batched builds**, and **shared verified memory**.

---

## 2. Antigravity Platform Integration (Real Mechanisms Only)

No platform features are invented or simulated. The architecture uses three native Antigravity mechanisms:

| Mechanism | Concrete Location / API | Role |
|---|---|---|
| **Workspace Plugin** | `.agents/plugins/uch-specialist-team/` (`plugin.json`, `agents/*.md`, `rules/AGENTS.md`, `skills/uch-orchestrator/SKILL.md`) | Persists all 8 subagents, coordinator rules, and orchestrator skill across conversations and team clones via VCS. Automatically discovered by Antigravity. |
| **Subagent Delegation** | `invoke_subagent(TypeName, Role, Prompt, Workspace)` + `define_subagent(...)` (for in-session registration when needed) | Launches independent specialist contexts concurrently in a single turn. Supports `Workspace: "inherit"` (read-only / disjoint edits), `"share"` (shared repo working copy), and `"branch"` (isolated clone). |
| **Dynamic Pipelines** | `run_workflow` (`parallel`, `pipeline`, `phase`, `agent`) | Orchestrates multi-stage fan-out/aggregate tasks when delegation logic itself is programmatic (e.g., auditing N modules then aggregating). |
| **Workspace Root Rules** | `GEMINI.md` (Section 5) | Keeps always-on project guardrails and routes every session to `docs/agents/` and the 8 specialists. |

---

## 3. Topology: Agent Coordinator + 8 Specialists

```mermaid
flowchart TD
    User["User Request"] --> Coord["AGENT COORDINATOR (Main Agent)"]
    Coord -->|Read First| Mem["Shared Memory (docs/agents/*)"]

    subgraph ParallelA["Category A — Parallelizable Specialists"]
        A8["Agent 8: uch-research-authenticity (Read-Only)"]
        A1["Agent 1: uch-xbox-dashboard"]
        A2["Agent 2: uch-universal-live-backend"]
        A4["Agent 4: uch-avatar-profile-social"]
        A5["Agent 5: uch-marketplace-content"]
    end

    subgraph LowLevel["Category B/C — Serialized Low-Level & Build"]
        A3["Agent 3: uch-xenia-lowlevel (Single Owner: uch_live_bridge.cc)"]
        A7["Agent 7: uch-performance-build (scripts/uch_build.ps1 + lock)"]
        A6["Agent 6: uch-testing-qa (Proportional Tests + D3D12 Visuals)"]
    end

    Coord --> ParallelA
    ParallelA --> Coord
    Coord --> A3
    A3 --> A7
    A7 --> A6
    A6 --> Coord
    Coord -->|Append Confirmed Facts & Metrics| Mem
```

---

## 4. Intelligent Parallelism Classification (Categories A / B / C)

Every decomposed subtask MUST be classified before dispatching:

### Category A — Parallelizable (Run Concurrently in One Turn)
- Technical research, binary/layout lookups, and authenticity audits (`uch-research-authenticity`).
- Independent module inspections across Rust backend, Epix XML, Xenia C++, and React frontend.
- Concurrent implementation in **strictly disjoint files** (e.g., `uch-marketplace-content` editing `universal_live_epix.rs` while `uch-universal-live-backend` edits `xbox_connected_service.rs` and `uch-performance-build` edits `scripts/uch_build.ps1`).
- Independent test suites (e.g., Vitest frontend unit tests + targeted Rust unit tests on separate crates/modules).

### Category B — Dependent (Run as Ordered Pipeline Stages)
- Backend API / JSON schema change (`uch-universal-live-backend`) → Xenia C++ consumer hook (`uch-xenia-lowlevel`) → Batched build (`uch-performance-build` / `scripts/uch_build.ps1`) → Live D3D12 visual capture (`uch-testing-qa`).
- Research evidence brief (`uch-research-authenticity`) → Retail 17559 Lua/XUR patch (`uch-xbox-dashboard` / `uch-xenia-lowlevel`).
- Integration tests that require a freshly built binary or new endpoint.

### Category C — Conflicting (Strictly Serialized or Isolated)
- Two agents needing edits to the **same file** (especially monoliths: `uch_live_bridge.cc`, `xbox_live_http_server.rs`, `universal_live_epix.rs`, `src/App.tsx`).
- Two agents compiling the **same build target** (`emulators/xenia-guide-hud-src/build`, `src-tauri/target`, `emulators/XENIA_GUIDE_HUD/xenia_canary.exe`).
- Concurrent live Xenia captures sharing `emulators/XENIA_GUIDE_HUD/guide_capture_*.raw` or the same loopback port (`36939`).

#### Conflict Resolution Protocol
1. **Default**: Assign **one single owner** per file (`docs/agents/FILE_OWNERSHIP.md`); other specialists deliver exact patch specs/contracts to the owner or Coordinator.
2. **Parallel Prototyping (when truly necessary)**: Pass `Workspace: "share"` (for git worktree-style isolated working copy) or `Workspace: "branch"` to `invoke_subagent`, then Coordinator reviews diffs and merges cleanly—never let two agents write the same working-tree file concurrently.
3. **Build Serialization**: All builds go through `scripts/uch_build.ps1`, which acquires `.uch_build.lock` before invoking Ninja/Cargo/Vite and releases it in `finally`.

---

## 5. Non-Negotiable Project Boundaries (Enforced Across All 8 Agents)
1. Preserve the authentic Xbox 360 Retail Dashboard `2.0.17559.0` (never recreate native screens in React/web UI).
2. Zero `"Universal Live"` / `"UCH"` branding visible inside the console UI; zero artificial Universal Live tiles.
3. Zero disk edits to `systems/17559/*` (all patches strictly in guest RAM).
4. Zero proprietary/copyrighted firmware, BIOS, NAND, ROMs, ISOs, or assets committed to the repo.
5. No automatic `git commit` or `git push`.
6. Evidence before assertions: no completion claims without observed build/test output and (for visual changes) inspected D3D12 PNG captures.

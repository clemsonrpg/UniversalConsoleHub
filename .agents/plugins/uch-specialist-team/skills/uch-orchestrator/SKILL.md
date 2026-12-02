---
name: uch-orchestrator
description: >-
  Coordinator runbook for orchestrating the 8 Universal Console Hub specialist
  subagents in parallel, enforcing file ownership, build locking, shared memory
  updates, and real performance telemetry.
---

# Universal Console Hub — Coordinator Runbook

Use this runbook whenever a Universal Console Hub task spans 2+ subsystems, involves research + implementation + verification, or touches high-churn monoliths (`uch_live_bridge.cc`, `xbox_live_http_server.rs`, `universal_live_epix.rs`).

## Step 1: Consult Shared Memory (1 Turn Max)
Read only the needed sections of:
- [KNOWN_FINDINGS.md](../../../../docs/agents/KNOWN_FINDINGS.md)
- [KNOWN_ISSUES.md](../../../../docs/agents/KNOWN_ISSUES.md)
- [FILE_OWNERSHIP.md](../../../../docs/agents/FILE_OWNERSHIP.md)
- [BUILD_AND_TEST_POLICY.md](../../../../docs/agents/BUILD_AND_TEST_POLICY.md)

## Step 2: Decompose & Classify (A / B / C)
Split the request into atomic subtasks and tag each:
- **A (Parallelizable)**: Independent reads, audits, non-overlapping file edits, or separate test domains → launch ALL in the same turn via `invoke_subagent` (or `run_workflow` for fan-out/pipeline).
- **B (Dependent)**: Backend contract → C++ hook → Build → Live QA capture → chain sequentially after the prerequisite completes.
- **C (Conflicting)**: Shared monolith or shared build output → assign ONE owner per file; if two code specialists must prototype concurrently, pass `Workspace: "share"` (or `"branch"`) to `invoke_subagent` and integrate cleanly as Coordinator.

## Step 3: Craft Focused, Self-Contained Briefs
Every `invoke_subagent` prompt MUST include:
1. Exact objective and acceptance criteria.
2. Exact allowed files/directories AND explicit "DO NOT TOUCH" list (from `FILE_OWNERSHIP.md`).
3. Relevant verified facts pasted or referenced from `KNOWN_FINDINGS.md` so the specialist skips redundant exploration.
4. Whether the specialist may run builds (default: **NO** for C++ Release / Rust Release; let Coordinator batch and run ONE build via `scripts/uch_build.ps1`).
5. Required structured handoff output (facts, files touched, tests run, timings).

## Step 4: Wait Reactively & Integrate
- Never poll subagents in a loop; stop calling tools after dispatching and let the system wake you on completion.
- Verify no overlapping file edits occurred (`git status --short`).
- Run ONE batched build via `powershell -ExecutionPolicy Bypass -File scripts/uch_build.ps1 -Target <xenia|rust|frontend> -Config Release`.
- Delegate proportional verification to `uch-testing-qa`.

## Step 5: Update Shared Memory & Metrics
- Append confirmed new facts to `docs/agents/KNOWN_FINDINGS.md` (and any new open limitations to `docs/agents/KNOWN_ISSUES.md`).
- Run `python scripts/uch_metrics.py --min-step <start_step>` to extract real measured timings and append to `docs/agents/WORKFLOW_METRICS.md`.

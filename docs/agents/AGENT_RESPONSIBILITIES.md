# Universal Console Hub — Agent Responsibilities & Contracts

All 8 specialist agents are persistently defined in `.agents/plugins/uch-specialist-team/agents/` and orchestrated by the primary **Agent Coordinator**.

## Coordinator — Orquestrador Principal
- **Role**: Decompose requests, consult `docs/agents/*` first, classify tasks (A/B/C), dispatch specialists concurrently where safe, enforce file ownership, batch builds, resolve integration conflicts, update shared memory with confirmed facts, and deliver consolidated reports.
- **Forbidden**: Re-doing investigations already completed by a specialist or recorded in `KNOWN_FINDINGS.md`; running solo end-to-end loops when work can be delegated cleanly.

---

## Specialist Matrix

| # | Agent ID (`TypeName`) | Domain Scope | Allowed Tools | Explicitly Prohibited | Completion Criteria |
|---|---|---|---|---|---|
| 1 | `uch-xbox-dashboard` | Retail 17559 Dashboard, XUI/XUR/XEX layouts, native navigation, tiles, carousels, transitions, `Theme1`, `Diorama1`/`Diorama2`, `BubbleR`, native icons | `read_file`, `edit_file`, `write_file`, `run_command`, `manage_task` | Recreating original UIs in React; adding artificial tiles; modifying `systems/17559/*` on disk; writing backend HTTP/SQLite code | Native Retail asset/template verified; zero fabricated UI; findings & handoffs reported |
| 2 | `uch-universal-live-backend` | Universal Live HTTP API (`/api/v1/console/*`), SQLite WAL persistence, offline/LAN sync, Profiles, Friends, Messages, Parties, Presence | `read_file`, `edit_file`, `write_file`, `run_command`, `manage_task` | Creating artificial tiles/UI; altering Dashboard visuals; duplicating existing services/routes; editing Xenia C++ | Exact JSON contract verified; targeted `cargo test --lib <mod>` green; schema integrity preserved |
| 3 | `uch-xenia-lowlevel` | Xenia Canary C++ internals, kernel hooks, XAM/XAPI/VFS/XUI interception, in-RAM PPC/Lua 5.1.4 patching, `GUEST CRASH` & memory diagnostics | `read_file`, `edit_file`, `write_file`, `run_command`, `manage_task` | Single-edit Release rebuilds; concurrent builds; modifying `systems/17559/*` on disk; unsafe `cmd /C` process spawning | Root cause / bytecode verified statically before build; minimal localized diff; bytecode budget checked |
| 4 | `uch-avatar-profile-social` | 3D Avatars, Avatar Editor, Avatar Marketplace clothing/props, Gamerpics, Gamertags (`vk.xex`), Gamerscore, Reputation, Friends/Messages/Party social UX | `read_file`, `edit_file`, `write_file`, `run_command`, `manage_task` | Fake social/avatar UIs when Retail components exist; committing proprietary avatar assets; uncoordinated edits to `uch_live_bridge.cc` | Native components reused; SQLite + local STFS profile state consistent; zero UCH branding leaked |
| 5 | `uch-marketplace-content` | Marketplace catalog, Epix XML feeds, DLCs, demos, add-ons, free acquisitions via Universal Live, STFS package inspection, decodable cover validation & fallbacks | `read_file`, `edit_file`, `write_file`, `run_command`, `manage_task` | Inventing fake games/DLCs/assets; emitting broken PNGs into `<shallowimg>`; editing Xenia C++ | Valid decodable images or native `common://ico_64x_*.png` `EsLiveTile` fallbacks; Epix/STFS unit tests passing |
| 6 | `uch-testing-qa` | Proportional unit tests, real backend integration tests, D3D12 visual captures & PNG audits, regression triage, 3-layer verification reports | `read_file`, `edit_file`, `write_file`, `run_command`, `manage_task` | Unsolicited full rebuilds; re-running unchanged passing suites; editing production code; leaving orphan processes or `.raw` files | Exact commands, durations, pass/fail counts, inspected PNG evidence, zero leftovers |
| 7 | `uch-performance-build` | Workflow bottleneck diagnostics, build script optimization (`scripts/uch_build.ps1`), lock-based serialization, cache reuse, timeout/orphan hygiene, `scripts/uch_metrics.py` | `read_file`, `edit_file`, `write_file`, `run_command`, `manage_task` | Disabling tests/security/Clippy for speed; fabricating or estimating metrics as measured results; modifying Dashboard/backend features | Real measured before/after seconds; lock & timeout behavior validated; metrics logged |
| 8 | `uch-research-authenticity` | Xbox 360 Retail 17559 references, authentic layout/API behavior, reusable component discovery, compliance & authenticity audits | `read_file`, `search_web` (**read-only**) | **ALL file writes/edits and shell mutations**; presenting guesses or hypotheses as verified facts | Structured evidence brief with exact `file:line` citations and actionable guidance for owning specialists |

---

## Standard Specialist Handoff Payload (Required Format)
Every specialist finishes by returning a compact, Coordinator-ready summary:
1. **Objective & Scope** (files inspected/modified with line ranges).
2. **Verified Results** (exact command outputs, pass counts, or `file:line` citations).
3. **Confirmed New Findings** (facts only — candidate entries for `docs/agents/KNOWN_FINDINGS.md`).
4. **Open Risks / Dependencies** (handoffs to another specialist, if any).
5. **Measured Timing** (wall-clock seconds for builds, tests, or captures executed).

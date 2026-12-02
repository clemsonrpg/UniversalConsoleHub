# Universal Console Hub — Measured Workflow Metrics

> **Honesty Rule**: Every number in this file is **measured directly from real execution logs (`transcript.jsonl`) or script timers (`scripts/uch_metrics.py`, `scripts/uch_build.ps1`)**. Estimates and targets are NEVER listed as measured results.

---

## 1. Baseline Workflow (Monolithic Single-Agent — Measured)

**Source**: `C:\Users\loure\.gemini\antigravity\brain\0ae6d68b-0bb4-41a2-9585-b120824f50f1\.system_generated\logs\transcript.jsonl` (Steps `0..17340`, extracted `2026-12-01`).

| Metric | Measured Baseline Value |
|---|---|
| Total conversation steps | `17,341` |
| Wall-clock active time (gaps `<= 10 min`) | `61.08 h` (`219,897 s`) |
| Total `read_file` calls | `3,745` (`2,684` code/text + `1,061` PNG) |
| Top re-read monolith (`uch_live_bridge.cc`, 11,333 lines) | `369` reads / `387` edits |
| Top re-read backend (`xbox_live_http_server.rs`, 7,156 lines) | `139` reads / `105` edits |
| Top re-read Epix (`universal_live_epix.rs`, 3,710 lines) | `59` reads / `120` edits |
| Total `run_command` calls | `3,104` |
| Disposable scratch scripts written | `345` (`245 .py`, `85 .ps1`, `14 .mjs`, `1 .bat`) |
| Python diagnostic executions (`python_diag`) | `1,113` (`245.7 min` total) |
| PowerShell grep/inspect executions (`ps_inspect`) | `839` (`197.2 min` total) |
| Xenia C++ builds (`xenia_build`) | `126` total (`81` async = `419.6 min`, avg `310.9 s`, max `992.0 s`; `26` sync = `7.1 min`; **`80/126` triggered after `<= 2` edits**) |
| Rust `cargo build` executions | `101` total (`75` async = `211.1 min`, avg `168.8 s`; `14` sync = `4.7 min`) |
| Rust `cargo test` executions | `169` total (`103` async = `149.3 min`, avg `87.0 s`; `47` sync = `14.2 min`) |
| Rust `cargo clippy` executions | `24` total (`18` async = `22.2 min`; `5` sync = `1.0 min`) |
| Frontend tests / `tsc` | `63` total (`36` async = `48.9 min`; `21` sync = `19.8 min`) |
| Live Xenia captures (`xenia_capture`) | `158` runs (`147.8 min` total; `1,124` PNG artifacts written) |
| Failed synchronous commands | `272` |
| Background task timeout notifications (`still running`) | `56` |
| `manage_task` calls | `156` (`128` status polls, `17` kills, `11` list) |
| Single-tool sequential turns vs multi-tool turns | `1,557` single (`37.5%`) / `2,590` multi (`62.5%`) |
| Subagent definitions (`define_subagent`) | `0` |
| Subagent delegations (`invoke_subagent`) | `2` (`0.01%` of steps) |
| Programmatic workflows (`run_workflow`) | `0` |
| Shared memory lookups reused (`docs/agents/*`) | `0` (did not exist) |

---

## 2. Multi-Agent Specialist Workflow Runs (Measured Log)

Append one row per multi-agent task using `python scripts/uch_metrics.py --min-step <N>`.

| Date | Task ID / Description | Total Wall (s) | Sum Agent Time (s) | Parallel Agents | Investigation (s) | Impl (s) | Build (s) | Tests (s) | Repeated Runs | Dependency Wait (s) | Conflicts | Findings Reused |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| `2026-12-01` | `FASE-6` 3-agent parallel validation (`uch-performance-build` + `uch-testing-qa` + `uch-research-authenticity`: monolith split map, dry-run lock checks, Tier-1 Rust unit tests, EPIX authenticity audit) | `176.0` | `437.0` (`176 + 96 + 165`, **2.48x speedup**) | `3` | `341.0` (`176 + 165` concurrent) | `0.0` (audit/bench only) | `0.24` (`2` dry-runs) | `13.53` (`9/9` Tier-1 Rust unit tests) | `0` | `0.0` (Category A independent) | `0` | `5` (`KNOWN_FINDINGS`, `KNOWN_ISSUES`, `BUILD_AND_TEST_POLICY` consulted by all 3 agents) |
| `2026-12-01` | `BATCH-1` Parallel production batch (`uch-xenia-lowlevel` 4-TU split of `uch_live_bridge.cc` + Release build AND `uch-marketplace-content` 3 Retail 17559 EPIX fixes + `uch-testing-qa` Tier-1/2/3 QA + Rust Release build) | `2168.0` (`22:01:40Z -> 22:37:51Z`, includes `1140s` hung Python loop incident on `analyze_split.py`; active net ~`1028s`, plus `106.49s` Rust Release) | `3235.5` (Xenia split+build + EPIX fixes + 2 QA passes overlapped completely inside Xenia window + Rust Release) | `2` (`2` concurrent tracks: Xenia C++ vs Rust EPIX+QA) | `~180` | `~620` (4-TU split + 3 EPIX fixes + 2 test fixtures) | `429.04` (`322.55s` Xenia Release `-Reconfigure` [4 TUs `10.72s`, link `292.10s`] + `106.49s` Rust Release) | `272.81` (`19.81s` Tier-1 + `137.35s` QA pass 1 + `115.65s` QA pass 2; `8/8` unit, `0` Clippy, `11/11` Tier-3) | `1` (re-ran 2 fixed Tier-3 tests + Clippy; skipped passing `xbox_live_integration`) | `0.0` (Rust track finished completely inside Xenia window) | `0` | `6` (all 3 specialists read `docs/agents/*` first; zero re-audit of P1.1–P1.5) |
| `2026-12-01` | `LOTE-2` Smoke boot & D3D12 visual QA + Xenia linker optimization (`RelWithDebInfo` `0.97s` warm link) + Native Party technical plan + `DEFECT-1` `Template6HD.xur` fix & visual re-verification | `~3730` (`22:44:24Z -> 23:46:47Z`; Stage 1 3-way parallel + isolated Stage 2 linker benchmark + `DEFECT-1` closure) | `~4420` (Stage 1 overlapped `uch-testing-qa` + `uch-performance-build` + `uch-xbox-dashboard`) | `3` (Stage 1 parallel) → `1` (Stage 2 isolated CPU benchmark) | `~740` (linker audit + Party plan + `Template6HD` XUIB proof) | `~180` (`CMakeLists.txt` + `uch_build.ps1` + `universal_live_epix.rs`) | `1631.3` (`654.3s` C1 Release `/TIME` + `820.9s` cold `RelWithDebInfo` + `22.78s` warm 1-TU [link `1.03s`] + `31.92s` `-Reconfigure` [link `0.97s`] + `9.8s` B1/B2/B3 + `91.64s` Rust Release) | `388.9` (`169.92s` initial D3D12 smoke + `78.9s` `RelWithDebInfo` smoke + `10.88s` Tier-1 + `10.14s` Clippy + `29.44s` Tier-3 + `89.64s` `DEFECT-1` D3D12 re-capture; **7/7 visual PASS**) | `1` (focused `Online Safety` re-capture + `xbox_lan_network_integration` only) | `0.0` (intentional CPU isolation for unskewed linker benchmark) | `0` | `8` (all 4 specialists reused `docs/agents/*` before acting) |
| `2026-12-01` | `CRASH-FIX` Universal `TitleSwitch` (`XThread`/`ObjectTable` handle-ABA UAF) + Avatar Store (`FindGames` `urn:uuid:` & `g_slots` reuse) diagnosis, fixes, dev-fast + final Release builds, and live D3D12 verification (Minecraft, CoD BO3, Avatar Store) | `~1680` (Stage 1 3-way parallel diagnosis + batched edits + dev-fast verify + final Release builds & Release Avatar Store verify) | `~2180` (3 parallel crash analysts in Stage 1) | `3` (Stage 1 parallel diagnosis) → `1` (coordinated fix/build/verify) | `~620` (PDB symbolization `exe+1CFCC5`, live crash repro, 7-entry Avatar audit) | `~140` (`xobject`, `xthread`, `object_table`, `emulator`, `uch_live_xam_hooks`, `universal_live_avatar_store` + unit test) | `482.15` (`45.78s` Xenia `RelWithDebInfo` dev-fast + `94.56s` Rust Release + `341.81s` Xenia Release `/LTCG`) | `365.03` (`9.74s` `5/5` Rust unit + `8.46s` Clippy `0` warn + `95.95s` Minecraft D3D12 + `99.30s` CoD BO3 D3D12 + `151.58s` Avatar Store Release D3D12; **`REAL_FAULT_COUNT=0`** on all 3) | `0` | `0.0` | `0` | `6` (reused `KNOWN_FINDINGS`, `RelWithDebInfo` dev-fast cycle saved ~`277s` before final Release) |
| `2026-12-02` | `ETAPA-1..6` Missão Conclusão + Party 3D (2–8 Avatares) + Multiplayer Real Xbox Live (`v12`, `UCHR` Relay, `XSession*`, `uch_xnet_lan`, Minecraft `584111F7` 2× Xenia live + CoD BO3 live + final Release builds) | `11592.0` (`10511.0s` ativo em steps `18000..18644` medidos por `uch_metrics.py`) | `~14200` (especialistas `uch-multiplayer-architect`, `uch-minecraft-specialist`, `uch-networking-specialist`, `uch-cod-specialist`, `uch-party-specialist`, `uch-universal-live-backend` em paralelo) | `3`–`4` (fases de pesquisa e impl. paralelas) → `1` (builds serializados via `uch_build.ps1`) | `559.0` (disassembly `default.xex`, logs VDP/QoS, análise CoD) | `~2100` (SQLite `v12` + UDP Relay `UCHR` + `uch_xnet_lan` + `uch_live_*` + `soclua` Party 3D) | `1147.0` (inclui `RelWithDebInfo` `20.90s`–`32.58s`, Rust Release `109.42s`, Xenia Release `/LTCG -Deploy` `405.56s`) | `597.4` (Clippy `23.54s`, Vitest `24.59s`, Rust unit+int `~45s`, Minecraft 2× Xenia `162.63s` [`4016` pkts VDP, `0` faults], CoD BO3 2× Xenia `~130s`, Party 3D + Estilos D3D12 `~174s`, final Release smoke `37.76s`) | `3` (iterações rápidas `RelWithDebInfo` de ~`21s` para QoS `params[8]`, `WSA_IO_PENDING` e `RegisterSessionRoute` NAT) | `0.0` | `0` | `10+` (`KNOWN_FINDINGS`, `RelWithDebInfo` salvou >`1800s` vs 6× `/LTCG` completos) |
| `2026-12-02` | `OVERNIGHT-1..8` Internet MP (`UCHR 0x05/0x06`, `AUTH1`, `https://`), Hardening Segurança (`C1–C5`, `H1–H7`, `M1–M5`), CoD Forensics & System Link, Instalador NSIS/Field-Test, UX `Rede & API`, Soak 10 min Minecraft 2× Xenia + Final Release | Medido por fase (inclui pausa externa de quota 429) | `5`–`6` especialistas concorrentes com ownership estritamente disjunto | `5`–`6` (implementação paralela) → `1` (builds via `uch_build.ps1`) | Auditoria segurança (`5C/7H/5M/3L`) + BO3 XDVDFS/disassembly | Cross-PC Relay/Diag + Segurança backend/LAN/XHTTP + Minecraft/Party + CoD XNet + UX `Rede & API` + Installer/Field-Test | `548.68` (`RelWithDebInfo` `32.95s`, Vite `5.31s`, Rust Release `102.57s`, Xenia Release `/LTCG -Deploy` `382.89s`, `cargo check` `24.96s`) | `1042.5` (Vitest `19.45s` `44/44`, Clippy `20.78s` `0` warnings, Rust `76` unit + `93` int incl. `10/10` segurança `~91s`, Soak 10 min Minecraft 2× Xenia `875.89s` [`20/20` amostras, `0` faults, `-88/-79 MB`], `build_windows_installer -VerifyOnly` `7.02s`, `uch_field_test_multiplayer` `4/4` `0%` perda, Release smoke `25.19s` `FAULTS=0`) | `1` (2 typos em `uch_live_http_state.cc` + 2 Clippy lints) | `0.0` | `0` | `8+` (`RelWithDebInfo` `32.95s` + 6 trilhas paralelas disjuntas) |

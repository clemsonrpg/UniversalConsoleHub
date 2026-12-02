#!/usr/bin/env python3
"""
Real measured workflow telemetry extractor for Universal Console Hub.
Reads an Antigravity transcript.jsonl (full or step-sliced via --min-step/--max-step)
and prints measured execution counts and wall-clock durations. Never fabricates metrics.
"""
import argparse
import json
import os
import re
import sys
from collections import Counter, defaultdict
from datetime import datetime


def parse_ts(s):
    if not s:
        return None
    try:
        return datetime.fromisoformat(s.replace("Z", "+00:00"))
    except Exception:
        return None


def get_args(tc):
    a = tc.get("args") or tc.get("arguments") or {}
    if isinstance(a, str):
        try:
            a = json.loads(a)
        except Exception:
            a = {}
    return a if isinstance(a, dict) else {}


def classify_command(cmd: str) -> str:
    cl = cmd.lower()
    if "uch_build.ps1" in cl or "cmake --build" in cl or "msbuild" in cl or "build_uch" in cl:
        return "xenia_build" if ("xenia" in cl or "cmake" in cl or "msbuild" in cl or "build_uch" in cl) else "rust_build"
    if "cargo build" in cl:
        return "rust_build"
    if "cargo test" in cl:
        return "rust_test"
    if "cargo clippy" in cl or "cargo check" in cl:
        return "rust_clippy"
    if "capture_" in cl or "xenia_canary.exe" in cl or "hid_test_pad_script" in cl:
        return "xenia_capture"
    if "vitest" in cl or "playwright" in cl or "tsc " in cl or "npm run" in cl:
        return "frontend_test"
    if "python" in cl:
        return "python_diag"
    if "select-string" in cl or "get-content" in cl or "get-childitem" in cl:
        return "ps_inspect"
    if "git " in cl:
        return "git_cmd"
    return "other_cmd"


def analyze(transcript_path: str, min_step: int, max_step: int):
    entries = []
    with open(transcript_path, "r", encoding="utf-8", errors="replace") as f:
        for line in f:
            line = line.strip()
            if not line:
                continue
            try:
                o = json.loads(line)
            except Exception:
                continue
            idx = o.get("step_index")
            if idx is not None:
                if min_step is not None and idx < min_step:
                    continue
                if max_step is not None and idx > max_step:
                    continue
            entries.append(o)

    tool_counts = Counter()
    batch_sizes = Counter()
    cmd_cats = Counter()
    read_paths = Counter()
    edit_paths = Counter()
    subagent_invokes = []
    bg_tasks = {}
    bg_durs = defaultdict(list)
    sync_durs = defaultdict(list)
    failed_sync = 0
    docs_agents_reads = 0

    active_secs = 0.0
    prev_ts = None
    first_ts = None
    last_ts = None

    for i, o in enumerate(entries):
        ts = parse_ts(o.get("created_at"))
        if ts:
            if first_ts is None:
                first_ts = ts
            last_ts = ts
            if prev_ts:
                dt = (ts - prev_ts).total_seconds()
                if 0 < dt <= 600:
                    active_secs += dt
            prev_ts = ts

        t = o.get("type")
        if t == "PLANNER_RESPONSE":
            tcs = o.get("tool_calls") or []
            if tcs:
                batch_sizes[len(tcs)] += 1
            for tc in tcs:
                name = tc.get("name") or ""
                args = get_args(tc)
                tool_counts[name] += 1
                if name == "read_file":
                    p = str(args.get("Path", "")).strip('"')
                    read_paths[p] += 1
                    if "docs\\agents\\" in p.lower() or "docs/agents/" in p.lower():
                        docs_agents_reads += 1
                elif name == "edit_file":
                    edit_paths[str(args.get("Path", "")).strip('"')] += 1
                elif name == "invoke_subagent":
                    subagent_invokes.append({
                        "step": o.get("step_index"),
                        "type": str(args.get("TypeName", "")).strip('"'),
                        "role": str(args.get("Role", "")).strip('"'),
                        "ts": o.get("created_at"),
                    })
                elif name == "run_command":
                    cmd = str(args.get("CommandLine", "")).strip('"')
                    cat = classify_command(cmd)
                    cmd_cats[cat] += 1
                    for j in range(i + 1, min(i + 20, len(entries))):
                        if entries[j].get("type") == "GENERIC":
                            c = entries[j].get("content") or ""
                            if "Tool is running as a background task with task id:" in c:
                                m = re.search(r"task-(\d+)", c)
                                if m:
                                    bg_tasks[m.group(1)] = (cat, parse_ts(entries[j].get("created_at")))
                                break
                            if "Command exited with code" in c:
                                mc = re.search(r"Command exited with code (\d+)", c)
                                if mc and int(mc.group(1)) != 0:
                                    failed_sync += 1
                                m1 = re.search(r"Created At:\s*(\d{4}-\d{2}-\d{2}T[\d:.-]+)", c)
                                m2 = re.search(r"Completed At:\s*(\d{4}-\d{2}-\d{2}T[\d:.-]+)", c)
                                if m1 and m2:
                                    t1, t2 = parse_ts(m1.group(1)), parse_ts(m2.group(1))
                                    if t1 and t2:
                                        d = (t2 - t1).total_seconds()
                                        if 0 <= d < 3600:
                                            sync_durs[cat].append(d)
                                break
        else:
            c = o.get("content") or ""
            if isinstance(c, str) and "finished with result" in c:
                m = re.search(r"task-(\d+)", c)
                if m and m.group(1) in bg_tasks:
                    cat, st = bg_tasks[m.group(1)]
                    if st and ts:
                        d = (ts - st).total_seconds()
                        if 0 <= d < 3600:
                            bg_durs[cat].append(d)

    def total_sec(cat):
        return round(sum(bg_durs[cat]) + sum(sync_durs[cat]), 2)

    wall_span_s = round((last_ts - first_ts).total_seconds(), 2) if (first_ts and last_ts) else 0.0
    single_turns = batch_sizes[1]
    multi_turns = sum(v for k, v in batch_sizes.items() if k >= 2)
    return {
        "steps": len(entries),
        "wall_span_s": wall_span_s,
        "active_s": round(active_secs, 2),
        "single_turns": single_turns,
        "multi_turns": multi_turns,
        "parallel_turn_pct": round(100.0 * multi_turns / max(1, single_turns + multi_turns), 1),
        "tool_counts": dict(tool_counts),
        "cmd_cats": dict(cmd_cats),
        "durations_s": {
            "build": round(total_sec("xenia_build") + total_sec("rust_build"), 2),
            "test": round(total_sec("rust_test") + total_sec("rust_clippy") + total_sec("frontend_test") + total_sec("xenia_capture"), 2),
            "investigation": round(total_sec("python_diag") + total_sec("ps_inspect"), 2),
        },
        "failed_sync_cmds": failed_sync,
        "subagent_invokes": subagent_invokes,
        "docs_agents_reads": docs_agents_reads,
        "top_reads": [(os.path.basename(k), v) for k, v in read_paths.most_common(5)],
        "top_edits": [(os.path.basename(k), v) for k, v in edit_paths.most_common(5)],
    }


def main():
    ap = argparse.ArgumentParser(description="Extract real measured metrics from Antigravity transcript.jsonl")
    ap.add_argument("--transcript", required=True, help="Path to transcript.jsonl")
    ap.add_argument("--min-step", type=int, default=None, help="Inclusive start step_index")
    ap.add_argument("--max-step", type=int, default=None, help="Inclusive end step_index")
    ap.add_argument("--json", action="store_true", help="Output raw JSON")
    args = ap.parse_args()

    if not os.path.exists(args.transcript):
        print(f"ERROR: transcript not found: {args.transcript}", file=sys.stderr)
        sys.exit(1)

    res = analyze(args.transcript, args.min_step, args.max_step)
    if args.json:
        print(json.dumps(res, indent=2))
    else:
        print(f"Steps analyzed: {res['steps']} | Wall span: {res['wall_span_s']}s | Active: {res['active_s']}s")
        print(f"Turns: {res['single_turns']} single / {res['multi_turns']} parallel ({res['parallel_turn_pct']}%)")
        print(f"Subagents invoked: {len(res['subagent_invokes'])} | Shared-memory docs/agents reads: {res['docs_agents_reads']}")
        print(f"Measured cmd durations (s): build={res['durations_s']['build']}, test={res['durations_s']['test']}, investigation={res['durations_s']['investigation']}")
        print(f"Command counts: {res['cmd_cats']} | Failed sync: {res['failed_sync_cmds']}")
        print(f"Top reads: {res['top_reads']}")
        print(f"Top edits: {res['top_edits']}")


if __name__ == "__main__":
    main()

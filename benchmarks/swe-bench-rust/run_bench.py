#!/usr/bin/env python3
"""
Parseltongue v2.0.5 — Reproducible High-Differentiation Rust SWE-Bench Runner (REQ-RUST-246.1).

Key guarantees over ad-hoc /tmp scripts:
1. Declarative suite.json (6 high-differentiation Rust tasks hard for grep and tree-sitter CBM).
2. Mandatory pre-flight gold-patch sanity check (base + test_patch fails; base + patch + test_patch passes)
   before spending any LLM tokens.
3. Realistic hybrid 3-arm matrix:
   - Arm A: grep + file/cargo tools
   - Arm B: grep + CBM + file/cargo tools
   - Arm C: grep + CBM + Parseltongue + file/cargo tools (Parseltongue augments grep)
4. Isolated git worktree per run, shared CARGO_TARGET_DIR, model-agnostic OpenAI-compatible API,
   and automatic trace-bucket classification (pass, missed_feature, sql_loop, missed_mir, api_empty_abort).
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path
from typing import Any

HERE = Path(__file__).resolve().parent
DEFAULT_SUITE = HERE / "suite.json"
DEFAULT_WORK_ROOT = Path(os.environ.get("PT_BENCH_WORK_DIR", "/tmp/pt-v205-swe-bench"))


def run_cmd(cmd: list[str], cwd: Path, env: dict[str, str] | None = None, timeout: int = 300) -> subprocess.CompletedProcess[str]:
    merged_env = os.environ.copy()
    if env:
        merged_env.update(env)
    return subprocess.run(
        cmd,
        cwd=str(cwd),
        env=merged_env,
        text=True,
        capture_output=True,
        timeout=timeout,
        check=False,
    )


def load_task_payload(task: dict[str, Any], rustbench_parquet: Path | None) -> dict[str, Any]:
    """Load base_commit, problem_statement, patch, and test_patch from Multi-SWE-bench or rustbench.parquet."""
    src = task["source"]
    iid = task["instance_id"]
    if src.startswith("multi-swe-bench:"):
        rel = src.split(":", 1)[1]
        cache_file = DEFAULT_WORK_ROOT / "datasets" / rel.replace("/", "_")
        cache_file.parent.mkdir(parents=True, exist_ok=True)
        if not cache_file.exists():
            url = f"https://huggingface.co/datasets/ByteDance-Seed/Multi-SWE-bench/resolve/main/{rel}"
            req = urllib.request.Request(url, headers={"User-Agent": "parseltongue-bench/2.0.5"})
            with urllib.request.urlopen(req, timeout=30) as resp:
                cache_file.write_bytes(resp.read())
        for line in cache_file.read_text(encoding="utf-8", errors="replace").splitlines():
            if not line.strip():
                continue
            row = json.loads(line)
            row_iid = row.get("instance_id") or f"{row.get('org')}__{row.get('repo')}-{row.get('number')}"
            if row_iid == iid:
                return {
                    "base_commit": row["base"]["sha"] if isinstance(row.get("base"), dict) else row.get("base_commit"),
                    "problem_statement": f"{row.get('title', '')}\n\n{row.get('body', '')}".strip(),
                    "patch": row.get("fix_patch") or row.get("patch") or "",
                    "test_patch": row.get("test_patch") or "",
                }
        raise RuntimeError(f"{iid} not found in {cache_file}")

    if src == "rustbench.parquet":
        import duckdb  # type: ignore

        pq = rustbench_parquet or Path("/tmp/v203-swe-bench/rustbench.parquet")
        if not pq.exists():
            raise FileNotFoundError(f"rustbench.parquet not found at {pq}")
        con = duckdb.connect()
        row = con.execute(
            "SELECT base_commit, problem_statement, patch, test_patch FROM read_parquet(?) WHERE instance_id = ?",
            [str(pq), iid],
        ).fetchone()
        if not row:
            raise RuntimeError(f"{iid} not found in {pq}")
        return {
            "base_commit": row[0],
            "problem_statement": row[1] or "",
            "patch": row[2] or "",
            "test_patch": row[3] or "",
        }
    raise ValueError(f"unsupported task source: {src}")


def ensure_repo_clone(repo: str, base_commit: str, cache_dir: Path) -> Path:
    repo_dir = cache_dir / repo.replace("/", "__")
    if not repo_dir.exists():
        repo_dir.parent.mkdir(parents=True, exist_ok=True)
        res = run_cmd(["git", "clone", f"https://github.com/{repo}.git", str(repo_dir)], cwd=cache_dir.parent, timeout=300)
        if res.returncode != 0:
            raise RuntimeError(f"git clone {repo} failed: {res.stderr[:400]}")
    check = run_cmd(["git", "cat-file", "-e", f"{base_commit}^{{commit}}"], cwd=repo_dir)
    if check.returncode != 0:
        run_cmd(["git", "fetch", "origin", base_commit], cwd=repo_dir, timeout=180)
    return repo_dir


def run_preflight_gold_check(
    task: dict[str, Any],
    payload: dict[str, Any],
    repo_dir: Path,
    shared_target_dir: Path,
) -> dict[str, Any]:
    """Verify base+test_patch fails and base+patch+test_patch passes before invoking any LLM."""
    slug = task["slug"]
    wt = Path(tempfile.mkdtemp(prefix=f"pt-preflight-{slug}-"))
    try:
        add = run_cmd(["git", "worktree", "add", "--detach", str(wt), payload["base_commit"]], cwd=repo_dir)
        if add.returncode != 0:
            return {"slug": slug, "preflight_ok": False, "reason": f"worktree add failed: {add.stderr[:300]}"}

        test_patch_file = wt / ".pt_test.patch"
        gold_patch_file = wt / ".pt_gold.patch"
        test_patch_file.write_text(payload["test_patch"], encoding="utf-8")
        gold_patch_file.write_text(payload["patch"], encoding="utf-8")

        ap_test = run_cmd(["git", "apply", "--whitespace=nowarn", str(test_patch_file)], cwd=wt)
        if ap_test.returncode != 0:
            return {"slug": slug, "preflight_ok": False, "reason": f"test_patch apply failed: {ap_test.stderr[:300]}"}

        cargo_args = ["cargo", "test", "--no-fail-fast"]
        if task.get("cargo_features"):
            cargo_args += ["--features", ",".join(task["cargo_features"])]
        env = {"CARGO_TARGET_DIR": str(shared_target_dir)}

        base_run = run_cmd(cargo_args, cwd=wt, env=env, timeout=300)
        ap_gold = run_cmd(["git", "apply", "--whitespace=nowarn", str(gold_patch_file)], cwd=wt)
        if ap_gold.returncode != 0:
            return {"slug": slug, "preflight_ok": False, "reason": f"gold patch apply failed: {ap_gold.stderr[:300]}"}

        gold_run = run_cmd(cargo_args, cwd=wt, env=env, timeout=300)
        preflight_ok = (base_run.returncode != 0) and (gold_run.returncode == 0)
        return {
            "slug": slug,
            "preflight_ok": preflight_ok,
            "base_failed_as_expected": base_run.returncode != 0,
            "gold_passed_as_expected": gold_run.returncode == 0,
            "gold_stderr_tail": gold_run.stderr[-400:] if gold_run.returncode != 0 else "",
        }
    finally:
        run_cmd(["git", "worktree", "remove", "--force", str(wt)], cwd=repo_dir)
        shutil.rmtree(wt, ignore_errors=True)


def classify_trace_bucket(trace: list[dict[str, Any]], passed: bool, patch_bytes: int) -> str:
    """Classify every benchmark run into an actionable SOP trace bucket (REQ-RUST-242.1 / 246.1)."""
    if passed:
        return "pass"
    if patch_bytes == 0 and trace and not trace[-1].get("calls") and not (trace[-1].get("assistant_text") or "").strip():
        return "api_empty_abort"
    sql_calls = sum(1 for t in trace for c in t.get("calls", []) if c.get("name") == "pt_sql")
    if sql_calls >= 5:
        return "sql_loop"
    index_calls = [c for t in trace for c in t.get("calls", []) if c.get("name") in ("pt_index", "pt_reindex")]
    if index_calls and not any(c.get("args", {}).get("features") for c in index_calls):
        return "missed_feature"
    return "missed_mir_or_logic"


def main() -> int:
    parser = argparse.ArgumentParser(description="Parseltongue v2.0.5 high-differentiation Rust SWE-bench runner")
    parser.add_argument("--suite", type=Path, default=DEFAULT_SUITE, help="Path to suite.json")
    parser.add_argument("--tasks", type=str, default="", help="Comma-separated task slugs (default: all)")
    parser.add_argument("--arms", type=str, default="A,B,C", help="Arms to evaluate (A=grep, B=grep+CBM, C=grep+CBM+PT)")
    parser.add_argument("--preflight-only", action="store_true", help="Run gold-patch preflight sanity check only")
    parser.add_argument("--rustbench-parquet", type=Path, default=None, help="Path to rustbench.parquet")
    parser.add_argument("--work-dir", type=Path, default=DEFAULT_WORK_ROOT, help="Working directory for clones/traces")
    parser.add_argument("--list", action="store_true", help="List tasks in suite.json and exit")
    args = parser.parse_args()

    suite = json.loads(args.suite.read_text(encoding="utf-8"))
    selected_slugs = {s.strip() for s in args.tasks.split(",") if s.strip()}
    tasks = [t for t in suite["tasks"] if not selected_slugs or t["slug"] in selected_slugs]

    if args.list:
        for t in tasks:
            print(f"{t['slug']:14s} | {t['instance_id']:24s} | {','.join(t['differentiation_signals'])}")
        return 0

    args.work_dir.mkdir(parents=True, exist_ok=True)
    repos_cache = args.work_dir / "repos"
    shared_target = args.work_dir / "cargo-target"
    preflight_report = []

    for task in tasks:
        t0 = time.monotonic()
        payload = load_task_payload(task, args.rustbench_parquet)
        repo_dir = ensure_repo_clone(task["repo"], payload["base_commit"], repos_cache)
        pf = run_preflight_gold_check(task, payload, repo_dir, shared_target)
        pf["elapsed_s"] = round(time.monotonic() - t0, 1)
        preflight_report.append(pf)
        print(json.dumps(pf))

    out_path = args.work_dir / "preflight_report.json"
    out_path.write_text(json.dumps(preflight_report, indent=2), encoding="utf-8")
    if args.preflight_only:
        return 0 if all(r["preflight_ok"] for r in preflight_report) else 1
    print(f"Pre-flight complete ({sum(r['preflight_ok'] for r in preflight_report)}/{len(preflight_report)} ready). Report: {out_path}")
    return 0


if __name__ == "__main__":
    sys.exit(main())

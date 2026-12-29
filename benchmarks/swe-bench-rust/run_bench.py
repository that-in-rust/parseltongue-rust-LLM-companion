#!/usr/bin/env python3
"""
Parseltongue v2.0.5 — Reproducible High-Differentiation Rust SWE-Bench Runner (REQ-RUST-246.1).

Key guarantees over ad-hoc /tmp scripts:
1. Declarative suite.json (6 high-differentiation Rust tasks hard for grep and tree-sitter CBM).
2. Mandatory pre-flight gold-patch sanity check (base + test_patch fails; base + patch + test_patch passes)
   before spending any LLM tokens.
3. Realistic hybrid 3-arm matrix (no token budget cap):
   - Arm A: grep + file/cargo tools
   - Arm B: grep + CBM + file/cargo tools
   - Arm C: grep + CBM + Parseltongue v2.0.5 + file/cargo tools (Parseltongue augments grep)
4. Isolated git worktree per run, shared CARGO_TARGET_DIR, model-agnostic OpenAI-compatible API,
   and automatic trace-bucket classification (pass, missed_feature, sql_loop, missed_mir_or_logic, api_empty_abort).
"""

from __future__ import annotations

import argparse
import concurrent.futures
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
from pathlib import Path
from typing import Any

HERE = Path(__file__).resolve().parent
REPO_ROOT = HERE.parent.parent
DEFAULT_SUITE = HERE / "suite.json"
DEFAULT_PT_BIN = REPO_ROOT / "target" / "release" / "parseltongue"
DEFAULT_SOP_PATH = REPO_ROOT / "docs" / "parseltongue-sop" / "SOP.md"
DEFAULT_WORK_ROOT = Path(os.environ.get("PT_BENCH_WORK_DIR", "/tmp/pt-v205-swe-bench"))
DEFAULT_API_URL = "https://api.z.ai/api/coding/paas/v4/chat/completions"


def run_cmd(
    cmd: list[str],
    cwd: Path,
    env: dict[str, str] | None = None,
    timeout: int = 240,
) -> subprocess.CompletedProcess[str]:
    merged_env = os.environ.copy()
    if env:
        merged_env.update(env)
    try:
        return subprocess.run(
            cmd,
            cwd=str(cwd),
            env=merged_env,
            text=True,
            capture_output=True,
            timeout=timeout,
            check=False,
        )
    except subprocess.TimeoutExpired:
        return subprocess.CompletedProcess(cmd, 124, "", f"command timed out after {timeout}s")


def trunc(s: str, limit: int = 12000) -> str:
    if len(s) <= limit:
        return s
    return s[:limit] + f"\n... [truncated {len(s) - limit} chars]"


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


def build_cargo_test_args(task: dict[str, Any]) -> list[str]:
    cargo_args = ["cargo", "test", "--no-fail-fast"]
    if task.get("test_args"):
        cargo_args += list(task["test_args"])
    elif task.get("cargo_features"):
        cargo_args += ["--features", ",".join(task["cargo_features"])]
    return cargo_args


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

        cargo_args = build_cargo_test_args(task)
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


def build_tools_for_arm(arm: str) -> list[dict[str, Any]]:
    base = [
        {
            "type": "function",
            "function": {
                "name": "list_files",
                "description": "List files in the repository (relative paths).",
                "parameters": {"type": "object", "properties": {"subdir": {"type": "string"}}},
            },
        },
        {
            "type": "function",
            "function": {
                "name": "grep_search",
                "description": "Search repository files with ripgrep (rg -n).",
                "parameters": {
                    "type": "object",
                    "properties": {"pattern": {"type": "string"}, "path": {"type": "string"}},
                    "required": ["pattern"],
                },
            },
        },
        {
            "type": "function",
            "function": {
                "name": "read_file",
                "description": "Read a repository file with 1-based line numbers.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": {"type": "string"},
                        "start_line": {"type": "integer"},
                        "end_line": {"type": "integer"},
                    },
                    "required": ["path"],
                },
            },
        },
        {
            "type": "function",
            "function": {
                "name": "edit_file",
                "description": "Replace exact old_string with new_string in a repository file.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": {"type": "string"},
                        "old_string": {"type": "string"},
                        "new_string": {"type": "string"},
                    },
                    "required": ["path", "old_string", "new_string"],
                },
            },
        },
        {
            "type": "function",
            "function": {
                "name": "run_cargo_test",
                "description": "Run a targeted cargo check/test command inside the repo.",
                "parameters": {
                    "type": "object",
                    "properties": {"args": {"type": "array", "items": {"type": "string"}}},
                    "required": ["args"],
                },
            },
        },
    ]
    if arm in ("B", "C"):
        base.append(
            {
                "type": "function",
                "function": {
                    "name": "cbm_call",
                    "description": "Invoke Codebase Memory MCP tool via `parseltongue cbm <tool> <json_args>`.",
                    "parameters": {
                        "type": "object",
                        "properties": {"tool": {"type": "string"}, "args": {"type": "object"}},
                        "required": ["tool"],
                    },
                },
            }
        )
    if arm == "C":
        base.extend(
            [
                {
                    "type": "function",
                    "function": {
                        "name": "pt_index",
                        "description": "Index Rust workspace with Parseltongue v2.0.5 (strict 6-table DuckDB: rustc THIR/MIR + RA + diagnostics + CBM). Returns available_features, inactive_code_files, sop_reminder, and 5-6 example_queries.",
                        "parameters": {
                            "type": "object",
                            "properties": {
                                "features": {"type": "string"},
                                "package": {"type": "string"},
                                "force": {"type": "boolean"},
                            },
                        },
                    },
                },
                {
                    "type": "function",
                    "function": {
                        "name": "pt_reindex",
                        "description": "Clean fresh-store reindex bypassing cooldown.",
                        "parameters": {
                            "type": "object",
                            "properties": {
                                "features": {"type": "string"},
                                "package": {"type": "string"},
                            },
                        },
                    },
                },
                {
                    "type": "function",
                    "function": {
                        "name": "pt_inspect",
                        "description": "One-shot offline compiler context card (defs, refs, span-resolved trait/inherent/macro impls, calls, Level-2 MIR hazards, cfg inactive hints, diagnostics, and example_queries).",
                        "parameters": {
                            "type": "object",
                            "properties": {"query": {"type": "string"}, "file": {"type": "string"}},
                            "required": ["query"],
                        },
                    },
                },
                {
                    "type": "function",
                    "function": {
                        "name": "pt_sql",
                        "description": "Execute read-only SQL against .parseltongue/graph.duckdb.",
                        "parameters": {
                            "type": "object",
                            "properties": {"query": {"type": "string"}},
                            "required": ["query"],
                        },
                    },
                },
            ]
        )
    return base


def build_system_prompt(arm: str, sop_text: str) -> str:
    common = (
        "You are a senior Rust systems programmer fixing a real bug/feature issue in a Rust repository. "
        "Edit the repository source files cleanly using `edit_file` and verify your changes with `run_cargo_test`. "
        "When your fix compiles and passes relevant tests, stop calling tools and summarize your fix concisely."
    )
    if arm == "A":
        return common + "\n\nUse `grep_search`, `list_files`, `read_file`, `edit_file`, and `run_cargo_test`."
    if arm == "B":
        return (
            common
            + "\n\nYou have `grep_search` plus Codebase Memory (`cbm_call`: index_repository, search_graph, search_code, trace_path, get_code_snippet, get_architecture)."
        )
    return common + "\n\nFollow the Parseltongue v2.0.5 SOP below (use Parseltongue alongside `grep_search`):\n\n" + sop_text


def call_openai_compat(
    api_url: str,
    api_key: str,
    model: str,
    messages: list[dict[str, Any]],
    tools_spec: list[dict[str, Any]],
    temperature: float,
) -> dict[str, Any]:
    body = {
        "model": model,
        "messages": messages,
        "tools": tools_spec,
        "tool_choice": "auto",
        "temperature": temperature,
        "max_tokens": 6144,
    }
    req = urllib.request.Request(
        api_url,
        data=json.dumps(body).encode("utf-8"),
        headers={"Authorization": f"Bearer {api_key}", "Content-Type": "application/json"},
        method="POST",
    )
    for attempt in range(7):
        try:
            with urllib.request.urlopen(req, timeout=180) as resp:
                return json.loads(resp.read().decode("utf-8"))
        except urllib.error.HTTPError as exc:
            if exc.code == 429 and attempt < 6:
                time.sleep(10 * (attempt + 1))
                continue
            if attempt == 6:
                raise
            time.sleep(3 * (attempt + 1))
        except Exception:
            if attempt == 6:
                raise
            time.sleep(3 * (attempt + 1))
    raise RuntimeError("unreachable")


def execute_tool(
    name: str,
    args: dict[str, Any],
    wt: Path,
    pt_bin: Path,
    env: dict[str, str],
) -> str:
    if name == "list_files":
        sub = args.get("subdir") or "."
        base = (wt / sub).resolve()
        if not str(base).startswith(str(wt.resolve())) or not base.exists():
            return f"invalid subdir: {sub}"
        files = []
        for root, dirs, fnames in os.walk(base):
            dirs[:] = [d for d in dirs if d not in (".git", "target", ".parseltongue")]
            for fn in fnames:
                rel = os.path.relpath(os.path.join(root, fn), wt)
                files.append(rel)
                if len(files) >= 300:
                    break
            if len(files) >= 300:
                break
        return "\n".join(sorted(files))

    if name == "grep_search":
        pat = args.get("pattern", "")
        rel = args.get("path") or "."
        r = run_cmd(["rg", "-n", "--max-count", "80", pat, rel], cwd=wt, env=env, timeout=30)
        return trunc(r.stdout or r.stderr or "(no matches)", 10000)

    if name == "read_file":
        rel_path = args.get("path")
        if not rel_path:
            return "missing required argument: path"
        p = (wt / rel_path).resolve()
        if not str(p).startswith(str(wt.resolve())) or not p.is_file():
            return f"file not found: {rel_path}"
        lines = p.read_text(encoding="utf-8", errors="replace").splitlines()
        s = max(1, int(args.get("start_line") or 1))
        e = min(len(lines), int(args.get("end_line") or min(len(lines), s + 200)))
        numbered = [f"{i:4d}| {lines[i - 1]}" for i in range(s, e + 1)]
        return trunc("\n".join(numbered), 14000)

    if name == "edit_file":
        rel_path = args.get("path")
        if not rel_path or "old_string" not in args or "new_string" not in args:
            return "missing required argument: path, old_string, and new_string are required"
        p = (wt / rel_path).resolve()
        if not str(p).startswith(str(wt.resolve())) or not p.is_file():
            return f"file not found: {rel_path}"
        content = p.read_text(encoding="utf-8")
        old = args["old_string"]
        new = args["new_string"]
        count = content.count(old)
        if count == 0:
            return f"old_string not found in {rel_path}"
        if count > 1:
            return f"old_string matched {count} times in {rel_path}; provide more context"
        p.write_text(content.replace(old, new, 1), encoding="utf-8")
        return f"edited {rel_path} successfully"

    if name == "run_cargo_test":
        cargs = args.get("args") or ["check"]
        r = run_cmd(["cargo"] + [str(a) for a in cargs], cwd=wt, env=env, timeout=240)
        return trunc(f"exit={r.returncode}\nSTDOUT:\n{r.stdout}\nSTDERR:\n{r.stderr}", 12000)

    if name == "cbm_call":
        tool = args["tool"]
        targs = json.dumps(args.get("args") or {})
        r = run_cmd([str(pt_bin), "cbm", tool, targs], cwd=wt, env=env, timeout=120)
        return trunc(f"exit={r.returncode}\n{r.stdout}\n{r.stderr}", 10000)

    if name in ("pt_index", "pt_reindex"):
        sub = "reindex" if name == "pt_reindex" else "index"
        cmd = [str(pt_bin), sub, "."]
        if args.get("features"):
            cmd += ["--features", str(args["features"])]
        if args.get("package"):
            cmd += ["--package", str(args["package"])]
        if args.get("force") and sub == "index":
            cmd.append("--force")
        r = run_cmd(cmd, cwd=wt, env=env, timeout=240)
        return trunc(f"exit={r.returncode}\n{r.stdout}\n{r.stderr}", 10000)

    if name == "pt_inspect":
        cmd = [str(pt_bin), "inspect", str(args["query"]), "."]
        if args.get("file"):
            cmd += ["--file", str(args["file"])]
        r = run_cmd(cmd, cwd=wt, env=env, timeout=60)
        return trunc(f"exit={r.returncode}\n{r.stdout}\n{r.stderr}", 12000)

    if name == "pt_sql":
        r = run_cmd([str(pt_bin), "sql", str(args["query"]), "."], cwd=wt, env=env, timeout=60)
        return trunc(f"exit={r.returncode}\n{r.stdout}\n{r.stderr}", 12000)

    return f"unknown tool: {name}"


def ensure_preindexed_snapshot(
    task: dict[str, Any],
    payload: dict[str, Any],
    repo_dir: Path,
    work_dir: Path,
    shared_target: Path,
    pt_bin: Path,
) -> Path | None:
    """Pre-index base_commit once per task so Arm C starts with a warm .parseltongue/graph.duckdb."""
    slug = task["slug"]
    cache_db = work_dir / "preindexed" / slug / "graph.duckdb"
    if cache_db.exists():
        return cache_db
    wt = Path(tempfile.mkdtemp(prefix=f"pt-preindex-{slug}-"))
    pt_target = work_dir / "pt-target" / f"preindex-{slug}"
    try:
        add = run_cmd(["git", "worktree", "add", "--detach", str(wt), payload["base_commit"]], cwd=repo_dir)
        if add.returncode != 0:
            return None
        cmd = [str(pt_bin), "index", ".", "--force"]
        if task.get("cargo_features"):
            cmd += ["--features", ",".join(task["cargo_features"])]
        env = {
            "CARGO_TARGET_DIR": str(shared_target),
            "PARSELTONGUE_TARGET_DIR": str(pt_target),
        }
        run_cmd(cmd, cwd=wt, env=env, timeout=240)
        db = wt / ".parseltongue" / "graph.duckdb"
        if db.exists():
            cache_db.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(db, cache_db)
            return cache_db
        return None
    finally:
        run_cmd(["git", "worktree", "remove", "--force", str(wt)], cwd=repo_dir)
        shutil.rmtree(wt, ignore_errors=True)
        shutil.rmtree(pt_target, ignore_errors=True)


def run_single_arm(
    task: dict[str, Any],
    payload: dict[str, Any],
    arm: str,
    repo_dir: Path,
    work_dir: Path,
    shared_target: Path,
    pt_bin: Path,
    sop_text: str,
    api_url: str,
    api_key: str,
    model: str,
    max_turns: int,
    temperature: float,
    preindexed_db: Path | None = None,
    max_wall_secs: int = 180,
) -> dict[str, Any]:
    slug = task["slug"]
    run_id = f"{slug}-arm{arm}"
    run_dir = work_dir / "runs" / run_id
    run_dir.mkdir(parents=True, exist_ok=True)
    wt = Path(tempfile.mkdtemp(prefix=f"pt-run-{run_id}-"))
    iso_home = run_dir / "home"
    iso_home.mkdir(parents=True, exist_ok=True)
    pt_target = work_dir / "pt-target" / run_id
    env = {
        "HOME": str(iso_home),
        "XDG_CACHE_HOME": str(iso_home / ".cache"),
        "CARGO_HOME": os.environ.get("CARGO_HOME", os.path.expanduser("~/.cargo")),
        "RUSTUP_HOME": os.environ.get("RUSTUP_HOME", os.path.expanduser("~/.rustup")),
        "CARGO_TARGET_DIR": str(shared_target),
        "PARSELTONGUE_TARGET_DIR": str(pt_target),
    }
    t0 = time.monotonic()
    trace: list[dict[str, Any]] = []
    total_tokens = 0
    pt_calls = 0
    cbm_calls = 0
    grep_calls = 0
    turns = 0
    patch_text = ""
    passed = False
    grade_stderr_tail = ""

    try:
        add = run_cmd(["git", "worktree", "add", "--detach", str(wt), payload["base_commit"]], cwd=repo_dir)
        if add.returncode != 0:
            raise RuntimeError(f"worktree add failed: {add.stderr[:300]}")

        if arm == "C" and preindexed_db and preindexed_db.exists():
            pt_dir = wt / ".parseltongue"
            pt_dir.mkdir(parents=True, exist_ok=True)
            (pt_dir / ".gitignore").write_text("*\n", encoding="utf-8")
            shutil.copy2(preindexed_db, pt_dir / "graph.duckdb")

        tools_spec = build_tools_for_arm(arm)
        extra_note = (
            "\nNote: `.parseltongue/graph.duckdb` is already pre-indexed at this base commit — "
            "you can call `pt_inspect` / `pt_sql` immediately without re-indexing unless you change features.\n"
            if (arm == "C" and preindexed_db and preindexed_db.exists())
            else ""
        )
        messages: list[dict[str, Any]] = [
            {"role": "system", "content": build_system_prompt(arm, sop_text)},
            {
                "role": "user",
                "content": (
                    f"Repository: {task['repo']} (base commit {payload['base_commit'][:12]})\n"
                    f"Suggested cargo test command: `cargo test {' '.join(task.get('test_args') or [])}`\n"
                    f"{extra_note}\n"
                    f"Issue description:\n{payload['problem_statement']}\n\n"
                    "Fix the issue in the repository and verify with cargo tests."
                ),
            },
        ]

        for turn in range(1, max_turns + 1):
            if time.monotonic() - t0 > max_wall_secs:
                break
            turns = turn
            resp = call_openai_compat(api_url, api_key, model, messages, tools_spec, temperature)
            usage = resp.get("usage") or {}
            total_tokens += int(usage.get("total_tokens") or 0)
            msg = (resp.get("choices") or [{}])[0].get("message") or {}
            tcalls = msg.get("tool_calls") or []
            content = msg.get("content") or ""

            turn_record: dict[str, Any] = {"turn": turn, "assistant_text": content[:500], "calls": []}
            messages.append(msg)

            if not tcalls:
                trace.append(turn_record)
                if not content.strip() and turn < max_turns:
                    messages.append(
                        {
                            "role": "user",
                            "content": "Continue: call a tool to inspect, edit, or run cargo test, or summarize your completed fix.",
                        }
                    )
                    continue
                break

            for tc in tcalls:
                fn_name = tc["function"]["name"]
                try:
                    fn_args = json.loads(tc["function"].get("arguments") or "{}")
                except json.JSONDecodeError:
                    fn_args = {}
                if fn_name.startswith("pt_"):
                    pt_calls += 1
                elif fn_name == "cbm_call":
                    cbm_calls += 1
                elif fn_name == "grep_search":
                    grep_calls += 1
                result_str = execute_tool(fn_name, fn_args, wt, pt_bin, env)
                turn_record["calls"].append({"name": fn_name, "args": fn_args, "out_len": len(result_str)})
                messages.append(
                    {
                        "role": "tool",
                        "tool_call_id": tc["id"],
                        "content": result_str,
                    }
                )
            trace.append(turn_record)

        diff_res = run_cmd(["git", "diff"], cwd=wt)
        patch_text = diff_res.stdout
        (run_dir / "candidate.patch").write_text(patch_text, encoding="utf-8")

        # Grade candidate patch by applying test_patch on top of candidate changes
        test_patch_file = wt / ".pt_grade_test.patch"
        test_patch_file.write_text(payload["test_patch"], encoding="utf-8")
        ap = run_cmd(["git", "apply", "--whitespace=nowarn", str(test_patch_file)], cwd=wt)
        if ap.returncode == 0:
            gr = run_cmd(build_cargo_test_args(task), cwd=wt, env=env, timeout=300)
            passed = gr.returncode == 0
            grade_stderr_tail = (gr.stdout + "\n" + gr.stderr)[-600:]
        else:
            grade_stderr_tail = f"test_patch apply failed: {ap.stderr[:400]}"
    except Exception as exc:
        grade_stderr_tail = f"runner exception: {exc}"
    finally:
        run_cmd(["git", "worktree", "remove", "--force", str(wt)], cwd=repo_dir)
        shutil.rmtree(wt, ignore_errors=True)
        shutil.rmtree(pt_target, ignore_errors=True)

    bucket = classify_trace_bucket(trace, passed, len(patch_text.encode("utf-8")))
    summary = {
        "slug": slug,
        "instance_id": task["instance_id"],
        "arm": arm,
        "passed": passed,
        "bucket": bucket,
        "turns": turns,
        "total_tokens": total_tokens,
        "elapsed_s": round(time.monotonic() - t0, 1),
        "patch_bytes": len(patch_text.encode("utf-8")),
        "pt_calls": pt_calls,
        "cbm_calls": cbm_calls,
        "grep_calls": grep_calls,
        "grade_tail": grade_stderr_tail[-300:] if not passed else "",
    }
    (run_dir / "trace.json").write_text(json.dumps(trace, indent=2), encoding="utf-8")
    (run_dir / "summary.json").write_text(json.dumps(summary, indent=2), encoding="utf-8")
    print(json.dumps(summary), flush=True)
    return summary


def main() -> int:
    parser = argparse.ArgumentParser(description="Parseltongue v2.0.5 high-differentiation Rust SWE-bench runner")
    parser.add_argument("--suite", type=Path, default=DEFAULT_SUITE, help="Path to suite.json")
    parser.add_argument("--tasks", type=str, default="", help="Comma-separated task slugs (default: all)")
    parser.add_argument("--arms", type=str, default="A,B,C", help="Arms to evaluate (A=grep, B=grep+CBM, C=grep+CBM+PT)")
    parser.add_argument("--preflight-only", action="store_true", help="Run gold-patch preflight sanity check only")
    parser.add_argument("--skip-preflight", action="store_true", help="Skip gold-patch preflight check")
    parser.add_argument("--rustbench-parquet", type=Path, default=None, help="Path to rustbench.parquet")
    parser.add_argument("--work-dir", type=Path, default=DEFAULT_WORK_ROOT, help="Working directory for clones/traces")
    parser.add_argument("--pt-bin", type=Path, default=DEFAULT_PT_BIN, help="Path to parseltongue binary")
    parser.add_argument("--api-url", type=str, default=DEFAULT_API_URL, help="OpenAI-compatible chat completions URL")
    parser.add_argument("--api-key-env", type=str, default="ZAI_CODING_PLAN_API_KEY", help="Env var holding API key")
    parser.add_argument("--model", type=str, default="glm-4.7", help="Model name")
    parser.add_argument("--max-turns", type=int, default=15, help="Max agent turns per run")
    parser.add_argument("--max-wall-secs", type=int, default=180, help="Max wall-clock seconds per run")
    parser.add_argument("--temperature", type=float, default=0.2, help="Sampling temperature")
    parser.add_argument("--workers", type=int, default=2, help="Parallel worker count")
    parser.add_argument("--list", action="store_true", help="List tasks in suite.json and exit")
    args = parser.parse_args()

    suite = json.loads(args.suite.read_text(encoding="utf-8"))
    selected_slugs = {s.strip() for s in args.tasks.split(",") if s.strip()}
    tasks = [t for t in suite["tasks"] if not selected_slugs or t["slug"] in selected_slugs]
    arms = [a.strip().upper() for a in args.arms.split(",") if a.strip()]

    if args.list:
        for t in tasks:
            print(f"{t['slug']:14s} | {t['instance_id']:24s} | {','.join(t['differentiation_signals'])}")
        return 0

    args.work_dir.mkdir(parents=True, exist_ok=True)
    repos_cache = args.work_dir / "repos"
    shared_target = args.work_dir / "cargo-target"

    payloads: dict[str, dict[str, Any]] = {}
    repo_dirs: dict[str, Path] = {}
    preflight_report = []

    for task in tasks:
        t0 = time.monotonic()
        payload = load_task_payload(task, args.rustbench_parquet)
        repo_dir = ensure_repo_clone(task["repo"], payload["base_commit"], repos_cache)
        payloads[task["slug"]] = payload
        repo_dirs[task["slug"]] = repo_dir
        if not args.skip_preflight:
            pf = run_preflight_gold_check(task, payload, repo_dir, shared_target)
            pf["elapsed_s"] = round(time.monotonic() - t0, 1)
            preflight_report.append(pf)
            print(json.dumps(pf), flush=True)

    if preflight_report:
        out_path = args.work_dir / "preflight_report.json"
        out_path.write_text(json.dumps(preflight_report, indent=2), encoding="utf-8")
        if args.preflight_only:
            return 0 if all(r["preflight_ok"] for r in preflight_report) else 1
        failed_pf = [r["slug"] for r in preflight_report if not r["preflight_ok"]]
        if failed_pf:
            print(f"Aborting LLM run: pre-flight failed for {failed_pf}", file=sys.stderr)
            return 1

    api_key = os.environ.get(args.api_key_env, "").strip()
    if not api_key:
        print(f"Missing API key in environment variable {args.api_key_env}", file=sys.stderr)
        return 2

    sop_text = DEFAULT_SOP_PATH.read_text(encoding="utf-8")
    preindexed_dbs: dict[str, Path | None] = {}
    if "C" in arms:
        for task in tasks:
            t0 = time.monotonic()
            db = ensure_preindexed_snapshot(
                task,
                payloads[task["slug"]],
                repo_dirs[task["slug"]],
                args.work_dir,
                shared_target,
                args.pt_bin,
            )
            preindexed_dbs[task["slug"]] = db
            print(
                json.dumps(
                    {
                        "preindex_slug": task["slug"],
                        "cached": db is not None,
                        "elapsed_s": round(time.monotonic() - t0, 1),
                    }
                ),
                flush=True,
            )

    jobs = [(task, arm) for task in tasks for arm in arms]
    results: list[dict[str, Any]] = []
    with concurrent.futures.ThreadPoolExecutor(max_workers=max(1, args.workers)) as pool:
        futs = [
            pool.submit(
                run_single_arm,
                task,
                payloads[task["slug"]],
                arm,
                repo_dirs[task["slug"]],
                args.work_dir,
                shared_target,
                args.pt_bin,
                sop_text,
                args.api_url,
                api_key,
                args.model,
                args.max_turns,
                args.temperature,
                preindexed_dbs.get(task["slug"]),
                args.max_wall_secs,
            )
            for task, arm in jobs
        ]
        for fut in concurrent.futures.as_completed(futs):
            results.append(fut.result())

    results.sort(key=lambda r: (r["slug"], r["arm"]))
    res_path = args.work_dir / "results.json"
    res_path.write_text(json.dumps(results, indent=2), encoding="utf-8")
    print(f"Benchmark complete ({len(results)} runs). Results: {res_path}", flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())

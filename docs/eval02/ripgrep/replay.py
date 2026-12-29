# /// script
# requires-python = ">=3.10"
# dependencies = ["duckdb==2.0.1"]
# ///
"""Replay the saved eval02 patches against the pinned ripgrep regression on this host."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import subprocess
import tempfile

import duckdb

INSTANCE = "burntsushi__ripgrep-2209"
BASE = "4dc6c73c5a9203c5a8a89ce2161feca542329812"
DATA_SHA256 = "92abca7cb527b41a9f66d03a26ce441ff7319e3a49f985998fd56be4bb9b08b2"
TEST = "regression::r2208"
HERE = Path(__file__).resolve().parent


def git(repo, *args, data=None):
    return subprocess.run(
        ["git", "-C", str(repo), *args], input=data, stdout=subprocess.PIPE, check=True
    ).stdout


def grade(mirror, name, candidate, test_patch):
    with tempfile.TemporaryDirectory(prefix="eval02-grade-") as temp:
        repo = Path(temp) / "source"
        repo.mkdir()
        git(repo, "init", "-q")
        git(repo, "fetch", "-q", "--depth=1", str(mirror), BASE)
        git(repo, "checkout", "-q", "--detach", BASE)
        if candidate:
            git(repo, "apply", "--whitespace=nowarn", "-", data=candidate)
        # Restore the benchmark's test file before applying its grader-side changes.
        git(repo, "checkout", BASE, "--", "tests/regression.rs")
        git(repo, "apply", "--whitespace=nowarn", "-", data=test_patch)
        run = subprocess.run(
            ["cargo", "test", "--locked", "--offline", "-p", "ripgrep", "--test",
             "integration", "--", TEST, "--exact"],
            cwd=repo, env=dict(os.environ, CARGO_TARGET_DIR=str(repo / "target"),
                               CARGO_NET_OFFLINE="true", CARGO_TERM_COLOR="never",
                               RUSTFLAGS="-Awarnings"),
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=900,
        )
        outcomes = re.findall(r"^test " + re.escape(TEST) + r" \.\.\. (ok|FAILED)$",
                              run.stdout, flags=re.MULTILINE)
        if len(outcomes) != 1 or (outcomes[0] == "ok") != (run.returncode == 0):
            raise RuntimeError(f"{name}: invalid grade (exit {run.returncode})\n{run.stdout[-2000:]}")
        return {"submission": name, "result": outcomes[0], "cargo_exit": run.returncode,
                "patch_sha256": hashlib.sha256(candidate).hexdigest()}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dataset", type=Path, required=True, help="Pinned Multilingual parquet")
    parser.add_argument("--base-repo", type=Path, required=True, help="Local ripgrep Git repository containing BASE")
    parser.add_argument("--controls-only", action="store_true")
    args = parser.parse_args()
    if hashlib.sha256(args.dataset.read_bytes()).hexdigest() != DATA_SHA256:
        raise ValueError("Dataset checksum mismatch")
    with duckdb.connect() as db:
        rows = db.execute(
            "SELECT base_commit, patch, test_patch, FAIL_TO_PASS, PASS_TO_PASS "
            "FROM read_parquet(?) WHERE instance_id = ?", [str(args.dataset), INSTANCE],
        ).fetchall()
    (base, reference, tests, fail_to_pass, pass_to_pass), = rows
    if (base, fail_to_pass, pass_to_pass) != (BASE, [TEST], []):
        raise ValueError("Unexpected task or test selection")
    mirror = args.base_repo.resolve()
    first_line = git(mirror, "show", BASE + ":README.md").splitlines(keepends=True)[0]
    wrong = (b"--- a/README.md\n+++ b/README.md\n@@ -1 +1,2 @@\n"
             b"+Documentation control.\n " + first_line)
    results = [grade(mirror, name, patch, tests.encode()) for name, patch in
               [("unchanged", b""), ("readme-only", wrong), ("reference", reference.encode())]]
    if [r["result"] for r in results] != ["FAILED", "FAILED", "ok"]:
        raise RuntimeError(f"Invalid controls: {results}")
    if not args.controls_only:
        for arm in ("A", "B", "C"):
            results.append(grade(mirror, arm, (HERE / f"{arm}.patch").read_bytes(), tests.encode()))
    print(json.dumps({
        "instance": INSTANCE, "base_commit": BASE, "dataset_sha256": DATA_SHA256,
        "grading": "native Cargo, SWE-bench task test patch", "os": platform.system(),
        "architecture": platform.machine(), "rustc": subprocess.check_output(["rustc","-V"], text=True).strip(),
        "cargo": subprocess.check_output(["cargo","-V"], text=True).strip(),
        "fail_to_pass": fail_to_pass, "pass_to_pass": pass_to_pass, "results": results,
    }, indent=2))


if __name__ == "__main__":
    main()

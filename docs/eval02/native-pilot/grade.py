"""Replay a local grade against a pinned source checkout, test diff and Cargo.lock.

Usage: python3 grade.py {bytes,chrono,clap} BASE HIDDEN_TEST_PATCH PATCH|base|docs NEW_DIR
Reference and candidate patches use exactly the same entry point.
"""

import hashlib
import json
import re
import shutil
import subprocess
import sys
from collections import Counter
from pathlib import Path

from native import CHAIN, TESTS, run_box


def run(name, base, tests, patch, work):
    work.mkdir(parents=True)
    src = work / "source"
    subprocess.run(
        ["git", "clone", "-q", "--no-checkout", "--local", base, src],
        check=True,
        stderr=subprocess.PIPE,
    )
    subprocess.run(["git", "checkout", "-q", "--detach", "HEAD"], cwd=src, check=True)
    shutil.copyfile(base / "Cargo.lock", src / "Cargo.lock")

    def apply_patch(path):
        return (
            subprocess.run(
                ["git", "apply", "--whitespace=nowarn", path.resolve()],
                cwd=src,
                capture_output=True,
                check=False,
            ).returncode
            == 0
        )

    if patch == "docs":
        with (src / "README.md").open("a") as f:
            f.write("\nNative pilot documentation control.\n")
    elif (
        patch != "base" and Path(patch).stat().st_size and not apply_patch(Path(patch))
    ):
        raise ValueError("candidate does not apply to its own base")

    def cargo(label, args):
        rc, out, err, elapsed = run_box(
            [
                CHAIN / "bin/cargo",
                "test",
                "--offline",
                "--locked",
                "--no-fail-fast",
                *args,
            ],
            src,
            work / "state",
            seconds=420,
        )
        (work / (label + ".log")).write_text(out + "\n" + err)
        passes = Counter(re.findall(r"^test (.*?) \.\.\. ok\s*$", out, re.MULTILINE))
        return {
            "exit": rc,
            "seconds": round(elapsed, 2),
            "passed": dict(sorted(passes.items())),
            "failed": re.findall(r"^test (.*?) \.\.\. FAILED$", out, re.MULTILINE),
            "errors": re.findall(r"^error(?:\[[\w]+\])?: [^\n]+", err, re.MULTILINE)[
                :6
            ],
        }

    result = {
        "issue": name,
        "base": subprocess.check_output(
            ["git", "rev-parse", "HEAD"], cwd=src, text=True
        ).strip(),
        "test_patch_sha256": hashlib.sha256(tests.read_bytes()).hexdigest(),
    }
    if name == "bytes":
        probe = src / "tests/eval02_public_object.rs"
        if probe.exists():
            raise ValueError("held-out probe path collision")
        shutil.copyfile(Path(__file__).with_name("bytes_object.rs"), probe)
        result["public_probe"] = cargo(
            "public-object", ["-p", "bytes", "--test", "eval02_public_object"]
        )
        probe.unlink()
    if name == "clap":
        # The held-out suite and several solvers append tests at the same anchor.
        # Grade all peers against the identical two integration-test files.
        subprocess.run(
            [
                "git",
                "restore",
                "--source=HEAD",
                "--",
                "tests/help.rs",
                "tests/possible_values.rs",
            ],
            cwd=src,
            check=True,
        )
    # Score the same held-out integration files even if a solver added its own test.
    if name in ("async", "bincode", "tracing"):
        tracked_tests = (
            "tracing-subscriber/tests/layer_filters/main.rs"
            if name == "tracing"
            else "tests/test.rs"
        )
        subprocess.run(
            ["git", "restore", "--source=HEAD", "--", tracked_tests],
            cwd=src,
            check=True,
        )
        if name == "tracing":
            (src / "tracing-subscriber/tests/layer_filters/downcast_raw.rs").unlink(
                missing_ok=True
            )
    if apply_patch(tests):
        result["suite"] = cargo("suite", TESTS[name])
    else:
        result["suite"] = {"apply_conflict": True}
    (work / "grade.json").write_text(json.dumps(result, indent=2) + "\n")
    return result


if __name__ == "__main__":
    name, base, tests, patch, work = sys.argv[1:]
    run(name, Path(base).resolve(), Path(tests), patch, Path(work).resolve())

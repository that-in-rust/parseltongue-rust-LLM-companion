"""Replay one saved repair on Apple Silicon using the local pilot's grader.

uv run --with duckdb replay.py chrono A
"""

import argparse
import hashlib
import shutil
import subprocess
import tempfile
import urllib.request
from collections import Counter
from pathlib import Path

from grade import run

HERE = Path(__file__).resolve().parent
REVISION = "25020a91c4bba218e4a143ff315d93beb328c78b"
PARQUET_SHA = "70dbae3490ee1ec9876359bd5b0e437a6e15aaa7342d4851d50f32e1746426c3"
TASKS = {
    "async": (
        "dtolnay/async-trait",
        "dtolnay__async-trait-227",
        "6050c94ca7be287be1657fcefd299165e39c7ef2",
    ),
    "bincode": (
        "bincode-org/bincode",
        "bincode-org__bincode-217",
        "882224363716621d4c9bbbbcc4bde8b4f7e1ba68",
    ),
    "tracing": (
        "tokio-rs/tracing",
        "tokio-rs__tracing-1619",
        "7dda7f5e90a649aee36eaa51c11b59f62470d456",
    ),
    "bytes": (
        "tokio-rs/bytes",
        "tokio-rs__bytes-186",
        "86c83959dc0f72c94bcb2b6aa57efc178f6a7fa2",
    ),
    "chrono": (
        "chronotope/chrono",
        "chronotope__chrono-711",
        "13e1d483657a2e4d0f06a8692432cb90c4e98e9a",
    ),
    "clap": (
        "clap-rs/clap",
        "clap-rs__clap-2135",
        "49f857166fe7b2d8abf9ccf8d4d89be072fce550",
    ),
}


def resolved(suite, reference):
    return (
        reference.get("exit") == 0
        and bool(reference["passed"])
        and suite.get("exit") == 0
        and not (Counter(reference["passed"]) - Counter(suite["passed"]))
    )


def main():
    import duckdb

    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("name", choices=TASKS)
    ap.add_argument("arm", choices=list("ABC"))
    ap.add_argument(
        "--mode",
        choices=["inventory", "assigned", "traced"],
        help="Select the original or directed repair patches",
    )
    ap.add_argument(
        "--parquet", type=Path, help="Use an existing copy of the pinned dataset"
    )
    a = ap.parse_args()
    traced_task = a.name in ("async", "bincode", "tracing")
    if a.mode is None:
        a.mode = "traced" if traced_task else "inventory"
    if (a.mode == "traced") != traced_task:
        ap.error(
            "traced applies to async, bincode and tracing; the other tasks use inventory or assigned"
        )
    repo, issue, base = TASKS[a.name]
    with tempfile.TemporaryDirectory(prefix="eval02-replay-") as temp:
        root = Path(temp)
        src = root / "base"
        data = a.parquet or root / "data.parquet"
        if a.parquet is None:
            url = f"https://huggingface.co/datasets/user2f86/rustbench/resolve/{REVISION}/data/train-00000-of-00001.parquet"
            urllib.request.urlretrieve(url, data)
        if hashlib.sha256(data.read_bytes()).hexdigest() != PARQUET_SHA:
            raise ValueError("dataset digest mismatch")
        gold, tests = (
            duckdb.connect()
            .execute(
                "SELECT patch,test_patch FROM read_parquet(?) WHERE instance_id=?",
                [str(data), issue],
            )
            .fetchone()
        )
        reference = root / "reference.patch"
        test_patch = root / "tests.patch"
        reference.write_bytes(gold.encode())
        test_patch.write_bytes(tests.encode())
        subprocess.run(["git", "init", "-q", src], check=True)
        subprocess.run(
            ["git", "fetch", "-q", "--depth=1", f"https://github.com/{repo}.git", base],
            cwd=src,
            check=True,
        )
        subprocess.run(["git", "checkout", "-q", "--detach", base], cwd=src, check=True)
        shutil.copyfile(HERE / "locks" / f"{a.name}.lock", src / "Cargo.lock")
        subprocess.run(["cargo", "fetch", "--locked", "-q"], cwd=src, check=True)
        expected = run(a.name, src, test_patch, str(reference), root / "expected")
        if expected["suite"].get("exit") != 0:
            raise RuntimeError("reference did not pass on this host")
        patch_dir = (HERE if a.mode == "inventory" else HERE / a.mode) / "patches"
        result = run(
            a.name,
            src,
            test_patch,
            str(patch_dir / f"{a.name}-{a.arm}.patch"),
            root / "candidate",
        )
        passed = resolved(result["suite"], expected["suite"])
        print(f"{issue} {a.arm} native grade: {'passed' if passed else 'failed'}")
        print(
            "Cargo exit:",
            result["suite"].get("exit"),
            "failed tests:",
            result["suite"].get("failed", []),
            "diagnostics:",
            result["suite"].get("errors", []),
        )
        if a.name == "bytes":
            print("Public Box<dyn Buf> check:", result["public_probe"]["exit"])
        if result["suite"].get("apply_conflict"):
            raise RuntimeError(
                "candidate and benchmark tests overlap; review the grading record"
            )


if __name__ == "__main__":
    main()

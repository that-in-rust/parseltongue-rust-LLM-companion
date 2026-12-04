"""Reproduce the pinned itoa typed-call inventory and check eight Fixture 1 sites."""

import argparse
from collections import Counter
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys


HERE = Path(__file__).resolve().parent
FIRST = HERE.parent / "fixture-1"
SOURCE = FIRST / "itoa"
PIN = HERE.parents[1] / "docs/phase-20261111/phase-one-benchmark-pin.json"
RUSTC_COMMIT = "0ef1bc386059596dada8fb65b50425aab2ea637a"
TARGET = "x86_64-unknown-linux-gnu"
COMMAND = [
    "rustc", "--edition=2021", "--crate-type=lib", "--crate-name=itoa",
    f"--target={TARGET}", "-Zunpretty=thir-flat", "src/lib.rs",
]

# This diagnostic format is private to the pinned compiler. Fail closed on drift.
EVENT = re.compile(
    r"^DefId\(\d+:\d+ ~ ([^\n]+)\):$|"
    r"^        Expr \{\n            kind: Call \{(.*?)^        \},$",
    re.MULTILINE | re.DOTALL,
)
CALLEE = re.compile(r"^\n                ty: FnDef\(\n                    DefId\(\d+:\d+ ~ ([^\n]+)\),")
SPAN = re.compile(r"^            span: (.+):(\d+):(\d+): (\d+):(\d+) \(#(\d+)\),$", re.MULTILINE)


def byte_offset(lines, line, column):
    """rustc locations use 1-based lines and character columns. Graph offsets are bytes."""
    index = int(line) - 1
    prefix = lines[index][:int(column) - 1]
    return sum(len(text.encode()) for text in lines[:index]) + len(prefix.encode())


def collect_compiler_evidence():
    version = subprocess.check_output(["rustc", "-vV"], text=True).splitlines()
    if f"commit-hash: {RUSTC_COMMIT}" not in version:
        raise ValueError(f"Fixture 2 requires rustc 1.100.0 at {RUSTC_COMMIT}")
    pin = json.loads(PIN.read_text())
    source_lines = {}
    digests = {}
    for record in pin["benchmark_source_inventory_records"]:
        path = record["path"]
        data = (SOURCE / path).read_bytes()
        digests[path] = hashlib.sha256(data).hexdigest()
        if digests[path] != record["sha256"]:
            raise ValueError(f"Source digest changed for {path}")
        source_lines[path] = data.decode().splitlines(keepends=True)

    raw = subprocess.check_output(COMMAND, cwd=SOURCE, text=True,
                                  env={**os.environ, "RUSTC_BOOTSTRAP": "1"})
    calls = []
    owner = None
    for event in EVENT.finditer(raw):
        if event[1] is not None:
            owner = event[1]
            continue
        expr = event[2]
        callee = CALLEE.match(expr)
        span = SPAN.search(expr)
        hir = re.search(r"^                from_hir_call: (true|false),$", expr, re.MULTILINE)
        if not (owner and callee and span and hir):
            raise ValueError(f"Unsupported THIR call under {owner}: {expr[:160]}")
        file, line, col, end_line, end_col, context = span.groups()
        row = dict(owner=owner, callee=callee[1], syntax_context=int(context),
                   from_hir_call=hir[1] == "true",
                   line_columns=list(map(int, (line, col, end_line, end_col))))
        if file in source_lines:
            lines = source_lines[file]
            row.update(file=file, byte_range=[byte_offset(lines, line, col),
                                              byte_offset(lines, end_line, end_col)])
        elif "/library/core/src/" in file:
            row["file"] = "library/core/src/" + file.split("/library/core/src/", 1)[1]
        else:
            raise ValueError(f"Unclassified source path {file}")
        calls.append(row)
    if len(calls) != raw.count("kind: Call {") or not calls:
        raise ValueError("THIR call count differs from extracted rows")
    header = dict(compiler=version, source_commit=pin["benchmark_source_commit_hash"],
                  source_sha256=digests, command=COMMAND, enabled_features=[],
                  RUSTC_BOOTSTRAP="1", calls=len(calls))
    return header, calls


# Reviewed translations between the two naming systems for four Buffer methods.
# Generation above consumes neither these aliases nor any expected-graph row.
OWNERS = {
    "itoa[4ac2]::{impl#0}::default": "<Buffer as Default>::default",
    "itoa[4ac2]::{impl#2}::clone": "<Buffer as Clone>::clone",
    "itoa[4ac2]::{impl#3}::new": "Buffer::new",
    "itoa[4ac2]::{impl#3}::format": "Buffer::format",
}
TARGETS = {
    "itoa[4ac2]::{impl#3}::new": "Buffer::new",
    "core[62e9]::mem::maybe_uninit::{impl#3}::uninit": "core::mem::MaybeUninit::uninit",
    "core[62e9]::slice::{impl#0}::as_mut_ptr": "[T]::as_mut_ptr",
    "core[62e9]::ptr::mut_ptr::{impl#0}::cast": "*mut T::cast",
    "itoa[4ac2]::private::Sealed::write": "private::Sealed::write",
    "core[62e9]::str::{impl#0}::len": "str::len",
    "core[62e9]::hint::unreachable_unchecked": "core::hint::unreachable_unchecked",
}


def check_buffer_calls(calls, frozen_rows):
    observed = Counter(
        (OWNERS[r["owner"]], r["file"], *r["byte_range"], TARGETS[r["callee"]])
        for r in calls if r["owner"] in OWNERS
    )
    expected = Counter()
    for row in frozen_rows:
        if row["relation"] == "calls" and row["source"] in OWNERS.values():
            for site, span in zip(row["sites"], row["site_exact_ranges"], strict=True):
                expected[(row["source"], site["file"], span["first_token_start"],
                          span["last_token_end"], row["target"])] += 1
    if expected != observed or observed.total() != 8:
        raise ValueError(f"Only in Fixture 1: {expected - observed}; only in rustc: {observed - expected}")
    return observed.total()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--emit", action="store_true", help="write generated JSONL to stdout")
    args = parser.parse_args()
    header, calls = collect_compiler_evidence()
    snapshot = "".join(json.dumps(row, sort_keys=True) + "\n" for row in [header, *calls])
    if args.emit:
        sys.stdout.write(snapshot)
        return
    if snapshot != (HERE / "compiler-calls.jsonl").read_text():
        raise ValueError("Compiler evidence differs from the saved Fixture 2")
    frozen = FIRST / "expected-graph/itoa-expected-declarations-graph-edges.json"
    checked = check_buffer_calls(calls, json.loads(frozen.read_text())["rows"])
    print(f"{len(calls)} compiler call expressions reproduced; {checked} Buffer sites match Fixture 1.")


if __name__ == "__main__":
    main()

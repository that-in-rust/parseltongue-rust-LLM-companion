# /// script
# requires-python = ">=3.10"
# dependencies = ["duckdb==2.0.1"]
# ///
"""Regrade saved patches on one SWE-bench Rust regression, natively (not Docker)."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import urllib.request

import duckdb

ID = "burntsushi__ripgrep-2209"
BASE = "4dc6c73c5a9203c5a8a89ce2161feca542329812"
DATA = "https://huggingface.co/datasets/SWE-bench/SWE-bench_Multilingual/resolve/846e647b9f33c0b51b739d005d13d85493c9af09/data/test-00000-of-00001.parquet"
DATA_SHA = "92abca7cb527b41a9f66d03a26ce441ff7319e3a49f985998fd56be4bb9b08b2"
TEST = "regression::r2208"
TESTFILE = "tests/regression.rs"
HERE = Path(__file__).resolve().parent


def git(repo, *args, stdin=None):
    return subprocess.run(["git", "-C", str(repo), *args], input=stdin, capture_output=True, check=True).stdout


def grade(root, mirror, name, patch, test_patch):
    repo = root / name
    git(root, "clone", "-q", "--local", str(mirror), str(repo))
    git(repo, "checkout", "--detach", "-q", BASE)
    if patch:
        git(repo, "apply", "--whitespace=nowarn", "-", stdin=patch)
    # Match the dataset's grader: restore the file under test before adding the benchmark tests.
    git(repo, "checkout", BASE, "--", TESTFILE)
    git(repo, "apply", "--whitespace=nowarn", "-", stdin=test_patch)
    env = dict(os.environ, CARGO_TARGET_DIR=str(repo / 'target'), CARGO_NET_OFFLINE="true", RUSTFLAGS="-Awarnings", CARGO_TERM_COLOR="never")
    cmd = ["cargo", "test", "--locked", "--offline", "--package", "ripgrep", "--test", "integration", "--", TEST, "--exact"]
    run = subprocess.run(cmd, cwd=repo, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=900)
    text = run.stdout.decode(errors="replace")
    (root / (name + '.log')).write_text(text)
    statuses = re.findall(r'^test ' + re.escape(TEST) + r' \.\.\. (ok|FAILED)$', text, flags=re.M)
    if len(statuses) != 1 or ((statuses[0] == 'ok') != (run.returncode == 0)):
        raise RuntimeError(f"{name}: invalid grading; test did not return the expected single result:\n{text[-1800:]}")
    # A readable example alongside (not in place of) the dataset's regression test.
    example = subprocess.run([repo / 'target/debug/rg', '--no-config', '--color', 'never', '-NU', '-r', '$1', '^foo (.+)'],
                             input=b'foo apple\nbanana\n', capture_output=True, timeout=10, check=True)
    out = dict(arm=name, test=TEST, result=statuses[0], example_stdout=example.stdout.decode(),
               patch_sha256=hashlib.sha256(patch).hexdigest(), cargo_exit=run.returncode)
    print(json.dumps(out), flush=True)
    return out


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--dataset', type=Path, help='reuse the hash-checked benchmark Parquet')
    parser.add_argument('--base-repo', type=Path, help='reuse a Git clone containing the pinned commit')
    parser.add_argument('--controls-only', action='store_true')
    parser.add_argument('--output', type=Path, help='new directory to retain logs, worktrees and receipt')
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix='rg-replay-') as temp:
        root = args.output.resolve() if args.output else Path(temp)
        if args.output:
            root.mkdir(exist_ok=False, parents=True)
        data = args.dataset or root / 'data.parquet'
        if not args.dataset:
            urllib.request.urlretrieve(DATA, data)
        if hashlib.sha256(data.read_bytes()).hexdigest() != DATA_SHA:
            raise ValueError('wrong dataset hash')
        (base, gold, tests, f2p, p2p), = duckdb.connect().execute('select base_commit, patch, test_patch, FAIL_TO_PASS, PASS_TO_PASS from read_parquet(?) where instance_id=?', [str(data), ID]).fetchall()
        if (base, f2p, p2p) != (BASE, [TEST], []):
            raise ValueError('unexpected task definition')
        mirror = args.base_repo.resolve() if args.base_repo else root / 'base'
        if not args.base_repo:
            mirror.mkdir(); git(mirror, 'init', '-q'); git(mirror, 'fetch', '--depth', '1', 'https://github.com/BurntSushi/ripgrep.git', BASE); git(mirror, 'checkout', '-q', '--detach', BASE)
        subprocess.run(['cargo', 'fetch', '--locked', '--manifest-path', str(mirror / 'Cargo.toml')], check=True)
        wrong = b'diff --git a/README.md b/README.md\n--- a/README.md\n+++ b/README.md\n@@ -0,0 +1 @@\n+Native rehearsal: documentation only.\n'
        rows = []
        for name, patch in [('unchanged', b''), ('docs-only', wrong), ('reference', gold.encode())]:
            # Give the docs-only control normal unified-diff context at the pinned source.
            if name == 'docs-only':
                line = git(mirror, 'show', BASE + ':README.md').splitlines(keepends=True)[0]
                patch = patch.replace(b'@@ -0,0 +1 @@', b'@@ -1 +1,2 @@') + b' ' + line
            rows.append(grade(root, mirror, name, patch, tests.encode()))
        if [r['result'] for r in rows] != ['FAILED', 'FAILED', 'ok']:
            raise RuntimeError('grading controls failed; do not interpret candidate results')
        if not args.controls_only:
            for arm in ('B', 'C'):
                rows.append(grade(root, mirror, arm, (HERE / (arm + '.patch')).read_bytes(), tests.encode()))
        (root / 'receipt.json').write_text(json.dumps(dict(instance_id=ID, base=BASE, dataset_sha256=DATA_SHA, native=True, results=rows), indent=2) + '\n')


if __name__ == '__main__':
    main()

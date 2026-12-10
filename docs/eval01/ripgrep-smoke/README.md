# One private SWE-bench Rust repair rehearsal

**Result: tie.** On the ripgrep pilot issue, both submitted patches passed the benchmark regression when replayed locally. The session offered Parseltongue used neither graph. The run supports “this issue was repairable without compiler-graph queries,” not a claim of greater speed, better repairs or lack of value on other issues.

## Replay the patches, not the agents

From the Parseltongue repo root, run `uv run --script docs/eval01/ripgrep-smoke/replay.py`. Requires Git, Cargo, a working native Rust build toolchain and network on first run to fetch the pinned input and dependencies. No model, Parseltongue installation, Docker or API key is needed to grade the saved diffs. To keep the worktrees, test logs and JSON receipt, append `--output /path/to/a/new-directory`. For the controls alone use `--controls-only`.

| Source on the same pinned commit | `regression::r2208` | Output on the two-line example |
|---|---|---|
| Unchanged | FAILED | `apple`, then `banana` |
| README-only patch (applies, does not fix code) | FAILED | `apple`, then `banana` |
| Dataset reference patch | ok | `apple` |
| [B: agent offered CBM](B.patch) | ok | `apple` |
| [C: agent offered CBM + Parseltongue](C.patch) | ok | `apple` |

The two-line check feeds `printf 'foo apple\nbanana\n'` to the **just-built** `rg --no-config --color never -NU -r '$1' '^foo (.+)'`, not the system ripgrep. The named test is separate: it uses the dataset's original longer reproducer. [Recorded native grades and patch hashes](receipt.json).

## What was compared

- One issue (`burntsushi__ripgrep-2209`) from the preselected pilot in the [task manifest](../rust-instances.csv), not the holdout. Both fresh code trees matched Git tree `971467dc62dfc2357560f3f9431e34401a32514d` from ripgrep commit `4dc6c73c5a9203c5a8a89ce2161feca542329812`. Both agents got identical public issue text (SHA-256 `157d4832e3c01a514183fc7fa1e75cc34db749d3075005ce5587b598b8705617`), normal source/edit/test access and optional graph commands. No answer or benchmark test was supplied to either solver.
- Two parallel fresh `gpt-6.2-astra` sessions, one attempt each, instructed to finish within 12 minutes and work offline. B used CBM 0.12.1. C had that same CBM and a native Parseltongue 2.0.1 build from `8419edc9db8617b2460e896899f139b436265115` but used ordinary source search and tests instead. Non-use remains in the result. These were instruction-scoped sessions on a shared host, not audited isolation; no controlled time, token or dollar comparison is claimed.
- Both agents independently changed `crates/printer/src/util.rs` and added tests in `crates/printer/src/standard.rs`. The matcher can examine following lines, but replacement output must not print those lines. The saved diffs are distinct. Both solvers reported a failure in the separate `f1414_no_require_git` integration test during their broader checks; it passed in a separate baseline rerun. The full suite is **not** claimed green.
- Grading was on macOS arm64 with rustc/Cargo 1.90.0, outside the solver checkouts. Each of five clean worktrees gets its patch and the benchmark's own test patch. The script checks the pinned Parquet digest and the task's fail-to-pass list (one test) and pass-to-pass list (empty), and demands the named Cargo test actually ran. It uses the native toolchain rather than the official Linux Docker image. The two agents are not rerun by the replay; their saved submissions are.
- No holdout was run, and this is not an official SWE-bench score. The [planned controlled study](../README.md) has stricter requirements.

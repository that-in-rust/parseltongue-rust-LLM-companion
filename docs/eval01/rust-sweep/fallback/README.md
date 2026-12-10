# Optional native replay: missing Cargo Git dependencies

This is a private, second-pass Darwin grader for the existing `20261210-rust-01` sweep; it never updates the primary run or matrix. Its default is **controls only**, not a solver result or an official SWE-bench score. It is not a general-purpose online dependency installer.

## Run on the staged host

```sh
cd /Users/neetipatni/Documents/ChatGPT/parseltongue
F=docs/eval01/rust-sweep/fallback
PY="$HOME/.cache/uv/environments-v2/grade-0425dffd0be6b5b6/bin/python"
"$PY" -IB "$F/test_native_git.py" -v
"$PY" -IB "$F/native_git.py" --id astral-sh__ruff-15626
```

The interpreter above is the primary grader's existing environment (DuckDB 2.0.1); `-IB` isolates its Python imports and disables bytecode writes. No installs, model calls, downloads, Cargo fetches, or shell wrappers from the dataset. Substitute `nushell__nushell-12950` for the Reedline pilot. The adapter requires a recorded primary base-control failure whose stderr identifies an offline checkout from an approved URL. A missing or ineligible original result is a refusal, not a grade.

Each invocation prints a new `~/.hermes/cache/scratch/native-git-…` root, private to the controller. `grade/result.json` has the native classification, arm statuses and seed provenance; `grade/attempt-*/` holds raw evidence. A grading setup error returns nonzero; missing or partial receipts do not pass. Verify a successful controls-only root by reparsing its Cargo output, comparing the primary's inputs, exact named statuses and isolation logs, and hashing evidence:

```sh
"$PY" -IB "$F/verify_controls.py" "$HOME/.hermes/cache/scratch/native-git-rgot4rl7"
```

Only when a sealed B/C pair exists, `--paired` is an opt-in replay of the **same** exported bytes. Both per-arm solver receipts must have eligible status and both receipt digests must match each export. The private copy used for grading is made from the bytes that were hashed. The primary reruns base, docs-only wrong and reference controls cold **before** it can grade B/C; it fails closed on named-test, lock, compilation or isolation failures. This does not run a solver or change the original results.

## Verified replay

For `astral-sh__ruff-15626`, the original stopped before any tests at the offline Salsa checkout. In the second pass, base and docs-only wrong each failed precisely the two expected regressions and passed all 34 preservation tests (Cargo 101). The reference passed all 36 (Cargo 0). Every arm had the same tracked lock and a passing private-file/TCP canary. The negative-control snapshot output showed actual expected/observed differences before a read-only denial on writing `.snap.new`; the reference needed no snapshot writes. No B/C patch was graded. All three Reedline revisions passed dependency-seed integrity tests; no Nushell benchmark control is claimed.

`ruff-15626-controls.json` is the compact receipt (counts, pinned inputs, log and result digests; no private test payload). With the original scratch evidence present, the following must produce no diff:

```sh
"$PY" -IB "$F/verify_controls.py" "$HOME/.hermes/cache/scratch/native-git-rgot4rl7" | diff - "$F/ruff-15626-controls.json"
```

## Paired second pass for the full sweep

`"$PY" -IB "$F/paired_batch.py" --plan` lists eligible issues with two exported attempts and an original offline Git failure. Drop `--plan` to replay those exact patches. `--after-producers` waits for the active solver and control workers to release their locks before scanning; it does not start new repair attempts. `--id astral-sh__ruff-15626` selects just the Ruff pilot. The adapter rechecks eligibility, both patch hashes and all three controls before classifying a pair.

Outputs are archived outside the primary run under `~/Documents/ChatGPT/parseltongue-eval-runs/20261210-rust-01-git-replay/<instance_id>/`. `replay.json` binds the archived `grade/result.json` to the original patches. A missing receipt, a refusal or an interrupted directory is not a solver loss and is not silently replayed. Keep primary and second-pass results labelled; never count the same issue twice.

## Trust boundary

* The adapter pins the unmodified primary Python grader by SHA-256. The primary verifies the Rust manifest, Parquet, base and test script, and selects the tests. Toolchain, test flags, prebuild, timeout, memory/disk limits, fixture reset and named-test parser are unchanged.
* The controller reads the **base** `Cargo.lock`, not a submitted manifest, to select an exact allowlisted URL and commit. Ruff needs both Salsa and Astral's `lsp-types`; Nushell has three allowlisted Reedline pins. The public commit/root-tree pairs were independently read from GitHub's anonymous Git API when preparing the adapter. Replay is offline; a different Git source, submodule or unknown revision fails closed.
* Git runs from an empty, newly initialized bare DB, using the named host DB's `objects` directory only. A pack contains the single commit, its root tree, and recursively listed files/trees, not its parents or unrelated objects. A strict Git integrity check and exact object-ID set comparison run **without** the host object store. No host hooks, checkouts, worktrees, refs, remotes, credentials or Git/Cargo configuration are copied. The temporary alternate-object environment is restricted to the controller's read commands; there is no `alternates` file in the resulting DB.
* Each arm receives a plain file copy in its own previously empty Cargo home, never shared writable state or hardlinks. The staging DB remains outside all child grants; no path is added to the original sandbox policy. The only shared Cargo grants remain read-only public crates.io sparse index and archives. All untrusted builds and tests run under the primary `sandbox-exec` profile with network denied, source read-only, fresh target and a fresh synthetic HOME. The original private-file/TCP canary runs for every arm. The adapter tests also check that the staged DB and the real host's public Git `HEAD` cannot be read, the staged sentinel cannot be opened for writing, and the per-arm copy is readable.
* Keep raw scratch receipts private; this cache can be evicted. A controls-only receipt is never a B/C grade. Other missing dependencies, incompatible targets or base/test build failures are not bypassed.

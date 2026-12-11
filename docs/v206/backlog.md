# Parseltongue v2.0.6 Backlog

## Implemented in v2.0.6
- [x] **Persistent Seconds-Based Index Cooldown Config** (<ref_file file="/home/ubuntu/repos/parseltongue-rust-LLM-companion/docs/v206/a01-index-config-executable-specs.md"/>, commit `67ff01fc5`): `DEFAULT_INDEX_COOLDOWN_SECS = 300`, `parseltongue config [--cooldown-secs <SECS>] [DIR]`, `.parseltongue/config.json`, strict CLI > config > 300s precedence.

---

## Rubber-Duck Debugged Backlog (Product + Benchmark Fixes)

### 1. Product Fix (High Priority): Scope `parseltongue inspect` Payload to Matched Files (~65% Bloat Reduction)
- **Root cause found via rubber-duck debugging:** On `tracing-1045`, `parseltongue inspect set_global_default` emitted **15,504 bytes**, which exceeded the runner's 12,000-char tool limit and got **truncated mid-JSON** (dropping `trait_impls` and `example_queries`).
- **Breakdown of the 15,504 bytes:**
  - `cfg_status`: **5,591 B** (36% — dumps the entire workspace's `inactive_code_files` list on every symbol lookup)
  - `diagnostics`: **3,643 B** (24% — dumps unrelated workspace diagnostics)
  - `available_features`: **809 B** (54 workspace features repeated on every `inspect`)
  - Actual symbol facts (`definitions` + `calls` + `trait_impls` + `mir_hazards`): **4,207 B** (27%)
  - `example_queries` + `sop_reminder`: **1,611 B** (10%)
- **Why capping in `run_bench.py` was the wrong fix:** Truncating CLI output in the harness masks a real product flaw and corrupts JSON for every coding agent.
- **Concrete fix in `parseltongue`:**
  1. Filter `inspect`'s `cfg_status.inactive_code_files` and `diagnostics` to the **matched symbol's file(s)** only, and expose workspace-wide totals as compact integer counts (`workspace_inactive_file_count`, `workspace_diagnostic_count`).
  2. Omit the full `available_features` list from `inspect` (already returned once by `index`/`reindex`), keeping only `features_indexed`.
  3. Add optional `--limit <N>` (default e.g. 25 callers/callees) so hot symbols never blow out agent context, while keeping `sop_reminder` + 5–6 `example_queries` intact.

### 2. Benchmark Grader Fix: Reset Exact `test_patch` Paths Before `git apply`
- **Root cause:** `benchmarks/swe-bench-rust/run_bench.py` runs `git apply test_patch` directly over the agent's working tree. On `tracing-1045`, all 3 arms legitimately updated `tracing-core/tests/dispatch.rs` and `tracing-core/tests/global_dispatch.rs`, causing `git apply` to fail with a patch conflict before `cargo test` even ran.
- **Rubber-duck refinement:** Parse the exact `diff --git a/<path>` headers from `payload["test_patch"]` and `git checkout HEAD -- <exact_paths>` only (never a blanket `tests/*` reset).

### 3. Benchmark Pacing Fix: Adequate Turn/Wall Caps + Fair Edit-Early Prompting (All 3 Arms)
- **Root cause:** `--max-turns 15 --max-wall-secs 180` aborted 8/11 runs mid-exploration with `0 B` patches.
- **Rubber-duck refinement:** Raising caps alone is insufficient — `tokio-6345` Arm B burned all 15 turns in only `69.6s` with `0 B` edited because it kept grepping.
- **Concrete fix:**
  1. Set `--max-turns 25 --max-wall-secs 420` and run a **3-task slice first** (`tracing-1045`, `tracing-1017`, `clap-3455`) to keep total wall time ~15–20 min without starving individual runs.
  2. Add a uniform pacing instruction across **all 3 arms** (e.g., begin editing once target files are identified and run `cargo test` before finishing) so neither grep nor Parseltongue loops forever reading files.

### 4. Benchmark Task Hygiene: No Prompt Leakage on Underspecified API Tasks
- **Rubber-duck catch:** Do **not** inject method signatures from `test_patch` into `tokio-6345` or `tracing-1252` prompts — that leaks ground truth and invalidates SWE-bench comparability.
- **Concrete fix:**
  1. Verify `run_bench.py` is not truncating `problem_statement` or omitting `hints_text` unintentionally.
  2. Separate clearly specified tasks (`tracing-1045`, `tracing-1017`, `clap-3455`) from ambiguous-API tasks (`tokio-6345`, `tracing-1252`) in reporting rather than altering issue prompts.

# Parseltongue SWE-bench Evaluation Best Practices

Distilled from `eval01`, `eval02` (`gpt-6.2-astra`), and our `v2.0.2` 9-run `glm-4.7` benchmark + turn-by-turn `trace.jsonl` audits. Follow this checklist whenever running the 4 compiler-only `v2.0.3` tests so results are reproducible, uncontaminated, and diagnostic.

---

## 1. Reproducibility & Isolation (Before Any Model Runs)

1. **Pin dataset & verify SHA-256:** Always record the exact `user2f86/rustbench` git revision and parquet SHA-256 in the run journal before starting.
2. **Isolate every attempt in a fresh workdir:** Never reuse a checkout across arms or retries. Clone at `base_commit`, drop any later git history, and copy in a pinned `Cargo.lock` (pre-fetched once with `cargo fetch --locked`).
3. **Grade strictly offline with native Cargo:** Run `cargo test --offline --locked` on the exact target from the held-out `test_patch`. For Rust, native Linux grading with pinned `Cargo.lock` + isolated temp workdirs is deterministic and dramatically faster than Docker.
4. **Reset overlapping test paths before applying `test_patch`:** Before grading a candidate patch, `git checkout -- <test_patch_files>` so an agent cannot accidentally or intentionally weaken a held-out test file.
5. **Run all 3 mandatory grader controls FIRST:**
   - Unchanged base + `test_patch` → **must FAIL**
   - Docs-only edit + `test_patch` → **must FAIL**
   - Gold `reference.patch` + `test_patch` → **must PASS**
   Never spend model calls on a task whose controls are not 3/3 green.

---

## 2. Harness Pitfalls We Hit & Fixed (Do Not Re-Introduce)

Every one of these caused silent or misleading failures in earlier runs — check all 5 before launching a batch:

| Pitfall Observed | Symptom | Required Fix |
|---|---|---|
| **`HOME` override broke `rustup`** | `cargo` / `rustc` failed to find toolchain inside isolated temp `HOME` | Explicitly preserve `RUSTUP_HOME` and `CARGO_HOME` in subprocess `env`. |
| **Hardcoded CBM project name (`"pilot"`)** | CBM queries returned empty results on fresh repos | Capture the exact project identifier returned by `index_repository` and pass it dynamically to every subsequent CBM call. |
| **Nested tool-call envelopes** | Lower/mid-tier models (e.g. `glm-4.7`) sometimes emit `{"tool":{"tool":...}}` | Unwrap nested `tool` objects cleanly in the harness dispatcher and log raw + parsed calls. |
| **Unrelated post-fix test loops** | In `tracing-C` (T06–T20), the agent solved the bug at Turn 5, then ran broad `cargo test --lib` without feature flags and burned 15 turns chasing unrelated failures | Document feature flags and targeted `cargo test -p <crate> --test <name>` guidance clearly in the SOP and system prompt equally across all arms. |
| **Disk exhaustion from Rust `target/` dirs** | Multiple workdirs + DuckDB snapshots quickly consume 40–60 GiB | Clean old `/tmp/*` build caches before starting (verify `> 50 GiB` free) and share a read-only `CARGO_HOME` registry cache across arms while keeping `CARGO_TARGET_DIR` isolated per attempt. |

---

## 3. Fairness, Provenance & Deep-Work Rules

1. **Do NOT cripple the SOP for token efficiency:** Token efficiency is explicitly **not** a constraint for deep engineering work (`docs/v203/backlog.md`). Give Arm C the full deep 5-table `docs/parseltongue-sop/SOP.md` so it knows how to query `v2_edges`, `v2_ra_symbols`, `v2_ra_references`, `v2_build_coverage`, and `v2_index_metadata`.
2. **Equal model, turn budget, and prompt discipline across A/B/C:** Never leak held-out test names, reference patch hints, or file line numbers into any arm. Keep edit/shell/test tools identical across arms — vary **only** the code-intelligence layer (A: GNU `grep`, B: CBM, C: CBM + Parseltongue).
3. **Verify index freshness & binary version at T0:** Log `parseltongue --version`, `rustc -V`, and `rust-analyzer --version` at the top of every run. Confirm `parseltongue index` finishes with `freshness: "current"` and non-zero `ra_symbols_indexed` / `ra_references_indexed` on clean targets.
4. **Never hide broken-code or partial provenance:** If an agent edits code and breaks compilation mid-run, `parseltongue sql` / `lookup` must surface `freshness: "stale"` and Level 2 `unavailable` honestly — treat any silent stale-as-current answer as a **P0 test failure**.

---

## 4. Per-Turn Observability & Tracking (`trace.jsonl`)

Never rely on pass/fail totals alone — pass/fail hides *why* an arm won or lost (e.g. `bincode-C` T04 asking `serde::Serializer` and getting `file_only`, or `tracing-C` solving on T05 and looping on T06–T20).

Log **one JSON object per turn** to `runs/<task>-<arm>/trace.jsonl` containing:
- `turn`, `wall_ms`, `prompt_tokens`, `completion_tokens`, `cumulative_tokens`
- `tool_name`, `tool_args`, `exit_code`, `stdout_head` (at least 1 KB)
- For Parseltongue calls specifically:
  - `pt_command` (`index` | `lookup` | `sql`)
  - `match_quality` (`exact_symbol_span` | `exact_symbol` | `file_only` | `not_found`)
  - `freshness` (`current` | `stale` | `unavailable`)
  - `ra_symbols_indexed`, `ra_references_indexed`, `semantic_hits_returned`

### Post-Run Failure Taxonomy (Classify Every Failed or Slow Arm)
After grading, inspect `trace.jsonl` and tag every non-pass or anomaly with exactly one root cause:
1. **`TOOL_CRASH`** — binary error, `targets_discovered: 0`, or unhandled target kind.
2. **`SEMANTIC_GAP`** — agent asked the right question, but the graph lacked the needed fact (e.g. `bincode-C` v2.0.2 missing `v2_ra_references`).
3. **`ADOPTION_SKIP`** — agent never queried the relevant table or ignored returned evidence.
4. **`TEST_LOOP`** — correct patch written early, turns burned on unrelated/wrong-feature tests.
5. **`EDIT_REGRESSION`** — agent found the right symbol(s) but introduced a syntax/type error while editing.

---

## 5. Closing the Loop (TDD Journal Discipline)

1. Save every benchmark run summary + trace-backed root causes in `docs/v203/journal/NNN-<slug>.md`.
2. Convert every `SEMANTIC_GAP` or `TOOL_CRASH` found in `trace.jsonl` into a numbered `docs/v203/backlog.md` item with an executable regression test **before** changing production code (STUB → RED → GREEN → REFACTOR).
3. Commit only the durable docs, journals, and tests to git — never commit `/tmp` run caches, raw `target/` builds, or large parquet files.

### Pitfall 6 — Stale `CARGO_TARGET_DIR` mtime cache across grading runs
- **Symptom:** An empty (`0B`) candidate patch falsely passes grading after the `reference` control passes.
- **Cause:** Sharing a single `CARGO_TARGET_DIR` across grading runs when `shutil.copytree` preserves original base-repo file mtimes causes Cargo to consider the `reference` control's compiled test binary still up to date.
- **Fix:** Always use a fresh, isolated `CARGO_TARGET_DIR` per grade invocation (inside the temporary grade workdir) and assert `patch_bytes > 0` for any passing candidate.

### Pitfall 7 — Reasoning-model `max_tokens` truncation misread as task completion
- **Symptom:** A run stops after 3–6 turns with `stop_reason = "completed"`, `patch_bytes = 0`, `content = ""`, and `tool_calls = []` right after reading a dense source file (observed across all 3 arms of `tokio-rs__bytes-361`).
- **Cause:** Reasoning models (`glm-4.7`, `glm-5.x`) consume `max_tokens` inside `reasoning_content`. With `max_tokens = 4096`, deep analysis hits `finish_reason = "length"` before emitting a tool call; a naive `if not tool_calls: break` loop mistakes truncation for normal completion.
- **Fix:** Set `max_tokens >= 16384`, log `finish_reason` in every `trace.jsonl` turn, and explicitly retry or flag `stop_reason = "output_truncated"` whenever `finish_reason == "length"` and `tool_calls` is empty.

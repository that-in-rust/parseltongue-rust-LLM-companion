# Deep Analysis — v2.0.3 SWE-Bench Postmortem, SOP Rethink & Graph Table Schema Critique

- **Date:** 2026-12-11
- **Scope:** Synthesis of the v2.0.3 release, 4-task compiler-only SWE-bench runs (100k + 300k deep-work), CBM internals audit, 3-LLM SOP review (`glm-5.4`, `glm-5.1`, `glm-4.7`), rubber-duck debugging of `bytes-361` and `bincode-475`, and a first-principles structural critique of our DuckDB graph tables.

---

## Part 1 — Executive Summary of What Happened (v2.0.3 Benchmark & Release)

1. **v2.0.3 Released Cleanly:** All local stale build caches (`19.2 GiB`) were cleared, workspace bumped to `2.0.3` (`54b44a4d8`), and GitHub Release `v2.0.3` shipped all 3 self-contained binaries (`parseltongue-macos-arm64`, `parseltongue-macos-x86_64`, `parseltongue-linux-x86_64`).
2. **12/12 Mandatory Grader Controls Passed** across 4 compiler-only `user2f86/rustbench` tasks:
   - `bincode-org__bincode-217` (trait-impl ownership, 33 tests)
   - `bincode-org__bincode-475` (`#[cfg(feature = "serde")]` / `alloc`, 4 tests)
   - `clap-rs__clap-2529` (`#[derive(ArgEnum)]` proc-macro, 12 tests)
   - `tokio-rs__bytes-361` (hidden `Drop` / vtable / `Vec` layout, 6 tests)
3. **Final Verified Scoreboard (`glm-4.7`, deep-work `300k` cap, isolated per-grade `CARGO_TARGET_DIR`):**

| Task | Arm A (GNU grep) | Arm B (CBM) | Arm C (CBM + Parseltongue v2.0.3) | Verdict |
|---|---|---|---|---|
| `bincode-217` | PASS (33/33, 109.5k, 86.4s) | PASS (33/33, 123.4k, 112.9s) | **PASS (33/33, 98.5k, 70.5s)** | **Arm C clear win** (`pt_impls` = 0.04s) |
| `clap-2529` | PASS (12/12, 182.6k, 95.1s) | PASS (12/12, 134.8k, 170.1s) | **PASS (12/12, 306.6k, 197.6s)** | Flipped from FAIL under 100k cap -> PASS under 300k |
| `bincode-475` | FAIL (0/4, 302.6k) | FAIL (0/4, 25.3k) | FAIL (0/4, 316.3k) | Default-feature blind spot + no edit horizon |
| `bytes-361` | FAIL (4/6, 0B) | FAIL (4/6, 0B) | FAIL (4/6, 0B) | Harness `max_tokens=4096` reasoning truncation |

---

## Part 2 — Root-Cause Autopsy (Rubber-Duck Findings)

### 1. Why `tokio-rs__bytes-361` Failed Across ALL 3 Arms (Harness Bug — Pitfall 7)
- All 3 arms (`A`, `B`, `C`) exited at Turns 3–6 with `last_text = ""`, `tool_calls = []`, and `patch_bytes = 0` immediately after reading `src/bytes.rs:740-960` (dense `unsafe` vtable code).
- **Cause:** Reasoning models (`glm-4.7`, `glm-5.x`) spend `max_tokens` inside `reasoning_content`. With `max_tokens = 4096`, deep analysis hit `finish_reason = "length"` before emitting a tool call, and `if not tool_calls: break` misclassified truncation as normal completion.
- **Fix:** Set `max_tokens >= 16384`, log `finish_reason` in `trace.jsonl`, and never treat `finish_reason == "length"` with empty `tool_calls` as `completed`.

### 2. Why `bincode-org__bincode-475` Failed on Arm C (Double Feature-Scope Blind Spot + No Edit Horizon)
- Arm C ran `pt_index({})` without `--features serde,alloc`. Both `src/features/serde/` and `src/features/impl_alloc.rs` (`Decode for String` / `Vec<u8>`) were absent from `v2_edges`.
- At **Turn 11**, the agent explicitly wrote: *"Now I understand the root cause. Let me verify by checking the error enum and how `String`/`Vec<u8>` decode."* — it had already found the exact bug in `de_owned.rs`, then burned **Turns 11–18** running SQL against the default-only shard until exhausting `300k` tokens before calling `edit_file`.

### 3. Why `clap-2529` Burned Turns Before Editing (CBM Behind-the-Scenes + Passive SOP)
- `codebase-memory-mcp 0.12.1` uses **flag syntax** (`--project`, `--pattern`, `--name-pattern`, `--function-name`, `--qualified-name`) and deprecates raw JSON. Because the old SOP omitted the exact CBM verb names and flags, the agent hallucinated `search_code --query`, `cli search_code`, and `search_pattern`, wasting 4 turns.
- Grader **Pitfall 6** was also caught and fixed: sharing `CARGO_TARGET_DIR` across grading runs let Cargo's mtime cache reuse the `reference` control's compiled test binary on `0B` patches.

### 4. Multi-LLM SOP Rethink (`glm-5.4`, `glm-5.1`, `glm-4.7`)
- All 3 reviewers converged on the same core insight: the old SOP was a **passive reference manual** with factual drift ("3 engines" -> 4 concurrent jobs; "1 store" -> 2 separate stores; "5 tables" -> 6 tables), not an **operating procedure**.
- `docs/parseltongue-sop/SOP.md` was rewritten (`a8f190418`) into an operating-procedure-first SOP: **§0 Architecture & Artifact Map** -> **§1 Mandatory P0–P4 Procedure & 5-Rung Escalation Ladder** -> **§2–§3 Complete CLI & Exact CBM Flag Reference** -> **§4–§7 All 6 DuckDB Tables, Cookbook, Failure Playbooks & Provenance Rules**.

---

## Part 3 — Structural Critique of Our Graph Tables (What Is Wrong Today?)

Auditing the actual `CREATE TABLE` DDL in `crates/parseltongue-v2-rustc-adapter/src/indexed_adjacency_store.rs` (lines 404–641) reveals **7 real architectural flaws** in how our graph tables are currently structured:

### Flaw 1 — Conditional Table Creation Breaks Queries on Clean/Empty Runs
- **Current DDL:** `v2_index_metadata`, `v2_ra_symbols`, `v2_ra_references`, and `v2_ra_diagnostics` are each wrapped in `if !self.<vec>.is_empty() { CREATE TABLE ... }`.
- **Failure mode:** On a clean crate with zero `rust-analyzer` diagnostics (or if RA timed out), `v2_ra_diagnostics` **does not exist at all**. Running any SOP SQL recipe (`SELECT * FROM v2_ra_diagnostics`) throws a DuckDB `Catalog Error: Table with name v2_ra_diagnostics does not exist` instead of returning 0 rows!
- **Fix:** **Create all tables unconditionally** on every snapshot save. Track whether each stage ran, succeeded, or timed out via explicit status columns in `v2_index_metadata` (`ra_lsif_status`, `ra_diagnostics_status`).

### Flaw 2 — No Shared Canonical Symbol Identity Across `rustc` (`v2_edges`) and `rust-analyzer` (`v2_ra_*`)
- **Current DDL:** `v2_edges.owner` / `target` store `rustc` DefPaths, while `v2_ra_symbols.symbol_id` stores LSIF monikers / synthetic resultSet IDs.
- **Failure mode:** You **cannot join `v2_edges` to `v2_ra_symbols` on an ID column**. Agents fall back to fuzzy `symbol_short = '...'` or `LIKE` joins that collide across same-named methods (`new`, `from_str`, `decode`, `drop`) and traits/structs (`Serializer`).
- **Fix:** Add a normalized `canonical_path` (crate-relative Rust path, e.g., `bincode::ser::Serializer`) and/or a `v2_symbols` anchor table keyed by `(file_path, line_start, symbol_short)` so `rustc` edges and `rust-analyzer` symbols/signatures join deterministically.

### Flaw 3 — No First-Class `v2_trait_impls` Table
- **Current DDL:** Trait implementations are NOT stored as structured rows. `parseltongue impls` re-reads `.rs` files on disk at query time and runs line-based brace heuristics on `v2_ra_references`.
- **Failure mode:** Agents writing SQL cannot query trait implementations directly (`SELECT * FROM v2_trait_impls WHERE trait_short = 'Serializer'`), and heuristic source parsing is fragile on multi-line `impl` headers, `where` clauses, and macro-generated `impl`s.
- **Fix:** Materialize a first-class `v2_trait_impls(trait_symbol_id, trait_short, for_type, impl_header, file_path, line_start, line_end, overridden_methods_json, inherited_defaults_json, default_methods_status, build_config, evidence_source)` table at index time.

### Flaw 4 — `v2_edges` Overloads 3 Different Fact Domains into One Wide Sparse Table + Encodes Features in a String
- **Current DDL:** `v2_edges` has **22 columns** mixing L1 call edges, L2 MIR control-flow (`implicit_try`, `implicit_drop`, `unwind_cleanup`), and L2 lock-guard state (`guard_types_json`). Most L2 columns are `NULL` on L1 rows. Worse, the active feature set is concatenated inside `build_config` (`"features=serde:bincode:lib"`), not stored as a typed `features_csv` column.
- **Failure mode:** Cross-feature SQL requires fragile string `LIKE` matching on `build_config` and silently double-counts rows when both default and feature builds exist in the same snapshot.
- **Fix:** Add an explicit `features_csv VARCHAR NOT NULL` column to `v2_edges` and `v2_build_coverage` (and optionally expose clean SQL views `v2_call_edges` and `v2_mir_control_flow` over `v2_edges` so agents get zero-NULL focused tables without breaking backward compatibility).

### Flaw 5 — No `v2_workspace_files` or `v2_workspace_features` Manifest Table (The `bincode-475` Root Cause)
- **Current DDL:** DuckDB only knows about files that *produced* edges or diagnostics. It has **no table of all workspace `.rs` files** or **all optional Cargo features** from `cargo metadata`.
- **Failure mode:** Neither the CLI nor an agent running SQL can ask *"Which files on disk were excluded from `v2_edges` because of `#[cfg(feature)]`?"* — causing the 18-turn `bincode-475` burn.
- **Fix:** Add:
  - `v2_workspace_features(crate_name, feature_name, is_default, is_indexed)`
  - `v2_workspace_files(file_path, crate_name, compiled_in_features_csv, edge_count, inactive_diag_count)`

### Flaw 6 — Zero Indexes or Uniqueness Constraints + Full-File Delete-and-Rewrite
- **Current DDL:** Zero `CREATE INDEX` statements and zero `PRIMARY KEY` / `UNIQUE` constraints; `save_to_duckdb` deletes and rewrites the entire file.
- **Failure mode:** On large multi-crate workspaces (`clap`, `tokio`, `polars`), queries filtering by `file_path`, `owner_short`, `target_short`, or `symbol_id` do full table scans, and duplicate rows can silently creep in across shards.
- **Fix:** Add secondary indexes (or sorted-by-key appender ordering for DuckDB zone-map pruning on `(file_path, line_start)`, `symbol_short`, `owner_short`, `target_short`, `features_csv`).

### Flaw 7 — Disconnected CBM Store (Missing `cbm_project_name` Bridge)
- **Current DDL:** `v2_index_metadata` stores only `cbm_indexed BOOLEAN`, not the exact CBM project identifier (`cbm_project_name VARCHAR`).
- **Failure mode:** Agents must spend an extra turn calling `parseltongue cbm list_projects` just to learn the mangled project name before calling `search_graph` or `trace_path`.
- **Fix:** Persist `cbm_project_name VARCHAR` directly in `v2_index_metadata` and return it in `parseltongue index` JSON output.

---

## Part 4 — Recommended v2.0.4 / v2.1 Schema Evolution Plan (Backward-Compatible)

| Priority | Schema / CLI Change | Directly Solves |
|---|---|---|
| **P0** | Unconditional `CREATE TABLE` for all tables + `ra_lsif_status` / `ra_diagnostics_status` + `cbm_project_name` in `v2_index_metadata` | Eliminates `Catalog Error` on clean repos + eliminates extra `list_projects` turn |
| **P0** | Add `v2_workspace_features` & `v2_workspace_files` + `--all-features` + `features_csv` column on `v2_edges` | Directly fixes `bincode-475` default-feature blind spot |
| **P1** | Materialize `v2_trait_impls` table + add `parseltongue flow` & `parseltongue cfg` verbs | Makes trait impls SQL-queryable + surfaces L2 MIR & `#[cfg]` in `< 50ms` |
| **P1** | Add SQL views `v2_call_edges` and `v2_mir_control_flow` + zone-map sort ordering on `(file_path, line_start)` | Cleaner agent SQL + faster queries on large workspaces without breaking `v2_edges` |
| **P2** | Canonical symbol join key across `v2_edges` and `v2_ra_symbols` | Eliminates fuzzy `symbol_short` join collisions |

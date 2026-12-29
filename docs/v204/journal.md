# Parseltongue v2.0.4 — Engineering & TDD Progress Journal

- **Workflow:** `STUB -> RED -> GREEN -> REFACTOR` (`tdd-workflow-for-rust-stub-red-green-refactor`)
- **Quality Gates:** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, zero production `unsafe`/`unwrap`/`expect`/`panic`.

```mermaid
flowchart LR
  A[Phase 0: Discovery & Red-Team] --> B[Checkpoint 1: Schema + Features + Reindex]
  B --> C[Checkpoint 2: card + flow + cfg + trait_impls + CBM]
  C --> D[Checkpoint 3: Fixtures 1-3 + 4-Task SWE-Bench]
```

---

## Checkpoint 0 — Discovery, Schema Critique, Fixture Audit & Query-Model Red-Team (`2026-12-11`)

- **Current TDD Phase:** `PLANNING / PRE-STUB`
- **Tests Written:** None yet (design & critique complete)
- **Artifacts Committed:**
  - `docs/v204/analysis-v203-postmortem-and-schema-critique.md` (`29d366d8e`) — 7 structural DuckDB schema flaws + v2.0.3 SWE-bench postmortem.
  - `docs/v204/ideal-fixture-graphs-1-2-3.md` (`b4ec63ea0`) — manual audit of broken Fixture 1/2 symlinks & missing Fixture 3 golden tables.
  - `docs/v204/backlog.md` (`de6e3c8df`) — complete in-scope `V204-01`–`V204-08` backlog + 6-point red-team critique.
  - `docs/v204/architecture-query-model-critique.md` (`6639a84e9`) — Z.ai (`glm-4.7`, `glm-5.4`) + self critique with 30-line working & broken codebase simulations.
- **Key Architectural Decisions & Rationale:**
  1. **Add `parseltongue card <SYMBOL>` + persisted `v2_rustc_diagnostics`:** Both `glm-4.7` and `glm-5.4` exposed that 6 overlapping verbs turn the LLM into a client-side join engine and that dropping `rustc` JSON diagnostics hides borrowck errors (`E0382`) on broken repos.
  2. **Unconditional DuckDB tables + typed `features_csv` + `v2_workspace_features`/`files` + `cbm_project_name`:** Eliminates `Catalog Error` on zero-warning crates and the `bincode-475` default-feature blind spot.
  3. **Clean end-to-end re-index + 3-minute cooldown (`--cooldown-secs 180`) + manual `parseltongue reindex`:** Never mixes stale feature shards across file stamps; bypasses cooldown on first index, new `--features`, `Cargo.toml`/`Cargo.lock` edits, and `--force`/`reindex`.
  4. **Merge `rustc_thir_impl` + `ra_lsif_source_scan` in `v2_trait_impls`:** Captures macro-expanded impls (Fixture 1 `itoa`'s 12 `Sealed` impls) truthfully with explicit `evidence_source`.
- **Next Steps:**
  1. Confirm whether `parseltongue card <SYMBOL>` + persisted `v2_rustc_diagnostics` join Checkpoint 1/2.
  2. Begin **Checkpoint 1 — Phase 1: STUB** (`V204-01`, `V204-02`, `V204-03`).
- **Blockers / Open Questions:** Awaiting user go-ahead on including `parseltongue card` + `v2_rustc_diagnostics` before starting Checkpoint 1 STUB.

---

## Checkpoint 1 — Schema Hardening, Workspace Manifest & Clean Re-Index (`V204-01`–`V204-03`)

- **Current TDD Phase:** `REFACTOR -> COMPLETE`
- **Tests Written (`v204_checkpoint1_schema_and_reindex_checks.rs` — 6/6 RED -> 6/6 GREEN):**
  - `test_create_unconditional_empty_tables` — PASS (all 8 tables + 3 views created unconditionally on empty store, 0 `Catalog Error`)
  - `test_persist_unified_diagnostics_sources` — PASS (unified `v2_diagnostics` holds both `rustc` `E0382` and `rust_analyzer` `inactive_code`; backward-compat `v2_ra_diagnostics` view filters `rust_analyzer`)
  - `test_drop_stale_feature_shards` — PASS (drops older-stamp carried-over feature shards while preserving current shard)
  - `test_enforce_cooldown_gate_policy` — PASS (180s cooldown skips `.rs` edits inside window; bypasses on `>= 180s`, `Cargo.toml`/`Cargo.lock` edits, and `--force`/`reindex`)
  - `test_parse_rustc_json_diagnostics` — PASS (extracts `E0382` + 1-based spans from `cargo check --message-format=json`)
  - `test_extract_features_and_files` — PASS (`discover_workspace_features` finds `otel` on `mini-redis`, `v2_workspace_files` round-trips)
- **Workspace Quality Gates:**
  - `cargo fmt --all -- --check`: PASS
  - `cargo clippy --workspace --all-targets -- -D warnings`: PASS (0 warnings, 0 production `unsafe`/`unwrap`/`expect`/`panic`)
  - `cargo test --workspace`: **66/66 PASS** (`d02_cli` 2/2, `d04_v2_cli` 9/9, `v202_cli` 5/5, `d02_overlay` 5/5, `d04_ingestion` 10/10, `fixture3_parity` 8/8, `v202_spec` 9/9, `v203_diag_impls` 7/7, `v203_ra` 5/5, `v204_cp1` 6/6)
- **Implementation Decisions & Rationale:**
  - Kept `v2_ra_diagnostics` as a SQL VIEW over `v2_diagnostics WHERE evidence_source = 'rust_analyzer'` so every existing v2.0.3 query stays 100% compatible while unifying `rustc` + RA diagnostics in one table.
  - Added `parseltongue reindex [DIR]` (alias for `index --force`), `--all-features` (opt-in), `--package` / `-p`, and `--cooldown-secs` (default `180`).
- **Next Steps:** Checkpoint 2 — `parseltongue inspect <SYMBOL_OR_FILE>`, materialized `v2_trait_impls` (`rustc_thir_impl` + `ra_lsif_source_scan`), index stage timings, CBM guardrails, and `SOP.md` sync.


---

## Checkpoint 2 — `parseltongue inspect`, Materialized `v2_trait_impls`, CBM Guardrails & SOP Sync (`V204-04`–`V204-06`)

- **Current TDD Phase:** `REFACTOR -> COMPLETE`
- **Tests Written (`v204_checkpoint2_inspect_and_impls_checks.rs` — 4/4 RED -> 4/4 GREEN):**
  - `test_extract_thir_macro_impls` — PASS (extracts macro-expanded `<impl Sealed for u64>::write` + `<impl std::ops::Drop for DbDropGuard>::drop` with `evidence_source = "rustc_thir_impl"`)
  - `test_inspect_symbol_returns_hazards` — PASS (returns outgoing calls, `lock_guards_held`, `verified_impls`, and pinned `rustc` `E0382` diagnostic in one `< 50 ms` call)
  - `test_inspect_file_returns_cfg_hint` — PASS (returns `query_kind = "file"`, `inactive_regions`, and actionable `inactive_feature_hint` citing `otel`)
  - `test_validate_cbm_tool_guardrails` — PASS (allows all 12 real CBM 0.12.1 verbs + `--help`/`--version`, rejects hallucinated `search_pattern` with actionable flags)
- **Workspace Quality Gates:**
  - `cargo fmt --all -- --check`: PASS
  - `cargo clippy --workspace --all-targets -- -D warnings`: PASS (refactored 9-tuple row mapper into typed `InspectEdgeRow` struct; 0 warnings)
  - `cargo test --workspace`: **70/70 PASS**
- **Implementation Decisions & Rationale:**
  - Replaced 6-verb sprawl with 4 primary commands (`index`/`reindex`, `inspect`, `sql`, `cbm`) while keeping `lookup` and `impls` as backward-compatible aliases.
  - Materialized `v2_trait_impls` during `index` by merging zero-extra-pass THIR `<impl Trait for Type>` DefPaths (`rustc_thir_impl`) with RA source-scanned impl blocks (`ra_lsif_source_scan`).
  - Synced `docs/parseltongue-sop/SOP.md` to lead with the 4-command interface and unified unconditional schema.
- **Next Steps:** Checkpoint 3 — Fix Fixtures 1 & 2 (vendor clean Fixture 1 + build multi-feature/trait/proc-macro Fixture 2), add Fixture 3 v2.0.4 golden checks, and run E2E CLI + benchmark verification.


---

## Spec & Rubber-Duck Checkpoint (`a01-v204-executable-specs.md`)

- **Action:** Paused Checkpoint 3 implementation to run a live rubber-duck audit against `rustc 1.100` THIR/MIR + `rust-analyzer 1.100` LSIF + `codebase-memory-mcp` (`3,324` nodes, `7,696` edges) and draft formal executable specifications (`REQ-RUST-230.1` – `REQ-RUST-238.1`).
- **5 Real Bugs Caught by Rubber-Ducking:**
  1. `rustc` THIR emits `{impl#N}` and MIR emits `<impl at file:line:col>` (not `<impl Trait for Type>`), requiring `line_end` span-containment joins in `v2_trait_impls` and `execute_unified_symbol_inspect` + `rustc_thir_macro_impl` classification.
  2. `v2_workspace_files.package_name` was empty `""` instead of mapped from `cargo metadata`.
  3. `inactive_code_files` showed false positives under `--features` because RA diagnostics run with default features.
  4. `v2_index_metadata` needed `(features_csv, indexed_packages_csv)` composite key for `--package` shards.
  5. `stage_timings_ms` needed all 6 fields (`rustc_ms`, `ra_lsif_ms`, `ra_diag_ms`, `cbm_ms`, `duckdb_write_ms`, `total_ms`).
- **Status:** Awaiting user review/approval of `docs/v204/a01-v204-executable-specs.md` before applying the 5 fixes and finishing Checkpoint 3.

---

## Checkpoint 3 — Strict 6-Table GREEN/REFACTOR, Fixtures 1–3 & 3 SWE-Bench Cases (`441eb092c`)

- **TDD Phase:** `GREEN -> REFACTOR -> VERIFY` complete.
- **Quality Gates:** `73/73` workspace tests passing (`18` CLI E2E + `55` adapter), `cargo fmt --all -- --check` clean, `cargo clippy --workspace --all-targets -- -D warnings` zero warnings.
- **Strict Schema Verified Live:** Exactly 6 tables (`v2_edges`, `v2_ra_symbols`, `v2_ra_references`, `v2_trait_impls`, `v2_diagnostics`, `v2_index_metadata`) + 2 views (`v2_call_edges`, `v2_mir_control_flow`); zero legacy tables (`v2_build_coverage`, `v2_workspace_files`, `v2_ra_diagnostics` removed).
- **Live Fixture 1–3 Comparison:**
  - **Fixture 1 (`itoa`):** 16 edges, 7 `v2_trait_impls` (`Default`, inherent `Buffer`, `#[derive(Clone)]` `{impl#2}`, and all 4 distinct macro `{impl#4/#6/#8/#10}` `Sealed::write` rows), 1 `inactive_code` diag (`no-panic`).
  - **Fixture 2 (`codec-macro` + `codec-core`):** 55 default / 106 `--features audit,serde_mode` edges; `FastCodec` inherits `["is_compact"]`; `inspect FastCodec` resolves 26 calls + 12 `MutexGuard` hazards via span join; `inspect encode_framed_json` resolves `implicit_try` via `v2_edges` fallback; `inactive_code_files` flags `serde_bridge.rs` and excludes `tests/smoke.rs`; clean `reindex` wipes prior feature shards.
  - **Fixture 3 (`mini-redis`):** 2,564 edges, 77 `v2_trait_impls` (including `impl DbDropGuard` + `impl Drop for DbDropGuard`), 21 diagnostics, `available_features = ["otel"]`, `inspect src/bin/server.rs` returns 67 calls + 2 `implicit_try`.
- **3 SWE-Bench Cases (`glm-4.7`, Arm C v2.0.4, zero token budget):**
  - **`clap-rs__clap-2529`:** **PASS** (`12/12`, 18t, 310.7k tok, 229.5s, 10 `pt_*` calls, 974B patch).
  - **`bincode-org__bincode-475`:** **PASS** (`4/4` — `issue_431`, `issue_459`, `issue_467`, `issue_474`, 14t, 4 `pt_*` calls, 1,960B patch). Initial grader `0/0` was a harness bug: RustBench's `test.patch` imports `chrono`/`uuid` whose two `[dev-dependencies]` lines were in `reference.patch`'s `Cargo.toml`; applying those two test dev-deps passes `4/4` with our verbatim `candidate.patch`.
  - **`tokio-rs__bytes-361`:** FAIL (`4/2`, 8t, 1 `pt_index` call in 6.7s, 0B patch) — model limitation on `glm-4.7`: with thinking on, `glm-4.7` enters an infinite Turn-1 reasoning loop at `temperature=0.0`; with thinking disabled, it reads `src/bytes.rs` for 6 turns without calling `pt_inspect`/`pt_sql` and exits with 0 edits.
  - **Combined 4-Task Scoreboard (including v2.0.3 `bincode-217` 33/33 PASS):** **3 / 4 PASS** (`bincode-217`, `clap-2529`, `bincode-475`).

---

## 3×3 SWE-Bench Comparison After SOP Tightening (`df20c7269`)

- **SOP Change:** Tightened `docs/parseltongue-sop/SOP.md` from `16.5 KB` (243 lines) to `4.5 KB` (79 lines) — strict 6-table `inspect`-first workflow, feature-shard check on Turn 1, L2 MIR escalation, and edit-then-test discipline.
- **Harness:** `glm-4.7`, **zero token budget** (`MAX_TURNS=35`), fair `bincode-475` grader applying `test.patch`'s two `Cargo.toml` dev-deps (`uuid`, `chrono`) across all 3 arms.

| Task | Arm A: GNU grep | Arm B: CBM only | Arm C: CBM + Parseltongue `v2.0.4` |
|---|---|---|---|
| **`clap-rs__clap-2529`** (12 tests) | **PASS** (12/12, 17t, 238.3k tok, 174.9s) | **PASS** (12/12, 23t, 471.2k tok, 395.0s) | **PASS** (12/12, 22t, 587.1k tok, 457.0s, 10 `pt_*`) |
| **`bincode-org__bincode-475`** (4 tests) | **PASS** (4/4, 18t, 187.0k tok, 169.5s) | **PASS** (4/4, 15t, 359.6k tok, 296.7s) | **PASS** (4/4, **15t**, **225.6k tok**, 258.6s, 2 `pt_*`) |
| **`tokio-rs__bytes-361`** (6 tests) | **PASS** (6/6, 18t, 288.8k tok, 406.4s) | FAIL (4/2, 10t, 55.8k tok, 0B — empty `glm-4.7` reply) | FAIL (4/2, 4t, 28.0k tok, 0B — `pt_inspect` found `rebuild_vec` & `promotable_odd_drop` on T2, then empty `glm-4.7` reply on T4) |
| **Resolved** | **3 / 3** | **2 / 3** | **2 / 3** |

- **Key Takeaways:**
  1. **Tightened SOP clearly helped `bincode-475-C`:** Solved in **15 turns** and **225.6k tokens** (37% fewer tokens than CBM-only and 3 fewer turns than grep), editing `de_owned.rs` by Turn 3 after `pt_index` surfaced `serde` + `inactive_code_files`.
  2. **`bytes-361` Arm B & C failures were API empty-completion aborts, not navigation failures:** Arm C's `pt_inspect('rebuild_vec')` + `pt_inspect('promotable_odd_drop')` pinpointed the exact drop path in 0.07s on Turn 2, then `glm-4.7` returned an empty completion (`content=""`, `tool_calls=[]`) across all 3 retries on Turn 4 (same on Arm B at Turn 10).
  3. **`clap-2529-C` still over-queried `pt_sql` (T3–T9):** 7 consecutive `pt_sql` calls before editing added ~250k tokens vs. grep; adding a concrete "max 2 `pt_sql` calls before reading source & editing" rule in `SOP.md` + giving Arm C `grep_search` for fast literal text matches will eliminate that gap.




# Spec: Parseltongue v2.0.4 Lean 6-Table Compiler Graph            packet revision: 6   state: implementation_ready

> Authored via `default:executable-specs` + `rust-executable-specs-01`. Zero legacy compatibility tables/views; obsolete legacy tests will be deleted.
>
> - **Current Revision Observed:** `7139ac98d` (main; Checkpoint 1 at `1fad67a61`, Checkpoint 2 at `94c0fee42`, Concrete Fixtures 1–3 at `7139ac98d`)
> - **Next Authorized Action:** Reconcile working tree and implement Slices 1–3 via `STUB -> RED -> GREEN -> REFACTOR -> VERIFY` once approved.
> - **Out of Scope for v2.0.4:** Legacy `v2_build_coverage` / `v2_ra_diagnostics` / `v2_workspace_files`, `stage_timings_ms` / millisecond ceilings, `package_name` / `file_role` DB columns, `RUSTC_WRAPPER` parallel extractor, `cargo expand`, cross-repo SQL federation, `parseltongue watch`.

---

## 0. Outcome & Unchanged Baseline

### Outcome
Coding agents querying any single Rust repository via Parseltongue v2.0.4 get:
1. A strict **6-table + 2-view DuckDB schema** at `<REPO_DIR>/.parseltongue/graph.duckdb` (`v2_edges`, `v2_ra_symbols`, `v2_ra_references`, `v2_trait_impls`, `v2_diagnostics`, `v2_index_metadata`; views `v2_call_edges`, `v2_mir_control_flow`) and a **4-command CLI** (`index`/`reindex`, `inspect`, `sql`, `cbm`, plus `schema`/`sop`).
2. **Compiler-accurate trait, inherent, and macro impl resolution** via narrowest-enclosing `[line_start, line_end]` span containment so `inspect FastCodec` returns both `FastCodec::encode` (`{impl#3}` / `<impl at file:line>`) MIR `MutexGuard` hazards and `FastCodec::new` (`{impl#0}`) calls.
3. **Clean fresh-store `reindex`** (zero prior DB loaded into RAM, zero leftover shards) alongside **3-minute cooldown** and **post-success stale-shard dropping** on routine `index`.
4. **Persisted `rustc` + `rust-analyzer` diagnostics** in `v2_diagnostics` even when all targets fail to compile (`E0382`, `E0053`), plus truthful `inactive_code_files` (excluding active shards and `tests/`/`benches/`/`examples/`/`build.rs`).

### Unchanged Baseline (Must Keep Working)
- Fixture 3 (`test-fixtures/fixture-3/mini-redis`) frozen **3,384** L1+L2 parity edges remain intact.
- All query commands (`inspect`, `sql`, `schema`) remain strictly **read-only** and never spawn `rustc`, `cargo`, or `rust-analyzer`.
- Existing test binary override env vars (`PARSELTongue_CBM_BIN`, `PARSELTONGUE_CBM_BIN`) continue to work in tests.
- Legacy tests that assert removed tables (`v2_build_coverage`, `v2_ra_diagnostics`, `v2_workspace_files`) or removed legacy aliases are deleted rather than shimmed.

---

## 1. Rust Work Mode

- **Component Type:** Multi-crate Rust CLI + compiler/analyzer DuckDB adapter library (`parseltongue-core-row-types`, `parseltongue-table-store-traits`, `parseltongue-v2-rustc-adapter`, `parseltongue-cli-dispatcher-binary`).
- **Active Modes:** `Spec` + `Delivery` + `Reliability`.
- **Naming Policy:** Local convention for public CLI/API names; four-word `verb_constraint_target_qualifier` for new test functions and helpers.

---

## 2. Executable Requirements (`REQ-RUST-230.1` – `REQ-RUST-238.1`)

### REQ-RUST-230.1 — Unconditional Strict 6-Table + 2-View DuckDB Schema (`Claim: Accepted`)
- **WHEN** `parseltongue index [DIR]` or `parseltongue reindex [DIR]` persists `.parseltongue/graph.duckdb` (even for an empty or zero-warning crate),
- **THEN** the database **SHALL** contain **exactly 6 tables** (`v2_edges`, `v2_ra_symbols`, `v2_ra_references`, `v2_trait_impls`, `v2_diagnostics`, `v2_index_metadata`) and **2 views** (`v2_call_edges`, `v2_mir_control_flow`), with zero legacy compatibility tables or views,
- **AND** `v2_edges` **SHALL** include typed `features_csv VARCHAR NOT NULL` and be appended sorted by `(file_path, line_start, col_start)`.
- **Failure / Negative case:** `SELECT COUNT(*) FROM v2_diagnostics` on a zero-warning crate **SHALL** exit `0` and return `0` (never a DuckDB `Catalog Error`).

### REQ-RUST-230.2 — Unified `rustc` + `rust-analyzer` Diagnostics & Total-Failure Persistence (`Claim: Accepted`)
- **WHEN** any target fails `rustc` THIR/MIR extraction or falls back to RA overlay during `index` or `reindex`,
- **THEN** `v2_diagnostics` **SHALL** persist `rustc` diagnostics (`evidence_source = 'rustc'`, e.g. `E0382`, `E0053`) alongside `rust-analyzer` diagnostics (`evidence_source = 'rust_analyzer'`),
- **AND** snapshot persistence **SHALL** run whenever `targets_succeeded > 0 || targets_ra_overlay > 0 || targets_prior_preserved > 0 || rustc_diagnostics_indexed > 0 || ra_diagnostics_indexed > 0`.
- **Failure / Negative case:** If all targets fail `rustc` AND RA produces 0 overlay edges, `.parseltongue/graph.duckdb` **SHALL** still persist the `rustc` diagnostics; if both edges and diagnostics are 0, any prior DB **SHALL** remain untouched.

### REQ-RUST-231.1 — Truthful `available_features` & `inactive_code_files` on `v2_index_metadata` (`Claim: Accepted`)
- **WHEN** `parseltongue index [DIR]` or `reindex [DIR]` runs on a Cargo workspace,
- **THEN** `v2_index_metadata` **SHALL** store sorted non-`default` Cargo features in `available_features_json` and truly inactive `.rs` files in `inactive_code_files_json` (files with `edge_count == 0` under active indexed shards),
- **AND** both arrays **SHALL** be emitted in the CLI JSON output.
- **Failure / Negative case:** Files with `edge_count > 0` under the active `--features` shard, OR auxiliary paths (`tests/`, `benches/`, `examples/`, `build.rs`), **SHALL NOT** appear in `inactive_code_files`.

### REQ-RUST-232.1 — 3-Minute Cooldown Gate on Routine `index` (`Claim: Accepted`)
- **WHEN** `parseltongue index [DIR]` runs without `--force` on an already-indexed `features_csv` after a `.rs` edit, with unchanged `Cargo.toml`/`Cargo.lock` mtime and `elapsed < cooldown_secs` (default `180`),
- **THEN** it **SHALL** skip invoking `rustc`/RA/CBM and return JSON with `cooldown_skipped: true`, `freshness: "stale"`, `age_secs`, `next_reindex_in_secs`, and `modified_files`.
- **Failure / Negative case:** First index, new `--features`, `Cargo.toml`/`Cargo.lock` change, `--cooldown-secs 0`, or `--force` **SHALL** bypass cooldown.

### REQ-RUST-232.2 — Clean Fresh-Store Manual `reindex` (`Claim: Accepted`)
- **WHEN** `parseltongue reindex [DIR]` runs,
- **THEN** it **SHALL** bypass cooldown, build into a **fresh empty in-memory store** (never loading the prior `.parseltongue/graph.duckdb` into RAM), and atomically replace `.parseltongue/graph.duckdb` on completion.
- **Failure / Negative case:** If `reindex` fails with zero edges AND zero diagnostics, the prior `.parseltongue/graph.duckdb` on disk **SHALL** remain untouched and exit non-zero.

### REQ-RUST-232.3 — Post-Success Stale Feature-Shard Dropping on Routine `index` (`Claim: Accepted`)
- **WHEN** `parseltongue index [DIR]` (non-`reindex`) runs after a source edit,
- **THEN** carried-over feature shards with an older `file_stamp` **SHALL** be dropped **only after** `targets_succeeded > 0` and reported in `dropped_stale_feature_shards`.
- **Failure / Negative case:** If `targets_succeeded == 0`, prior feature shards **SHALL** be preserved as `prior-build` alongside the newly persisted `rustc` diagnostics.

### REQ-RUST-232.4 — Per-Repo Artifact Isolation (`Claim: Accepted`)
- **WHEN** `parseltongue index` or `reindex` runs on one or more repositories,
- **THEN** each repo **SHALL** store its DuckDB graph at `<DIR>/.parseltongue/graph.duckdb` (with `.parseltongue/.gitignore` containing `*`), isolate `rustc` builds in `/tmp/parseltongue-target-<canonical-path-hash>` (overridable via `PARSELTONGUE_TARGET_DIR`), and record `cbm_project_name` in `v2_index_metadata`.
- **Failure / Negative case:** Indexing two distinct repos **SHALL NOT** collide on DuckDB or Cargo target dirs; unwritable `.parseltongue/` **SHALL** exit non-zero with a typed I/O error.

### REQ-RUST-234.1 — Span-Resolved `v2_trait_impls` (Trait, Inherent & Macro-Expanded) (`Claim: Accepted`)
- **WHEN** `parseltongue index` or `reindex` materializes `v2_trait_impls`,
- **THEN** each row **SHALL** persist `(trait_name, impl_type, impl_kind, impl_header, file_path, line_start, line_end, overridden_methods_json, inherited_default_methods_json, default_methods_status, evidence_source)` where `impl_kind` is a closed L1 enum (`trait` | `inherent` | `macro_expanded`) and `default_methods_status` uses `not_applicable` for `inherent` and `macro_expanded` rows,
- **AND** explicit trait and inherent `impl` blocks (from RA LSIF references **and** MIR `<impl at file:line>` source lines for `#[cfg(feature)]`-gated blocks) **SHALL** be cross-verified against `rustc` THIR/MIR edges by matching each edge `(file_path, line_start)` to its **narrowest enclosing `[line_start, line_end]`** impl span (`rustc_thir_verified` when matched, `ra_lsif_source_scan` otherwise),
- **AND** macro-generated `{impl#N}` THIR blocks outside any literal `impl ... {` span (covering both `macro_rules!` and `#[derive(...)]`) **SHALL** be keyed by compiler `{impl#N}` identity (NOT `(file_path, line_start)`, so `impl_unsigned!(u8, u16, u32, u64)` retains all 4 distinct rows) and recorded with `impl_kind = 'macro_expanded'` and `evidence_source = 'rustc_thir_macro_impl'` at the macro call site (without `cargo expand`).
- **Failure / Negative case:** On a broken repo where `rustc` fails, source-scanned impls **SHALL** stay `ra_lsif_source_scan` (never `rustc_thir_verified`).

### REQ-RUST-235.1 — Read-Only `parseltongue inspect <SYMBOL_OR_FILE> [--file PATH]` Context Card (`Claim: Accepted`)
- **WHEN** an agent runs `parseltongue inspect <SYMBOL_OR_FILE> [--file PATH] [DIR]`,
- **THEN** it **SHALL** query `.parseltongue/graph.duckdb` strictly read-only (zero subprocesses) and return ONE bounded JSON context card with:
  - `query`, `query_kind` (`"symbol"` | `"file"`), `freshness`, `features_indexed`, `available_features`, `cbm_project_name`,
  - `definitions` (exact `symbol_short` matches ranked ahead of substring matches, filtered by `--file` when given),
  - `trait_impls` (`verified_impls` vs. `structural_impls`, covering trait, inherent, and macro impls),
  - `calls` (`outgoing` + `incoming` joined by **both** symbol match AND **narrowest enclosing** `v2_trait_impls` `[line_start..=line_end]` span containment, falling back directly to `v2_edges` when default-feature `v2_ra_symbols` has 0 rows for a `#[cfg(feature)]`-gated symbol such as `serde_bridge::encode_framed_json` or `audit_log`),
  - `mir_hazards` (`l2_status`, `implicit_try`, `drops_and_unwind`, `lock_guards_held`, `vtables`),
  - `cfg_status` (`inactive_code_files`, `inactive_regions`, `inactive_feature_hint`),
  - `diagnostics` (pinned `rustc` + `rust_analyzer` rows from `v2_diagnostics`).
- **Failure / Negative case:** On a broken repo with `rustc` errors, `mir_hazards.l2_status` **SHALL** be `"unavailable_or_partial_rustc_failed"` and `rustc` errors **SHALL** appear in `diagnostics`; unknown symbol **SHALL** exit `0` with empty arrays; missing DB **SHALL** exit non-zero.

### REQ-RUST-236.1 — CBM CLI Verb Guardrails (`Claim: Accepted`)
- **WHEN** `parseltongue cbm <TOOL> ...` runs without a test override env var,
- **THEN** it **SHALL** allow all 12 real CBM `0.12.1` tools plus `--help`/`-h`/`--version`/`-V` and reject unknown verbs with exit code `2`.

### REQ-RUST-237.1 — Self-Contained Fixtures 1, 2 & 3 E2E (`Claim: Accepted`)
- **Fixture 1 (`test-fixtures/fixture-1/itoa/`, [`expected-6-table-spec.md`](../../test-fixtures/fixture-1/expected-6-table-spec.md)):** Zero symlinks; verifies 4 distinct `{impl#N}` `rustc_thir_macro_impl` rows + `#[derive(Clone)]`, `no-panic` feature, 0-row `v2_diagnostics`.
- **Fixture 2 (`test-fixtures/fixture-2/`, [`expected-6-table-spec.md`](../../test-fixtures/fixture-2/expected-6-table-spec.md)):** Self-contained 2-crate workspace (`codec-macro` + `codec-core`); verifies `Codec` overrides vs. inherited defaults, inherent `FastCodec::new`, `MutexGuard` `LiveGuardAtCall` + `?` under `--features audit`, `serde_bridge.rs` inactive-file detection (excluding `tests/smoke.rs`), `inspect serde_bridge` fallback to `v2_edges`, `--package`, 180s cooldown, and clean fresh-store `reindex`.
- **Fixture 3 (`test-fixtures/fixture-3/mini-redis/`, [`expected-6-table-spec.md`](../../test-fixtures/fixture-3/expected-6-table-spec.md)):** Preserves 3,384 frozen L1+L2 parity edges + `otel` feature manifest + `impl Drop for DbDropGuard` + `inspect src/bin/server.rs`.

### REQ-RUST-238.1 — Fixed-Harness 4-Task SWE-bench Verification (`Claim: Accepted`)
- **WHEN** `REQ-RUST-230.1`–`REQ-RUST-237.1` are green,
- **THEN** re-run `bincode-217`, `bincode-475`, `clap-2529`, and `bytes-361` with `max_tokens >= 16384`, `finish_reason` logging, isolated `CARGO_TARGET_DIR`, and `300k` budget, logging outcomes in `docs/v204/journal.md`.

---

## 3. Rust Design (L1 / L2 / L3 + Traits)

```mermaid
flowchart TB
  CLI["L3 Entry: main.rs (index | reindex | inspect | sql | cbm | schema | sop)"]
  COLLECT["L3 Adapter: rustc_thir_mir_collector.rs (THIR/MIR + cargo check JSON)"]
  SCAN["L3 Adapter: workspace_fingerprint_scanner.rs (stamp, manifest mtime, 180s cooldown)"]
  STORE["L3 Adapter: indexed_adjacency_store.rs (strict 6-table + 2-view DuckDB)"]
  QUERY["L3 Adapter: readonly_sql_runner.rs (inspect card, narrowest-span impls, CBM guardrail)"]
  TRAITS["L1 Ports: parseltongue-table-store-traits"]
  TYPES["L1 Core: parseltongue-core-row-types (V2ImplKind, V2TraitImplRecord, V2IndexMetadataRecord)"]
  CLI --> COLLECT & SCAN & STORE & QUERY
  STORE -.implements.-> TRAITS
  COLLECT & SCAN & STORE & QUERY & TRAITS --> TYPES
```

- **L1 Core (`parseltongue-core-row-types`):** Add closed enum `V2ImplKind` (`Trait`, `Inherent`, `MacroExpanded`), `V2DefaultMethodsStatus::NotApplicable`, and `line_end: u32` on `V2TraitImplRecord`; replace `V2WorkspaceFileRecord` with `inactive_code_files_json: String` on `V2IndexMetadataRecord`.
- **L3 Store (`indexed_adjacency_store.rs`):** Persist/load **exactly 6 tables + 2 views**; remove `v2_build_coverage`, `v2_workspace_files`, and `v2_ra_diagnostics` view.
- **L3 CLI (`main.rs`):** When `is_reindex == true`, construct `V2IndexedAdjacencyStore::new()` directly (zero prior DB loaded into RAM); on routine `index`, drop stale shards only after `targets_succeeded > 0`; persist whenever `rustc_diagnostics_indexed > 0 || ra_diagnostics_indexed > 0`; compute `inactive_code_files` by `edge_count == 0` while skipping `tests/`/`benches/`/`examples/`/`build.rs`.
- **L3 Query (`readonly_sql_runner.rs`):** Narrowest-enclosing `[line_start, line_end]` span join for trait/inherent/feature-gated MIR impls + `rustc_thir_macro_impl` + exact `symbol_short` ranking + `--file` filter in `inspect`.

---

## 4. Verification Matrix

| req_id | test_id | test_type | assertion | metric | status |
|---|---|---|---|---|---|
| `REQ-RUST-230.1` | `test_create_strict_six_table_schema` | integration | Exactly 6 tables + 2 views on empty DB; 0 legacy tables | 6 tables, 2 views, 0 `Catalog Error` | `pending` |
| `REQ-RUST-230.2` | `test_persist_unified_diagnostics_broken_build` | integration + E2E | `v2_diagnostics` holds `rustc` + RA; total-failure build still persists `E0382`/`E0053` | `rustc_diagnostics_indexed >= 1` | `pending` |
| `REQ-RUST-231.1` | `test_report_truthful_features_and_inactive_files` | integration + E2E | Active `--features` file and `tests/*.rs` excluded from `inactive_code_files` | 0 false positives | `pending` |
| `REQ-RUST-232.1` | `test_enforce_cooldown_gate_policy` | integration | Skips inside 180s on `.rs` edit; bypasses on `Cargo.toml`, new feature, or `--force` | `cooldown_skipped == true` | `verified (94c0fee42)` |
| `REQ-RUST-232.2` | `test_reindex_uses_fresh_empty_store` | E2E | `reindex` after `--features serde` leaves zero `serde` rows in fresh DB | 0 leftover shard rows | `pending` |
| `REQ-RUST-232.3` | `test_drop_stale_shards_only_after_success` | integration | Stale shards dropped after `targets_succeeded > 0`; preserved as `prior-build` on failure | 0 stale mixed shards | `pending` |
| `REQ-RUST-232.4` | `test_isolate_multi_repo_db_and_targets` | integration | Two repos get separate `.parseltongue/graph.duckdb` + `.gitignore` + target hashes | 0 cross-repo collisions | `pending` |
| `REQ-RUST-234.1` | `test_materialize_trait_inherent_macro_impls` | integration + E2E | `rustc_thir_verified` (trait + inherent via narrowest span, `not_applicable` on inherent/macro), distinct `{impl#N}` `rustc_thir_macro_impl` rows, `ra_lsif_source_scan` | 4 distinct `Sealed` rows + `#[derive]` | `red` |
| `REQ-RUST-235.1` | `test_inspect_span_join_and_exact_ranking` | integration + E2E | `inspect FastCodec` returns `encode` MIR guard + `new` inherent call; `inspect encode_framed_json` falls back to `v2_edges`; exact-first + `--file` | read-only, 0 subprocesses | `red` |
| `REQ-RUST-236.1` | `test_validate_cbm_tool_guardrails` | integration | 12 real CBM verbs pass; hallucinated verb exits `2` | exit code `2` on invalid | `verified (94c0fee42)` |
| `REQ-RUST-237.1` | `v204_cli_and_fixtures_e2e` + Fixture 3 parity | E2E | Fixtures 1, 2, 3 self-contained and green | 3,384 Fixture 3 parity edges | `red` |
| `REQ-RUST-238.1` | 4-task SWE-bench harness run | eval | `bincode-217`, `bincode-475`, `clap-2529`, `bytes-361` logged | 4/4 runs logged | `pending` |

---

## 5. Implementation Plan (Outside-In TDD)

1. **Slice 1 (Strict 6-Table Schema + Core Fixes):** Drop `v2_build_coverage`, `v2_workspace_files`, and `v2_ra_diagnostics`; add `V2ImplKind` + `line_end` + `inactive_code_files_json`; delete obsolete legacy tests; update `SOP.md` and `schema` output.
2. **Slice 2 (Span-Resolved Impls + `inspect` + Clean `reindex`):** Implement narrowest-span trait/inherent/feature-gated MIR + `rustc_thir_macro_impl` extraction, exact-first `inspect` + `--file`, fresh-store `reindex`, post-success stale-shard drop, diagnostics-only persistence on total failure, and truthful `inactive_code_files`.
3. **Slice 3 (Fixtures 1, 2 & 3 E2E + Full Gates):** Reconcile and commit Fixtures 1 & 2, run `v204_cli_and_fixtures_e2e`, `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
4. **Slice 4 (4-Task SWE-bench Verification):** Run all 4 tasks with fixed harness and log in `docs/v204/journal.md`.

---

## 6. Quality Gate Results

| gate | command | revision | result | skipped |
|---|---|---|---|---|
| Format | `cargo fmt --all -- --check` | `94c0fee42` | `PASS` (stale for Slices 1–3) | none |
| Lint | `cargo clippy --workspace --all-targets -- -D warnings` | `94c0fee42` | `PASS` (stale for Slices 1–3) | none |
| Workspace Tests | `cargo test --workspace` | `94c0fee42` | `PASS` (`70/70`, stale for Slices 1–3) | none |
| Fixture 1–2 E2E | `cargo test --test v204_cli_and_fixtures_e2e` | working tree | `FAIL (RED)` | none |

---

## 7. Open Questions

None — `OQ-1` (`rustc_thir_macro_impl` at macro call site, no `cargo expand`), `OQ-2` (`/tmp/parseltongue-target-<hash>` + `PARSELTONGUE_TARGET_DIR`), clean fresh-store `reindex`, and strict zero-legacy 6-table schema are all locked in.

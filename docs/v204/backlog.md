# Parseltongue v2.0.4 — Complete In-Scope Backlog & Red-Team Critique

- **Date:** 2026-12-11
- **Status:** Complete in-scope backlog (zero deferrals — all identified fixes scheduled for `v2.0.4`)
- **Sources:**
  - `docs/v203/journal/003-v203-swe-benchmark-results.md` & `004-v203-deep-work-budget-rerun.md`
  - `docs/v204/analysis-v203-postmortem-and-schema-critique.md`
  - `docs/v204/ideal-fixture-graphs-1-2-3.md`
  - `docs/v204/sop-llm-reviews.md`

---

## 1. Execution-Ordered Backlog (All In Scope for `v2.0.4`)

### Phase A — Core DuckDB Schema & Feature/File Manifest (Foundation)

| ID | Priority | Item | Concrete Deliverables & Acceptance Criteria |
|---|---|---|---|
| **`V204-01`** | **P0** | **Schema Hardening (7 Structural Fixes)** | 1. Unconditionally create all DuckDB tables (`v2_edges`, `v2_build_coverage`, `v2_index_metadata`, `v2_ra_symbols`, `v2_ra_references`, `v2_ra_diagnostics`, `v2_workspace_features`, `v2_workspace_files`, `v2_trait_impls`) even when empty (0 `Catalog Error` on zero-warning crates).<br>2. Add typed `features_csv` column to `v2_edges` and `v2_build_coverage`.<br>3. Create convenience SQL views `v2_call_edges` (L1) and `v2_mir_control_flow` (L2).<br>4. Add `cbm_project_name`, `ra_lsif_status`, `ra_diagnostics_status`, `indexed_packages_csv` to `v2_index_metadata`.<br>5. Sort rows by `(file_path, line_start, col_start)` during appender writes for DuckDB zone-map pruning.<br>6. Keep full backward compatibility when reading `v2.0.3` snapshots. |
| **`V204-02`** | **P0** | **Feature-Aware Indexing, `--package`, & Workspace Manifest** | 1. Populate `v2_workspace_features` (`package_name`, `feature_name`, `is_default`, `is_indexed`, `implies_json`) from `cargo metadata`.<br>2. Populate `v2_workspace_files` (`file_path`, `package_name`, `indexed_in_features_csv`, `edge_count`, `inactive_diag_count`) from on-disk `.rs` walk + `v2_edges` + `v2_ra_diagnostics`.<br>3. Add opt-in `--all-features` (never default) and `--package <NAME>` (repeatable) to `parseltongue index` for fast large-workspace indexing.<br>4. Surface `available_features`, `indexed_features`, and `inactive_code_files` directly in `parseltongue index` JSON output.<br>5. When `lookup` or `impls` misses a symbol/file that exists in `v2_workspace_files` with `edge_count = 0`, emit an explicit `inactive_feature_hint` pointing to the exact `--features` flag. |

### Phase B — Re-Indexing Truthfulness & 3-Minute Loop

| ID | Priority | Item | Concrete Deliverables & Acceptance Criteria |
|---|---|---|---|
| **`V204-03`** | **P0** | **Clean End-to-End Re-Index, 3-Minute Cooldown, & `reindex` / `watch`** | 1. **Zero mixed-stamp shards:** On a source change (`file_stamp` mismatch), drop any carried-over `features_csv` shard from an older `file_stamp` (only retain `prior-build` shards when the current target fails to compile) and report `dropped_stale_feature_shards` in JSON. Keep multiple `features_csv` shards when `file_stamp` matches.<br>2. **3-minute cooldown gate (`--cooldown-secs 180`):** Applies ONLY when `features_csv` is already indexed and `file_stamp` changed (never blocks first index, new `--features`, or `Cargo.toml`/`Cargo.lock` changes). Inside the window, skips cleanly and returns `freshness: "stale"`, `age_secs`, `next_reindex_in_secs`, and `modified_files`.<br>3. **Manual override:** Add `parseltongue reindex [DIR]` (alias for `parseltongue index --force [DIR]`) that bypasses cooldown immediately.<br>4. **Optional loop:** Add `parseltongue watch [--interval-secs 180] [DIR]` polling `file_stamp` and triggering clean end-to-end re-index when changed.<br>5. Queries (`lookup`, `impls`, `flow`, `cfg`, `sql`) remain strictly read-only `< 50 ms` and always report `freshness`. |

### Phase C — First-Class Offline Verbs & Canonical Identity

| ID | Priority | Item | Concrete Deliverables & Acceptance Criteria |
|---|---|---|---|
| **`V204-04`** | **P0** | **Offline `parseltongue flow`, `parseltongue cfg`, & Materialized `v2_trait_impls`** | 1. **`parseltongue flow <SYMBOL> [--file PATH] [DIR]`:** `< 50 ms` offline verb returning `question_mark_return`, `mir_drop_call`, `mir_unwind_cleanup`, `mir_lock_guard_held`, `mir_vtable_unsize`, and direct compiler calls, with explicit `l2_availability` provenance (`available` vs `unavailable_broken_target`).<br>2. **`parseltongue cfg <FILE_OR_SYMBOL> [DIR]`:** `< 50 ms` offline verb returning active `features_csv` shards, `edge_count`, and `RaLint("inactive_code")` regions from `v2_workspace_files` + `v2_ra_diagnostics`.<br>3. **Materialized `v2_trait_impls` table:** Merge `rustc_thir_impl` (extracted directly from THIR `<impl Trait for Type>` DefPaths, capturing macro-expanded impls like `itoa`'s 12 `Sealed` impls!) + `ra_lsif_source_scan` (explicit impl blocks + overridden/inherited defaults), each tagged with explicit `evidence_source`. |
| **`V204-05`** | **P1** | **Canonical `rustc` ↔ `rust-analyzer` Join View & Index Stage Timings** | 1. Add `v2_symbol_bridge` view joining primarily on `(def_file, def_line)` with normalized `canonical_path` secondary matching so SQL queries don't collide on short names (`new`, `from_str`).<br>2. Emit per-stage wall timings (`rustc_ms`, `ra_lsif_ms`, `ra_diag_ms`, `cbm_ms`, `duckdb_write_ms`) in `parseltongue index` JSON and stderr logs. |

### Phase D — CLI Guardrails, Fixtures 1–3, SOP Sync, & Benchmark Gate

| ID | Priority | Item | Concrete Deliverables & Acceptance Criteria |
|---|---|---|---|
| **`V204-06`** | **P1** | **CBM CLI Guardrails & `SOP.md` Sync** | 1. Validate `parseltongue cbm <TOOL>` against the full 12-tool CBM 0.12.1 subcommand set (`list_projects`, `index_repository`, `search_graph`, `search_code`, `trace_path`, `get_code_snippet`, `get_architecture`, `query_graph`, `get_graph_schema`, `index_status`, `detect_changes`, `manage_adr`, plus `--help`/`--version`) and return an actionable error listing valid verbs & flags on hallucinated tool names.<br>2. Update `docs/parseltongue-sop/SOP.md` to document the final 9-table + 3-view schema, `flow`, `cfg`, `reindex`, `watch`, `--package`, `--all-features`, and `--cooldown-secs`. |
| **`V204-07`** | **P1** | **Updated Fixtures 1, 2, & 3 (First-Principles Golden Graph DBs)** | 1. **Fixture 1:** Vendor `itoa 1.0.18` cleanly (fix dangling symlinks), remove stale v1 `README.md` references, assert 234 L1 calls + `no-panic` feature + 12 macro-expanded `Sealed`/`Integer` impls via `rustc_thir_impl` + zero-row `v2_mir_control_flow` & `v2_ra_diagnostics` (0 `Catalog Error`).<br>2. **Fixture 2:** Replace broken duplicate `itoa` script with a self-contained 2-crate fixture (`proc-macro` + multi-feature `serde_mode`/`alloc_mode` lib + 2 workspace trait impls + external trait impl + `use`/`where` noise).<br>3. **Fixture 3 (`mini-redis 0.4.1`):** Keep all 3,384 L1+L2 rows + 3 broken-overlay cases, and add golden assertions for `v2_workspace_features` (`otel`), `v2_workspace_files` (20 files), cross-feature `set_up_logging`, `v2_trait_impls` (`Drop for DbDropGuard`), `v2_ra_diagnostics` (5 `otel` inactive regions), and `cbm_project_name`. |
| **`V204-08`** | **P1** | **Fixed-Harness 4-Task `rustbench` Verification Gate** | Re-run `bincode-217`, `bincode-475`, `clap-2529`, `bytes-361` (12/12 controls, isolated per-grade `CARGO_TARGET_DIR`, `max_tokens = 16384`, `finish_reason` logging, `300k` deep-work budget) and log full results + traces in `docs/v204/journal/`. |

---

## 2. Ruthless Red-Team Critique of This Entire Backlog

Before writing executable specs (`REQ-RUST-031.1`+), we stress-tested all 8 items together for contradictions, hidden breakage, and real-world failure modes. **6 concrete issues surfaced — and their resolutions are locked below:**

### Critique 1: `--cooldown-secs 180` Breaks Existing CLI E2E Tests & Multi-Feature Workflows If Naive
- **Conflict found:** Existing tests (`v202_cli_e2e`, `d02_broken_overlay_checks`, `v203_diagnostics_and_impls_checks`) index, edit a file 100 ms later, and immediately re-index. Also, an agent indexing `default` and then `--features serde` 5 seconds later on the *same* `file_stamp` must never be blocked by cooldown.
- **Resolution:** Cooldown applies **ONLY** when `features_csv` is already indexed AND `file_stamp` changed, and NEVER blocks first index, new `--features`, `Cargo.toml`/`Cargo.lock` edits, or `--force`/`parseltongue reindex`. Back-to-back E2E tests use `reindex` / `--force` (plus dedicated tests verifying the 180s cooldown skip & expiry).

### Critique 2: `--package <crate>` + Stale-Shard Dropping Must Stay Honest About Partial Coverage
- **Conflict found:** If a user indexes a full multi-crate workspace, edits crate `A`, and runs `parseltongue index --package A`, dropping stale shards removes crate `B` (which is right, because `B`'s line numbers into `A` may be stale), but agents need to know the DB now covers only `A`.
- **Resolution:** Persist `indexed_packages_csv` in `v2_index_metadata` (empty = full workspace) so `lookup`/`index` JSON explicitly reports package scope.

### Critique 3: Macro-Generated Impls (`itoa`'s 12 `Sealed` Impls) Would Fail Under Source Scanning Alone
- **Conflict found:** Fixture 1 expects `itoa`'s 12 macro-expanded `impl Sealed` blocks in `v2_trait_impls`, which a source-text brace scanner cannot see.
- **Resolution:** Extract `rustc_thir_impl` directly from THIR `<impl Trait for Type>` DefPaths (which `rustc` ALREADY gives us for every impl with a method body, including macro-generated ones!) and merge with `ra_lsif_source_scan` for empty/marker impls and overridden/inherited method auditing — tagging every row with its exact `evidence_source`.

### Critique 4: Hardcoding a 6-Verb CBM Allowlist Would Break Valid CBM 0.12.1 Tools
- **Conflict found:** `codebase-memory-mcp 0.12.1` ships 12 real CLI tools (`get_architecture`, `manage_adr`, `query_graph`, `detect_changes`, etc.); a 6-verb allowlist would falsely reject valid calls.
- **Resolution:** Allow all 12 real CBM 0.12.1 verbs + `--help`/`--version`, and only intercept unknown/hallucinated names (`search_pattern`, `find_symbol`, etc.) with actionable suggestions.

### Critique 5: `rustc` DefPath vs. LSIF Moniker Cannot Join 100% by String Alone
- **Conflict found:** `rustc` DefPaths include crate hashes and `<impl Trait for T>` segments while LSIF monikers use package+module paths and differ on `pub use` re-exports.
- **Resolution:** `v2_symbol_bridge` joins primarily on `(def_file, def_line)` with normalized `canonical_path` as secondary match, avoiding false merges on overloaded methods (`new`, `from_str`).

### Critique 6: Shipping All 8 Items in One Mega-Edit Risks Regression Cascades
- **Resolution:** Execute in **3 strict STUB -> RED -> GREEN -> REFACTOR checkpoints**, each leaving `cargo fmt`, `cargo clippy -D warnings`, and `cargo test --workspace` green:
  1. **Checkpoint 1 (`V204-01` + `V204-02` + `V204-03`):** Schema hardening, feature/file manifests, `--package` / `--all-features`, clean stale-shard dropping, 3-min cooldown + `reindex` + `watch`.
  2. **Checkpoint 2 (`V204-04` + `V204-05` + `V204-06`):** `flow`, `cfg`, `v2_trait_impls` (`rustc_thir_impl` + `ra_lsif_source_scan`), `v2_symbol_bridge`, stage timings, CBM guardrails, `SOP.md` sync.
  3. **Checkpoint 3 (`V204-07` + `V204-08`):** Updated Fixtures 1, 2, & 3 + fixed-harness 4-task SWE-bench verification & journal.

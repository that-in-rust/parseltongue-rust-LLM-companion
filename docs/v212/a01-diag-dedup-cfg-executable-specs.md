# Parseltongue v2.1.2 Executable Specifications: Diagnostic Transparency, Cross-Shard Deduplication, and Feature-Gate Queries

## 1. Rust Work Mode

- **Component type:** Multi-crate Rust CLI + DuckDB query adapter + L1 pure core types (`parseltongue-core-row-types`, `parseltongue-v2-rustc-adapter`, `parseltongue-cli-dispatcher-binary`).
- **Active modes:** `Spec Mode` + `Delivery Mode` + `Reliability Mode`.
- **Primary risk:** Silent false-negatives (`diag` returning `0` while hiding 8 rows), 2x–4x token/count inflation across `lib` + `lib-test` shards, and cfg-blind `impls`/`cfg` responses on `no_std`/feature-gated crates.

## 2. Executable Requirements

### REQ-RUST-258.1 — Diagnostic Filter Transparency (`diag`)

- **A.** WHEN `execute_diagnostics_query` runs with `include_inactive == false` and the snapshot contains `N > 0` `inactive_code` rows matching the active `file` and `severity` filters, THEN the JSON response SHALL include `"hidden_inactive_count": N`, `"include_inactive": false`, and a non-null `"note"` naming `N` and `--include-inactive`.
- **B.** WHEN `execute_diagnostics_query` runs with `include_inactive == true`, THEN `"hidden_inactive_count"` SHALL be `0`, `"include_inactive"` SHALL be `true`, `"note"` SHALL be omitted, and all matching `inactive_code` rows SHALL be included in `"diagnostics"`.
- **C.** WHEN `execute_diagnostics_query` runs with `include_inactive == false` and `total == 0` AND `hidden_inactive_count > 0`, THEN the CLI SHALL NOT treat the response as a generic empty query that dumps unrelated workspace boilerplate (`sop_reminder` / `example_queries`) unless `--hints` is passed.

### REQ-RUST-259.1 — Cross-Shard & Crate-Disambiguator Deduplication (`callers`, `callees`, `hazards`)

- **A.** WHEN `strip_crate_disambiguator` receives a rustc path containing bracketed hex crate hashes (e.g. `hex[fc23]::decode`, `core[62e9]::result::Result<T, hex[77de]::FromHexError>`), THEN it SHALL strip only the `[hex-digits]` crate disambiguator suffixes (`hex::decode`, `core::result::Result<T, hex::FromHexError>`) while preserving array syntax (`[u8; 32]`, `[u8; N]`) and impl ordinals (`{impl#107}`).
- **B.** WHEN `execute_symbol_callers` or `execute_symbol_callees` runs with `full == false` and the same call site `(relation, canonical_owner, canonical_target, file_path, line_start, col_start)` appears across multiple `build_config` shards (e.g. `default:hex:lib` and `default:hex:lib-test`), THEN it SHALL emit one deduplicated edge row containing `"build_configs"` (sorted unique shard list) alongside `"build_config"` (first shard), and `"total"` SHALL count unique sites rather than shard copies.
- **C.** WHEN `execute_symbol_callers` or `execute_symbol_callees` runs with `full == true`, THEN raw per-shard rows SHALL be preserved without cross-shard merging.
- **D.** WHEN `execute_symbol_hazards` runs with `full == false` and identical MIR hazard sites appear across multiple `build_config` shards or differ only by crate disambiguator hashes (`hex[fc23]` vs `hex[77de]`), THEN `collect_hazard_rows` + `aggregate_hazard_rows` SHALL deduplicate by canonical site key before incrementing `count` and `totals.rows` (so 159 macro impl sites across 2 shards report `count: 159`, not `318`).

### REQ-RUST-260.1 — Feature-Gate Metadata & Workspace `cfg --feature <F>`

- **A.** WHEN `extract_cfg_feature_gates` inspects Rust source text for an item starting at 1-based line `line_start`, THEN it SHALL collect all positive feature names from contiguous preceding `#[cfg(...)]` attributes (skipping doc comments `///`, line comments `//`, non-cfg attributes, and blank lines) in deterministic sorted order, excluding negated `not(feature = "...")` atoms.
- **B.** WHEN `execute_symbol_impls` or `execute_symbol_defs` formats a row whose workspace source file has non-empty `extract_cfg_feature_gates` at `line_start`, THEN the JSON entry SHALL include `"feature_gates": [...]` (omitted when empty).
- **C.** WHEN `execute_cfg_status_query` queries a file listed in `inactive_code_files` (such as `src/serde.rs`), THEN `cfg_status` SHALL include `"file_active": false` and an explicit `"file_inactive_reason"` citing the enclosing module/file `inactive_code` diagnostic when present (rather than leaving `"inactive_regions": []` with no explanation).
- **D.** WHEN `parseltongue cfg --feature <F> [WORKSPACE]` runs (via `V2QueryOptions.feature_filter` and `execute_cfg_status_query`), THEN it SHALL scan workspace `.rs` files (excluding `target/`, `.git/`, `.parseltongue/`) and return every `#[cfg(...)]` site referencing feature `<F>` with `{file_path, line_start, attr, item_preview, polarity, active_in_snapshot}` plus matching `inactive_code_files`, bounded by `--limit` (`0` = all).

## 3. Rust Design (L1/L2/L3 + Traits)

- **L1 (`crates/parseltongue-core-row-types/src/v2-graph-row-records.rs`):** Pure, allocation-minimal, zero-I/O functions:
  - `strip_crate_disambiguator(path: &str) -> String`
  - `extract_cfg_feature_gates(source: &str, line_start: usize) -> Vec<String>`
  - `scan_source_for_feature_cfgs(source: &str, feature: &str) -> Vec<CfgFeatureSite>` (pure struct in L1)
  - Update `normalize_mir_target_for_grouping` to strip crate disambiguators as well as array lengths and impl ordinals.
- **L2 (`crates/parseltongue-v2-rustc-adapter/src/readonly_sql_runner.rs`):**
  - Add `pub feature_filter: Option<String>` to `V2QueryOptions` (default `None`).
  - Update `execute_diagnostics_query` to compute `hidden_inactive_count` and emit `include_inactive` + `note`.
  - Update `ScopedEdgeRow`, `collect_call_bucket`, `collect_hazard_rows`, and `aggregate_hazard_rows` for canonical cross-shard deduplication when `!opts.full`.
  - Update `execute_symbol_impls` / `execute_symbol_defs` to attach `feature_gates` from workspace source files (cached per file per query).
  - Update `execute_cfg_status_query` to emit `file_active` + `file_inactive_reason` for inactive files and support `opts.feature_filter` workspace scan.
- **L3 (`crates/parseltongue-cli-dispatcher-binary/src/main.rs`):**
  - Add `--feature` flag to `FocusedVerb::Cfg` (making positional `<SYMBOL_OR_FILE>` optional when `--feature <F>` is supplied).
  - Update `focused_response_is_empty` for `FocusedVerb::Diag` so `hidden_inactive_count > 0` does not trigger empty-result boilerplate spam.
  - Bump workspace version in `Cargo.toml` to `2.1.2`.

## 4. Verification Matrix

| req_id | test_id | test_type | assertion | metric |
|---|---|---|---|---|
| `REQ-RUST-258.1` | `test_diag_discloses_hidden_inactive_count_and_note` | integration | `hidden_inactive_count == 2`, `include_inactive == false`, `note` mentions `--include-inactive`; with `include_inactive: true`, `hidden_inactive_count == 0` and 2 rows returned | 0 false-negative empty diag payloads |
| `REQ-RUST-258.1` | `test_cli_diag_hidden_inactive_stays_quiet_without_hints` | cli e2e | `diag` with hidden inactive rows omits `sop_reminder` unless `--hints` is passed | 0 boilerplate lines on quiet diag |
| `REQ-RUST-259.1` | `test_strip_crate_disambiguator_preserves_arrays_and_impls` | unit (L1) | strips `hex[fc23]::` / `core[62e9]::`, preserves `[u8; 32]`, `[u8; N]`, `{impl#107}` | 100% path round-trip accuracy |
| `REQ-RUST-259.1` | `test_callers_and_callees_dedup_across_build_shards` | integration | identical site in `lib` + `lib-test` collapses to 1 row with `build_configs: ["default:demo:lib", "default:demo:lib-test"]`; `--full` keeps both | 50% row reduction on 2-shard sites |
| `REQ-RUST-259.1` | `test_hazards_dedup_across_shards_and_disambiguators` | integration | 2 identical `implicit_try` rows across `lib`/`lib-test` with different crate hashes report `count: 1`, `totals.rows: 1` | exact per-site hazard counts |
| `REQ-RUST-260.1` | `test_extract_cfg_feature_gates_handles_attrs_and_not` | unit (L1) | extracts positive `feature = "alloc"` across doc comments & `all(...)`, excludes `not(feature = "std")` | 0 false positive negated gates |
| `REQ-RUST-260.1` | `test_impls_and_defs_attach_feature_gates_from_source` | integration | `impl FromHex for Vec<u8>` under `#[cfg(feature = "alloc")]` emits `feature_gates: ["alloc"]` | 100% gate visibility |
| `REQ-RUST-260.1` | `test_cfg_inactive_file_reports_file_active_false` | integration | `cfg src/serde.rs` emits `file_active: false` and `file_inactive_reason` | 0 ambiguous empty inactive files |
| `REQ-RUST-260.1` | `test_cli_cfg_feature_flag_lists_workspace_gates` | cli e2e | `parseltongue cfg --feature alloc <ws>` lists all `#[cfg(feature = "alloc")]` sites in one call | 1 tool call vs 4+ |

## 5. Implementation Plan

1. **Cycle 1 (`REQ-RUST-258.1`):** STUB -> RED -> GREEN -> REFACTOR for `diag` hidden-inactive disclosure + CLI quiet policy.
2. **Cycle 2 (`REQ-RUST-259.1`):** STUB -> RED -> GREEN -> REFACTOR for L1 `strip_crate_disambiguator` + cross-shard dedup in `callers`, `callees`, `hazards`.
3. **Cycle 3 (`REQ-RUST-260.1`):** STUB -> RED -> GREEN -> REFACTOR for L1 `#[cfg]` parser + `feature_gates` on `impls`/`defs` + `file_active` on `cfg` + CLI `cfg --feature <F>`.
4. **Verify & Re-test:** Run full Rust gates (`fmt`, `clippy -D warnings`, workspace tests, release build), push to `origin/main`, re-index `hex`, run Z.ai GLM-4.7, and record final metrics in `journals/v212-diag-dedup-cfg.md`.

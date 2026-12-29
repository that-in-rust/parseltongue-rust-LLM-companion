# Parseltongue v2.0.4 — Final Codified Backlog (Simplified Schema + 4-Command CLI)

- **Date:** 2026-12-11
- **Status:** Approved & Active — tracked in `docs/v204/journal.md` (`STUB -> RED -> GREEN -> REFACTOR`)
- **Design Principles:**
  - **4-Command Primary CLI:** `index` (+ `reindex` alias), `inspect <SYMBOL_OR_FILE>`, `sql`, `cbm` (keeping `lookup`/`impls` as hidden backward-compatible aliases).
  - **Simplified Unconditional DuckDB Schema:** Every table is created unconditionally (0 `Catalog Error` on clean repos); unified `v2_diagnostics` (`rustc` + `rust-analyzer`); `available_features_json`, `indexed_packages_csv`, `cbm_project_name`, and `ra_*_status` stored directly on `v2_index_metadata`.
  - **Truthful End-to-End Re-Indexing:** Never mixes stale feature shards across file stamps; 3-minute cooldown (`--cooldown-secs 180`, bypassed on first index, new `--features`, `Cargo.toml`/`Cargo.lock` edits, or `reindex`/`--force`).

---

## Checkpoint 1 — Schema Hardening, Workspace Manifest & Clean Re-Indexing (`V204-01`–`V204-03`)

- **`V204-01` — Simplified Unconditional DuckDB Schema:**
  - Unconditionally create all core tables (`v2_edges`, `v2_build_coverage`, `v2_index_metadata`, `v2_ra_symbols`, `v2_ra_references`, `v2_diagnostics`, `v2_workspace_files`, `v2_trait_impls`) plus convenience views (`v2_call_edges`, `v2_mir_control_flow`, `v2_ra_diagnostics` backward-compat view).
  - Add typed `features_csv` to `v2_edges` and `v2_build_coverage`.
  - Unify `rustc` (`cargo check --message-format=json` on build failures) + `rust-analyzer` diagnostics into **`v2_diagnostics`** (`evidence_source = 'rustc' | 'rust_analyzer'`), so borrowck (`E0382`) & type (`E0053`) errors are persisted and never invisible.
  - Extend `v2_index_metadata` with `available_features_json`, `indexed_packages_csv`, `cbm_project_name`, `ra_lsif_status`, `ra_diagnostics_status`.
  - Sort appender rows by `(file_path, line_start, col_start)` for DuckDB zone-map pruning.
  - Maintain full read backward-compatibility with `v2.0.3` snapshots.
- **`V204-02` — Feature-Aware Indexing, `--package`, & `v2_workspace_files`:**
  - Extract `available_features` from `cargo metadata` and persist in `v2_index_metadata.available_features_json`.
  - Populate `v2_workspace_files` (`file_path`, `package_name`, `indexed_in_features_csv`, `edge_count`, `inactive_diag_count`) for all on-disk `.rs` files.
  - Add opt-in `--all-features` (never default) and repeatable `--package <NAME>` to `parseltongue index`.
  - Surface `available_features`, `indexed_features`, and `inactive_code_files` in `parseltongue index` JSON output.
- **`V204-03` — Clean End-to-End Re-Index, 3-Minute Cooldown & `parseltongue reindex`:**
  - Drop carried-over `features_csv` shards from older `file_stamp`s on clean re-index and report `dropped_stale_feature_shards` in JSON (preserving multiple `features_csv` shards when `file_stamp` matches, and `prior-build` only when current target fails).
  - Add `--cooldown-secs <N>` (default `180`) on `parseltongue index`: applies ONLY when `features_csv` is already indexed and `file_stamp` changed; NEVER blocks first index, new `--features`, `Cargo.toml`/`Cargo.lock` edits, or `--force`/`reindex`. Returns `freshness: "stale"`, `age_secs`, `next_reindex_in_secs`, `modified_files` when skipped.
  - Add `parseltongue reindex [DIR]` (alias for `parseltongue index --force [DIR]`).

---

## Checkpoint 2 — Unified `parseltongue inspect`, Materialized `v2_trait_impls`, CBM Guardrails & SOP (`V204-04`–`V204-06`)

- **`V204-04` — Unified `parseltongue inspect <SYMBOL_OR_FILE> [DIR]` + Materialized `v2_trait_impls`:**
  - Materialize `v2_trait_impls` at index time merging `rustc_thir_impl` (from THIR `<impl Trait for Type>` DefPaths, capturing macro-expanded impls like `itoa`) + `ra_lsif_source_scan` (explicit impl blocks + overridden/inherited defaults), tagged by `evidence_source`.
  - Implement `< 50 ms` offline `parseltongue inspect <SYMBOL_OR_FILE> [DIR]` returning one self-contained JSON context card (auto-adapting to trait / fn / type / file): signature, `cfg` feature status + `inactive_feature_hint`, `verified_impls` vs. `structural_impls`, callers/callees, inline L2 MIR hazards (`?`, `Drop`, unwind, `lock_guard_held`, vtables, or explicit `l2_status`), and pinned `v2_diagnostics` (`rustc` + `rust-analyzer`).
  - Keep `lookup` and `impls` as backward-compatible CLI aliases.
- **`V204-05` — Index Stage Timings (`rustc_ms`, `ra_lsif_ms`, `ra_diag_ms`, `cbm_ms`, `duckdb_write_ms`):**
  - Emit structured per-stage timings in `parseltongue index` JSON and stderr logs.
- **`V204-06` — CBM CLI Guardrails & `SOP.md` Sync:**
  - Validate `parseltongue cbm <TOOL>` against all 12 real CBM 0.12.1 verbs + `--help`/`--version`, returning an actionable error listing valid verbs & flags on hallucinated names.
  - Update `docs/parseltongue-sop/SOP.md` to teach the crisp 4-command CLI (`index`/`reindex`, `inspect`, `sql`, `cbm`) and simplified DuckDB schema.

---

## Checkpoint 3 — Updated Fixtures 1, 2, & 3 + SWE-Bench Verification (`V204-07`–`V204-08`)

- **`V204-07` — First-Principles Golden Fixtures 1, 2, & 3:**
  - **Fixture 1:** Vendor `itoa 1.0.18` cleanly (fixing dangling symlinks), update `test-fixtures/README.md`, verify 234 L1 calls + `no-panic` feature + macro-expanded `Sealed`/`Integer` impls in `v2_trait_impls` + 0-row unconditional `v2_mir_control_flow` & `v2_diagnostics`.
  - **Fixture 2:** Replace broken duplicate `itoa` script with self-contained 2-crate fixture (`proc-macro` + multi-feature `serde_mode`/`alloc_mode` lib + workspace/external trait impls + `use`/`where` noise).
  - **Fixture 3 (`mini-redis 0.4.1`):** Keep all 3,384 L1+L2 rows + 3 broken-overlay cases, and add golden tests for `v2_workspace_files`, `otel` feature, cross-feature `set_up_logging`, `v2_trait_impls`, unified `v2_diagnostics` (`rustc` `E0382` + RA `inactive_code`), and `cbm_project_name`.
- **`V204-08` — Fixed-Harness 4-Task `rustbench` Gate:**
  - Re-run `bincode-217`, `bincode-475`, `clap-2529`, `bytes-361` with `max_tokens = 16384`, isolated `CARGO_TARGET_DIR`, `300k` budget, and log in `docs/v204/journal/`.

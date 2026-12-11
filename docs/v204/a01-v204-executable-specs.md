# Spec: Parseltongue v2.0.4 Compiler-Grounded Agent Graph            packet revision: 3   state: implementation_ready

> Authored via `default:executable-specs` (Rust variant) and audited against live `rustc 1.100` THIR/MIR, `rust-analyzer 1.100` LSIF/diagnostics, and `codebase-memory-mcp` graph inspection (`3,324` nodes / `7,696` edges).
>
> - **Current Revision Observed:** `a4afc8a86` (main; Checkpoint 1 at `1fad67a61`, Checkpoint 2 at `94c0fee42`)
> - **Next Authorized Action:** Begin outside-in TDD implementation starting with Slice 1 (`REQ-RUST-234.1`, `REQ-RUST-235.1`) after reconciling the working tree.
> - **Out of Scope for v2.0.4:** Single-pass `RUSTC_WRAPPER` parallel extractor (v2.0.5+), cross-repo SQL federation, `parseltongue watch` daemon, central `~/.cache/parseltongue/` DB migration, and invoking `cargo expand` for macro bodies.

---

## 0. Outcome & Unchanged Baseline

### Outcome
Coding agents querying any single Rust repository via Parseltongue v2.0.4 observe:
1. A simplified **4-command primary CLI** (`index`/`reindex`, `inspect`, `sql`, `cbm`) backed by an unconditional **8-table + 3-view DuckDB schema** at `<REPO_DIR>/.parseltongue/graph.duckdb`.
2. **Compiler-accurate trait & inherent impl resolution** (including macro-generated `{impl#N}` and `<impl at file:line>` owners) with zero false-negative calls or MIR hazards on `FastCodec::encode` / `FastCodec::new`.
3. **Truthful `#[cfg(feature)]` visibility**, **3-minute cooldown** on routine `index`, and **clean zero-leftover, low-RAM `reindex`**.
4. **Persisted `rustc` + `rust-analyzer` diagnostics** even when the workspace fails to compile (`E0382`, `E0053`), so broken mid-edit repos never fake compiler verification.

### Unchanged Baseline (Must Not Regress)
- All **70/70** existing workspace unit/integration tests (`cargo test --workspace` at `94c0fee42`) remain green.
- Fixture 3 (`test-fixtures/fixture-3/mini-redis`) frozen **3,384** L1+L2 parity edges remain intact.
- Backward-compatible aliases `parseltongue lookup`, `parseltongue impls`, `parseltongue schema`, `parseltongue sop`, and SQL view `v2_ra_diagnostics` continue to work without breaking existing scripts.
- All query commands (`inspect`, `sql`, `schema`, `lookup`, `impls`) remain strictly **read-only** and never spawn `rustc`, `cargo`, or `rust-analyzer`.
- Existing test binary override environment variables `PARSELTongue_CBM_BIN` and `PARSELTONGUE_CBM_BIN` continue to bypass the CBM verb allowlist in tests.

---

## 1. Rust Work Mode

- **Component Type:** Multi-crate Rust CLI + compiler/analyzer DuckDB adapter library (`parseltongue-core-row-types`, `parseltongue-table-store-traits`, `parseltongue-v2-rustc-adapter`, `parseltongue-cli-dispatcher-binary`).
- **Active Modes:** `Spec` + `Delivery` + `Reliability` + `Review`.
- **Naming Policy:** Local convention wins for stable public CLI commands and existing crate APIs; four-word `verb_constraint_target_qualifier` naming for new test functions and new internal helpers.
- **Primary Risk Surface:**
  1. Spec-vs-compiler format drift (`rustc` THIR `{impl#N}` and MIR `<impl at file:line>` vs. human-readable type/trait names).
  2. Feature-flag blind spots (`#[cfg(feature = "...")]`) and stale cross-feature shard mixing on edits.
  3. Broken mid-edit repos where `rust-analyzer` succeeds structurally while `rustc` borrowck/typecheck fails.
  4. Silent truncation or symbol collisions in `inspect <SYMBOL>` on large workspaces.

### Rubber-Duck Audit Summary (11 Flaws Caught Before Implementation)
- **Round 1 (Live `rustc 1.100` + RA + CBM on Fixtures 1–2):** (1) THIR/MIR `owner` uses `{impl#N}` / `<impl at file:line>`, never `<impl Trait for Type>`; (2) `v2_workspace_files.package_name` was empty `""`; (3) RA default-feature `inactive_code` caused false positives after `--features` indexing; (4) `--package` shards collided on `features_csv`; (5) `stage_timings_ms` omitted 4 of 6 stages.
- **Round 2 (Adversarial Audit Against `bincode`, `clap`, `mini-redis`):** (A) `inspect` lacked `--file`/`--line`, exact ranking, and ambiguity/truncation flags; (B) trait-only span join missed inherent `impl Type` blocks (`FastCodec::new`); (C) default-feature RA LSIF hid `#[cfg(feature)]` impls; (D) `tests/`/`benches/`/`examples/`/`build.rs` spammed `inactive_code_files`; (E) total build failure without RA dropped `v2_diagnostics`; (F) `drop_stale_feature_shards` ran before confirming `targets_succeeded > 0`.

---

## 2. Executable Requirements (`REQ-RUST-230.1` – `REQ-RUST-238.1`)

Each requirement specifies **one decidable observable behavior**, its **claim state**, and its **failure / negative case**. Internal function/module assignments live in Section 3 (`Rust Design`), not in requirement clauses.

### REQ-RUST-230.1 — Unconditional 8-Table + 3-View DuckDB Schema (`Claim: Accepted | Implemented-Unverified`)
- **WHEN** `parseltongue index [DIR]` or `parseltongue reindex [DIR]` persists `.parseltongue/graph.duckdb` (including for an empty or zero-warning crate),
- **THEN** the database **SHALL** unconditionally contain all 8 tables (`v2_edges`, `v2_build_coverage`, `v2_index_metadata`, `v2_ra_symbols`, `v2_ra_references`, `v2_diagnostics`, `v2_workspace_files`, `v2_trait_impls`) and all 3 views (`v2_call_edges`, `v2_mir_control_flow`, `v2_ra_diagnostics`),
- **AND** `v2_edges` and `v2_build_coverage` **SHALL** include typed `features_csv VARCHAR NOT NULL`,
- **AND** `v2_edges` rows **SHALL** be appended in ascending `(file_path, line_start, col_start)` order.
- **Failure / Negative case:** Running `SELECT COUNT(*) FROM v2_diagnostics` or `SELECT COUNT(*) FROM v2_ra_diagnostics` on a zero-warning crate **SHALL** exit `0` and return `0` (never a DuckDB `Catalog Error`).

### REQ-RUST-230.2 — Unified `rustc` + `rust-analyzer` Diagnostics & Total-Failure Persistence (`Claim: Accepted | Implementing`)
- **WHEN** any target fails `rustc` THIR/MIR extraction or falls back to RA overlay during `index` or `reindex`,
- **THEN** `v2_diagnostics` **SHALL** persist `rustc` compiler diagnostics (`evidence_source = 'rustc'`, including `E0382`, `E0053`, file, line, column, severity, code, message) alongside `rust-analyzer` diagnostics (`evidence_source = 'rust_analyzer'`),
- **AND** `v2_ra_diagnostics` **SHALL** return only rows where `evidence_source = 'rust_analyzer'`,
- **AND** snapshot persistence **SHALL** run whenever `targets_succeeded > 0 || targets_ra_overlay > 0 || targets_prior_preserved > 0 || rustc_diagnostics_indexed > 0 || ra_diagnostics_indexed > 0`.
- **Failure / Negative case:** On a workspace where all targets fail `rustc` AND RA produces 0 overlay edges, `.parseltongue/graph.duckdb` **SHALL** still be written with the `rustc` diagnostics rather than discarded; if both edges and diagnostics are 0, any existing DB **SHALL** remain untouched.

### REQ-RUST-231.1 — Workspace Feature Discovery & File-to-Package Ownership (`Claim: Accepted | Implementing`)
- **WHEN** `parseltongue index [DIR]` or `reindex [DIR]` runs on a Cargo workspace,
- **THEN** `v2_index_metadata.available_features_json` and the CLI JSON `available_features` **SHALL** list all sorted non-`default` Cargo features declared across workspace members,
- **AND** `v2_workspace_files` **SHALL** record every workspace `.rs` file with its owning Cargo `package_name` (non-empty for all member files), file role (`src_target` | `test_bench_example` | `build_script`), `indexed_in_features_csv`, `edge_count`, and `inactive_diag_count`.
- **Failure / Negative case:** A non-workspace single crate with zero Cargo features **SHALL** emit `available_features: []` and still populate `package_name` for every `.rs` file.

### REQ-RUST-231.2 — Truthful `#[cfg(feature)]` Inactivity Reporting (`Claim: Accepted | Implementing`)
- **WHEN** a workspace with non-empty `available_features` is indexed and a `src_target` (`lib`/`bin`/`proc-macro`) `.rs` file has `edge_count == 0` under the active indexed shard(s),
- **THEN** `index` JSON `inactive_code_files` and `inspect` `cfg_status.inactive_feature_hint` **SHALL** report that file and suggest `parseltongue index --features <...>`.
- **Failure / Negative case:** A file that HAS `edge_count > 0` under the currently indexed `--features` shard (even if default-feature RA emitted `inactive_code`), OR any file classified as `test_bench_example` (`tests/`, `benches/`, `examples/`) or `build_script` (`build.rs`), **SHALL NOT** appear in `inactive_code_files`.

### REQ-RUST-232.1 — 3-Minute Cooldown Gate on Routine `index` (`Claim: Accepted | Implemented-Unverified`)
- **WHEN** `parseltongue index [DIR]` runs without `--force` on an already-indexed `(features_csv, indexed_packages_csv)` after a `.rs` edit, and `Cargo.toml`/`Cargo.lock` mtime is unchanged, and `elapsed < cooldown_secs` (default `180`),
- **THEN** the command **SHALL** skip invoking `rustc`/RA/CBM and return JSON with `cooldown_skipped: true`, `freshness: "stale"`, `age_secs`, `next_reindex_in_secs`, and `modified_files` within a provisional ceiling of `<= 100 ms` (measured via CLI wall-clock `total_ms` on Fixture 2).
- **Failure / Negative case:** First index, new `--features`, new `--package`, `Cargo.toml`/`Cargo.lock` modification, `--cooldown-secs 0`, or `--force` **SHALL** bypass cooldown and run indexing.

### REQ-RUST-232.2 — Clean Fresh-Store Manual `reindex` (`Claim: Accepted | Pending`)
- **WHEN** the user or agent invokes `parseltongue reindex [DIR]`,
- **THEN** the command **SHALL** bypass cooldown, construct a **fresh empty in-memory store** without loading `.parseltongue/graph.duckdb` into RAM (zero carried-over shards from prior runs), and atomically replace `.parseltongue/graph.duckdb` from a temporary file only after the build produces edges or diagnostics.
- **Failure / Negative case:** If `reindex` fails with zero edges AND zero diagnostics, the previous `.parseltongue/graph.duckdb` on disk **SHALL** remain untouched and the command **SHALL** return a non-zero exit code. *(Tradeoff accepted by owner: prior `--features` shards and `prior-build` L2 MIR edges are intentionally cleared on manual `reindex` in exchange for zero leftover state and lower RAM usage.)*

### REQ-RUST-232.3 — Post-Success Stale Feature-Shard Dropping on Routine `index` (`Claim: Accepted | Implementing`)
- **WHEN** `parseltongue index [DIR]` (non-`reindex`) runs on a workspace whose `file_stamp` changed,
- **THEN** stale carried-over feature shards from older `file_stamp` values **SHALL** be dropped **only after** `targets_succeeded > 0` for the current build, and the dropped feature labels **SHALL** be listed in `dropped_stale_feature_shards`.
- **Failure / Negative case:** If all targets fail to compile (`targets_succeeded == 0`), prior feature shards **SHALL NOT** be deleted; they **SHALL** be preserved with `freshness = "prior-build"` alongside the newly persisted `rustc` diagnostics.

### REQ-RUST-232.4 — Package-Scoped & Opt-In All-Features Metadata Isolation (`Claim: Accepted | Implementing`)
- **WHEN** the caller passes repeatable `--package <PKG>` / `-p <PKG>` or opt-in `--all-features`,
- **THEN** `rustc` THIR/MIR extraction **SHALL** be restricted to the requested package(s) / feature set,
- **AND** `v2_index_metadata` **SHALL** key rows by `(features_csv, indexed_packages_csv)` and record `cbm_project_name`, `ra_lsif_status`, `ra_diagnostics_status`, `ra_features_scope = "default_only"`, and `manifest_mtime_ns`.
- **Failure / Negative case:** Indexing `-p pkg_a` followed by `-p pkg_b` on the same `file_stamp` with default features **SHALL** retain distinct metadata rows without overwriting each other; `--all-features` **SHALL** remain strictly opt-in (never default).

### REQ-RUST-232.5 — Per-Repo Artifact Isolation & Multi-Repo Storage Contract (`Claim: Accepted | Implemented-Unverified`)
- **WHEN** `parseltongue index` or `reindex` runs on one or more repositories on the same machine,
- **THEN** each repository **SHALL** persist its DuckDB graph at `<DIR>/.parseltongue/graph.duckdb` with an auto-written `<DIR>/.parseltongue/.gitignore` containing `*`,
- **AND** `rustc` THIR/MIR build artifacts **SHALL** be isolated outside the repo at `/tmp/parseltongue-target-<canonical-path-hash>` (overridable via `PARSELTONGUE_TARGET_DIR`),
- **AND** CBM's central store (`~/.cache/codebase-memory-mcp/`) **SHALL** be referenced via `v2_index_metadata.cbm_project_name`.
- **Failure / Negative case:** Indexing two distinct repos sequentially or concurrently **SHALL NOT** overwrite each other's DuckDB or Cargo target directories; if `<DIR>/.parseltongue/` is not writable, the CLI **SHALL** exit non-zero with a typed I/O error naming the path.

### REQ-RUST-233.1 — 4-Command Primary CLI Surface & Backward-Compatible Aliases (`Claim: Accepted | Implemented-Unverified`)
- **WHEN** an agent reads `parseltongue --help` or `parseltongue sop`,
- **THEN** the primary documented workflow **SHALL** present 4 commands (`index`/`reindex`, `inspect`, `sql`, `cbm`, plus `schema` and `sop`),
- **AND** legacy `lookup` and `impls` subcommands **SHALL** continue to execute and pass existing v2.0.2/v2.0.3 tests.
- **Failure / Negative case:** Invoking an unknown subcommand **SHALL** exit non-zero and print usage naming the 4 primary commands.

### REQ-RUST-234.1 — Span-Resolved Materialized `v2_trait_impls` (Trait, Inherent & Macro-Expanded) (`Claim: Accepted | Pending`)
- **WHEN** `parseltongue index` or `reindex` materializes `v2_trait_impls`,
- **THEN** each row **SHALL** persist `(trait_name, impl_type, impl_kind, impl_header, file_path, line_start, line_end, overridden_methods_json, inherited_default_methods_json, default_methods_status, evidence_source)` where `impl_kind` is `'trait' | 'inherent' | 'macro_expanded'`,
- **AND** explicit workspace `impl Trait for Type` AND inherent `impl Type` blocks (discovered from RA LSIF references **and** directly from MIR `<impl at file:line>` source lines for `#[cfg(feature)]`-gated blocks hidden from default-feature RA) **SHALL** be cross-verified against `rustc` THIR/MIR edges by matching each edge `(file_path, line_start)` to its **narrowest enclosing `[line_start, line_end]`** impl span (upgrading `evidence_source` to `'rustc_thir_verified'` when verified, or keeping `'ra_lsif_source_scan'` when unverified),
- **AND** macro-generated `{impl#N}` THIR blocks whose span does not fall inside any literal `impl ... {` block **SHALL** be recorded with `impl_kind = 'macro_expanded'` and `evidence_source = 'rustc_thir_macro_impl'` at the macro call site (without invoking `cargo expand`).
- **Failure / Negative case:** On a broken repo where `rustc` fails, source-scanned impls **SHALL** stay `'ra_lsif_source_scan'` (never `'rustc_thir_verified'`).

### REQ-RUST-235.1 — Disambiguated Read-Only `parseltongue inspect <SYMBOL_OR_FILE>` Context Card (`Claim: Accepted | Implementing`)
- **WHEN** an agent runs `parseltongue inspect <SYMBOL_OR_FILE> [--file PATH] [--line N] [DIR]`,
- **THEN** it **SHALL** execute strictly read-only against `.parseltongue/graph.duckdb` within a provisional latency budget of `<= 50 ms` p95 (measured across 20 warm runs on Fixture 3 `mini-redis` on Linux x86_64) and return ONE bounded JSON context card containing:
  - `query`, `query_kind` (`"symbol"` | `"file"`), `freshness`, `features_indexed`, `available_features`, `cbm_project_name`, `ambiguous_candidates`, `truncated`,
  - `definitions` (exact `symbol_short` matches ranked ahead of substring matches, filtered by `--file`/`--line` when supplied),
  - `trait_impls` (`verified_impls` vs. `structural_impls`, covering both trait and inherent impls),
  - `calls` (`outgoing` + `incoming` joined by **both** symbol match AND **narrowest enclosing** `v2_trait_impls` `[line_start..=line_end]` span containment so `{impl#N}` and `<impl at file:line>` owners match `FastCodec::encode` and `FastCodec::new` without leaking into outer `mod` or `fn` blocks),
  - `mir_hazards` (`l2_status`, `implicit_try`, `drops_and_unwind`, `lock_guards_held`, `vtables`),
  - `cfg_status` (`workspace_files`, `inactive_regions`, `inactive_feature_hint`),
  - `diagnostics` (pinned `rustc` + `rust_analyzer` rows from `v2_diagnostics` for related files).
- **Failure / Negative case:** (1) On a broken repo with `rustc` errors, `mir_hazards.l2_status` **SHALL** be `"unavailable_or_partial_rustc_failed"`, unverified impls **SHALL** stay in `structural_impls`, and `rustc` errors **SHALL** appear in `diagnostics`. (2) If `query` matches zero symbols/files, it **SHALL** exit `0` with empty arrays (never panic). (3) If `.parseltongue/graph.duckdb` is missing, it **SHALL** exit non-zero with a clear message telling the caller to run `parseltongue index`.

### REQ-RUST-236.1 — CBM CLI Verb Guardrails (`Claim: Accepted | Implemented-Unverified`)
- **WHEN** a caller invokes `parseltongue cbm <TOOL> ...` without a test override env var,
- **THEN** the CLI **SHALL** allow all 12 real CBM `0.12.1` tools (`index_repository`, `list_projects`, `delete_project`, `index_status`, `get_architecture`, `search_graph`, `search_code`, `trace_path`, `get_code_snippet`, `query_graph`, `get_graph_schema`, `detect_changes`, `manage_adr`) plus `--help`/`-h`/`--version`/`-V`,
- **AND** reject unknown/hallucinated tool names with exit code `2` and an error naming valid verbs.
- **Failure / Negative case:** Empty `parseltongue cbm` with no arguments **SHALL** exit non-zero without spawning a broken subprocess.

### REQ-RUST-236.2 — 6-Stage Index Telemetry (`Claim: Accepted | Implementing`)
- **WHEN** `parseltongue index` or `reindex` completes (non-cooldown-skipped),
- **THEN** its JSON output **SHALL** include `stage_timings_ms` with all 6 non-negative integer fields: `rustc_ms`, `ra_lsif_ms`, `ra_diag_ms`, `cbm_ms`, `duckdb_write_ms`, and `total_ms`.
- **Failure / Negative case:** When a stage is skipped or disabled (e.g., `--skip-cbm` or RA timeout), its timing field **SHALL** still be present as `0` or its elapsed timeout ms (never omitted).

### REQ-RUST-237.1 — Repaired Self-Contained Fixtures 1, 2 & 3 (`Claim: Accepted | Pending`)
- **WHEN** the E2E suite runs against `test-fixtures/fixture-1`, `test-fixtures/fixture-2`, and `test-fixtures/fixture-3`,
- **THEN**:
  - **Fixture 1 (`itoa`):** Zero dangling symlinks; verifies `rustc_thir_macro_impl`, `no-panic` feature discovery, and 0-row `v2_diagnostics`.
  - **Fixture 2 (`codec-macro` + `codec-core`):** Verifies `Codec` overrides vs. inherited defaults, inherent `FastCodec::new`, `MutexGuard` `LiveGuardAtCall` + `?` under `--features audit`, `serde_bridge.rs` inactive-file detection under default vs. `--features serde_mode`, `--package`, 180s cooldown, and clean fresh-store `reindex`.
  - **Fixture 3 (`mini-redis`):** Preserves all 3,384 frozen parity edges plus `otel` feature manifest, `impl Drop for DbDropGuard`, and `inspect src/bin/server.rs`.
- **Failure / Negative case:** Any broken symlink or missing `Cargo.toml` in Fixtures 1–3 **SHALL** fail the E2E test suite immediately.

### REQ-RUST-238.1 — Fixed-Harness SWE-bench Verification Gate (`Claim: Accepted | Pending`)
- **WHEN** `REQ-RUST-230.1` through `REQ-RUST-237.1` are green,
- **THEN** all 4 compiler-only SWE-bench tasks (`bincode-217`, `bincode-475`, `clap-2529`, `bytes-361`) **SHALL** be re-run with `max_tokens >= 16384`, `finish_reason` logging, isolated `CARGO_TARGET_DIR`, and `300k` deep-work budget, with per-task outcomes logged in `docs/v204/journal.md`.

---

## 3. Rust Design (L1 / L2 / L3 + Traits)

```mermaid
flowchart TB
  subgraph L3_Entry["L3 Entry — parseltongue-cli-dispatcher-binary"]
    CLI["main.rs (index | reindex | inspect | sql | cbm | schema | sop)"]
  end
  subgraph L3_Adapter["L3 Adapters — parseltongue-v2-rustc-adapter"]
    COLLECT["rustc_thir_mir_collector.rs (THIR/MIR + cargo check JSON + cargo metadata)"]
    SCAN["workspace_fingerprint_scanner.rs (stamp, manifest mtime, 180s cooldown)"]
    STORE["indexed_adjacency_store.rs (unconditional 8-table + 3-view DuckDB)"]
    QUERY["readonly_sql_runner.rs (inspect card, span-resolved trait+inherent impls, CBM guardrail)"]
  end
  subgraph L1_Ports["L1 Core & Traits (zero DuckDB/process deps)"]
    TRAITS["parseltongue-table-store-traits (V2AdjacencyQueryPort, V2AdjacencyWritePort)"]
    TYPES["parseltongue-core-row-types (V2IndexMetadataRecord, V2WorkspaceFileRecord, V2TraitImplRecord, V2CooldownEvaluationResult)"]
  end
  CLI --> COLLECT
  CLI --> SCAN
  CLI --> STORE
  CLI --> QUERY
  STORE -.implements.-> TRAITS
  COLLECT --> TYPES
  SCAN --> TYPES
  STORE --> TYPES
  QUERY --> TYPES
  TRAITS --> TYPES
```

- **L1 Invariants (`parseltongue-core-row-types`, invalid-states-unrepresentable enums):**
  - `V2ImplKind` closed enum (`Trait`, `Inherent`, `MacroExpanded`) + `line_end: u32` on `V2TraitImplRecord`.
  - `V2WorkspaceFileRole` closed enum (`SrcTarget`, `TestBenchExample`, `BuildScript`) on `V2WorkspaceFileRecord`.
  - `V2IndexMetadataRecord` adds `ra_features_scope: String` (`"default_only"`), and store metadata map is keyed by `(String, String)` = `(features_csv, indexed_packages_csv)`.
- **L3 Adapter Boundaries:**
  - `main.rs`: when `is_reindex == true`, construct `V2IndexedAdjacencyStore::new()` directly (never call `load_indexed_dataset_snapshot` into RAM); when `is_reindex == false`, load existing snapshot for cooldown check / multi-feature carry-over and only call `drop_stale_feature_shards` **after** `targets_succeeded > 0`.
  - `readonly_sql_runner.rs`: `execute_unified_symbol_inspect` takes `file_filter: Option<&str>` and `line_hint: Option<u32>`, ranks exact `symbol_short` matches first, resolves compiler edges via symbol match **or** `(file_path, line_start..=line_end)` containment across `v2_trait_impls` (trait + inherent) and `v2_ra_symbols`, and emits `ambiguous_candidates` + `truncated`.
- **Error & Safety Discipline:** Library crates return typed `V2StoreQueryError` (`thiserror`); zero production `unsafe`, `unwrap()`, `expect()`, or `panic!()`.

---

## 4. Verification Matrix

Every clause maps to a check that names its `REQ-RUST-*` ID and **fails if the behavior is removed or reversed**.

| req_id | test_id | test_type | assertion | metric | status (rev `a4afc8a86`) |
|---|---|---|---|---|---|
| `REQ-RUST-230.1` | `test_create_unconditional_empty_tables` | integration | Empty DB returns 0 rows on all 8 tables + 3 views; fails if any table/view omitted | 0 `Catalog Error` | `verified (94c0fee42)` |
| `REQ-RUST-230.2` | `test_persist_unified_diagnostics_sources` + `test_persist_diagnostics_only_broken_build` | integration + E2E | `v2_diagnostics` holds `rustc` + RA; total-failure build still writes DB with `E0382`/`E0053` | `rustc_diagnostics_indexed >= 1` | `partial (E2E pending)` |
| `REQ-RUST-231.1` | `test_extract_features_and_files` + `test_populate_workspace_file_package_names` | integration | Non-empty `package_name` for every member `.rs` file + sorted `available_features` | 100% member files mapped | `stale (package_name fix pending)` |
| `REQ-RUST-231.2` | `test_exclude_active_and_test_files_inactive` | integration + E2E | Active `--features` file and `tests/*.rs` never appear in `inactive_code_files` | 0 false positives | `pending` |
| `REQ-RUST-232.1` | `test_enforce_cooldown_gate_policy` | integration | Skips inside 180s on `.rs` edit; bypasses on `Cargo.toml`, new feature, or `--force` | `<= 100 ms` provisional skip | `verified (94c0fee42)` |
| `REQ-RUST-232.2` | `test_reindex_uses_fresh_empty_store` | E2E | `reindex` after `--features serde` leaves zero `serde` rows in fresh DB | 0 leftover shard rows | `pending` |
| `REQ-RUST-232.3` | `test_drop_stale_shards_only_after_success` | integration | Stale shards dropped on `targets_succeeded > 0`; preserved as `prior-build` on failure | 0 stale mixed shards | `stale (ordering fix pending)` |
| `REQ-RUST-232.4` | `test_isolate_package_scoped_metadata_keys` | integration | `-p pkg_a` and `-p pkg_b` keep distinct `v2_index_metadata` rows | 2 distinct metadata rows | `pending` |
| `REQ-RUST-232.5` | `test_isolate_multi_repo_db_and_targets` | integration | Two temp repos get separate `.parseltongue/graph.duckdb` + `.gitignore` + target hashes | 0 cross-repo collisions | `pending` |
| `REQ-RUST-233.1` | `test_cli_primary_commands_and_legacy_aliases` | E2E | `inspect`, `sql`, `cbm`, `lookup`, `impls`, `sop` all exit 0 | exit code `0` | `verified (94c0fee42)` |
| `REQ-RUST-234.1` | `test_materialize_trait_inherent_macro_impls` | integration + E2E | Verifies `rustc_thir_verified` (trait+inherent via narrowest span), `rustc_thir_macro_impl`, and `ra_lsif_source_scan` | 100% provenance match | `red (v204_cli_and_fixtures_e2e)` |
| `REQ-RUST-235.1` | `test_inspect_span_join_and_disambiguation` | integration + E2E | `inspect FastCodec` returns `encode` MIR guard + `new` inherent call; `--file`/`--line` + `ambiguous_candidates` + `truncated` | `<= 50 ms` p95 provisional (20 runs) | `red (v204_cli_and_fixtures_e2e)` |
| `REQ-RUST-236.1` | `test_validate_cbm_tool_guardrails` | integration | 12 real CBM verbs pass; hallucinated verb exits `2` | exit code `2` on invalid | `verified (94c0fee42)` |
| `REQ-RUST-236.2` | `test_emit_six_stage_index_timings` | E2E | All 6 `stage_timings_ms` keys present and numeric | 6/6 timing keys | `pending` |
| `REQ-RUST-237.1` | `v204_cli_and_fixtures_e2e` + `fixture_3` parity | E2E | Fixtures 1, 2, 3 self-contained and all assertions green | 3,384 Fixture 3 parity edges | `red (Fixture 1–2 pending)` |
| `REQ-RUST-238.1` | 4-task SWE-bench harness run | eval | `bincode-217`, `bincode-475`, `clap-2529`, `bytes-361` logged with `max_tokens >= 16384` | 4/4 runs logged | `pending` |

---

## 5. Implementation Plan (Outside-In TDD: `STUB -> RED -> GREEN -> REFACTOR -> VERIFY`)

1. **Slice 1 (`REQ-RUST-234.1`, `REQ-RUST-235.1` — Span-Resolved Impls & `inspect` Disambiguation):** Add `line_end` + `impl_kind` to `V2TraitImplRecord`, implement trait + inherent + feature-gated MIR + macro `{impl#N}` materialization, add `--file`/`--line` + exact ranking + span-containment join + `ambiguous_candidates`/`truncated` to `inspect`.
2. **Slice 2 (`REQ-RUST-230.2`, `REQ-RUST-231.1`, `REQ-RUST-231.2`, `REQ-RUST-232.2`, `REQ-RUST-232.3`, `REQ-RUST-232.4`, `REQ-RUST-236.2` — Indexing, Fresh-Store `reindex` & Telemetry):** Populate `package_name` & `file_role`, fix `inactive_code_files`, key metadata by `(features_csv, indexed_packages_csv)`, make `reindex` use `V2IndexedAdjacencyStore::new()` directly, drop stale shards only after `targets_succeeded > 0`, persist diagnostics-only snapshots on total build failure, emit all 6 `stage_timings_ms`.
3. **Slice 3 (`REQ-RUST-237.1` — Fixtures 1, 2 & 3 E2E):** Cleanly commit self-contained Fixtures 1 & 2, extend Fixture 3 golden checks, run full `v204_cli_and_fixtures_e2e` + full workspace gates.
4. **Slice 4 (`REQ-RUST-238.1` — SWE-bench Verification):** Re-run the 4 compiler-only SWE-bench tasks with fixed harness and log results in `docs/v204/journal.md`.

---

## 6. Quality Gate Results

| gate | command | revision | result | skipped |
|---|---|---|---|---|
| Format | `cargo fmt --all -- --check` | `94c0fee42` | `PASS` (stale for Slice 1–3) | none |
| Lint | `cargo clippy --workspace --all-targets -- -D warnings` | `94c0fee42` | `PASS` (0 warnings; stale for Slice 1–3) | none |
| Workspace Tests | `cargo test --workspace` | `94c0fee42` | `PASS` (`70/70`; stale for Slice 1–3) | none |
| Fixture 1–2 E2E | `cargo test --test v204_cli_and_fixtures_e2e` | working tree | `FAIL (RED)` — drove Round 1 & 2 audit | none |
| Req-ID Traceability | `grep -o -E 'REQ-RUST-[0-9]+' docs/v204/a01-v204-executable-specs.md ...` | pending | `PENDING` (run after Slice 3) | — |

---

## 7. Open Questions (Resolved)

| # | question | owner | blocks | resolution |
|---|---|---|---|---|
| **OQ-1** | For macro-generated `{impl#N}` blocks (e.g., `itoa` `macro_rules!`), is tagging them `impl_kind = 'macro_expanded'` + `evidence_source = 'rustc_thir_macro_impl'` at the macro call site acceptable without invoking `cargo expand`? | User (`That`) | `REQ-RUST-234.1` | **Accepted** — tag as `rustc_thir_macro_impl` at macro call site (zero extra compiler passes). |
| **OQ-2** | Should the default isolated Cargo target dir stay `/tmp/parseltongue-target-<hash>` (fast tmpfs, wiped on reboot) or move to `~/.cache/parseltongue/targets/<hash>` (survives reboot, uses home disk)? | User (`That`) | `REQ-RUST-232.5` | **Accepted** — keep `/tmp/parseltongue-target-<hash>` with `PARSELTONGUE_TARGET_DIR` override. |

No open questions remain; packet promoted to `state: implementation_ready`.

---

## 8. Waivers

| clause | scope | owner | removal condition |
|---|---|---|---|
| `REQ-RUST-235.1` (`<= 50 ms` p95) & `REQ-RUST-232.1` (`<= 100 ms`) | Provisional latency ceilings prior to benchmark harness measurement | User (`That`) | Replace with measured 20-run p95 on Fixture 3 & Fixture 2 in Slice 3 verification log. |

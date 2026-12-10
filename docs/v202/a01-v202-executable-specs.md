# Parseltongue v2.0.2 Executable Specifications

**Status:** Spec Ready (pre-implementation)  
**Scope:** Incremental `v2.0.2` release addressing the 4 highest-leverage engineering gaps from `eval01`/`eval02` (`V202-01`, `V202-02`, `V202-03`, and snapshot freshness `V210-03`).  
**Skill Contract:** `rust-executable-specs-01`

---

## 1. Rust Work Mode

- **Component types:** Library (`parseltongue-core-row-types`, `parseltongue-table-store-traits`, `parseltongue-v2-rustc-adapter`) + CLI (`parseltongue-cli-dispatcher-binary`).
- **Active modes:** `Spec Mode` + `Delivery Mode` + `Reliability Mode`.
- **Note on SOP default:** Verified in `crates/parseltongue-cli-dispatcher-binary/src/main.rs:556` that `PARSELTONGUE_SOP` already defaults to short reference (`=full` is opt-in), so `V202-03` focuses on the pure-stdlib workspace stamp, `< 50 ms` unchanged-index reuse, and live `freshness` reporting.
- **Primary risks:**
  1. Silent coverage loss on `proc-macro` crates (`targets_discovered: 0` on `async-trait #227`).
  2. Noisy / unranked lookups returning unrelated functions (`clone` instead of `downcast_raw`, `serialize_bool` instead of `SizeChecker`).
  3. Redundant multi-second `rustc` re-indexing on unchanged workspaces.
  4. Stale `rustc_thir` rows appearing `current` after source edits or a failed rebuild.

---

## 2. Executable Requirements

### REQ-RUST-020.1 — `proc-macro` Target Discovery & Explicit Skip Diagnostics (`V202-01`)
- **WHEN** `discover_workspace_targets_detailed` inspects Cargo metadata for a workspace containing a crate target whose `kind` includes `"proc-macro"`,  
  **THEN** the collector **SHALL** include that target as an indexable library-style target compiled via `cargo rustc --lib`, preserve its Cargo target kind (`"proc-macro"`) in target metadata/label, and emit at least one source-located `rustc` edge row when the crate compiles cleanly.
- **WHEN** a workspace target is skipped (for example missing `required-features`, or non-indexed target kinds),  
  **THEN** `parseltongue index` **SHALL** populate `targets_skipped` with structured entries naming `<pkg>:<kind>:<name> (<reason>)` so callers can distinguish unsupported/skipped targets from compile failure or missing CLI.

### REQ-RUST-021.1 — Ranked Symbol + Span Lookup with Explicit Match Quality (`V202-02`)
- **WHEN** a caller invokes `parseltongue lookup <SYMBOL> [--file <PATH>] [--line <N>] [--limit <K>] [DIR]` against an indexed DuckDB snapshot,  
  **THEN** Parseltongue **SHALL** query `v2_edges` read-only offline and rank rows strictly in the following precedence order:
  1. `exact_symbol_span`: `owner_short == SYMBOL` or `target_short == SYMBOL` (or exact full path match) AND file matches `--file` (when provided) AND `--line` falls within `[line_start, line_end]` (or ordered by nearest line distance when `--line` is provided).
  2. `exact_symbol`: exact `owner_short` / `target_short` / full-path match in the requested file (or workspace if `--file` omitted).
  3. `file_only`: rows in the requested `--file` when no exact symbol match exists.
  4. `not_found`: zero matching rows.
- **WHEN** no exact symbol match exists for `<SYMBOL>`,  
  **THEN** the JSON response **SHALL** set `match_quality` to `"file_only"` (if file rows were returned as fallback) or `"not_found"` (if empty) and include a non-empty `diagnostic` string explaining that no direct compiler call edge matched `<SYMBOL>` (e.g. type-only symbol, inherited trait default without direct call site, or unindexed target), rather than presenting unrelated functions as an exact match.

### REQ-RUST-022.1 — Pure-Stdlib Workspace Stamp & Fast Unchanged-Index Reuse (`V202-03`)
- **WHEN** `parseltongue index [DIR] [--features ...] [--force]` runs against an existing DuckDB snapshot without `--force`,  
  **THEN** Parseltongue **SHALL** compute a deterministic pure-stdlib workspace fingerprint over `*.rs`, `Cargo.toml`, `Cargo.lock`, and `.cargo/config.toml` (skipping `target/`, `.git/`, and `.parseltongue/`) combining `(file_count, max_mtime_ns, total_bytes, features_csv, rustc_version)` without spawning `git` or `codebase-memory-mcp`.
- **WHEN** the computed fingerprint matches the persisted snapshot stamp for the requested feature set and `rustc` version AND the persisted snapshot `freshness == "current"`,  
  **THEN** `parseltongue index` **SHALL** skip re-running `cargo rustc` and `rust-analyzer`, return exit code `0`, emit `"reused": true` and `"freshness": "current"` in JSON stdout, and complete in **< 50 ms** on a warm local filesystem (tested on a small workspace).
- **WHEN** `--force` is passed OR any tracked file, feature flag, or `rustc` version changed,  
  **THEN** `parseltongue index` **SHALL** execute indexing normally, emit `"reused": false`, and persist the new fingerprint only on a non-empty successful or overlay-backed run.

### REQ-RUST-023.1 — Honest Snapshot Freshness Metadata Across Edits & Failed Rebuilds (`V210-03`)
- **WHEN** `parseltongue index` persists a DuckDB snapshot,  
  **THEN** it **SHALL** write a `v2_index_metadata` table storing `workspace_stamp`, `features_csv`, `rustc_version`, `git_rev` (nullable when not a git repo), `index_attempt_id`, `indexed_at_epoch_ms`, and `freshness` (`"current"`, `"stale"`, or `"unavailable"`).
- **WHEN** `parseltongue index` fails all targets and preserves a prior snapshot (`targets_prior_preserved > 0`, `targets_succeeded == 0`, `targets_ra_overlay == 0`),  
  **THEN** the persisted snapshot **SHALL** keep its prior `v2_edges` intact while marking the snapshot `freshness` as `"stale"` and returning exit code `1`.
- **WHEN** `parseltongue sql` or `parseltongue lookup` executes against a workspace directory `[DIR]`,  
  **THEN** it **SHALL** compare the live pure-stdlib workspace fingerprint against `v2_index_metadata` in **< 10 ms** (read-only, zero DB writes) and include `"freshness": "current" | "stale" | "unavailable"` in the JSON output envelope so agents never treat outdated compiler rows as current.

### REQ-RUST-024.1 — Zero Production Panic / Unsafe & Backward-Compatible Schema
- **WHEN** any `v2.0.2` code runs in production crates (`crates/*/src/**`),  
  **THEN** it **SHALL** introduce zero `unsafe`, `unwrap()`, `expect()`, or `panic!()` calls, keep all existing `v2_edges` and `v2_build_coverage` columns backward-compatible, and pass `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace`.

---

## 3. Rust Design (L1 / L2 / L3 + Traits)

### Layer Allocation

| Layer | Crate / Module | Responsibility | Allowed Dependencies |
|---|---|---|---|
| **L1 Core** | `parseltongue-core-row-types` | Typed newtypes & records: `WorkspaceFingerprintStamp`, `SnapshotFreshnessState` (`Current`, `Stale`, `Unavailable`), `LookupMatchQuality` (`ExactSymbolSpan`, `ExactSymbol`, `FileOnly`, `NotFound`), `V2IndexMetadataRecord`. | `serde` only (zero I/O, zero DuckDB) |
| **L2 Std / Ports** | `parseltongue-table-store-traits` | Pure trait seam `WorkspaceFingerprintProvider` (`compute_workspace_source_stamp`) for deterministic unit/mock testing without touching the OS clock, plus metadata accessor on `V2AdjacencyStorePort`. | L1 + `std` |
| **L2/L3 Adapter** | `parseltongue-v2-rustc-adapter` | 1. `rustc_thir_mir_collector.rs`: add `"proc-macro"` to lib discovery + structured skip reasons.<br>2. `workspace_fingerprint_scanner.rs`: pure-stdlib walker for `*.rs`/`Cargo.toml`/`Cargo.lock`/`.cargo/config.toml`.<br>3. `indexed_adjacency_store.rs`: persist & load `v2_index_metadata` alongside `v2_edges` and `v2_build_coverage`.<br>4. `readonly_sql_runner.rs`: `execute_ranked_symbol_lookup` implementing `REQ-RUST-021.1` + `read_snapshot_index_metadata`. | L1, L2, `duckdb`, `serde_json` |
| **L3 CLI** | `parseltongue-cli-dispatcher-binary` | Wire `--force` + unchanged-index short-circuit in `run_index_command`, add `parseltongue lookup` subcommand, and attach `freshness` to `sql` and `lookup` JSON envelopes. | L1, L2, L3 adapter |

### Key Public Types (L1 — Invalid States Unrepresentable)

```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotFreshnessState {
    Current,
    Stale,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LookupMatchQuality {
    ExactSymbolSpan,
    ExactSymbol,
    FileOnly,
    NotFound,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceFingerprintStamp {
    pub file_count: u64,
    pub max_mtime_ns: u128,
    pub total_bytes: u64,
    pub features_csv: String,
    pub rustc_version: String,
}
```

### Key Four-Word Function Names

- `compute_workspace_source_stamp(workspace_root, features, rustc_version) -> Result<WorkspaceFingerprintStamp, V2StoreQueryError>`
- `evaluate_snapshot_freshness_state(stored, live) -> SnapshotFreshnessState`
- `execute_ranked_symbol_lookup(db_path, request) -> Result<Value, V2StoreQueryError>`
- `read_snapshot_index_metadata(db_path) -> Result<Option<V2IndexMetadataRecord>, V2StoreQueryError>`

---

## 4. Verification & Quality Gates

### Requirement Traceability Matrix

| Req ID | Verification Type | Concrete Test Name(s) | Pass Condition |
|---|---|---|---|
| `REQ-RUST-020.1` | Integration + Live CLI E2E | `test_discover_procmacro_target_included`, `test_index_procmacro_crate_edges` | Temp `proc-macro = true` crate (and macro+consumer workspace) yields `targets_discovered >= 1`, exit `0`, `rustc` edges > 0, and explicit skip strings for skipped targets. |
| `REQ-RUST-021.1` | Unit + Integration + CLI E2E | `test_lookup_ranks_exact_span_first`, `test_lookup_labels_file_only_fallback`, `test_lookup_reports_not_found_diagnostic` | Exact symbol+line beats other symbols in same file; missing symbol returns `match_quality: "file_only"` or `"not_found"` with diagnostic. |
| `REQ-RUST-022.1` | Unit + Integration + Perf Gate | `test_index_reuses_unchanged_workspace_fast`, `test_index_force_rebuilds_unchanged_workspace`, `test_index_invalidates_on_file_edit` | Second `parseltongue index` returns `reused: true` in `< 50 ms`; editing a `.rs` file or passing `--force` returns `reused: false`. |
| `REQ-RUST-023.1` | Integration + CLI E2E | `test_sql_reports_current_then_stale`, `test_failed_rebuild_marks_preserved_stale` | `sql` and `lookup` report `freshness: "current"` right after index, flip to `"stale"` after editing a `.rs` file (read-only, zero DB write), and never report `"current"` after a failed rebuild. |
| `REQ-RUST-024.1` | Workspace Quality Gates | `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` | 0 formatting diffs, 0 clippy warnings, 100% tests green, backward-compatible `v2_edges` / `v2_build_coverage`. |

---

## 5. TDD Implementation Plan (STUB -> RED -> GREEN -> REFACTOR)

1. **STUB:** Add L1 types (`SnapshotFreshnessState`, `LookupMatchQuality`, `WorkspaceFingerprintStamp`, `V2IndexMetadataRecord`), L2 trait seam, and stubbed functions with `todo!()` so `cargo check --workspace` passes.
2. **RED:** Write failing tests covering `REQ-RUST-020.1` through `REQ-RUST-023.1` (including a real temp `proc-macro` crate, a ranked lookup fixture with `clone` + `downcast_raw` in the same file, a `< 50 ms` reuse test, and a live-edit staleness test). Confirm every new test fails for the right reason.
3. **GREEN:** Implement minimal code across `rustc_thir_mir_collector.rs`, `workspace_fingerprint_scanner.rs`, `indexed_adjacency_store.rs`, `readonly_sql_runner.rs`, and `main.rs` until all new and existing workspace tests pass.
4. **REFACTOR & VERIFY:** Clean up helpers, verify zero new `unsafe`/`unwrap`/`expect`/`panic` in production modules, run full quality gates (`fmt`, `clippy -D warnings`, `cargo test --workspace`), and record a TDD checkpoint journal under `docs/v202/journal/`.

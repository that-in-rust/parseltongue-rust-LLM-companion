# Parseltongue v2.0.3 Executable Specifications

**Status:** Rev 1 (`REQ-RUST-025.1`–`REQ-RUST-030.1`)
**Backlog:** `docs/v203/backlog.md` | **Test Plan:** `docs/v203/test-plan.md` | **Benchmark Best Practices:** `docs/v203/benchmark-best-practices.md`
**Deep-Work Principle:** Token efficiency is **not** a constraint for deep engineering work. All specifications optimize for **compiler/analyzer truthfulness, semantic completeness, and explicit provenance**.

---

## 1. Rust Work Mode

- **Component Type:** Rust CLI + DuckDB graph storage adapter + external `rustc` / `rust-analyzer` subprocess collector (`parseltongue-core-row-types`, `parseltongue-table-store-traits`, `parseltongue-v2-rustc-adapter`, `parseltongue-cli-dispatcher-binary`).
- **Active Modes:** `Spec Mode` + `Delivery Mode` + `Reliability Mode`.
- **Primary Risk Surface:** Incomplete trait/type/reference/diagnostic extraction, subprocess failure handling (`rust-analyzer` missing/non-zero/malformed/slow output), DuckDB backward compatibility across optional tables, and benchmark validity across isolated offline Cargo builds.

---

## 2. Executable Requirements

### REQ-RUST-025.1 — Always-On Parallel `rust-analyzer lsif` Semantic Enrichment (`V203-01`) *(Implemented @ `f63aa0f9d`)*
- **WHEN** `parseltongue index [DIR]` executes on a clean or broken Rust workspace,
  **THEN** Parseltongue **SHALL** invoke `rust-analyzer lsif <workspace_root>` in parallel with `rustc` THIR/MIR extraction and CBM indexing, parse LSIF JSON-Lines vertices/edges (`document`, `range`, `contains`, `resultSet`, `next`, `hoverResult`, `moniker`, `definitionResult`, `referenceResult`, `item`), and persist:
  1. `v2_ra_symbols(symbol_id, symbol_short, module_path, symbol_kind, signature, def_file, def_line, ref_count, evidence_source)` with `evidence_source = "ra_lsif"`, and
  2. `v2_ra_references(symbol_id, symbol_short, symbol_kind, ref_kind, file_path, line_start, col_start, evidence_source)` with `evidence_source = "ra_lsif"` and 1-based `line_start`/`col_start`.
- **WHEN** `parseltongue lookup <SYMBOL> [--file <PATH>] [--line <N>] [--limit <K>] [DIR]` executes against a DuckDB snapshot containing `v2_ra_symbols` and `v2_ra_references`,
  **THEN** the JSON response **SHALL** include `semantic_symbols` and `semantic_references` matched by exact short name, exact `symbol_id`, or qualified-name suffix (e.g. `serde::Serializer` matching `serde_core::ser::Serializer`), filtered by suffix-normalized `--file` and ordered by nearest `|line_start - req_line|` when `--line` is provided.
- **WHEN** `rust-analyzer` is unavailable or returns a non-zero exit status,
  **THEN** `parseltongue index` **SHALL NOT** panic or corrupt `v2_edges`; it **SHALL** report `ra_symbols_indexed: 0`, `ra_references_indexed: 0`, and surface a typed diagnostic without failing clean `rustc` indexing.

### REQ-RUST-026.1 — Deep Multi-Table Agent SOP (`V203-02`) *(Implemented @ `f63aa0f9d`)*
- **WHEN** `docs/parseltongue-sop/SOP.md` (and embedded `parseltongue sop`) is generated or updated,
  **THEN** it **SHALL** document complete schemas, provenance semantics, and copy-pasteable DuckDB SQL recipes for every persisted graph table (`v2_edges`, `v2_ra_symbols`, `v2_ra_references`, `v2_build_coverage`, `v2_index_metadata`, plus `v2_ra_diagnostics` / `v2_ra_unresolved_references` once `REQ-RUST-027.1` lands), covering trait-impl/reference discovery, `#[cfg]` feature diffs, Level 2 MIR `?`/`Drop`/unwind analysis, and broken-code fallback honesty.
- **WHEN** editing `SOP.md`,
  **THEN** authors **SHALL NOT** strip schema definitions or diagnostic SQL recipes to reduce token count.

### REQ-RUST-027.1 — Persistent `rust-analyzer diagnostics` & `unresolved-references` Tables (`V203-03`) *(Planned)*
- **WHEN** `parseltongue index [DIR]` runs with `rust-analyzer` available,
  **THEN** Parseltongue **SHALL** run `rust-analyzer diagnostics <workspace_root>` and `rust-analyzer unresolved-references <workspace_root>` (bounded by a configurable per-command timeout, default `60 s`) and persist normalized rows into two new optional DuckDB tables:
  1. `v2_ra_diagnostics(file_path, line_start, col_start, severity, code, message, evidence_source)` with `evidence_source = "ra_diagnostics"`, and
  2. `v2_ra_unresolved_references(file_path, line_start, col_start, symbol_text, context_line, evidence_source)` with `evidence_source = "ra_unresolved"`.
- **WHEN** `parseltongue index` completes,
  **THEN** its JSON output **SHALL** report `ra_diagnostics_indexed` and `ra_unresolved_indexed` counts, and `V2IndexedAdjacencyStore::load_indexed_dataset_snapshot` **SHALL** tolerate legacy snapshots that lack these tables (returning empty vectors, never failing load).
- **WHEN** a workspace is broken (failed `rustc` build),
  **THEN** `v2_ra_diagnostics` and `v2_ra_unresolved_references` **SHALL** still be persisted alongside Level 1 overlay edges while keeping Level 2 control-flow facts explicitly `unavailable`.

### REQ-RUST-028.1 — Trait-Impl & Overridden-vs-Inherited Method Audit (`V203-03`) *(Planned)*
- **WHEN** a caller invokes `parseltongue impls <TRAIT_OR_TYPE> [--file <PATH>] [DIR]` against an indexed DuckDB snapshot,
  **THEN** Parseltongue **SHALL** query the persisted `v2_ra_symbols`, `v2_ra_references`, and `v2_edges` tables offline in **< 50 ms** (zero subprocesses) and return a JSON envelope containing:
  - `freshness` (`"current" | "stale" | "unavailable"`),
  - `trait_symbol` (resolved symbol metadata when found),
  - `implementations` (workspace-relative `file_path`, `line_start`, enclosing `impl` header / target type, `overridden_methods`, and `inherited_default_methods` when the trait's default methods are indexed), and
  - an explicit `diagnostic` when zero implementations match or when trait default methods could not be enumerated (external crate trait with unindexed body).

### REQ-RUST-029.1 — 4-Task Compiler-Only SWE-bench Verification Gate (`V203-04`) *(Planned)*
- **WHEN** evaluating `v2.0.3` against `user2f86/rustbench` (commit `25020a91`, parquet SHA-256 `70dbae34...6c3`),
  **THEN** the benchmark harness **SHALL** execute the 4 pinned compiler-only tasks in `docs/v203/test-plan.md` (`bincode-org__bincode-217`, `bincode-org__bincode-475`, `clap-rs__clap-2529`, `tokio-rs__bytes-361`) under `docs/v203/benchmark-best-practices.md`:
  - **12/12** grader controls green (unchanged base FAIL, docs-only FAIL, gold reference PASS) prior to LLM execution;
  - isolated per-attempt workdirs, preserved `RUSTUP_HOME`/`CARGO_HOME`, offline `cargo test --offline --locked`;
  - per-turn `trace.jsonl` logging `match_quality`, `freshness`, `ra_symbols_indexed`, and failure taxonomy tags;
  - Arm C achieves **33/33** on `bincode-org__bincode-217` and **zero** `TOOL_CRASH` or silent stale-as-current defects across all 4 tasks.

### REQ-RUST-030.1 — Zero Production Panic/Unsafe, Flake Fix & Backward-Compatible Release (`V203-05`) *(Planned)*
- **WHEN** any `v2.0.3` code runs in production crates (`crates/*/src/**`),
  **THEN** it **SHALL** contain zero new `unsafe`, `unwrap()`, `expect()`, or `panic!()` calls, keep `v2_edges`, `v2_build_coverage`, and `v2_index_metadata` schemas 100% backward-compatible, resolve the `d02_broken_overlay_checks` debug timing flake (`test_query_overlay_edges_offline`), and pass `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace`.

---

## 3. Rust Design (L1 / L2 / L3 + Traits)

### Layer Allocation

| Layer | Crate / Module | Responsibility | Allowed Dependencies |
|---|---|---|---|
| **L1 Core** | `parseltongue-core-row-types` | Pure data records & enums: `V2RaSymbolRecord`, `V2RaReferenceRecord`, `V2RaSemanticEnrichment` *(shipped)*; plus `V2RaDiagnosticRecord`, `V2RaDiagnosticSeverity`, `V2RaUnresolvedRefRecord`, `V2TraitImplAuditRecord` *(planned)*. | `serde` only (zero I/O, zero DuckDB) |
| **L2 Std / Ports** | `parseltongue-table-store-traits` | Pure trait seams for testability/DI: `RaSemanticEnrichmentPort` (allowing unit tests to inject synthetic LSIF/diagnostics/unresolved fixtures without spawning `rust-analyzer`). | L1 + `std` |
| **L2/L3 Adapter** | `parseltongue-v2-rustc-adapter` | 1. `rust_analyzer_overlay.rs`: LSIF parser *(shipped)* + bounded-timeout `diagnostics` / `unresolved-references` parsers *(planned)*.<br>2. `indexed_adjacency_store.rs`: DuckDB persistence & backward-compatible optional-table loading for `v2_ra_symbols`, `v2_ra_references`, `v2_ra_diagnostics`, `v2_ra_unresolved_references`.<br>3. `readonly_sql_runner.rs`: `execute_ranked_symbol_lookup` *(shipped)* + `execute_trait_impl_audit` *(planned)*. | L1, L2, `duckdb`, `serde_json` |
| **L3 CLI** | `parseltongue-cli-dispatcher-binary` | Parallel `std::thread::scope` orchestration of `rustc` + `rust-analyzer` + CBM in `run_index_command`, `parseltongue lookup`, new `parseltongue impls` subcommand, and deep `SOP.md` embedding. | L1, L2, L3 adapter |

### Key Planned L1 Types (Invalid States Unrepresentable)

```rust
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum V2RaDiagnosticSeverity {
    Error,
    Warning,
    WeakWarning,
    Hint,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct V2RaDiagnosticRecord {
    pub file_path: String,
    pub line_start: u32,
    pub col_start: u32,
    pub severity: V2RaDiagnosticSeverity,
    pub code: String,
    pub message: String,
    pub evidence_source: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct V2RaUnresolvedRefRecord {
    pub file_path: String,
    pub line_start: u32,
    pub col_start: u32,
    pub symbol_text: String,
    pub context_line: String,
    pub evidence_source: String,
}
```

### Key Four-Word Function Names

- `parse_lsif_semantic_enrichment(lsif_stdout, workspace_root)` *(shipped)*
- `extract_workspace_semantic_enrichment(workspace_root)` *(shipped)*
- `parse_ra_diagnostics_output(stdout, workspace_root)` *(planned)*
- `parse_ra_unresolved_references(stdout, workspace_root)` *(planned)*
- `execute_trait_impl_audit(db_path, trait_or_type, file_filter)` *(planned)*

---

## 4. Verification Matrix

| req_id | test_id | test_type | assertion | metric |
|---|---|---|---|---|
| `REQ-RUST-025.1` | `test_parse_lsif_extracts_trait_refs`, `test_store_roundtrips_ra_semantic_tables`, `test_lookup_returns_ra_trait_references`, `test_index_enriches_clean_crate_symbols` | Unit + Integration + Live `rust-analyzer` | LSIF trait symbols/refs persist to DuckDB and `lookup serde::Serializer` returns both `src/ser/mod.rs:34` & `:227` | 5/5 PASS; `bincode` index `5.46 s` |
| `REQ-RUST-026.1` | `test_sop_documents_all_five_tables` (expand to 7 tables on `027.1`) | Integration | `docs/parseltongue-sop/SOP.md` documents all persisted tables + SQL recipes + provenance rules | 100% table coverage |
| `REQ-RUST-027.1` | `test_parse_ra_diagnostics_warning`, `test_parse_ra_unresolved_symbol`, `test_store_roundtrips_ra_diagnostics`, `test_legacy_snapshot_loads_cleanly` | Unit + Integration + Live `rust-analyzer` | Diagnostics & unresolved refs persist cleanly; legacy snapshots without new tables load with 0 errors | Exit `0`, timeout `<= 60 s` |
| `REQ-RUST-028.1` | `test_impls_lists_all_implementors`, `test_impls_marks_overridden_vs_inherited`, `test_cli_impls_offline_fast` | Unit + CLI E2E + Perf Gate | `parseltongue impls` returns all implementors + override/inherit split + `freshness` with zero subprocesses | `< 50 ms` offline query |
| `REQ-RUST-029.1` | `docs/v203/test-plan.md` 4-task × 3-arm SWE-bench campaign | Live Held-Out SWE-bench | 12/12 controls green; Arm C `bincode #217` = 33/33; zero `TOOL_CRASH` / stale falsehoods in `trace.jsonl` | 12/12 controls; 4/4 Arm C tracked |
| `REQ-RUST-030.1` | `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` | Workspace Quality Gates | 0 format diffs, 0 clippy warnings, 0 production `unsafe`/`unwrap`/`expect`/`panic`, `d02_broken_overlay_checks` green | 100% workspace tests PASS |

---

## 5. Implementation Plan (STUB → RED → GREEN → REFACTOR)

1. **Completed (`f63aa0f9d`):** `REQ-RUST-025.1` (always-on `rust-analyzer lsif` + `v2_ra_symbols`/`v2_ra_references` + `lookup` semantic fields) and `REQ-RUST-026.1` (deep 5-table `SOP.md`).
2. **Next — `REQ-RUST-027.1` (`v2_ra_diagnostics` + `v2_ra_unresolved_references`):**
   - **STUB:** Add L1 records in `parseltongue-core-row-types`, store vectors/tables in `V2IndexedAdjacencyStore`, and `todo!()` parsers in `rust_analyzer_overlay.rs`.
   - **RED:** Add 4 failing tests in `v203_ra_diagnostics_checks.rs` (synthetic warning diagnostic, synthetic unresolved ref, DuckDB round-trip + legacy DB compatibility, live mini-crate with unused variable + unresolved ident).
   - **GREEN:** Implement bounded-timeout runners, parsers, DuckDB persistence, `index` JSON counts, and SOP schema additions.
   - **REFACTOR:** Extract shared `rust-analyzer` bounded-subprocess helper; run `fmt` + `clippy -D warnings` + tests.
3. **Next — `REQ-RUST-028.1` (`parseltongue impls`):**
   - **STUB → RED → GREEN → REFACTOR:** Add `execute_trait_impl_audit` in `readonly_sql_runner.rs` + `impls` CLI subcommand + `< 50 ms` perf test.
4. **Next — `REQ-RUST-030.1` & `REQ-RUST-029.1`:**
   - Fix `d02_broken_overlay_checks` debug timing flake (`V210-08`), pass full `cargo test --workspace`, then run the 12 controls + 4-task × 3-arm `rustbench` campaign per `docs/v203/test-plan.md` and `docs/v203/benchmark-best-practices.md`.

---

## 6. Quality Gate Results (Current Baseline @ `f63aa0f9d`)

- `cargo fmt --all -- --check`: **PASS**
- `cargo clippy --workspace --all-targets -- -D warnings`: **PASS** (0 warnings)
- `v203_ra_enrichment_checks`: **5/5 PASS**
- `v202_spec_checks`: **9/9 PASS**
- `v202_cli_e2e`: **5/5 PASS**
- Pending gates for remaining `v2.0.3` items: `REQ-RUST-027.1`, `REQ-RUST-028.1`, `REQ-RUST-029.1`, `REQ-RUST-030.1`.

---

## 7. Open Questions

1. **`REQ-RUST-027.1` timeout & opt-out:** Should `rust-analyzer diagnostics` / `unresolved-references` default to a `60 s` per-command timeout (skipping gracefully on timeout so huge workspaces like `bevy` never stall `index`), or also expose `--ra-timeout-secs` on `parseltongue index`?
2. **`REQ-RUST-028.1` external-crate trait defaults:** For external traits (like `serde::Serializer`), `rust-analyzer lsif` already gives every implementor site (`Serializer`, `SizeChecker`) and hover signature, while enumerating *external* trait default methods requires reading the cargo-registry source. Should `v2.0.3` ship workspace-trait default auditing first and mark external-crate default lists as `external_trait_defaults_not_enumerated`?

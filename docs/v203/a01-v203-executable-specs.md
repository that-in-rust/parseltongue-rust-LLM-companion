# Parseltongue v2.0.3 Executable Specifications (Rev 2 — Rubber-Duck Hardened)

**Status:** Rev 2 (`REQ-RUST-025.2`–`REQ-RUST-030.2`)
**Backlog:** `docs/v203/backlog.md` | **Test Plan:** `docs/v203/test-plan.md` | **Benchmark Best Practices:** `docs/v203/benchmark-best-practices.md`
**Deep-Work Principle:** Token efficiency is **not** a constraint for deep engineering work. All specifications optimize for **compiler/analyzer truthfulness, semantic completeness, and explicit provenance**.

### Architectural Fixes Caught During Rubber-Duck Audit (Rev 1 → Rev 2)
1. **Dropped `rust-analyzer unresolved-references` subprocess (`REQ-RUST-027.2`):** Live testing on `bincode` proved `rust-analyzer 1.100.0 unresolved-references` panics internally (`Try to use attached db, but not db is attached` in `hir-ty/src/next_solver/interner.rs:2487`). Replace it with `rust-analyzer diagnostics` (runs cleanly in `4.2 s` on `bincode`, emits `RustcHardError`, `RaLint`, `Clippy`, and `#[cfg]` `inactive_code` blocks), strictly non-fatal & bounded by a `60 s` polling timeout (zero new crates).
2. **Multi-line `rust-analyzer diagnostics` record parsing + 1-based span normalization (`REQ-RUST-027.2`):** Live output emits multi-line blocks (`at crate <c>, file <p>: <Sev> <Code> from LineCol { line: 0-based, col: 0-based } to LineCol { ... }: <msg>\n<continuation>`). Parser must group continuation lines, convert 0-based `LineCol` → 1-based `line_start`/`line_end`/`col_start`, and persist `crate_name` so `#[cfg]` `inactive_code` rows can be either queried directly or filtered out cleanly.
3. **Parallel `lsif` + `diagnostics` + explicit feature-scope provenance (`REQ-RUST-025.2` / `027.2`):** Run `rust-analyzer lsif` and `rust-analyzer diagnostics` on separate scoped threads concurrently with `cargo rustc` so wall time is `max(rustc, lsif, diagnostics)` instead of their sum. Explicitly record in `SOP.md` and index metadata that `v2_ra_*` tables reflect workspace default features while `v2_edges` is per-`--features`.
4. **Source-context classification in `parseltongue impls` (`REQ-RUST-028.2`):** Raw `v2_ra_references` includes `use Trait;`, `where T: Trait`, and `fn f<T: Trait>()`, not just `impl Trait for Type`. `execute_trait_impl_audit` must read only the matched workspace files offline (`< 50 ms`), classify each reference (`impl_block`, `trait_bound`, `use_import`, `other_ref`), extract the `impl ... for <Target>` header + `fn` items for `overridden_methods`, and label external-crate traits explicitly as `external_trait_defaults_not_enumerated`.
5. **Debug vs. release timing budget in `d02_broken_overlay_checks` (`REQ-RUST-030.2`):** `test_query_overlay_edges_offline` opens a cold debug-compiled DuckDB handle (~67 ms debug vs < 15 ms release); gate `< 50 ms` on release builds and `< 250 ms` under `cfg!(debug_assertions)`.

---

## 1. Rust Work Mode

- **Component Type:** Rust CLI + DuckDB graph storage adapter + external `rustc` / `rust-analyzer` subprocess collector (`parseltongue-core-row-types`, `parseltongue-table-store-traits`, `parseltongue-v2-rustc-adapter`, `parseltongue-cli-dispatcher-binary`).
- **Active Modes:** `Spec Mode` + `Delivery Mode` + `Reliability Mode`.
- **Primary Risk Surface:** Upstream `rust-analyzer` CLI instability/panics, multi-line diagnostic parsing, false-positive `impl` classification from `use`/`where` references, DuckDB backward compatibility across optional tables, and benchmark validity across isolated offline Cargo builds.

---

## 2. Executable Requirements

### REQ-RUST-025.2 — Always-On Parallel `rust-analyzer lsif` Semantic Enrichment (`V203-01`) *(Implemented @ `f63aa0f9d`)*
- **WHEN** `parseltongue index [DIR]` executes on a clean or broken Rust workspace,
  **THEN** Parseltongue **SHALL** invoke `rust-analyzer lsif <workspace_root>` in parallel with `rustc` THIR/MIR extraction and CBM indexing, parse LSIF JSON-Lines vertices/edges, and persist:
  1. `v2_ra_symbols(symbol_id, symbol_short, module_path, symbol_kind, signature, def_file, def_line, ref_count, evidence_source)` with `evidence_source = "ra_lsif"`, and
  2. `v2_ra_references(symbol_id, symbol_short, symbol_kind, ref_kind, file_path, line_start, col_start, evidence_source)` with `evidence_source = "ra_lsif"` and 1-based `line_start`/`col_start`.
- **WHEN** `parseltongue lookup <SYMBOL> [--file <PATH>] [--line <N>] [--limit <K>] [DIR]` executes against a DuckDB snapshot containing `v2_ra_symbols` and `v2_ra_references`,
  **THEN** the JSON response **SHALL** include `semantic_symbols` and `semantic_references` matched by exact short name, exact `symbol_id`, or qualified-name suffix, filtered by suffix-normalized `--file` and ordered by nearest `|line_start - req_line|` when `--line` is provided.
- **WHEN** `rust-analyzer` is unavailable, panics, times out, or returns non-zero,
  **THEN** `parseltongue index` **SHALL NOT** panic or corrupt `v2_edges`; it **SHALL** report `ra_symbols_indexed: 0`, `ra_references_indexed: 0`, and preserve clean `rustc` indexing.
- **Feature-scope honesty:** `SOP.md` and index output **SHALL** note that `v2_ra_*` tables represent workspace default features (`rust-analyzer` CLI limitation), whereas `v2_edges` is exact per `--features`.

### REQ-RUST-026.2 — Deep Multi-Table Agent SOP (`V203-02`) *(Implemented @ `f63aa0f9d`, extended on `027.2`/`028.2`)*
- **WHEN** `docs/parseltongue-sop/SOP.md` (and embedded `parseltongue sop`) is updated,
  **THEN** it **SHALL** document complete schemas, provenance semantics, feature-scope caveats, and copy-pasteable DuckDB SQL recipes for every persisted table (`v2_edges`, `v2_ra_symbols`, `v2_ra_references`, `v2_ra_diagnostics`, `v2_build_coverage`, `v2_index_metadata`) and every CLI verb (`index`, `lookup`, `impls`, `sql`), including querying `RaLint("inactive_code", WeakWarning)` for `#[cfg]`-disabled blocks.
- **WHEN** editing `SOP.md`,
  **THEN** authors **SHALL NOT** strip schema definitions or diagnostic SQL recipes to reduce token count.

### REQ-RUST-027.2 — Persistent Bounded-Timeout `rust-analyzer diagnostics` Table (`V203-03`) *(Planned)*
- **WHEN** `parseltongue index [DIR] [--ra-timeout-secs <N>]` runs with `rust-analyzer` available,
  **THEN** Parseltongue **SHALL** run `rust-analyzer diagnostics <workspace_root>` on its own scoped thread concurrently with `rustc` and `rust-analyzer lsif`, bounded by `--ra-timeout-secs` (default `60 s`, implemented via pure-stdlib `Child::try_wait` polling + `kill`/`wait`, zero new crates), and **SHALL NOT** invoke the unstable `rust-analyzer unresolved-references` subcommand.
- **WHEN** `rust-analyzer diagnostics` emits output,
  **THEN** `parse_ra_diagnostics_output` **SHALL** parse multi-line diagnostic blocks starting with `at crate <crate>, file <abs_path>: <Severity> <Code> from LineCol { line: <l0>, col: <c0> } to LineCol { line: <l1>, col: <c1> }: <msg>`, attach continuation lines, strip `workspace_root` to workspace-relative `file_path`, convert 0-based `LineCol` to **1-based** `line_start`/`line_end`/`col_start`, and persist into:
  `v2_ra_diagnostics(crate_name, file_path, line_start, line_end, col_start, severity, code, message, evidence_source)` with `evidence_source = "ra_diagnostics"`.
- **WHEN** `parseltongue index` completes,
  **THEN** its JSON output **SHALL** report `ra_diagnostics_indexed` (and `ra_diagnostics_timed_out: bool` when timed out), and `V2IndexedAdjacencyStore::load_indexed_dataset_snapshot` **SHALL** tolerate legacy snapshots lacking `v2_ra_diagnostics` (returning an empty vector, never failing load).

### REQ-RUST-028.2 — Source-Classified `parseltongue impls` & Method Audit (`V203-03`) *(Planned)*
- **WHEN** a caller invokes `parseltongue impls <TRAIT_OR_TYPE> [--file <PATH>] [DIR]` against an indexed DuckDB snapshot,
  **THEN** `execute_trait_impl_audit` **SHALL** query `v2_ra_symbols` + `v2_ra_references` offline in **< 50 ms** (zero subprocesses), read only the matched workspace files from disk, and classify every reference into:
  - `implementations`: references whose enclosing statement starts with `impl` / `unsafe impl` before `{`, including `file_path`, `line_start`, normalized `impl_header` (e.g. `impl<W, O> serde::Serializer for &mut Serializer<W, O>`), `overridden_methods` (all `fn <name>` items inside the balanced `{ ... }` block), and `inherited_default_methods` (when the trait's `def_file` is inside the workspace and default `fn <name>(...) { ... }` bodies are parsed);
  - `other_references`: `trait_bound`, `use_import`, or `other_ref` sites (kept separate so `where` bounds and `use` lines never pollute `implementations`);
  - `freshness` (`"current" | "stale" | "unavailable"`) and explicit `default_methods_status` (`"enumerated" | "external_trait_defaults_not_enumerated" | "trait_definition_not_found"`).

### REQ-RUST-029.2 — 4-Task Compiler-Only SWE-bench Verification Gate (`V203-04`) *(Planned)*
- **WHEN** evaluating `v2.0.3` against `user2f86/rustbench` (commit `25020a91`, parquet SHA-256 `70dbae34...6c3`),
  **THEN** the benchmark harness **SHALL** execute the 4 pinned compiler-only tasks in `docs/v203/test-plan.md` (`bincode-org__bincode-217`, `bincode-org__bincode-475`, `clap-rs__clap-2529`, `tokio-rs__bytes-361`) under `docs/v203/benchmark-best-practices.md`:
  - **12/12** grader controls green (unchanged base FAIL, docs-only FAIL, gold reference PASS) prior to LLM execution;
  - isolated per-attempt workdirs, preserved `RUSTUP_HOME`/`CARGO_HOME`, offline `cargo test --offline --locked`;
  - per-turn `trace.jsonl` logging `match_quality`, `freshness`, `ra_symbols_indexed`, `ra_diagnostics_indexed`, and failure taxonomy tags;
  - Arm C achieves **33/33** on `bincode-org__bincode-217` and **zero** `TOOL_CRASH` or silent stale-as-current defects across all 4 tasks.

### REQ-RUST-030.2 — Zero Production Panic/Unsafe, Flake Fix & Backward-Compatible Release (`V203-05`) *(Planned)*
- **WHEN** any `v2.0.3` code runs in production crates (`crates/*/src/**`),
  **THEN** it **SHALL** contain zero new `unsafe`, `unwrap()`, `expect()`, or `panic!()` calls, keep `v2_edges`, `v2_build_coverage`, and `v2_index_metadata` schemas 100% backward-compatible, fix `d02_broken_overlay_checks::test_query_overlay_edges_offline` (`< 50 ms` release, `< 250 ms` debug under `cfg!(debug_assertions)`), and pass `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace`.

---

## 3. Rust Design (L1 / L2 / L3 + Traits)

### Layer Allocation

| Layer | Crate / Module | Responsibility | Allowed Dependencies |
|---|---|---|---|
| **L1 Core** | `parseltongue-core-row-types` | Pure data records & enums: `V2RaSymbolRecord`, `V2RaReferenceRecord`, `V2RaSemanticEnrichment` *(shipped)*; plus `V2RaDiagnosticRecord`, `V2RaDiagnosticSeverity`, `V2TraitRefKind` (`ImplBlock`, `TraitBound`, `UseImport`, `OtherRef`), `V2TraitImplEntry`, `V2DefaultMethodsStatus` *(planned)*. | `serde` only (zero I/O, zero DuckDB) |
| **L2 Std / Ports** | `parseltongue-table-store-traits` | Pure trait seam `RaSemanticEnrichmentPort` for DI/unit testing without spawning `rust-analyzer`. | L1 + `std` |
| **L2/L3 Adapter** | `parseltongue-v2-rustc-adapter` | 1. `rust_analyzer_overlay.rs`: LSIF parser *(shipped)* + pure-stdlib bounded-timeout subprocess runner + multi-line `parse_ra_diagnostics_output` *(planned)*.<br>2. `indexed_adjacency_store.rs`: DuckDB persistence & backward-compatible optional-table loading for `v2_ra_symbols`, `v2_ra_references`, `v2_ra_diagnostics`.<br>3. `readonly_sql_runner.rs`: `execute_ranked_symbol_lookup` *(shipped)* + source-classifying `execute_trait_impl_audit` *(planned)*. | L1, L2, `duckdb`, `serde_json` |
| **L3 CLI** | `parseltongue-cli-dispatcher-binary` | Parallel `std::thread::scope` running `rustc`, `rust-analyzer lsif`, `rust-analyzer diagnostics`, and CBM concurrently in `run_index_command` (`--ra-timeout-secs`), `parseltongue lookup`, new `parseltongue impls` subcommand, and updated deep `SOP.md`. | L1, L2, L3 adapter |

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
    pub crate_name: String,
    pub file_path: String,
    pub line_start: u32,
    pub line_end: u32,
    pub col_start: u32,
    pub severity: V2RaDiagnosticSeverity,
    pub code: String,
    pub message: String,
    pub evidence_source: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum V2TraitRefKind {
    ImplBlock,
    TraitBound,
    UseImport,
    OtherRef,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum V2DefaultMethodsStatus {
    Enumerated,
    ExternalTraitDefaultsNotEnumerated,
    TraitDefinitionNotFound,
}
```

### Key Four-Word Function Names

- `parse_lsif_semantic_enrichment(lsif_stdout, workspace_root)` *(shipped)*
- `extract_workspace_semantic_enrichment(workspace_root)` *(shipped)*
- `run_bounded_ra_subcommand(args, timeout)` *(planned)*
- `parse_ra_diagnostics_output(stdout, workspace_root)` *(planned)*
- `execute_trait_impl_audit(db_path, workspace_root, trait_or_type, file_filter)` *(planned)*

---

## 4. Verification Matrix

| req_id | test_id | test_type | assertion | metric |
|---|---|---|---|---|
| `REQ-RUST-025.2` | `test_parse_lsif_extracts_trait_refs`, `test_store_roundtrips_ra_semantic_tables`, `test_lookup_returns_ra_trait_references`, `test_index_enriches_clean_crate_symbols` | Unit + Integration + Live `rust-analyzer` | LSIF trait symbols/refs persist to DuckDB and `lookup serde::Serializer` returns both `src/ser/mod.rs:34` & `:227` | 5/5 PASS; `bincode` index `5.46 s` |
| `REQ-RUST-026.2` | `test_sop_documents_all_six_tables` | Integration | `docs/parseltongue-sop/SOP.md` documents all 6 persisted tables (`v2_edges`, `v2_ra_symbols`, `v2_ra_references`, `v2_ra_diagnostics`, `v2_build_coverage`, `v2_index_metadata`), `impls`, and feature-scope caveat | 100% table coverage |
| `REQ-RUST-027.2` | `test_parse_ra_diagnostics_multiline`, `test_store_roundtrips_ra_diagnostics`, `test_legacy_snapshot_loads_cleanly`, `test_index_persists_live_ra_diagnostics` | Unit + Integration + Live `rust-analyzer` | Multi-line diagnostics + 1-based spans parse & round-trip cleanly; legacy DBs load with 0 errors; bounded timeout kills hung subprocess | Exit `0`, timeout `<= 60 s` |
| `REQ-RUST-028.2` | `test_impls_filters_use_and_bounds`, `test_impls_extracts_overridden_and_inherited`, `test_impls_marks_external_trait_status`, `test_cli_impls_offline_fast` | Unit + CLI E2E + Perf Gate | `impls` separates `impl_block` from `use`/`where`, lists overridden vs inherited workspace defaults, and reports `external_trait_defaults_not_enumerated` for external traits | `< 50 ms` offline query |
| `REQ-RUST-029.2` | `docs/v203/test-plan.md` 4-task × 3-arm SWE-bench campaign | Live Held-Out SWE-bench | 12/12 controls green; Arm C `bincode #217` = 33/33; zero `TOOL_CRASH` / stale falsehoods in `trace.jsonl` | 12/12 controls; 4/4 Arm C tracked |
| `REQ-RUST-030.2` | `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` | Workspace Quality Gates | 0 format diffs, 0 clippy warnings, 0 production `unsafe`/`unwrap`/`expect`/`panic`, `d02_broken_overlay_checks` green | 100% workspace tests PASS |

---

## 5. Implementation Plan (STUB → RED → GREEN → REFACTOR)

1. **Completed (`f63aa0f9d`):** `REQ-RUST-025.2` (always-on `rust-analyzer lsif` + `v2_ra_symbols`/`v2_ra_references` + `lookup`) and initial `REQ-RUST-026.2` (`SOP.md`).
2. **Next — `REQ-RUST-027.2` (`v2_ra_diagnostics` + bounded-timeout runner):** STUB → RED (`v203_ra_diagnostics_checks.rs`) → GREEN → REFACTOR.
3. **Next — `REQ-RUST-028.2` (`parseltongue impls` with source classification & method audit):** STUB → RED (`v203_impls_checks.rs`) → GREEN → REFACTOR + update `SOP.md` to 6 tables.
4. **Next — `REQ-RUST-030.2` & `REQ-RUST-029.2`:** Fix `d02_broken_overlay_checks` timing budget, pass full `cargo test --workspace`, then run the 12 controls + 4-task × 3-arm `rustbench` campaign.

---

## 6. Quality Gate Results (Current Baseline @ `f63aa0f9d`)

- `cargo fmt --all -- --check`: **PASS**
- `cargo clippy --workspace --all-targets -- -D warnings`: **PASS** (0 warnings)
- `v203_ra_enrichment_checks`: **5/5 PASS**
- `v202_spec_checks`: **9/9 PASS**
- `v202_cli_e2e`: **5/5 PASS**

---

## 7. Open Questions

None — all 5 architectural ambiguities were resolved empirically against live `rust-analyzer 1.100.0` and `d02_broken_overlay_checks.rs`. Ready for STUB → RED → GREEN → REFACTOR implementation.

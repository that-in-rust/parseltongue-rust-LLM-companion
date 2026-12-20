# Parseltongue v2.0.9 agent query API and compiler-fact accuracy

Packet revision **1** · **review_ready** · All five requirements **Proposed**
Baseline `e6d43b149440f43a4c89a9ce3954a37232ec3b58` · [Backlog](./backlog.md) · Supersedes [v2.0.8 draft](../v208/a01-inspect-response-executable-specs.md) · Next action **approve CLI verb set, schema additions, and default test-target policy**.

## Rust Work Mode

**Spec + Architecture + Reliability** for the Rust 2024 workspace (`parseltongue-core-row-types`, `parseltongue-v2-rustc-adapter`, `parseltongue-cli-dispatcher-binary`). A coding agent using Parseltongue on any Rust crate — small or large — must get focused, size-bounded answers in one command without mid-JSON truncation, silent target blind spots, anonymous macro impls, or misleading hints.

This specification absorbs all four proposed requirements from [v2.0.8](../v208/a01-inspect-response-executable-specs.md) (`REQ-RUST-252.1`, `REQ-RUST-249.1`, `REQ-RUST-250.1`, `REQ-RUST-251.1`), incorporates the two-step `--file` correction, and expands scope to the CLI surface, target discovery, impl/symbol extraction, MIR classification, and diagnostics normalization.

## Executable Requirements

### REQ-RUST-253.1

**Provide focused agent query verbs and a hard-bounded JSON envelope.**

- **A. WHEN** an agent runs `parseltongue --help` or invokes a read-only query command, **THEN** the CLI **SHALL** expose and document focused single-section verbs backed by shared adapter query functions:
  - `def <SYMBOL> [--file PATH] [--include-deps] [--limit N]`
  - `callers <SYMBOL> [--file PATH] [--limit N]`
  - `callees <SYMBOL> [--file PATH] [--limit N]`
  - `impls <TRAIT_OR_TYPE> [--file PATH] [--limit N]`
  - `hazards <SYMBOL_OR_FILE> [--file PATH] [--kind try|drop|guard|vtable|slice] [--limit N]`
  - `cfg <SYMBOL_OR_FILE> [--file PATH]`
  - `diag [FILE] [--severity error|warning|weak_warning|hint] [--include-inactive] [--limit N]`
  - `refs <SYMBOL> [--file PATH] [--include-deps] [--limit N]`
  - `outline <FILE> [--limit N]` (symbols and line spans only; zero call edges)
  - Keep `lookup` as a compatibility alias for `def`.
- **B. WHEN** an agent runs `parseltongue inspect <SYMBOL_OR_FILE>`, **THEN** the CLI **SHALL** return a compact summary card with `--sections defs,impls,calls,hazards,cfg,diag`, `--limit N` (default `5` per section), `--max-bytes N` (default `8192`), `--workspace-only` (default `true`, overridden by `--include-deps`), and `--full`. File queries (`*.rs` or containing `/`) **SHALL** default to `outline` plus counts and diagnostics, omitting call edges unless `--sections calls` is passed. Omit `detail_label` when JSON `null` and `guard_types` when empty on call edges (preserving empty strings and populated values so restoring defaults reconstructs the original edge).
- **C. WHEN** any JSON query command serializes its response, **THEN** every capped list **SHALL** report `{total, returned, truncated}` with deterministic `ORDER BY file_path, line_start`, and the serializer **SHALL** enforce `--max-bytes` by trimming lowest-priority sections cleanly so stdout is always valid JSON and never truncated mid-object. `parseltongue sql` **SHALL** default to `--limit 50` (`--limit 0` for unbounded), report `{row_count, total_rows, truncated}`, and support `--format json|tsv`. `parseltongue schema` **SHALL** support `--json` and include views (`v2_call_edges`, `v2_callers`, `v2_mir_control_flow`) plus distinct enum values for diagnostics and impl kinds.
- **D. WHEN** a query command succeeds with non-empty data, **THEN** the CLI **SHALL** omit `example_queries`, `sop_reminder`, and `agent_sop` by default (emitting guidance only on `index`, empty results, errors, or when `--hints` is passed; `--no-hints` or `PARSELTONGUE_HINTS=0` suppresses guidance everywhere). Never emit `MyType` placeholder examples. Print the stderr `"Agent guide"` footer only on `--help` or non-zero exit.

### REQ-RUST-254.1

**Index and report target coverage honestly, resolve trait-method callers, and apply two-step `--file` scoping.**

- **A. WHEN** `discover_workspace_targets_detailed` inspects `cargo metadata`, **THEN** it **SHALL** classify every Cargo target kind (`Lib`, `ProcMacro`, `Bin`, `LibTest`, `Test`, `Bench`, `Example`) and record every discovered target in `v2_index_metadata.target_coverage_json` with `{package, kind, name, status, build_config}` where `status` is `indexed`, `skipped_not_requested`, `skipped_required_features`, or `failed`. No target kind may vanish silently.
- **B. WHEN** `parseltongue index` or `reindex` runs with `--tests` (or by default on a single-package workspace or when `--package` is specified), **THEN** the collector **SHALL** also index `LibTest` (`--lib --profile test`) and integration `Test` targets (`--test NAME --profile test`) under distinct `build_config` labels (`{feat}:{pkg}:lib-test`, `{feat}:{pkg}:test:{name}`), while `--all-targets` adds `Bench` targets. A test-target compile failure **SHALL** mark only that target `failed` without discarding the `lib` shard. Include target selection in the snapshot reuse key.
- **C. WHEN** `callers` or `inspect` returns incoming calls, **THEN** it **SHALL** execute separate per-bucket SQL queries (`incoming`, `outgoing`, MIR buckets) with deterministic `ORDER BY` instead of sharing one `LIMIT 120` across all relations. For a trait or type query, resolve its member method identities (e.g. `FromHex` → `FromHex::from_hex`) so fully-qualified trait calls (`decode -> FromHex::from_hex`) appear in `incoming`. Decide edge direction from the bucket query rather than `owner.contains(query)`. Include `incoming_coverage: {indexed_target_kinds, test_targets_indexed}` and, when `v2_ra_references` contains reference sites for the resolved symbol with no matching `v2_edges` call row at that `(file_path, line_start)`, return them in a separately labeled `unresolved_reference_sites` array (`evidence_source: "ra_lsif"`).
- **D. WHEN** `--file <path>` is passed to a symbol query (`def`, `callers`, `callees`, `impls`, `inspect`), **THEN** the adapter **SHALL** push the normalized path-component suffix predicate into SQL BEFORE `ORDER BY` and `LIMIT` when resolving definitions and impls. If at least one definition or impl matches in that file, treat `--file` as a definition disambiguator (`file_scope.mode = "definition"`) and fetch incoming callers by resolved compiler identity with NO caller-file restriction. Only when no definition matches **SHALL** `--file` fall back to edge-location filtering (`file_scope.mode = "edge_location"`), applied in SQL before the cap. Preserve the paired metamorphic invariants:
  - Scoped `new` definitions survive 100 higher-ranked `new` definitions in other files and respond to an added in-file definition (**2 → 2 → 3**).
  - Cross-file callers of `format_trace` survive narrowing to its definition file and adding a same-named function elsewhere, and respond to a new cross-file call (**1 → 1 → 1 → 2**).

### REQ-RUST-255.1

**Resolve macro impl identities, blanket bounds, symbol kinds, closure owners, and workspace origin.**

- **A. WHEN** `materialize_workspace_trait_impls` processes macro-expanded impls, **THEN** it **SHALL** stop skipping `$` impl headers and **SHALL** parse MIR `<impl at FILE:L1:C1: L2:C2>::method` header spans against cached source to extract `trait_name`, header `line_start..line_end`, and self-type template (e.g. `FromHex`, line 208, `[u8; $len]`), recording concrete self types where present in MIR labels/signatures. Store `impl_def_path` separately from `impl_type`. In `impls` and `inspect` default output, group identical macro expansions at the same `(trait_name, file_path, line_start)` into one entry with `expansion_count` and `sample_types` (preserving individual rows in SQL and `--full`).
- **B. WHEN** `parse_impl_header_parts` parses a generic or blanket impl (e.g. `impl<T: AsRef<[u8]>> ToHex for T`), **THEN** it **SHALL** retain `impl_generics`, `where_clause`, and `is_blanket` on `V2TraitImplRecord` and `v2_trait_impls` instead of discarding them, and surface `impl_type_bounds` in `impls` and `inspect`.
- **C. WHEN** `rust_analyzer_overlay` infers `symbol_kind` from LSIF hover markdown, **THEN** it **SHALL** select the signature line matching the moniker's target segment, emit `impl` for `::impl::` monikers without copying the self type's struct signature, emit `type_param` / `lifetime` / `enum_variant` instead of mislabeling them as `field` or `unknown`, and recognize `macro`, `extern crate`, `impl`, and `use`. In `split_mir_bodies`, split the `fn` header on `(` at bracket depth 0 before `{` so closure owners retain `{closure#N}` with zero trailing `::`.
- **D. WHEN** ingesting `v2_ra_symbols`, **THEN** each row **SHALL** store `origin` (`workspace` | `dependency` | `sysroot`) derived from `def_file` and workspace package names from `cargo metadata`. Queries with `--workspace-only` (default `true`) **SHALL** rank workspace definitions first and exclude `dependency`/`sysroot` rows with `def_file IS NULL` from `definitions` whenever a workspace match exists, reporting same-named externals in `external_name_collisions`.

### REQ-RUST-256.1

**Classify MIR hazards accurately and aggregate repeated expansions server-side.**

- **A. WHEN** `parse_mir_lifecycle_facts` encounters `PointerCoercion(Unsize)`, **THEN** it **SHALL** inspect the cast target type: emit `vtable_unsize` ONLY when the target contains `dyn `, and emit `slice_unsize` for `[T]` or `str` unsized coercions. Default `hazards` and `inspect` vtable buckets **SHALL** omit `slice_unsize` while keeping it queryable via SQL and `hazards --kind slice`.
- **B. WHEN** `parse_mir_lifecycle_facts` records `implicit_drop` or `unwind_cleanup`, **THEN** `split_mir_bodies` **SHALL** preserve the MIR `fn` signature line to seed argument local types and **SHALL** match nested-scope `let` declarations via `trim_start()`, labeling only genuine remaining misses as `unresolved_local` (never `unknown`). Classify each drop in `detail_label` as `guard` (`MutexGuard`, `RwLockReadGuard`, `RwLockWriteGuard`, `Ref<`, `RefMut<`, `*Guard`), `resource` (non-`std`/`alloc`/`core` user types, `File`, `TcpStream`, `JoinHandle`, channels), or `plain` (`Vec`, `String`, `Box`, primitives). Broaden `live_guard_at_call` to the same guard set. Default `hazards` and `inspect` **SHALL** display `guard` and `resource` drops individually and summarize `plain` drops as a count.
- **C. WHEN** `hazards` or `inspect` returns MIR rows, **THEN** it **SHALL** aggregate rows server-side by `(relation, file_path, line_start, normalized_target, drop_class)` — normalizing fixed array lengths (`[u8; 32]` → `[u8; N]`) and impl ordinals (`{impl#107}` → `{impl#*}`) — emitting one record per group with `{count, owner_count, sample_owners}` (max 3 owners) plus `totals` and `truncated`. On `hex` line 213, 159 `implicit_try` rows **SHALL** collapse to 1 row with `count: 159`.

### REQ-RUST-257.1

**Normalize diagnostics and require span-verified feature evidence for `cfg_status`.**

- **A. WHEN** `rust_analyzer_overlay` ingests diagnostics, **THEN** it **SHALL** parse `rust-analyzer` Debug code strings (e.g. `RaLint("inactive_code", WeakWarning)`) into clean `code` (`inactive_code`, `E0308`, `unused_variables`) and `code_source` (`ra_lint` | `rustc_error` | `rustc_lint` | `clippy` | `syntax_error`), plus integer `severity_rank` (`error=0`, `warning=1`, `weak_warning=2`, `hint=3`). Store empty/NULL `code` for codeless `rustc` diagnostics instead of repeating the severity word. Reject silent fallback to `Hint` for unrecognized severity labels by using an explicit `unknown` variant.
- **B. WHEN** `cfg` or `inspect` builds `cfg_status`, **THEN** each scoped `inactive_code` diagnostic **SHALL** appear once in `cfg_status.inactive_regions` with `{file_path, line_start, line_end, message, evidence_source}` and structured `{cfg_atom_kind, cfg_feature, cfg_polarity}` parsed from the diagnostic message, while non-inactive warnings and errors remain in full in `diagnostics`.
- **C. WHEN** deciding `inactive_feature_hint`, **THEN** the adapter **SHALL** emit a non-null hint ONLY if ALL hold: (1) snapshot is `current`, (2) the region covers the requested file or a matched definition's `def_line` (`line_start <= def_line <= line_end`), (3) `cfg_atom_kind == "feature"` with polarity `needs_enabled` (`is disabled` in RA message), (4) the feature is in `available_features`, (5) the feature is NOT in that package's expanded effective indexed feature set (persisted in snapshot metadata via `expand_effective_features`), and (6) no conflicting active build evidence exists for that symbol. Otherwise emit JSON `null` and zero `index --features` examples. Never infer a gate from `inactive_code_files`, feature ordering, or unrelated files.

## Rust Design (L1/L2/L3 + Traits)

- **L1 (`parseltongue-core-row-types`)**
  - Add `SemanticRelationKind::SliceUnsize` (`"slice_unsize"`), `V2RaDiagnosticSeverity::Unknown` + `severity_rank()`, and typed `RustcTargetKind` (`Lib`, `ProcMacro`, `Bin`, `LibTest`, `Test`, `Bench`, `Example`).
  - Extend `V2TraitImplRecord` with `impl_def_path`, `impl_generics`, `where_clause`, `is_blanket`; `V2RaSymbolRecord` with `origin`; `V2RaDiagnosticRecord` with `code_source`, `severity_rank`; `V2IndexMetadataRecord` with `target_coverage_json`, `effective_features_json`, `include_tests`.
  - Define pure L1 helpers for normalized target keys, drop significance classification, diagnostic code parsing, cfg-atom parsing, and byte-budgeted JSON envelope assembly.
- **L2 (`parseltongue-v2-rustc-adapter`)**
  - `rustc_thir_mir_collector.rs`: emit all target kinds with explicit skip/fail statuses; support `--lib --profile test` and `--test NAME --profile test` in `run_cargo_rustc_dump`; preserve `fn` signature line and bracket-depth-0 owner splitting in `split_mir_bodies`; classify `Unsize` by target type and drops by local type + significance class.
  - `rust_analyzer_overlay.rs`: fix hover kind inference, populate symbol `origin` from `cargo metadata` package names, and normalize diagnostic `code` / `code_source` / `severity_rank` at ingestion.
  - `indexed_adjacency_store.rs`: bump snapshot schema version (graceful reindex message on old DBs), update table DDL and positional appenders, and add `v2_mir_hazard_groups` view.
  - `readonly_sql_runner.rs`: split `execute_unified_symbol_inspect` into reusable per-section query functions (`execute_symbol_defs`, `execute_symbol_callers`, `execute_symbol_callees`, `execute_symbol_impls`, `execute_symbol_hazards`, `execute_file_outline`, `execute_cfg_status`, `execute_diagnostics_query`, `execute_symbol_refs`) sharing one two-step symbol resolver and evidence model.
- **L3 (`parseltongue-cli-dispatcher-binary`)**
  - `main.rs`: wire and document all focused verbs in `dispatch()` and `usage_text()`, add `--tests` / `--all-targets` to `index`/`reindex`, add `--sections`/`--limit`/`--max-bytes`/`--full`/`--include-deps` to `inspect`, add `--limit`/`--format` to `sql`, add `--json` to `schema`, enforce global byte budget in one JSON serializer, and make guidance hints conditional (`index`, empty, error, or `--hints`).
  - Update `docs/parseltongue-sop/SOP.md` and `.agents/skills/parseltongue-rust-navigation/SKILL.md` to match the new verbs and normalized diagnostic columns.
- **Trait seam**
  - Keep pure classification, parsing, aggregation, cfg-decision, and byte-budget trimming as pure L1 functions unit-tested without DuckDB or `rustc`. Exercise SQL queries and metamorphic invariants against `V2IndexedAdjacencyStore` snapshots in adapter tests, and full CLI contracts in binary E2E tests.

## Verification Matrix

| Requirement | Test | Level | Failing condition | Status |
| --- | --- | --- | --- | --- |
| REQ-RUST-253.1 A–B | `test_focused_cli_verbs_and_inspect_sections` | CLI E2E | Missing verb in `--help` or dispatch, file `inspect` dumps call edges by default, or empty call metadata keys survive | Pending |
| REQ-RUST-253.1 C–D | `test_enforce_json_byte_budget_and_hint_policy` | Unit + CLI | Stdout exceeds `--max-bytes` or breaks JSON, missing `{total, returned, truncated}`, `sql` unbounded by default, `MyType` appears, or hints repeat on non-empty query | Pending |
| REQ-RUST-254.1 A–B | `test_discover_and_index_test_targets_with_coverage` | Adapter + CLI | Test/bench target vanishes from `target_coverage`, `#[cfg(test)]` caller missing under `--tests`, or test failure drops lib shard | Pending |
| REQ-RUST-254.1 C | `test_resolve_trait_method_callers_and_ra_fallback` | Adapter | `decode -> FromHex::from_hex` crowded out by 163 `implicit_try` rows, wrong direction, missing `incoming_coverage`, or unmatched RA refs omitted | Pending |
| REQ-RUST-254.1 D | `test_scope_before_limits_and_preserve_cross_file_callers` | Adapter + CLI | Metamorphic `new` (**2 → 2 → 3**) or `format_trace` (**1 → 1 → 1 → 2**) fails, or `file_scope.mode` missing | Pending |
| REQ-RUST-255.1 A–B | `test_recover_macro_impls_and_blanket_bounds` | Adapter | Macro impl has empty `trait_name` or body line instead of header line, 159 rows ungrouped in default output, or `ToHex for T` loses `T: AsRef<[u8]>` | Pending |
| REQ-RUST-255.1 C–D | `test_fix_symbol_kinds_closure_owners_and_workspace_origin` | Unit + Adapter | Impl labeled `"struct"`, type param labeled `"field"`, owner ends in `::`, or `rustc_hex::FromHex` leaks into workspace `definitions` | Pending |
| REQ-RUST-256.1 A–C | `test_classify_unsize_drops_and_aggregate_mir_hazards` | Unit + Adapter | Array-to-slice labeled `vtable_unsize`, arg/scoped drop target `"unknown"`, `Vec`/`String` floods default drops, or 159 line-213 `implicit_try` rows fail to collapse to `count: 159` | Pending |
| REQ-RUST-257.1 A–C | `test_normalize_diagnostics_and_require_cfg_evidence` | Unit + Adapter | Raw `RaLint(...)` in `code`, active `FromHex` triggers feature hint, `is enabled` polarity suggests enabling, or unrelated feature/caller changes advice | Pending |
| REQ-RUST-253.1–257.1 | `test_replay_hex_and_tracing_regressions` | CLI E2E | `hex` `inspect src/lib.rs` or `inspect FromHex` exceeds 8 KB or truncates, `callers encode_to_slice` misses test callers under `--tests`, or `tracing` `new`/`format_trace` regress | Baseline only |

## Implementation Plan

1. **STUB** — Add L1 types (`RustcTargetKind`, `SliceUnsize`, `V2RaDiagnosticSeverity::Unknown`, new record fields), schema version bump, and pure L1 helpers for normalization, aggregation, cfg-atom parsing, and byte-budget serialization. Run `cargo check --workspace`.
2. **RED** — Write the failing unit, adapter, and CLI tests from the Verification Matrix (starting with the `hex`-shaped and `tracing`-shaped metamorphic fixtures so every GLM-4.7 failure is reproduced as a red test).
3. **GREEN (Slice 1 — Data accuracy)** — Implement target discovery + `--tests`, MIR signature/unsize/drop classification, RA hover kind + origin + diagnostic normalization, macro impl header recovery, and blanket impl bounds.
4. **GREEN (Slice 2 — Query engine & CLI verbs)** — Split `readonly_sql_runner.rs` into per-section functions with two-step `--file` resolution, trait-method caller expansion, MIR server-side aggregation, and evidence-backed `cfg_status`. Wire all focused verbs, `--max-bytes`, `sql` cap/TSV, `schema --json`, and conditional hints in `main.rs`.
5. **REFACTOR & VERIFY** — Update `docs/parseltongue-sop/SOP.md`, `.agents/skills/parseltongue-rust-navigation/SKILL.md`, and affected v2.0.4/v2.0.5 tests. Run all quality gates and re-run the GLM-4.7 `hex` evaluation to measure before/after score and payload sizes.

## Baseline Observations (Live Measurements)

Measured on `e6d43b149` (release binary) against `hex` 0.4.3 (686 lines) and cached `tracing-1045`:

| Command | Baseline | v2.0.9 Acceptance |
| --- | --- | --- |
| `hex`: `inspect src/lib.rs` | 59,499 B (truncated at 12 KB; 112 outgoing edges) | ≤ 8,192 B valid JSON; outline + counts, no call firehose |
| `hex`: `inspect FromHex` | 55,649 B (46,234 B MIR hazards; `incoming: []`; `rustc_hex::FromHex` mixed in) | ≤ 8,192 B valid JSON; `decode -> FromHex::from_hex` in `incoming`; 1 aggregated line-213 `implicit_try` (`count: 159`); `rustc_hex` isolated |
| `hex`: `callers encode_to_slice` | 0 rows in `v2_call_edges` (3 test callers invisible) | 3 callers indexed under `default:hex:lib-test` with `--tests`, plus `incoming_coverage` |
| `hex`: `impls FromHex` | 1 row (`Vec<u8>`); 159 array impls have `trait_name: ""`, `impl_type: "{impl#N}"`, line 213 | `Vec<u8>` + grouped macro impl (`trait_name: "FromHex"`, line 208, `[u8; $len]`, `expansion_count: 159`) |
| `tracing`: `def new --file tracing-log/src/log_tracer.rs` | 0 definitions (ranked 85th and 105th globally) | 2 definitions at lines 98 and 201 (**2 → 2 → 3**) |
| `tracing`: `callers format_trace --file tracing-log/src/lib.rs` | 0 callers (cross-file caller dropped) | 1 caller at `log_tracer.rs:188` (**1 → 1 → 1 → 2**) |

## Open Questions

1. **Default `--tests` policy:** Should `parseltongue index .` enable `--tests` by default on single-package workspaces (and `--package PKG`) while keeping it opt-in on multi-crate workspaces, or always opt-in?
2. **Hint policy vs v2.0.5/v2.0.8 tests:** Moving `example_queries` / `sop_reminder` to `index`, empty results, and errors (opt-in via `--hints` on normal queries) changes `v205_cli_and_skill_e2e.rs` and supersedes `REQ-RUST-251.1 A`. Confirm we want quiet-by-default query responses.
3. **Version number:** Should `Cargo.toml` bump to `2.0.9` or `2.1.0` when this ships (noting `docs/v210/backlog.md` is an older Dec 10 backlog)?

## Quality Gates (Pending Implementation)

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets --all-features -- --test-threads=2
cargo build --workspace --all-targets --all-features
```

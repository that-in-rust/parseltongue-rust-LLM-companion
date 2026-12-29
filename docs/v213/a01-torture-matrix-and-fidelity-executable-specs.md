# Parseltongue v2.1.3 Executable Specification — Torture-Matrix Hardening & Fidelity

**Packet Profile:** `standard`
**Version:** `2.1.3`
**Status:** Active
**Unchanged Baseline:** All v2.1.0 (`REQ-RUST-253.1..257.1`) and v2.1.2 (`REQ-RUST-258.1..260.1`) contracts, 145 existing workspace tests, JSON envelopes for existing fields, and `--full` raw-row fidelity MUST remain unchanged.

---

## Architecture Boundaries (L1 / L2 / L3)

| Layer | Crate / File | Responsibility (Idiomatic Functional Rust) |
|---|---|---|
| **L1 (Pure Core)** | `crates/parseltongue-core-row-types/src/v2-graph-row-records.rs` | Pure, allocation-minimal iterator/combinator functions: `extract_trait_from_callee_target`, `scan_source_for_all_cfgs` (`CfgGateSite`), `is_external_or_stdlib_target`, `extract_source_reexport_aliases` (`SourceAliasRecord`). Zero I/O, deterministic ordering. |
| **L2 (Query Adapter)** | `crates/parseltongue-v2-rustc-adapter/src/readonly_sql_runner.rs` | Wire L1 helpers into `execute_symbol_hazards`, `execute_symbol_inspect`, `execute_cfg_status_query`, `execute_file_outline`, `execute_symbol_callees`, `execute_symbol_defs`, and `V2QueryOptions { internal_only }`. |
| **L3 (CLI Dispatcher)** | `crates/parseltongue-cli-dispatcher-binary/src/main.rs` | Expose `--internal-only` on `callees` verb, update `focused_response_is_empty` so inactive `outline` files stay quiet without unrelated boilerplate. |

---

## Executable Requirements

### REQ-RUST-261.1 — Wrapper-to-Trait 1-Hop Hazard Resolution & Honest `l2_status`

- **Clause A (Pure L1 trait-target extraction):**
  WHEN `extract_trait_from_callee_target(target)` is given a MIR callee target string such as `<T as hex::FromHex>::from_hex` or `hex[fc23]::FromHex::from_hex`,
  THEN it SHALL return `Some("FromHex")` (stripping crate disambiguators and generics) via a pure functional parser with no side effects;
  AND for plain free functions or stdlib intrinsics with no trait qualification it SHALL return `None`.
- **Clause B (1-hop delegated hazards):**
  WHEN `execute_symbol_hazards` is called for a symbol whose direct MIR hazard rows are empty, AND that symbol has outgoing call edges to workspace functions or trait methods whose bodies have MIR hazard rows,
  THEN it SHALL collect those 1-hop callee hazards, populate `mir_hazards`, set `"hazard_scope": "delegated_1hop"`, and include `"delegated_from_callees"` listing the sorted callee targets whose hazards were aggregated.
- **Clause C (Direct hazards & honest `l2_status`):**
  WHEN a symbol has direct MIR hazard rows, `"hazard_scope"` SHALL be `"direct"` and `"delegated_from_callees"` SHALL be omitted.
  WHEN a symbol has neither direct nor 1-hop delegated MIR hazard rows, `"hazard_scope"` SHALL be `"none"`;
  AND `inspect`'s `"l2_status"` SHALL NOT report `"available"` when zero direct and zero delegated MIR rows exist for the queried symbol (it SHALL report `"no_mir_edges"` when the snapshot has L2 edges elsewhere but none for this symbol).

### REQ-RUST-262.1 — Complete Per-File `#[cfg]` Map & `outline` Honesty

- **Clause A (Pure L1 full `#[cfg]` scanner):**
  WHEN `scan_source_for_all_cfgs(source)` parses a Rust source file,
  THEN it SHALL return a deterministic, line-ordered `Vec<CfgGateSite>` covering EVERY `#[cfg(...)]` attribute in the file — including positive features (`feature = "std"`), negated features (`not(feature = "alloc")`), `test`, and target predicates (`target_pointer_width = "64"`), classifying each site's `gate_kind` (`"feature"` | `"test"` | `"target"` | `"other"`).
- **Clause B (Per-file active + inactive `cfg_gates`):**
  WHEN `execute_cfg_status_query` is called for a file or symbol (without `--feature`),
  THEN `cfg_status` SHALL include `"cfg_gates"` listing every `#[cfg(...)]` site in the queried file(s) with `"active_in_snapshot"` (`true`/`false` for feature gates evaluated against Cargo transitive features, `null` for unknown/target predicates), so active gates like `#[cfg(feature = "std")]` in `src/error.rs` are never hidden.
- **Clause C (`outline` honesty & quiet inactive files):**
  WHEN `execute_file_outline` is called on a file,
  THEN `counts` SHALL include `"hidden_inactive_diagnostics"` matching `diag`'s `hidden_inactive_count` for that file;
  AND when the file is in `inactive_code_files`, the response SHALL include `"file_active": false` and `"file_inactive_reason"`, and the CLI SHALL NOT treat it as an empty error-like response that dumps `sop_reminder`/`example_queries` boilerplate unless `--hints` is passed.

### REQ-RUST-263.1 — `callees --internal-only` & Renaming Re-Export / Type-Alias Resolution

- **Clause A (`callees --internal-only` with disclosure):**
  WHEN `execute_symbol_callees` is called with `opts.internal_only = true` (CLI flag `--internal-only`),
  THEN outgoing edges targeting Rust stdlib (`core::`, `alloc::`, `std::`, `proc_macro::`) or external crates not present in workspace packages SHALL be excluded,
  AND the response SHALL include `"internal_only": true` and `"filtered_external_count": N` so zero edges are hidden silently.
- **Clause B (Pure L1 re-export & type-alias extractor):**
  WHEN `extract_source_reexport_aliases(source)` parses a Rust source file,
  THEN it SHALL extract `pub use path::Orig as Alias;` and `pub type Alias = path::Orig;` declarations into deterministic `SourceAliasRecord` entries (`alias`, `target_path`, `target_short`, `alias_kind`, `line_start`).
- **Clause C (`defs` alias fallback):**
  WHEN `execute_symbol_defs` finds zero direct definitions for `query`, AND a workspace `.rs` file declares a renaming `pub use ... as <query>` or `pub type <query> = ...`,
  THEN `execute_symbol_defs` SHALL return `"aliases"` with the alias declaration(s) and resolve any matching workspace definitions of `target_short` into `"definitions"` (without mutating behavior when direct definitions already match).

---

## Verification Matrix

| Requirement | Clause | Automated Test | Metamorphic / Negative Check |
|---|---|---|---|
| `REQ-RUST-261.1` | A, B, C | `v213_torture_fidelity::test_hazards_delegates_1hop_wrapper_to_trait_and_honest_l2_status` | Adding unrelated fn with hazards does not pollute `decode`'s delegated hazards; truly hazard-free fn reports `hazard_scope: "none"` and `l2_status != "available"`. |
| `REQ-RUST-262.1` | A, B | `v213_torture_fidelity::test_cfg_file_lists_active_and_inactive_gates` | Active `#[cfg(feature = "std")]` and `#[cfg(target_pointer_width = "64")]` appear in `cfg_gates`; unrelated file gates do not leak into queried file. |
| `REQ-RUST-262.1` | C | `v213_torture_fidelity::test_outline_exposes_inactive_file_status_and_hidden_diag_count` + `v213_cli_e2e::test_cli_outline_inactive_file_stays_quiet` | Inactive file `outline` returns `file_active: false` and 0 `example_queries` without `--hints`. |
| `REQ-RUST-263.1` | A | `v213_torture_fidelity::test_callees_internal_only_filters_stdlib_and_discloses_count` + `v213_cli_e2e::test_cli_callees_internal_only_flag` | Default `callees` unchanged; `--internal-only` keeps workspace callees and reports exact `filtered_external_count`. |
| `REQ-RUST-263.1` | B, C | `v213_torture_fidelity::test_defs_resolves_renaming_pub_use_and_type_aliases` | Direct symbol hits unaffected; renamed `pub use Orig as Alias` resolves both `aliases` and underlying `Orig` definition. |

## Quality Gates

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets -- --test-threads=2
cargo build --release -p parseltongue-cli-dispatcher-binary
```

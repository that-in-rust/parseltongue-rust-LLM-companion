# Parseltongue v2.1.4 Executable Specification

## Architecture Boundaries
- **L1 (`parseltongue-core-row-types`)**: Pure, deterministic, side-effect-free functional helpers:
  - `resolve_cfg_gate_with_enclosing`
  - `classify_drop_significance` (generic type-parameter demotion)
  - `is_panic_or_abort_target`
- **L2 (`parseltongue-v2-rustc-adapter`)**: Read-only DuckDB query runner applying L1 helpers to `cfg`, `callees`, `hazards`, and `inspect`.
- **L3 (`parseltongue-cli-dispatcher-binary` & SOP/docs)**: CLI `--kind panic` help string and updated SOP/skill documentation.

---

## REQ-RUST-264.1 — Enclosing Inactive `#[cfg]` Propagation

- **Clause A (Pure L1 enclosing resolution):**
  WHEN `resolve_cfg_gate_with_enclosing(site, enabled_features, enclosing_inactive)` is called with `enclosing_inactive = Some((start, end))`,
  THEN it SHALL return `(Some(false), Some("<start>-<end>"))` regardless of whether `site`'s own feature predicate is enabled.
  WHEN `enclosing_inactive` is `None`,
  THEN it SHALL delegate to `evaluate_cfg_gate_active(site, enabled_features)` and return `None` for the enclosing label.

- **Clause B (Adapter `cfg` propagation):**
  WHEN `execute_cfg_status_query` builds `cfg_status.cfg_gates` for a file that has `inactive_regions` covering `site.line_start` (or `file_active == false`),
  THEN that gate SHALL emit `"active_in_snapshot": false` and `"inactive_enclosing_region"` naming the enclosing span (or `"file"` when the whole file is inactive).

---

## REQ-RUST-265.1 — Workspace-First Callees & Generic Drop Demotion

- **Clause A (Generic drop classification):**
  WHEN `classify_drop_significance` receives a bare generic type parameter (e.g. `"T"`, `"U"`, `"K"`, `"Self"`, `"T::Item"`, `"&mut T"`),
  THEN it SHALL return `"plain"` rather than `"resource"`, while preserving `"guard"` for lock guards and `"resource"` for `File`/`TcpStream`/`JoinHandle`/`EnteredSpan`/unknown custom structs.

- **Clause B (Same-line call dedup & workspace-first ranking):**
  WHEN `execute_symbol_callees` or `inspect` returns outgoing calls in non-`--full` mode,
  THEN duplicate calls with identical `(relation, canonical_owner, canonical_target, file_path, line)` SHALL collapse into one row with merged `build_configs`, AND workspace-internal callees SHALL be ranked before stdlib/external callees (preserving deterministic `(file_path, line, col, target)` order within each tier).

---

## REQ-RUST-266.1 — Panic/Abort Hazard Bucket & SOP/Schema Sync

- **Clause A (Pure L1 panic/abort detector):**
  WHEN `is_panic_or_abort_target(target)` is called on `core::panicking::panic`, `core::panicking::panic_bounds_check`, `std::panicking::begin_panic`, `core::option::Option::<T>::unwrap`, `core::result::Result::<T, E>::expect`, `core::slice::index::slice_index_fail`, or `core::intrinsics::abort`,
  THEN it SHALL return `true`, and SHALL return `false` on ordinary workspace/stdlib calls such as `hex::byte2hex` or `core::slice::len`.

- **Clause B (Adapter `panic_abort` bucket & `--kind panic`):**
  WHEN `execute_symbol_hazards` or `inspect` runs on a symbol/file with outgoing panic/abort calls,
  THEN `mir_hazards.panic_abort` SHALL aggregate those sites by `(file_path, line_start, target)` with `relation: "panic_abort"`, and `--kind panic` SHALL filter exclusively to the `panic_abort` bucket.

- **Clause C (SOP & skill schema alignment):**
  `docs/parseltongue-sop/SOP.md` and `.agents/skills/parseltongue-rust-navigation/SKILL.md` SHALL document **6 tables + 3 views** (including `v2_mir_hazard_groups`) and the v2.1.2–v2.1.4 flags (`--kind panic`, `--internal-only`, `cfg --feature`).

---

## Verification Matrix

| Requirement | Test |
|---|---|
| `REQ-RUST-264.1` | `test_v214_cfg_gates_propagate_enclosing_inactive_regions` |
| `REQ-RUST-265.1` | `test_v214_generic_drop_demotion_and_workspace_first_callees` |
| `REQ-RUST-266.1` | `test_v214_panic_abort_hazards_and_kind_filter` |

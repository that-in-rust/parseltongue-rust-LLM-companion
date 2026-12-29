# Parseltongue v2.1.3 Backlog — Torture-Matrix Hardening & Fidelity

**Date:** 2026-12-20
**Status:** Active (Executable Specs -> Idiomatic Functional Rust TDD -> Live Verification)
**Spec:** [`a01-torture-matrix-and-fidelity-executable-specs.md`](./a01-torture-matrix-and-fidelity-executable-specs.md)

## Goal

Eliminate the highest-impact silent false negatives and noise surfaced by our deep-research 8-family / 32-mistake Torture Matrix and the v2.1.2 Z.ai GLM-4.7 evaluation on `hex`, using pure functional Rust (iterator pipelines, immutable transformations, typed errors) and metamorphic regression tests.

## Prioritized Items

1. **`REQ-RUST-261.1` (P0) — Wrapper-to-trait 1-hop hazard resolution & honest `l2_status`**
   - When `hazards <SYMBOL>` (or `inspect`) finds zero direct MIR hazards on a thin wrapper function (e.g., `decode` -> `FromHex::from_hex`), follow 1-hop workspace/trait callees, aggregate their MIR hazards, disclose `delegated_from_callees`, and set `hazard_scope: "delegated_1hop"`.
   - Never emit `"l2_status": "available"` when neither direct nor delegated MIR edges exist (`"no_mir_edges"` instead).
2. **`REQ-RUST-262.1` (P0) — Complete per-file `#[cfg]` gate map & `outline` honesty**
   - `cfg <FILE>` must list **all** `#[cfg(...)]` gates in the file (`cfg_gates`, both active and inactive — e.g., `#[cfg(feature = "std")]`, `#[cfg(target_pointer_width = ...)]`, `#[cfg(test)]`) with evaluated `active_in_snapshot`, not only `inactive_regions`.
   - `outline <FILE>` must expose `counts.hidden_inactive_diagnostics`, plus `file_active: false` + `file_inactive_reason` for inactive files (`src/serde.rs`), without dumping irrelevant `example_queries` boilerplate.
3. **`REQ-RUST-263.1` (P1) — `callees --internal-only` & renaming re-export / type-alias resolution**
   - Add `--internal-only` to `parseltongue callees` to strip `core::`/`alloc::`/`std::`/external-dep plumbing while explicitly disclosing `filtered_external_count`.
   - Resolve `pub use Orig as Alias` and `pub type Alias = Orig` in `defs` when direct symbol lookup finds 0 matches, preventing silent false negatives on renamed re-exports (`cargo-semver-checks #330`).

## 8-Family Torture Matrix Coverage Tracker

| Family | Covered Before v2.1.3 | Added in v2.1.3 | Deferred (v2.1.4+) |
|---|---|---|---|
| 1. Silent False Negatives | `diag` hidden count, `incoming_coverage` | `l2_status` honesty, `outline` inactive file + hidden diag count, `filtered_external_count` | — |
| 2. Rust Dispatch & Call-Graph | Trait-method callers, vtable vs slice split | 1-hop wrapper-to-trait hazard delegation (`decode -> FromHex::from_hex`) | `mir_for_ctfe` const/static, async state-machine edges |
| 3. Macros & Generated Code | Macro impl grouping (`count: 159`), shard dedup | Concrete macro array count preservation | `include!(OUT_DIR)` VFS walk, concrete macro type extraction |
| 4. `#[cfg]` & Features | `cfg --feature <F>`, transitive Cargo defaults, `feature_gates` | Per-file `cfg_gates` (active + inactive: `feature`, `test`, `target_*`) | Mutually exclusive feature matrix probing |
| 5. Identity & Collisions | Shard dedup, disambiguator strip, workspace-only | Renaming `pub use as` & `pub type` alias resolution | Multi-version dependency disambiguation |
| 6. Scoping & Metamorphic | `2 -> 2 -> 3`, `1 -> 1 -> 1 -> 2` | Metamorphic invariance on `cfg_gates`, `hazards` delegation, `callees --internal-only` | Precision-lattice differential oracle |
| 7. MIR Hazard Fidelity | Drop tiers (`guard`/`resource`/`plain`), slice/vtable | Delegated `?` + drop surfacing on wrappers | Panic/abort (`unwrap`/`expect`) class, FFI unwind |
| 8. Agent UX & Lifecycle | 8 KB inspect cap, freshness, broken-repo preservation | `callees --internal-only`, quiet inactive `outline` | — |

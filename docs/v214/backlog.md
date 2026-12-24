# Parseltongue v2.1.4 Backlog — CFG Propagation, Workspace-First Callees, Panic Hazards & SOP Sync

## Goal
Close the 3 high-impact agent-experience gaps surfaced by the v2.1.3 live evaluation on `hex`:
enclosing `#[cfg]` propagation, workspace-first callee ranking + generic drop demotion, and
MIR panic/abort hazard classification + SOP/schema sync.

## Prioritized Items

1. **`REQ-RUST-264.1` (P0) — Enclosing inactive `#[cfg]` propagation in `cfg_gates`**
   - When a `#[cfg(...)]` gate's `line_start` falls inside an `inactive_regions` span for the same file (e.g. `#[cfg(feature = "alloc")] fn test_encode()` inside an inactive `#[cfg(test)] mod test`), or the entire file is inactive (`file_active: false`), report `active_in_snapshot: false` and attach `inactive_enclosing_region`.
2. **`REQ-RUST-265.1` (P0) — Workspace-first callee ranking, same-line target dedup, and generic `T` drop demotion**
   - Deduplicate call edges on the same `(relation, owner, canonical_target, file_path, line)` in non-`--full` queries.
   - Rank workspace-internal callees ahead of stdlib/external callees in `callees` and `inspect` so bounded cards never drop workspace calls behind `AsRef::as_ref` / `slice::len` / `Iterator::zip`.
   - Classify bare generic type-parameter drops (`T`, `U`, `Self`, `T::Item`) as `"plain"` instead of `"resource"`.
3. **`REQ-RUST-266.1` (P1) — Panic/abort hazard bucket (`--kind panic`) & SOP/schema sync**
   - Detect MIR calls to panic/abort/unwrap/expect/bounds-check targets (`core::panicking::*`, `Option::unwrap`, `Result::expect`, `slice_index_fail`, `abort`) and surface them in `mir_hazards.panic_abort` (filterable via `--kind panic`).
   - Align `docs/parseltongue-sop/SOP.md` and `.agents/skills/parseltongue-rust-navigation/SKILL.md` with the real 6-table + 3-view schema (`v2_mir_hazard_groups`) and v2.1.2–v2.1.4 flags.

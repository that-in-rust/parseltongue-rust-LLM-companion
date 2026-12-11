# Parseltongue v2.0.4 Backlog (Trace-Backed from v2.0.3 SWE-Bench Runs)

> **Deep-Work Principle (carried forward):** Token efficiency is NOT a constraint for deep engineering work. Never strip schema depth, provenance fields, or SQL recipes from `SOP.md` to save tokens. Instead, add high-signal one-shot verbs and explicit triage protocols so agents stop burning turns on blind exploration.

## What v2.0.3 Traces Taught Us

| Observation | Evidence | Root Cause | v2.0.4 Fix |
|---|---|---|---|
| **One-shot verbs win decisively** | `bincode217-C`: `pt_impls` took `0.04 s`, flipped `32/33` -> `33/33`, beat grep & CBM on tokens (`98.5k`) and wall time (`70.5 s`) | Structured answer eliminated multi-turn SQL guessing | Add `flow` and `cfg` verbs alongside `impls` and `lookup` |
| **Default-feature blind spot** | `bincode475-C`: called `pt_index({})` without `--features serde`; `src/features/serde/` had zero `v2_edges` rows | `parseltongue index` did not surface `available_features` or `inactive_code_files` | **`V204-01`** |
| **MIR hidden control-flow under-used** | `bytes361-C`: `pt_lookup` returned `no direct call edge`, agent stopped at Turn 4 without inspecting `mir_drop_call` / `mir_unwind_cleanup` | No one-shot verb for Level 2 MIR control-flow | **`V204-02`** |
| **CBM tool-name guessing burn** | `clap2529-C` T06-T11: guessed `search_code`, `cli search_code`, `search_pattern` and wasted 4 turns | `SOP.md` + CLI did not list exact valid CBM tool names / syntax | **`V204-03`** |
| **No edit-horizon discipline** | `clap2529-C` spent 6 turns running exploratory SQL after finding `arg_enum.rs` at T02 | `SOP.md` had deep reference tables but no Turn 1-3 triage decision tree | **`V204-04`** |

---

## Prioritized Backlog

### `V204-01` (P0) — Feature-Aware Indexing & `--all-features`
- Add `--all-features` flag to `parseltongue index`.
- Include in `parseltongue index` JSON output:
  - `available_features`: sorted list of optional Cargo features from `cargo metadata`.
  - `indexed_features`: exact feature set compiled into this snapshot.
  - `inactive_code_files`: distinct workspace-relative files with `v2_ra_diagnostics.code = 'inactive_code'` (plus count), alerting the agent immediately when `#[cfg]`-gated code was excluded.
- When `parseltongue lookup` or `parseltongue impls` hits `not_found` / `file_only` on a file present in `inactive_code_files`, emit an explicit diagnostic: `file is inactive under default features; re-index with --features <...> or --all-features`.

### `V204-02` (P0) — Offline `parseltongue flow <SYMBOL> [--file PATH] [DIR]`
- Dedicated `< 50 ms` offline verb for Level 2 compiler control-flow facts in `v2_edges`:
  - Returns `question_mark_return`, `mir_drop_call`, `mir_unwind_cleanup`, `mir_lock_guard_held`, plus direct outgoing/incoming compiler calls for the matched symbol or file.
  - Reports explicit provenance (`freshness`, `build_config`, and `unavailable` when the target is broken).
  - Directly targets hidden-control-flow bugs like `tokio-rs__bytes-361`.

### `V204-03` (P1) — Offline `parseltongue cfg <FILE_OR_SYMBOL> [DIR]` + CBM Error Guardrails
- `parseltongue cfg <FILE_OR_SYMBOL> [DIR]`: lists every `build_config` in `v2_build_coverage` / `v2_edges` that compiled the file/symbol alongside every `v2_ra_diagnostics` `inactive_code` span in that file.
- Harden `parseltongue cbm`: reject unknown CBM tool names immediately with the exact list of supported CBM verbs (`list_projects`, `index_repository`, `search_graph`, `trace_call_path`, `get_code_snippet`) so agents never burn turns guessing names.

### `V204-04` (P1) — Decision-Tree-First `SOP.md` (Keep All 6 Tables + Deep Recipes)
- Restructure `docs/parseltongue-sop/SOP.md` to lead with a **Mandatory 4-Step Triage Protocol** (feature check -> verb router -> edit horizon -> targeted test + diagnostics verification) while retaining 100% of the deep 6-table schemas and SQL recipes below. See `docs/v204/sop-changes.md`.

### `V204-05` (P2) — Workspace-Wide `parseltongue index` Latency & `impls` Hardening
- Investigate `clap2529-C`'s `59 s` cold `pt_index` time on multi-crate workspaces (profile `rustc` vs `ra-lsif` vs `ra-diagnostics` wall times and log per-stage timings in index JSON).
- Harden `parseltongue impls` source classifier against multi-line `impl` headers, doc-comments, and macro-wrapped `impl` blocks.

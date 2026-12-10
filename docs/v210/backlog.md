# Parseltongue v2.1.0 Backlog

Prioritized issues and improvements exposed by `eval01`, `eval02` (native pilot + directed + traced runs), and `v2.0.1` field audits.

## P0 — Correctness & Coverage Gaps

| ID | Item | Evidence / Source | Concrete Fix |
|---|---|---|---|
| **V210-01** | **Support `proc-macro` crate targets in workspace discovery** | `eval02` traced run: `dtolnay/async-trait #227` failed with `targets_discovered: 0` (exit 1) while grep & CBM both passed (`2/3` vs `3/3`). | Add `"proc-macro"` to `is_lib` in `crates/parseltongue-v2-rustc-adapter/src/rustc_thir_mir_collector.rs` (`discover_workspace_targets_detailed`); Cargo compiles proc-macro crates with `--lib`. Add TDD regression test on a real `proc-macro = true` crate. |
| **V210-02** | **Enforce snapshot freshness in DuckDB schema (revision + attempt ID)** | `eval01` + `main` learning doc: after a failed rebuild, an `ra-hir` fallback can leave old `rustc_thir` rows looking current because `v2_build_coverage` has no source revision or indexing-attempt ID. | Stamp each `v2_build_coverage` row with `git_rev` / dirty hash, `index_attempt_id`, and explicit `freshness` (`current` / `stale` / `unavailable`) so SQL queries cannot silently return yesterday's compiler rows as current. |
| **V210-03** | **Preflight CBM coordination endpoint & surface clear error** | `eval02` assigned run: long macOS temp paths broke CBM's Unix socket (`cbm-search-*`) without a clear diagnostic, forcing retries on Chrono B/C. | Run a fast CBM preflight check inside `parseltongue index` (or use a short temp socket path under `/tmp`) and emit a typed, actionable error instead of hanging or silently skipping CBM. |

## P1 — Agent Ergonomics & Token Efficiency

| ID | Item | Evidence / Source | Concrete Fix |
|---|---|---|---|
| **V210-04** | **Prevent SOP token bloat & agent query loops** | `eval02` assigned run: arm C ran 10 `index` + 8 `sql` calls and 0 edits (71k–78k tokens, `0/3`) when the full SOP was repeated on every turn. Shortening repeated SOP copies in `traced/` immediately lifted arm C to `2/2` on indexable repos. | Default CLI `agent_sop` JSON field to a short 1-line reference (`PARSELTONGUE_SOP=ref`, with `=full` opt-in) and include a compact summary line (`indexed_targets`, `freshness`, `next_step`) so agents stop re-indexing pristine checkouts. |
| **V210-05** | **Type-, trait-, and default-method lookup ergonomics** | `eval02` traced run: on `bincode #217`, querying `SizeChecker` returned 0 rows (agent had to fall back to filtering by filename `src/ser/mod.rs`), and `v2_edges` does not surface inherited default trait methods (e.g. Serde's `is_human_readable`). | Index trait-impl and type-owner metadata (or add a `v2_impls` / `owner_type` view) so querying a struct or trait name directly returns its compiled methods and resolved trait impls. |
| **V210-06** | **Document & harden `rust-analyzer` child-process shutdown under sandboxes** | `eval02` assigned run: Clap C hit a 240s timeout because macOS `sandbox-exec` blocked `rust-analyzer` from signalling its own `proc-macro-srv` child during shutdown. | Document `(allow signal (target children))` in sandbox/SOP notes and enforce a bounded shutdown timeout around the external `rust-analyzer` subprocess in `rust_analyzer_overlay.rs`. |

## P2 — Evaluation & Positioning Discipline

| ID | Item | Evidence / Source | Concrete Fix |
|---|---|---|---|
| **V210-07** | **Target build-sensitive Rust evals where compiler truth changes the edit** | `eval02` voluntary pilots (`ripgrep`, `chrono`, `clap`, `bytes`): arm C invoked Parseltongue 0 times because source reads + grep/CBM already settled ordinary bugs. | Curate an untouched eval set focused on `#[cfg]` feature gates, trait-impl dispatch, macro expansion, implicit `?` / `Drop` / unwind cleanup, and live lock guards across calls/`.await`. |
| **V210-08** | **Ubuntu 22.04 glibc / `libstdc++` release binary portability** | Prior field bug (`D02-00a`): `ubuntu-latest` (24.04) release binary fails to start on Ubuntu 22.04 without newer shared libs. | Build Linux release asset on `ubuntu-22.04` (or link `libstdc++` statically) in `.github/workflows/release.yml`. |

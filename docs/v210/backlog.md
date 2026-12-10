# Parseltongue v2.1.0 Backlog

Prioritized issues and improvements synthesized from `eval01`, [`eval02/backlog.md`](../eval02/backlog.md), and `v2.0.1` field audits.

## P0 — Correctness, Coverage & Diagnostics

| ID | Item | Evidence / Source | Acceptance Criteria |
|---|---|---|---|
| **V210-01** | **Index `proc-macro` crate targets (+ macro + consumer fixture)** | `eval02` traced run: `dtolnay/async-trait #227` failed with `targets_discovered: 0` (exit 1) while grep & CBM passed (`2/3` vs `3/3`). | Add `"proc-macro"` to `is_lib` in `rustc_thir_mir_collector.rs` (`discover_workspace_targets_detailed`). Add a small macro crate + consumer regression fixture; fresh `parseltongue index .` on `async-trait` reports a successful target + source-located `rustc` row, and consumer feature-gated expansion is checked separately. |
| **V210-02** | **Explain partial coverage & skip reasons at the point of failure** | `eval02`: `async-trait` returned `cbm_indexed: true` alongside `targets_discovered: 0` with no Cargo target-kind explanation. | Report Cargo target kind, exact skip reason, build config, and available queries so an agent can distinguish: unavailable CLI, CBM startup error, unsupported target kind, failed compile, and valid query with 0 matches. |
| **V210-03** | **Enforce snapshot freshness in DuckDB schema (revision + attempt ID)** | `eval01` + `main` learning doc: after a failed rebuild, an `ra-hir` fallback can leave old `rustc_thir` rows looking current. | Stamp `v2_build_coverage` with `git_rev` / dirty hash, `index_attempt_id`, and `freshness` (`current` / `stale` / `unavailable`) so SQL cannot silently serve yesterday's compiler rows as current. |
| **V210-04** | **Preflight CBM coordination endpoint & handle long macOS temp paths** | `eval02` assigned run: long macOS work paths broke CBM's Unix socket (`cbm-search-*`) without a clear error, forcing retries on Chrono B/C. | Run a fast CBM startup preflight inside `parseltongue index` (or place sockets in a short temp dir) and emit an actionable error instead of hanging or silently skipping CBM. |

## P1 — Agent Ergonomics, Lookup Ranking & Reliability

| ID | Item | Evidence / Source | Acceptance Criteria |
|---|---|---|---|
| **V210-05** | **Rank compiler lookups by exact symbol + span (label file-only matches)** | `eval02` traced run: `tracing #1619` returned `clone` (line 58) instead of `downcast_raw` (line 350); `bincode #217` returned `serialize_bool → write_u8` instead of `SizeChecker` / Serde defaults. | Carry CBM symbol, source span, and active build into compiler lookup; rank exact owner/callee match first, then nearby rows; explicitly label file-only matches and absent methods. Add type/trait-impl lookup support. |
| **V210-06** | **Reuse unchanged indexes & prevent SOP token bloat / query loops** | `eval02` assigned run: arm C ran 10 `index` + 8 `sql` calls and 0 edits (71k–78k tokens, `0/3`); shortening repeated SOP copies in `traced/` lifted arm C to `2/2` on indexable repos. | Reuse existing DuckDB build shard when source, toolchain, and features are unchanged; refresh when any changes. Default `agent_sop` to short reference (`PARSELTONGUE_SOP=ref`, `=full` opt-in) so agents stop looping. |
| **V210-07** | **Fresh-install CLI & v2 skill verification check** | `eval02`: machine had stale `v1.7.2` HTTP skill before v2 skill was installed. | Add a fresh-install smoke check verifying `parseltongue --version`, embedded SOP, resolved CBM companion, and `pager` fixture (`log_only` default vs `page` with `--features live`) from a clean shell with no skill preloaded. |
| **V210-08** | **Harden `rust-analyzer` child shutdown & recheck 5 adapter test failures** | `eval02`: Clap C hit 240s timeout under macOS `sandbox-exec` (`rust-analyzer` blocked from signalling `proc-macro-srv`); `eval02` journal also noted 5 adapter test failures (4 fixture comparisons + 1 timing assertion) on macOS `main`. | Document `(allow signal (target children))`, enforce bounded shutdown timeout in `rust_analyzer_overlay.rs`, and reproduce/fix the 5 macOS adapter test failures against pinned base/toolchain. |
| **V210-09** | **Token-calibrated eval budgeting & separate evidence-usefulness scoring** | `eval02`: UTF-8 byte heuristic cut off C runs at 71k–78k against a 100k cap; passing repairs did not always prove the returned row drove the edit. | Calibrate runner budget to actual provider tokens across all 3 arms; classify every compiler lookup in traces as *answered question*, *file-only*, or *left open*. |

## P2 — Evaluation & Distribution

| ID | Item | Evidence / Source | Acceptance Criteria |
|---|---|---|---|
| **V210-10** | **Controlled one-change-at-a-time reruns + build-sensitive fresh issues** | `eval02`: voluntary arm C made 0 Parseltongue calls on ordinary bugs (`ripgrep`, `chrono`, `clap`, `bytes`). | Rerun the 3 pinned issues with only `V210-01`+`V210-02` first; then evaluate untouched issues turning on `#[cfg]` feature gates, trait dispatch, macro expansion, and MIR guards/unwinds. |
| **V210-11** | **Ubuntu 22.04 glibc / `libstdc++` release binary portability** | Prior field bug (`D02-00a`): `ubuntu-latest` (24.04) binary fails to start on Ubuntu 22.04 without newer shared libs. | Build Linux release asset on `ubuntu-22.04` (or statically link `libstdc++`) in `.github/workflows/release.yml`. |

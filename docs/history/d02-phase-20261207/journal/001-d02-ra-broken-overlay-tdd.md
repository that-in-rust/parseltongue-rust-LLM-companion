# TDD Journal · D02 `rust-analyzer` Broken-Codebase CLI Wiring

## Phase 1: STUB (Complete)
- Added `V2RaOverlayExtractionResult` to L1 (`crates/parseltongue-core-row-types/src/v2-graph-row-records.rs`).
- Extended L2 traits (`V2AdjacencyQueryPort::total_edge_count`, `V2AdjacencyWritePort::mark_shard_as_prior_build`, `V2OverlayDiagnosticPort::collect_broken_workspace_overlay_edges`).
- Added `todo!()` stubs in `indexed_adjacency_store.rs` and `rust_analyzer_overlay.rs`.
- `cargo check --workspace` passed in 1.01s.

## Phase 2: RED (Complete)
- Wrote 5 four-word integration tests in `crates/parseltongue-v2-rustc-adapter/tests/d02_broken_overlay_checks.rs`:
  - `test_extract_overlay_edges_syntax` — FAILED (stub)
  - `test_extract_overlay_edges_typecheck` — FAILED (stub)
  - `test_preserve_clean_shards_mixed` — FAILED (stub)
  - `test_preserve_snapshot_failure_nondestructive` — FAILED (stub)
  - `test_query_overlay_edges_offline` — FAILED (stub)
- Result: **0 passed; 5 failed**.

## Phase 3: GREEN (Complete)
- Implemented `parse_lsif_callable_overlay_edges` and `collect_broken_workspace_overlay_edges` in `crates/parseltongue-v2-rustc-adapter/src/rust_analyzer_overlay.rs`.
- Implemented `total_edge_count` and `mark_shard_as_prior_build` in `crates/parseltongue-v2-rustc-adapter/src/indexed_adjacency_store.rs`.
- Wired external `rust-analyzer` fallback + non-destructive prior-snapshot preservation into `crates/parseltongue-cli-dispatcher-binary/src/main.rs`.
- Added CLI end-to-end tests in `crates/parseltongue-cli-dispatcher-binary/tests/d02_cli_broken_repo_e2e.rs`.
- Adapter tests (`d02_broken_overlay_checks`): **5 passed; 0 failed**.

## Phase 4: REFACTOR & LIVE PROOF (Complete)
- Added `ra_overlaid_packages` deduplication + package path filtering in `main.rs` so multi-target broken packages (e.g. `mini-redis` lib + 2 bins) do not duplicate workspace-level LSIF overlay edges (dropped 4,707 duplicated rows to 1,569 exact deduplicated `ra-hir` edges).
- Collapsed nested `if` in `fallback_fn_name_from_hover` to satisfy `clippy::collapsible_if`.
- Quality gates:
  - `cargo fmt --all -- --check`: **PASS**
  - `cargo clippy --workspace --all-targets -- -D warnings`: **PASS** (0 warnings)
  - `cargo test --workspace`: **PASS** (45/45 tests: 29 core-row-types + 1 table-store-traits + 5 d02_broken_overlay_checks + 8 fixture3_parity_checks + 2 d02_cli_broken_repo_e2e)
- Live compiled `parseltongue` CLI proof on broken `mini-redis` + mixed workspaces:
  - **B1 syntax/typo (`let broken_typo = (1 + ;`):** exit 0, `1,569` `ra-hir` L1 edges, `level2_status: "unavailable"`, `12` RA diagnostics pinpointing `src/db.rs:145`.
  - **B2 type error (`E0308`):** exit 0, `1,569` `ra-hir` L1 edges, `level2_status: "unavailable"`, `5` RA diagnostics pinpointing `E0308` at `src/db.rs:145`.
  - **B3 borrowck error (`E0382`):** exit 0, `1,572` `ra-hir` L1 edges, `level2_status: "unavailable"`.
  - **Mixed clean + broken workspace:** clean crate keeps `rustc_thir`, broken crate gets `ra-hir`, `level2_status: "partial_unavailable"`, offline `search`/`callers`/`build-coverage` work with zero compiler startup.
  - **All-failed + RA unavailable against existing DB:** exit 1, prior DB preserved intact with `prior-build` provenance (`D02-00b` closed).

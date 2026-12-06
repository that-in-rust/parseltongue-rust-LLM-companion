# TDD Journal 002 · Proposal 3 (`v1.9.0`) External Binaries + Indexed DuckDB Store

Tracks STUB → RED → GREEN → REFACTOR per `tdd-workflow-for-rust-stub-red-green-refactor` against `A05A-Proposal-3-Executable-Specs.md` and frozen Fixture 3 (`tokio-rs/mini-redis`).

---

## Checkpoint 1 · Phase 1: STUB (Completed)
- **Current TDD phase:** STUB
- **Modules created:**
  - L1: `crates/parseltongue-core-row-types/src/v2-graph-row-records.rs` (zero external deps, zero `unsafe`, zero `unwrap`/`expect`).
  - L2: `crates/parseltongue-table-store-traits/src/v2-adjacency-query-port.rs` (`V2AdjacencyQueryPort`, `V2AdjacencyWritePort`, `V2OverlayDiagnosticPort`, `V2StoreQueryError`).
  - L3: `crates/parseltongue-v2-rustc-adapter/` (`indexed_adjacency_store.rs`, `rustc_thir_mir_collector.rs`, `rust_analyzer_overlay.rs`, `e2e_query_cli_runner.rs`).
- **Verification:** `cargo check -p parseltongue-core-row-types -p parseltongue-table-store-traits -p parseltongue-v2-rustc-adapter` passed cleanly.

---

## Checkpoint 2 · Phase 2: RED (Completed)
- **Current TDD phase:** RED
- **Tests written (`crates/parseltongue-v2-rustc-adapter/tests/fixture3_parity_checks.rs`):**
  1. `test_construct_typed_v2_records` — FAILING (expected)
  2. `test_query_indexed_adjacency_latency` — FAILING (expected)
  3. `test_match_fixture3_level1_calls` — FAILING (expected)
  4. `test_match_fixture3_implicit_try` — FAILING (expected)
  5. `test_match_fixture3_drop_unsize` — FAILING (expected)
  6. `test_exclude_released_guard_calls` — FAILING (expected)
  7. `test_verify_broken_overlay_truthfulness` — FAILING (expected)
  8. `test_execute_end_to_end_cli_apis` — FAILING (expected)
- **Observed RED result:** `test result: FAILED. 0 passed; 8 failed; 0 ignored`.
- **Next steps:** Implement Phase 3 (GREEN) with DuckDB indexed store, external `rustc` THIR/MIR collector + `RUSTC_WRAPPER` passthrough support, external `rust-analyzer` overlay, and offline CLI (`search`, `callees`, `callers`, `impact`, Level 2 queries).

---

## Checkpoint 3 · Phase 3: GREEN (Completed)
- **Current TDD phase:** GREEN
- **Implementation highlights:**
  - `indexed_adjacency_store.rs`: Typed DuckDB `v2_edges` + `v2_build_coverage` tables with indexes on `(owner, relation)` and `(target, relation)`, atomic per-crate shard replacement, and `< 1 ms` in-memory + reloaded DuckDB adjacency lookups.
  - `rustc_thir_mir_collector.rs`: External `rustc` THIR/MIR parser (zero regex, fail-closed call-count check, `RUSTC_BOOTSTRAP=1`, `build_rustc_wrapper_passthrough_command` for workspace-wide `RUSTC_WRAPPER`).
  - `rust_analyzer_overlay.rs`: External `rust-analyzer lsif` + `diagnostics` cross-check and live `B1`/`B2`/`B3` fault-injection verification.
  - `e2e_query_cli_runner.rs`: Offline CLI runner preserving `search`, `callees`, `callers` + adding `impact` (Function Impact Card), `implicit-try`, `live-guards`, `unwind-cleanup`, `vtable-unsize` with exit codes 0–4.
- **Observed GREEN result:** `8 passed; 0 failed; 0 ignored` (exact site-for-site parity across all 3,384 Fixture 3 edges + 3 broken-overlay cases).

---

## Checkpoint 4 · Phase 4: REFACTOR & `v1.9.0` Release Prep (Completed)
- **Current TDD phase:** REFACTOR (Complete)
- **Refactors applied:** Extracted `DumpCacheKey` / `DumpCacheMap` type aliases to satisfy `clippy::type_complexity`, added `impact` coverage to `test_execute_end_to_end_cli_apis`, bumped workspace version to `1.9.0`, updated `README.md` for Proposal 3.
- **Quality Gates:**
  - `cargo fmt --all -- --check`: PASS
  - `cargo clippy -p parseltongue-core-row-types -p parseltongue-table-store-traits -p parseltongue-v2-rustc-adapter --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo test -p parseltongue-v2-rustc-adapter --test fixture3_parity_checks`: **8 / 8 PASS** (DuckDB reloaded indexed adjacency latency: **0.1220 ms**)
- **Blockers:** None.

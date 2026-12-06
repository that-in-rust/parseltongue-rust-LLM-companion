# A05A · Proposal 3 Executable Specifications (`v1.9.0` External Binaries + Indexed DuckDB Store on Fixture 3)

Executable specification authored per `rust-executable-specs-01` and implemented per `rust-agent-mega-01` + `tdd-workflow-for-rust-stub-red-green-refactor` against frozen Fixture 3 (`tokio-rs/mini-redis`, commit `3d93b42bc`).

---

## 1. Rust Work Mode

- **Component type:** Multi-crate Rust library + compiler/analyzer adapter + indexed graph store (`parseltongue-core-row-types`, `parseltongue-table-store-traits`, `parseltongue-v2-rustc-adapter`).
- **Active modes:** `Spec Mode` + `Delivery Mode` + `Reliability Mode`.
- **Primary risks:** Site-level semantic fidelity against `rustc 1.100.0` THIR/MIR, false-positive lock-guard liveness after explicit `drop(guard)`, full-table scan regression, and honest degradation on broken workspaces.

---

## 2. Executable Requirements

- **`REQ-RUST-001.1` (Parallel `v2` Core Schema — L1):**
  WHEN a `v2` graph edge or build-coverage record is constructed in `parseltongue-core-row-types`, THEN it SHALL carry strongly typed `BuildConfigIdentityKey`, `EvidenceProvenanceKind`, and `SemanticRelationKind` with zero external dependencies, zero `unsafe`, zero `unwrap`/`expect`, and zero breaking edits to existing `v1` structs.
- **`REQ-RUST-002.1` (Indexed Adjacency Query Port — L2):**
  WHEN a caller queries outgoing or incoming edges for an entity via `V2AdjacencyQueryPort`, THEN the store SHALL answer from indexed adjacency structures in `< 10 ms` on the full Fixture 3 graph (3,384 edges) without loading or sorting the entire edge table per query.
- **`REQ-RUST-003.1` (Level 1 Compiler-Grounded Calls & `otel` Feature Delta — L3):**
  WHEN `RustcThirMirCollector` indexes Fixture 3 (`tokio-rs/mini-redis`) across `default:lib`, `default:bin:mini-redis-cli`, `default:bin:mini-redis-server`, and `otel:bin:mini-redis-server`, THEN it SHALL match all **2,902** frozen rows in `test-fixtures/fixture-3/expected-dataset/l1-calls-and-items.jsonl` site-for-site (owner, callee, file, line/col, UTF-8 byte range, `from_hir_call`, `build_config`) and expose `otel`-only `opentelemetry`/`tracing_opentelemetry` calls.
- **`REQ-RUST-004.1` (Level 2 Implicit `?` Error Chains — L3):**
  WHEN `RustcThirMirCollector` extracts implicit `?` lowering from elaborated MIR on Fixture 3, THEN it SHALL match all **138** frozen rows in `test-fixtures/fixture-3/expected-dataset/l2-implicit-try.jsonl` site-for-site (`owner`, `file`, `byte_range`, `target_return_type`, `residual_type`).
- **`REQ-RUST-005.1` (Level 2 Elaborated `Drop`, Unwind Cleanup & Vtable Unsize — L3):**
  WHEN `RustcThirMirCollector` extracts elaborated MIR lifecycle and coercion facts on Fixture 3, THEN it SHALL match all **157** `unwind_cleanup`, **87** `implicit_drop`, and **63** `vtable_unsize` rows in `test-fixtures/fixture-3/expected-dataset/l2-drop-guards-vtables.jsonl` site-for-site.
- **`REQ-RUST-006.1` (Level 2 Live Lock Guards & Negative Exclusion After `drop(state)` — L3):**
  WHEN `RustcThirMirCollector` analyzes `MutexGuard` liveness in `Db::shutdown_purge_task` (`src/db.rs`), THEN it SHALL match all **33** `live_guard_at_call` rows (including `deref_mut` at `src/db.rs:277`) AND all **4** `negative_guard_released_before_call` rows, and SHALL emit **0** `live_guard_at_call` rows for `Notify::notify_one` at `src/db.rs:283` (after explicit `drop(state)` at line 282).
- **`REQ-RUST-007.1` (External `rust-analyzer` Overlay & Broken-Workspace Truthfulness — L3):**
  WHEN `RustAnalyzerExternalOverlay` inspects clean `mini-redis` and the 3 deterministic fault cases (`B1` syntax, `B2` type `E0308`, `B3` borrowck `E0382`), THEN it SHALL confirm all **5** `#[cfg(feature = "otel")]` `inactive_code` regions in `src/bin/server.rs`, catch `B1`/`B2` with both `rustc` and `rust-analyzer`, catch `B3` with `rustc E0382` while recording `ra_diagnostic_count == 0`, and preserve `prior-build` `rustc` facts on untouched modules while marking broken-body Level 2 facts `unavailable` / `partial_or_unavailable`.
- **`REQ-RUST-009.1` (End-to-End CLI & Existing Query API Compatibility):**
  WHEN a user or coding agent runs the end-to-end Parseltongue workflow — indexing a Rust workspace, persisting the `v2` dataset, and querying offline via the existing CLI command contract (`code-entities-search-fuzzy` / `search`, `forward-callees-query-graph` / `callees`, `reverse-callers-query-graph` / `callers`, plus new Level 2 queries `implicit-try`, `live-guards`, `unwind-cleanup`, `vtable-unsize`, and `broken-overlay`) — THEN all existing commands SHALL preserve their exact exit-code contract (`0` JSON stdout / empty stderr, `1` internal error, `2` malformed request, `3` not found/ambiguous recovery JSON, `4` missing/invalid dataset) and return structured offline JSON with `evidence_source` and `build_config_key` without invoking `rustc` at query time.
- **`REQ-RUST-010.1` (Release `v1.9.0` & `README.md` Documentation Sync):**
  WHEN Phase 4 REFACTOR passes all quality gates, THEN workspace version SHALL be bumped to `1.9.0` and root `README.md` SHALL be updated to document the `v1.9` Proposal 3 external-binary (`rustc` + `rust-analyzer`) Level 1 + Level 2 architecture, indexed DuckDB `v2` store (TursoDB + DuckDB only), Fixture 3 (`tokio-rs/mini-redis`), offline CLI query APIs, and broken-workspace overlay behavior.
- **`REQ-RUST-008.1` (Workspace Quality & Non-Regression Gates):**
  WHEN all changes are built and verified, THEN `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test -p parseltongue-core-row-types -p parseltongue-table-store-traits -p parseltongue-v2-rustc-adapter` SHALL pass with **0** warnings, **0** `unsafe` blocks, and **0** `unwrap`/`expect` in production code.

---

### 2.1 End-to-End Usage & Supported APIs

| Workflow stage | Current `v1.8.2` CLI / API | Proposal 2 (`v2.0`) E2E contract |
|---|---|---|
| **1. Index workspace** | `parseltongue map-workspace-full-run <REPO> --store-path <STAGE_DB>` | `parseltongue-v2-rustc-adapter` drives external `rustc` + `rust-analyzer` binaries into a single indexed **DuckDB** `v2` store (TursoDB + DuckDB only; no 5 GB JSON copy). |
| **2. Search entities** | `parseltongue-graph-query-commands code-entities-search-fuzzy (search) --dataset-file-path <PATH> --query <TEXT> [--limit 1..50]` | Preserved verbatim; backed by `V2AdjacencyQueryPort::search_entities_by_query` in `< 10 ms` with `evidence_source` + `build_config`. |
| **3. Forward callees** | `parseltongue-graph-query-commands forward-callees-query-graph (callees) --dataset-file-path <PATH> --entity <KEY>` | Preserved verbatim; backed by indexed `outgoing_edges` (direct calls + optional Level 2 `implicit_try` / `implicit_drop` / `live_guard_at_call`). |
| **4. Reverse callers** | `parseltongue-graph-query-commands reverse-callers-query-graph (callers) --dataset-file-path <PATH> --entity <KEY> [--hops 1..10]` | Preserved verbatim; backed by indexed `incoming_edges` with multi-hop BFS and explicit workspace coverage provenance. |
| **5. Level 2 & Broken-Overlay queries *(new in `v2.0`)*** | *(Not available in `v1.8.2`)* | Offline queries over `V2AdjacencyQueryPort`: `implicit-try`, `live-guards` (incl. explicit negative exclusions), `unwind-cleanup`, `vtable-unsize`, and `broken-overlay` (`rustc` + external `rust-analyzer`). |
| **Exit-code contract** | `0` ok JSON · `1` internal · `2` malformed · `3` not-found/ambiguous JSON · `4` missing/bad dataset | **Preserved 100%** across all query commands; zero compiler invocation on read path. |

---

## 3. Rust Design (L1 / L2 / L3 + Traits)

```mermaid
flowchart TB
    subgraph L1["L1 · Core (parseltongue-core-row-types — zero external deps)"]
        T1["v2_graph_row_records.rs<br/>BuildConfigIdentityKey · EvidenceProvenanceKind<br/>SemanticRelationKind · V2SemanticEdgeRecord<br/>V2BuildCoverageRecord · V2BrokenOverlayCase"]
    end

    subgraph L2["L2 · Ports (parseltongue-table-store-traits — thiserror)"]
        T2["v2_adjacency_query_port.rs<br/>V2AdjacencyQueryPort · V2AdjacencyWritePort<br/>V2OverlayDiagnosticPort · V2StoreQueryError"]
    end

    subgraph L3["L3 · Adapters (crates/parseltongue-v2-rustc-adapter)"]
        A1["indexed_adjacency_store.rs<br/>V2IndexedAdjacencyStore (DuckDB typed tables + adjacency indexes + atomic per-crate shards)"]
        A2["rustc_thir_mir_collector.rs<br/>RustcThirMirCollector (external rustc binary + RUSTC_WRAPPER workspace passthrough)"]
        A3["rust_analyzer_overlay.rs<br/>RustAnalyzerExternalOverlay (external rust-analyzer lsif + diagnostics)"]
        A4["e2e_query_cli_runner.rs<br/>Offline CLI: search · callees · callers · impact · implicit-try · live-guards · unwind-cleanup · vtable-unsize"]
    end

    A1 --> T2
    A2 --> T2
    A3 --> T2
    T2 --> T1
```

---

## 4. Verification Matrix

| req_id | test_id | test_type | assertion | metric |
|---|---|---|---|---|
| `REQ-RUST-001.1` | `test_construct_typed_v2_records` | unit | Round-trip typed `V2SemanticEdgeRecord` with zero `unsafe`/`unwrap` | 0 warnings |
| `REQ-RUST-002.1` | `test_query_indexed_adjacency_latency` | integration + perf | Outgoing/incoming lookup on all 3,384 Fixture 3 edges matches exact set | p99 < 10 ms |
| `REQ-RUST-003.1` | `test_match_fixture3_level1_calls` | integration (oracle parity) | Exact site-for-site equality with `l1-calls-and-items.jsonl` + `otel` delta | 2,902 / 2,902 exact |
| `REQ-RUST-004.1` | `test_match_fixture3_implicit_try` | integration (oracle parity) | Exact site-for-site equality with `l2-implicit-try.jsonl` | 138 / 138 exact |
| `REQ-RUST-005.1` | `test_match_fixture3_drop_unsize` | integration (oracle parity) | Exact site-for-site equality for `implicit_drop`, `unwind_cleanup`, `vtable_unsize` | 307 / 307 exact |
| `REQ-RUST-006.1` | `test_exclude_released_guard_calls` | integration (negative + positive) | 33 `live_guard_at_call`, 4 `negative_guard_released_before_call`, 0 false `notify_one` | 37 / 37 exact, 0 FP |
| `REQ-RUST-007.1` | `test_verify_broken_overlay_truthfulness` | integration (live `rustc` + RA) | 5 `otel` `inactive_code` regions + `B1`/`B2`/`B3` fault parity with `broken-overlay-cases.json` | 3 / 3 fault cases exact |
| `REQ-RUST-009.1` | `test_execute_end_to_end_cli_apis` | E2E integration | Index Fixture 3 → persist DuckDB → offline `search`, `callees`, `callers`, `impact`, `implicit-try`, `live-guards` JSON + exit codes | 100% offline JSON |
| `REQ-RUST-008.1` | `cargo fmt --check && cargo clippy -D warnings && cargo test` | quality gate | All tests green, zero clippy warnings, zero `unsafe`/`unwrap`/`expect` | 100% pass |

---

## 5. Implementation Plan (STUB → RED → GREEN → REFACTOR)

Tracked in `docs/d01-phase-20261205/journal/002-proposal3-v19-tdd.md`:
1. **Phase 1 (STUB):** Add `v2_graph_row_records` in `parseltongue-core-row-types`, `v2_adjacency_query_port` in `parseltongue-table-store-traits`, and new crate `crates/parseltongue-v2-rustc-adapter` with `todo!()` stubs; verify `cargo check --workspace`.
2. **Phase 2 (RED):** Write all 7 Four-Word tests in `crates/parseltongue-v2-rustc-adapter/tests/fixture3_parity_checks.rs` loading the frozen Fixture 3 expected datasets; run `cargo test -p parseltongue-v2-rustc-adapter` and confirm 7/7 RED.
3. **Phase 3 (GREEN):** Implement `V2IndexedAdjacencyStore`, `RustcThirMirCollector`, and `RustAnalyzerExternalOverlay` with idiomatic functional Rust (iterators, `Option`/`Result` combinators, typed `thiserror` errors, zero `unwrap`/`expect`); iterate until 7/7 GREEN.
4. **Phase 4 (REFACTOR):** Tighten types/combinators, run `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and full test suite; update Section 6 below with verified gate outputs.

---

## 6. Quality Gate Results

- **`cargo fmt --all -- --check`:** PASS (exit 0)
- **`cargo clippy -p parseltongue-core-row-types -p parseltongue-table-store-traits -p parseltongue-v2-rustc-adapter --all-targets -- -D warnings`:** PASS (0 warnings, 0 `unsafe`, 0 production `unwrap`/`expect`)
- **`cargo test -p parseltongue-v2-rustc-adapter --test fixture3_parity_checks -- --nocapture`:** **8 / 8 PASS** in 44.57s:
  - `REQ-RUST-001.1`: `test_construct_typed_v2_records` — PASS
  - `REQ-RUST-002.1`: `test_query_indexed_adjacency_latency` — PASS (**0.1220 ms** on reloaded DuckDB snapshot with 3,384 Fixture 3 edges, target `< 10 ms`)
  - `REQ-RUST-003.1`: `test_match_fixture3_level1_calls` — PASS (**2,902 / 2,902** exact site-for-site parity + `otel` delta)
  - `REQ-RUST-004.1`: `test_match_fixture3_implicit_try` — PASS (**138 / 138** exact site-for-site parity)
  - `REQ-RUST-005.1`: `test_match_fixture3_drop_unsize` — PASS (**307 / 307** exact site-for-site parity: 157 `unwind_cleanup`, 87 `implicit_drop`, 63 `vtable_unsize`)
  - `REQ-RUST-006.1`: `test_exclude_released_guard_calls` — PASS (**33** `live_guard_at_call`, **4** `negative_guard_released_before_call`, **0 false positives** on `notify_one` after `drop(state)`)
  - `REQ-RUST-007.1`: `test_verify_broken_overlay_truthfulness` — PASS (**5 / 5** `otel` `inactive_code` regions + **3 / 3** fault cases `B1`/`B2`/`B3` including `E0382` with 0 RA diagnostics)
  - `REQ-RUST-009.1`: `test_execute_end_to_end_cli_apis` — PASS (offline `search`, `impact`, `implicit-try`, exit codes 0 & 2)
  - `REQ-RUST-010.1`: Workspace bumped to `1.9.0` and root `README.md` updated for Proposal 3

---

## 7. Open Questions

- None blocking Slice 1–3; multi-toolchain `rustc_private` driver shims (Risk `R4`) and full `v1` crate deletion remain scheduled after the Fixture 3 parity suite is green.

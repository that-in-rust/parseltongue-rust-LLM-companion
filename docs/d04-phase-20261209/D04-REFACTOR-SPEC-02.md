# D04 Executable Specification #2 — Refactor, Bug Polish & Speedup (v2.0.0)

**Target Version:** `v2.0.0` (branch `devin/1796805756-experiment`).
**Prerequisite:** `D04-MASTER-SPEC.md` (`REQ-RUST-200.1`–`208.1`, 54/54 green, live `tokio` `feddb7f` baseline = `39.2 s` / `21,038` edges).

---

## 1. Rust Work Mode

- **Component Type:** CLI + Library + External Process Adapter (`parseltongue-cli-dispatcher-binary`, `parseltongue-v2-rustc-adapter`, `parseltongue-table-store-traits`, `parseltongue-core-row-types`).
- **Active Modes:** `Spec Mode` + `Delivery Mode` + `Reliability Mode`.
- **Primary Risk Surface:** Behavior-preserving dead-code removal (~4,100 LOC), bounded thread concurrency (CBM + `rustc` overlap without stdout interleaving), and deterministic companion binary provenance.

---

## 2. Executable Requirements (`REQ-RUST-210.1` – `REQ-RUST-214.1`)

### Unchanged Baseline (Must Not Regress)
- All 4 CLI verbs (`index`, `cbm`, `schema`, `sql`) and exit codes (`0` ok, `1` unrecovered failure, `2` malformed CLI/SQL, `3` not found, `4` DB/IO error) remain byte-compatible.
- DuckDB schema (`v2_edges`, `v2_build_coverage`) and every SQL block in `QUERY-REFERENCE.md` remain 100% compatible.
- Live `tokio` (`feddb7f`, `--features full`) parity: `7/7` targets succeeded, `0` failed, `level1_calls >= 16,992`, `level2_implicit_try >= 345`, `level2_mir_lifecycle >= 3,701`, non-null `byte_range` in `tokio/src/`.
- Safety floor: `#![forbid(unsafe_code)]`, `#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic))]`.

### `REQ-RUST-210.1`: Strip Call Arguments in `extract_short_symbol_name`
**WHEN** `extract_short_symbol_name` receives a MIR call expression with trailing call arguments (e.g. `FromResidual::from_residual(copy _72)`)
**THEN** it SHALL strip balanced trailing `(...)` arguments before stripping balanced `<...>` generics and extracting the final top-level `::` segment
**AND** SHALL return `"from_residual"` (never `"from_residual(copy _72)"`)
**SHALL** preserve all existing generic and plain-identifier cases (`Option::<Foo::Bar>::unwrap` -> `"unwrap"`, `foo::bar::<a::b>` -> `"bar"`, `std::vec::Vec<u8>` -> `"Vec"`, `""` -> `""`) without panicking on unbalanced brackets/parens.

### `REQ-RUST-211.1`: Typed Companion Provenance in `--version`
**WHEN** `parseltongue --version` executes
**THEN** it SHALL resolve each companion (`codebase-memory-mcp`, `rust-analyzer`) into a typed `ResolvedVendorBinary { path, source: VendorBinarySource }` (`Embedded | VendorCache | LocalBin | SystemPath | EnvOverride`)
**AND** SHALL print the real `CARGO_PKG_VERSION` (`2.0.0`) plus the exact provenance for each companion (`embedded`, `cache`, `external:<path>`, or `missing`)
**SHALL** never claim `bundled` when resolving a binary from `PATH` or `~/.local/bin`.

### `REQ-RUST-212.1`: Dead v1.x/HLD Code Removal
**WHEN** unreachable v1.x/HLD/Turso/stage-store modules and `e2e_query_cli_runner.rs` are removed from `crates/*/src`
**THEN** `cargo test --release --workspace` SHALL pass with 0 failures and 0 skipped `REQ-RUST-200.1`–`208.1` checks
**AND** total production Rust source under `crates/*/src` SHALL drop from `7,471` LOC to `<= 3,000` LOC
**SHALL** keep `docs/fixtures/*` and `v2_edges` / `v2_build_coverage` behavior unchanged.

### `REQ-RUST-213.1`: Single `cargo metadata` Call & Bounded Concurrent CBM Indexing
**WHEN** `parseltongue index [DIR] [--features F1,F2]` executes
**THEN** `RustcThirMirCollector` SHALL cache parsed `cargo metadata --no-deps` in `OnceLock` (invoking `cargo metadata` at most `1` time per `index` run instead of `2+`)
**AND** `parseltongue index` SHALL run `codebase-memory-mcp cli index_repository` on a single scoped background thread (`std::thread::scope`) concurrently with `rustc` target collection, joining cleanly before writing the final JSON report to `stdout`
**AND** on pinned `tokio` (`feddb7f`, `--features full`, warm Cargo cache), total wall-clock time SHALL be `<= 33,000 ms` (at least `15%` faster than the `39,222 ms` baseline) with identical `tokio` edge counts
**SHALL** guarantee no detached threads or interleaved `stdout` writes even if `rustc` or CBM fails.

### `REQ-RUST-214.1`: Streaming `stderr` Progress with Strict JSON `stdout`
**WHEN** `parseltongue index [DIR]` runs
**THEN** it SHALL emit concise progress lines to `stderr` (`[cbm] indexing...`, `[1/N] <target>`, `[cbm] done`)
**AND** `stdout` SHALL contain strictly one valid JSON object parseable by `serde_json::from_slice`
**SHALL** never write progress text to `stdout`.

---

## 3. Rust Design (L1 / L2 / L3 + Traits)

```text
+-----------------------------------------------------------------------+
| L1: parseltongue-core-row-types (ZERO external deps, pure data/rules) |
|   - Keep ONLY v2-graph-row-records.rs (BuildConfigIdentityKey,        |
|     EvidenceProvenanceKind, SemanticRelationKind, V2SemanticEdgeRecord|
|     V2SourceSpanRange, V2BuildCoverageRecord, V2RaOverlay* types)     |
|   - Prune dead v1.x HLD/Turso/macro/stage-pipeline modules (~3,500 LOC)|
+-----------------------------------------------------------------------+
                                  |
                                  v
+-----------------------------------------------------------------------+
| L2: parseltongue-table-store-traits (std + thiserror + L1 only)       |
|   - Keep ONLY v2-adjacency-query-port.rs (V2StoreQueryError,          |
|     V2AdjacencyQueryPort, V2AdjacencyWritePort,                       |
|     V2OverlayDiagnosticPort)                                          |
|   - Prune dead v1.x stage/HLD store ports (~530 LOC)                  |
+-----------------------------------------------------------------------+
                                  |
                                  v
+-----------------------------------------------------------------------+
| L3: parseltongue-v2-rustc-adapter (DuckDB, serde_json, std::process)  |
|   - rustc_thir_mir_collector.rs: OnceLock<serde_json::Value> metadata |
|     cache (single cargo metadata call per collector instance)         |
|   - readonly_sql_runner.rs: extract_short_symbol_name (strip (...)    |
|     then <...> then ::), execute_readonly_sql_json, schema inspector  |
|   - vendor_binary_resolver.rs: ResolvedVendorBinary { path, source }  |
|     with VendorBinarySource enum (invalid states unrepresentable)     |
|   - indexed_adjacency_store.rs + rust_analyzer_overlay.rs (unchanged) |
|   - Prune dead e2e_query_cli_runner.rs (214 LOC)                      |
+-----------------------------------------------------------------------+
                                  |
                                  v
+-----------------------------------------------------------------------+
| Binary: parseltongue-cli-dispatcher-binary (thin CLI orchestrator)    |
|   - std::thread::scope runs CBM concurrently with rustc loop          |
|   - Progress lines strictly to stderr; single JSON object to stdout   |
|   - --version renders ResolvedVendorBinary provenance                 |
+-----------------------------------------------------------------------+
```

**Reliability & Concurrency Guarantees:**
- `std::thread::scope` ensures the CBM background thread is always joined before `run_index_command` returns — zero orphaned threads, zero `'static` cloning overhead.
- `OnceLock<Result<serde_json::Value, String>>` inside `RustcThirMirCollector` avoids `RefCell` borrow hazards and is `Sync`-safe.
- `VendorBinarySource` enum makes "claimed bundled while actually on PATH" unrepresentable.

---

## 4. Verification Matrix

| req_id | test_id | test_type | assertion | metric |
| --- | --- | --- | --- | --- |
| `REQ-RUST-210.1` | `test_strip_call_arguments_short_name` | unit | `FromResidual::from_residual(copy _72)` -> `"from_residual"`; malformed parens never panic | 100% pass across 8 cases |
| `REQ-RUST-211.1` | `test_report_honest_companion_provenance` | integration | `--version` prints `2.0.0` and reports `external:` or `missing` when env overrides are set; never says `bundled` for `PATH` | exit `0`, exact string match |
| `REQ-RUST-212.1` | `cargo test --release --workspace` + LOC check | workspace gate | All `REQ-RUST-200.1`–`208.1` tests green after dead-code deletion | `crates/*/src` `<= 3,000` LOC (down from `7,471`) |
| `REQ-RUST-213.1` | `test_cache_workspace_metadata_once` + live `tokio` run | unit + benchmark | `metadata_invocations() == 1` per collector; CBM + `rustc` overlap via `std::thread::scope` | `tokio` (`feddb7f`, `--features full`) `<= 33,000 ms` (baseline `39,222 ms`) |
| `REQ-RUST-214.1` | `test_emit_stderr_progress_json_stdout` | integration | `stderr` contains `[1/` and `[cbm]`; `stdout` parses cleanly as single JSON object | exit `0`, valid JSON |

---

## 5. Implementation Plan (3 Revertible Commits, STUB -> RED -> GREEN -> REFACTOR)

1. **Commit 1 (`REQ-RUST-210.1`, `REQ-RUST-211.1` — ~40 LOC):**
   - STUB/RED: add `test_strip_call_arguments_short_name` and `test_report_honest_companion_provenance`.
   - GREEN: strip trailing balanced `(...)` in `extract_short_symbol_name`; add `ResolvedVendorBinary` + `VendorBinarySource` and wire into `version_text()`.
   - Verify: targeted tests + `clippy -D warnings`.
2. **Commit 2 (`REQ-RUST-213.1`, `REQ-RUST-214.1` — ~80 LOC):**
   - STUB/RED: add `test_cache_workspace_metadata_once` and `test_emit_stderr_progress_json_stdout`.
   - GREEN: add `OnceLock` metadata cache in `RustcThirMirCollector`, wrap CBM + `rustc` loop in `std::thread::scope`, emit `[cbm]` / `[i/N]` progress lines to `stderr`.
   - Verify: live `tokio` (`feddb7f`) timing gate (`<= 33,000 ms`) + edge count parity.
3. **Commit 3 (`REQ-RUST-212.1` — pure deletion):**
   - Remove dead v1.x/HLD/Turso modules in `parseltongue-core-row-types`, `parseltongue-table-store-traits`, and `e2e_query_cli_runner.rs` (plus update `fixture3_parity_checks.rs` if it imports `e2e_query_cli_runner`).
   - Verify: full quality gates (`cargo fmt --all -- --check`, `cargo clippy --release --workspace --all-targets -- -D warnings`, `cargo test --release --workspace`, `wc -l <= 3,000`).

---

## 6. Quality Gate Results (Current Baseline Before Refactor)

- `cargo fmt --all -- --check`: **PASS** (baseline `36d1e85ca`).
- `cargo clippy --release --workspace --all-targets -- -D warnings`: **PASS** (0 warnings).
- `cargo test --release --workspace`: **PASS** (`54 / 54` tests green).
- Live `tokio` (`feddb7f`, `--features full`): **PASS** (`7/7` targets, `0` failed, `21,038` edges, `39,222 ms`).
- Production LOC (`crates/*/src`): `7,471` LOC (target after Commit 3: `<= 3,000` LOC).

---

## 7. Open Questions

1. In Commit 3 (`REQ-RUST-212.1`), `crates/parseltongue-v2-rustc-adapter/tests/fixture3_parity_checks.rs` currently calls `execute_v2_offline_query` (from `e2e_query_cli_runner.rs`) in 1 of its 8 tests (`test_execute_end_to_end_cli_apis`). Should we migrate that 1 test to `execute_readonly_sql_json` so `e2e_query_cli_runner.rs` can be cleanly deleted too?

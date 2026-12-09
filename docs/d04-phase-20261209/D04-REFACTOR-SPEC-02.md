# D04 Executable Specification #2 — Refactor, Bug Polish & Speedup (v2.0.0)

**Target Version:** `v2.0.0` (branch `devin/1796805756-experiment`).
**Profile:** `standard` (behavior-preserving dead-code pruning + 4 verified bug/latency fixes).
**Prerequisite:** `D04-MASTER-SPEC.md` (`REQ-RUST-200.1`–`208.1`, 54/54 green, live `tokio` `feddb7f` baseline = 39.2 s / 21,038 edges).

---

## 1. Outcome

Keep the exact v2.0.0 public contract (`index`, `cbm`, `schema`, `sql`, `--help`, `--version`, `--licenses`) and `tokio` (`feddb7f`) edge accuracy while:
1. Fixing the 2 correctness bugs found in torture-testing (`target_short` leaking `(...)` args, `--version` overstating bundled status).
2. Removing ~4,100 lines of unreachable v1.x/HLD/Turso dead code so the entire codebase reflects only v2.0.0.
3. Cutting `tokio` wall-clock indexing latency by running CBM + `rustc` concurrently, caching `cargo metadata`, and streaming `stderr` progress.

## 2. Unchanged Baseline (Must Not Regress)

- **All 4 CLI verbs and exit codes (`0`–`4`)** from `D04-MASTER-SPEC.md` remain byte-compatible.
- **DuckDB schema (`v2_edges`, `v2_build_coverage`)** and every SQL block in `QUERY-REFERENCE.md` remain 100% compatible.
- **Tokio (`feddb7f`, `--features full`) parity:** `7/7` targets succeeded, `0` failed, `level1_calls >= 16,992`, `level2_implicit_try >= 345`, `level2_mir_lifecycle >= 3,701`, non-null `byte_range` in `tokio/src/`.
- **Quality floor:** zero production `unwrap`/`expect`/`panic`/`unsafe`; `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` all green.

---

## 3. Executable Contracts (`REQ-RUST-210.1` – `REQ-RUST-214.1`)

### `REQ-RUST-210.1`: Clean `target_short` / `owner_short` Without Call Arguments
**WHEN** `extract_short_symbol_name` processes a MIR call expression containing trailing arguments such as `FromResidual::from_residual(copy _72)`
**THEN** it SHALL strip trailing balanced `(...)` call arguments before stripping `<...>` generics and splitting on `::`
**AND** SHALL return `"from_residual"` (never `"from_residual(copy _72)"`)
**SHALL** preserve all existing generic-stripping cases (`Option::<Foo::Bar>::unwrap` -> `unwrap`, `foo::bar::<a::b>` -> `bar`).

### `REQ-RUST-211.1`: Honest Companion Provenance in `--version`
**WHEN** `parseltongue --version` runs
**THEN** it SHALL report the exact resolved source for each companion (`embedded`, `cache`, or `external:<path>` / `missing`) rather than claiming `bundled` when using `PATH`
**AND** SHALL print the real `CARGO_PKG_VERSION` (`2.0.0`).

### `REQ-RUST-212.1`: Dead v1.x Code Removal (Zero Behavior Regression)
**WHEN** unreachable v1.x/HLD/Turso/stage-store modules (~4,100 LOC) and `e2e_query_cli_runner.rs` are deleted
**THEN** `cargo test --workspace` SHALL pass with zero skipped v2.0.0 requirements (`REQ-RUST-200.1`–`208.1`)
**AND** total production Rust source under `crates/*/src` SHALL drop from `7,471` LOC to `<= 3,000` LOC.

### `REQ-RUST-213.1`: Concurrent CBM + `rustc` Indexing & Cached `cargo metadata`
**WHEN** `parseltongue index [DIR] [--features F1,F2]` runs
**THEN** it SHALL invoke `cargo metadata` at most once per `index` invocation
**AND** SHALL run `codebase-memory-mcp cli index_repository` concurrently on a background thread while `rustc` THIR/MIR collects targets
**AND** on pinned `tokio` (`feddb7f`, `--features full`, warm Cargo cache), total wall-clock time SHALL improve over the 39.2 s baseline while producing identical edge counts.

### `REQ-RUST-214.1`: Live `stderr` Indexing Progress (Clean `stdout` JSON)
**WHEN** `parseltongue index [DIR]` runs
**THEN** it SHALL write human-readable progress lines (`[1/N] <target>`, `[cbm] done`) to `stderr`
**AND** `stdout` SHALL remain strictly valid single-object JSON parseable by `serde_json::from_slice`.

---

## 4. Traceability Matrix

- **`REQ-RUST-210.1`** -> `test_strip_call_arguments_short_name` (unit): verifies `FromResidual::from_residual(copy _72)` -> `from_residual` + existing 6 cases.
- **`REQ-RUST-211.1`** -> `test_report_honest_companion_provenance` (integration): verifies `--version` prints `2.0.0` and reports `external:` or `missing` accurately when `PARSELTongue_CBM_BIN` / `PARSELTongue_RA_BIN` are overridden.
- **`REQ-RUST-212.1`** -> `cargo test --release --workspace` + `wc -l crates/*/src/*.rs` gate (`<= 3,000` LOC, all `REQ-RUST-200.1`–`208.1` green).
- **`REQ-RUST-213.1`** -> `test_cache_workspace_metadata_once` (unit/integration) + live `tokio` (`feddb7f`) timing comparison against 39.2 s baseline.
- **`REQ-RUST-214.1`** -> `test_emit_stderr_progress_json_stdout` (integration): verifies `stderr` contains progress markers while `stdout` parses cleanly as JSON.

---

## 5. Open Questions (Before Refactoring)

1. Should we execute this incremental refactor on the current `-Zunpretty` engine, or pivot first to one of the 3 alternative architectures (Single-pass MIR-only, `RUSTC_WRAPPER` compiler driver, or `rust-analyzer`-first + selective MIR)?

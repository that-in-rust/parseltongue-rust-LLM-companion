# v2.0.2 TDD Implementation Journal

**Spec:** [`../a01-v202-executable-specs.md`](../a01-v202-executable-specs.md)  
**Workflow:** `tdd-workflow-for-rust-stub-red-green-refactor` + `rust-agent-mega-01`

## Phase 1: STUB
- Added zero-dependency L1 types in `parseltongue-core-row-types`: `SnapshotFreshnessState`, `LookupMatchQuality`, `WorkspaceFileStamp`, `V2IndexMetadataRecord`, `V2SymbolLookupRequest`.
- Added L2 trait seam `WorkspaceFingerprintProvider` in `parseltongue-table-store-traits`.
- Stubbed `workspace_fingerprint_scanner.rs`, `execute_ranked_symbol_lookup`, and `read_snapshot_index_metadata` with `todo!()`.
- Verified `cargo check --workspace` passes cleanly.

## Phase 2: RED
- Added 9 adapter tests in `crates/parseltongue-v2-rustc-adapter/tests/v202_spec_checks.rs` and 5 CLI E2E tests in `crates/parseltongue-cli-dispatcher-binary/tests/v202_cli_e2e.rs` covering `REQ-RUST-020.2` through `REQ-RUST-023.2`.
- Confirmed all new tests failed before implementation.

## Phase 3: GREEN (and Real Bugs Caught by TDD)
- **Catch 1 (`proc-macro` synthetic `_::_DECLS` spans):** Compiling a real `proc-macro = true` crate revealed that `rustc` emits synthetic `Call` nodes under `_::_DECLS` with `no-location` spans. Handled cleanly in `parse_thir_calls` by skipping synthetic no-location calls (advancing `i = end + 1` and accounting for `synthetic_skipped` in the call-count check).
- **Catch 2 (Post-Cargo `Cargo.lock` generation):** Computing the persisted workspace stamp *before* `cargo rustc` caused fresh workspaces without an existing `Cargo.lock` to immediately appear `stale` after Cargo generated `Cargo.lock`. Fixed by capturing `post_stamp` after `cargo rustc` completes.
- Implemented per-feature `v2_index_metadata` persistence in DuckDB, zero-subprocess `freshness` checks on `sql`/`lookup`, ranked `parseltongue lookup`, and `--force` / `reused: true` fast path in `parseltongue index`.
- All 14/14 new tests passed.

## Phase 4: REFACTOR & VERIFY
- Updated `docs/parseltongue-sop/SOP.md` and `.agents/skills/parseltongue-rust-navigation/SKILL.md` to guide agents to `parseltongue lookup` first.
- Verified zero new `unsafe`, `unwrap()`, `expect()`, or `panic!()` in production crates.
- Passed `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and full `cargo test --workspace`.

# D04 v2.0.1 Hardening Specification

## 1. Rust Work Mode
- **Component:** Rust compiler adapter library (`parseltongue-v2-rustc-adapter`) + CLI orchestrator (`parseltongue-cli-dispatcher-binary`).
- **Active Modes:** `Spec Mode` + `Delivery Mode` + `Reliability Mode`.
- **Risk Focus:** Span provenance accuracy (sysroot macro leaks, non-`src/` target roots, `ra-hir` byte offsets) and graceful degradation under real-world multi-repo diversity and deliberate code deletion/breakage.

## 2. Executable Requirements

### REQ-RUST-220.1: Exclude Sysroot Macro-Definition Paths (`BUG-201-01`)
**WHEN** `rustc_thir_mir_collector` parses THIR/MIR spans whose file path points into Rust's sysroot (`library/std/...`, `library/core/...`, `library/alloc/...`, or `/rustc/...`)
**THEN** `is_workspace_source_path` SHALL reject those paths so `v2_edges` contains zero non-workspace sysroot macro-definition file paths
**AND** valid workspace calls (e.g. `main -> alert` in `src/main.rs`) SHALL remain intact.

### REQ-RUST-221.1: Index Non-`src/` Cargo Target Roots for Byte Ranges (`BUG-201-02`)
**WHEN** a workspace package defines a Cargo target whose `src_path` resides outside `<pkg>/src/` (for example `tests/no-std/test.rs` or a custom directory)
**THEN** `RustcThirMirCollector::load_source_lines` SHALL include each Cargo target's parent directory from `cargo metadata` (within `workspace_root`)
**AND** `byte_start` / `byte_end` for edges in those files SHALL be non-null and match the exact UTF-8 byte span.

### REQ-RUST-222.1: Populate UTF-8 Byte Ranges for `rust-analyzer` Broken-Code Overlay (`BUG-201-03`)
**WHEN** `RustAnalyzerExternalOverlay` emits `ra-hir` edges for a broken Rust workspace
**THEN** it SHALL compute exact UTF-8 `byte_range: Some([start, end])` from the workspace source file for every edge with valid 1-based line/column spans
**AND** out-of-bounds or unreadable spans SHALL safely yield `None` without panicking.

### REQ-RUST-223.1: 20-Repository + 6 Code-Breakage/Deletion Mutation Gate
**WHEN** the standalone single binary (`--features bundle-vendor-bins`, isolated `HOME`, zero external companions) runs across `>= 20` real Rust repositories and `6` deliberate breakage/deletion mutations (syntax error, borrowck `E0382`, type mismatch `E0308`, deleted function `E0425`, deleted module file, and invalid `Cargo.toml` with prior-build snapshot preservation)
**THEN** every clean repository SHALL exit `0` with `cbm_indexed: true` and `0` sysroot `library/std/` paths
**AND** every broken/deleted-code mutation SHALL degrade gracefully (either `ra-hir` overlay with populated byte ranges or preserved `prior-build` snapshot with explicit error diagnostic, never panicking or corrupting DuckDB)
**AND** all results and any newly discovered bugs SHALL be documented in `docs/journal/2026-12-09-v2.0.1-20-repo-and-mutation-audit.md`.

## 3. Rust Design (L1/L2/L3 + Traits)
- **L1 (`parseltongue-core-row-types`):** unchanged (`V2SemanticEdgeRecord`, `V2SourceSpanRange`).
- **L2 (`parseltongue-table-store-traits`):** unchanged (`V2AdjacencyQueryPort`, `V2AdjacencyWritePort`, `V2OverlayDiagnosticPort`).
- **L3 (`parseltongue-v2-rustc-adapter`):**
  - `rustc_thir_mir_collector.rs`: tighten `is_workspace_source_path` to reject `library/std/`, `library/core/`, `library/alloc/`, `/rustc/`; extend `load_source_lines` to collect `Path::new(target.src_path).parent()` for all package targets within `base_root`.
  - `rust_analyzer_overlay.rs`: add pure helper `compute_utf8_byte_range(lines: &[String], line_cols: [u32; 4]) -> Option<[usize; 2]>` (checked arithmetic, zero `unwrap`/`expect`/`panic`) and populate `span.byte_range` on emitted `ra-hir` edges.

## 4. Verification Matrix

| req_id | test_id | test_type | assertion | metric |
| --- | --- | --- | --- | --- |
| `REQ-RUST-220.1` | `test_exclude_sysroot_macro_paths` | integration | `pager` edges contain `0` rows starting with `library/` or `/rustc/` | `0` sysroot rows |
| `REQ-RUST-221.1` | `test_populate_non_src_target_bytes` | integration | custom target `custom_bin/app.rs` has non-null `byte_range` | `100%` non-null `byte_range` |
| `REQ-RUST-222.1` | `test_populate_overlay_byte_ranges` | integration | broken-code `ra-hir` edges have non-null `byte_range` matching source slice | `>= 1` edge with exact byte range |
| `REQ-RUST-223.1` | 20-repo + 6-mutation field harness | field/e2e | standalone single binary across 20 repos + 6 mutations | `20` repos + `6` mutations logged in `docs/journal/` |

## 5. Implementation Plan (STUB -> RED -> GREEN -> REFACTOR)
1. **RED:** Add `test_exclude_sysroot_macro_paths`, `test_populate_non_src_target_bytes`, and `test_populate_overlay_byte_ranges`; verify they fail before implementation.
2. **GREEN:** Implement the minimal fixes in `rustc_thir_mir_collector.rs` and `rust_analyzer_overlay.rs`; verify all tests pass.
3. **REFACTOR:** Run `cargo fmt --all -- --check`, `cargo clippy --release --workspace --all-targets -- -D warnings`, and `cargo test --release --workspace`.
4. **FIELD STRESS TEST:** Build the standalone single binary and run the 20-repo + 6-mutation harness; fix any new bugs discovered via TDD; log full journal in `docs/journal/2026-12-09-v2.0.1-20-repo-and-mutation-audit.md`.

## 6. Quality Gate Results
- **Additional field-discovered requirements resolved via TDD:**
  - `REQ-RUST-224.1` (`BUG-201-05`): `resolve_cargo_package_spec` disambiguates `-p` using Cargo `pkg["id"]` (`itoa` and `serde_json` now compile cleanly via `rustc` instead of falling back to `ra-hir`). Verified by `test_disambiguate_cargo_package_spec`.
  - `REQ-RUST-225.1` (`BUG-201-06`): `is_sysroot_macro_path` excludes `/lib/rustlib/src/rust/library/` (`std_detect`) and `registry/` macro expansions. Verified by `test_exclude_registry_std_detect_paths`.
  - `REQ-RUST-226.1` (`BUG-201-07`): `main.rs` aligns `ra-overlay` edge `build_config` to `ra-overlay:<target>` to prevent duplicate coverage rows.
- **`cargo fmt --all -- --check`:** PASS
- **`cargo clippy --release --workspace --all-targets -- -D warnings`:** PASS (0 warnings)
- **`cargo test --release --workspace`:** PASS (`31 / 31` tests)
- **20-Repo + 6-Mutation Standalone Field Gate:** PASS (`20 / 20` clean repos via `rustc`, `0` external leaks, `0` NULL byte ranges, `6 / 6` mutations degraded gracefully) — logged in `docs/journal/2026-12-09-v2.0.1-20-repo-and-mutation-audit.md`.

## 7. Open Questions
- None blocking `v2.0.1`; `proc-macro` target collection (`GAP-201-04`) remains tracked for a future `RUSTC_WRAPPER` milestone.

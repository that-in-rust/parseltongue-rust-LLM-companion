# A03 · D02 Executable Specifications: `rust-analyzer` Broken-Codebase CLI Wiring

## 1. Rust Work Mode

- **Component type:** CLI dispatcher (`parseltongue-cli-dispatcher-binary`) + L3 external analyzer adapter (`parseltongue-v2-rustc-adapter`) + L2 port trait (`parseltongue-table-store-traits`) + L1 records (`parseltongue-core-row-types`).
- **Active modes:** `Spec Mode` + `Delivery Mode` + `Reliability Mode`.
- **Primary risk:** Silent data loss on failed builds (`D02-00b`) and broken-file blindness in `parseltongue index` (`D02-01`).

---

## 2. Executable Requirements

| Req ID | Requirement (`WHEN ... THEN ... SHALL`) |
|---|---|
| **`REQ-RUST-011.1`** | **WHEN** `parseltongue index` runs on a target that fails `rustc` (syntax/typo, type error `E0308`, or borrowck `E0382`), **THEN** the external `rust-analyzer` LSIF overlay **SHALL** extract resolved Level 1 callable edges tagged `evidence_source = "ra-hir"` (`EvidenceProvenanceKind::RustAnalyzerHir`) with `detail_label` recording `level2=unavailable`, and **SHALL** invent zero Level 2 rows. |
| **`REQ-RUST-012.1`** | **WHEN** `parseltongue index` runs on a workspace containing both clean targets and broken targets, **THEN** clean targets **SHALL** keep fresh `rustc_thir` + `rustc_mir` shards while broken targets receive `ra-hir` shards in the same DuckDB snapshot, and `v2_build_coverage` **SHALL** report each shard's exact `evidence_source`. |
| **`REQ-RUST-013.1`** | **WHEN** `parseltongue index` points `--output` at an existing valid `.duckdb` snapshot and all targets fail `rustc` AND `rust-analyzer` yields 0 edges (or is unavailable), **THEN** the CLI **SHALL NOT** overwrite the existing `.duckdb` file and **SHALL** exit with non-zero status (`1`), preserving prior compiler facts (`D02-00b`). |
| **`REQ-RUST-014.1`** | **WHEN** a broken-crate `ra-hir` overlay shard is persisted to DuckDB, **THEN** offline CLI queries (`search`, `callees`, `callers`, `impact`) **SHALL** return those `ra-hir` edges in `<10 ms` in-process with zero compiler startup and include `evidence_source = "ra-hir"` on every row and in `build_coverage`. |
| **`REQ-RUST-015.1`** | **WHEN** D02 implementation is complete, **THEN** the workspace **SHALL** pass `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` with zero `unsafe`, zero production `unwrap`/`expect`/`panic`, and live compiled CLI binary proof on syntax (`B1`), type (`B2`), borrowck (`B3`), and mixed workspaces. |

---

## 3. Rust Design (L1 / L2 / L3 + Traits)

```mermaid
flowchart LR
    CLI["L3: parseltongue index (main.rs)"] --> LOAD["Load existing DuckDB if present"]
    CLI --> RUSTC["L3: RustcThirMirCollector (rustc THIR+MIR)"]
    RUSTC -->|"Ok"| SHARD_R["replace_build_config_edges (rustc_thir + rustc_mir)"]
    RUSTC -->|"Err (broken target)"| RA["L3: RustAnalyzerExternalOverlay (rust-analyzer lsif + diagnostics)"]
    RA -->|"L1 edges > 0"| SHARD_RA["replace_build_config_edges (ra-hir, L2=unavailable)"]
    RA -->|"0 edges / unavailable"| PRESERVE["Preserve prior shard as prior-build; never wipe valid DB"]
    SHARD_R --> STORE["L2 Trait: V2AdjacencyWritePort / V2IndexedAdjacencyStore"]
    SHARD_RA --> STORE
    PRESERVE --> STORE
    STORE --> DB[("DuckDB v2_edges + v2_build_coverage")]
```

- **L1 (`parseltongue-core-row-types`):** Zero external dependencies. Add `V2RaOverlayExtractionResult` record (plain Rust structs/vecs only; `EvidenceProvenanceKind::RustAnalyzerHir` and `PriorBuildSnapshot` already exist).
- **L2 (`parseltongue-table-store-traits`):** Extend `V2OverlayDiagnosticPort` with `collect_broken_workspace_overlay_edges(&self, workspace_root: &Path, build_config: &BuildConfigIdentityKey) -> Result<V2RaOverlayExtractionResult, V2StoreQueryError>` and `V2AdjacencyWritePort` with `mark_shard_as_prior_build`.
- **L3 (`parseltongue-v2-rustc-adapter` + `parseltongue-cli-dispatcher-binary`):** Implement LSIF JSONL parser (`parse_lsif_callable_overlay_edges` pure function + `rust-analyzer lsif`/`diagnostics` process runner) and wire into `run_index_command` with non-destructive snapshot preservation.

---

## 4. Verification Matrix

| req_id | test_id | test_type | assertion | metric |
|---|---|---|---|---|
| `REQ-RUST-011.1` | `test_extract_overlay_edges_syntax` | integration | Syntax-broken (`B1`) mini-redis yields `>0` `ra-hir` L1 edges, `0` L2 edges, and `level2=unavailable` detail | `>0` edges, `0` L2 |
| `REQ-RUST-011.1` | `test_extract_overlay_edges_typecheck` | integration | Type-broken (`B2` `E0308`) and borrowck-broken (`B3` `E0382`) yield `>0` `ra-hir` L1 edges | `>0` edges each |
| `REQ-RUST-012.1` | `test_preserve_clean_shards_mixed` | integration | Mixed clean+broken workspace keeps `rustc_thir`/`rustc_mir` for clean shard and `ra-hir` for broken shard | Both provenances in `build_coverage` |
| `REQ-RUST-013.1` | `test_preserve_snapshot_failure_nondestructive` | integration | Failed build with 0 recovery edges preserves prior DB intact and exits non-zero | Existing edge count preserved, exit != 0 |
| `REQ-RUST-014.1` | `test_query_overlay_edges_offline` | integration | Reloaded DuckDB with `ra-hir` shard answers `search`/`callees`/`impact` offline in `<10 ms` | `<10 ms` in-process |
| `REQ-RUST-015.1` | Workspace gates + live CLI proof | gate + e2e | `fmt`, `clippy -D warnings`, `cargo test --workspace`, real `parseltongue` binary on broken repos | 100% PASS |

---

## 5. Implementation Plan (STUB → RED → GREEN → REFACTOR)

1. **Phase 1 (STUB):** Add `V2RaOverlayExtractionResult` in L1, extend L2 traits, stub `collect_broken_workspace_overlay_edges`, `parse_lsif_callable_overlay_edges`, and `mark_shard_as_prior_build` with `todo!()`, verify `cargo check --workspace`.
2. **Phase 2 (RED):** Add `crates/parseltongue-v2-rustc-adapter/tests/d02_broken_overlay_checks.rs` with all 5 four-word tests; verify they fail (RED).
3. **Phase 3 (GREEN):** Implement LSIF callable edge extraction + `V2IndexedAdjacencyStore` prior-build preservation + `parseltongue index` wiring in `main.rs`; verify all tests pass (GREEN).
4. **Phase 4 (REFACTOR & LIVE PROOF):** Clean up helpers, run `cargo fmt`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and run the compiled `parseltongue` binary live on broken `B1`/`B2`/`B3`/mixed repos.

---

## 6. Quality Gate Results

| Gate / Requirement | Verification | Result |
|---|---|---|
| `cargo fmt --all -- --check` | Workspace formatting check | **PASS** |
| `cargo clippy --workspace --all-targets -- -D warnings` | Zero warnings, zero production `unwrap`/`expect`/`panic`/`unsafe` | **PASS** |
| `cargo test --workspace` | 45 tests across all crates (incl. 5 D02 adapter + 2 D02 CLI E2E + 8 Fixture 3 parity) | **PASS (45/45)** |
| `REQ-RUST-011.1` (B1 syntax, B2 `E0308`, B3 `E0382`) | Compiled `parseltongue index` live on broken `mini-redis` | **PASS** (1,569 / 1,569 / 1,572 `ra-hir` L1 edges; `level2_status = "unavailable"`) |
| `REQ-RUST-012.1` (Mixed clean + broken workspace) | `test_cli_index_broken_mixed_workspace` + `test_preserve_clean_shards_mixed` | **PASS** (`rustc_thir` + `ra-hir` coexist; `level2_status = "partial_unavailable"`) |
| `REQ-RUST-013.1` (`D02-00b` non-destructive failure) | `test_cli_preserve_snapshot_without_analyzer` + `test_preserve_snapshot_failure_nondestructive` | **PASS** (exit 1; prior DB preserved with `prior-build` provenance) |
| `REQ-RUST-014.1` (Offline query on `ra-hir` rows) | `test_query_overlay_edges_offline` + live CLI `search`/`callers` | **PASS** (`<10 ms` in-process, zero compiler startup) |

---

## 7. Open Questions

- None blocking D02. (`D02-00a` Ubuntu 22.04 CI runner glibc pin and `D02-02` `RUSTC_WRAPPER` remain in `backlog.md` outside D02 scope.)

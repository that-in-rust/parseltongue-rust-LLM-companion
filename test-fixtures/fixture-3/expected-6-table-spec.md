# Fixture 3 (`mini-redis 0.4.1`) — Hand-Reasoned Strict 6-Table Expectations

Target: `test-fixtures/fixture-3/mini-redis/` (real async Tokio workspace, 3,384 frozen L1+L2 oracle rows).

## 1. `v2_index_metadata`
- `available_features_json`: `["otel"]`
- `inactive_code_files_json`: `[]` (all 20 `src/*.rs` files are active; `otel` gates blocks inside `src/bin/server.rs`, not a whole file; `tests/*.rs` are excluded from `inactive_code_files`).
- `cbm_project_name`: populated with the canonical path-derived CBM project name.

## 2. `v2_edges` (+ views `v2_call_edges`, `v2_mir_control_flow`)
- Preserves 100% parity with all **3,384** frozen oracle rows:
  - `v2_call_edges`: **2,902** Level 1 call rows across `lib`, `cli`, `server`, `server --features otel`.
  - `v2_mir_control_flow`: **138** `ImplicitTry` (`?`) + **344** MIR lifecycle rows (157 `unwind_cleanup`, 87 `implicit_drop`, 63 `vtable_unsize`, 33 `live_guard_at_call`, 4 `negative_guard_released_before_call`).

## 3. `v2_trait_impls`
- Includes `impl Drop for DbDropGuard` (`src/db.rs`, `impl_kind = 'trait'`, `evidence_source = 'rustc_thir_verified'`, `overridden_methods = ["drop"]`).
- Includes `impl Display for Error` / `impl From<...> for Frame` and inherent `impl Db`, `impl Connection`, `impl Shutdown` (`impl_kind = 'inherent'`, `evidence_source = 'rustc_thir_verified'`).

## 4. `parseltongue inspect` Spot Checks
- `parseltongue inspect DbDropGuard`: returns `Drop` impl + `drop` outgoing calls (`Db::shutdown_purge_task`) + `ImplicitDrop`/`UnwindCleanup` edges via narrowest-span join.
- `parseltongue inspect src/bin/server.rs`: surfaces the 5 `otel` `inactive_code` diagnostics and `inactive_feature_hint` suggesting `--features otel`.

## 5. `v2_diagnostics`
- Default build: RA `inactive_code` diagnostics for the 5 `#[cfg(feature = "otel")]` regions in `src/bin/server.rs` (`evidence_source = 'rust_analyzer'`).
- Broken overlay cases (`syntax_error`, `type_error`, `borrowck_error` from `expected-dataset/broken-overlay-cases.json`): persists `rustc` error rows (`evidence_source = 'rustc'`, e.g. `E0382`) alongside RA diagnostics even when `rustc` fails completely.

## 6. Strict Schema Check
- Exactly 6 tables (`v2_edges`, `v2_ra_symbols`, `v2_ra_references`, `v2_trait_impls`, `v2_diagnostics`, `v2_index_metadata`) and 2 views (`v2_call_edges`, `v2_mir_control_flow`).

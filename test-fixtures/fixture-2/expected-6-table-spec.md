# Fixture 2 (`codec-macro` + `codec-core`) — Hand-Reasoned Strict 6-Table Expectations

Target: `test-fixtures/fixture-2/` (2-crate workspace, zero external crates).

## 1. `v2_index_metadata`
- `available_features_json`: `["audit", "serde_mode"]`
- Under default features: `inactive_code_files_json` includes `"codec-core/src/serde_bridge.rs"`, and **MUST NOT** include `"codec-core/tests/smoke.rs"`.
- Under `--features audit,serde_mode`: `inactive_code_files_json` is `[]` (never falsely flags `codec-core/src/lib.rs` or `codec-core/src/serde_bridge.rs`).
- After `parseltongue reindex .` (default features) following `--features audit,serde_mode`: fresh store contains **zero** `audit` or `serde_mode` rows.

## 2. `v2_edges` (+ views `v2_call_edges`, `v2_mir_control_flow`)
- Default build:
  - `codec_core::{impl#0}::new` (`FastCodec::new`) -> `Mutex::new` (`DirectFnDefCall`)
  - `codec_core::{impl#1}::default` (`Default for FastCodec`) -> `FastCodec::new` (`DirectFnDefCall`)
  - `codec_core::{impl#2}::encode` (`Codec for FastCodec`) -> `Mutex::lock`, `Result::map_err`, `FromResidual::from_residual` (`ImplicitTry`), `Vec::with_capacity`, `Vec::extend_from_slice`, `ImplicitDrop` (`MutexGuard`), `UnwindCleanup`.
  - `codec_core::{impl#3}::encode` (`Codec for CompactCodec`) -> `slice::iter`, `Iterator::copied`, `Iterator::rev`, `Iterator::collect`.
  - `encode_with_default` -> `Codec::is_compact`, `Codec::encode`.
- `--features audit` adds:
  - `LiveGuardAtCall` in `FastCodec::encode` holding `MutexGuard` across `audit_log`.
- `--features serde_mode` adds:
  - `serde_bridge::encode_framed_json` -> `Codec::encode`, `ImplicitTry` (`?`), `Vec::with_capacity`, `Vec::push`, `Vec::extend_from_slice`.

## 3. `v2_trait_impls`
- `impl FastCodec` (`impl_kind = 'inherent'`, `evidence_source = 'rustc_thir_verified'`, `overridden_methods = ["new"]`, `line_start..=line_end`).
- `impl Default for FastCodec` (`impl_kind = 'trait'`, `evidence_source = 'rustc_thir_verified'`, `overridden_methods = ["default"]`).
- `impl Codec for FastCodec` (`impl_kind = 'trait'`, `evidence_source = 'rustc_thir_verified'`, `overridden_methods = ["encode"]`, `inherited_default_methods = ["is_compact"]`, `default_methods_status = 'enumerated'`).
- `impl Codec for CompactCodec` (`impl_kind = 'trait'`, `evidence_source = 'rustc_thir_verified'`, `overridden_methods = ["encode", "is_compact"]`, `inherited_default_methods = []`, `default_methods_status = 'enumerated'`).
- Macro-derived `#[derive(CodecTag)]` inherent impls (`codec_tag`) recorded as `impl_kind = 'macro_expanded'`, `evidence_source = 'rustc_thir_macro_impl'`.

## 4. `parseltongue inspect FastCodec` (under `--features audit`)
- Returns `FastCodec` definition + `verified_impls` (`FastCodec` inherent, `Default for FastCodec`, `Codec for FastCodec`) + `calls.outgoing` (including `Mutex::new`, `Mutex::lock`, `audit_log` resolved via narrowest-span join) + `mir_hazards.lock_guards_held` (`LiveGuardAtCall` across `audit_log`) + `mir_hazards.implicit_try` (`?`).

## 5. `v2_diagnostics`
- Clean build: `0` rows (no `Catalog Error`).
- Broken mid-edit build (`E0382` / `E0053`): persists `rustc` error rows (`evidence_source = 'rustc'`) even when all targets fail compilation.

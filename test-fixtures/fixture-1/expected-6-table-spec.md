# Fixture 1 (`itoa-fixture`) — Hand-Reasoned Strict 6-Table Expectations

Target: `test-fixtures/fixture-1/itoa/` (single `lib` crate, zero external crates).

## 1. `v2_index_metadata`
- `available_features_json`: `["no-panic"]`
- `inactive_code_files_json`: `[]` under default features (`src/lib.rs` has active edges; only the `#[cfg(feature = "no-panic")]` item inside it is feature-gated).
- `features_csv`: `""` (default) or `"no-panic"` (with `--features no-panic`).

## 2. `v2_edges` (+ views `v2_call_edges`, `v2_mir_control_flow`)
- Default build:
  - `Buffer::default` -> `Buffer::new` (`DirectFnDefCall`)
  - `Buffer::format` -> `private::Sealed::write` (`DirectFnDefCall`)
  - Macro-expanded `Sealed::write` for `{u8, u16, u32, u64}` -> `write_unsigned` (`DirectFnDefCall`)
  - `write_unsigned` -> `core::str::from_utf8` (`DirectFnDefCall`)
- `--features no-panic` build adds:
  - `format_no_panic` -> `Buffer::new`, `Buffer::format`, `ToString::to_string` (`DirectFnDefCall`) + `ImplicitDrop` / `UnwindCleanup` on `String`.

## 3. `v2_trait_impls`
- Explicit trait impl: `impl Default for Buffer` (`impl_kind = 'trait'`, `evidence_source = 'rustc_thir_verified'`, `overridden_methods = ["default"]`).
- Inherent impl: `impl Buffer` (`impl_kind = 'inherent'`, `evidence_source = 'rustc_thir_verified'`, `overridden_methods = ["new", "format"]`).
- Macro-generated impls (4 `Sealed::write` blocks from `impl_unsigned!(u8, u16, u32, u64)`): `impl_kind = 'macro_expanded'`, `evidence_source = 'rustc_thir_macro_impl'`, macro call-site span in `src/lib.rs`, `overridden_methods = ["write"]`.

## 4. `v2_ra_symbols` & `v2_ra_references`
- Defines `Buffer`, `Integer`, `Sealed`, `write_unsigned`, `Buffer::new`, `Buffer::format`.

## 5. `v2_diagnostics`
- **0 rows** on clean build (table MUST exist; `SELECT COUNT(*) FROM v2_diagnostics` returns `0` with exit code `0`).

## 6. Strict Schema Check
- Exactly 6 tables (`v2_edges`, `v2_ra_symbols`, `v2_ra_references`, `v2_trait_impls`, `v2_diagnostics`, `v2_index_metadata`) and 2 views (`v2_call_edges`, `v2_mir_control_flow`).
- Zero legacy tables (`v2_build_coverage`, `v2_workspace_files`) and zero legacy views (`v2_ra_diagnostics`).

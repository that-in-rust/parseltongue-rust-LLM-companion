# Fixture 1 — Leaf Crate + Macro-Expanded Trait Impls + Zero-Diagnostic Gate

Self-contained `itoa-fixture` leaf crate (`test-fixtures/fixture-1/itoa/`) with zero symlinks and zero external dependencies:
- Inherent `impl Buffer` (`new`, `format`) and explicit `impl Default for Buffer`.
- 4 `macro_rules!`-generated `impl private::Sealed for {u8, u16, u32, u64}` blocks (plus `impl Integer`), testing `impl_kind = 'macro_expanded'` and `evidence_source = 'rustc_thir_macro_impl'` in `v2_trait_impls`.
- Optional `no-panic` Cargo feature (`available_features_json = ["no-panic"]`).
- Zero compiler warnings (testing unconditional 0-row `v2_diagnostics` in the strict 6-table schema with no DuckDB `Catalog Error`).

See [`expected-6-table-spec.md`](./expected-6-table-spec.md) for the hand-reasoned 6-table contract.

# Fixture 1 (`itoa-fixture`) — Concrete 6-Table Snapshot

Source: [`itoa/src/lib.rs`](./itoa/src/lib.rs) (67 lines, default build, zero warnings, zero external crates).

## Table 1: `v2_edges` (and views `v2_call_edges`, `v2_mir_control_flow`)

| build_config | features_csv | crate_name | owner | owner_short | relation | target | target_short | file_path | line_start | evidence_source |
|---|---|---|---|---|---|---|---|---|---|---|
| `default:itoa-fixture:lib` | `""` | `itoa_fixture` | `itoa_fixture::{impl#0}::default` | `default` | `direct_fn_def` | `itoa_fixture::Buffer::new` | `new` | `src/lib.rs` | 12 | `rustc_thir` |
| `default:itoa-fixture:lib` | `""` | `itoa_fixture` | `itoa_fixture::{impl#1}::format` | `format` | `direct_fn_def` | `itoa_fixture::private::Sealed::write` | `write` | `src/lib.rs` | 22 | `rustc_thir` |
| `default:itoa-fixture:lib` | `""` | `itoa_fixture` | `itoa_fixture::write_unsigned` | `write_unsigned` | `direct_fn_def` | `core::str::from_utf8` | `from_utf8` | `src/lib.rs` | 44 | `rustc_thir` |
| `default:itoa-fixture:lib` | `""` | `itoa_fixture` | `itoa_fixture::write_unsigned` | `write_unsigned` | `direct_fn_def` | `core::result::Result::unwrap_or` | `unwrap_or` | `src/lib.rs` | 44 | `rustc_thir` |
| `default:itoa-fixture:lib` | `""` | `itoa_fixture` | `itoa_fixture::{impl#4}::write` *(u8)* | `write` | `direct_fn_def` | `itoa_fixture::write_unsigned` | `write_unsigned` | `src/lib.rs` | 54 | `rustc_thir` |
| `default:itoa-fixture:lib` | `""` | `itoa_fixture` | `itoa_fixture::{impl#6}::write` *(u16)* | `write` | `direct_fn_def` | `itoa_fixture::write_unsigned` | `write_unsigned` | `src/lib.rs` | 54 | `rustc_thir` |
| `default:itoa-fixture:lib` | `""` | `itoa_fixture` | `itoa_fixture::{impl#8}::write` *(u32)* | `write` | `direct_fn_def` | `itoa_fixture::write_unsigned` | `write_unsigned` | `src/lib.rs` | 54 | `rustc_thir` |
| `default:itoa-fixture:lib` | `""` | `itoa_fixture` | `itoa_fixture::{impl#10}::write` *(u64)* | `write` | `direct_fn_def` | `itoa_fixture::write_unsigned` | `write_unsigned` | `src/lib.rs` | 54 | `rustc_thir` |

*(With `--features no-panic`, adds `features_csv = "no-panic"` rows for `format_no_panic` at `src/lib.rs:65-66` calling `Buffer::new`, `Buffer::format`, `ToString::to_string`, plus `v2_mir_control_flow` `implicit_drop` / `unwind_cleanup` on `String`.)*

## Table 2: `v2_trait_impls`

| trait_name | impl_type | impl_kind | impl_header | file_path | line_start | line_end | overridden_methods_json | inherited_default_methods_json | default_methods_status | evidence_source |
|---|---|---|---|---|---|---|---|---|---|---|
| `""` | `{impl#2}` *(Clone)* | `macro_expanded` | `#[derive(Clone)] ({impl#2})` | `src/lib.rs` | 5 | 7 | `["clone"]` | `[]` | `not_applicable` | `rustc_thir_macro_impl` |
| `Default` | `Buffer` | `trait` | `impl Default for Buffer` | `src/lib.rs` | 10 | 14 | `["default"]` | `[]` | `external_trait_defaults_not_enumerated` | `rustc_thir_verified` |
| `""` | `Buffer` | `inherent` | `impl Buffer` | `src/lib.rs` | 16 | 24 | `["new","format"]` | `[]` | `not_applicable` | `rustc_thir_verified` |
| `""` | `{impl#4}` *(u8)* | `macro_expanded` | `impl_unsigned! ({impl#4})` | `src/lib.rs` | 54 | 54 | `["write"]` | `[]` | `not_applicable` | `rustc_thir_macro_impl` |
| `""` | `{impl#6}` *(u16)* | `macro_expanded` | `impl_unsigned! ({impl#6})` | `src/lib.rs` | 54 | 54 | `["write"]` | `[]` | `not_applicable` | `rustc_thir_macro_impl` |
| `""` | `{impl#8}` *(u32)* | `macro_expanded` | `impl_unsigned! ({impl#8})` | `src/lib.rs` | 54 | 54 | `["write"]` | `[]` | `not_applicable` | `rustc_thir_macro_impl` |
| `""` | `{impl#10}` *(u64)* | `macro_expanded` | `impl_unsigned! ({impl#10})` | `src/lib.rs` | 54 | 54 | `["write"]` | `[]` | `not_applicable` | `rustc_thir_macro_impl` |

> **Schema Lesson:** All 4 `macro_rules!` `Sealed::write` impls share `(src/lib.rs, line 54)`, so macro impl deduplication MUST key on compiler `{impl#N}` identity, not `(file_path, line_start)`.

## Table 3: `v2_ra_symbols`

| symbol_short | module_path | symbol_kind | def_file | def_line | evidence_source |
|---|---|---|---|---|---|
| `Buffer` | `itoa_fixture` | `struct` | `src/lib.rs` | 6 | `rust_analyzer_lsif` |
| `new` | `itoa_fixture::Buffer` | `function` | `src/lib.rs` | 17 | `rust_analyzer_lsif` |
| `format` | `itoa_fixture::Buffer` | `method` | `src/lib.rs` | 21 | `rust_analyzer_lsif` |
| `Integer` | `itoa_fixture` | `trait` | `src/lib.rs` | 26 | `rust_analyzer_lsif` |
| `Sealed` | `itoa_fixture::private` | `trait` | `src/lib.rs` | 29 | `rust_analyzer_lsif` |
| `write_unsigned` | `itoa_fixture` | `function` | `src/lib.rs` | 34 | `rust_analyzer_lsif` |

## Table 4: `v2_ra_references`

| symbol_short | file_path | line_start | col_start | is_definition |
|---|---|---|---|---|
| `Buffer` | `src/lib.rs` | 6 | 12 | `true` |
| `Buffer` | `src/lib.rs` | 10 | 18 | `false` |
| `Buffer` | `src/lib.rs` | 16 | 6 | `false` |
| `Integer` | `src/lib.rs` | 21 | 22 | `false` |
| `Sealed` | `src/lib.rs` | 26 | 29 | `false` |

## Table 5: `v2_diagnostics`

| crate_name | file_path | line_start | severity | code | message | evidence_source |
|---|---|---|---|---|---|---|
| `itoa-fixture` | `src/lib.rs` | 63 | `weak_warning` | `RaLint("inactive_code", WeakWarning)` | `code is inactive due to #[cfg] directives: no-panic is disabled` | `rust_analyzer` |

## Table 6: `v2_index_metadata`

| features_csv | freshness | available_features_json | inactive_code_files_json | cbm_project_name | ra_lsif_status | ra_diagnostics_status |
|---|---|---|---|---|---|---|
| `""` | `current` | `["no-panic"]` | `[]` | `...test-fixtures-fixture-1-itoa` | `ok` | `ok` |

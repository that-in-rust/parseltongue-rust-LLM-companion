# Fixture 2 (`codec-macro` + `codec-core`) — Concrete 6-Table Snapshot

Sources: [`codec-macro/src/lib.rs`](./codec-macro/src/lib.rs), [`codec-core/src/lib.rs`](./codec-core/src/lib.rs), [`codec-core/src/serde_bridge.rs`](./codec-core/src/serde_bridge.rs), [`codec-core/tests/smoke.rs`](./codec-core/tests/smoke.rs).
Shown below for `--features audit,serde_mode` (with default-feature differences noted inline).

## Table 1: `v2_edges` (and views `v2_call_edges`, `v2_mir_control_flow`)

| build_config | features_csv | crate_name | owner | relation | target_short | file_path | line_start | evidence_source |
|---|---|---|---|---|---|---|---|---|
| `default:codec-macro:proc-macro` | `""` | `codec_macro` | `codec_macro::derive_codec_tag` | `direct_fn_def` | `to_string` / `parse` | `codec-macro/src/lib.rs` | 6–14 | `rustc_thir` |
| `audit+serde_mode:codec-core:lib` | `audit,serde_mode` | `codec_core` | `codec_core::{impl#0}::new` | `direct_fn_def` | `Mutex::new` | `codec-core/src/lib.rs` | 29 | `rustc_thir` |
| `audit+serde_mode:codec-core:lib` | `audit,serde_mode` | `codec_core` | `codec_core::{impl#1}::default` | `direct_fn_def` | `FastCodec::new` | `codec-core/src/lib.rs` | 36 | `rustc_thir` |
| `audit+serde_mode:codec-core:lib` | `audit,serde_mode` | `codec_core` | `codec_core::{impl#2}::encode` | `direct_fn_def` | `Mutex::lock` | `codec-core/src/lib.rs` | 42 | `rustc_thir` |
| `audit+serde_mode:codec-core:lib` | `audit,serde_mode` | `codec_core` | `<impl at codec-core/src/lib.rs:40:1: 40:25>::encode` | `implicit_try` | `FromResidual::from_residual` | `codec-core/src/lib.rs` | 42 | `rustc_mir` |
| `audit+serde_mode:codec-core:lib` | `audit,serde_mode` | `codec_core` | `codec_core::{impl#2}::encode` | `direct_fn_def` | `audit_log` | `codec-core/src/lib.rs` | 48 | `rustc_thir` |
| `audit+serde_mode:codec-core:lib` | `audit,serde_mode` | `codec_core` | `<impl at codec-core/src/lib.rs:40:1: 40:25>::encode` | `live_guard_at_call` | `MutexGuard -> audit_log` | `codec-core/src/lib.rs` | 48 | `rustc_mir` |
| `audit+serde_mode:codec-core:lib` | `audit,serde_mode` | `codec_core` | `<impl at codec-core/src/lib.rs:40:1: 40:25>::encode` | `implicit_drop` | `MutexGuard<usize>` | `codec-core/src/lib.rs` | 52 | `rustc_mir` |
| `audit+serde_mode:codec-core:lib` | `audit,serde_mode` | `codec_core` | `<impl at codec-core/src/lib.rs:40:1: 40:25>::encode` | `unwind_cleanup` | `MutexGuard<usize>` | `codec-core/src/lib.rs` | 48 | `rustc_mir` |
| `audit+serde_mode:codec-core:lib` | `audit,serde_mode` | `codec_core` | `codec_core::{impl#3}::encode` | `direct_fn_def` | `collect` | `codec-core/src/lib.rs` | 63 | `rustc_thir` |
| `audit+serde_mode:codec-core:lib` | `audit,serde_mode` | `codec_core` | `codec_core::encode_with_default` | `direct_fn_def` | `Codec::is_compact` / `Codec::encode` | `codec-core/src/lib.rs` | 77–80 | `rustc_thir` |
| `audit+serde_mode:codec-core:lib` | `audit,serde_mode` | `codec_core` | `codec_core::serde_bridge::encode_framed_json` | `direct_fn_def` | `Codec::encode` | `codec-core/src/serde_bridge.rs` | 4 | `rustc_thir` |
| `audit+serde_mode:codec-core:lib` | `audit,serde_mode` | `codec_core` | `codec_core::serde_bridge::encode_framed_json` | `implicit_try` | `FromResidual::from_residual` | `codec-core/src/serde_bridge.rs` | 4 | `rustc_mir` |

## Table 2: `v2_trait_impls`

| trait_name | impl_type | impl_kind | impl_header | file_path | line_start | line_end | overridden_methods_json | inherited_default_methods_json | default_methods_status | evidence_source |
|---|---|---|---|---|---|---|---|---|---|---|
| `""` | `FastCodec` | `macro_expanded` | `#[derive(CodecTag)]` | `codec-core/src/lib.rs` | 21 | 21 | `["codec_tag"]` | `[]` | `not_applicable` | `rustc_thir_macro_impl` |
| `""` | `FastCodec` | `inherent` | `impl FastCodec` | `codec-core/src/lib.rs` | 26 | 32 | `["new"]` | `[]` | `not_applicable` | `rustc_thir_verified` |
| `Default` | `FastCodec` | `trait` | `impl Default for FastCodec` | `codec-core/src/lib.rs` | 34 | 38 | `["default"]` | `[]` | `external_trait_defaults_not_enumerated` | `rustc_thir_verified` |
| `Codec` | `FastCodec` | `trait` | `impl Codec for FastCodec` | `codec-core/src/lib.rs` | 40 | 53 | `["encode"]` | `["is_compact"]` | `enumerated` | `rustc_thir_verified` |
| `""` | `CompactCodec` | `macro_expanded` | `#[derive(CodecTag)]` | `codec-core/src/lib.rs` | 55 | 55 | `["codec_tag"]` | `[]` | `not_applicable` | `rustc_thir_macro_impl` |
| `Codec` | `CompactCodec` | `trait` | `impl Codec for CompactCodec` | `codec-core/src/lib.rs` | 58 | 69 | `["encode","is_compact"]` | `[]` | `enumerated` | `rustc_thir_verified` |

> **Schema Lesson:** Notice how `FastCodec::new` (line 29) falls inside `[26..=32]` (`inherent`), `FastCodec::default` (line 36) falls inside `[34..=38]`, and `FastCodec::encode` + `LiveGuardAtCall` (lines 42–52) fall inside `[40..=53]`. Narrowest-span containment joins all three compiler `{impl#N}` / `<impl at file:line>` owners directly to `FastCodec`!

## Table 3: `v2_ra_symbols` (default-feature RA scope)

| symbol_short | module_path | symbol_kind | def_file | def_line | evidence_source |
|---|---|---|---|---|---|
| `derive_codec_tag` | `codec_macro` | `function` | `codec-macro/src/lib.rs` | 5 | `rust_analyzer_lsif` |
| `CodecError` | `codec_core` | `enum` | `codec-core/src/lib.rs` | 8 | `rust_analyzer_lsif` |
| `Codec` | `codec_core` | `trait` | `codec-core/src/lib.rs` | 13 | `rust_analyzer_lsif` |
| `FastCodec` | `codec_core` | `struct` | `codec-core/src/lib.rs` | 22 | `rust_analyzer_lsif` |
| `CompactCodec` | `codec_core` | `struct` | `codec-core/src/lib.rs` | 56 | `rust_analyzer_lsif` |
| `encode_with_default` | `codec_core` | `function` | `codec-core/src/lib.rs` | 76 | `rust_analyzer_lsif` |

> **Schema Lesson:** `serde_bridge::encode_framed_json` and `audit_log` are **absent** from `v2_ra_symbols` (because RA runs under default features) even though they ARE present in `v2_edges` under `--features audit,serde_mode`. Therefore `inspect` MUST resolve symbols from `v2_edges` even when `v2_ra_symbols` has 0 rows!

## Table 4: `v2_ra_references`

| symbol_short | file_path | line_start | col_start | is_definition |
|---|---|---|---|---|
| `Codec` | `codec-core/src/lib.rs` | 13 | 11 | `true` |
| `Codec` | `codec-core/src/lib.rs` | 40 | 6 | `false` |
| `Codec` | `codec-core/src/lib.rs` | 58 | 6 | `false` |
| `FastCodec` | `codec-core/src/lib.rs` | 26 | 6 | `false` |
| `FastCodec` | `codec-core/src/lib.rs` | 34 | 18 | `false` |
| `FastCodec` | `codec-core/src/lib.rs` | 40 | 16 | `false` |

## Table 5: `v2_diagnostics`

| crate_name | file_path | line_start | severity | code | message | evidence_source |
|---|---|---|---|---|---|---|
| `codec-core` | `codec-core/src/lib.rs` | 4 | `weak_warning` | `RaLint("inactive_code", WeakWarning)` | `code is inactive due to #[cfg] directives: serde_mode is disabled` | `rust_analyzer` |
| `codec-core` | `codec-core/src/lib.rs` | 47 | `weak_warning` | `RaLint("inactive_code", WeakWarning)` | `code is inactive due to #[cfg] directives: audit is disabled` | `rust_analyzer` |
| `codec-core` | `codec-core/src/lib.rs` | 71 | `weak_warning` | `RaLint("inactive_code", WeakWarning)` | `code is inactive due to #[cfg] directives: audit is disabled` | `rust_analyzer` |
| `codec-core` | `codec-core/tests/smoke.rs` | 3 | `weak_warning` | `RaLint("inactive_code", WeakWarning)` | `code is inactive due to #[cfg] directives: audit is disabled` | `rust_analyzer` |

*(On a broken mid-edit repo with `E0382` / `E0053`, `v2_diagnostics` additionally persists `evidence_source = 'rustc'` error rows even if all targets fail compilation.)*

## Table 6: `v2_index_metadata`

| mode | features_csv | freshness | available_features_json | inactive_code_files_json | cbm_project_name |
|---|---|---|---|---|---|
| Default `index` | `""` | `current` | `["audit","serde_mode"]` | `["codec-core/src/serde_bridge.rs"]` *(never `tests/smoke.rs`)* | `...test-fixtures-fixture-2` |
| `--features audit,serde_mode` | `audit,serde_mode` | `current` | `["audit","serde_mode"]` | `[]` *(never false-positives `lib.rs` or `serde_bridge.rs`)* | `...test-fixtures-fixture-2` |
| Clean `reindex` (default) | `""` | `current` | `["audit","serde_mode"]` | `["codec-core/src/serde_bridge.rs"]` *(0 leftover `audit`/`serde_mode` rows)* | `...test-fixtures-fixture-2` |

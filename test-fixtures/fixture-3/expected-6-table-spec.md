# Fixture 3 (`mini-redis 0.4.1`) — Concrete 6-Table Representative Snapshot

Source: [`mini-redis/`](./mini-redis/) (20 `src/*.rs` files, 3,384 frozen L1+L2 oracle rows in [`expected-dataset/`](./expected-dataset/)).

## Table 1: `v2_edges` (2,564 default-build rows; 3,384 full multi-target/feature frozen oracle rows: `v2_call_edges` = 2,902, `v2_mir_control_flow` = 482)

| build_config | features_csv | crate_name | owner | relation | target_short | file_path | line_start | evidence_source |
|---|---|---|---|---|---|---|---|---|
| `default:mini-redis:lib` | `""` | `mini_redis` | `mini_redis::db::{impl#N}::drop` (`DbDropGuard`) | `direct_fn_def` | `shutdown_purge_task` | `src/db.rs` | ~150 | `rustc_thir` |
| `default:mini-redis:lib` | `""` | `mini_redis` | `mini_redis::db::Db::get` | `live_guard_at_call` | `MutexGuard` | `src/db.rs` | — | `rustc_mir` |
| `default:mini-redis:lib` | `""` | `mini_redis` | `mini_redis::connection::Connection::read_frame` | `implicit_try` | `FromResidual::from_residual` | `src/connection.rs` | — | `rustc_mir` |
| `default:mini-redis:lib` | `""` | `mini_redis` | `mini_redis::cmd::Command::apply` | `vtable_unsize` | `dyn Error` / `dyn AsyncWrite` | `src/cmd/...` | — | `rustc_mir` |
| `otel:mini-redis:bin:mini-redis-server` | `otel` | `mini_redis_server` | `mini_redis_server::set_up_logging` | `direct_fn_def` | `opentelemetry_jaeger::new_pipeline` | `src/bin/server.rs` | — | `rustc_thir` |

## Table 2: `v2_trait_impls` (representative rows)

| trait_name | impl_type | impl_kind | impl_header | file_path | overridden_methods_json | inherited_default_methods_json | default_methods_status | evidence_source |
|---|---|---|---|---|---|---|---|---|
| `Drop` | `DbDropGuard` | `trait` | `impl Drop for DbDropGuard` | `src/db.rs` | `["drop"]` | `[]` | `external_trait_defaults_not_enumerated` | `rustc_thir_verified` |
| `""` | `Db` | `inherent` | `impl Db` | `src/db.rs` | `["new","get","set",...]` | `[]` | `not_applicable` | `rustc_thir_verified` |
| `""` | `Connection` | `inherent` | `impl Connection` | `src/connection.rs` | `["new","read_frame","write_frame",...]` | `[]` | `not_applicable` | `rustc_thir_verified` |
| `Display` | `Error` | `trait` | `impl fmt::Display for Error` | `src/frame.rs` | `["fmt"]` | `[]` | `external_trait_defaults_not_enumerated` | `rustc_thir_verified` |

## Table 3 & 4: `v2_ra_symbols` & `v2_ra_references`
- Populated from RA LSIF (`11,399` vertices / `14,604` edges in `expected-dataset/manifest.json`), defining `Db`, `DbDropGuard`, `Connection`, `Frame`, `Command`, `Shutdown`, `Listener`, `Handler`, etc.

## Table 5: `v2_diagnostics`

| crate_name | file_path | severity | code | message | evidence_source |
|---|---|---|---|---|---|
| `mini-redis` | `src/bin/server.rs` | `hint` | `inactive-code` | 5 `#[cfg(feature = "otel")]` regions disabled under default features | `rust_analyzer` |
| *(broken-overlay cases)* | `src/...` | `error` | `E0382` / `E0308` / syntax | Persisted from `cargo check --message-format=json` when `rustc` fails | `rustc` |

## Table 6: `v2_index_metadata`

| features_csv | freshness | available_features_json | inactive_code_files_json | cbm_project_name | ra_lsif_status | ra_diagnostics_status |
|---|---|---|---|---|---|---|
| `""` | `current` | `["otel"]` | `[]` *(all 20 `src/*.rs` active; `tests/*.rs` excluded)* | `...test-fixtures-fixture-3-mini-redis` | `ok` | `ok` |

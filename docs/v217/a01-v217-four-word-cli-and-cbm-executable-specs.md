# Parseltongue v2.1.7 — Four-Word CLI, CBM Bridge & Surfaced MIR Hazards

- **Status:** In Progress (STUB -> RED -> GREEN -> REFACTOR -> VERIFY)
- **Version target:** `2.1.7`
- **Branch:** `devin/v217-four-word-cli`
- **Deferred to v2.1.8:** Storing MIR basic-block control-flow edges and cross-function path checking.

## Outcome

1. Every Parseltongue CLI subcommand is an explicit four-word (`a_b_c_d`) command with no legacy short aliases.
2. Codebase Memory (CBM) is genuinely linked to the workspace snapshot: its exact project name is parsed from `index_repository` output, stored in DuckDB, and auto-injected into first-class wide-map commands and `run_codebase_memory_tool`.
3. `check_function_mir_hazards` (and `inspect_symbol_full_context`) no longer discards `negative_guard_released_before_call` rows and includes a concise, readable `hazard_summary` alongside structured JSON buckets.

## Executable Requirements

### REQ-RUST-280.1 — Surfaced MIR Guard Release & Readable Hazard Summary
- **WHEN** `execute_symbol_hazards` aggregates MIR rows for a symbol or file containing `negative_guard_released_before_call` edges,
- **THEN** `hazard_bucket_for_relation` SHALL map `negative_guard_released_before_call` to the `lock_guards_released` bucket (included in default `all` and `--kind guard` filters) instead of discarding it,
- **AND** `execute_symbol_hazards` SHALL include a `hazard_summary` array of concise human/LLM-readable strings built via pure functional iterator pipelines summarizing panics, held guards, guards proved released before calls, implicit `?` exits, vtable/slice unsizes, and guard/resource drops,
- **AND** `inspect_symbol_full_context` SHALL preserve `lock_guards_released` and `hazard_summary` inside its `mir_hazards` section.

### REQ-RUST-281.1 — Fixed Codebase Memory Bridge & First-Class Wide-Map Commands
- **WHEN** `index_workspace_code_graph` or `rebuild_workspace_code_graph` runs `codebase-memory-mcp cli index_repository`,
- **THEN** Parseltongue SHALL parse the JSON stdout (`project`, `nodes`, `edges`, `status`) to persist CBM's actual reported `project` name in `v2_index_metadata.cbm_project_name` (falling back to canonical path derivation only when a stub binary emits non-JSON stdout with exit code 0),
- **AND** WHEN a caller runs `show_workspace_architecture_map`, `search_workspace_code_graph`, `trace_workspace_call_path`, or `run_codebase_memory_tool`,
- **THEN** Parseltongue SHALL read `cbm_project_name` from `<WORKSPACE>/.parseltongue/graph.duckdb` (when available) and automatically inject `--project <cbm_project_name>` for project-scoped CBM tools whenever the caller did not already pass `--project` or raw JSON arguments.

### REQ-RUST-282.1 — Pure Four-Word (`a_b_c_d`) CLI Command Surface
- **WHEN** a user or LLM invokes `parseltongue <SUBCOMMAND>`,
- **THEN** every supported subcommand SHALL consist of exactly four underscore-separated lowercase words (`a_b_c_d`):
  - `index_workspace_code_graph`
  - `rebuild_workspace_code_graph`
  - `manage_workspace_index_config`
  - `show_workspace_architecture_map`
  - `search_workspace_code_graph`
  - `trace_workspace_call_path`
  - `run_codebase_memory_tool`
  - `find_symbol_exact_definition`
  - `list_symbol_incoming_callers`
  - `list_symbol_outgoing_callees`
  - `list_trait_type_implementations`
  - `list_symbol_reference_sites`
  - `list_file_symbol_outline`
  - `check_feature_cfg_gates`
  - `list_workspace_compiler_diagnostics`
  - `check_function_mir_hazards`
  - `inspect_symbol_full_context`
  - `run_readonly_sql_query`
  - `show_duckdb_graph_schema`
  - `show_agent_operating_guide`
- **AND** legacy short commands (`index`, `reindex`, `config`, `def`, `lookup`, `callers`, `callees`, `impls`, `refs`, `outline`, `cfg`, `diag`, `hazards`, `inspect`, `sql`, `schema`, `cbm`, `sop`) SHALL be rejected with exit code 2 and usage text,
- **AND** workspace version SHALL be `2.1.7` and `SOP.md`, `SKILL.md`, `README.md`, and `example_queries` SHALL teach only the four-word commands.

## Test Matrix

| Req ID | Verification Target | Test File |
|---|---|---|
| REQ-RUST-280.1 | `lock_guards_released` bucket + `--kind guard` + `hazard_summary` | `crates/parseltongue-v2-rustc-adapter/tests/v217_guard_release_and_summary.rs` |
| REQ-RUST-281.1 | CBM stdout JSON project parsing, auto `--project` injection, 3 wide-map commands | `crates/parseltongue-cli-dispatcher-binary/tests/v217_four_word_cli_and_cbm_e2e.rs` |
| REQ-RUST-282.1 | All 20 four-word commands pass; legacy short commands return exit 2; version 2.1.7 | `crates/parseltongue-cli-dispatcher-binary/tests/v217_four_word_cli_and_cbm_e2e.rs` + migrated E2E suite |

## Quality Gates

- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- Live verification on `~/work/shop` and `~/work/mr` (mini-redis `Db::set`)

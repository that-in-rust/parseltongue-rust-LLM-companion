# Part 4 — Hardening, parked chinks, and whole-graph acceptance (V-18..V-29)

Back to the [index](README.md).

Status on 2026-12-03: **built** (RED `1f1dd5006`, GREEN `e6e7912dc`).

**Closes the parked Part 1 chinks (`--help`, dangling non-null `target_node_identity_key`
validation, `execute_query_request` trait seam, and `--` inside values) and proves the
whole-graph, synthetic-fixture, read-only `0444`/`0555`, reversed-row determinism, and
provenance properties (PRD V-18, V-20..V-23, V-25..V-29) across all three commands.**

## 1 — Rust work mode

Spec Mode + Delivery Mode + Reliability Mode. Minimal, idiomatic functional Rust edits to
`parseltongue-graph-query-commands` plus a comprehensive real-itoa + synthetic-DuckDB
integration test suite (`tests/itoa-whole-graph-property-checks.rs`). No producer or loader
files are modified.

## 2 — Executable requirements

### REQ-RUST-401.0 — `--help` / `-h` usage output (PRD 2.1)

- **WHEN** `argv` is `["--help"]`, `["-h"]`, `["help"]`, or `[<subcommand>, "--help" | "-h"]`,
  **THEN** the CLI **SHALL** exit `0`, write empty stderr, and write concise usage text to
  stdout listing all three commands (`code-entities-search-fuzzy` / `search`,
  `forward-callees-query-graph` / `callees`, `reverse-callers-query-graph` / `callers`),
  their flags, exit codes `0..4`, and a reminder to single-quote entity keys containing `<`,
  `>`, or spaces.

### REQ-RUST-402.0 — Parked Part 1 chinks

- **Dangling target FK:** **WHEN** `full_graph_edge_rows.target_node_identity_key` is
  non-NULL but has no matching row in `full_graph_node_rows`,
  **THEN** `DuckdbDatasetRowReader::read_graph_query_rows` **SHALL** return
  `Err(GraphQueryRowReadError::DatasetRowShapeInvalid { .. })` (CLI exit `1`).
  NULL `target_node_identity_key` (unresolved edge) **SHALL** remain valid (`target_key: None`).
- **Trait seam at CLI boundary:** `lib.rs` **SHALL** expose
  `execute_query_request(request: &QueryCommandRequest, row_source: &impl GraphQueryRowSourcePort) -> Result<Vec<u8>, GraphQueryCommandError>`
  so all three commands can be executed and unit-tested against an in-memory
  `GraphQueryRowSourcePort` without opening DuckDB.
- **Values starting with `--`:** **WHEN** a `--query` or `--entity` value begins with `--`
  and is NOT one of the command's own flag names (e.g. `--query '--foo'`),
  **THEN** the parser **SHALL** accept it as the flag's value rather than rejecting it as a
  missing value. Passing a known flag immediately after another flag (e.g. `--query --limit 5`)
  **SHALL** still exit `2`.

### REQ-RUST-403.0 — Whole-graph properties over all 173 itoa keys (V-18, V-20, V-21, V-22)

- **V-18:** Every one of the 173 node keys in the accepted itoa dataset **SHALL**:
  1. exit `0` for `callees --entity <KEY>`;
  2. exit `0` for `callers --entity <KEY>`;
  3. return itself as `results[0]` with `match_class: 0` for `search --query <KEY>`;
  4. appear in `results` for `search --query <leaf_name> --limit 50`.
- **V-20:** Across all 173 keys, `callees` results **SHALL** sum to `197` `Calls` rows;
  hop-1 `callers` results **SHALL** sum to `103` distinct `(caller, callee)` pairs and `197`
  call sites; for sampled entities, callers at hop `h` **SHALL** be a subset of callers at
  hop `h + 1`.
- **V-21:** For every `source` call site across all 173 keys,
  `source_file_bytes[byte_start..byte_end]` **SHALL** equal `call_source_text` when
  `call_source_text` is present; every `macro_expansion` `origin` byte range **SHALL** lie
  within `0..=file_len` of its source file.
- **V-22:** Every key emitted in `results`, `via`, `boundaries`, `candidates`, and
  `entry_points` **SHALL** be a valid node key of the dataset (or `null` with an
  `unresolved_reason`).

### REQ-RUST-404.0 — Synthetic DuckDB edge cases (V-23)

- **WHEN** a test-only synthetic DuckDB file contains:
  - a call cycle (`c::a -> c::b -> c::c -> c::a`) and self-loop (`c::a -> c::a`),
  - two distinct node rows sharing qualified path `c::dup`,
  - an unresolved `Calls` edge (`target_node_identity_key IS NULL`, `unresolved_reason = "dynamic_dispatch"`),
  - a dangling-target test table (`target_node_identity_key = 'missing-id'`):
  **THEN** `callers` on `c::a` **SHALL** terminate cleanly (exit `0`), `callees`/`callers`
  on `c::dup` **SHALL** exit `3` with `entity_ambiguous`, `callees` on the unresolved edge's
  source **SHALL** return `target_key: null` and `unresolved_reason: "dynamic_dispatch"`,
  and querying the dangling-target DuckDB file **SHALL** exit `1`.

### REQ-RUST-405.0 — Read-only `0444`/`0555`, determinism, and provenance (V-25, V-26, V-27)

- **V-25:** On a `0444` copy of the itoa DuckDB file inside a `0555` directory, all three
  commands **SHALL** exit `0` and leave SHA-256, size, and directory listing unchanged.
- **V-26:** Running each command twice **SHALL** produce byte-identical stdout; running all
  three commands on a copy whose `full_graph_node_rows` and `full_graph_edge_rows` were
  inserted in reverse order **SHALL** produce byte-identical stdout to the original dataset.
- **V-27:** On a copy with every `itoa::` prefix renamed to `demo::`, all three commands
  **SHALL** return `demo::` keys; no hardcoded itoa digest or entity key **SHALL** appear in
  `crates/parseltongue-graph-query-commands/src/`.

### REQ-RUST-406.0 — Gates and documentation (V-29)

- Run crate gates (`fmt`, `clippy -D warnings`, all query-crate tests), workspace gate
  (reporting `test_lang_items_in_sysroot` skipped per AGENTS.md), re-index `codebase-memory`,
  and update `docs/graph-producer/LOG-itoa-full-item-graph-progress.md` "Where we are" summary.

## 3 — Architecture and L1/L2/L3 design

- **L1 (`query-request-argument-parser.rs`):** add `QueryCommandRequest::Help` variant; check
  known-flag collisions instead of blanket `starts_with("--")` for `--query`/`--entity`.
- **L2 (`lib.rs`):** add `execute_query_request(request, row_source)` taking
  `&impl GraphQueryRowSourcePort`; handle `QueryCommandRequest::Help` before opening DuckDB.
- **L3 (`duckdb-dataset-row-reader.rs`):** select `edge_row.target_node_identity_key`
  alongside `target_node.node_qualified_path_text`; fail with `DatasetRowShapeInvalid` if
  `target_node_identity_key.is_some() && target_key.is_none()`.

## 4 — Verification matrix

| req_id | test_id | type | assertion |
| --- | --- | --- | --- |
| REQ-RUST-401.0 | `test_help_flag_prints_usage_exit_zero` | unit + integration | `--help`, `-h`, `help`, `callers --help` exit 0, empty stderr, mentions all 3 commands and single quotes |
| REQ-RUST-402.0 | `test_query_accepts_double_dash_value` | unit | `--query '--foo'` parses; `--query --limit 5` fails |
| REQ-RUST-402.0 | `test_execute_query_request_fake_port` | unit | executes search, callees, callers through an in-memory `GraphQueryRowSourcePort` |
| REQ-RUST-402.0, 404.0 | `test_synthetic_cycle_ambiguous_unresolved_dangling` (V-23) | integration (synthetic DuckDB) | cycle terminates, duplicate exits 3 `entity_ambiguous`, unresolved preserved, dangling target FK exits 1 |
| REQ-RUST-403.0 | `test_whole_graph_all_173_keys_invariants` (V-18, V-20, V-21, V-22) | integration (real itoa) | 173/173 keys pass search/callees/callers; 197 callee rows; 103 hop-1 caller pairs / 197 sites; source byte slices match `call_source_text`; origin ranges in bounds; all emitted keys valid |
| REQ-RUST-405.0 | `test_readonly_determinism_reversed_and_renamed` (V-25, V-26, V-27) | integration (real itoa) | 0444/0555 unchanged; reversed-row copy byte-identical; `demo::` renamed copy returns `demo::` keys |

## 5 — Implementation plan (TDD)

1. **RED:** write unit tests for REQ-RUST-401.0 and REQ-RUST-402.0 plus `tests/itoa-whole-graph-property-checks.rs`; run and confirm failures on missing behavior. Commit and push.
2. **GREEN:** implement `--help`, dangling target FK validation, `execute_query_request` trait seam, and `--` value handling. Verify all tests pass. Commit and push.
3. **REFACTOR + VERIFY:** check complexity with `codebase-memory`, run crate gates + workspace gate, update SPEC Part 4 Section 6, `README.md`, and `LOG-itoa-full-item-graph-progress.md` "Where we are", commit and push.

## 6 — Quality gate results

Measured on 2026-12-03 on `research/tiny-rust-code-mapper`:

| Gate | Command | Result | Wall time | Peak RSS |
| --- | --- | --- | --- | --- |
| RED (unit) | `cargo test --release -p parseltongue-graph-query-commands --lib` at `1f1dd5006` | 11 passed (Parts 1–3), **3 failed (Part 4)**, 0 ignored | <1s | — |
| RED (whole-graph) | `cargo test --release -p parseltongue-graph-query-commands --test itoa-whole-graph-property-checks` at `1f1dd5006` | 1 passed (173-key invariants), **2 failed (dangling target FK exit 0 vs 1; `--help` exit 2 vs 0)** | 0:23.86 | — |
| Format | `cargo fmt --all -- --check` at `e6e7912dc` | **PASS** (0 diffs) | <1s | — |
| Clippy (crate) | `cargo clippy --release -p parseltongue-graph-query-commands --all-targets --all-features -- -D warnings` at `e6e7912dc` | **PASS** (0 warnings) | 0:00.48 | — |
| Crate tests (GREEN) | `cargo test --release -p parseltongue-graph-query-commands --all-targets --all-features` at `e6e7912dc` | **PASS: 40 passed** (14 unit + 12 search + 5 callees + 6 callers + 3 whole-graph/synthetic/read-only/determinism), 0 failed, 0 ignored | 1:44.32 | 437,904 KiB |
| V-27 no hardcoded itoa in `src/` | `grep` for frozen digest / itoa keys in `crates/parseltongue-graph-query-commands/src` | **PASS** (0 matches outside `#[cfg(test)]`) | <1s | — |
| Workspace `clippy` + `build --release` | `cargo clippy --release --workspace --all-targets --all-features -- -D warnings && cargo build --release --workspace --all-targets --all-features` at `e6e7912dc` | **PASS** (0 warnings) | 0:31.45 | 793,068 KiB |
| Workspace `test` | `test_lang_items_in_sysroot` remains skipped per AGENTS.md | **NOT PASS** (open sysroot defect; all 40 query-crate tests + 64 producer itoa acceptance tests pass) | — | — |

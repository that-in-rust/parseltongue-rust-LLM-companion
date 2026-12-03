# Part 3 — `reverse-callers-query-graph --hops N`, gaps and frontier

Back to the [index](README.md).

Status on 2026-12-03: **built** (STUB `6a4dd93f0`, RED `18eaac0a3`, GREEN `21f0842b4`, REFACTOR committed).

**An agent passes an exact entity key and optional `--hops N` (default 1, range 1..=10) and
gets back every stored caller reachable within `N` reverse `Calls` hops, deduplicated at its
lowest hop, with `via` (the previous-hop nodes it calls and every call site), `boundaries`
for every node in the walk (including the queried entity) that has a graph gap, and
`hop_limit` (`reached`, `frontier`, `total`) so the agent knows whether more callers exist
beyond hop `N`.**

## 1 — Rust work mode

Spec Mode + Delivery Mode + Reliability Mode. Pure L1 breadth-first reverse walk over the
immutable `GraphQueryRowTables` read by Part 1's L3 DuckDB adapter, reusing Part 2's
`site-location-record-builder`, `graph-gap-reason-rules`, and exit-3 `EntityLookupErrorDocument`.
No producer or loader files are modified.

## 2 — Executable requirements

### REQ-RUST-301.0 — Request parsing (`callees` / `callers` / `search`)

- **WHEN** `argv` begins with `reverse-callers-query-graph` or its short alias `callers`,
  followed by `--dataset-file-path <PATH>`, `--entity <KEY>`, and optional `--hops <N>` in
  any order,
  **THEN** `parse_query_command_arguments` **SHALL** return
  `QueryCommandRequest::ReverseCallers(ReverseCallersRequest { dataset_file_path, entity_key, hops_value })`
  with `hops_value` defaulting to `1`.
- **WHEN** any unknown flag, repeated flag, missing flag value, missing `--dataset-file-path`,
  missing `--entity`, empty `--entity`, non-UTF-8 flag/value, non-integer `--hops`, or
  `--hops` outside `1..=10` (`0`, `11`, negative, `x`) is passed,
  **THEN** the CLI **SHALL** exit `2` with empty stdout and a single stderr line starting
  `malformed_request`.

### REQ-RUST-302.0 — Exact entity lookup and exit 3

- **WHEN** `--entity KEY` matches zero nodes on `node_qualified_path_text`,
  **THEN** the CLI **SHALL** exit `3`, write one stderr line starting `entity_not_found`, and
  write a schema-version-1 `EntityLookupErrorDocument` JSON line to stdout with
  `command: "reverse-callers-query-graph"`, `error: { kind: "entity_not_found", operand: KEY }`,
  and `candidates` from `rank_entity_search_matches(KEY, limit=10)`.
- **WHEN** `--entity KEY` matches more than one node,
  **THEN** the CLI **SHALL** exit `3` with `error.kind = "entity_ambiguous"` and `candidates`.
- **WHEN** `--entity KEY` is a suffix such as `Buffer::format`,
  **THEN** it **SHALL NOT** be accepted as an exact key; it **SHALL** exit `3` with
  `candidates[0].key == "itoa::src/lib.rs::Buffer::format"` (PRD V-15).

### REQ-RUST-303.0 — Breadth-first reverse `Calls` walk, lowest-hop deduplication, and cycle safety

- **WHEN** the entity resolves uniquely,
  **THEN** the walk **SHALL** follow stored `Calls` edges backwards (`edge.target_key == Some(current_key)` -> `edge.source_key`) up to `hops_value` hops.
- Each caller node **SHALL** be visited and reported at most once, at its **lowest hop** (`1..=hops_value`), never re-reporting the queried entity itself (hop 0) even in the presence of call cycles (self-loops or multi-node cycles).
- For each reported caller at hop `h`, `via` **SHALL** list every node from hop `h - 1` that it calls, sorted by `via.key` byte-wise, and each `via` entry **SHALL** include every stored `Calls` site between `(caller, via.key)` decoded via `build_edge_site_location` and sorted deterministically by `(site.file, site.byte_start, site.byte_end, call_source_text)`.
- `results` **SHALL** be sorted by `(hop, key)` ascending, and `result_count` **SHALL** equal `results.len()`.

### REQ-RUST-304.0 — Per-node boundaries across the entire walk

- **WHEN** building `boundaries`,
  **THEN** the CLI **SHALL** run `collect_node_boundary_record` on the queried entity (hop 0) and on every reported caller node in `results`, keeping every node that has at least one gap, sorted by `(hop, key)` (entity at hop 0 first, then callers by hop and key).
- Gap kinds within each node's `gaps` list **SHALL** remain sorted byte-wise by `kind` and follow PRD 2.4 (`public_entry_point`, `trait_impl_member_dispatch_not_recorded`, `trait_method_impls_not_recorded`, `not_reached_by_calls`, `no_recorded_callers`).

### REQ-RUST-305.0 — `hop_limit` and `frontier`

- **WHEN** the walk finishes at `hops_value`,
  **THEN** `frontier` **SHALL** list every node at hop `== hops_value` that has at least one stored `Calls` caller NOT already visited (not in hop `0..=hops_value`), sorted by `key` byte-wise, with `unreported_caller_count` equal to the number of distinct unvisited callers of that node.
- `hop_limit.total` **SHALL** equal the sum of `unreported_caller_count` across `frontier`.
- `hop_limit.reached` **SHALL** be `true` iff `!frontier.is_empty()` (i.e. `total > 0`).

### REQ-RUST-306.0 — Response document shape and determinism

- **WHEN** exit is `0`,
  **THEN** stdout **SHALL** be one JSON line with:
  - `schema_version: 1`, `command: "reverse-callers-query-graph"`, `dataset` (`SearchDatasetSummaryRecord`), `entity: KEY`, `hops: hops_value`, `results: Vec<ReverseCallerRow>`, `result_count: usize`, `boundaries: Vec<GraphNodeBoundaryRecord>`, `hop_limit: ReverseCallersHopLimit`.
- Each `ReverseCallerRow` **SHALL** contain `hop`, `key`, `input_category`, `item_kind`, `file`, `via: Vec<ReverseCallerViaRecord>`.
- Each `ReverseCallerViaRecord` **SHALL** contain `key`, `sites: Vec<ReverseCallSiteRecord>` (with `site`, `call_source_text`, `dispatch_kind`, `resolution_kind`).
- Repeated runs on the same dataset **SHALL** produce byte-identical stdout and empty stderr.

## 3 — Architecture and L1/L2/L3 design

- **L1 (pure Rust):**
  - `query-request-argument-parser.rs`: add `ReverseCallersRequest` and `QueryCommandRequest::ReverseCallers`, parsing `--dataset-file-path`, `--entity`, and optional `--hops` (`1..=10`, default `1`).
  - `query-response-document-builder.rs`: add `ReverseCallSiteRecord`, `ReverseCallerViaRecord`, `ReverseCallerRow`, `ReverseFrontierNodeRecord`, `ReverseCallersHopLimit`, `ReverseCallersDocument`.
  - `call-graph-walk-traversal.rs`: add `ReverseCallersOutcome` and `build_reverse_callers_outcome(row_tables, request)` using a single-pass `incoming_calls_by_target: HashMap<&str, Vec<&GraphQueryEdgeRecord>>` index and pure BFS layers.
- **L2 (CLI boundary):**
  - `lib.rs`: dispatch `QueryCommandRequest::ReverseCallers` using the same exit-0 / exit-3 serializer helper as Part 2.
- **L3 (DuckDB adapter):** unchanged.

**`codebase-memory` trace before design:**
- Re-indexed at `9f287627e` (`28,687` nodes, `69,396` edges). `build_query_response_bytes` dispatches `QueryCommandRequest` variants to L1 pure builders and serializes `Found` (exit 0) or `LookupError` (exit 3). Reusing `collect_node_boundary_record`, `build_edge_site_location`, and `build_entity_lookup_error_document` avoids any duplication.

## 4 — Verification matrix

| req_id | test_id | type | assertion |
| --- | --- | --- | --- |
| REQ-RUST-301.0 | `test_callers_request_rejects_malformed_argv` | unit | accepts `callers` & `reverse-callers-query-graph`, default hops 1, hops 1..=10; rejects hops 0, 11, non-int, missing/empty entity, unknown/repeated flags, non-UTF-8 |
| REQ-RUST-301.0 | `test_callers_command_malformed_exit_two` (V-16) | integration (real binary) | `--hops 0` and `--hops 11` exit 2 with empty stdout and stderr starting `malformed_request` |
| REQ-RUST-302.0 | `test_callers_unknown_entity_exit_three` (V-15) | integration (real itoa) | `callers --entity Buffer::format` exits 3, `entity_not_found`, `candidates[0].key == "itoa::src/lib.rs::Buffer::format"` |
| REQ-RUST-303.0 | `test_callers_cycle_terminates_lowest_hop` (V-23 unit) | unit | A -> B -> A cycle + self-loop terminates cleanly, reports each caller once at lowest hop, never re-reports root |
| REQ-RUST-303.0..306.0 | `test_callers_mulhi_three_hops_and_limits` (V-04, V-05) | integration (real itoa) | `mulhi --hops 3`: hop 1 `div_rem_1e16`, hop 2 `<u128 as Unsigned>::fmt` (2 sites), hop 3 `<u128 as private::Sealed>::write` (`macro_expansion` with `src/lib.rs` origin), boundaries on hop 2 & 3, `hop_limit.reached == false`. `--hops 2`: 2 rows, frontier `<u128 as Unsigned>::fmt` with 1 unreported caller. `--hops 10`: results & boundaries equal `--hops 3` |
| REQ-RUST-304.0, 306.0 | `test_callers_buffer_format_entry_point` (V-06) | integration (real itoa) | `Buffer::format` returns 0 rows, 1 boundary `public_entry_point` only |
| REQ-RUST-303.0, 305.0, 306.0 | `test_callers_get_unchecked_two_hops_frontier` (V-07) | integration (real itoa) | `[T]::get_unchecked --hops 2`: 7 rows at hop 1, 10 at hop 2, `<u128 as private::Sealed>::write` has `via` `[<u128 as Unsigned>::fmt, slice_buffer_to_str]`, `hop_limit.reached == true`, `hop_limit.total == 2` |
| REQ-RUST-304.0, 306.0 | `test_callers_decimal_pairs_reads_boundary` (V-08) | integration (real itoa) | `DECIMAL_PAIRS`: 0 rows, 1 boundary `not_reached_by_calls` with `other_inbound_counts.Reads == 38` |

## 5 — Implementation plan (TDD)

1. **STUB:** extend `QueryCommandRequest` with `ReverseCallers`, add response types and `build_reverse_callers_outcome` with `todo!()`, wire `lib.rs` dispatch, verify `cargo check`. Commit and push.
2. **RED:** add unit tests (`test_callers_request_rejects_malformed_argv`, `test_callers_cycle_terminates_lowest_hop`) and real-itoa integration tests (`tests/itoa-callers-journey-checks.rs`). Run tests, capture exact failure count, commit and push.
3. **GREEN:** implement argument parsing and BFS reverse-callers traversal in idiomatic functional Rust. Run crate gates + itoa acceptance gate. Commit and push.
4. **REFACTOR + VERIFY:** inspect complexity with `codebase-memory`, refactor if needed, measure release latency (median of 5 runs on V-04..V-08), re-index `codebase-memory`, update Section 6 and README, commit and push.

## 6 — Quality gate results

Measured on 2026-12-03 on `research/tiny-rust-code-mapper`:

| Gate | Command | Result | Wall time | Peak RSS |
| --- | --- | --- | --- | --- |
| RED (unit) | `cargo test --release -p parseltongue-graph-query-commands --lib` at `18eaac0a3` | 9 passed (Parts 1–2), **2 failed (Part 3 `todo!()`)**, 0 ignored | 0:01.31 | 378,800 KiB |
| RED (itoa integration) | `cargo test --release -p parseltongue-graph-query-commands --test itoa-callers-journey-checks` at `18eaac0a3` | 0 passed, **6 failed (exit 101 `todo!()`)**, 0 ignored | 0:25.53 | 431,896 KiB |
| Format | `cargo fmt --all -- --check` after REFACTOR | PASS (0 diffs) | <1s | — |
| Clippy | `cargo clippy --release -p parseltongue-graph-query-commands --all-targets --all-features -- -D warnings` after REFACTOR | PASS (0 warnings) | 0:00.46 | — |
| Crate tests (GREEN + REFACTOR) | `cargo test --release -p parseltongue-graph-query-commands --all-targets --all-features` after REFACTOR | **PASS: 34 passed** (11 unit + 6 Part 3 real-itoa + 5 Part 2 real-itoa + 12 Part 1 real-itoa), 0 failed, 0 ignored | 1:22.00 | 432,676 KiB |

Release CLI latency and determinism (median of 5 runs on `/home/ubuntu/phase8-work/accept2/e2e-out/full-graph-dataset.duckdb`, SHA-256 unchanged `d594ade21664498604c641e5e82b198129de7a762bb2dc43fb8c701b51e3ec07`):

| Query | Exit | Median | Min..Max | Max RSS | Deterministic |
| --- | --- | --- | --- | --- | --- |
| `mulhi --hops 3` (V-04) | 0 | 0.0518 s | 0.0504..0.0569 s | 46,420 KiB | yes (5/5) |
| `mulhi --hops 2` (V-05) | 0 | 0.0502 s | 0.0493..0.0514 s | 46,436 KiB | yes (5/5) |
| `Buffer::format` (V-06) | 0 | 0.0498 s | 0.0478..0.0512 s | 46,592 KiB | yes (5/5) |
| `[T]::get_unchecked --hops 2` (V-07) | 0 | 0.0520 s | 0.0503..0.0557 s | 46,592 KiB | yes (5/5) |
| `DECIMAL_PAIRS` (V-08) | 0 | 0.0522 s | 0.0494..0.0530 s | 46,304 KiB | yes (5/5) |
| `callers --entity Buffer::format` (V-15) | 3 | 0.0502 s | 0.0494..0.0523 s | 46,444 KiB | yes (5/5) |

**`codebase-memory` REFACTOR audit:**
- Re-indexed after GREEN (`21f0842b4`): every new traversal function in `call-graph-walk-traversal.rs` has complexity ≤ 5; `assign_reverse_callers_flag` is complexity 6.
- Unified duplicate flag-value reader (`read_allowed_flag_value_argument`), lookup-error builder (`build_lookup_error_document_for_command`), and exit-0/exit-3 outcome serializers (`serialize_found_document`, `serialize_lookup_error_document`). Re-indexed after REFACTOR.

## 7 — Open questions

None. All V-04..V-08 values were verified on the accepted itoa DuckDB dataset on 2026-12-03.

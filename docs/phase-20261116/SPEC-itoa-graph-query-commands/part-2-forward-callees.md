# Part 2 — `forward-callees-query-graph`, site locations and exit 3

Back to the [index](README.md).

Status on 2026-12-03: **built** (STUB `d7c9eee76`, RED `792a205db`, GREEN `95b8a84b2`, REFACTOR `9f287627e`).

**An agent passes an exact entity key obtained from search and gets back every stored
outgoing `Calls` edge with its source or macro-expansion location, external-target proof
metadata, target gaps, and the entity's own boundary gaps. An unknown or ambiguous key
exits 3 with search candidates so the agent can recover without guessing.**

## 1 — Rust work mode

Spec Mode + Delivery Mode + Reliability Mode. Pure L1 traversal, location decoding, gap
rules and document building over the immutable `GraphQueryRowTables` read by Part 1's L3
DuckDB adapter. No producer or loader code changes.

**Unchanged baseline (must remain green):** all Part 1 requirements (`REQ-RUST-101.0` to
`REQ-RUST-107.0`), all 16 existing query-crate tests, and all 64 producer
`itoa-source-acceptance-tests`.

## 2 — Executable requirements

### REQ-RUST-201.0: Parse the forward-callees request

**WHEN** argv is `forward-callees-query-graph --dataset-file-path P --entity KEY` (or the
shorthand verb `callees`), flags in any order
**THEN** the system SHALL build `QueryCommandRequest::ForwardCallees`
**AND** SHALL exit 2 with one stderr line starting `malformed_request` and empty stdout
for: unknown flag, repeated flag, a flag without a value, a missing `--dataset-file-path`
or `--entity`, an empty `--entity` (`""`), or non-UTF-8 arguments
**SHALL** preserve all existing `code-entities-search-fuzzy` / `search` parsing behaviour.

### REQ-RUST-202.0: Resolve exact entity key and emit exit-3 recovery document

**WHEN** `forward-callees-query-graph` looks up `--entity KEY` against
`full_graph_node_rows.node_qualified_path_text` (exact, case-sensitive)
**THEN** if exactly one node matches, the command SHALL proceed to build the exit-0
callees document
**AND** if zero nodes match, the command SHALL exit 3, write one stderr line starting
`entity_not_found`, and write one JSON document to stdout with `error.kind =
"entity_not_found"`, `error.operand = KEY`, and `candidates` equal to the search results
for `KEY` as a query (limit 10)
**AND** if two or more nodes match, the command SHALL exit 3, write one stderr line
starting `entity_ambiguous`, and write one JSON document to stdout with `error.kind =
"entity_ambiguous"`, `error.operand = KEY`, and `candidates` equal to the search results
for `KEY` as a query (limit 10)
**SHALL** never accept a unique suffix such as `Buffer::format` as an exact key.

### REQ-RUST-203.0: Select and order outgoing `Calls` edges

**WHEN** the entity resolves to one node
**THEN** `results` SHALL contain one row per stored edge where `edge_relation_kind ==
"Calls"` and `source_key == KEY`
**AND** `result_count` SHALL equal `results.len()`
**AND** `results` SHALL be sorted by `(site.file, site.byte_start, target.key)` with
`None` sorting after `Some`, tie-broken by `(site.byte_end, resolution_kind,
unresolved_reason, call_source_text)` byte-wise
**SHALL** represent an unresolved edge (`target_key == None`) as a row with `target.key =
null` and `unresolved_reason` populated from `edge_unresolved_reason_value`.

### REQ-RUST-204.0: Build site locations with macro-expansion origin

**WHEN** building a call-site location from `(site_source_file_path,
site_byte_start_value, site_byte_end_value)` and `edge_dispatch_metadata_text`
**THEN** `text_kind` SHALL be `"macro_expansion"` if `file` starts with
`".parseltongue/macro-source/"`, else `"source"`
**AND** when `text_kind == "macro_expansion"` and `edge_dispatch_metadata_text` holds
`expansion_source_origin`, `origin` SHALL carry `first_token` and `last_token`, each with
`file`, `byte_start`, `byte_end`, and `kind` (`"definition"` or `"invocation"`) read from
`site_first_token_origin` and `site_last_token_origin`
**AND** when `text_kind == "source"`, `origin` SHALL be `null`
**SHALL** never apply a `macro_expansion` byte range to a source file path.

### REQ-RUST-205.0: External target metadata and `target_out_count`

**WHEN** building a callee row for a resolved target node
**THEN** if target `input_category == Some("LocalItem")`, `target_out_count` SHALL be the
count of stored `Calls` edges whose `source_key == target.key`, and `target_out_unknown`
SHALL be `null`
**AND** if target `input_category != Some("LocalItem")` (for example `ExternalDefinition`
or `Builtin`), `target_out_count` SHALL be `null` and `target_out_unknown` SHALL be
`"external_not_in_graph"`
**AND** for a target outside the crate (`input_category == Some("ExternalDefinition")` or
`Some("Builtin")`), the row SHALL carry:
- `external_crate`: target node payload `node_target_identity.external_crate_name`
- `proof_kind`: edge dispatch metadata `external_target_proof_record.external_site_proof_kind`
- `assumptions`: edge dispatch metadata `core_member_lookup_evidence.lookup_assumption_values` (empty array `[]` when not present on an external row; `null` on a local row)
- `definition_path_claimed`: edge dispatch metadata `external_target_proof_record.external_definition_path_claimed_flag`
**SHALL** set those four external fields to `null` on local-item targets.

### REQ-RUST-206.0: Target gaps and entity boundaries

**WHEN** a callee target node has `item_kind == Some("AssociatedFunction")` and
`owner_kind == Some("Trait")`
**THEN** the callee row's `target_gaps` SHALL contain `["trait_method_impls_not_recorded"]`,
otherwise `[]`
**AND** the document's `boundaries` SHALL list the queried entity when at least one
applicable gap of PRD 2.4 holds on it, with gaps sorted by gap name:
- `public_entry_point`: `node_reachable_outside_crate_flag == Some(true)`
- `trait_impl_member_dispatch_not_recorded`: `item_kind == Some("AssociatedFunction")` and
  key matches `<T as Trait>::name` (derived from key text; carries `trait_method_key` when
  present as a node and `suggested_search` labelled as a name search)
- `trait_method_impls_not_recorded`: `item_kind == Some("AssociatedFunction")` and
  `owner_kind == Some("Trait")`; carries `implements_count` (count of stored `Implements`
  edges targeting the parent trait key) and `suggested_search` (`"<TraitLeaf> <MethodLeaf>"`,
  e.g. `"Sealed write"` for `itoa::src/lib.rs::private::Sealed::write`), with
  `suggested_search_note = "name search, not a graph fact"`
- `not_reached_by_calls`: zero inbound `Calls` edges, at least one inbound non-`Contains`
  edge; carries `other_inbound_counts` per relation kind
- `no_recorded_callers`: zero inbound edges of any kind except `Contains`, and no gap
  above applies
**SHALL** omit the entity from `boundaries` when none of the five gaps applies.

### REQ-RUST-207.0: Forward-callees output document shape (schema version 1)

**WHEN** `forward-callees-query-graph` exits 0
**THEN** stdout SHALL be one JSON document matching Table 2.1 with `schema_version = 1`,
`command = "forward-callees-query-graph"`, `dataset` from `full_graph_dataset_info`,
`entity` (the requested key, without `--dataset-file-path`), `results`, `result_count`,
and `boundaries`
**AND** stderr SHALL be empty
**SHALL** produce identical bytes on repeated runs.

#### Table 2.1 — Output fields

**Exit 0 (`ForwardCalleesDocument`):**

| Field | Type | Source / Meaning |
| --- | --- | --- |
| `schema_version` | int | `1` |
| `command` | string | `"forward-callees-query-graph"` |
| `dataset` | object | `full_graph_dataset_info` (same struct as Part 1) |
| `entity` | string | requested `--entity` key |
| `results` | array | callee rows (`ForwardCalleeRow`), sorted per REQ-RUST-203 |
| `result_count` | int | `results.len()` |
| `boundaries` | array | boundary records (`GraphNodeBoundaryRecord`) for the queried entity |

**Each `ForwardCalleeRow`:**

| Field | Type | Source / Meaning |
| --- | --- | --- |
| `resolution_kind` | string | `edge_resolution_kind_value` |
| `target_key` | string? | `target_key` (`null` if unresolved) |
| `unresolved_reason` | string? | `edge_unresolved_reason_value` |
| `target_input_category` | string? | target node `node_input_category` |
| `target_item_kind` | string? | target node `node_item_kind_value` |
| `site` | location? | `file`, `byte_start`, `byte_end`, `text_kind`, `origin` (REQ-RUST-204) |
| `call_source_text` | string? | `edge_dispatch_metadata_text.call_source_text` |
| `dispatch_kind` | string? | `edge_dispatch_metadata_text.dispatch_kind` |
| `target_out_count` | int? | local target's outgoing `Calls` count, else `null` |
| `target_out_unknown` | string? | `"external_not_in_graph"` for non-local resolved target, else `null` |
| `external_crate` | string? | target payload `node_target_identity.external_crate_name` |
| `proof_kind` | string? | `external_target_proof_record.external_site_proof_kind` |
| `assumptions` | string[]? | `core_member_lookup_evidence.lookup_assumption_values` (external rows) |
| `definition_path_claimed` | bool? | `external_target_proof_record.external_definition_path_claimed_flag` |
| `target_gaps` | string[] | `["trait_method_impls_not_recorded"]` or `[]` |

**Exit 3 (`EntityLookupErrorDocument`):**

| Field | Type | Source / Meaning |
| --- | --- | --- |
| `schema_version` | int | `1` |
| `command` | string | `"forward-callees-query-graph"` (or `"reverse-callers-query-graph"` in Part 3) |
| `dataset` | object | `full_graph_dataset_info` |
| `error` | object | `{ "kind": "entity_not_found" \| "entity_ambiguous", "operand": string }` |
| `candidates` | array | `EntitySearchCandidate[]` from running search on `operand` with limit 10 |

## 3 — Rust design (L1/L2/L3 + traits)

Follows the ARCH layout (`docs/phase-20261116/ARCH-itoa-graph-query-commands.md`):

- **L1 pure modules added in `crates/parseltongue-graph-query-commands/src/`:**
  - `site-location-record-builder.rs`: builds `QuerySiteLocationRecord` + `MacroTokenOriginPair` from edge site columns and `edge_dispatch_metadata_text` (`expansion_source_origin`).
  - `graph-gap-reason-rules.rs`: pure computation of the five PRD 2.4 gaps per node (`GraphNodeBoundaryRecord`, `GraphGapDetailRecord`) and `target_gaps` for callee rows. Shared with Part 3.
  - `call-graph-walk-traversal.rs`: exact entity lookup (single / not-found / ambiguous) and `build_forward_callees_outcome(&GraphQueryRowTables, &ForwardCalleesRequest)`.
- **L1/L2 modules extended:**
  - `query-request-argument-parser.rs`: add `ForwardCalleesRequest` and `QueryCommandRequest::ForwardCallees`; parse `forward-callees-query-graph` / `callees` with `--dataset-file-path` and `--entity`.
  - `query-response-document-builder.rs`: add `ForwardCalleesDocument`, `ForwardCalleeRow`, `EntityLookupErrorDocument`, `EntityLookupErrorDetail`.
  - `graph-query-command-error.rs`: add exit-3 handling (`EntityLookupFailure` carrying the serialized JSON document and error kind so stdout gets the JSON and stderr gets one line `entity_not_found: ...` / `entity_ambiguous: ...`).
  - `lib.rs`: dispatch `QueryCommandRequest::ForwardCallees` in `run_query_command_line` (writing stdout JSON + stderr line on exit 3, stdout JSON only on exit 0, stderr line only on exits 1/2/4).

**`codebase-memory` trace before design:**
- `trace_path(build_query_response_bytes, outbound, depth=3)` confirmed the current dispatch path: `main` -> `run_query_command_line` -> `build_query_response_bytes` -> `parse_query_command_arguments` -> `DuckdbDatasetRowReader::read_graph_query_rows` -> `rank_entity_search_matches` -> `build_search_response_document`.
- `GraphQueryEdgeRecord` in `parseltongue-core-row-types` already carries `edge_dispatch_metadata_text`, which holds `call_source_text`, `dispatch_kind`, `external_target_proof_record`, `core_member_lookup_evidence.lookup_assumption_values`, and `expansion_source_origin` (verified on the accepted itoa DuckDB file). No changes to `parseltongue-core-row-types` or `parseltongue-table-store-traits` are required for Part 2.

## 4 — Verification matrix

| req_id | test_id | type | assertion |
| --- | --- | --- | --- |
| REQ-RUST-201.0 | `test_callees_request_rejects_malformed_argv` | unit | rejects unknown/repeated/missing flags, empty `--entity`, non-UTF-8; accepts `callees` and `forward-callees-query-graph` |
| REQ-RUST-201.0 | `test_callees_command_malformed_exit_two` | integration (real binary) | exit 2, empty stdout, single stderr line starting `malformed_request` |
| REQ-RUST-202.0 | `test_callees_unknown_entity_exit_three` (V-15) | integration (real itoa) | `callees --entity format` exits 3, stderr starts `entity_not_found`, stdout JSON has `error.kind = "entity_not_found"` and `candidates[0].key == "itoa::src/lib.rs::Buffer::format"` |
| REQ-RUST-202.0 | `test_callees_ambiguous_entity_exit_three` | unit | duplicate qualified path produces exit-3 `entity_ambiguous` document with candidates |
| REQ-RUST-203.0, 205.0, 206.0, 207.0 | `test_callees_buffer_format_five_rows` (V-02) | integration (real itoa) | `Buffer::format` returns 5 rows in exact order (`*mut T::cast` 3256, `[T]::as_mut_ptr` 3256, `private::Sealed::write` 3322 with `target_gaps: ["trait_method_impls_not_recorded"]`, `str::len` 3368, `core::hint::unreachable_unchecked` 3421); 4 `core` rows have `target_out_count: null`, `target_out_unknown: "external_not_in_graph"`, `definition_path_claimed: false`, `external_crate: "core"` |
| REQ-RUST-206.0, 207.0 | `test_callees_sealed_write_trait_boundary` (V-03) | integration (real itoa) | `private::Sealed::write` returns 0 rows, 1 boundary (`trait_method_impls_not_recorded`, `implements_count: 12`, `suggested_search: "Sealed write"`) |
| REQ-RUST-204.0 | `test_callees_macro_expansion_site_origin` | integration (real itoa) | `<i8 as private::Sealed>::write` has `macro_expansion` call sites with non-null `origin` (`first_token` & `last_token` in `src/lib.rs`) |
| REQ-RUST-204.0 | `test_site_location_source_and_macro_origin` | unit | `source` site has `origin: null`; `macro_expansion` site parses `first_token` and `last_token` |
| REQ-RUST-203.0 | `test_callees_unresolved_edge_preserved` | unit | edge with `target_key: None` emits row with `target_key: null` and `unresolved_reason` |
| REQ-RUST-206.0 | `test_graph_gap_rules_all_five_cases` | unit | pins all 5 gap rules and sorted gap order on in-memory rows |

## 5 — Implementation plan (TDD)

1. **STUB:** create `site-location-record-builder.rs`, `graph-gap-reason-rules.rs`, `call-graph-walk-traversal.rs` with public types and `todo!()` bodies; extend `QueryCommandRequest` and error/response types; verify `cargo check`. Commit and push.
2. **RED:** add the unit tests and real-itoa integration tests from Section 4 (`tests/itoa-callees-journey-checks.rs`). Run `cargo test --release -p parseltongue-graph-query-commands` and record the exact failing test count and failure reasons. Commit and push.
3. **GREEN:** implement the minimum idiomatic functional Rust to pass all Part 2 tests while keeping all 16 Part 1 tests green. Run crate gates + itoa source acceptance gate. Commit and push (keep diff ≤ ~1,000 lines).
4. **REFACTOR + VERIFY:** check complexity with `codebase-memory`, clean up duplication, run all gates (`fmt`, `clippy -D warnings`, crate tests, itoa acceptance, release timing median of 5 runs on V-02, V-03, V-15), re-index `codebase-memory`, update Section 6 and LOG, and push.

## 6 — Quality gate results

Measured on 2026-12-03 on `research/tiny-rust-code-mapper`:

| Gate | Command | Result | Wall time | Peak RSS |
| --- | --- | --- | --- | --- |
| RED (unit) | `cargo test --release -p parseltongue-graph-query-commands --all-targets --all-features` at `792a205db` | 4 passed (Part 1), **5 failed (Part 2 `todo!()`)**, 0 ignored | 0:03.67 | 432,528 KiB |
| RED (itoa integration) | `cargo test --release -p parseltongue-graph-query-commands --test itoa-callees-journey-checks` at `792a205db` | 0 passed, **5 failed (exit 101 `todo!()`)**, 0 ignored | 0:28.43 | 347,972 KiB |
| Format | `cargo fmt --all -- --check` at `9f287627e` | PASS (0 diffs) | <1s | — |
| Clippy | `cargo clippy --release -p parseltongue-graph-query-commands --all-targets --all-features -- -D warnings` at `9f287627e` | PASS (0 warnings) | 0:00.67 | 196,988 KiB |
| Crate tests (GREEN + REFACTOR) | `cargo test --release -p parseltongue-graph-query-commands --all-targets --all-features` at `9f287627e` | **PASS: 26 passed** (9 unit + 5 Part 2 real-itoa + 12 Part 1 real-itoa), 0 failed, 0 ignored | 0:53.23 | 432,688 KiB |
| Producer acceptance | `cargo test --release -p parseltongue-cli-dispatcher-binary --test itoa-source-acceptance-tests -- --test-threads=1` at `95b8a84b2` | **PASS: 64 passed**, 0 failed, 0 ignored | 22:07.85 | 1,987,872 KiB |

Release CLI latency and determinism (median of 5 runs on `/home/ubuntu/phase8-work/accept2/e2e-out/full-graph-dataset.duckdb`, SHA-256 unchanged `d594ade21664498604c641e5e82b198129de7a762bb2dc43fb8c701b51e3ec07`):

| Query | Exit | Median | Min..Max | Max RSS | Deterministic |
| --- | --- | --- | --- | --- | --- |
| `Buffer::format` (V-02) | 0 | 0.0511 s | 0.0491..0.0525 s | 46,324 KiB | yes (5/5) |
| `private::Sealed::write` (V-03) | 0 | 0.0500 s | 0.0497..0.0578 s | 46,832 KiB | yes (5/5) |
| `<i8 as private::Sealed>::write` | 0 | 0.0517 s | 0.0481..0.0534 s | 45,776 KiB | yes (5/5) |
| `callees --entity format` (V-15) | 3 | 0.0502 s | 0.0494..0.0535 s | 45,664 KiB | yes (5/5) |

**`codebase-memory` REFACTOR audit:**
- Re-indexed after GREEN (`28,687` nodes, `69,396` edges) and queried cyclomatic complexity across `parseltongue-graph-query-commands/src`.
- Split `parse_forward_callees_arguments` (complexity 9 -> ≤4), `collect_node_boundary_record` (complexity 6 -> ≤4), and `build_query_response_bytes` (complexity 9 -> 6). Re-indexed after REFACTOR (`9f287627e`).

## 7 — Open questions and parked Part 1 chinks

- **Parked for Part 4 (user decision 2026-12-03, roll forward first):**
  1. Dangling non-null `target_node_identity_key` check in `read_dataset_edge_rows`.
  2. Allow `--` inside flag values (`--query '--foo'`).
  3. Wire `execute_query_request(&impl GraphQueryRowSourcePort)` at `lib.rs` boundary.
  4. Add `--help` usage text mentioning single-quoting keys (PRD 2.1 line 59).
  5. Update the "Where we are" summary at the top of `docs/phase-20261113/LOG-itoa-full-item-graph-progress.md`.

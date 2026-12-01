# Part 1 — the crate, the read-only dataset reader and `code-entities-search-fuzzy`

Back to the [index](README.md).

Status on 2026-12-02: **built (`80d1f592e`).** All 12 real-source search checks and 4
unit tests pass on pinned itoa. One known defect is listed in section 7.

**An agent sends a name it half remembers and gets back ranked candidates with exact keys,
read from the DuckDB file without changing it. This part builds the crate, the reader
and the search command; the two walks come in parts 2 and 3.**

## 1 — Rust work mode

Spec Mode + Delivery Mode + Reliability Mode. A CLI over a read-only DuckDB file. The
main risks are a wrong ranking that looks plausible and a write to the dataset.

## 2 — Executable requirements

### REQ-RUST-101.0: Read the dataset read-only

**WHEN** a command gets `--dataset-file-path P`
**THEN** the system SHALL open `P` with DuckDB `AccessMode::ReadOnly` and read the three
loader tables once
**AND** SHALL exit 4 with one stderr line `dataset_invalid: <detail>` and empty stdout when
`P` is not a file (checked before opening, so nothing is created), is not a DuckDB file,
lacks one of the tables or one of their columns (listed in the ARCH and in
`graph-dataset-file-writer.rs`; extra columns are allowed), or
`full_graph_dataset_info` does not hold exactly one row
**SHALL** leave the file's SHA-256, size and mtime and its directory's listing unchanged.

### REQ-RUST-102.0: Parse the search request

**WHEN** argv is `code-entities-search-fuzzy --dataset-file-path P --query TEXT [--limit N]`,
flags in any order
**THEN** the system SHALL build `QueryCommandRequest::EntitySearch`
**AND** SHALL exit 2 with one stderr line starting `malformed_request` and empty stdout for:
no or unknown command, unknown flag, repeated flag, a flag without a value, a missing
`--dataset-file-path` or `--query`, a query with no token (`''`, `'::'`, spaces), `--limit`
not an integer in 1 to 50
**SHALL** default `--limit` to 10.

### REQ-RUST-103.0: Tokens, leaf name and identifier words

**WHEN** a query is searched
**THEN** the tokens SHALL be the query split on Unicode whitespace and on `::`, empty
pieces dropped, lowercased, duplicates removed keeping the first
**AND** a node's leaf name SHALL be the text after the last `::` at bracket depth 0, where
`<`, `(`, `[`, `{` open, `>`, `)`, `]`, `}` close, the `>` of `->` does not close, and the
depth never goes below 0; the whole key when there is no such `::`
**AND** a node's identifier words SHALL be the key split on every character outside
`A-Za-z0-9_`, empty pieces dropped, lowercased.

### REQ-RUST-104.0: Match classes

**WHEN** a token is compared with a node (all fields lowercased)
**THEN** it SHALL take the first class it meets: 1 equals the leaf name, or the whole
query (trimmed, lowercased) equals the leaf name; 2 equals an identifier word; 3 (token at
least 3 bytes) is a substring of the key; 4 (at least 3 bytes) is a substring of the
signature; 5 (at least 3 bytes) `strsim::jaro_winkler(token, leaf)` rounded to 4 decimals
(`(x * 10000).round() / 10000`) is at least 0.85
**AND** a node SHALL match when at least one token matches; its `match_class` is the
lowest class over its matched tokens, and 0 when the trimmed query equals its key
(case-sensitive)
**SHALL** report `similarity` only for class 5, otherwise `null`.

`strsim` 0.11.1 was checked on 2026-12-01 (throwaway crate): `fromat`/`format` 0.9500,
`fromat`/`from` 0.9333, `format`/`from` 0.8250, the PRD's reference values.

### REQ-RUST-105.0: Total order

**WHEN** matches are ranked
**THEN** the order SHALL be: `match_class` 0 first; more tokens matched; lower best class;
lower sum of classes; higher best similarity, none last; input category rank (`LocalItem`,
`CrateRoot`, `FilePublicArea` 0, `ExternalDefinition` 1, `Builtin` 2, any other 3);
reachable outside the crate `true`, `false`, `null`; shorter key in bytes; key byte-wise
**SHALL** return the first `--limit` matches and `total_match_count`.

### REQ-RUST-106.0: Candidate fields

**WHEN** a match is returned
**THEN** it SHALL carry the fields of table 2.1, each `null` when not stored.

### REQ-RUST-107.0: Too many and no matches

**WHEN** `total_match_count` exceeds the limit
**THEN** `truncated` SHALL be true and `name_groups` SHALL list one group per (leaf name,
input category, item kind, owner kind) over all matches, with `count` and the first 3 keys
in rank order, groups in the rank order of their first member
**AND WHEN** nothing matches, `entry_points` SHALL list the nodes with
`node_reachable_outside_crate_flag = true`: item kind `Function` or `AssociatedFunction`
first, then `Struct`, `Enum`, `Union`, `Trait`, `TypeAlias`, `AssociatedType`, then the
rest, then key; at most 20, each `key`, `item_kind`, `signature`; with `entry_point_total`
**SHALL** list in `unmatched_tokens` every token no node matched, in token order.

### 2.1 — The output, `schema_version` 1

Every document starts with `schema_version` (1), `command`, and `dataset`: the five
columns of `full_graph_dataset_info` under their column names. Field order is the order
below; serde structs fix it. Absent values are `null`; lists are `[]`, never absent.

| Field | Type | Meaning, source |
| --- | --- | --- |
| `query`, `tokens`, `limit` | text, [text], int | the request after REQ-RUST-103 |
| `results` | [candidate] | ranked, at most `limit` |
| `total_match_count` | int | all matches |
| `truncated` | bool | `total_match_count > limit` |
| `unmatched_tokens` | [text] | REQ-RUST-107 |
| `name_groups` | [{`leaf_name`, `input_category`, `item_kind`, `owner_kind`, `count`, `first_keys`}] | `[]` unless truncated |
| `searched_fields` | [text] | always `["leaf_name", "key_words", "key", "signature"]` |
| `entry_points`, `entry_point_total` | [{`key`, `item_kind`, `signature`}], int | `[]` and 0 unless no match |
| `ranking_note` | text | "the order is a selection aid, not a fact about the code" |

Candidate:

| Field | Type | Source |
| --- | --- | --- |
| `key` | text | `node_qualified_path_text` |
| `match_class` | int 0-5 | REQ-RUST-104 |
| `token_matches` | [{`token`, `class`, `similarity`}] | matched tokens, token order |
| `input_category`, `item_kind`, `owner_kind`, `visibility` | text? | the node columns |
| `reachable_outside_crate` | bool? | `node_reachable_outside_crate_flag` |
| `signature` | text? | `node_signature_text` |
| `definition` | location? | payload `node_target_identity.occurrence_identity` when `kind` is `Definition`: `file` (`source_file_path`), `byte_start`, `byte_end` (`byte_range`), `text_kind` (`macro_expansion` when the file starts with `.parseltongue/macro-source/`, else `source`), `origin` (`null` for nodes: no token origin is stored on a node) |
| `generated_by_macro_call` | text? | key of the node whose parsed `node_identity_key_text` equals the parsed payload `node_generating_call_identity` (45 of 45 match on itoa, checked 2026-12-01) |
| `edges_in`, `edges_out` | {kind: count} | stored edge rows per `edge_relation_kind`, nonzero only, keys sorted |

## 3 — Rust design (L1/L2/L3 + traits)

- **New crate** `crates/parseltongue-graph-query-commands`, workspace member, binary of
  the same name. Dependencies: the loader's `duckdb` line, `serde` (derive), `serde_json`,
  `thiserror`, `strsim = "=0.11.1"`, the two path crates below.
- **L1 records** in `parseltongue-core-row-types`, new file
  `graph-query-row-records.rs`: `GraphQueryNodeRecord`, `GraphQueryEdgeRecord`,
  `GraphQueryDatasetInfo`, `GraphQueryRowTables { info, nodes, edges }`. Plain data, no
  dependency added to that crate. Edge record keeps relation kind, source key, target key
  (`Option`), resolution kind, unresolved reason, site file and range, dispatch text.
- **Seam** in `parseltongue-table-store-traits`: `GraphQueryRowSourcePort` with
  `fn read_graph_query_rows(&self) -> Result<GraphQueryRowTables, GraphQueryRowReadError>`.
  `GraphQueryRowReadError` (thiserror): `DatasetFileMissing`, `DatasetOpenFailed`,
  `DatasetTableMissing`, `DatasetColumnMissing`, `DatasetInfoRowCount`, `DatasetRowShapeInvalid`.
  The first five map to exit 4, the last to exit 1.
- **L3** `duckdb-dataset-row-reader.rs`: `DuckdbDatasetRowReader { path }` implements the
  port. Checks columns through `information_schema.columns`, then one `SELECT` per table;
  edge keys come from a `LEFT JOIN` of source and target identity to
  `node_qualified_path_text`. Rows are sorted in Rust after reading, so the insert order
  of the file never matters.
- **L1 pure** in the new crate, the ARCH modules: `query-request-argument-parser.rs`,
  `entity-search-ranking-rules.rs`, `query-response-document-builder.rs`,
  `graph-query-command-error.rs`. Search is
  `rank_entity_search_matches(&GraphQueryRowTables, &EntitySearchRequest) -> EntitySearchDocument`,
  an iterator pipeline: score every node, filter, sort with one comparator built from
  REQ-RUST-105, take the limit.
- **Binary** `main.rs`: parse, read, rank, print one JSON document and a newline, map
  errors to exits. No logic.
- `codebase-memory` queries run on 2026-12-01 (index re-built that day): `search_graph`
  `jaro_winkler`, `fuzzy search similarity`, `levenshtein` find only documents, no code to
  reuse; `open read only duckdb` finds the analysis adapter's openers; `read_loader_flag_value`
  finds the loader's flag helper (`main.rs` 12-18). The model for the reader is the loader's
  `open_dataset_store_connection` with `AccessMode::ReadOnly`
  (`graph-dataset-file-writer.rs`); it is not a dependency, because it returns loader types.

## 4 — Verification matrix

Real-source tests run the frozen or release `parseltongue` (as the loader's roundtrip test
does): map pinned itoa, export both tables, load with the release loader, once per test
binary, then run the release query binary. Expected values are the PRD's, written there
from SQL over the accepted file and re-checked by review B; they are asserted literally,
never computed by the code under test.

| req_id | test_id | test_type | assertion | metric |
| --- | --- | --- | --- | --- |
| 101 | `test_dataset_reader_rejects_missing_file` | integration | exit 4, stdout empty, path still absent | V-17 |
| 101 | `test_dataset_reader_rejects_invalid_files` | integration | text file, DuckDB without tables, one column dropped: exit 4 each | V-17 |
| 101 | `test_dataset_file_unchanged_after_search` | real source | SHA-256, size, mtime, directory listing equal before and after | V-25 (part) |
| 102 | `test_search_request_rejects_malformed_argv` | unit | each REQ-RUST-102 case is `MalformedRequest`; defaults | V-16 |
| 102 | `test_search_command_malformed_exit_two` | integration | exit 2, one stderr line `malformed_request…`, stdout empty | V-16 |
| 103 | `test_leaf_name_respects_bracket_depth` | unit | `<u128 as private::Sealed>::write` → `write`; `impl_Integer!(i8, u8)` leaf kept whole; `->` inside `<…>` | — |
| 104 | `test_jaro_winkler_reference_values_frozen` | unit | 0.95, 0.9333, 0.825 | — |
| 104/105 | `test_search_ranking_rules_on_rows` | unit, in-memory rows | class order, tie-break chain, null reachability last | — |
| 101-107 | `test_search_fromat_two_candidates` | real source | V-01 exactly | V-01 |
| 105/107 | `test_search_write_fourteen_grouped` | real source | V-09 | V-09 |
| 105 | `test_search_i8_write_first` | real source | V-10 | V-10 |
| 105 | `test_search_sealed_write_fourteen` | real source | V-11 | V-11 |
| 104 | `test_search_sealed_buffer_mulhi_classes` | real source | V-12 | V-12 |
| 107 | `test_search_digit_count_entry_points` | real source | V-13 | V-13 |
| 104 | `test_search_exact_key_class_zero` | real source | V-14 | V-14 |
| 106 | `test_search_candidate_fields_buffer_format` | real source | `Buffer::format`: `definition` `src/lib.rs` 3012..3484 `source`; `edges_out` `Calls` 5; `generated_by_macro_call` null; `<u128 as private::Sealed>::write`: `macro_expansion`, `generated_by_macro_call` not null | — |

## 5 — Implementation plan (TDD)

1. STUB: crate, records, port, empty modules with signatures; `cargo check`.
2. RED: unit tests above, then the real-source test file
   `tests/itoa-search-journey-checks.rs`; each fails for the intended reason.
3. GREEN: reader, parser, ranking, document, binary, smallest change per test.
4. REFACTOR: iterator pipelines, newtypes where a mix-up is possible (`EntityKeyText`),
   `query_graph` on complexity for the touched files.
5. Gates of AGENTS.md on the three touched crates and the itoa source tests; log entry.

## 6 — Quality gate results

Commits: STUB `35662e6d9`, RED `7751e3714`, GREEN `d28f8a40a`, REFACTOR `80d1f592e`.
Measured with `/usr/bin/time -v` on the session VM (8 CPUs), 2026-12-02.

| Gate | Result |
| --- | --- |
| `cargo fmt --all -- --check` | pass |
| clippy `-D warnings`, query crate and workspace | pass |
| query crate tests | 16 pass (4 unit, 12 real source), 33.9 s, 433 MB |
| itoa source acceptance tests | 64 pass, 0 fail, 22 min 25 s, 403 MB |
| workspace tests, `--skip test_lang_items_in_sysroot` | 695 pass, 0 fail, 4 ignored; **not PASS** while the test is skipped (AGENTS.md) |
| workspace build | pass |
| search requests V-01, V-09 to V-14, release, median of 5 | 0.07 to 0.08 s each, at most 48 MB |

- The fixture run gave the frozen generation digest `fdbe5e29…`, 173 nodes and 686 edge rows.
- The first GREEN run failed V-12. The cause was the code, not the spec: it compared the
  whole `match_class` first instead of "class 0 first". The fix is pinned by a unit case.
- The RED run's complete per-test output was not kept, so the RED failure count is not
  recorded. The GREEN commit has 1,192 changed lines, above the rule of about 1,000.

## 7 — Open questions

- **Defect, fix in part 2:** a node payload that is not JSON gives `definition: null`
  instead of exit 1 (`query-response-document-builder.rs`). It needs a typed row-shape error.

- Whether a whole-query class 1 (a leaf with spaces) should also count every token as
  matched. This part says yes: each token gets class 1.
- Oracle 1 label mapping (part 4): the producer's label rule works on production records,
  not on DuckDB keys; part 4 decides how keys map to labels.

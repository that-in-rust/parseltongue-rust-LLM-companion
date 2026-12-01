# ARCH — the three graph query commands

## The answer

**One new crate, `parseltongue-graph-query-commands`, with one binary of the same name and
three subcommands. A DuckDB adapter reads the loader's tables read-only into immutable row
tables; everything after that is pure Rust: request parsing, search classes and ranking,
the call walks, gaps and the JSON documents. No other crate changes behaviour.**

Status on 2026-12-01: design only; no code exists. It serves the
[PRD](PRD-itoa-graph-query-commands.md) in force at `25a005ac3`.

```text
argv ──► parse request (pure) ──► open dataset read-only (L3) ──► GraphQueryRowTables
   exit 2 on malformed              exit 4 on missing/invalid          │ immutable
                                                                        ▼
            search classes + ranking │ forward rows │ reverse walk + frontier   (pure)
                                                                        ▼
                                   gaps per node (pure) ──► document (pure) ──► stdout
                                                       exit 3 on unknown key, 1 on internal
```

## 1 — Layers and modules

Files follow the loader's layout (`#[path = "kebab-name.rs"]`, four-word names).

| Layer | File | Owns |
| --- | --- | --- |
| L1 pure | `query-request-argument-parser.rs` | `QueryCommandRequest` (three variants) from argv; every exit-2 case of PRD 2.1. |
| L1 pure | `entity-search-ranking-rules.rs` | leaf name, identifier words, the 6 classes, Jaro-Winkler at 4 decimals, the total order, `name_groups`, `entry_points`. |
| L1 pure | `call-graph-walk-traversal.rs` | callee rows; reverse breadth-first walk, lowest hop, `via` sets, frontier counts. |
| L1 pure | `graph-gap-reason-rules.rs` | the five gaps of PRD 2.4 per node, from node fields, key text and inbound counts per kind. |
| L1 pure | `site-location-record-builder.rs` | location objects: `source` or `macro_expansion`, with `origin` from `expansion_source_origin`. |
| L1 pure | `query-response-document-builder.rs` | serde structs in fixed field order; `dataset` block; exit-3 document. |
| L1 records | `parseltongue-core-row-types/src/graph-query-row-records.rs` | `GraphQueryNodeRecord`, `GraphQueryEdgeRecord`, `GraphQueryDatasetInfo`, `GraphQueryRowTables`; plain data, so the port in `parseltongue-table-store-traits` can name them. |
| L2 errors | `graph-query-command-error.rs` | `GraphQueryCommandError` enum; one exit status per variant. |
| L3 adapter | `duckdb-dataset-row-reader.rs` | opens with `access_mode=read_only`; checks the 3 tables and their columns; one SQL per table that joins identity keys to qualified paths; no write, no temp file. |
| binary | `main.rs` | argv → request → rows → document → stdout/stderr → exit status. Nothing else. |

- **Seam:** `GraphQueryRowSourcePort` (one method, `read_graph_query_rows`) is added to
  `parseltongue-table-store-traits`, as AGENTS.md requires for side effects. The DuckDB
  reader implements it; unit tests use an in-memory implementation.
- **Whole-table read:** 173 + 686 rows read in 0.03 to 0.05 s (review B, Python). The
  commands load both tables once and never issue per-node queries. Revisit only after a
  measured miss on a larger crate.
- **Dependencies:** `duckdb` with the loader's pinned version and features, `serde`,
  `serde_json`, `thiserror`, `strsim` (already in `Cargo.lock`). `strsim` is kept only if
  its `jaro_winkler` gives the three frozen reference values of PRD 2.2; otherwise the
  crate implements the formula itself. Checked 2026-12-01: it gives them.

## 2 — Data rules

- Keys are `node_qualified_path_text`; the identity JSON is used only to join and to read
  `occurrence_identity` for definition ranges.
- Inbound and outbound counts per relation kind are computed once per run from the edge
  table; `Contains` is counted but never makes a node "used".
- A trait impl member is recognised from the key text (`<T as Trait>::name`); the node
  rows hold no trait field (review A, F-04). The document labels this gap as derived from
  the key.
- Nulls stay `Option` through every layer and print as JSON `null`.

## 3 — Tests and expected data

| What | Where | Kind |
| --- | --- | --- |
| Pure rules (classes, order, walk, gaps, locations, argv) | `src/graph-query-commands-tests.rs` | unit, in-memory rows |
| Synthetic dataset (cycle, duplicate key, edge without target) | `tests/synthetic-dataset-query-checks.rs` | integration, test-only DuckDB file |
| Journeys, errors, properties on pinned itoa | `tests/itoa-query-journey-checks.rs` | real source: map, export, load, then the binary |
| Expected documents and oracle sets | `docs/phase-20261116/query-expectations/` | frozen, test-only |
| Oracle 1 builder | `query-expectations/itoa-expected-query-builder.py` | reads the phase-20261113 expected graph only |

## 4 — Open before the SPEC part

- Whether the label rule of `test_itoa_declarations_graph_equality` maps all 173 labels
  to qualified paths, so oracle 1 can reuse it (unverified).
- `strsim` 0.11.1 matches the three reference values (checked 2026-12-01, SPEC part 1).

# crates

Twelve workspace crates. Three of them build the three binaries; the rest are libraries.

```mermaid
flowchart TD
    CLI[parseltongue-cli-dispatcher-binary<br/>binary: parseltongue] --> SCH[parseltongue-stage-worker-scheduler]
    CLI --> SYN[parseltongue-syntax-span-extractor]
    CLI --> CGL[parseltongue-crate-graph-loader]
    CLI --> DUCK[parseltongue-duckdb-analysis-adapter]
    CLI --> TURSO[parseltongue-turso-store-adapter]
    SYN --> MAC[parseltongue-port-macro-expander]
    MAC --> SPAN[parseltongue-macro-span-records<br/>package ra_ap_span]
    DUCK --> TURSO
    LOAD[parseltongue-graph-dataset-loader<br/>binary] -.reads JSON exported by.-> CLI
    QRY[parseltongue-graph-query-commands<br/>binary] -.reads DuckDB file written by.-> LOAD
    SYN & CGL & DUCK & TURSO & QRY --> TRAITS[parseltongue-table-store-traits]
    TRAITS --> ROWS[parseltongue-core-row-types<br/>no dependencies]
```

| Crate | Role |
|-------|------|
| `parseltongue-cli-dispatcher-binary` | The `parseltongue` binary: verbs such as `map-workspace-full-run` and `export-published-stage-rows`; runs the stages. Holds the itoa acceptance tests and the pinned itoa source fixture |
| `parseltongue-stage-worker-scheduler` | Runs stage work on a bounded set of worker threads |
| `parseltongue-syntax-span-extractor` | Parses Rust with rust-analyzer's parser crates and extracts items, sites and edge evidence |
| `parseltongue-port-macro-expander` | Declarative macro expansion, ported from rust-analyzer |
| `parseltongue-macro-span-records` | Span records for that macro engine; replaces `ra_ap_span` through `[patch.crates-io]` |
| `parseltongue-crate-graph-loader` | Loads the crate graph of the workspace, plus the sysroot crates, and reads source files safely |
| `parseltongue-duckdb-analysis-adapter` | DuckDB: name resolution, node projection, relational analysis |
| `parseltongue-turso-store-adapter` | Turso: durable stage tables, frozen snapshots, atomic publication |
| `parseltongue-table-store-traits` | The ports (traits) the adapters implement |
| `parseltongue-core-row-types` | Plain row types shared by every crate; no dependencies |
| `parseltongue-graph-dataset-loader` | Binary: copies the exported node and edge JSON into one DuckDB file |
| `parseltongue-graph-query-commands` | Binary: `search`, `callees`, `callers --hops N` over that DuckDB file, read-only |

Side effects (files, databases, processes) live only in the adapter crates, behind the traits
of `parseltongue-table-store-traits`. The measured crate map is in
[MAP](../docs/graph-producer/MAP-parseltongue-crates-as-measured.md).

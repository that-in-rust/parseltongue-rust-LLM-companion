# crates

The workspace has four crates. `parseltongue-cli-dispatcher-binary` builds the `parseltongue` command. The other three are libraries.

```mermaid
flowchart TD
    CLI[parseltongue-cli-dispatcher-binary<br/>binary: parseltongue] --> ADAPTER[parseltongue-v2-rustc-adapter]
    CLI --> TRAITS[parseltongue-table-store-traits]
    CLI --> ROWS[parseltongue-core-row-types<br/>no dependencies]
    ADAPTER --> TRAITS
    ADAPTER --> ROWS
    TRAITS --> ROWS
```

Arrows point from a crate to the crates it depends on in `Cargo.toml`.

| Crate | Role |
|-------|------|
| `parseltongue-cli-dispatcher-binary` | Parses commands, coordinates indexing and prints answers |
| `parseltongue-v2-rustc-adapter` | Runs `rustc` and rust-analyzer, reads and writes DuckDB, and answers queries |
| `parseltongue-table-store-traits` | Defines the storage, analyzer and fingerprint traits, plus their shared error type |
| `parseltongue-core-row-types` | Defines the records shared by the other crates |

## How indexing works

```mermaid
flowchart LR
    INDEX[parseltongue index] --> RUSTC[rustc<br/>THIR and MIR]
    INDEX --> RA[rust-analyzer<br/>symbols, references, diagnostics]
    INDEX --> CBM[Codebase Memory<br/>general code map]
    RUSTC --> DB[(.parseltongue/graph.duckdb)]
    RA --> DB
    CBM --> STORE[(Codebase Memory store)]
    DB --> QUERY[inspect, callers, hazards, sql and other queries]
    STORE --> PASS[parseltongue cbm]
```

- `run_index_command` in the CLI crate coordinates all three tools.
- Each save writes a temporary DuckDB file, then renames it over the old one.
- If a target fails to compile, its earlier facts are kept and marked as coming from a prior build. rust-analyzer supplies partial call data where it can.
- Codebase Memory keeps its own store. DuckDB records only its index status and project name.

## Where to find the code

| File in `parseltongue-v2-rustc-adapter/src` | Responsibility |
|------|------|
| `rustc_thir_mir_collector.rs` | Runs `cargo rustc` and parses THIR and MIR |
| `rust_analyzer_overlay.rs` | Collects symbols, references, diagnostics and fallback calls |
| `indexed_adjacency_store.rs` | Holds the graph in memory, loads it and saves it to DuckDB |
| `readonly_sql_runner.rs` | Runs the read-only queries behind `inspect`, the focused commands and `sql` |
| `workspace_fingerprint_scanner.rs` | Detects source changes and applies the reindex cooldown |
| `vendor_binary_resolver.rs` | Finds or extracts the rust-analyzer and Codebase Memory binaries |

## Current boundaries

- Only the adapter crate depends on DuckDB.
- Files and processes are not limited to the adapter. The CLI also reads and writes files and starts Codebase Memory.
- The CLI uses the adapter's concrete types and functions directly, so the traits do not isolate it from the adapter.

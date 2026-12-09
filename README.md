# Parseltongue v2.0.0

Most code-graph tools (like [Codebase Memory MCP](https://github.com/DeusData/codebase-memory-mcp)) read the text you typed. Parseltongue pairs with Codebase Memory MCP and asks the Rust compiler (`rustc` THIR + MIR) what it actually built, saving compiler-proven facts into a local DuckDB file so coding agents can query them with SQL.

## The entire CLI (4 verbs)

```sh
parseltongue index [DIR] [--features F1,F2]   # Index via CBM + rustc THIR/MIR (+ RA fallback) -> <DIR>/.parseltongue/graph.duckdb
parseltongue cbm <ARGS...>                    # Forward queries verbatim to Codebase Memory MCP CLI
parseltongue schema [DIR]                     # Print DuckDB tables, columns, and distinct enum values
parseltongue sql "<QUERY>" [DIR]              # Run read-only SQL against <DIR>/.parseltongue/graph.duckdb
```

Flags: `--help`, `--version`, `--licenses`.

## 60-second example: does this build page anyone?

Fixture: [`docs/fixtures/pager/src/main.rs`](docs/fixtures/pager/src/main.rs) has two `#[cfg]` alert paths: `log_only` (default) and `page` (`--features live`).

```sh
parseltongue index docs/fixtures/pager
parseltongue index docs/fixtures/pager --features live

parseltongue sql \
  "SELECT build_config, owner_short, target_short, relation FROM v2_edges WHERE owner_short = 'alert'" \
  docs/fixtures/pager
```

Result:
- `default:pager:bin:pager`: `alert -> log_only`
- `live:pager:bin:pager`: `alert -> page`

## What `rustc` MIR catches that text graphs cannot see

Measured with the standalone single binary (`codebase-memory-mcp v0.12.1` + `rust-analyzer 2026-12-07` + DuckDB embedded, zero external companions):

| Repository | Targets | Time | Total Edges | L1 Calls | `implicit_try` | MIR Lifecycle |
| --- | --- | --- | --- | --- | --- | --- |
| [`tokio`](https://github.com/tokio-rs/tokio) (`feddb7f`, `--features full`) | 7 / 7 (0 failed) | 37.9 s cold / **12.8 s warm** | **21,038** | 16,992 | 345 | 3,701 |
| [`ripgrep`](https://github.com/BurntSushi/ripgrep) (`3e85c6c`) | 10 / 10 (0 failed) | 28.7 s cold | **15,190** | 11,459 | 507 | 3,224 |
| [`serde`](https://github.com/serde-rs/serde) (`0233d41`) | 3 / 3 (0 failed) | 12.6 s cold | **32,078** | 7,674 | 0 | 24,404 |

See [`docs/journal/2026-12-09-v2.0.0-field-validation.md`](docs/journal/2026-12-09-v2.0.0-field-validation.md) for full relation breakdowns and [`docs/d04-phase-20261209/QUERY-REFERENCE.md`](docs/d04-phase-20261209/QUERY-REFERENCE.md) for CI-tested DuckDB SQL queries (including cycle-safe `WITH RECURSIVE` multi-hop callers).

## Broken-code resilience

- **Code compiles:** saves exact `rustc` THIR + MIR facts (`rustc_thir`, `rustc_mir`).
- **Code has syntax/type errors:** falls back to `rust-analyzer` (`ra-hir`) and marks Level-2 MIR unavailable until the build passes.
- **Both fail:** surfaces an explicit `ra_fallback_error` + stderr diagnostic, preserves your last good snapshot (`prior-build`), and exits `1`.

## Build from source

```sh
cargo build --release --bin parseltongue
```

[D04 Executable Specification](docs/d04-phase-20261209/D04-MASTER-SPEC.md) · [SQL Query Reference](docs/d04-phase-20261209/QUERY-REFERENCE.md) · [Backlog](docs/d04-phase-20261209/BACKLOG.md)

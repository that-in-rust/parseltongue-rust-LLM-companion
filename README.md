# Parseltongue

Parseltongue maps a Rust crate into a full item-level dependency graph. Coding agents can
then search it and walk its call graph from the command line, and get JSON answers.

**Current state:** the graph for pinned **itoa 1.0.18** is built from real source and
accepted. It has 173 nodes and 686 edge rows, and equals the frozen expected graph row for
row. Three read-only query commands answer questions over that graph. Other crates are
not in scope yet.

## What it does

```mermaid
flowchart LR
    A[Rust source<br/>pinned itoa] -->|parseltongue<br/>map-workspace-full-run| B[(Turso store<br/>published stage rows)]
    B -->|parseltongue<br/>export-published-stage-rows| C[nodes.json<br/>edges.json]
    C -->|parseltongue-graph-dataset-loader| D[(full-graph-dataset.duckdb)]
    D -->|parseltongue-graph-query-commands| E[JSON for coding agents]
```

| Binary | Crate | Job |
| --- | --- | --- |
| `parseltongue` | `parseltongue-cli-dispatcher-binary` | Parses, expands macros, resolves calls and stores the graph |
| `parseltongue-graph-dataset-loader` | `parseltongue-graph-dataset-loader` | Copies the exported graph into one DuckDB file |
| `parseltongue-graph-query-commands` | `parseltongue-graph-query-commands` | Searches the DuckDB file and walks its `Calls` edges |

The graph stores every item outside function bodies (private items, fields and enum
variants included), one file-area node per file, and every `use`. The relation kinds are
`contains`, `calls`, `imports`, `uses_type`, `reads`, `implements`, `reexports`, `derives`,
`generates` and `expands`. Each source site is one edge row, with its file, byte range
and resolution state.

## Build

The workspace depends on a local rust-analyzer checkout, used only for its parser crates,
at `../rust-tools/rust-analyzer`:

```bash
cargo build --release --workspace
```

## Run on itoa

```bash
# 1. build the graph
target/release/parseltongue map-workspace-full-run \
  --workspace-root-path-value <itoa-checkout> \
  --workspace-store-file-path store.db \
  --worker-thread-count-value 2 \
  --mapping-final-stage-kind full-item-dependency-graph \
  --sysroot-source-scope-kind declarations

# 2. export nodes and edges
target/release/parseltongue export-published-stage-rows --workspace-store-file-path store.db \
  --stage-owned-table-name item-effective-visibility-records > nodes.json
target/release/parseltongue export-published-stage-rows --workspace-store-file-path store.db \
  --stage-owned-table-name edge-evidence-record-table > edges.json

# 3. load into DuckDB
target/release/parseltongue-graph-dataset-loader --node-export-file-path nodes.json \
  --edge-export-file-path edges.json --dataset-output-file-path graph.duckdb
```

## Query the graph

```bash
Q=target/release/parseltongue-graph-query-commands

$Q search  --dataset-file-path graph.duckdb --query fromat            # fuzzy entity search
$Q callees --dataset-file-path graph.duckdb --entity 'itoa::src/lib.rs::Buffer::format'
$Q callers --dataset-file-path graph.duckdb --entity 'itoa::src/u128_ext.rs::mulhi' --hops 3
$Q --help
```

- **Output:** stdout carries one JSON document (schema version 1). Errors go to stderr as one line each.
- **Exit codes:**
  - `0`: success;
  - `1`: internal or row-shape failure;
  - `2`: malformed request;
  - `3`: entity not found or ambiguous, with candidates on stdout;
  - `4`: dataset file missing or invalid.
- **Gaps are reported:** where the stored graph is known to be incomplete for a node, the
  answer says so with a typed reason, for example `trait_impl_member_dispatch_not_recorded`.
  An entity with no callers also reports the other edge kinds that point at it.
- **Read-only:** the DuckDB file is opened read-only and stays byte-identical.
- **Measured speed:** about 0.05 s and 46 MB per query on itoa, as the median of 5 release runs.

## Repository layout

```text
crates/                  12 workspace crates, all named parseltongue-*
docs/phase-20261113/     graph producer: PRD, ARCH, SOP, SPEC, LOG, frozen expected itoa graph
docs/phase-20261116/     query CLI: PRD, ARCH, SPEC parts 1-4, backlog, reviews
docs/phase-20261111/     pin manifests that the code and tests still read
tools/                   build script read by the code, plus older qualification scripts
.agents/skills/          Rust skills used by coding agents in this repository
AGENTS.md                rules for agents (CLAUDE.md links to it)
```

## Tests

```bash
cargo test --release -p parseltongue-graph-query-commands --all-targets
cargo test --release -p parseltongue-cli-dispatcher-binary \
  --test itoa-source-acceptance-tests -- --test-threads=1
```

The full workspace gate is in [AGENTS.md](AGENTS.md). `test_lang_items_in_sysroot` is
skipped because of an open defect, so the workspace gate does not count as a pass until it
is fixed.

## Where to read next

- Progress and status: [LOG — Where we are](docs/phase-20261113/LOG-itoa-full-item-graph-progress.md)
- What the query commands promise: [PRD](docs/phase-20261116/PRD-itoa-graph-query-commands.md)
- How the graph is built: [ARCH](docs/phase-20261113/ARCH-itoa-full-item-graph-pipeline.md)
- Earlier release (v1.7.2, CozoDB, tree-sitter): tag
  [`legacy-main-before-promotion-20261203`](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/tree/legacy-main-before-promotion-20261203)

## License

MIT OR Apache-2.0

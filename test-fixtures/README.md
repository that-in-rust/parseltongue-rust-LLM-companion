# Parseltongue test fixtures

Fixtures 1 and 2 use the same source from `itoa` 1.0.18. Choose a fixture according to the question you want to answer. Run the commands in each guide from the repository root.

| Question | Where to start | What it checks |
| --- | --- | --- |
| Does Parseltongue still produce the graph we accepted for `itoa`? | [Fixture 1 · Frozen expected graph](fixture-1/README.md) | The graph producer's acceptance tests compare source-backed nodes and relationship sites with the frozen baseline. |
| Which calls does the Rust compiler see in that same code? | [Fixture 2 · Compiler evidence](fixture-2/README.md) | Reproduce 234 typed call expressions and compare eight `Buffer` sites with Fixture 1 by owner, target, file and byte range. |
| Can an agent index and query another Rust crate end to end? | [External repositories](#external-repositories) | Exercise the mapping, export, load and query pipeline on five small crates. The table records pipeline measurements. |

## External repositories

- `test-fixtures/test-repos/` is **gitignored** so cloned repositories never enter this repo's history.
- Every repository below is under 5,000 LOC (`src/**/*.rs`), MIT/Apache-2.0 licensed, and pinned to a specific commit so results are reproducible.

```mermaid
flowchart LR
    CLONE["1. Shallow clone<br/>git fetch --depth 1 &lt;sha&gt;"] --> LOCK["2. Lock & cache<br/>cargo generate-lockfile<br/>cargo fetch"]
    LOCK --> MAP["3. Map crate<br/>parseltongue map-workspace-full-run"]
    MAP --> EXP["4. Export JSON<br/>nodes + edges"]
    EXP --> LOAD["5. Load DuckDB<br/>parseltongue-graph-dataset-loader"]
    LOAD --> QRY["6. Query CLI<br/>search · callers · callees"]
```

## Measured 5 small Rust repositories (< 5,000 LOC)

All 5 repositories below were shallow-cloned into `test-fixtures/test-repos/`, mapped with `parseltongue map-workspace-full-run --sysroot-source-scope-kind declarations`, loaded into DuckDB, and queried (`search`, `callers`, `callees`) by `external-repo-pipeline-journey-checks.rs` (2026-12-04, **5/5 PASS** in 17.62 s combined, 252,840 KiB peak RSS).

| # | Repo | GitHub | Pinned commit | Files / LOC | Map wall / RSS | Nodes | Edges | Calls (resolved / total) | Type uses | Reads | Implements | Imports |
| --- | --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | `cfg-if` | `https://github.com/rust-lang/cfg-if.git` | `14432a28` | 1 / 220 | 2.14 s / 218 MiB | 3 | 2 | 0 / 0 | 0 | 0 | 0 | 0 |
| 2 | `fnv` | `https://github.com/servo/rust-fnv.git` | `4e55052a` | 1 / 540 | 2.32 s / 227 MiB | 25 | 51 | 4 / 7 | 17 | 4 | 2 | 5 |
| 3 | `scopeguard` | `https://github.com/bluss/scopeguard.git` | `bb988222` | 1 / 595 | 2.92 s / 199 MiB | 44 | 81 | 9 / 17 | 23 | 1 | 3 | 6 |
| 4 | `hex` | `https://github.com/KokaKiwi/rust-hex.git` | `e25a8701` | 3 / 766 | 3.57 s / 259 MiB | 71 | 480 | 30 / 65 | 107 | 249 | 2 | 6 |
| 5 | `heck` | `https://github.com/withoutboats/heck.git` | `252c1906` | 9 / 866 | 3.78 s / 259 MiB | 124 | 342 | 25 / 70 | 85 | 0 | 8 | 68 |

*Note:* counts above are **stored rows** from the current mapper, not frozen expected-graph matches (only pinned `itoa 1.0.18` has a frozen expected graph). `cfg-if` is almost entirely a `macro_rules!` definition with no items outside macro/test blocks, so it stores 3 nodes and 2 containment edges.

## Shallow-cloning a repository into `test-fixtures/test-repos/`

Example for `heck` (used by `test_index_query_external_repo`):

```bash
mkdir -p test-fixtures/test-repos/heck
git -C test-fixtures/test-repos/heck init
git -C test-fixtures/test-repos/heck fetch --depth 1 https://github.com/withoutboats/heck.git 252c1906cefefb8d13ecad7fce7b8f27ce6437e0
git -C test-fixtures/test-repos/heck checkout FETCH_HEAD
cargo generate-lockfile --manifest-path test-fixtures/test-repos/heck/Cargo.toml
```

Library crates on GitHub usually omit `Cargo.lock`, which `parseltongue map-workspace-full-run` requires to pin the crate graph; `cargo generate-lockfile` creates it locally (and root `Cargo.toml` has `exclude = ["test-fixtures"]` so Cargo keeps these repos isolated from our workspace). If a repo declares external dependencies or dev-dependencies (such as `hex`), also run `cargo fetch --manifest-path test-fixtures/test-repos/<repo>/Cargo.toml` so `cargo metadata --offline` can resolve them locally.

To shallow-clone all 5 at their pinned commits:

```bash
clone_pinned() {
  local name="$1" url="$2" sha="$3"
  mkdir -p "test-fixtures/test-repos/${name}"
  git -C "test-fixtures/test-repos/${name}" init -q
  git -C "test-fixtures/test-repos/${name}" fetch --depth 1 -q "${url}" "${sha}"
  git -C "test-fixtures/test-repos/${name}" checkout -q FETCH_HEAD
  if [ ! -f "test-fixtures/test-repos/${name}/Cargo.lock" ]; then
    cargo generate-lockfile --manifest-path "test-fixtures/test-repos/${name}/Cargo.toml"
  fi
  cargo fetch --manifest-path "test-fixtures/test-repos/${name}/Cargo.toml"
}

clone_pinned cfg-if     https://github.com/rust-lang/cfg-if.git     14432a28e180ec717933714aed7828fc7ed2fd29
clone_pinned fnv        https://github.com/servo/rust-fnv.git       4e55052a343a4372c191141f29a17ab829cf1dbc
clone_pinned scopeguard https://github.com/bluss/scopeguard.git     bb988222848d39b0b9037b29da3a3a1eb05ebf4b
clone_pinned hex        https://github.com/KokaKiwi/rust-hex.git    e25a8701f7f6b5ec4acedffcb4a45cfb69cc34eb
clone_pinned heck       https://github.com/withoutboats/heck.git    252c1906cefefb8d13ecad7fce7b8f27ce6437e0
```

## Indexing and querying any repository here

```bash
# 1. Build the three release binaries
cargo build --release -p parseltongue-cli-dispatcher-binary \
  -p parseltongue-graph-dataset-loader \
  -p parseltongue-graph-query-commands

# 2. Index the repository into a Turso stage store
target/release/parseltongue map-workspace-full-run \
  --workspace-root-path-value "$(pwd)/test-fixtures/test-repos/heck" \
  --workspace-store-file-path /tmp/heck-stage.db \
  --worker-thread-count-value 2 \
  --mapping-final-stage-kind full-item-dependency-graph \
  --sysroot-source-scope-kind declarations

# 3. Export nodes and edges JSON
target/release/parseltongue export-published-stage-rows \
  --workspace-store-file-path /tmp/heck-stage.db \
  --stage-owned-table-name item-effective-visibility-records > /tmp/heck-nodes.json
target/release/parseltongue export-published-stage-rows \
  --workspace-store-file-path /tmp/heck-stage.db \
  --stage-owned-table-name edge-evidence-record-table > /tmp/heck-edges.json

# 4. Load into a single read-only DuckDB file
target/release/parseltongue-graph-dataset-loader \
  --node-export-file-path /tmp/heck-nodes.json \
  --edge-export-file-path /tmp/heck-edges.json \
  --dataset-output-file-path /tmp/heck-graph.duckdb

# 5. Query the DuckDB graph
target/release/parseltongue-graph-query-commands search \
  --dataset-file-path /tmp/heck-graph.duckdb --query 'transform'
```

# Test Fixtures — External Rust Repositories (< 5,000 LOC)

This folder holds the plan and local checkout location for external Rust repositories used to test Parseltongue end-to-end (mapping a new Rust codebase into DuckDB and querying it with the CLI).

- `test-fixtures/test-repos/` is **gitignored** so cloned repositories never enter this repo's history.
- Every repository below is under 5,000 LOC (`src/**/*.rs`), MIT/Apache-2.0 licensed, and pinned to a specific commit so results are reproducible.

## Planned 5 small Rust repositories (< 5,000 LOC)

| # | Repo | GitHub | Pinned commit | Approx. LOC (`src/`) | What it tests |
| --- | --- | --- | --- | --- | --- |
| 1 | `cfg-if` | `https://github.com/rust-lang/cfg-if.git` | `14432a28e180ec717933714aed7828fc7ed2fd29` | ~220 | `macro_rules!`, `cfg` attributes, `no_std` |
| 2 | `fnv` | `https://github.com/servo/rust-fnv.git` | `4e55052a343a4372c191141f29a17ab829cf1dbc` | ~370 | `Hasher` / `BuildHasher` / `Default` trait impls, `no_std` |
| 3 | `scopeguard` | `https://github.com/bluss/scopeguard.git` | `bb988222848d39b0b9037b29da3a3a1eb05ebf4b` | ~600 | Generics, `Drop`, closures, `macro_rules!` |
| 4 | `hex` | `https://github.com/KokaKiwi/rust-hex.git` | `e25a8701f7f6b5ec4acedffcb4a45cfb69cc34eb` | ~690 | `FromHex` / `ToHex` traits, custom error enums, multi-file layout |
| 5 | `heck` | `https://github.com/withoutboats/heck.git` | `252c1906cefefb8d13ecad7fce7b8f27ce6437e0` | ~860 | 9-file module tree, cross-module helper calls, one trait per case style |

## Shallow-cloning a repository into `test-fixtures/test-repos/`

Example for `heck` (used by `test_index_query_external_repo`):

```bash
mkdir -p test-fixtures/test-repos/heck
git -C test-fixtures/test-repos/heck init
git -C test-fixtures/test-repos/heck fetch --depth 1 https://github.com/withoutboats/heck.git 252c1906cefefb8d13ecad7fce7b8f27ce6437e0
git -C test-fixtures/test-repos/heck checkout FETCH_HEAD
cargo generate-lockfile --manifest-path test-fixtures/test-repos/heck/Cargo.toml
```

Library crates on GitHub usually omit `Cargo.lock`, which `parseltongue map-workspace-full-run` requires to pin the crate graph; `cargo generate-lockfile` creates it locally (and root `Cargo.toml` has `exclude = ["test-fixtures"]` so Cargo keeps these repos isolated from our workspace).

To shallow-clone all 5 at their pinned commits:

```bash
clone_pinned() {
  local name="$1" url="$2" sha="$3"
  mkdir -p "test-fixtures/test-repos/${name}"
  git -C "test-fixtures/test-repos/${name}" init -q
  git -C "test-fixtures/test-repos/${name}" fetch --depth 1 -q "${url}" "${sha}"
  git -C "test-fixtures/test-repos/${name}" checkout -q FETCH_HEAD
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

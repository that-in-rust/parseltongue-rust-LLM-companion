```
╔═════════════════════════════════════════════════════════════════════════════╗
║                                                                             ║
║          🦀 v1.9.0 — COMPILER-GROUNDED LEVEL 1 + LEVEL 2 (RUST) 🦀          ║
║                                                                             ║
╠═════════════════════════════════════════════════════════════════════════════╣
║                                                                             ║
║   ✅ What Works (Proposal 3 · External rustc + rust-analyzer + DuckDB):     ║
║      • Verified site-for-site on Fixture 3 (tokio-rs/mini-redis, 3d93b42bc):║
║        2,902 L1 rustc THIR calls, 138 ? (FromResidual) chains,              ║
║        157 unwind_cleanup, 87 implicit_drop, 63 vtable_unsize,              ║
║        33 live_guard_at_call, 4 negative_guard_released_before_call (0 FP)  ║
║      • Always-broken workspace overlay verified (B1 syntax, B2 type,        ║
║        B3 borrowck E0382) + 5 otel inactive_code regions via rust-analyzer  ║
║      • Indexed DuckDB v2 store (TursoDB + DuckDB only): <1 ms offline       ║
║        adjacency queries (measured 0.16 ms on Fixture 3)                    ║
║      • Offline CLI queries: search, callees, callers, impact (Function      ║
║        Impact Card), implicit-try, live-guards, unwind-cleanup, vtable-unsize║
║      • Fixture 1/2 regression baseline preserved (itoa 1.0.18: 173 / 686)   ║
║                                                                             ║
║   📦 Previous releases:                                                     ║
║      • v1.8.2 (tag: last-sql-syntax-resolver) — Final SQL-syntax release    ║
║      • v1.7.2 (tag: legacy-main-before-promotion-20261203)                  ║
║                                                                             ║
╚═════════════════════════════════════════════════════════════════════════════╝
```

# Parseltongue

```bash
# Map a Rust crate into a full item graph, then copy it into one DuckDB file
parseltongue map-workspace-full-run --workspace-root-path-value ./itoa ...   # see Quick Start
parseltongue-graph-dataset-loader --dataset-output-file-path graph.duckdb ...

# Query from your LLM agent
parseltongue-graph-query-commands callers --dataset-file-path graph.duckdb \
  --entity 'itoa::src/u128_ext.rs::mulhi' --hops 3
```

---

## LLM Agent System Prompt

Copy this block into your agent's system prompt. It lists every command with its exact
flags.

```text
PARSELTONGUE GRAPH QUERY CLI — binary: parseltongue-graph-query-commands
Every command takes --dataset-file-path <graph.duckdb> and prints ONE JSON document on stdout.
Entity keys look like: <crate>::<file>::<item path>  (e.g. itoa::src/lib.rs::Buffer::format)
External targets have no file: str::len, core::hint::unreachable_unchecked
Single-quote keys that contain <, > or spaces: 'itoa::src/lib.rs::<u128 as Unsigned>::fmt'

STEP 1 — FIND THE EXACT KEY
  search  --query TEXT [--limit 1..50, default 10]   → ranked candidates with exact keys,
                                                       edge counts, signature, location
STEP 2 — WALK LEVEL 1 + LEVEL 2 (OFFLINE, <10 ms, ZERO COMPILER STARTUP)
  callees --entity KEY                               → what KEY calls, one row per call site
  callers --entity KEY [--hops 1..10, default 1]     → who calls KEY, up to N hops back
  impact  --entity KEY                               → Function Impact Card (callers + callees + L2 + coverage)
  implicit-try | live-guards | unwind-cleanup | vtable-unsize → Level 2 compiler-grounded edges
STEP 3 — READ THE GAPS & PROVENANCE BEFORE TRUSTING A ZERO
  every walk returns "boundaries": nodes where the stored graph is known to be incomplete,
  each with a typed reason (see "Gaps" below)

EXIT CODES: 0 ok · 1 internal · 2 malformed request · 3 entity not found/ambiguous
            (stdout then carries candidates) · 4 dataset missing or invalid
WORKFLOW: search → pick key → callees / callers → check boundaries → open the cited byte ranges
```

---

## The Problem

```mermaid
graph LR
    subgraph "Without Parseltongue"
        A[LLM Agent] -->|grep / read files| B[raw text matches]
        B --> C[guessed relationships]
        C --> D[confident wrong answers]
    end
```

**Agents read code as text.** grep finds `write` in 14 places but cannot say which `write`
a call goes to, whether a macro generated it, or whether "0 callers" means unused or not
recorded.

---

## The Solution

```mermaid
graph LR
    subgraph "With Parseltongue"
        A[LLM Agent] -->|CLI query| B[exact keys + call sites]
        B --> C[stated gaps]
        C --> D[answers it can check]
    end
```

**Code is a graph, not text.** Parseltongue:
1. **Parses** the crate with rust-analyzer's parser crates, used as a library, and expands its macros
2. **Resolves** every call to a named target, or stores one typed reason why it could not
3. **Stores** one edge row per source site, with file and byte range, then copies the graph to DuckDB
4. **Answers** agent queries from that file, read-only, as JSON

### End-to-End Architecture

```mermaid
flowchart LR
    subgraph Inputs
        SRC[Rust Crate Source<br/>Cargo.toml + Cargo.lock]
        CORE[Rust Sysroot<br/>core declarations]
    end

    subgraph Producer["Producer: parseltongue"]
        PARSE[Parse & Expand Macros<br/>ra_ap_syntax + macro port]
        RESOLVE[DuckDB Name Resolution<br/>& Graph Projection]
        TURSO[(Turso Stage Store<br/>frozen snapshots)]
        PARSE --> RESOLVE --> TURSO
    end

    subgraph Export["Loader: parseltongue-graph-dataset-loader"]
        JSON[nodes.json + edges.json]
        DUCK[(graph.duckdb<br/>single read-only file)]
        JSON --> DUCK
    end

    subgraph Consumer["Query CLI: parseltongue-graph-query-commands"]
        Q1[search]
        Q2[callees]
        Q3[callers --hops N]
    end

    AGENT[LLM Coding Agent<br/>JSON Schema v1 + typed gaps]

    SRC --> PARSE
    CORE --> RESOLVE
    TURSO -->|export-published-stage-rows| JSON
    DUCK --> Q1 & Q2 & Q3
    Q1 & Q2 & Q3 --> AGENT
```

---

## Impact Analysis

> *"If I change `mulhi`, who is affected?"*

**One query:**
```bash
parseltongue-graph-query-commands callers --dataset-file-path graph.duckdb \
  --entity 'itoa::src/u128_ext.rs::mulhi' --hops 2
```
```json
{"hops":2,"result_count":2,
 "results":[
   {"hop":1,"key":"itoa::src/lib.rs::div_rem_1e16","via":[{"key":"itoa::src/u128_ext.rs::mulhi","sites":1}]},
   {"hop":2,"key":"itoa::src/lib.rs::<u128 as Unsigned>::fmt","via":[{"key":"itoa::src/lib.rs::div_rem_1e16","sites":2}]}],
 "hop_limit":{"reached":true,"frontier":[{"key":"itoa::src/lib.rs::<u128 as Unsigned>::fmt","unreported_caller_count":1}],"total":1},
 "boundaries":[{"key":"itoa::src/lib.rs::<u128 as Unsigned>::fmt","gaps":["trait_impl_member_dispatch_not_recorded"]}]}
```
(Trimmed with `jq`. Real output from the accepted itoa dataset.)

The agent learns three things: 2 callers within 2 hops, 1 more caller beyond the limit, and
that calls through the `Unsigned` trait are not linked to this impl member.

```mermaid
flowchart BT
    M["itoa::src/u128_ext.rs::mulhi<br/>(target)"]
    D["itoa::src/lib.rs::div_rem_1e16<br/>(hop 1 — 1 site)"]
    F["itoa::src/lib.rs::&lt;u128 as Unsigned&gt;::fmt<br/>(hop 2 — 2 sites)"]
    MORE["+1 caller beyond --hops 2<br/>(hop_limit frontier)"]
    GAP["Boundary gap:<br/>trait_impl_member_dispatch_not_recorded"]

    M -->|called by| D
    D -->|called by| F
    F -.-> MORE
    F -.-> GAP

    style M fill:#e8f4fd,stroke:#2b6cb0
    style GAP fill:#fff5f5,stroke:#c53030,stroke-dasharray: 5 5
    style MORE fill:#fefcbf,stroke:#b7791f,stroke-dasharray: 5 5
```

---

## Jobs To Be Done

Sizes were measured on the itoa dataset. Tokens are estimated as bytes ÷ 4.

| User Job | Command | Output size |
|----------|---------|-------------|
| "Find the function I misspelled" | `search --query fromat` | 1.6 KB (~400 tokens) |
| "Which of the many `write`s?" | `search --query write` | 8.1 KB (~2K tokens) |
| "Nothing matches, where do I start?" | `search --query 'digit count'` | 3.1 KB (~800 tokens) |
| "What does this call?" | `callees --entity 'itoa::src/lib.rs::Buffer::format'` | 3.6 KB (~900 tokens) |
| "Who calls this, 3 hops back?" | `callers --entity 'itoa::src/u128_ext.rs::mulhi' --hops 3` | 3.2 KB (~800 tokens) |
| "Is this constant unused?" | `callers --entity 'itoa::src/lib.rs::DECIMAL_PAIRS'` | 0.8 KB (~200 tokens) |
| "I only know the short name" | `callees --entity format` (exit 3) | 1.0 KB (~250 tokens) |

A query takes about 0.05 s and 46 MB peak memory: the median of 5 release runs on itoa.

---

## Command Reference

```bash
parseltongue-graph-query-commands <COMMAND> --dataset-file-path <PATH> [OPTIONS]
parseltongue-graph-query-commands --help
```

| Command (alias) | Flags | Returns |
|-----------------|-------|---------|
| `code-entities-search-fuzzy` (`search`) | `--query TEXT`, `--limit 1..50` (default 10) | ranked candidates, name groups when truncated, entry points when nothing matches |
| `forward-callees-query-graph` (`callees`) | `--entity KEY` | one row per stored outgoing `Calls` edge, with its site and target metadata |
| `reverse-callers-query-graph` (`callers`) | `--entity KEY`, `--hops 1..10` (default 1) | callers by hop with `via` sites, `hop_limit` frontier, `boundaries` |

Flags may come in any order. A repeated, unknown or valueless flag exits 2. A value may start
with `--` as long as it is not a flag name, so `--query '--foo'` works.

---

## Quick Start

### Step 1: Build

The workspace uses a local rust-analyzer checkout at `../rust-tools/rust-analyzer`, for its
parser crates only.

```bash
cargo build --release --workspace
```

### Step 2: Map the crate

```bash
target/release/parseltongue map-workspace-full-run \
  --workspace-root-path-value ./itoa \
  --workspace-store-file-path store.db \
  --worker-thread-count-value 2 \
  --mapping-final-stage-kind full-item-dependency-graph \
  --sysroot-source-scope-kind declarations
```

### Step 3: Export and load into DuckDB

```bash
target/release/parseltongue export-published-stage-rows --workspace-store-file-path store.db \
  --stage-owned-table-name item-effective-visibility-records > nodes.json
target/release/parseltongue export-published-stage-rows --workspace-store-file-path store.db \
  --stage-owned-table-name edge-evidence-record-table > edges.json
target/release/parseltongue-graph-dataset-loader --node-export-file-path nodes.json \
  --edge-export-file-path edges.json --dataset-output-file-path graph.duckdb
```

### Step 4: Query

```bash
Q=target/release/parseltongue-graph-query-commands
$Q search  --dataset-file-path graph.duckdb --query fromat
$Q callees --dataset-file-path graph.duckdb --entity 'itoa::src/lib.rs::Buffer::format'
$Q callers --dataset-file-path graph.duckdb --entity 'itoa::src/u128_ext.rs::mulhi' --hops 3
```

---

## Querying with jq

```bash
Q="target/release/parseltongue-graph-query-commands"
DB="--dataset-file-path graph.duckdb"

# Best key for a fuzzy query
$Q search $DB --query fromat | jq -r '.results[0].key'

# Callee targets as a flat list
$Q callees $DB --entity 'itoa::src/lib.rs::Buffer::format' | jq -r '.results[].target_key'

# Callers grouped by hop
$Q callers $DB --entity 'itoa::src/u128_ext.rs::mulhi' --hops 3 | \
  jq '.results | group_by(.hop) | map({hop: .[0].hop, keys: map(.key)})'

# Every gap reported by a walk
$Q callers $DB --entity 'itoa::src/u128_ext.rs::mulhi' --hops 3 | \
  jq '[.boundaries[] | {key, gaps: [.gaps[].kind]}]'
```

**Field names:**
- **search:** `results[].key`, `match_class`, `token_matches`, `edges_in`, `edges_out`, `definition`.
- **callees:** `results[].target_key`, `resolution_kind`, `site`.
- **callers:** `results[].hop`, `key`, `via[].sites`.

---

## Entity Key Format

```
<crate>::<file>::<item path>
```

| Kind | Example |
|------|---------|
| Free function | `itoa::src/u128_ext.rs::mulhi` |
| Associated function | `itoa::src/lib.rs::Buffer::format` |
| Trait impl member | `itoa::src/lib.rs::<u128 as Unsigned>::fmt` |
| Constant | `itoa::src/lib.rs::DECIMAL_PAIRS` |
| External target (`core`) | `str::len`, `core::hint::unreachable_unchecked`, `[T]::get_unchecked` |

Search accepts any part of a key. The walks need the exact key, and on a miss they exit 3
with candidates.

---

## Response Format

Every success document starts the same way:

```json
{
  "schema_version": 1,
  "command": "forward-callees-query-graph",
  "dataset": {
    "run_generation_digest_value": "fdbe5e29…",
    "node_row_count_value": 173,
    "edge_row_count_value": 686,
    "node_file_digest_sha256": "22745eee…",
    "edge_file_digest_sha256": "55c63d07…"
  },
  "entity": "itoa::src/lib.rs::Buffer::format",
  "results": [ ... ],
  "result_count": 5,
  "boundaries": [ ... ]
}
```

- **`dataset`:** proves which graph answered.
- **`site`:** each call site has `file`, `byte_start`, `byte_end` and `text_kind`.
  `text_kind` is `source`, or `macro_expansion`; for a macro expansion, `origin` points back
  into the real source file.
- **Errors:** one line on stderr. Exit 3 also prints a JSON recovery document with `error`
  and `candidates`.
- **Determinism:** the same dataset always gives byte-identical output, whatever the order
  its rows were stored in.

---

## Gaps (why a zero is never silent)

| Gap kind | Meaning |
|----------|---------|
| `public_entry_point` | Reachable from outside the crate; callers may live in other crates |
| `trait_impl_member_dispatch_not_recorded` | Calls through the trait method are stored on the trait method, not on this impl member |
| `trait_method_impls_not_recorded` | Trait method whose implementations are not linked to it |
| `not_reached_by_calls` | No `Calls` edge points here, but other kinds do, with counts (e.g. `{"Reads": 38}`) |
| `no_recorded_callers` | No inbound `Calls` edge is stored |

---

## Edge Types

| Edge Type | Meaning | Rows on itoa |
|-----------|---------|--------------|
| `Calls` | Function or method call, one row per call site | 197 |
| `UsesType` | Type reference | 203 |
| `Reads` | Constant or static read | 98 |
| `Contains` | Structural containment (module → file area → item) | 92 |
| `Generates` | Macro call → generated item | 45 |
| `Implements` | Impl → trait | 32 |
| `Expands` | Macro call → macro definition | 15 |
| `Imports` | `use` → real target item | 4 |
| `Reexports`, `Derives` | Re-exports and derives | 0 |

The walks follow `Calls` only. The other kinds are counted in `edges_in` / `edges_out`, and
in `not_reached_by_calls`.

---

## Best Practices: Ready-Made Workflows

```mermaid
flowchart LR
    S["1. search --query TEXT"] -->|exact key| W["2. callees / callers --hops N"]
    S -->|no match| EP["inspect entry_points"] --> W
    W -->|exit 3 miss| CAND["pick from candidates"] --> W
    W --> B{"3. boundaries empty?"}
    B -->|yes| SRC["4. read cited file + byte_start..byte_end"]
    B -->|no| GAP["account for stated gaps<br/>before trusting a zero"] --> SRC
```

### New Codebase Orientation

```bash
# 1. Something that matches nothing returns the crate's entry points
$Q search $DB --query 'digit count' | jq -r '.entry_points[].key'

# 2. Pick one and see what it calls
$Q callees $DB --entity 'itoa::src/lib.rs::Buffer::format'
```

### Bug Hunting (trace backward from a symptom)

```bash
# 1. Find the function
$Q search $DB --query mulhi
# 2. Who calls it, and how far up?
$Q callers $DB --entity 'itoa::src/u128_ext.rs::mulhi' --hops 3
# 3. Read the cited byte ranges in the source
```

### Safe Refactoring (quantify risk before changing)

```bash
# 1. Direct callers: the minimum set of places to update
$Q callers $DB --entity KEY
# 2. Transitive callers, and whether more exist beyond the limit
$Q callers $DB --entity KEY --hops 5 | jq '.hop_limit'
# 3. Do not trust a zero until boundaries is empty
$Q callers $DB --entity KEY | jq '.boundaries'
```

### When to Use Which Command

| Question | Command |
|----------|---------|
| Where is X? | `search --query X` |
| What is X (signature, kind, visibility, location)? | `search --query X`, first result |
| What does X call? | `callees --entity KEY` |
| Who calls X? | `callers --entity KEY` |
| What is affected if I change X? | `callers --entity KEY --hops N` |
| Is X really unused? | `callers --entity KEY`, then read `boundaries` |

---

## Tested on 5 External Rust Crates (< 5,000 LOC)

In addition to the frozen-oracle acceptance on `itoa 1.0.18`, the full pipeline (`map-workspace-full-run` → `export` → `loader` → `search`/`callers`/`callees`) is verified end-to-end on 5 pinned external crates shallow-cloned into gitignored `test-fixtures/test-repos/` (see [test-fixtures/README.md](test-fixtures/README.md)):

| Crate | Pin | Files / LOC | Map wall / RSS | Nodes | Edges | Calls (resolved / total) | Type uses | Reads | Implements | Imports |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `cfg-if` | `14432a28` | 1 / 220 | 2.14 s / 218 MiB | 3 | 2 | 0 / 0 | 0 | 0 | 0 | 0 |
| `fnv` | `4e55052a` | 1 / 540 | 2.32 s / 227 MiB | 25 | 51 | 4 / 7 | 17 | 4 | 2 | 5 |
| `scopeguard` | `bb988222` | 1 / 595 | 2.92 s / 199 MiB | 44 | 81 | 9 / 17 | 23 | 1 | 3 | 6 |
| `hex` | `e25a8701` | 3 / 766 | 3.57 s / 259 MiB | 71 | 480 | 30 / 65 | 107 | 249 | 2 | 6 |
| `heck` | `252c1906` | 9 / 866 | 3.78 s / 259 MiB | 124 | 342 | 25 / 70 | 85 | 0 | 8 | 68 |

Counts above are **stored rows** from the current mapper, not frozen expected-graph matches.

---

## Repository Map

```text
crates/                  12 workspace crates, all named parseltongue-* (crates/README.md has each role)
  parseltongue-cli-dispatcher-binary   → `parseltongue` (mapper)
  parseltongue-graph-dataset-loader    → `parseltongue-graph-dataset-loader`
  parseltongue-graph-query-commands    → `parseltongue-graph-query-commands`
test-fixtures/           5-repo (< 5,000 LOC) E2E fixture plan; test-repos/ is gitignored
docs/                    docs/README.md is the reading order
  graph-producer/        current: PRD, ARCH, SOP, SPEC, LOG, BACKLOG, frozen expected itoa graph
  query-cli/             current: PRD, ARCH, SOP, LOG, SPEC parts 1–5, frozen JSON Schema v1
  phase-20261111/        earlier HLD phase, plus two pin files the code still reads
  history/               research notes and one-time audits no code reads
roadmap-2026/            proposals for the next phase (not decided)
tools/                   build script and parser pins used by the code, plus earlier scripts
.agents/skills/          Rust skills for coding agents working in this repository
```

## Tests

```bash
cargo test --release -p parseltongue-graph-query-commands --all-targets --all-features -- --test-threads=1
cargo test --release -p parseltongue-cli-dispatcher-binary \
  --test itoa-source-acceptance-tests -- --test-threads=1
```

The query crate has **44 tests** covering all 29 PRD checks (V-01..V-29): all 173 itoa keys
compared against frozen oracle 1 (V-19), frozen JSON Schema v1 validation (V-24), synthetic
cycle / duplicate-key / dangling-edge datasets, read-only `0444`/`0555` files, reversed-row
determinism, renamed-crate provenance, and end-to-end index+query across all 5 external
crates in `test-fixtures/test-repos/`. The producer has **64 itoa acceptance tests**. The
full workspace gate is documented in the [archived agent instructions](docs/history/agent-instructions/AGENTS.md).

## Where to Read Next

- Producer status: [LOG — Where we are](docs/graph-producer/LOG-itoa-full-item-graph-progress.md)
- Query CLI: [PRD](docs/query-cli/PRD-itoa-graph-query-commands.md) · [SPEC](docs/query-cli/SPEC-itoa-graph-query-commands/README.md) · [SOP](docs/query-cli/SOP-itoa-graph-query-commands.md) · [LOG](docs/query-cli/LOG-itoa-graph-query-commands.md)
- External 5-repo harness: [test-fixtures/README.md](test-fixtures/README.md)
- How the graph is built: [ARCH](docs/graph-producer/ARCH-itoa-full-item-graph-pipeline.md)
- Previous release (v1.7.2): [`legacy-main-before-promotion-20261203`](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/tree/legacy-main-before-promotion-20261203)

---

## License

MIT OR Apache-2.0 (see `Cargo.toml`)

---

*Parse once, query with proof.*

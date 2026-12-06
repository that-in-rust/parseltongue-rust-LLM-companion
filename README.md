# Parseltongue `v1.9.0`

**Compiler-grounded Level 1 + Level 2 code graph for Rust — built for coding agents.**

Instead of regexes, tree-sitter heuristics, or 88K LOC of custom SQL name resolution, Parseltongue `v1.9.0` drives **external `rustc` + `rust-analyzer` binaries** directly into a **single indexed DuckDB file** (`~1.3 MB`), answering offline agent queries in **`< 1 ms`** with zero compiler startup.

---

## Proof First · Live Measured Results (`v1.9.0`)

Every number below was measured live from the compiled `parseltongue` `v1.9.0` binary on this repository and two external Rust repositories:

| Repository | Targets Indexed | Index Time | DuckDB Size | Total Edges | L1 `rustc` Calls | L2 Implicit `?` | L2 MIR (`Drop` / Unwind / Guards / Unsize) |
|---|---:|---:|---:|---:|---:|---:|---:|
| **`parseltongue-rust-LLM-companion`** *(self-index, 4-crate workspace)* | **4 / 4** | **4.38 s** *(warm)* | **1.3 MB** | **5,006** | 3,613 | 126 | 1,267 *(14 live `MutexGuard` sites)* |
| **`tokio-rs/mini-redis`** *(Fixture 3, pinned `3d93b42bc`)* | **3 / 3** | **3.40 s** *(warm)* | **1.3 MB** | **3,443** | 2,806 | 138 | 499 *(33 live guards, 0 false positives)* |
| **`knight-bus-graph-walker`** *(external repo)* | **2 / 2** | **15.04 s** *(cold)* | **1.6 MB** | **6,480** | 4,475 | 527 | 1,478 |

### `v1.8.2` (SQL-Syntax Resolver) → `v1.9.0` (Proposal 3 External Binaries)

| Metric | `v1.8.2` (`last-sql-syntax-resolver`) | `v1.9.0` (Proposal 3) | Improvement |
|---|---:|---:|---:|
| **Workspace Rust LOC** | 88,239 LOC (12 crates + RA fork patch) | **6,771 LOC** (4 crates, standalone) | **-92.3% (-81,468 LOC)** |
| **Self-index DB size** | ~5 GB (36 JSON stage tables) | **1.3 MB** (typed DuckDB) | **~3,800× smaller** |
| **Self-index time** | ~15–20 min (incomplete) | **4.38 s** (4/4 crates complete) | **~200× faster** |
| **Offline query latency** | Full-table scan & sort | **0.12 ms** (indexed adjacency) | **< 1 ms offline** |
| **Level 2 control flow** | Not supported | **`?`, `Drop`, Unwind, `MutexGuard`, `Unsize`** | **Exact `rustc` MIR parity** |

---

## Differentiation · Parseltongue `v1.9.0` vs. `codebase-memory-mcp 0.12.1`

Measured head-to-head on the exact same pinned `tokio-rs/mini-redis` checkout (see full report, Cypher queries, and per-file evidence in [`differentiation-doc.md`](differentiation-doc.md)):

| Capability (`a02` / `A02A`) | `codebase-memory-mcp 0.12.1` | Parseltongue `v1.9.0` |
|---|---:|---:|
| **Resolved L1 call edges** | 230 *(6 wrong-target hallucinations in 5 files)* | **2,806–2,902** *(0 wrong-target guesses, **12.2× more**)* |
| **Proc-macro calls (`#[tokio::main]`, `#[derive(Parser)]`)** | 0 *(stubbed out)* | **100% captured** (`Runtime::block_on`, `FromArgMatches`, …) |
| **`#[cfg(feature = "otel")]` awareness** | 0 | **+96 call delta + 5 `inactive_code` regions** |
| **Level 2 control flow (`?`, `Drop`, unwind, live guards, vtables)** | 0 *(not in schema)* | **138 `?` · 87 `Drop` · 275 unwind · 33 live guards (0 FP) · 74 vtable unsize** |
| **Broken-code truthfulness** | Silent heuristic / stale edges | Explicit `evidence_source` (`rustc_thir` / `rustc_mir` / `ra-hir` / `unavailable`) |

*Honest boundary:* `codebase-memory-mcp` supports many languages without Cargo; Parseltongue is Rust-only and trades Cargo build setup for compiler-proven Level 1 + Level 2 truth.

---

## Architecture (Proposal 3 · External Binaries First)

```mermaid
flowchart LR
    subgraph Producers["Process-Isolated External Binaries (Zero ABI Coupling)"]
        R["External rustc binary<br/>(THIR + elaborated MIR with spans)<br/>Level 1 calls + Level 2 ?, Drop, Unwind, Guards, Unsize"]
        RA["External rust-analyzer binary<br/>(lsif + diagnostics)<br/>Dirty/broken files & inactive #[cfg]"]
    end

    subgraph Store["Indexed DuckDB v2 Store (~1.3 MB)"]
        DB[("v2_edges + v2_build_coverage<br/>Indexes: (owner, relation) · (target, relation)<br/>Atomic per-crate shards")]
    end

    subgraph Agent["Offline Agent CLI (<1 ms · Zero Compiler Startup)"]
        Q1["search · callees · callers"]
        Q2["impact (Function Impact Card)"]
        Q3["implicit-try · live-guards<br/>unwind-cleanup · vtable-unsize"]
    end

    R --> DB
    RA --> DB
    DB --> Q1
    DB --> Q2
    DB --> Q3
```

### Always-Broken Workspace Truthfulness

Every edge carries an explicit `evidence_source` (`rustc_thir`, `rustc_mir`, `ra-hir`, `prior-build`, or `unavailable`) and `build_config_key`:

```mermaid
flowchart TD
    Edit["Agent edits crate B into a compile error"] --> Check{"cargo check per crate"}
    Check -->|"Crates A, C, D clean"| Clean["Keep rustc THIR/MIR shards<br/>evidence_source = rustc_mir / prior-build"]
    Check -->|"Crate B fails (syntax / E0308 / E0382)"| Broken["Serve external rust-analyzer overlay<br/>L1: evidence_source = ra-hir<br/>L2: explicitly unavailable (never guessed)"]
```

Verified live on Fixture 3 (`tokio-rs/mini-redis`) fault cases `B1` (syntax error), `B2` (`E0308` type error), and `B3` (`E0382` use-after-move where `rustc` catches `E0382` while `rust-analyzer` emits 0 diagnostics — proving why `rustc` is authoritative for move-aware `Drop`/borrowck facts).

---

## Quick Start

```bash
# 1. Build standalone (no custom rust-analyzer fork needed)
cargo build --release --bin parseltongue

# 2. Index any Rust workspace into a single indexed DuckDB file
parseltongue index \
  --workspace ./test-fixtures/fixture-3/mini-redis \
  --output mini-redis.duckdb

# 3. Query offline (<1 ms, zero compiler startup)
parseltongue search         --dataset-file-path mini-redis.duckdb --query shutdown_purge_task
parseltongue impact         --dataset-file-path mini-redis.duckdb --entity '<ENTITY_KEY>'
parseltongue callees        --dataset-file-path mini-redis.duckdb --entity '<ENTITY_KEY>'
parseltongue callers        --dataset-file-path mini-redis.duckdb --entity '<ENTITY_KEY>' --hops 3
parseltongue implicit-try   --dataset-file-path mini-redis.duckdb
parseltongue live-guards    --dataset-file-path mini-redis.duckdb
parseltongue unwind-cleanup --dataset-file-path mini-redis.duckdb
parseltongue vtable-unsize  --dataset-file-path mini-redis.duckdb
```

---

## Real JSON Proof Output

### 1. Single-call `impact` (Function Impact Card on Parseltongue itself)

```json
{
  "command": "impact",
  "entity": "parseltongue_v2_rustc_adapter[def3]::rustc_thir_mir_collector::parse_thir_calls",
  "incoming_count": 1,
  "outgoing_count": 68,
  "sample_incoming": [
    {
      "build_config_key": "default:parseltongue-v2-rustc-adapter:lib",
      "file": "crates/parseltongue-v2-rustc-adapter/src/rustc_thir_mir_collector.rs",
      "line_columns": [250, 26, 250, 87],
      "byte_range": [9449, 9510],
      "owner": "parseltongue_v2_rustc_adapter[def3]::rustc_thir_mir_collector::{impl#0}::collect_level1_thir_calls",
      "relation": "direct_fn_def",
      "evidence_source": "rustc_thir"
    }
  ]
}
```

### 2. Level 2 `live-guards` (Compiler-Proven `MutexGuard` Held Live Across a Call in `mini-redis`)

```json
{
  "build_config_key": "default:mini-redis:lib",
  "relation": "live_guard_at_call",
  "owner": "db::<impl at src/db.rs:120:1: 120:8>::get",
  "target": "<std::sync::MutexGuard<'_, State> as Deref>::deref",
  "file": "src/db.rs",
  "line_columns": [151, 9, 151, 22],
  "byte_range": [5409, 5422],
  "evidence_source": "rustc_mir"
}
```

*(Explicitly released guards — such as `drop(state)` before `Notify::notify_one` in `src/db.rs` — are proven released by MIR and excluded with **0 false positives**.)*

---

## LLM Agent System Prompt

```text
PARSELTONGUE v1.9.0 — OFFLINE COMPILER-GROUNDED RUST GRAPH CLI
Binary: parseltongue  (all query commands take --dataset-file-path <GRAPH.duckdb>)

1. FIND KEYS:   parseltongue search --dataset-file-path <DB> --query <TEXT> [--limit N]
2. IMPACT CARD: parseltongue impact --dataset-file-path <DB> --entity '<KEY>'
3. CALL GRAPH:  parseltongue callees|callers --dataset-file-path <DB> --entity '<KEY>' [--hops N]
4. LEVEL 2:     parseltongue implicit-try|live-guards|unwind-cleanup|vtable-unsize --dataset-file-path <DB>

EXIT CODES: 0 ok · 1 internal · 2 malformed · 3 not found · 4 dataset error
TRUST RULE: Always inspect evidence_source (rustc_thir | rustc_mir | ra-hir | prior-build | unavailable).
```

---

## Verification Suite & Prior Releases

- **Fixture 3 Parity Suite (8/8 passing):** `cargo test -p parseltongue-v2-rustc-adapter --test fixture3_parity_checks`
  - Exact site-for-site parity against frozen `tokio-rs/mini-redis` (`test-fixtures/fixture-3/expected-dataset/`): 2,902 L1 calls, 138 `?` chains, 157 `unwind_cleanup`, 87 `implicit_drop`, 63 `vtable_unsize`, 33 `live_guard_at_call`, 4 `negative_guard_released_before_call`, 5 `otel` `inactive_code` regions, and 3 broken-overlay fault cases.
- **Executable Specification:** [`docs/d01-phase-20261205/A05A-Proposal-3-Executable-Specs.md`](docs/d01-phase-20261205/A05A-Proposal-3-Executable-Specs.md)
- **Previous Releases:**
  - `v1.8.2` (tag `last-sql-syntax-resolver`): Final SQL-syntax-resolver release.
  - `v1.7.2` (tag `legacy-main-before-promotion-20261203`): Legacy tree-sitter + CozoDB + HTTP API release.

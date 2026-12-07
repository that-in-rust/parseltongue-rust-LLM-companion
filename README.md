# Parseltongue

**`rust-analyzer` is the Rust LSP for humans. Parseltongue is the Rust LSP for coding agents.**

Built for **systems programmers** running coding agents (Claude Code, Codex, Cursor, Devin) on real Rust codebases. Instead of tree-sitter syntax heuristics that guess call targets by name, Parseltongue captures **`rustc`'s actual typed calls and elaborated control flow** once into a single offline DuckDB file — so your agent sees what the compiler really compiles, in milliseconds, without booting an IDE server.

---

## Why Tree-Sitter Code Graphs Break on Systems Rust

In Rust, the bugs that hurt systems engineers live in **what the compiler inserts**, not just what appears in syntax:
- **Hidden control flow:** `?` error conversions (`FromResidual` / `From`), move-aware `Drop` at scope exit, panic-unwind cleanup paths, `MutexGuard`s held live across calls, and `dyn Trait` vtable coercions.
- **Compiler-resolved dispatch:** proc-macros (`#[tokio::main]`, `#[derive(Parser)]`), `#[cfg(feature = "...")]` builds, trait impls, and generic instantiations.

Tree-sitter code-graph tools cannot see these — and even on plain calls, name-matching picks the wrong target. Measured head-to-head on pinned [`tokio-rs/mini-redis`](test-fixtures/fixture-3/mini-redis) (full report in [`differentiation-doc.md`](differentiation-doc.md)):

| Source Site in `tokio-rs/mini-redis` | Tree-Sitter Graph (`codebase-memory-mcp 0.12.1`) | Parseltongue `v1.9.0` (`rustc` THIR + MIR) |
|---|---|---|
| `src/db.rs:212` — `drop(state)` *(releases `MutexGuard`)* | **Wrong target:** `DbDropGuard.drop` | **Exact:** `core::mem::drop` |
| `src/db.rs:282` — `drop(state)` before `notify_one()` | **Wrong target:** `DbDropGuard.drop` | **Exact:** `core::mem::drop` *(proves guard released, 0 FP)* |
| `src/cmd/get.rs:66` — `db.get(&self.key)` | **Wrong target:** `BlockingClient.get` | **Exact:** `mini_redis::db::Db::get` |
| `src/db.rs:247` — `broadcast::channel(1024)` | **Wrong target:** `Message.channel` | **Exact:** `tokio::sync::broadcast::channel` |
| `src/bin/server.rs` — `#[tokio::main]` + `#[derive(Parser)]` | **2 calls** *(0 proc-macro calls)* | **156 calls** (`Builder::new_multi_thread`, `Runtime::block_on`, `FromArgMatches`) |
| **Total resolved calls (Level 1)** | **230** *(6 wrong targets in 5 files)* | **2,806–2,902** *(**12.2×** more, 0 wrong targets)* |
| **Control-flow edges (Level 2)** | **0** *(not in schema)* | **138 `?` · 87 `Drop` · 275 unwind · 33 live guards (0 FP) · 74 vtable unsize** |

---

## 60-Second Quick Start

### 1. Install the prebuilt `v1.9.0` binary

Download from [**GitHub Releases (`v1.9.0`)**](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/releases/tag/v1.9.0) (`linux-x86_64`, `macos-arm64`, `macos-x86_64`, `windows-x86_64.exe`) — no 5-minute C++ DuckDB compile required:

```bash
# Example (Linux x86_64)
curl -fL https://github.com/that-in-rust/parseltongue-rust-LLM-companion/releases/download/v1.9.0/parseltongue-linux-x86_64 -o parseltongue
chmod +x parseltongue
```

*(Or build from source with `cargo build --release --bin parseltongue`. Runtime prerequisite: `cargo` and `rustc` on `PATH`.)*

### 2. Index any Rust workspace into one DuckDB file

```bash
./parseltongue index \
  --workspace ./test-fixtures/fixture-3/mini-redis \
  --output mini-redis.duckdb
```

### 3. Query offline (zero compiler startup)

```bash
# Find exact compiler entity keys
./parseltongue search --dataset-file-path mini-redis.duckdb --query shutdown_purge_task

# One-shot Function Impact Card (callers + callees + build coverage)
./parseltongue impact --dataset-file-path mini-redis.duckdb \
  --entity 'mini_redis[30ff]::db::{impl#2}::shutdown_purge_task'

# Deep Rust control flow (Level 2 — invisible to tree-sitter)
./parseltongue live-guards    --dataset-file-path mini-redis.duckdb
./parseltongue implicit-try   --dataset-file-path mini-redis.duckdb
./parseltongue unwind-cleanup --dataset-file-path mini-redis.duckdb
./parseltongue vtable-unsize  --dataset-file-path mini-redis.duckdb

# Multi-hop call graph
./parseltongue callees --dataset-file-path mini-redis.duckdb --entity '<ENTITY_KEY>'
./parseltongue callers --dataset-file-path mini-redis.duckdb --entity '<ENTITY_KEY>' --hops 3
```

### Drop-in prompt for Claude Code / Codex / Cursor

```text
PARSELTONGUE — RUST LSP FOR AGENTS (offline DuckDB graph)
1. FIND KEYS:   parseltongue search --dataset-file-path <DB> --query <TEXT> [--limit N]
2. IMPACT CARD: parseltongue impact --dataset-file-path <DB> --entity '<KEY>'
3. CALL GRAPH:  parseltongue callees|callers --dataset-file-path <DB> --entity '<KEY>' [--hops N]
4. CONTROL FLOW: parseltongue implicit-try|live-guards|unwind-cleanup|vtable-unsize --dataset-file-path <DB>
EXIT CODES: 0 ok · 1 internal · 2 malformed · 3 not found · 4 dataset error
TRUST RULE: Always check evidence_source (rustc_thir | rustc_mir | ra-hir | prior-build | unavailable).
```

---

## Real Unmodified CLI Output

### 1. `live-guards` — `MutexGuard` held live across `HashMap::get` in `mini-redis`

```json
{
  "build_config_key": "default:mini-redis:lib",
  "byte_range": [5409, 5431],
  "detail_label": null,
  "evidence_source": "rustc_mir",
  "file": "src/db.rs",
  "guard_types": [
    "&std::sync::MutexGuard<'_, db::State>",
    "std::result::Result<std::sync::MutexGuard<'_, db::State>, std::sync::PoisonError<std::sync::MutexGuard<'_, db::State>>>",
    "std::sync::MutexGuard<'_, db::State>"
  ],
  "line_columns": [151, 9, 151, 31],
  "owner": "db::<impl at src/db.rs:120:1: 120:8>::get",
  "relation": "live_guard_at_call",
  "secondary_type": null,
  "target": "HashMap::<String, db::Entry>::get::<str>"
}
```

*(When `drop(state)` explicitly releases the guard before `Notify::notify_one()` in `src/db.rs`, MIR proves the guard is dead and excludes it — **0 false positives**.)*

### 2. `implicit-try` — compiler-lowered `?` (`FromResidual`) in `Connection::read_frame`

```json
{
  "build_config_key": "default:mini-redis:lib",
  "byte_range": [2543, 2562],
  "detail_label": "std::result::Result<Option<Frame>, Box<dyn std::error::Error + Send + Sync>>",
  "evidence_source": "rustc_mir",
  "file": "src/connection.rs",
  "guard_types": [],
  "line_columns": [60, 34, 60, 53],
  "owner": "connection::<impl at src/connection.rs:31:1: 31:16>::read_frame::",
  "relation": "implicit_try",
  "secondary_type": "std::result::Result<!, Box<dyn std::error::Error + Send + Sync>>",
  "target": "<std::result::Result<Option<Frame>, Box<dyn std::error::Error + Send + Sync>> as FromResidual<std::result::Result<!, Box<dyn std::error::Error + Send + Sync>>>>::from_residual(copy _6)"
}
```

---

## How It Works

Instead of linking unstable `rustc_private` internals or re-implementing Rust's type checker in SQL, Parseltongue treats the compiler as a **process-isolated external binary** and persists typed, indexed facts into DuckDB:

```mermaid
flowchart LR
    R["External rustc binary<br/>(THIR + elaborated MIR)<br/>Exact calls · ? · Drop · Unwind · Guards · Unsize"]
    DB[("Single Indexed DuckDB (~1.3 MB)<br/>v2_edges + v2_build_coverage<br/>Indexes: (owner, relation) · (target, relation)")]
    CLI["Offline Agent CLI<br/>search · impact · callees · callers<br/>implicit-try · live-guards · unwind-cleanup · vtable-unsize"]

    R -->|"index once per crate"| DB
    DB -->|"0.12 ms in-process · ~150 ms CLI"| CLI
```

### Live Measured Repositories (`v1.9.0`)

| Repository | Targets | Index Time | DuckDB Size | Total Edges | L1 Calls | L2 `?` | L2 MIR (`Drop`/Unwind/Guards/Unsize) |
|---|---:|---:|---:|---:|---:|---:|---:|
| **`parseltongue-rust-LLM-companion`** *(self-index)* | **4 / 4** | **4.38 s** *(warm)* | **1.3 MB** | **5,006** | 3,613 | 126 | 1,267 *(14 live `MutexGuard`)* |
| **`tokio-rs/mini-redis`** *(pinned `3d93b42bc`)* | **3 / 3** | **3.40 s** *(warm)* | **1.3 MB** | **3,443** | 2,806 | 138 | 499 *(33 live guards, 0 FP)* |
| **`knight-bus-graph-walker`** | **2 / 2** | **15.04 s** *(cold)* | **1.6 MB** | **6,480** | 4,475 | 527 | 1,478 |

---

## Honest Scope & Trade-Offs

- **Rust-only by design:** If you need a fast multi-language syntax graph without a build toolchain, `codebase-memory-mcp` is a better fit. Parseltongue trades Cargo build setup for compiler-proven Rust semantics.
- **Cold vs. warm indexing:** First-time cold indexing pays Cargo's dependency compile time; subsequent warm re-indexes take seconds (3–4 s on 3–5K edge workspaces). Internally, `parseltongue index` uses `RUSTC_BOOTSTRAP=1` to read `rustc` THIR/MIR on stable toolchains without requiring nightly.
- **Query latency:** In-process indexed adjacency lookups run in **`0.12 ms`**; each one-shot CLI invocation takes **`~150 ms`** wall clock (process startup + opening DuckDB).
- **Broken-code `rust-analyzer` overlay status:** External `rust-analyzer` fallback (`evidence_source = ra-hir`, `L2 = unavailable`) is implemented and verified in the test suite (`B1` syntax, `B2` `E0308`, `B3` `E0382`), and is next up to be wired directly into the `parseltongue index` CLI path (today failed targets are reported cleanly in `targets_failed`).
- **Level 3 dataflow (deferred):** Exact field-write vs. `&mut` read-only slices, Polonius borrowck slices, and taint flow are out of scope for `v1.9.0` and plug into the same MIR pipeline next.

---

<details>
<summary><strong>Verification Suite, Architecture History & Prior Releases</strong></summary>

- **Full benchmark vs. `codebase-memory-mcp`:** [`differentiation-doc.md`](differentiation-doc.md)
- **Executable specification:** [`docs/d01-phase-20261205/A05A-Proposal-3-Executable-Specs.md`](docs/d01-phase-20261205/A05A-Proposal-3-Executable-Specs.md)
- **Verification suite (38/38 passing):** `cargo test --workspace` (includes 8/8 site-for-site parity checks against frozen `tokio-rs/mini-redis` in `test-fixtures/fixture-3/expected-dataset/`).
- **What changed from `v1.8.2` → `v1.9.0`:** Replaced 9 legacy SQL-syntax-resolver crates and the custom `rust-analyzer` fork patch (**88,239 → 6,771 LOC, -92.3%**; self-index DB **~5 GB → 1.3 MB**; warm self-index **~15–20 min → 4.38 s**).
- **Prior releases:** `v1.8.2` (`last-sql-syntax-resolver`) · `v1.7.2` (`legacy-main-before-promotion-20261203`).

</details>

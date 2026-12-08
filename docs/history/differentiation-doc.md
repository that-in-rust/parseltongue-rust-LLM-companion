# Differentiation Benchmark: Parseltongue `v1.9.0` vs. `codebase-memory-mcp 0.12.1`

**Benchmark Target:** `tokio-rs/mini-redis` (pinned commit [`3d93b42bc363220f85af4fc9e1bebd35b588a4a3`](../../test-fixtures/fixture-3/mini-redis), 20 Rust files, 3,635 LOC — Fixture 3).
**Tools Compared:**
- **Parseltongue `v1.9.0`** — External `rustc` THIR/MIR + external `rust-analyzer` overlay → indexed DuckDB (`1.3 MB`, `< 1 ms` offline queries).
- **`codebase-memory-mcp 0.12.1`** — Tree-sitter + C-LSP heuristic multi-language code graph MCP.

Every number and query output below was measured live on the same machine against the exact same `mini-redis` checkout.

---

## 1. Executive Scoreboard (`tokio-rs/mini-redis`)

| Dimension (`a02` / `A02A` Reference) | `codebase-memory-mcp 0.12.1` | Parseltongue `v1.9.0` | Delta / Verdict |
|---|---:|---:|---|
| **Index time (`mini-redis`)** | 5.45 s | **3.40 s** *(warm)* | **1.6× faster** *(warm)* |
| **Offline query latency** | ~3.7 s *(CLI cold start)* | **0.12 ms** *(in-process)* / **~150 ms** *(CLI)* | **< 1 ms offline store** |
| **Level 1 · Resolved call edges (`a02 #01`)** | 230 `CALLS` | **2,806** *(default)* / **2,902** *(+`otel`)* | **12.2× more exact calls** |
| **Level 1 · Wrong-target hallucinations observed** | **6 confirmed** *(see §2)* | **0** *(compiler-proven)* | **Zero guessing** |
| **Level 1 · Proc-macro calls (`#[tokio::main]`, `#[derive(Parser)]`, `A02A #13`)** | **0** *(hard stub)* | **100% captured** (`Builder::new_multi_thread`, `Runtime::block_on`, `FromArgMatches`) | **Exact post-expansion truth** |
| **Level 1 · `#[cfg(feature = "otel")]` awareness (`a02 #06`, `A02A #17`)** | **0** *(no feature graph)* | **+96 call delta + 5 `inactive_code` regions** | **Build-config keyed** |
| **Level 2 · Implicit `?` / `FromResidual` (`a02 #03`, `A02A #37`)** | **0** *(not in schema)* | **138** | **Compiler MIR exact** |
| **Level 2 · Implicit `Drop` (`a02 #04`, `A02A #38`)** | **0** *(not in schema)* | **87** *(lib)* | **Move-aware MIR** |
| **Level 2 · Panic-unwind cleanup (`a02 #04`, `A02A #38`)** | **0** *(not in schema)* | **275** *(workspace)* / **157** *(lib)* | **Exact unwind edges** |
| **Level 2 · Live lock guards across calls (`a02 #05`, `A02A #36, #39`)** | **0** *(not in schema)* | **33 live** + **4 released excluded (0 FP)** | **Zero false positives** |
| **Level 2 · `dyn Trait` vtable unsizing (`a02 #07`)** | **0** *(not in schema)* | **74** *(workspace)* / **63** *(lib)* | **Exact `Unsize` coercions** |
| **Always-broken workspace truthfulness (`a02 #10`, `A05`)** | Silent heuristic / stale graph | Explicit `evidence_source` (`rustc_thir` / `rustc_mir` / `ra-hir` / `prior-build` / `unavailable`) | **Never lies on broken code** |

```mermaid
flowchart LR
    subgraph CBM["codebase-memory-mcp 0.12.1 (mini-redis)"]
        C1["230 heuristic CALLS<br/>(6 wrong-target hallucinations in 5 files)"]
        C2["0 proc-macro calls<br/>0 #[cfg] feature awareness"]
        C3["0 Level 2 edges<br/>(no ?, Drop, Unwind, Guards, Unsize)"]
    end

    subgraph PT["Parseltongue v1.9.0 (mini-redis)"]
        P1["2,806–2,902 rustc THIR calls<br/>(0 wrong-target guesses)"]
        P2["Exact #[tokio::main] + #[derive(Parser)]<br/>+ 5 otel inactive_code regions"]
        P3["138 ? · 87 Drop · 275 Unwind<br/>33 Live Guards (0 FP) · 74 Vtable Unsize"]
    end

    CBM -. "Name-matching heuristics" .-> Risk["Agent misses bugs or<br/>edits wrong symbol"]
    PT ==> Truth["Compiler-proven offline<br/>Function Impact Card (<1 ms)"]
```

---

## 2. Six Live Wrong-Target Hallucinations Caught in `codebase-memory-mcp 0.12.1`

Querying `codebase-memory-mcp` via `MATCH (a)-[r:CALLS]->(b) WHERE a.file_path CONTAINS ...` on `mini-redis` exposed **six concrete wrong-target resolutions** where name-matching picked an unrelated type or module — while Parseltongue `v1.9.0` resolved every single site to the exact `rustc` definition:

| Source Site in `mini-redis` | Actual Rust Code | `codebase-memory-mcp 0.12.1` Returned *(WRONG)* | Parseltongue `v1.9.0` Returned *(EXACT `rustc`)* |
|---|---|---|---|
| `src/db.rs:212` (`Db::set`) | `drop(state)` *(releases `MutexGuard`)* | `DbDropGuard.drop` | `core[62e9]::mem::drop` |
| `src/db.rs:282` (`Db::shutdown_purge_task`) | `drop(state)` *(releases `MutexGuard` before `notify_one`)* | `DbDropGuard.drop` | `core[62e9]::mem::drop` *(+ proves guard released)* |
| `src/db.rs:247` (`Db::subscribe`) | `broadcast::channel(1024)` | `clients::client::Message.channel` | `tokio[064f]::sync::broadcast::channel` |
| `src/db.rs` (`Shared::purge_expired_keys`) | `BTreeSet::iter().next()` | `clients::blocking_client::SubscriberIterator.next` | `core::iter::Iterator::next` *(exact THIR)* |
| `src/cmd/get.rs:66` (`Get::apply`) | `db.get(&self.key)` *(receiver is `&Db`)* | `clients::blocking_client::BlockingClient.get` | `mini_redis[30ff]::db::{impl#2}::get` |
| `src/bin/cli.rs` (`cli::main`) | `client.get/set/publish/subscribe(...)` *(async `clients::Client`)* | `BlockingClient.get/set/publish/subscribe` & `BlockingSubscriber.next_message` | Exact async `mini_redis::clients::client::Client` methods |

In addition, across the entire `mini-redis` repository, `codebase-memory-mcp` emitted only **1 `IMPLEMENTS` edge** (`ParseError -> Error`), missing `Drop`, `From`, `Display`, `Parser`, and `Subcommand` implementations.

---

## 3. Per-File Quantitative Comparison (5 Key Files in `mini-redis`)

| File | `codebase-memory-mcp` `CALLS` | Parseltongue L1 `rustc` Calls | Parseltongue L2 `?` | Parseltongue L2 Live Guards | Parseltongue L2 Unwind Cleanup | Parseltongue L2 Vtable Unsize |
|---|---:|---:|---:|---:|---:|---:|
| `src/db.rs` | 12 *(4 wrong targets)* | **102** | 0 | **33** *(+4 released excluded)* | **22** | **10** |
| `src/connection.rs` | 6 | **180** | **23** | 0 | **2** | **7** |
| `src/bin/server.rs` | 2 *(0 proc-macro)* | **156** | **2** | 0 | **15** | **1** |
| `src/bin/cli.rs` | 8 *(6 wrong targets)* | **548** | **27** | 0 | **118** | **11** |
| `src/cmd/get.rs` | 6 *(2 wrong targets)* | **32** | **2** | 0 | **4** | **1** |

---

## 4. Coverage Map Against `a02` & `A02A`

| Category | `a02` / `A02A` Items | `codebase-memory-mcp 0.12.1` | Parseltongue `v1.9.0` |
|---|---|---|---|
| **Compiler-resolved Level 1 calls & generics** | `a02 #01, #02`, `A02A #14–#16, #28–#35` | Heuristic name-matching; hardcoded `Box`/`Rc`/`Arc` deref only | **Delivered** via `rustc` THIR (2,902 / 2,902 parity on Fixture 3) |
| **Proc-macro & `#[derive]` expansion** | `a02 #08`, `A02A #13, #19` | Empty stub (`rust_proc_macros.c:1-11`, 0 calls) | **Delivered** via `rustc` post-expansion THIR/MIR |
| **`#[cfg]` & feature-matrix truthfulness** | `a02 #06`, `A02A #17` | Not modeled | **Delivered** (`build_config_key` + `rust-analyzer` `inactive_code`) |
| **Level 2 PR-review control flow (`?`, `Drop`, unwind, live guards, vtables)** | `a02 #03–#05, #07`, `A02A #36–#41` | Not in schema (0 edges) | **Delivered** via `rustc` elaborated MIR (exact Fixture 3 parity, 0 FP on released guards) |
| **Always-broken workspace truthfulness** | `a02 #10`, `A05` | Serves partial/heuristic graph without provenance | **Delivered** (`evidence_source` per edge; B1/B2/B3 verified, including `E0382` borrowck gap in RA) |
| **Level 3 dataflow (Polonius slices, mutation/taint, decomposition)** | `a02 #12`, `A02A #22–#27` | Not supported | **Deferred by design** (plugs into the same `rustc` MIR pipeline in future `v2.x`) |

---

## 5. Honest Boundaries (Where `codebase-memory-mcp` Still Wins Today)

To keep this benchmark objective:
1. **Multi-language repos:** `codebase-memory-mcp` indexes Python, TypeScript, Go, C/C++, Java, and Rust in one binary; Parseltongue is **Rust-only** by design.
2. **Zero-toolchain / uncompilable cold repos:** `codebase-memory-mcp` does not need Cargo dependencies fetched to produce a rough syntax graph; Parseltongue needs `cargo`/`rustc` for full Level 1 + Level 2 compiler truth (falling back to external `rust-analyzer` for broken-file Level 1 with explicit `ra-hir` / `unavailable` provenance).

---

## 6. Reproducing This Benchmark

```bash
# 1. Index Fixture 3 with Parseltongue v1.9.0
parseltongue index \
  --workspace ./test-fixtures/fixture-3/mini-redis \
  --output /tmp/v19-proof/mini-redis.duckdb

# 2. Query Level 1 + Level 2 offline (<1 ms store)
parseltongue implicit-try   --dataset-file-path /tmp/v19-proof/mini-redis.duckdb
parseltongue live-guards    --dataset-file-path /tmp/v19-proof/mini-redis.duckdb
parseltongue unwind-cleanup --dataset-file-path /tmp/v19-proof/mini-redis.duckdb
parseltongue vtable-unsize  --dataset-file-path /tmp/v19-proof/mini-redis.duckdb

# 3. Index the exact same directory with codebase-memory-mcp 0.12.1
codebase-memory-mcp cli --json index_repository <<< '{"repo_path":"./test-fixtures/fixture-3/mini-redis"}'
```

# A03 · Architecture Proposals (`v1.8.1` Baseline → `v2.0`)

*Concrete architectural plan for moving Parseltongue from the frozen `v1.8.1` syntax-only baseline to the `v2.0` `rustc`-first Level 1 + Level 2 graph with a surgical `rust-analyzer` live overlay.*

---

## Baseline · Where we stand (`v1.8.1` frozen release)

Verified via `codebase-memory-mcp` (`get_architecture`: 12 workspace crates, 183 Rust files, 36,189 graph nodes) and `cargo metadata`, the frozen [`v1.8.1` release](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/releases/tag/v1.8.1) is ~25–30% built on the **reusable outer shell** (row types, MVCC snapshots, ports, typed `unresolved_reason`, CLI) and **0% built on the compiler/semantic core**. Roughly 72% of current Rust LOC (~48.6K LOC) is a hand-written syntax-only resolver that `v2.0` retires rather than extends.

### Current Parseltongue (`v1.8.1`) — Syntax-Only Pipeline

```text
  Rust Workspace (.rs files + Cargo.toml)
        │
        ▼
  ┌─────────────────────────────────────────────────────────────────────┐
  │ parseltongue-cli-dispatcher-binary (343 nodes)                      │
  │   + parseltongue-stage-worker-scheduler (bounded worker pool)       │
  └───────────────┬───────────────────────┬─────────────────────────────┘
                  │                       │
                  ▼                       ▼
  ┌──────────────────────────────┐  ┌───────────────────────────────────┐
  │ crate-graph-loader (42)      │  │ syntax-span-extractor (691)   [!] │
  │  • cargo metadata            │  │  • port-macro-expander (179)  [!] │
  │  • rustc --print cfg/sysroot │  │  • ra_ap_span (34)            [!] │
  │  (no typeck / no MIR)        │  │  • pinned RA parser+syntax fork   │
  └───────────────┬──────────────┘  └─────────────────┬─────────────────┘
                  └───────────────┬───────────────────┘
                                  ▼
  ┌─────────────────────────────────────────────────────────────────────┐
  │ parseltongue-turso-store-adapter (228)                              │
  │   via table-store-traits (55) + core-row-types (180)                │
  │   (MVCC stage tables, spans, typed unresolved_reason)               │
  └───────────────────────────────┬─────────────────────────────────────┘
                                  ▼
  ┌─────────────────────────────────────────────────────────────────────┐
  │ parseltongue-duckdb-analysis-adapter (601)                      [!] │
  │   hand-written SQL name/path resolution over syntax rows            │
  └───────────────────────────────┬─────────────────────────────────────┘
                                  │ exports nodes.json / edges.json
                                  ▼
  ┌─────────────────────────────────────────────────────────────────────┐
  │ graph-dataset-loader (75) ──► graph.duckdb ──► graph-query-cmds(255)│
  │   [!] opens DuckDB & loads/sorts ALL rows on every query            │
  │   commands: entity-search | forward-callees | reverse-callers       │
  └─────────────────────────────────────────────────────────────────────┘

  [!] = 72% of current Rust LOC (~48.6K LOC) is syntax-only resolution
        (0% typeck, 0% MIR, 0% Level 2) + full-table-scan query reader.
```

---

## Proposal 1 · `rustc`-First Base + `rust-analyzer` Surgical Live Overlay

### 1.1 Proposed `v2.0` architecture

Aligned with [a01-objective.md](a01-objective.md) and [A99-Meta-Commentary.md](A99-Meta-Commentary.md), `v2.0` makes **pinned `rustc`** the authoritative producer for both Level 1 and Level 2 on indexed builds, and uses **`rust-analyzer` (`ra_ap_hir` / `hir-expand`)** strictly as a surgical overlay for dirty/unbuilt buffers, editable macro-argument spans, and foreign `#[cfg]` targets.

```text
  Green CI / Local Build                 Dirty / Mid-Edit Buffers & Foreign #[cfg]
          │                                                │
          ▼                                                ▼
  ┌─────────────────────────────────┐      ┌──────────────────────────────────┐
  │ [NEW] rustc-mir-collector       │      │ [NEW] ra-hir-live-overlay        │
  │  (thin ~1-2K LOC rustc_plugin   │      │  (pinned ra_ap_hir / hir-expand) │
  │   / RUSTC_WRAPPER callback)     │      │  • dirty/broken-file Level 1     │
  │  • Level 1: calls, generics,    │      │  • editable macro-origin spans   │
  │    traits, proc macros, OUT_DIR │      │  • uncompiled / foreign #[cfg]   │
  │  • Level 2: ? -> From, Drops &  │      │  (tagged evidence=unbuilt)       │
  │    unwinds, live lock guards at │      └────────────────┬─────────────────┘
  │    calls/.await, vtables/layout │                       │
  └───────────────┬─────────────────┘                       │
                  └───────────────────┬─────────────────────┘
                                      ▼
  ┌─────────────────────────────────────────────────────────────────────┐
  │ [KEEP + EXTEND] core-row-types + table-store-traits                 │
  │   + build_config_key (rev, target, features, stage_coverage)        │
  │   + evidence_source (rustc | ra-hir | prior-build | unavailable)    │
  │   + Level 2 edges (implicit_try, drop_unwind, live_guard_at_call)   │
  └───────────────────────────────────┬─────────────────────────────────┘
                                      ▼
  ┌─────────────────────────────────────────────────────────────────────┐
  │ [KEEP] turso-store-adapter + stage-worker-scheduler                 │
  │   • persisted base snapshots (keyed by build config)                │
  │   • dirty-file overlay & downstream invalidation                    │
  └───────────────────────────────────┬─────────────────────────────────┘
                                      ▼
  ┌─────────────────────────────────────────────────────────────────────┐
  │ [UPGRADE] indexed query engine + PR-review CLI (no full-table scan) │
  │   • indexed adjacency lookups (bounded latency, offline, JSON/CLI)  │
  │   • reverse-impact (? -> From, callers, sibling branches)           │
  │   • live-guard & unwind audit (calls/.await/Drop)                   │
  │   • base-vs-head PR diff & static test-obligation map               │
  └─────────────────────────────────────────────────────────────────────┘
```

---

### 1.2 Crate-level transition plan (Keep / Retire / Add / Upgrade)

| Status | Crates / Components | Current state (`v1.8.1`) | Target state (`v2.0`) |
|---|---|---|---|
| **KEEP + EXTEND** | `parseltongue-core-row-types` (180 nodes), `parseltongue-table-store-traits` (55) | Node/edge rows, byte spans, typed `unresolved_reason`, digests, visibility. | Add `build_config_key` (`rev`, `target`, `features`, `stage_coverage`), `evidence_source` (`rustc`, `ra-hir`, `prior-build`, `unavailable`), and Level 2 edge kinds (`implicit_try`, `drop_unwind`, `live_guard_at_call`). |
| **KEEP** | `parseltongue-turso-store-adapter` (228), `parseltongue-stage-worker-scheduler`, `parseltongue-cli-dispatcher-binary` (343) | MVCC stage snapshots, bounded worker pool, CLI orchestration. | Reuse as the durable snapshot store and CLI entrypoint; add dirty-file overlay and downstream invalidation records. |
| **RETIRE** | `parseltongue-syntax-span-extractor` (691), `parseltongue-port-macro-expander` (179), `parseltongue-macro-span-records` (34), `parseltongue-duckdb-analysis-adapter` (601) | ~48.6K LOC of hand-written syntax extraction and SQL name resolution over a forked `ra_ap_syntax`/`parser`. | Retire once `rustc-mir-collector` + `ra-hir-live-overlay` pass the `v2.0` regression suite; removes the pinned sibling `rust-analyzer` parser fork dependency. |
| **ADD** | `parseltongue-rustc-mir-collector` *(new)* | 0 LOC (`crate-graph-loader` only calls `rustc --print cfg/sysroot`). | Thin (~1–2K LOC) `rustc_plugin` / `RUSTC_WRAPPER` adapter capturing typeck declarations, elaborated MIR drops/unwinds, live lock guards at every `Call`/`Yield`, and (on codegen builds) concrete instances & vtables. |
| **ADD** | `parseltongue-ra-hir-overlay` *(new)* | 0 semantic LOC. | Thin pinned `ra_ap_hir` / `hir-expand` adapter for dirty/broken-file Level 1 navigation, editable macro-argument token mapping, and uncompiled/foreign `#[cfg]` inspection. |
| **UPGRADE** | `parseltongue-graph-query-commands` (255), `parseltongue-graph-dataset-loader` (75) | `duckdb-dataset-row-reader.rs:56–79` loads and sorts **all nodes and edges** on every query; exposes only `entity-search`, `forward-callees`, `reverse-callers`. | Replace full-table scan with indexed adjacency lookups; add PR-review commands: reverse `?`→`From` impact, live lock guards across calls/`.await`, unwind cleanup audit, sibling-branch & static test-obligation diff. |

---

### 1.3 Key architectural invariants

1. **Keep the `rustc_private` surface thin:** Isolate all nightly `rustc_private` API calls inside one small collector crate (~1–2K LOC) emitting version-neutral rows into `parseltongue-core-row-types`. Toolchain bumps never touch storage or queries.
2. **Match compiler stages to what they actually prove:** `cargo check` supplies typeck and pre-codegen MIR; concrete monomorphized instances and `dyn Trait` vtables require a code-generating build. Borrow-check failures do not guarantee post-elaboration drops or coroutine layout. Record coverage explicitly by crate, body, and fact kind.
3. **Honest cross-engine identity:** Compiler `DefId`s and `rust-analyzer` HIR IDs belong to their own snapshots. Match declarations across engines using `(crate/build identity, owner, source digest, range, expansion origin)` — and leave ambiguous correspondences unmatched rather than guessing.
4. **PR-review-first wedge (human + agent):** Design every query around a concrete review decision (*"Before I approve this change, show me the path I forgot to review or test"*) on a bounded diff over a green CI snapshot, returning structured offline CLI/JSON evidence usable by both maintainers and coding agents.
5. **Generalized Level 2 guard liveness:** Track live `Drop`-guard locals (`MutexGuard`, `RwLockGuard`, `RefMut`) across **every `TerminatorKind::Call` and `Yield`** in elaborated MIR — catching both synchronous blocking deadlocks (`tauri#16728`) and async `.await` deadlocks (`qdrant#10953`) with the same pass.

---

### 1.4 Delivery sequence from `v1.8.1`

1. **Spike 1 — Candidate `04` offline CLI gate:** Build the minimal `parseltongue-rustc-mir-collector` capturing implicit `?` (`Try::branch` → `FromResidual` → concrete `From::from`) and explicit `map_err` edges, persist into the existing store, and pass the frozen `error_policy.rs` + held-out Parquet acceptance test offline through the CLI.
2. **Spike 2 — Indexed query reader + PR-review invariants:** Replace the full-table load-and-sort in `duckdb-dataset-row-reader.rs`, add generalized live-guard-at-call/`.await` (`36`) and panic-unwind `Drop` edges (`39`), and add the patch-survival regression.
3. **Pilot gate (before expanding backlog):** Run the 3-maintainer × 2-unseen-review pilot defined in [A99-Meta-Commentary.md](A99-Meta-Commentary.md#testing-the-review-decision). Expand to the full `ra-hir-live-overlay` and remaining Level 1/2 backlog only if maintainers independently choose Parseltongue again.
---

## Proposal 2 · Hardened Out-of-Tree `rustc` Driver + External `rust-analyzer` Overlay + Indexed `v2` Adjacency Store

*Derived directly from rubber-duck debugging Proposal 1 against the live Parseltongue codebase via `codebase-memory-mcp` and the frozen Fixture 3 (`tokio-rs/mini-redis`) oracle (2026-12-06).*

### 2.1 What changed from Proposal 1 (6 concrete fixes)

| # | Proposal 1 assumption | Flaw uncovered by `codebase-memory-mcp` / `rustc` | Proposal 2 fix |
|---|---|---|---|
| **1** | Swap `duckdb-dataset-row-reader.rs` for indexed lookups | `GraphQueryRowSourcePort::read_graph_query_rows` (`crates/parseltongue-table-store-traits/src/graph-query-row-source-port.rs:24-26`) forces returning `Vec<GraphQueryNodeRecord>` + `Vec<GraphQueryEdgeRecord>` (entire graph in RAM). DB indexes save **0 ms** until the trait changes. | Introduce a new indexed adjacency port (`GraphAdjacencyQueryPort`: `find_nodes`, `outgoing_edges(src, kinds)`, `incoming_edges(dst, kinds)`) and migrate `call-graph-walk-traversal` + `entity-search-ranking-rules` directly to it. |
| **2** | Add `parseltongue-rustc-mir-collector` as a workspace crate | `rustc_private` requires nightly/bootstrap + dynamic linking against toolchain-specific `librustc_driver.so`. Putting it inside the main workspace breaks stable `cargo build --release` and cross-platform single-binary releases. | Isolate the compiler collector as an **out-of-tree standalone binary** (`parseltongue-rustc-driver`, invoked via `RUSTC_WRAPPER`), communicating via a versioned per-crate JSONL/binary stream into the stable CLI/store. |
| **3** | Extract generic instantiations + L2 in one `cargo check` pass | `cargo check` (`--emit=metadata`) produces THIR + elaborated MIR (`?`, `Drop`, unwind, `MutexGuard`, `Unsize`), **not** cross-crate codegen monomorphization. | Extract concrete `GenericArgs` from `TypeckResults` at every call site during `cargo check` (distinguishing `Wrapper<u8>` vs. `Wrapper<u16>` without waiting for codegen). |
| **4** | Extend existing `parseltongue-core-row-types` structs in-place | `HldEdgeResolutionValue` has **139** inbound refs, `StageTableStorePort` **82**, `CrateCompilationUnitKey` **54**; and `GraphQueryDatasetInfo` assumes a single `run_generation_digest_value` with no `build_config_key` or per-crate coverage. Mutating v1 types in-place causes a 48.6K-LOC ripple. | Freeze v1 row types untouched; add a **clean parallel `v2` schema module** (`v2_graph_records`) with `build_config_key`, `evidence_source`, and `DefPathHash` identity; delete v1 crates in one sweep after parity passes. |
| **5** | Embed `ra_ap_hir` (~1K LOC) for dirty files only | `ra_ap_hir` cannot typecheck a single dirty file without loading `Cargo.toml`, sysroot, transitive deps, and matching `proc-macro-srv` into Salsa (heavy RAM + ABI coupling). | Drive the **user's installed `rust-analyzer` binary** over LSP/CLI (as proven in Fixture 3) for dirty-file Level 1 navigation, macro origins, and `inactive_code` `#[cfg]` diagnostics — zero `ra_ap_*` compile bloat or `proc-macro-srv` ABI drift. |
| **6** | Target `itoa` + `error_policy.rs` + 3 external PRs first | Fixture 3 (`tokio-rs/mini-redis`, commit `3d93b42bc`) is now frozen with **2,902 L1 rows + 138 `?` rows + 344 MIR rows + 3 broken-overlay cases** and a 9/9 passing `check.py`. | Target **Fixture 3 (`mini-redis`)** directly for Slices 1–3, keeping Fixtures 1 & 2 (`itoa`) as leaf regression and `error_policy.rs` as the first PR-review smoke test. |

---

### 2.2 Proposal 2 Architecture

```mermaid
flowchart TB
    subgraph Producers["Thin, Decoupled Producers (Zero v1 SQL/Syntax Coupling)"]
        R["parseltongue-rustc-driver<br/>(out-of-tree RUSTC_WRAPPER)<br/>THIR + TypeckResults + Elaborated MIR"]
        RA["External rust-analyzer binary<br/>(LSP / CLI overlay)<br/>Dirty files, macro origins, inactive #[cfg]"]
    end

    subgraph Store["Single Indexed v2 Graph Store (Typed Columns, Bulk Per-Crate Write)"]
        S["v2_nodes + v2_edges + v2_build_coverage<br/>Indexes: (src, kind), (dst, kind), (file, byte_start)<br/>Parallel to frozen v1 tables"]
    end

    subgraph Query["Offline Query Layer (<10 ms, Zero Compiler Invocation)"]
        P["GraphAdjacencyQueryPort<br/>find_nodes / outgoing_edges / incoming_edges"]
        Q["entity-search · forward-callees · reverse-callers<br/>pr-diff · implicit-try · live-guards · unwind-audit"]
    end

    R -- "Per-crate versioned rows<br/>(evidence=rustc)" --> S
    RA -- "Dirty/unbuilt overlay<br/>(evidence=ra-hir)" --> S
    S --> P --> Q
```

---

### 2.3 Delivery sequence (Fixture-3-First)

1. **Slice 1 — Indexed `v2` store + Level 1 + `?` → `From` against Fixture 3:** Add parallel `v2_graph_records` + `GraphAdjacencyQueryPort` + out-of-tree `parseltongue-rustc-driver` matching `test-fixtures/fixture-3/expected-dataset/l1-calls-and-items.jsonl` (2,902 rows) and `l2-implicit-try.jsonl` (138 rows), plus `error_policy.rs` smoke test.
2. **Slice 2 — Level 2 MIR invariants + `pr-diff` against Fixture 3:** Match `l2-drop-guards-vtables.jsonl` (344 rows: `implicit_drop`, `unwind_cleanup`, `live_guard_at_call`, `vtable_unsize`, and all 4 `negative_guard_released_before_call` exclusions).
3. **Slice 3 — External `rust-analyzer` broken-workspace overlay:** Match `broken-overlay-cases.json` (`B1` syntax, `B2` type `E0308`, `B3` borrowck `E0382`), verifying untouched crates retain `rustc` facts while broken bodies report `ra-hir` + `l2_status=unavailable`.
4. **Retire `v1`:** Once Fixtures 1, 2, and 3 pass on `v2`, delete the 48.6K LOC v1 SQL/syntax crates in a single clean PR.
---

### 2.4 Coverage against `a02` & `A02A` (34 of 41 Candidates in Scope)

Proposal 2 delivers **34 of the 41 differentiation candidates (~83%)** across [`a02-differentiation-points.md`](./a02-differentiation-points.md) (`01`–`21`) and [`A02A-Differentiation-possibilities.md`](./A02A-Differentiation-possibilities.md) (`22`–`41`), including **100% of the PR-review wedge (`36`–`41`)** and **100% of the structural & invisible-control-flow wins over Codebase Memory MCP**:

| Backlog group | Covered by Proposal 2 (Level 1 + Level 2) | Deferred to Level 3 (dataflow) |
|---|---|---|
| **`a02` core (`01`–`12`)** | **`01`–`11`** — exact `rustc` calls, `Wrapper<u8>` vs. `Wrapper<u16>`, `#[cfg]`/feature loss, `?` → `From`, `Drop`/unwind, live guards, `dyn Trait` vtables, macro origins, `layout_of`, cross-crate re-exports, `OUT_DIR` | **`12`** (exact field-write vs. `&mut` read-only across helpers) |
| **`a02` measured misses & Book/Ref (`13`–`21`)** | **`13`–`21`** — implicit `Deref`, `Index` vs. `IndexMut`, `IntoIterator`/`for`, match fallback arms, closure captures, unwind/layout/lowering | *None* |
| **`A02A` Flowistry (`22`–`27`)** | *None* (plugs into the same `parseltongue-rustc-driver` MIR pass later) | **`22`–`27`** — context-pruning slices, `Definitely`/`Possibly` mutation graph, interior-mutability escape, taint/IFC, function decomposition, cross-crate I/O summaries |
| **`A02A` syntax × lowering (`28`–`35`)** | **All 8 (`28`–`35`)** — turbofish, `build.rs`/`OUT_DIR`, `IntoIterator`/`IntoFuture`, `Index`/`IndexMut`, fn-ptr coercions, `CoerceUnsized`/`Pin`, cross-crate `#[macro_export]`, GATs / `-> impl Trait` | *None* |
| **`A02A` PR-review wedge (`36`–`41`)** | **All 6 (`36`–`41`)** — live guards at *any* call or `.await`, PR sibling/bypass branches, static test obligations, unwind audit, base-vs-head invisible-edge diff, lock-order graph | *None* |

**Three explicit boundaries to keep honest:**
1. **Deferred Level 3 (7 of 41):** `12` and `22`–`27` require MIR dataflow / Flowistry-style slicing and are out of scope for `v2.0`, though Proposal 2’s out-of-tree `parseltongue-rustc-driver` preserves a direct upgrade path without rework.
2. **Extra compiler hooks beyond basic `cargo check` THIR/MIR:** `09` (layout/ABI) queries `tcx.layout_of(...)` inside the same driver pass; full closed-world cross-crate monomorphized vtables (`07`) require a codegen-stage build (while `cargo check` already provides every `Unsize` coercion site and call-site `GenericArgs`).
3. **Hard physical limits:** `11` (`OUT_DIR` generated code) maps back to an editable input spec line *only* when the generator emits a source map (otherwise returns generator + `include!` site); broken bodies that fail to typecheck/borrowck serve `ra-hir` Level 1 and honestly mark Level 2 `unavailable` until they compile.
---

## Proposal 3 · External Binaries First (`rustc` CLI + `rust-analyzer` CLI) + Indexed DuckDB `v2` Store (`v1.9.0`)

*Meta-pattern: **default to process-isolated external binaries first**; only pay the coupling tax of in-process linking (`rustc_private` / `ra_ap_*`) when a specific, measured requirement genuinely cannot cross the CLI/LSP boundary.*

### 3.1 Why External Binaries Beat In-Process Linking for `v1.9.0`

| Dimension | Proposal 1/2 (in-process `rustc_private` / `ra_ap_*`) | Proposal 3 (external `rustc` + `rust-analyzer` binaries) |
|---|---|---|
| **Toolchain & ABI stability** | Nightly `rustc_private` breaks on compiler upgrades; `proc-macro-srv` ABI drifts. | Uses the repo’s own `rustc` (`rust-toolchain.toml`) and `rust-analyzer` binaries directly — zero ABI coupling. |
| **Build & distribution** | Requires separate nightly driver builds per target/toolchain. | **100% stable Cargo build** across all 4 release targets (`linux-x86_64`, `macos-arm64`, `macos-x86_64`, `windows-x86_64.exe`). |
| **Crash & RAM isolation** | Analyzer OOM or panic crashes Parseltongue. | External processes isolate memory spikes and panics cleanly. |
| **Storage stack** | Same TursoDB + DuckDB stack. | **TursoDB + DuckDB only** — DuckDB stores indexed `v2` tables (`v2_edges`, `v2_build_coverage`) with indexes on `(owner, relation)` and `(target, relation)`; TursoDB retained for `v1` compatibility. |
| **Future escape hatch** | Locked into nightly from day 1. | If a future requirement (e.g. `tcx.layout_of` for Candidate `09`) cannot be read via CLI, plug in an optional helper binary later without changing the store or query traits. |

### 3.2 Proposal 3 Architecture

```mermaid
flowchart TB
    subgraph Binaries["Process-Isolated External Binaries (Zero ABI Coupling)"]
        R["External rustc binary<br/>(cargo rustc -Zunpretty=thir-flat & mir -Zmir-include-spans)<br/>Level 1 calls + Level 2 ?, Drop, Unwind, MutexGuard, Unsize"]
        RA["External rust-analyzer binary<br/>(rust-analyzer lsif + diagnostics)<br/>Dirty files, macro origins, inactive #[cfg]"]
    end

    subgraph Store["Indexed v2 DuckDB Store (TursoDB + DuckDB Only)"]
        D["v2_edges + v2_build_coverage in DuckDB<br/>Indexes: (owner, relation), (target, relation)<br/>Bulk per-crate write · <10 ms offline queries"]
    end

    subgraph Query["Offline Query Layer (Zero Compiler Invocation)"]
        P["V2AdjacencyQueryPort (L2 Trait)"]
        Q["search · callees · callers (100% v1 exit-code compat)<br/>+ implicit-try · live-guards · unwind-cleanup · vtable-unsize · broken-overlay"]
    end

    R --> D
    RA --> D
    D --> P --> Q
```

### 3.3 Four Key Proposal 3 Upgrades (Locked Before Implementation)

1. **Workspace-wide `RUSTC_WRAPPER` passthrough (not per-target `cargo rustc`):** Runs `RUSTC_WRAPPER=parseltongue-shim cargo check --workspace --all-targets` with `RUSTC_BOOTSTRAP=1` (works on the user’s **stable** `rustc`). External crates.io dependencies are zero-overhead passthroughs; only workspace member crates capture THIR/MIR, leveraging Cargo’s own parallelism, `OUT_DIR`, proc-macros, and incremental fingerprint cache.
2. **Atomic per-crate shards in DuckDB:** Every shard is keyed by `(crate_name, build_config_key)`. A broken edit in crate `B` never wipes `rustc` shards for clean crates `A, C, D` (`evidence=rustc_mir` / `prior-build`); crate `B` receives a surgical `rust-analyzer` overlay shard (`evidence=ra-hir`, Level 2 = `unavailable`).
3. **TursoDB + DuckDB only — directly agent-queryable `.duckdb`:** Typed `v2_edges` + `v2_build_coverage` tables in DuckDB with indexes on `(owner, relation)` and `(target, relation)` (TursoDB stays for `v1` compatibility only). Both Parseltongue CLI (`<10 ms`) and direct SQL queries work offline with zero compiler startup.
4. **Single-call `impact` Function Impact Card (plus `pr-diff`):** One `<10 ms` offline query `impact --entity <KEY>` returns callers, callees, `?` → `From` chains, `Drop`/unwind cleanups, live lock guards across calls/`.await`, `dyn Trait` unsizes, and `evidence_source` in a single JSON payload.

### 3.4 Target Release & Verification Gate (`v1.9.0`)

- **Executable Spec:** [`A05A-Proposal-3-Executable-Specs.md`](./A05A-Proposal-3-Executable-Specs.md) (`REQ-RUST-001.1` through `REQ-RUST-010.1`).
- **Verification Dataset:** Frozen Fixture 3 (`tokio-rs/mini-redis`, commit `3d93b42bc`) — 2,902 L1 calls + 138 `?` + 344 MIR lifecycle/guard/unsize rows + 3 broken-overlay cases.
- **Release:** `v1.9.0` with updated `README.md`.




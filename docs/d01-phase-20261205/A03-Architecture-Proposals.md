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

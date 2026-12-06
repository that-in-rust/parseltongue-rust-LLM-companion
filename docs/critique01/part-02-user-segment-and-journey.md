# Part 02 · User Segment and User Journey

*Living working document for defining who uses Parseltongue, why they adopt it, and the exact end-to-end journey they run with a coding agent.*

---

## 1. User Segment

### Ideal Customer Profile (ICP)

**People who build infrastructure in Rust — query engines, storage engines, networking stacks, runtimes, and operating-system components — maintaining large multi-crate workspaces where `cargo check` is slow and AI coding agents are used daily.** The defining criterion is what they build, not their title, employer, or team size. (Aligned with [a01-objective.md](../d01-phase-20261205/a01-objective.md).)

Who this is **not**:
- CRUD and ordinary business applications, or small Rust apps (< 20K LOC) where `rg` + `cargo check` is already fast enough.
- Teams only looking for a multi-language repo overview, where Codebase Memory MCP is already good enough.

Your user is the engineer whose coding agent burns 15–20 minutes grepping and recompiling, still misses an implicit error path, blanket impl, or `#[cfg]` branch, and makes a subtly wrong edit.

### Flagship Reference Codebases

**[`apache/datafusion`](https://github.com/apache/datafusion)** (and its sibling **[`apache/arrow-rs`](https://github.com/apache/arrow-rs)** / Parquet) is the primary public reference codebase:

- **Mission-critical:** Subtle bugs in query planning, memory-pool accounting, or storage error handling corrupt results, leak reservations, or break downstream engines.
- **Large multi-crate workspace:** Dozens of tightly coupled crates connected through `pub use` re-exports, feature flags, and workspace-wide traits.
- **Deep Rust semantics:** Wide trait hierarchies (`ExecutionPlan`, `PhysicalExpr`, `TableProvider`), implicit `?` error conversions, `async` stream cancellation and drop paths, macros, and feature gates — all in pure Cargo/Rust.
- **Why AI fails today:** `rg` returns dozens of same-name trait impls and re-exports; Tree-sitter tools and plain `rust-analyzer` miss implicit `?` error-policy chains and cross-crate cancellation paths. Agents burn turns reading blindly or miss a downstream caller.

Two companion archetypes for other flavors of deep Rust infrastructure:
- **[`bytecodealliance/wasmtime`](https://github.com/bytecodealliance/wasmtime)** — security-critical WebAssembly runtime + Cranelift compiler (`unsafe`, `#[cfg(target_arch)]`, generated backend code, `repr(C)` layouts).
- **[`tokio-rs/tokio`](https://github.com/tokio-rs/tokio)** — production async runtime (`Pin`, `Drop` ordering, lock guards across `.await`, `unsafe` concurrency, OS-specific `#[cfg]` backends).

### The 3 Verticals Where This User Lives

| Vertical | Real-world teams / repos | Why they feel acute pain with AI agents |
|---|---|---|
| **1. Rust databases, query engines & storage** | Apache DataFusion, Arrow/Parquet, RisingWave, TiKV, LanceDB, SurrealDB, Meilisearch | Deep `ExecutionPlan` / storage trait hierarchies, implicit error conversions, `async` stream drops, and macros; tracing a single change across crates breaks syntax search. |
| **2. Cloud, networking, security & runtime infra** | Cloudflare (Pingora), AWS (Firecracker), Bytecode Alliance (Wasmtime), Tokio, Datadog | Heavy `unsafe`, security-critical paths, OS/arch `#[cfg]` matrices, lock guards across `.await`, and layout-sensitive descriptors. |
| **3. Embedded, hardware & OS-adjacent Rust** | Oxide Computer, Ferrous Systems, Rust-for-Linux, robotics stacks | `no_std`, HAL trait generics, generated register code, and board-specific `#[cfg]` targets where syntax search cannot tell which impl runs on a given target. |

### Beachhead Segment

**Vertical 1 (Rust databases, query engines, and storage infrastructure):**
- Pure Cargo workspaces (no external C/kernel build-system friction).
- Already running coding agents (Claude Code, Codex, Cursor, Devin) on complex cross-crate work.
- Public repositories (`datafusion`, `arrow-rs`, `risingwave`) allow open, reproducible benchmarks and demos with zero NDAs.

### Adoption Trigger

Not a visualization diagram. The trigger is **dropping Parseltongue into a coding agent (CLI/MCP) and watching it find the exact contracts, implementations, and implicit paths for a cross-crate change in minutes instead of burning 20 minutes on `rg` and failed `cargo check` loops.**

---

## 2. User Journey

*(In progress — to be defined and committed iteratively in the next discussion steps.)*

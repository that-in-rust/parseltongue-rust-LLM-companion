# Part 02 · User Segment and User Journey

*Living working document for defining who uses Parseltongue, why they adopt it, and the exact end-to-end journey they run with a coding agent.*

---

## 1. User Segment

### Ideal Customer Profile (ICP)

**Senior and Staff Rust engineers at Rust-first infrastructure teams maintaining large multi-crate workspaces (100K+ LOC) where `cargo check` is slow and AI coding agents are already used daily.**

Who this is **not**:
- Solo hobbyists or small Rust apps (< 20K LOC), where `rg` + `cargo check` is already fast enough.
- Teams only looking for a multi-language repo overview, where Codebase Memory MCP is already good enough.

Your user is the engineer whose coding agent burns 15–20 minutes grepping and recompiling, still misses a blanket impl or `#[cfg]` path, and makes a subtly wrong edit.

### Flagship Reference Codebase

**[`paradigmxyz/reth`](https://github.com/paradigmxyz/reth)** (Paradigm's Ethereum execution client in Rust) is the clearest public example of a codebase where engineers assume an AI will break things without heavy human handholding:

- **Mission-critical:** Subtle execution or state bugs mean consensus divergence and real financial loss.
- **Large multi-crate workspace:** Dozens of tightly coupled crates connected through `pub use` re-exports, feature flags, and workspace-wide traits.
- **Extreme Rust semantics:** Deeply nested associated types (`Provider`, `NodeTypes`, `Evm`), blanket impls (`impl<T: ...> Trait for T`), heavy proc macros, and `async` pipelines — all in pure Cargo/Rust (no C kernel build-system distraction).
- **Why AI fails today:** `rg` returns dozens of generic impls and re-exports with the same method name; Tree-sitter tools cannot resolve associated types, blanket impls, or macro-generated items. Agents either burn turns reading blindly, guess the wrong impl, or miss a downstream crate.

Two runner-up archetypes for other flavors of deep Rust:
- **[`bytecodealliance/wasmtime`](https://github.com/bytecodealliance/wasmtime)** — security-critical WebAssembly runtime + Cranelift compiler (`unsafe`, `#[cfg(target_arch)]`, generated backend code).
- **[`tokio-rs/tokio`](https://github.com/tokio-rs/tokio)** — production async runtime (`Pin`, `Drop` ordering, `unsafe` concurrency, OS-specific `#[cfg]` backends).

### The 4 Verticals Where This User Lives

| Vertical | Real-world teams / repos | Why they feel acute pain with AI agents |
|---|---|---|
| **1. Crypto / L1 execution & protocol infra** | Reth (Paradigm), Solana/Agave, Sui, Fuel, Substrate | Extreme multi-crate trait/generic stacks, slow compiles, zero tolerance for silent bugs, fast adopters of AI dev tools. |
| **2. Rust databases & query engines** | DataFusion, RisingWave, TiKV, LanceDB, SurrealDB, Meilisearch | Deep `ExecutionPlan` / storage trait hierarchies, heavy `async` and macros; tracing a single request across crates breaks syntax search. |
| **3. Cloud, networking & runtime infra** | Cloudflare (Pingora), AWS (Firecracker), Bytecode Alliance (Wasmtime), Datadog | Heavy `unsafe`, security-critical paths, OS/arch `#[cfg]` matrices; agents miss implicit `Drop`s and feature-gated callers. |
| **4. Embedded, hardware & OS-adjacent Rust** | Oxide Computer, Ferrous Systems, Rust-for-Linux, robotics stacks | `no_std`, HAL trait generics, board-specific `#[cfg]` targets where syntax search cannot tell which impl runs on a given target. |

### Beachhead Segment

**Verticals 1 and 2 (Rust database & crypto infra teams, ~10–100 engineers):**
- Pure Cargo workspaces (no external C/kernel build-system friction).
- Already paying for and running coding agents (Claude Code, Codex, Cursor, Devin) every day.
- Public repositories (`reth`, `datafusion`, `risingwave`) allow open, reproducible benchmarks and demos with zero NDAs.

### Adoption Trigger

Not a visualization diagram. The trigger is **dropping Parseltongue into a coding agent (CLI/MCP) and watching it complete a cross-crate refactor in 2 minutes instead of burning 20 minutes on `rg` and failed `cargo check` loops.**

---

## 2. User Journey

*(In progress — to be defined and committed iteratively in the next discussion steps.)*

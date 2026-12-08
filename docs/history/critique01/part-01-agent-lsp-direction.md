# Part 01 · Toward an Agent LSP for Deep Rust

**The goal is an LSP for coding agents: compute Rust's real semantic truth once, persist it durably, and answer agent queries in milliseconds without running `rustc`.**

We can decisively beat Codebase Memory MCP on deep, complex Rust (Linux kernel Rust, Tokio, Bevy, Diesel, heavy proc macros, blanket impls, GATs, `#[cfg]` matrices). Tree-sitter plus C heuristics hits a hard ceiling there. To win that arena, Parseltongue must stop hand-rebuilding a Rust type checker from syntax and instead plug a real Rust semantic engine into our persistent, truthful graph.

---

## 1. Honest assessment of our analysis so far

### What held up

- **We caught the core trap.** Building a custom Rust resolver on syntax crates and validating it against one frozen crate (`itoa`, 488 lines, one plain inherent `impl Buffer`) created false confidence. The first outside crate (`scopeguard`) broke it on a basic generic inherent constructor (`impl<T, F, S> ScopeGuard<T, F, S>`).
- **We found the real differentiation signal.** Preserving unresolved sites with exact byte spans and typed reasons (`ScopeGuard::drop`) beat Codebase Memory's empty method-level callee trace.
- **We verified computationally that `rustc` removes the guesswork.** [Fixture 2](../../../test-fixtures/fixture-2/README.md) confirmed that `rustc` already names both the resolved declaration (`with_strategy`, `Strategy::should_run`, `FnOnce::call_once`) and the caller-specific concrete instances (`u64` vs. `i16`).

### Where our own analysis is still weak

- **No agent-level proof yet.** Comparing graph rows on a 595-line crate is a data-structure demo, not a product win. An LLM with `rg` can read `scopeguard` in one turn. We have not yet shown a multi-file Rust refactor where an agent using Parseltongue avoids a real bug that an agent using Codebase Memory MCP or `rg` misses.
- **Wrong battlefield if we keep hand-writing resolver rules.** Trying to beat Codebase Memory by hand-implementing Rust's type system in `parseltongue-syntax-span-extractor` is a losing war — it rebuilds a worse `rust-analyzer`.
- **Two operational gaps remain open.** Relying solely on `rustc` breaks mid-edit when code does not compile, and loading and sorting the entire graph on every CLI query will not survive 10–20M LOC.

---

## 2. Where we got lost (verified in the repo docs)

1. **The `graph-producer` folder scoped all engineering to `itoa`.**
   `docs/graph-producer/` is the rulebook for Phase 1 (PRD, ARCH, SPEC, frozen `itoa` dataset, SOP, LOG, BACKLOG, MAP). Every rule and acceptance gate there checks `itoa` row for row. Gaps discovered on other crates had nowhere to land in the governing backlog, and [`docs/graph-producer/ARCH-itoa-full-item-graph-pipeline.md`](../graph-producer/ARCH-itoa-full-item-graph-pipeline.md) explicitly notes that *"lowered signature types, type inference in bodies and a trait solver"* are not built.

2. **Hand-coding syntax heuristics crate by crate.**
   To name `u8::MAX.ilog10()` in `itoa`, Step 6a of `ARCH` parses `core/src` by syntax and uses bespoke rules such as `find_builtin_constant_member` (matching a one-arm `macro_rules!` inside `impl u8` via `#[macro_use]`). Because Rust's name resolution, macro expansion, trait solving, and type inference are mutually recursive, stacking syntax rules one crate at a time guarantees whack-a-mole failures on every new crate.

3. **Confusing "no compiler at *query* time" with "no semantic engine at *index* time."**
   We imported `rust-analyzer`'s syntax/parser crates while excluding its semantic engine, and [`docs/graph-producer/PRD-itoa-full-item-graph-scope.md`](../graph-producer/PRD-itoa-full-item-graph-scope.md) put `rust-analyzer` exports out of scope. That put Parseltongue in the worst middle ground: **syntax-level extraction like Codebase Memory, combined with a strict "never guess" policy** that turns every missing hand-written rule into `MissingTarget`.

---

## 3. Dependency reality: Parseltongue vs. Codebase Memory MCP

Measured directly from the workspace `Cargo.toml` files and Codebase Memory MCP `0.12.1`:

| Tool | `rustc` internal semantic libraries | `rust-analyzer` libraries | What does semantic resolution? |
|---|---|---|---|
| **Parseltongue** | **0** *(only `ra-ap-rustc_lexer` for tokens and `rustc-hash` for hash maps)* | **6 syntax/token crates, 0 semantic crates** (`syntax`, `parser`, `ra_ap_tt`, patched `ra_ap_span`, `ra_ap_intern`, `ra_ap_stdx`) | Hand-written Rust + DuckDB resolver |
| **Codebase Memory MCP (0.12.1)** | **0** | **0** | `tree-sitter-rust` + ~300 KB of hand-written C heuristics (`rust_lsp.c`, `rust_cargo.c`, `type_registry.c`, `member_walk.c`) |

**Key takeaway:** Neither tool uses a real Rust type checker or trait solver today. Both parse syntax and run custom resolvers.

---

## 4. Should we use `rust-analyzer` semantic libraries, or is that a trap?

**Using `rust-analyzer`'s semantic crates is not a trap. Using only its parser crates while hand-writing your own type/trait resolver is the trap.**

| Engine | Deep Rust accuracy | Works on broken / mid-edit code? | Real cost / risk |
|---|---|---|---|
| **Hand-written resolver on `ra_ap_syntax`** (current) | Low — misses generic impls, traits, proc macros, type inference | Yes | **Dead end:** years of rebuilding a worse `rust-analyzer` |
| **`rust-analyzer` semantic crates (`hir` / `hir-ty` / `ide`)** | Very high — real macro expansion (including proc-macro server), trait solver, type inference, `#[cfg]` evaluation | **Yes** — built specifically for live/incomplete workspaces | No semver stability (must pin one version); heavy first-index RAM; no MIR drops or monomorphization |
| **`rustc` (`rustc_driver` / `rustc_interface`)** | **100% ground truth** — THIR declarations, MIR drops/implicit calls, monomorphization, nightly/kernel flags | **No** — requires compilable code | Toolchain pin required; internal APIs change every release; blind mid-edit |

Using `rust-analyzer` is only a trap if you treat it as an ephemeral, cursor-only IDE server instead of persisting its resolved facts into Parseltongue's queryable, span-backed graph.

---

## 5. The Meta-Pattern: Three-Layer Separation

Separate **who computes Rust truth (at index time)** from **who persists and serves it to agents (at query time)**.

| Layer | Job | How Parseltongue wins |
|---|---|---|
| **1. Semantic engine (index time)** | Resolve macros, generics, traits, types, `#[cfg]`, implicit drops | **Do not hand-write this.** Use pinned `rust-analyzer` semantic crates (`hir` / `ide`) as the default engine so uncompiled workspaces still work, and add an optional `rustc_driver` pass on compilable builds for MIR drops and monomorphization. |
| **2. Truthful graph store (Parseltongue's moat)** | Persist semantic facts into Turso/DuckDB with exact byte spans, provenance, and 3-state truth (`Proven`, `ProvenWithGap`, `Unresolved(reason)`) | Neither `rustc` nor `rust-analyzer` does this. `rustc` discards its semantic state when compilation ends; `rust-analyzer` serves one IDE cursor at a time in RAM and forgets on exit. |
| **3. Agent-LSP query layer (query time)** | Sub-50ms multi-hop queries without compiling: callers, callees, implicit blast radius, trait-to-impl frontiers, build diffs | Fast indexed reads (replacing full-table load+sort), shaped for an LLM's context window. |

### Positioning

- **Codebase Memory MCP** = persistent graph built on *syntax guesses* (fast, polyglot, unreliable on deep Rust).
- **`rust-analyzer` (human LSP)** = real Rust semantics, but ephemeral and cursor-centric.
- **Parseltongue (agent LSP)** = real Rust semantics persisted as a truthful, multi-hop graph.

---

## 6. Five differentiated ideas for deep, complex Rust

1. **Compiler-Captured Declaration + Monomorphization Ledger.**
   Persist THIR (resolved declarations), MIR (drops, branches, implicit calls), and monomorphization output (concrete instances per caller and build) keyed by `(git_rev, target, features)`. An agent can ask *"what trait contract is called?"* and *"which concrete types instantiate it in this binary?"* as two separate, instant queries.

2. **Invisible-Edge Blast Radius (`Drop`, `Deref`, Blanket Impls, Macros).**
   Expose an `impact --include-implicit` query backed by MIR and macro expansion provenance. The hardest Rust refactor bugs live on edges whose symbol names never appear at the call site — edges neither `rg` nor Tree-sitter can find.

3. **Truthful Frontier Steering (Actionable Uncertainty).**
   Turn `Proven` / `ProvenWithGap` / `Unresolved(reason)` into an agent navigation protocol. When a traversal hits `dyn Trait`, a generic bound (`S: Strategy`), or a closure (`FnOnce`), return the exact frontier span, the proven trait contract, and the bounded next step (for example, the workspace impls of `Strategy` and the callers of `ScopeGuard::with_strategy`).

4. **Build-Matrix Graph Diffing (`#[cfg]`, Features, Targets).**
   Store build-keyed snapshots and expose `diff-builds` so an agent can ask *"which call targets, impls, or re-exports change between `--no-default-features` and `std`, or `x86_64` and `aarch64`?"* without running a matrix of builds. Syntax graphs flatten mutually exclusive configs into one false graph.

5. **Compiler-Truth Base + Incremental Syntax Overlay.**
   Serve the last compiled/analyzed graph from an indexed store as the fast base layer, and overlay lightweight `ra_ap_syntax` deltas for dirty or uncompilable files, tagging every edge with provenance (`rustc@sha` or `ra-hir@sha` vs. `syntax-overlay:dirty`). This solves both OS-scale query latency and mid-edit continuity.

---

## 7. Sharpest next move

1. Stop adding hand-written resolver rules scoped to `itoa`.
2. Build a thin semantic-engine prototype (pinned `rust-analyzer` `hir`/`ide` and/or `rustc_driver`) that populates Parseltongue's existing node/edge schema on `itoa`, `scopeguard`, and one unseen multi-crate Rust repository.
3. Run a real head-to-head agent benchmark: same LLM, same multi-file refactor task, same time budget — Parseltongue vs. Codebase Memory MCP + `rg`. Measure edit correctness, citation validity, and files read to prove product differentiation before investing in OS-scale optimization.

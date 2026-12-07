# Phase 2 Objective: make Parseltongue the production Rust LSP for coding agents

`v1.9.0` proved the thesis on `tokio-rs/mini-redis`, `knight-bus-graph-walker`, and Parseltongue itself: process-isolated `rustc` THIR/MIR persisted into an indexed DuckDB file beats tree-sitter code graphs by an order of magnitude on exact calls and hidden Rust control flow. Phase 2 (`d02-phase-20261207`) turns that proven engine into an everyday, always-truthful, agent-ready Rust LSP that holds up on large, messy, mid-edit systems workspaces.

**Positioning:** `rust-analyzer` is the Rust LSP for humans. Parseltongue is the Rust LSP for coding agents. Its differentiation is deeper compiler-grounded simulation of Rust control flow (`?`, move-aware `Drop`, panic-unwind cleanup, live lock guards across calls and `.await`, `dyn Trait` unsizing, proc-macros, and `#[cfg]` builds) than tree-sitter code-graph tools.

**Who this is for:** Rust systems programmers running coding agents (Claude Code, Codex, Cursor, Devin) on infrastructure codebases — query engines, storage engines, networking stacks, async runtimes, and OS components. Human-facing GUI viewers and non-Rust languages are explicitly out of scope.

**Engineering constraint:** keep the external-binaries-first architecture (`rustc` + `rust-analyzer` + DuckDB only; no `rustc_private` linking, no custom SQL name resolver, no new database engines). Always assume the workspace may be broken mid-edit: clean crates must never lose compiler truth when a sibling crate fails to compile, and missing Level 2 facts on broken bodies must stay explicitly typed as `unavailable`.

## Phase 2 core deliverables

- **Always-broken CLI truthfulness (`D02-01`):** Wire the external `rust-analyzer` overlay directly into `parseltongue index` so broken crates emit `evidence_source = ra-hir` Level 1 shards with `L2 = unavailable` while clean sibling crates retain `rustc_mir` / `prior-build` shards.
- **Workspace-scale indexing (`D02-02`, `D02-04`, `D02-07`):** Move from per-target `cargo rustc` loops to workspace-wide `RUSTC_WRAPPER` passthrough, eliminate target shard-key collisions, improve entity-key ergonomics, and harden on 3–5 large real-world Rust workspaces (proc-macros, `build.rs`/`OUT_DIR`, multi-feature matrices).
- **Zero-friction agent interface (`D02-05`, `D02-03`):** Expose the exact same offline DuckDB graph via a thin `parseltongue mcp` stdio server (`0.12 ms` in-process queries, zero shell boilerplate) alongside the CLI, and add `parseltongue pr-diff` to surface newly introduced live guards, unwind cleanups, and `?` conversions between base and head.
- **Async & macro precision (`D02-08`, `D02-09`):** Distinguish lock guards live across `.await` suspension points from sync calls, and attach editable macro-call / `build.rs` origins to generated code.

**Explicitly deferred:** Level 3 general dataflow (field-write vs. `&mut` read-only slices, Polonius slicing, taint flow) remains deferred until Phase 2's Level 1 + Level 2 agent loop is rock solid on large multi-crate workspaces.

**Test of success:** a coding agent working on an unfamiliar, multi-crate systems Rust repo (including while a crate is mid-edit and failing to compile) uses Parseltongue to answer cross-crate impact, error-propagation, and lock-guard questions with zero wrong-target hallucinations and measurably fewer missed control-flow bugs than `codebase-memory-mcp` or grep — verified against frozen expected datasets before any claim is written.

# Phase 2 Objective: make Parseltongue the production Rust LSP for coding agents

`v1.9.0` proved the thesis on `tokio-rs/mini-redis`, `knight-bus-graph-walker`, and Parseltongue itself: process-isolated `rustc` THIR/MIR persisted into an indexed DuckDB file beats tree-sitter code graphs by an order of magnitude on exact calls and hidden Rust control flow. Phase 2 (`d02-phase-20261207`) turns that proven engine into an everyday, always-truthful, agent-ready Rust LSP that holds up on large, messy, mid-edit systems workspaces.

**Positioning:** `rust-analyzer` is the Rust LSP for humans. Parseltongue is the Rust LSP for coding agents. Its differentiation is deeper compiler-grounded simulation of Rust control flow (`?`, move-aware `Drop`, panic-unwind cleanup, live lock guards across calls and `.await`, `dyn Trait` unsizing, proc-macros, and `#[cfg]` builds) than tree-sitter code-graph tools.

**Who this is for:** Rust systems programmers running coding agents (Claude Code, Codex, Cursor, Devin) on infrastructure codebases — query engines, storage engines, networking stacks, async runtimes, and OS components. Human-facing GUI viewers and non-Rust languages are explicitly out of scope.

**Engineering constraint:** keep the external-binaries-first architecture (`rustc` + `rust-analyzer` + DuckDB only; no `rustc_private` linking, no custom SQL name resolver, no new database engines). Always assume the workspace may be broken mid-edit: clean crates must never lose compiler truth when a sibling crate fails to compile, and missing Level 2 facts on broken bodies must stay explicitly typed as `unavailable`.

**Explicitly not doing in Phase 2:** Diff-related workflows (`pr-diff` / multi-snapshot diff engines) are out of scope — Phase 2 focuses on a simple, fast, repeatedly-queried CLI that coding agents converse with directly. Level 3 general dataflow (field-write vs. `&mut` read-only slices, Polonius slicing, taint flow) also remains deferred until Phase 2's Level 1 + Level 2 agent loop is rock solid on large multi-crate workspaces.

**Locked D02 scope:** Wire the external `rust-analyzer` broken-codebase overlay (`D02-01`) and non-destructive snapshot preservation (`D02-00b`) into `parseltongue index`, and prove the compiled CLI binary end-to-end on broken Rust workspaces (syntax/typo, type error, borrowck error, and mixed clean+broken targets). Executable specification: [`a03-d02-broken-overlay-executable-specs.md`](a03-d02-broken-overlay-executable-specs.md).

**Test of success:** a coding agent working on an unfamiliar, multi-crate systems Rust repo (including while a crate is mid-edit and failing to compile) uses Parseltongue to answer cross-crate impact, error-propagation, and lock-guard questions with zero wrong-target hallucinations and measurably fewer missed control-flow bugs than `codebase-memory-mcp` or grep — verified against frozen expected datasets before any claim is written.

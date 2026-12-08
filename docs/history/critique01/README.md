# Critique 01 · Parseltongue as a Rust navigation companion

This folder holds the assessments, comparisons and proposals written on 2026-12-04 while testing Parseltongue against Codebase Memory MCP 0.12.1 and against the Rust compiler. Each document judges the product from outside. The documents that govern the graph producer stay in [graph-producer](../graph-producer/).

## The findings in one page

Start with [Parseltongue Versus Codebase Memory](parseltongue-versus-codebase-memory.md) for the illustrated thread synthesis: what tied on `itoa`, why each tool won a different `scopeguard` question, and the one edit that could distinguish them next.

1. **Codebase Memory won the constructor lookup on `scopeguard` 1.2.0.** It linked `guard`, `guard_on_success` and `guard_on_unwind` to `ScopeGuard::with_strategy`. Parseltongue recorded the three call expressions and returned `MissingTarget`.
2. **Parseltongue won the destructor audit on the same crate.** It returned four call sites under `ScopeGuard::drop` with exact byte ranges, two of them unresolved with a typed reason. Codebase Memory's method trace returned zero callees.
3. **No overall Rust accuracy winner and no latency winner has been established.** Both results come from one crate, and no timing was measured.
4. **Parseltongue missed the constructor because of a resolver rule.** Member lookup needs a fully resolved impl self type and skips generic inherent impls. The parser captured everything needed.
5. **The frozen `itoa` dataset has no known wrong row. Its coverage is narrow.** It has one inherent impl, plain `impl Buffer`, so a resolver can match every row and still fail on `impl<T, F, S> ScopeGuard<T, F, S>`.
6. **`rustc` already knew the answers.** It named `with_strategy` at all three missed sites, and `Strategy::should_run` and `FnOnce::call_once` inside the destructor.
7. **Proposed direction.** Use `rustc` as the authority for compilable Rust and make Parseltongue the durable, queryable store of those facts with source spans and typed uncertainty.

## Documents

| Read this | To learn |
|---|---|
| [Who Resolves Rust Calls?](who-resolves-rust-calls.md) | Which parser each product borrows, who links a call to its definition, and when Parseltongue actually invokes rustc. |
| [truthful-codebase-navigation-assessment.md](truthful-codebase-navigation-assessment.md) | What is built, what the evidence supports, and what a 10–20M-line operating system demands. Includes milestones and experiments. |
| [parseltongue-vs-codebase-memory-demo.md](parseltongue-vs-codebase-memory-demo.md) | The 30-second demo pitch on the `scopeguard` destructor, the terminal commands, and how to pick a smaller demo crate. |
| [rust-graph-implementation-comparison.md](rust-graph-implementation-comparison.md) | How the two tools parse, resolve, persist and query Rust, with the stored edges behind each result. |
| [codebase-memory-index-limits.md](codebase-memory-index-limits.md) | Why MCP's full self-index stopped, what its fast index can answer, and why memory use and Rust accuracy need separate tests. |
| [why-the-generic-constructor-was-missed.md](why-the-generic-constructor-was-missed.md) | The exact resolver rule that produced `MissingTarget` and the design change that removes it. |
| [evaluation-lessons-from-the-itoa-dataset.md](evaluation-lessons-from-the-itoa-dataset.md) | Whether the target dataset was wrong, a plain-English explanation, and how to design the next benchmark. |
| [compiler-grounded-graph-direction.md](compiler-grounded-graph-direction.md) | What `rustc` reports for `itoa` and `scopeguard`, Fixture 1 and Fixture 2, and how to build the graph from compiler facts. |
| [part-01-agent-lsp-direction.md](part-01-agent-lsp-direction.md) | Forward direction: Agent LSP meta-pattern, exact library audit, `rust-analyzer` vs. `rustc` trade-offs, and 5 differentiated product ideas. |
| [part-02-user-segment-and-journey.md](part-02-user-segment-and-journey.md) | Living doc: ICP, flagship reference repos (`datafusion`, `arrow-rs`, `wasmtime`, `tokio`), 3 Rust infra verticals, beachhead, and user journey. |
| [rust-navigation-coverage-backlog.md](rust-navigation-coverage-backlog.md) | The ranked P0–P2 feature backlog with an acceptance test for each capability. |

## Where related material lives

| Material | Location |
|---|---|
| Ranked proposals from this critique | [rust-navigation-coverage-backlog.md](rust-navigation-coverage-backlog.md) |
| Decided and deferred graph-producer work | [BACKLOG-deferred-work-open-decisions.md](../graph-producer/BACKLOG-deferred-work-open-decisions.md) |
| Runnable fixtures and their guides | [test-fixtures](../../../test-fixtures/README.md) |
| Undecided product proposals from before this critique | [roadmap-2026](../../roadmap-2026/) |

The backlog proposals here have not been copied into the graph-producer backlog. That file records decisions for the pinned `itoa` phase.

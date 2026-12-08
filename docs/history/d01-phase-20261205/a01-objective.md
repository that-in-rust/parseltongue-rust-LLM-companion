# Objective: accurate navigation for Rust systems programmers

Help someone maintaining a Rust infrastructure product navigate a ten-million-line codebase: start from a proposed change and find the contracts, implementations, and source locations that matter for the build they ship. Ten million lines is a design target, not a measured capability.

**Who this is for:** Rust systems programmers only: people who build or maintain query engines such as [Apache DataFusion](https://datafusion.apache.org/), storage engines, networking stacks, runtimes, or operating-system components. A coding agent can act on their behalf. The distinction is the work, not the employer: changing how a database engine releases memory is in scope; writing a Rust CRUD application that uses the database is not. Ordinary business application development is out of scope.

**Engineering constraint:** do not reimplement Rust semantics that `rustc` already computes. For a supported build, capture compiler facts during indexing and serve them without recompiling per query. Keep the source location, build configuration, and basis for each answer. Answers about unbuilt edits must be labelled separately; an unknown runtime target is not a missing static fact we should invent.

## Core definitions

- **Level 1 — Structure ("What is connected to what?"):** Exact semantic links across a Rust workspace for a given build configuration — concrete call targets, generic and trait implementation identity (`Wrapper<u8>` vs. `Wrapper<u16>`), declarative and proc-macro generated items with editable token origins, project-defined `Deref` chains, `#[cfg]` and feature availability, and cross-crate re-exports.
- **Level 2 — Control flow ("What actually runs, including invisible operations Rust inserts?"):** Execution paths that do not appear literally in source text — implicit `?` error conversions (`Try::branch` → `FromResidual` → `From`), `Drop` and panic-unwind cleanup, lock guards or values live across `.await` suspension points, and closed-world `dyn Trait` unsizing / vtable sites. *(Level 3 general dataflow/program slicing is explicitly out of scope for now.)*
- **Pre-indexed and durable:** Semantic facts from `rust-analyzer` and `rustc` are extracted at index time and persisted to disk, keyed by build configuration (`rev`, `target`, `features`) and evidence provenance (`current`, `prior-build`, or `unavailable`). Queries read the stored graph without booting an IDE language server or triggering compilation.
- **Directly traceable by agents:** Every answer is structured for autonomous coding agents rather than human cursor clicks — stable entity identities carried across queries, exact source file paths and byte ranges, single-call forward and multi-hop reverse traversal across crates, cross-build comparisons, and explicit typed uncertainty (`unresolved_reason`) whenever static analysis cannot prove a target.

**Test of success:** can a systems programmer make a more accurate cross-crate change, or reach the same verified decision faster, than with Codebase Memory MCP or rust-analyzer plus source search? Compare on unseen changes. Measure missed dependencies and confidently wrong answers alongside time; measure scale separately.


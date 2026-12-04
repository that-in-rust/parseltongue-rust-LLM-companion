# Which implementation is better for navigating Rust?

**Codebase Memory MCP won the constructor lookup. Parseltongue won the destructor audit. No overall Rust accuracy winner and no latency winner has been established.** Codebase Memory followed a common associated-function call that Parseltongue missed. Parseltongue put each destructor call under the right method and gave the agent a source location even when it couldn’t identify the target. Both results come from questions a developer can check by reading a single library.

An earlier draft of this document chose Codebase Memory for general Rust navigation. One crate and an unmeasured query path do not support a general ranking, so that verdict was withdrawn.

## The same Rust code, two different decisions

I compared Codebase Memory MCP 0.12.1 with Parseltongue at `cea98cedc` on `scopeguard` 1.2.0, pinned to `bb988222`. I checked the callee queries against the library source and inspected Codebase Memory’s persisted SQLite edges to explain its empty destructor trace. This is a case study on one crate. A general ranking for Rust resolution accuracy would need an independently checked set of call sites across crates.

| Developer’s question | Codebase Memory MCP | Parseltongue |
|---|---|---|
| Where do `guard`, `guard_on_success`, and `guard_on_unwind` delegate? | Linked all three calls to `ScopeGuard::with_strategy`. Each stored edge identified its resolution strategy as `lsp_ufcs` with confidence 0.93. | Recorded all three `ScopeGuard::with_strategy(v, dropfn)` expressions. Each had a null target and the reason `MissingTarget`. |
| What does `ScopeGuard::drop` call? | An outbound trace on the exact method returned zero callees. Source search could still locate the closure invocation inside the method. | Returned four call sites. Two separate byte ranges identified calls to `std::ptr::read`. Two more identified `S::should_run()` and `dropfn(value)`, both with null targets and the reason `TraitSolverNeeded`. |

For the first question, Codebase Memory takes the agent straight to the constructor body. For the second, the two unresolved calls are precisely what a reviewer needs to inspect. One asks the strategy whether cleanup should run. The next invokes the caller’s closure if the answer is yes. [Constructors](https://github.com/bluss/scopeguard/blob/bb988222848d39b0b9037b29da3a3a1eb05ebf4b/src/lib.rs#L372-L393) · [Unwind constructor](https://github.com/bluss/scopeguard/blob/bb988222848d39b0b9037b29da3a3a1eb05ebf4b/src/lib.rs#L422-L430) · [Destructor](https://github.com/bluss/scopeguard/blob/bb988222848d39b0b9037b29da3a3a1eb05ebf4b/src/lib.rs#L465-L477)

## Why the destructor trace was empty

Codebase Memory stored two `CALLS` edges at the relevant lines. Both originated from the **file node**. A caller asking for edges out of the **method node** therefore missed both.

| Site | Target stored by Codebase Memory | What the source establishes |
|---|---|---|
| Line 474, `S::should_run()` | `Always::should_run`, by suffix match, confidence 0.21, four candidates | `S: Strategy`. The concrete guard can use `Always`, `OnSuccess`, `OnUnwind`, or another implementation. The generic destructor does not establish `Always`. |
| Line 475, `dropfn(value)` | The struct field `ScopeGuard::dropfn`, by unique name, confidence 0.75 | Line 473 reads the stored closure into a local binding. Line 475 calls that value. The field records where the closure was stored but does not identify the closure body. |

An agent needs two facts to follow a call reliably: which function contains it and which target the source supports. A confidence score on the target cannot fix a wrong enclosing function. Parseltongue preserved the enclosing method at both sites and gave the agent the expressions to inspect next. [Strategy implementations](https://github.com/bluss/scopeguard/blob/bb988222848d39b0b9037b29da3a3a1eb05ebf4b/src/lib.rs#L229-L250) · [Field declaration](https://github.com/bluss/scopeguard/blob/bb988222848d39b0b9037b29da3a3a1eb05ebf4b/src/lib.rs#L304-L313) · [Local binding and invocation](https://github.com/bluss/scopeguard/blob/bb988222848d39b0b9037b29da3a3a1eb05ebf4b/src/lib.rs#L470-L477)

## What the implementation choices explain

**Rust analysis.** Codebase Memory parses Rust with Tree-sitter, then runs its own type-aware resolver written in C. Its “Hybrid LSP” runs inside its binary. Parseltongue directly uses rust-analyzer’s parser and syntax crates, then runs its own call resolver over persisted namespace facts and source. Choosing rust-analyzer’s parser does not supply its full trait solver. The constructor and destructor results show why it pays to evaluate the edges each implementation actually returns. [Codebase Memory’s two passes](https://github.com/DeusData/codebase-memory-mcp/blob/809b60f7d2a05dfe37e08e0aaaecc489ea7dfb3d/README.md#L1115-L1142) · [Parseltongue parser dependencies](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/cea98cedce51959e158eddab700fae5c3aaf8332/crates/parseltongue-syntax-span-extractor/Cargo.toml#L8-L13) · [Call resolver](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/cea98cedce51959e158eddab700fae5c3aaf8332/crates/parseltongue-syntax-span-extractor/src/original-call-resolution-records.rs#L61-L89)

**Persistence.** Codebase Memory stores nodes and edges in a local SQLite database under `~/.cache/codebase-memory-mcp/` that survives restarts. Its saved `scopeguard` database, opened read-only from a separate process, held 75 nodes and 182 edges, 15 of them `CALLS`. `guard → with_strategy` was on disk and `ScopeGuard::drop` had zero outgoing rows. [Storage docs](https://github.com/DeusData/codebase-memory-mcp/blob/809b60f7d2a05dfe37e08e0aaaecc489ea7dfb3d/README.md#L404-L411)

**Repeated queries at scale.** Both tools persist their graph. Codebase Memory can build a bounded in-memory index of incoming and outgoing edges, reuse it across requests for the same database version, and fall back to SQLite. Parseltongue publishes to Turso and exports a portable DuckDB dataset. Its current CLI reads and sorts every node and edge before answering even a one-symbol query. For an agent making many small queries over a 10–20 million-line checkout, Codebase Memory’s read design looks stronger on inspection. That is a prediction from reading both code paths. No head-to-head latency has been measured at any scale. [Codebase Memory traversal](https://github.com/DeusData/codebase-memory-mcp/blob/809b60f7d2a05dfe37e08e0aaaecc489ea7dfb3d/src/store/graph_mem.h#L2-L29) · [Parseltongue dataset reader](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/cea98cedce51959e158eddab700fae5c3aaf8332/crates/parseltongue-graph-query-commands/src/duckdb-dataset-row-reader.rs#L56-L80)

## The claim I’d demo

“Before we edit this destructor, show me where it decides whether cleanup runs. Parseltongue points to the strategy check and the closure invocation. It can show both sites even though the concrete strategy and closure depend on the caller.”

Then open lines 473–475. A viewer can verify the answer in three lines of Rust.

# High IQ 01 — Rust Navigation Is Not Compilation

**My verdict: yes to Rust-only, yes to using compiler knowledge, no to rebuilding a compiler as the product.** I think your intuition is that Rust has already done much of the work needed to disambiguate a large codebase. An engineer shouldn't have to redo that work by hand every time they follow a call. That's a good bet. The leap I wouldn't make is “if we replicate what rustc knows, we'll be the best.” Our competitors can use those same tools. The advantage has to show up in the engineer's next decision.

## Product: ten million lines is the constraint, not the job

The question I'd build around is: **“If I change this Rust interface, which implementations must I update, which callers must I inspect, and why?”** Those are deliberately different lists. A required trait method with a changed signature can oblige an implementer to edit code. A caller worth inspecting need not break. Mixing the two leaves the engineer to do the analysis we promised to do for them. Returning the right three source locations with the reason for each is worth more than returning thirty plausible matches.

Pure-Rust repositories are a sensible first boundary: don't spend the first release explaining C or assembly. But “pure Rust” doesn't mean “one answer for every build.” Specify the checkout, target and enabled features. If we don't know which implementation a caller supplies, show the contract and say what evidence would narrow it. Don't turn a possible path into a claim about what ran. The [compiler fixture](compiler-grounded-graph-direction.md#what-the-compiler-reported) illustrates the distinction.

## Differentiation: `scopeguard` shows both what to fix and what to keep

| What the programmer asked | What actually happened | My judgment |
|---|---|---|
| Where do the three guard constructors delegate? | Codebase Memory MCP 0.12.1 found `ScopeGuard::with_strategy` from all three. We recorded the calls but missed the destination. | Fix this. It earns **parity**, not differentiation. |
| What must I preserve when I change cleanup? | We showed four sites under `ScopeGuard::drop`, including the policy check and callback invocation. MCP's trace from the method returned none; its source search could still find the code. | Keep this. A reviewer can inspect the two decisive lines without our inventing a particular callback. |

The two outcomes come from [the same pinned comparison](rust-graph-implementation-comparison.md#the-same-rust-code-two-different-decisions). The second result is a real navigation win, not proof that an agent makes better changes overall. And the [two constructors named `new`](parseltongue-versus-codebase-memory.md#the-four-day-bet-same-name-different-definition) are a useful warning: MCP merged them, but plain rust-analyzer distinguished them in our local probe. A competitor's bug can expose a test we need without exposing a product only we can build.

## Technology and architecture: borrow the answer; own its usefulness

What we copied matters. We link rust-analyzer's **parser and syntax** libraries and adapted some **declarative macro** code. We did not inherit its full name and type analysis. Our own resolver still decides most of what the agent sees on the call path. Fixture 2 uses rustc to check answers; reading its results is not a production integration. See [the manifests and code paths](who-resolves-rust-calls.md).

I would give the four repositories four different roles, rather than treat them as four sources of code to copy:

| Repository | What I would take from it |
|---|---|
| **rust-analyzer** | Live answers while an engineer edits. Try its existing definition/reference interface before embedding internal crates. Reach for its `hir` semantic interface only when a specific query needs facts the simpler interface cannot provide.[1] |
| **rustc** | Independent answers for a specific build. Start as a test oracle. If a valuable question still needs compiler-only evidence, collect that fact during a pinned build via `rustc_driver` callbacks. Isolate the adapter: compiler internals are unstable.[2] |
| **Codebase Memory MCP** | A working alternative to beat fairly. Keep its wins in our tests. If it already answers a question correctly and quickly, don't call our equivalent answer a differentiator. |
| **Parseltongue** | Own the part the programmer uses: connect facts across crates, point to source, record which build supports a conclusion, and withdraw that conclusion when an edit invalidates it. Serve a local question without compiling or loading the whole graph. The [current reader](../../crates/parseltongue-graph-query-commands/src/duckdb-dataset-row-reader.rs#L56-L79) still loads and sorts all nodes and edges. |

One architecture test matters more to me than the initial choice of crates: **if a new caller appears in a different crate while the original function stays byte-for-byte identical, will we retract “this function has only one caller”?** Correctly answering yesterday's query is not enough. And if some workspace members weren't indexed, the honest answer was never “only one”; it was “one found in this scope.”

## How I'd decide whether the strategy deserves investment

Before tuning further, select a real cross-crate trait change that was not used to design the mapper. Freeze the expected implementers, relevant callers, and one plausible but wrong same-name match. Give the same agent the same source and time using Parseltongue, Codebase Memory, and `rg` plus rust-analyzer. Judge the edit and the cited lines: what did it miss, what did it assert wrongly, and how long did it take to verify the decision? If plain rust-analyzer plus a short script does just as well, don't build a platform around that task. Separately test latency and freshness at ten million lines; a small correctness win cannot establish scale.

For the later backlog, my filter would be: **record a programmer's blocked decision, the observed answer, the answer they needed, and a test that can prove us wrong.** Decide which crate to reuse *after* that. My recommendation is to pursue the idea, but define “best” as getting Rust systems programmers to the right change with fewer wrong turns, not as reproducing the largest fraction of a compiler.

## Sources

[1] https://rust-analyzer.github.io/book/contributing/architecture.html
[2] https://rustc-dev-guide.rust-lang.org/rustc-driver/intro.html

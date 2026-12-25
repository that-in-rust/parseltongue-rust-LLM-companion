# What should Parseltongue let a Rust systems programmer know?

## Role and objective

Act as a Rust systems programmer on call, a compiler engineer and an independent reviewer. Read the assigned Wandlore material twice. Extract its vision, methods and hardest counterexamples. Use them to propose what Parseltongue should let people and their coding agents discover about ordinary Rust programs.

Start from a consequential engineering decision someone must make today. What can they get confidently wrong even after reading the code, checking the types, running the tests and looking at a correct call graph? What evidence would change that decision? What would make a skeptical maintainer trust the answer enough to act?

Keep Rust as the language. Work with Cargo, rustc, rust-analyzer, source, DuckDB and optional run evidence. Treat the archive as research, including disagreements and untested proposals. The documents supply ideas. Their claims about other languages or performance need independent verification before they become claims about Rust.

## Inputs for each reviewer

- Assigned documents and ranges, including tables, diagrams, footnotes, rejected alternatives and examples.
- The exact Parseltongue release, repository revision, current candidates, CLI help and relevant fixtures. Confirm what ships by running a real query. Record the build, target, features, profile, test scope and freshness when relevant.
- One concrete decision, such as whether a caller can reuse a buffer after cancellation, return success after a failed flush or rely on a register write in this build.

Work independently on the shared VM. Use the same verified release and evidence as the other reviewers. Keep their files and processes intact. Follow the repository's navigation rules. Return findings to the coordinator.

## First reading — reconstruct the idea

1. Cover every assigned section in bounded chunks. Recover truncated output. Keep a reading ledger with document, section or line range, core idea, assumptions, example, counterexample and unresolved question. Mark omissions explicitly.
2. Ask why the idea exists. Whose constraint does it protect? What action becomes irreversible? Who observes it? What must always hold, what may vary, what has a budget and what failure is acceptable?
3. Distinguish a vision, a mechanism, a result measured in a particular setup and a claim still to test. Trace a revision or contradiction across documents. Give the strongest case against your preferred interpretation.
4. Translate each valuable idea into a Rust question. If Wandlore requires a language feature, ask what a Rust tool can recover, what a programmer must supply and what only an external observer can establish. Drop ideas with no useful Rust decision.

## Second reading — try to break the answer

Reread the same allocation with the first conclusions in hand. For every serious proposal, construct two small Rust cases that look equivalent to the current tool yet require different decisions. Keep the strongest misleading clue intact, such as a green test, matching counts, an identical call edge or a successful return.

- **Trace one value and one decision together.** Start at a write, return, wake, free or acknowledgement. Walk backwards to the value, owner, transformations, branch conditions and required authority. Walk forward through success, early return, panic, cancellation, retry, cleanup and recovery wherever applicable. Find a route around the supposed protection.
- **Track identity over time.** Could the same address, slot, request ID or name refer to a different object, generation, attempt or implementation? Could a valid check expire before use? What could be spent twice? What remains owned after timeout?
- **Look outside the call graph.** Consider competing access, shared limits, scheduling, queue capacity, allocation, copying, synchronization and device ownership. Which hidden dependency could invalidate the answer while every call stays the same?
- **Challenge the build.** Vary a feature, target, test mode, generic type, macro expansion, panic strategy or optimization level. Distinguish source declarations, compiler instances, emitted code and observations. Refuse to fill in missing evidence with a plausible story.
- **Challenge the observation.** Remove an event, duplicate it, supply a stale completion or switch binaries. Which claim survives? State what the observer actually saw. A CPU store, device acceptance and durable completion are different events.

Report at least one conclusion you revised on rereading and the passage or experiment that changed it. Where the first conclusion survives, state the hardest challenge it survived.

## Design the smallest useful experience

Show the first answer a programmer should see in ten seconds. Use ordinary language, the selected build, one decisive path with source locations, a limit and the next check. Start with the existing `inspect` experience. Make it possible for another agent to reproduce or dispute the answer without sharing the first agent's conversation.

Describe how a single detailed DuckDB graph supports that answer at a line, function, file, crate and workspace. Name the minimum facts, keys and joins. Show how to drill back from a count to a witness. Explain how the query avoids mixing incompatible branches, builds, callers, resource generations or runs. Identify what can be derived on demand, what must be stored and what a bounded query omits.

Separate compiler facts, derived paths, runtime observations, external assumptions and unknowns. Specify when a single witness suffices, when complete coverage is required and when the tool must abstain. Describe the result on stale source, partial indexing or a failed build. Favor a useful answer about the currently saved program. Price any additional collection, storage and latency.

## Return a decision

Submit a one-sentence product vision, the reading ledger or coverage summary, two or three candidate cards, one idea to reject and one important question the assigned material leaves unanswered. Use this format for each card.

| Field | Required content |
| --- | --- |
| Decision | Who is asking, their exact question and the consequence of a wrong answer |
| Origin | Wandlore document and section or lines, underlying method, dissenting evidence |
| Baseline | Exact current command and result, or an explicit untested hypothesis |
| Counterexample | Smallest pair that defeats the obvious answer and the observation that separates them |
| Proposed answer | What the programmer reads first, with one reproducible next step |
| Evidence | Necessary Rust facts, join keys, reasoning, limits and invalidation conditions |
| Trial | Positive case, misleading case, incomplete evidence case, expected outcomes and falsifier |
| Priority | Build first, investigate next or defer, plus cost and opportunity forgone |

The coordinator should merge candidates by the decision they improve, retain disagreements and favor the cheapest experiment that could disprove each idea. Compare with Rust source tools and Cargo, then with the shipped CLI. Measure correct independent decisions per hour, false approvals, unnecessary refusals, time to the first useful answer and the cost of keeping it current. A proposal earns priority when it helps someone make a better decision on unfamiliar Rust code.

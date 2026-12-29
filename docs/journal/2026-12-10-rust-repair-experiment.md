# I graded the Rust patches, not Parseltongue’s contribution

Field journal, 10 December 2026. Evidence checked at 14:02 UTC. This is a checkpoint from a private macOS arm64 run, not a final result or an official SWE-bench score.

I wanted to know whether an agent that already has Codebase Memory (CBM) fixes more Rust bugs when it also has Parseltongue. I verified three pairs of passing patches. In all three pairs, neither agent queried either graph. The patches earned those passes. The experiment did not establish whether following the Parseltongue operating guide improves a repair.

## What I actually ran

I selected all 43 Rust issues in seven repositories from SWE-bench Multilingual. For each issue, the two conditions started from the same pinned source and public issue. B could search and edit source and query CBM. C had the same options plus two Parseltongue actions: look up compiler edges by symbol substring, or inspect the schema. Both got the same model identifier and a repair budget of 18 actions or 300 seconds, after an initial source search.

The restriction that mattered: neither agent could run Cargo or a visible test during repair. C could not select features, ask an arbitrary SQL question, or re-index its edit. The graph described the original source. I had made a way to collect comparable patches, but not a way for the agent to practice the workflow I wanted to evaluate. I also reported that all issues had been *read* before there were finished patches. A read, a submitted patch and a graded repair are three different milestones.

## Why the patch grades still mean something

After submission, a separate grader applied each saved patch to the pinned base and ran the benchmark’s named tests. Before scoring either patch, it required the unchanged code and a docs-only edit to fail the expected regression tests, and the reference fix to pass them. Tests expected to stay green also had to pass. Missing or ambiguous test output was not a pass. I matched the graded patch hashes to the submissions and checked the agents’ graph-action records.

| Issue | What the native grader verified | Outcome |
|---|---|---|
| ripgrep #2209 | `regression::r2208` failed on unchanged and docs-only code; it passed on the reference and on both submitted patches. | Both passed; no graph calls. |
| Tokio #6752 | Both patches passed the one regression test and all 32 tests expected to stay green. | Both passed; no graph calls. |
| Ruff #15626 | The first grader never reached a test: it lacked a pinned Git dependency. An offline replay supplied the dependencies without changing either patch. Unchanged and docs-only each failed the two regressions and passed the other 34 tests; the reference and both patches passed all 36. | Both passed on replay; no graph calls. |

Two counts answer different questions. The **primary grader** reproduced its controls on 12 of 43 issues and could not validate them on 31. At this checkpoint, **paired patch results**, counting the Ruff replay once, were: 3 both passed, 3 ungradable, 37 not yet graded. An earlier one-issue ripgrep rehearsal is not a fourth result. These are named-test outcomes, not full-suite guarantees. The raw run records are private; this document reports what I checked, not a publicly replayable leaderboard submission.

## What I would change

1. **Keep visible tests and hidden grading separate.** Give both agents the same Cargo toolchain, source access, visible tests and budget. Let both reproduce the symptom and test their edits. Withhold the benchmark test patch, the reference fix, and the other agent’s work. Hiding the answer does not require disabling the repair loop.
2. **Test the operating guide, not a substitute interface.** Give C the actual CLI and guide, including feature selection and the ability to re-index an edit. Before the first edit ask: *What fact about this build could change what I edit or test?* If source or a focused test already answers the question, skip the graph. If not, record the question, checkout, target/features, query, result and what changed. An attempted query that fails is different from a tool never used.
3. **Validate the grader before comparing repair rates.** Use the target grading environment and check the base, wrong patch and reference controls first. If a dependency or platform blocks a control, preserve that failure. If the environment is repaired, replay the same saved patches and report the replay separately. Never count “could not grade” as “neither agent fixed it.”
4. **Separate optional use from demonstrated capability.** Keep all issues and all non-use in a fair repair comparison; report wins unique to either setup as well as ties. In a separate, deliberately targeted test, ask a question whose answer can be checked independently. In the [pager fixture](../fixtures/pager/src/main.rs), CBM found both candidate callees of `alert`; rustc evidence selected `log_only` for default and `page` for `live`. Running the two builds printed `LOG ONLY` and `PAGE`. That demonstrates a useful compiler query, not an extra real-world bug fixed.

## Prompt for another LLM reviewing this experiment

> Review the experimental design, not the product pitch. Which claim is supported by the patch tests, which by the pager example, and which remains untested? Propose the smallest follow-up that could show an advantage **or a disadvantage** over CBM alone. Specify what each agent can do, what the grader must hide, how to verify actual tool use, and how to report ungradable issues. Do not infer why an agent skipped a tool from an empty call log.

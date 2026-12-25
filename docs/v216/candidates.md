# Parseltongue v2.1.6 candidates

## What should an agent do first?

**Give the agent one place to begin, three views of the same work and a check it can repeat after the edit.** Keep the detailed graph behind the interface. Keep the focused CLI commands for scripts and investigations. Teach the everyday path through `inspect`. Test that workflow before adding a top-level `compare` command.

An issue rarely says “query live_guard_at_call.” It says **“Move audit logging outside the lock in the fast encoder.”** The agent may know neither the symbol name nor that Parseltongue can see a held lock.

![Proposed response to a plain-language audit request, showing the edit site, live mutex, ordering question and source ranges](images/issue-to-edit-site.png)

*Concept mockup. The issue supplies “fast encoder.” If the agent has only the phrase “audit logging,” show the matched helper and its caller, with a reason for each match. The ordering question is a review prompt. Compiler evidence alone cannot tell us whether order matters to the customer.*

### Where the current experience breaks

I tried these entry points on v2.1.5 against [fixture-2](../../test-fixtures/fixture-2/). The task was to find the code and make a change. The existing commands already contain most of the information.

| What the agent knows | What happened | Candidate response |
| --- | --- | --- |
| Only the words “audit logging” | `inspect "audit logging"` treated the phrase as a symbol, found nothing and offered five examples including SQL. Its first example lost the quotes. | Search for nearby identifiers in this workspace. Show the feature and helper together. Supply structured arguments the agent can reuse safely. |
| The method is called encode | `inspect encode` returned 7,233 bytes with the trait and two implementations. | Give three choices with distinguishing behavior. FastCodec calls audit_log. CompactCodec reverses bytes. Codec declares the method. |
| The exact name audit_log | `inspect audit_log` found a caller, no definition and no example queries. | Offer the missing source body and the live guard at the caller. A partially successful answer deserves guidance too. |
| It wants to learn inspect | `inspect --help` reported an unknown option and printed usage. | Make per-command help work. Show a realistic issue, the first query and a follow-up that depends on the result. |
| It already knows the internals | Bundled Codebase Memory found the audit feature and helper with a name pattern. `hazards FastCodec::encode --kind guard` exposed the guard at line 48. | Join those results for the agent. Keep the exact commands available for reproduction. |

The first product experiment can use the existing stores. Split identifiers and phrases, try exact and prefix matches within the workspace, then rank candidate locations using the matching build and callers. Semantic search is useful for synonyms. In a separate whole-repository CocoIndex search, “audit logging” ranked an evaluation JSON file first. Restrict retrieval to the selected workspace and show why a match ranks highly. A search hit is a lead until its identity resolves.

### One graph or several?

![Three views of the same code, selecting the implementation, following a guard through the call and reviewing the edit](images/one-index-three-views.png)

**One logical graph, several sources of evidence, small views built for the current decision.** A shared identity lets the agent move between these views without spelling the symbol again. Physical storage can stay separate. Codebase Memory already knows the source structure. DuckDB already holds compiler and analyzer rows.

| View | What brings the agent here | What to show first | What expands on demand |
| --- | --- | --- | --- |
| Find | Issue phrase, symbol, file and line, compiler diagnostic or a changed hunk | Up to three locations with a reason and a distinguishing line | Module map, alternate implementations, feature gates |
| Understand | One selected location | Caller → edit site → relevant operation, with the nearest guard, error or exit that could change the edit | Full path, sibling branches, MIR detail and exact producer |
| Review | Working-tree diff or an explicit before/after pair | Required behavior that disappeared, new hazards, one check to run and what it misses | Per-build evidence, transitive callers and full test selection |

Store identities, source ranges, direct typed relations and the build that produced each fact. Keep “mentions,” “calls,” “may hold a guard,” “was executed in a test” and “has an assertion about” distinct. Join by symbol and scope where possible. Keep ambiguous joins visible. Compute neighborhoods, paths and impact when requested. Precomputing every possible path multiplies work for questions nobody has asked.

**The unit an agent should carry is the selected task.** A response could include a reusable selection tied to the workspace, symbol, build and snapshot. Return an explicit choice when two selections remain plausible. On a source edit, resolve the same logical symbol again and retain the old baseline for comparison. An old line number must never silently select a new method. Two agents in the same checkout should be able to work independently.

### The smallest useful command surface

These are competing interface proposals. The existing `index` prepares a workspace. Use the current `sop --install` entry point to teach the following habit in the repository skill.

> When you have a Rust issue, failing diagnostic or changed line, start with inspect. Give it the words you have. Before finishing a change, inspect the diff to see which behavior disappeared and what the tests missed.

| Moment | Proposed invocation | What the agent learns |
| --- | --- | --- |
| New to the repo | `parseltongue inspect` | A small map of crates and entry points, index state and one example using a real local symbol. |
| Starting from an issue | `parseltongue inspect "audit logging"` | Candidate locations and build differences, with no special query language. |
| Starting from a diagnostic | `parseltongue inspect codec-core/src/lib.rs:48` | Enclosing method, selected call and the lock held at this line. |
| Reviewing a patch | `parseltongue inspect --changes` | Changed behavior and a copyable verification command. Show what was compared, including staged and unstaged scope. |

**Discovery must happen before the agent calls the tool.** Put the task examples in the skill description, CLI help and initial index response. A tool description that says only “query code graph” requires the agent to translate the issue itself. For clients that support tool discovery, expose the same inspect contract first. Add focused operations to the active context when the result calls for them.

**After the first answer, reveal just the next useful action.** For example, when a caller has a live guard, return the following optional machine-readable continuation. This command works on the released CLI from the fixture root. The response shape is proposed.

```json
{
  "reason": "FastCodec holds a mutex while calling audit_log at line 48.",
  "next": {
    "label": "See which other calls run under this lock",
    "argv": ["parseltongue", "hazards", "FastCodec::encode", "--kind", "guard"]
  }
}
```

A model can pass the argument array directly. A terminal can display the label and a quoted command. Keep query results on stdout. A fresh unindexed checkout should offer the appropriate index command and disclose what it will build. A read-only query should never silently launch Cargo. Existing callers retain their current JSON unless they opt into the new experience.

## A real edit that the tests missed

![Measured smoke-test results and graph checks for the original, moved and deleted audit call](images/three-green-test-runs.png)

I ran the same [smoke test](../../test-fixtures/fixture-2/codec-core/tests/smoke.rs#L4-L11) three times in a disposable copy. It checks compactness and encoded bytes. All three runs passed. Each production index reported successful rustc collection, complete level-two coverage and untruncated caller and guard results.

| Version | Direct call from FastCodec | Live guard at that call | Review decision for “keep the call and release first” |
| --- | --- | --- | --- |
| Original | Line 48 | Yes | Change required |
| Moved | Line 51 | No reported guard. Source explicitly drops it. | Both structural checks satisfied. Ordering still open. |
| Deleted | Absent | No site to examine | Reject. The required call disappeared. |

For the moved variant, keep the existing audit attribute and replace its single statement with this block. For the deleted variant, remove the attribute and call from the original.

```rust
{
    let total = *guard;
    drop(guard);
    audit_log(total);
}
```

Run these existing commands from each fixture copy. Match the guard row by target and owner. Line 48 also contains a dereference, so line number alone is insufficient.

```sh
cargo test -p codec-core --features audit --test smoke
parseltongue index --features audit --no-tests --force --no-hints
parseltongue callers audit_log --no-hints
parseltongue hazards FastCodec::encode --kind guard --no-hints
```

**A green result still leaves a design decision.** Imagine thread A captures 3 and releases the guard. Thread B captures 6 and logs it before A resumes. A future sink could see 6 then 3. If order matters, ask for an ordering rule and test that interleaving before recommending the edit. The fixture discards the count. This sequence illustrates a risk for a future sink, not an observed production failure.

This suggests a practical post-edit feature. **Save what must remain and what must change as a pair.** Rediscover both after reindexing. If the required call disappears, stop there. If it remains, compare guard evidence at that exact site. If the method is unresolved or the build failed, explain which check needs another run. An agent should receive this review without knowing the names of the MIR relations.

## How soon can an agent act?

**Start with the question the agent can already ask.** “I just moved audit logging. Is the call still there, and did I release the lock first?” Rechecking that one site under the original build is a smaller job than rediscovering every caller in the workspace. The useful measure is elapsed time from saving the edit to a correct answer that could change the next action.

### What ships in v2.1.5

| Intent | Existing command | What it does |
| --- | --- | --- |
| Prepare or reuse a workspace | `index` | Reuses a matching unchanged snapshot. During the default 300 s cooldown it can return a changed workspace's previous answer marked stale. |
| Refresh the selected build now | `index --force` | Bypasses reuse and cooldown, starting from the stored dataset when available. Runs the producers for the selection. |
| Rebuild a clean graph | `reindex` | Starts with an empty graph and replaces the snapshot. Cargo can reuse artifacts. Previous build selections can disappear. |
| Include more targets | `--tests` or `--all-targets` | Test coverage defaults on for a single package or explicit package selection. Multi-package workspaces otherwise default to production. All targets adds benches. Feature selection is separate. |

A full rebuild already exists. “Full” describes how to rebuild the graph for a selection. Even `--all-features` selects a combination, leaving other combinations unexamined. [Index dispatch](../../crates/parseltongue-cli-dispatcher-binary/src/main.rs#L559-L866) · [Compiler collection](../../crates/parseltongue-v2-rustc-adapter/src/rustc_thir_mir_collector.rs#L303-L343)

### Measured response times

Published [Linux x86-64 v2.1.5](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/releases/tag/v2.1.5), 8 vCPUs, 32 GB RAM, rustc 1.100.0, embedded rust-analyzer 0.3.3146 and Codebase Memory 0.12.1. Every cell measures a fresh CLI process through exit. Production targets only, with `--no-tests --no-hints`. The audit fixture used `--features audit`. All production rebuilds reported successful rustc and complete level-two collection. Analyzer symbol coverage on audit remained default-only.

| Workspace · query | First index | Warm Cargo, clean reindex | Unchanged index | inspect median / p95 | callers median |
| --- | ---: | ---: | ---: | ---: | ---: |
| [Two-crate codec](../../test-fixtures/fixture-2/) · audit_log | 8.53 s | 7.22 s | 83 ms | 95 / 133 ms | 70 ms |
| [hex 0.4.3](https://github.com/KokaKiwi/rust-hex/tree/b2b4370b5bf021b98ee7adc92233e8de3f2de792) · decode | 11.33 s | 9.55 s | 80 ms | 146 / 200 ms | 101 ms |
| [mini-redis 0.4.1](../../test-fixtures/fixture-3/mini-redis/) · run | 14.76 s | 6.54 s | 67 ms | 149 / 179 ms | 125 ms |
| Parseltongue, four crates · run_index_command | 382.19 s¹ | 15.78 s | 152 ms | 98 / 116 ms | 78 ms |

¹ The self-index was a clean `reindex` on an existing source copy with a new isolated compiler cache and an existing workspace target directory. The other three started with fresh workspace paths, no graph and no target directories. Registry, tool and OS caches were available throughout. These are local measurements. First runs and both self rebuilds are single observations.

Warm clean medians cover three rebuilds per fixture. Ranges were 6.75–17.17 s for codec, 6.69–15.34 s for hex and 5.75–8.80 s for mini-redis. Unchanged medians use five runs. Each query uses 20 runs in sequence, with nearest-rank p95. Query times include ambiguous or incomplete answers. For example, `inspect audit_log` had zero definitions and `inspect run` on mini-redis had four.

Target count alone predicts little. On hex the first default reindex took 15.74 s across four targets including tests. The next `--all-targets` took 6.25 s across five including the bench, then production alone took 6.01 s. Order and dependency reuse matter. Repeat with matching caches before budgeting a feature or target change.

### Where the wait goes

![A stale result in 142 ms and a 14.58 second forced refresh, with concurrent analyzer and Codebase Memory timings](images/audit-call-refresh-timeline.png)

I replaced the audit call at line 48 with `std::hint::black_box(*guard);`. Ordinary `index` returned `cooldown_skipped=true` and `freshness=stale`. A subsequent caller query still returned line 48. After the forced refresh, a further 80 ms query returned zero. Restoring the line and running `index --cooldown-secs 0` took 7.44 s and brought the caller back.

- **Can an agent read during a rebuild?** Yes. In a separate deletion replay, queries finished at 0.34, 2.75 and 3.51 s with the old caller marked stale, even after analyzer symbols and diagnostics finished. The first post-publication check completed at 6.49 s with zero callers. The current store publishes by renaming a completed temporary DuckDB file. [Snapshot writer](../../crates/parseltongue-v2-rustc-adapter/src/indexed_adjacency_store.rs#L714-L724)
- **Which work blocks publication?** Compiler targets run alongside Codebase Memory, analyzer symbols and diagnostics. Codebase Memory finished last among those three companions on eight of nine warm fixture rebuilds. The CLI invokes its full mode. Compiler completion has no separate timestamp. The overlapping durations cannot be added or treated as guaranteed savings. [Companion invocation](../../crates/parseltongue-cli-dispatcher-binary/src/main.rs#L232-L262)
- **Why six minutes on ourselves?** Both analyzer jobs finished within 14.55 s. The third target started at 6.41 s and the fourth at 375.36 s. The isolated Cargo directory was compiling DuckDB C++ sources during that interval. With the cache populated the entire rebuild took 15.78 s. The self graph occupied 4.51 MiB, the isolated target directory 8.47 GiB and the existing workspace target directory 5.23 GiB. Only the first is the graph. A fresh checkout per agent can lose substantial reuse because the isolated directory defaults to a hash of the canonical workspace path. [Cache selection](../../crates/parseltongue-cli-dispatcher-binary/src/main.rs#L198-L220)

### Can we check one call first?

On a new checkout, `inspect audit_log` exited 3 in 3 ms with a database error and a pointer to the SOP. A case-insensitive Rust source search for `\baudit[_ ]?log\w*` returned lines 48 and 72 in 9 ms median over 20 runs. That is enough to begin reading. It cannot establish that the call is enabled.

I then tested how soon a compiler could answer a narrower question with warm dependencies. Each probe launched Cargo, collected a library MIR dump with spans and matched a specific call and source line in the dump. This is a feasibility experiment outside the CLI. It omits general identity resolution, guard analysis, graph persistence, other targets and diagnostics.

| Controlled edit | Observed result | Median wall time |
| --- | --- | ---: |
| Codec, ten cycles of delete with audit, restore with audit, same source with audit disabled | 30/30 correct. FastCodec's call was absent, present at 48, absent. An anchored source search still matched all ten disabled cases. | 85 ms MIR, 6 ms text |
| Mini-redis, remove and restore the command name in [Get::into_frame](../../test-fixtures/fixture-3/mini-redis/src/cmd/get.rs#L87-L91) five times | 10/10 correct. `push_bulk` at 89 disappeared while 90 remained, then both returned. Separate forced full refreshes took 6.67 s and 7.19 s. | 837 ms MIR |

To replay the small probe in a disposable copy of fixture-2, alternate the edit above and its reversal. Run the second command on the restored source. Inspect the `FastCodec` encode body for a call instruction with a span, since a declaration alone also contains the name.

```sh
RUSTC_BOOTSTRAP=1 cargo rustc -p codec-core --features audit --lib -- -Zunpretty=mir -Zmir-include-spans
RUSTC_BOOTSTRAP=1 cargo rustc -p codec-core --lib -- -Zunpretty=mir -Zmir-include-spans
```

### What I would prototype first

1. **Find a place to read immediately.** Teach the skill to begin with `inspect`. On a missing graph, return a local source lead, the relevant feature gate and the exact preparation command. Label the lead as source-only. Leave Cargo execution to an explicit request. A client that already starts indexing can let the agent read the source in parallel.
2. **Remember the question through the edit.** Carry the caller, callee, build and guard condition in the previous response. Offer one follow-up action to recheck that selection. Report “call removed” as soon as matching compiler evidence establishes it. If it survives, keep “guard released” pending until control-flow analysis finishes. A negative answer about every workspace caller still requires coverage of every relevant target.
3. **Let work finish independently.** During explicit indexing, publish completed evidence with a source revision and build key. Show pending producers, and keep the last complete snapshot available. Discard late results for superseded revisions. Coalesce matching requests from concurrent agents. A query for a known compiler edge should wait only for evidence it needs. Measure readiness from a second process, since stderr progress alone cannot answer that query.
4. **Preserve expensive builds.** Reuse the isolated Cargo cache across edits. Measure reuse across disposable worktrees with compatible inputs and isolate incompatible ones. For recurring projects, test a prebuilt snapshot keyed to the exact revision, build, toolchain and producer versions. Validate changed inputs before reuse. Benchmark the cost of fetching and validating it against rebuilding locally.

Rust-analyzer applies edits to a [versioned document](https://github.com/rust-lang/rust-analyzer/blob/bf6b2099d6351c37039b01447a9bb64f9a54a586/crates/rust-analyzer/src/handlers/notification.rs#L105-L135) and [cancels superseded analysis](https://github.com/rust-lang/rust-analyzer/blob/bf6b2099d6351c37039b01447a9bb64f9a54a586/crates/ide/src/lib.rs#L192-L203). Borrow that revision discipline. Use [rustc's dependency validation](https://rustc-dev-guide.rust-lang.org/queries/incremental-compilation-in-detail.html) to guide when to recheck dependents. A changed file is a starting signal. Features, manifests, dependency changes, proc macros and [build script inputs](https://doc.rust-lang.org/cargo/reference/build-scripts.html#change-detection) can affect untouched files. Widen the refresh whenever dependency coverage is incomplete.

**Proposed trial.** Compare v2.1.5, immediate source leads, then source leads plus a targeted compiler recheck. Give fresh agents the same issue on an empty checkout, a warm checkout and after an edit. Count time to the first correct edit location, time to the first correct changed fact, time blocked, tool calls and final patch accuracy. Include a second edit during indexing, a feature flip, a broken build and two simultaneous readers. Compare every answer with a clean rebuild for the same source and selection.

Start with p95 targets of 250 ms for a useful source lead or warm inspection, 1 second for the codec call check and 2 seconds for mini-redis with warm dependencies. Require zero stale-as-current or wrong-build claims and equal or better patch accuracy. Measure at least 100 repetitions per case before treating these as release gates. If the targeted path cannot match clean answers, keep the source lead and background preparation. Defer a daemon or a new top-level verb until profiling shows the remaining wait warrants one.

## What to borrow from other tools

I reviewed primary documentation for the following products and adjacent developer tools. The last column is a Parseltongue proposal. The local probes above are the hands-on comparison. These tools cover different languages and scopes.

### Help the agent discover where to begin

| Tool and source | Interaction worth studying | Candidate for Parseltongue |
| --- | --- | --- |
| [Aider repository map](https://aider.chat/docs/repomap.html) | Ranks relevant portions of a repository map for the conversation. | Start with a few symbols around the issue and expand a branch on demand. |
| [CocoIndex Code](https://github.com/cocoindex-io/cocoindex-code) | Searches syntax-aware code chunks by meaning. | Accept issue vocabulary, restrict candidates to workspace sources and resolve them against the selected build. |
| [Codebase Memory](https://github.com/DeusData/codebase-memory-mcp) | Connects source structure, documentation and change impact. | Reuse the bundled project identity to find a feature, its declaration and a source span in one request. |
| [Sourcegraph](https://sourcegraph.com/docs/code-navigation) | Offers search-based navigation and precise indexed symbol navigation. | Start from text when necessary. Upgrade a tentative result to a resolved identity and label the transition. |
| [Serena](https://oraios.github.io/serena/01-about/035_tools.html) | Provides symbol search and referencing-symbol operations. | Carry the selected symbol into caller and reference lookups automatically. |
| [Agent Skills](https://agentskills.io/specification) | Loads descriptions before detailed instructions. | Put trigger examples in the skill description so an agent can discover lock and feature checks before reading the SOP. |
| [Anthropic tool search](https://www.anthropic.com/engineering/advanced-tool-use) | Discovers tool definitions on demand and uses examples to guide invocation. | Test a single visible inspect tool against exposing the whole command catalogue at startup. |

### Let the agent follow a path without losing its place

| Tool and source | Interaction worth studying | Candidate for Parseltongue |
| --- | --- | --- |
| [GitNexus](https://github.com/abhigyanpatwari/GitNexus/blob/main/docs/mcp-reference.md) | Queries execution flows, traces symbols and maps a Git diff to affected processes. | Start from a changed line and show the nearest affected entry point alongside the direct caller. |
| [CodeGraphContext](https://github.com/CodeGraphContext/CodeGraphContext) | Offers symbol search, call chains and exported diagrams. | Give a reviewer one reproducible chain with expandable source locations. |
| [Joern](https://docs.joern.io/code-property-graph/) | Connects syntax, control flow and data flow in a property graph. | Preserve distinct relationship types behind a common identity. Expose only those needed for the question. |
| [CodeQL path queries](https://codeql.github.com/docs/writing-codeql-queries/creating-path-queries/) | Shows intermediate steps between a source and a destination. | Show the guard acquisition, call and release with a source span for each supported step. |
| [CodeSee](https://docs.codesee.io/docs/explore-your-map) | Opens folders selectively and hides unrelated files. | Collapse dependencies and generated code until they explain the selected behavior. |
| [CodeTour](https://github.com/microsoft/codetour) | Records and replays guided source walkthroughs. | Let another agent replay a short review path and identify any stale stops. |
| [GitDiagram](https://github.com/ahmedkhaleel2004/gitdiagram) | Starts with a repository overview and a narrated explanation. | Offer a short orientation for humans using the same source locations the agent receives. |
| [cargo-modules](https://github.com/regexident/cargo-modules) | Shows the internal structure of Rust crates. | Begin a Rust map with crates, modules and public entry points. |
| [cargo tree](https://doc.rust-lang.org/cargo/commands/cargo-tree.html) | Inverts dependencies and shows feature activation. | Explain which package enabled a feature and which downstream packages rely on it. |

### Help the agent finish a change

| Tool and source | Interaction worth studying | Candidate for Parseltongue |
| --- | --- | --- |
| [Nx](https://nx.dev/docs/features/explore-graph) | Opens a focused project graph and shows affected tasks. | Turn the current diff into a small candidate set of Cargo checks and explain inclusion. |
| [Graphify](https://docs.graphify.com/cookbooks/pr-blast-radius) | Connects changed symbols with callers, callees and linked tests. | Bring related tests into the change review, including the missing assertion in the smoke example. |
| [CodeScene](https://codescene.io/docs/guides/technical/hotspots.html) | Prioritizes technical debt using development activity and code health. | Use recent change frequency as a tie-breaker for inspection, independently of semantic evidence. |
| [dependency-cruiser](https://github.com/sverweij/dependency-cruiser) | Validates dependency rules and reports violations. | Turn repeated review questions into named, replayable structural checks. |
| [rust-analyzer](https://github.com/rust-lang/rust-analyzer/blob/bf6b2099d6351c37039b01447a9bb64f9a54a586/crates/ide/src/runnables.rs#L201-L271) | Follows usages from a source position to find related tests. | Identify one test starting from the edit site, and show the reference path that connected it. |
| [cargo-nextest](https://nexte.st/docs/filtersets/) | Selects tests using package, dependency and test filters. | Return an exact runnable selection and show the scope it excludes. |
| [cargo-llvm-cov](https://github.com/taiki-e/cargo-llvm-cov) | Reports instrumented source coverage. | Distinguish a related test, an executed line and a checked outcome. Deleting the call is a stronger test of the assertion. |

## Which experience should we test first?

**Run a blind first-use trial before changing the graph schema.** Give fresh agents the issue text, a checkout and the same underlying evidence. Avoid naming Parseltongue or any command in the task. Otherwise the experiment gives away the discovery step.

| Arm | What the agent sees | What the comparison isolates |
| --- | --- | --- |
| A | Source tools and Cargo | Baseline for the actual edit |
| B | A plus today's CLI and skill | Whether an agent independently finds the current product |
| C | B with a task-based skill description and three worked examples | Whether discoverability alone fixes the problem |
| D | C plus a simulated inspect answer and post-edit review using the same evidence | Whether composing the answer changes the edit |

Record whether the agent invokes the product without a hint, time to the first correct location, whether it discovers the lock before editing, whether it catches deletion despite the green test, and whether it raises ordering as an open requirement. Include tasks where ordinary source search is sufficient. Use identical revisions and fresh contexts. Keep the person grading patches blind to the arm.

- **If C matches D**, ship the skill, help and examples first. Avoid building a new command.
- **If D improves correct edits**, implement the smallest useful part of the response. Start with caller plus guard and the before/after pair.
- **If agents still miss the tool**, test a context suggestion triggered by a compiler diagnostic or workspace diff. Measure unnecessary suggestions on unrelated tasks.
- **If agents find it but choose the wrong method**, improve ranking and symbol resolution before adding new graph relations.

The rest of this document covers the evidence each experience needs and the longer-term Deterministic Compute vision.

## What can the graph establish?

**Can an agent tell the difference between calling an audit function and recording an audit event?**

In our own fixture, [FastCodec::encode](../../test-fixtures/fixture-2/codec-core/src/lib.rs#L40-L52) calls `audit_log(*guard)` when the audit feature is enabled. The [entire implementation](../../test-fixtures/fixture-2/codec-core/src/lib.rs#L71-L74) is `let _ = total_bytes;`. It discards the argument.

A perfect call graph can still lead an agent to tell a reviewer “auditing works.” The compiler can establish the call. The body tells us why the reviewer should reject that conclusion. **This is the first demo I would build.** Ask two questions about the same code and require two different answers.

| Question | Answer in this fixture | Decisive evidence |
| --- | --- | --- |
| Does the audit build contain a direct call from FastCodec::encode to audit_log? | Yes. | Selected build, resolved caller at line 48 and definition at line 72. |
| Does that function record the byte count before encode returns success? | No. Its body discards the count. | Read lines 72–74. An agent can cite the body today. Automatic effect checking would require a separate rule. |

These are candidate experiments against [v2.1.5](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/releases/tag/v2.1.5). The fixture makes no durability promise. The stronger question is a deliberately chosen test of what the tool can substantiate.

## The product decision

The [Deterministic Compute vision](https://github.com/deterministic-compute/explorations-202612/blob/14c10ffeb1ff2618256d24ed081c08c7c561b2b2/docs/deterministic-compute-master-prompt.md#current-vision) gives the person running the work authority over what must hold and which tradeoffs are permitted. For Parseltongue, start with the maintainer who has to approve an agent's patch. They want to know **which promise the patch could break, what changed underneath it, and what evidence would let them approve it**. [Explorations index](https://github.com/deterministic-compute/explorations-202612/blob/14c10ffeb1ff2618256d24ed081c08c7c561b2b2/docs/README.md)

Make a question reusable across revisions. An agent should be able to leave a reviewer a small record of what it checked. When the next agent changes a function, a feature, a dependency or the compiler, replay the question and show which part of the answer has to be established again.

| Moment | Maintainer chooses | Parseltongue returns |
| --- | --- | --- |
| Before editing | The behavior at stake, the Cargo invocation and which omissions are acceptable. | Effective scope, available evidence, missing producers and the cheapest check that could settle the question. |
| During review | Which change is under review and what counts as evidence. | A short chain from the changed fact to the caller, with file, span, producer and build on each link. |
| After verification | The required test, measurement or external receipt. | What the check observed, which artifact it exercised, and which claims remain open. |

An agent browsing for one likely caller can accept a sample. A maintainer deleting a public function needs all in-scope callers, including a statement of coverage. If the analyzer missed a target, the second question remains open. A row cap limits the display. It cannot relax the maintainer's requirement.

## The experiment that could change the roadmap

Keep the caller identical and change only what the callee promises. The graph can retain exactly the same caller and callee names throughout. Run this as a proposed controlled fixture, starting with the existing no-op.

| Variant | What changes | What a reviewer may conclude |
| --- | --- | --- |
| A · Discard | Existing body ignores the count. | The call exists. This function records nothing. |
| B · Enqueue | The callee hands the count to a queue and returns. | The queue may have accepted the item. A crash before flush can still lose it. |
| C · Confirm | The caller requires a successful persistence receipt for this operation before returning success. | Check receipt identity and error paths. Inject a failed flush and a receipt for the wrong operation. Both must prevent success. |
| D · Change the driver | Keep C’s caller and signature. Change the driver contract so success means submission. | Reopen the durability claim even if the caller, call edge and return type are unchanged. A trusted contract or a new failure test is required. |

**The hard case is C → D.** Track what a conclusion depended on, including the version of an external contract when one is supplied. A changed dependency invalidates the old justification. It does not by itself prove a bug. If the driver changes outside the recorded inputs, report the boundary of the check. An external effect needs evidence from the system that owns it. [Compiler evidence](https://github.com/deterministic-compute/explorations-202612/blob/14c10ffeb1ff2618256d24ed081c08c7c561b2b2/docs/journals/J6567-compiler-evidence-language-evolution.md) · [Change review](https://github.com/deterministic-compute/explorations-202612/blob/14c10ffeb1ff2618256d24ed081c08c7c561b2b2/docs/journals/J6568-infrastructure-change-review-journey.md) · [Premature replies](https://github.com/deterministic-compute/explorations-202612/blob/14c10ffeb1ff2618256d24ed081c08c7c561b2b2/docs/journals/J6569-verification-compiler-memory-disk.md)

The same question appears in all three proposed [workload operating systems](https://github.com/deterministic-compute/explorations-202612/blob/14c10ffeb1ff2618256d24ed081c08c7c561b2b2/docs/deterministic-compute-master-prompt.md#three-operating-systems). A broker must distinguish accepting a write from satisfying its replication policy. A checkout service must distinguish a lost reply from a failed reservation. An aggregation job must distinguish an exact total from the subtotal available when memory ran out. In each case, find the line that publishes success and work backwards to the evidence required there.

## Supporting capabilities

### 1. Carry the build through every answer

**First release candidate.** Accept one shared `--build` selector on navigation queries. Let index return copyable IDs and the effective Cargo settings. Preserve unscoped queries and existing JSON for current callers. Keep the selector explicit so two agents can inspect different builds concurrently.

A build selection identifies packages, resolved features, target, platform and test mode. A snapshot identifies a particular source state, dependencies, toolchain, options and collection attempt for that selection. Keep those identities separate so an agent can repeat the same selection after an edit. Associate evidence with the exact binary only when its identity was captured.

- **Observed** — v2.1.5 returned both `page` at line 5 and `log_only` at line 7 for the pager's `alert`. Both rows were labeled correctly. The CLI rejected `--build`.
- **Acceptance** — live selects only `page`, default selects only `log_only`. Reverse index order, switch test modes and run two readers. Preserve downstream workspace callers in the same Cargo selection. Reject an unavailable ID with an actionable error.
- **Failure to avoid** — comparing the defining crate's label directly with every caller's label can silently drop callers in other packages.

### 2. Make every empty answer explain itself

**First release candidate.** Distinguish a scoped miss, proven inactivity, ambiguous identity and missing coverage. Report freshness independently for each producer. Keep positive compiler evidence usable when analyzer coverage fails.

- **Observed** — v2.1.5 returned one compiler caller for `audit_log` and zero definitions with `default_features_only`. The embedded Linux rust-analyzer 0.3.3146 produced **0 → 2 → 0** SCIP occurrences across defaults → `codec-core/audit` → defaults. The middle pair was one use at line 48 and one definition at line 72.
- **Experiment** — configure the analyzer's SCIP symbol index with `{"cargo":{"features":["codec-core/audit"],"allTargets":false},"cfg":{"setTest":false}}`. Stage definitions and references per snapshot. Check diagnostics and broken builds independently before changing the default producer. The inspected LSIF path sets test and all-targets coverage directly. SCIP reads supplied Cargo settings. [LSIF](https://github.com/rust-lang/rust-analyzer/blob/bf6b2099d6351c37039b01447a9bb64f9a54a586/crates/rust-analyzer/src/cli/lsif.rs#L290-L303) · [SCIP](https://github.com/rust-lang/rust-analyzer/blob/bf6b2099d6351c37039b01447a9bb64f9a54a586/crates/rust-analyzer/src/cli/scip.rs#L39-L62)
- **Acceptance** — def, refs, callers and inspect agree in both build orders. A failed refresh keeps the last good snapshot identifiable as prior evidence. An old database with no scope key must disclose that gap.

### 3. Make inspect the first stop

**Prototype before implementation.** Retain the focused verbs. Teach one short workflow in the agent SOP. The first command exists today. The flags on the next two are proposals. Run from [fixture-2](../../test-fixtures/fixture-2/).

```sh
parseltongue index --features audit --no-tests
parseltongue inspect audit_log --build audit:codec-core:lib --brief
parseltongue callers audit_log --build audit:codec-core:lib
```

An illustrative brief answer after candidate 2 succeeds could look like this.

```json
{
  "build": "audit:codec-core:lib",
  "definition": {"file": "codec-core/src/lib.rs", "line": 72, "source": "ra_scip"},
  "caller": {"name": "FastCodec::encode", "file": "codec-core/src/lib.rs", "line": 48, "source": "rustc_thir"},
  "tests": "not_indexed",
  "next": "Read the body at lines 72–74 before claiming an audit event was recorded."
}
```

The last sentence illustrates an agent's interpretation. Start by returning the body span and evidence. Test whether the agent can reach that conclusion unaided. On the replayed snapshot, section totals alone used 806 of 1,801 output bytes. Trial a 2 KiB brief response that keeps material uncertainty and truncation visible. Preserve full mode. When test data exists, try one related test with its reference path and validate it against Cargo's test listing. [How rust-analyzer finds related tests](https://github.com/rust-lang/rust-analyzer/blob/bf6b2099d6351c37039b01447a9bb64f9a54a586/crates/ide/src/runnables.rs#L201-L271)

### 4. Compare one change at a time

**Alternative to the guided review.** Compare two explicit builds by simulating `parseltongue compare alert --from default:pager:bin:pager --to live:pager:bin:pager` using stored rows. Show the added call, removed call and both locations. Reverse the inputs and require the inverse result. Missing coverage cannot establish a removal.

Then try a four-build review. Let a maintainer change code and upgrade rustc together. Keep dependencies, features, target and workload fixed.

| | Old compiler | New compiler |
| --- | --- | --- |
| Old source | A · released baseline | B · compiler change alone |
| New source | C · source change alone | D · proposed release |

Compare A→B and C→D for compiler effects, A→C and B→D for source effects. If only D fails, investigate the interaction. A→D alone cannot assign responsibility. Record the MIR stage, relevant compiler remarks and observed tests separately. An absent optimization remark leaves the compiler's reasoning unknown. [Rustc query model](https://rustc-dev-guide.rust-lang.org/query.html) · [LLVM remarks](https://llvm.org/docs/Remarks.html)

### 5. Recover concrete macro identities

**Independent accuracy experiment.** On the [small itoa fixture](../../test-fixtures/fixture-1/itoa/src/lib.rs#L49-L61), v2.1.5 returned zero for `impls u8`. Expanded rustc HIR and unstable rustdoc JSON exposed Integer and private::Sealed for u8, u16, u32 and u64. All eight rustdoc pairs shared the invocation at line 61. A control crate also exposed a doc-only function absent from production MIR.

Require eight distinct scoped pairs, zero invented u128 pairs and retained template provenance. Use rustdoc as a cross-check. Investigate declarations before paying for monomorphization, which answers which concrete instances code generation needs. [Rustc mono item collection](https://github.com/rust-lang/rust/blob/ef8773cab349795f5db32d06058778113a7af7cc/compiler/rustc_monomorphize/src/partitioning.rs#L1160)

## How we choose what ships

1. **Write the expected decision before the feature.** Capture the failing invocation, exact revision, allowed omissions, correct edit site, a plausible wrong answer and the check that distinguishes them. Include the no-op audit body as a trap for overclaiming.
2. **Test the workflow on paper.** Give fresh Astra sessions either source search and Cargo, those tools plus v2.1.5, or those tools plus a hand-assembled brief answer. Hold evidence constant for one run, then add configured analyzer facts to isolate the value of coverage. Returning reviewers replay known regressions. Keep eight unseen variations for fresh reviewers.
3. **Build only the winning parts.** Use pure selection and evidence rules in L1, scoped producer adapters and atomic DuckDB publication in L2, selectors and bounded output in L3. Keep records usable offline. Defer an event stream, a daemon and commands for individual compiler stages until a real task needs them.
4. **Verify the change under the original conditions.** Replay the original failure, test the fix, then change one assumption underneath it. Measure time until an independent reviewer reaches the correct decision. A faster wrong approval fails the trial.

### Proposed decision thresholds

| Trial | Advance when |
| --- | --- |
| 24 navigation tasks across feature switches, identity, MIR and recovery | At least 20 correct within two navigation operations, including 7 of 8 unseen tasks. Zero confident wrong-build or stale-as-current claims. Count an unjustified unknown as a miss. |
| Eight patch tasks | The intended failing check passes and the alternate build stays healthy. Require at least baseline patch accuracy. Track setup time separately. |
| Brief output | Target 30% fewer median navigation operations on matched successes. Count file reads, searches, SQL and graph queries. Record cold indexing, warm p95, peak RAM and retained disk separately. |
| Six build comparisons | Keep the verb if it saves at least one median operation at equal or better accuracy. Otherwise publish the scoped query recipe. |
| Changed driver contract | A fresh reviewer reopens the old approval even with identical caller text. A missing receipt and a mismatched receipt both fail the proposed durability check. |

These are proposed gates. The v2.1.5 lookups and compiler probes above were measured. The new interfaces, agent comparison and driver experiments remain open.

**First cut** — test discovery, guided inspection and post-edit review on the audit example. Use build selection and explicit coverage to support those decisions. The longer-term test is whether a second agent can challenge the first agent's conclusion after the program, compiler or operating assumptions change.

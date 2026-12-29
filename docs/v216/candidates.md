# Parseltongue v2.1.6 candidates

[Servo workflows](#how-would-a-servo-programmer-use-this) · [Code graph command survey](#code-graph-command-survey) · [Five Rust decisions](#five-rust-decisions-in-pictures) · [Proposed priorities](#which-changes-earn-a-place-in-v216)

## Five Rust decisions in pictures

**What can I safely do next?** A Rust programmer may need to retry a write, reuse a buffer or trust a success response. The five Wandlore reviews suggest giving the programmer one path through the current build, the specific value on that path and a way to challenge the answer.

The diagrams below combine the [review prompt](wandlore-rust-review-prompt.md), five independent reviews of 50 files and follow-up Rust experiments. The experiments ran separately from Parseltongue. The proposed `inspect` experience would put their evidence together.

~~~text
                  parseltongue inspect <function>
                                |
                     Which saved build?
                                |
            +-------------------+-------------------+
            |                   |                   |
      Cargo + rustc       rust-analyzer       optional test run
      calls, branches     names, spans        artifact, event,
      and operands        and references      input and result
            |                   |                   |
            +-------------------+-------------------+
                                |
                   one queryable DuckDB graph
                 /              |              \
        where a value     which branches    what a matching
        came from         let it through    run observed
                 \              |              /
                  +-------------+-------------+
                                |
                  one short answer with lines
                  one limit and one next check
~~~

v2.1.5 already stores compiler calls, selected MIR hazards, symbols, references and build metadata. The proposed additions include field-level value flow, branch outcomes, matched calls and returns, and optional observations tied to a particular artifact. The programmer starts with the same command throughout.

### Agent 0 — Where did my rejected batch go?

~~~text
 pending [7,8] --mem::take--> batch [7,8]   pending []
                                  |
                            offer rejected
                             /          \
            restore pending              move to quarantine
                  |                              |
           return Rejected                return Rejected
                  |                              |
         next offer [7,8]                  next offer []
~~~

We ran both functions with a sink that rejected the first offer and accepted the second. Their v2.1.5 rows had the same six direct call targets and the same kinds and counts of try, drop and cleanup edges. **The destination field decided whether retry found the records.** Show the move on the error path and the field the next attempt reads. Only the caller's policy can tell us whether quarantine was intended. [Agent 0 · Rust idioms and intent, 19 files](agent-0-rust-idioms.md)

### Agent 1 — Did the right operation finish?

~~~text
  Pending request  (slot 1, generation 1)
  Late completion  (slot 1, generation 0)
                         |
                 same slot? yes
                   /          \
          slot_only            checked
              |                    |
              |            same generation? no
              v                    v
       publish ready          skip publish
       WRONG REQUEST

  After 256 reuses of an 8-bit counter:
  old (1,0) == current (1,0)  -->  even both checks pass
~~~

Both functions call the same helper. Follow both operands of each comparison through the branch to the write. The counterexample asks how long a late completion can survive. For DMA, ask separately when the device stops accessing the buffer. [Agent 1 · Memory and control, LR-0012 and LR-0012A](agent-1-memory-control.md)

### Agent 2 — Did we write what we returned?

~~~text
  send([42]) --> 42 <= 100 --> 42 << 2 = 168
                                   |
             +---------------------+---------------------+
             |                     |                     |
          default               simulate           changed operand
          write 168             skip write         write 168 ^ 1
             |                     |                     |
          Some(168)             Some(168)             Some(168)
             |                     |                     |
  host       168                unchanged                169
~~~

The same assertion on the return value passes in all three cases. Inspect the actual write argument, the feature selection and the observer. A device response remains an independent question. Coverage also needs identities. In Agent 2's SQL control, duplicating line 8 concealed missing line 13 while the reported count stayed eight. [Agent 2 · Compiler and build trust, 13 files](agent-2-compiler-trust.md)

### Agent 3 — Can the system still make progress?

~~~text
  Five pages. Submit up to three per turn. Ready two turns later.

  turn 1       turn 2       turn 3                 turn 4
  3 in use --> 5 in use --> 3 ready                5 ready
                            pool full? yes ------> pool full? yes --+
                            return                 return           |
                                                   ^                |
                                                   +----------------+
                                only collector keeps getting skipped

  Change the order on turn 3:
  collect 3 ready pages --> 3 free --> submit 3 --> work continues
~~~

We ran a deterministic Rust model for 12 turns with continuous demand. Checking capacity first collected **0** pages. Collecting first reclaimed **25**. Reducing the delay to one turn restored progress even with the original order. The next reviewer needs the assumptions, particularly whether another collector can run. This model measures a schedule, never production throughput. [Agent 3 · Developer journeys and handoff, 10 files](agent-3-developer-journeys.md)

### Agent 4 — Can I retry the whole write?

~~~text
                 write_all("ABCD")
                   /            \
            accepted ""       accepted "AB"
                   |                |
               TimedOut         TimedOut
                   |                |
           retry "ABCD"        retry "ABCD"
                   |                |
                "ABCD"           "ABABCD"
                                  ^^ duplicate prefix
~~~

The caller sees the same error after different amounts of progress. Show where that distinction disappeared. For an asynchronous write, the worker could still finish after timeout. A reviewer needs to know which attempt owns the buffer, which byte ranges the sink confirmed and who can reconcile an uncertain result. [Agent 4 · Runtime and failure paths, 6 files](agent-4-runtime-failures.md)

### Where the reviews disagree

Agent 0 wants to know whether copying a small view would release a large frame. Agent 1 would defer memory accounting until observations are available. We tested the question with two eight-byte ranges backed by `Arc<Vec<u8>>`. Weak references let us check which payloads lost their last strong owner after the views were dropped.

~~~text
  visible       backing payloads                 released on drop

   8 + 8  ----> [ one 4 MiB frame ]                   4 MiB
   8 + 8  ----> [ one 4 MiB frame ] <--- reader       0 MiB
   8 + 8  ----> [ 4 MiB ] [ 4 MiB ]                   8 MiB
~~~

All three exposed 16 bytes. These are payload lengths in a controlled model. Allocator overhead and process RSS were outside the measurement. Show which view can retain which owner first. Quote releasable bytes only with a consistent checkpoint and evidence about other owners.

### Which candidates should go first?

| Priority | Candidate and decision | What would disprove its value |
| --- | --- | --- |
| First | Pin the selected build and freshness. Let `inspect` explain one branch, the value it guards and one write across a direct call. Start with the register and reused-slot examples. | Reviewers using the same source spans and v2.1.5 answer unfamiliar variants just as accurately and quickly. |
| Next | Follow what survives `?`, rejection and cancellation. Connect the exact field, writer or handle to its next use. Show where the path becomes unknown. | The answer treats an intentional quarantine as data loss, or a dropped handle as confirmed cancellation. |
| Next experiment | Attach one controlled run and its missing checks. Let another reviewer replay the counterexample without chat. Compare expected site identities against observed identities. | A duplicated site hides an omission, or a different executable at the same path inherits the previous result. |
| Later | Explain shared memory, wake-ups and progress using explicit assumptions about owners, capacity and scheduling. | A second reader or collector changes the outcome and the answer stays the same. |

Keep the Rust source authoritative. Defer a general simulator, permanent tracing, automatic edit comparisons and separate commands for every view. The candidate to test first is a short explanation assembled by hand. A second reviewer should predict the result of changing one condition before running the test.

## What lets this write happen?

**Start with `parseltongue inspect <function>`. Let a Rust systems programmer follow one value to a write, see which checks let it through and find a case where those checks fall short.** An agent should be able to explain the current build in a few lines. A reviewer should be able to challenge each line using the underlying DuckDB rows.

### Can an old completion mark a new request ready?

A driver reuses numbered slots. Each use gets a generation number. A late completion arrives for slot 1, generation 0. The pending request is slot 1, generation 1. Can that completion set the pending request's flag?

Here is the proposed first answer to `inspect slot_only` in a small Rust example.

~~~text
Yes, if the caller supplies that old completion.  default:completion:lib
src/lib.rs:11    slot 1 == 1 passes. Generation is ignored.
src/lib.rs:12    publish receives the pending flag.
src/driver.rs:2  *ready becomes true.
Next check       Can the caller deliver a completion after slot reuse?
~~~

**Measured on v2.1.5.** In a disposable `#![no_std]` library, `callers publish` found both caller sites. Each has one direct edge to the same helper in another file. We read the field comparisons and branch destinations in rustc MIR separately. The helper does one thing, `*ready = true`. A host harness initialized each flag to false, called each function on all 16 ordered pairs of tickets with both fields in {0, 1}, then checked the flag against equality of both fields.

| Function and condition for calling `publish` | Site | Ready | Ready for a mismatched ticket | Matching ticket missed |
| --- | --- | ---: | ---: | ---: |
| `slot_only` · slots equal | src/lib.rs:12 | 8/16 | 4 | 0 |
| `checked` · slots equal and generations equal | src/lib.rs:18 | 4/16 | 0 | 0 |

**The passing check still has a limit.** Both fields are `u8`. In a second run we saved the original completion, advanced the pending generation with `wrapping_add(1)` on every reuse of the same slot and called `checked` each time. The stale completion passed twice, at reuses **256 and 512**. The test deliberately kept the completion alive. To judge a driver we need its actual lifetime and reuse rules, including reset behavior. A comparison establishes equality at the branch. Whether the ticket still identifies one operation depends on the protocol. See LR-0012, OQ-LR12-186 and the eight systems questions, lines 1255–1268.

**Proposed first trial.** Reproduce the table from a path through the caller and callee. Invert the generation comparison, add an early exit, then hide the callee behind an unresolved function pointer. Require the path to change with the branch and stop at the unresolved call. Fail the trial if the answer infers a store from a name, combines mutually exclusive branches or declares reuse safe from equality alone.

### What can a run add?

In a second Linux host experiment, `send` in a `no_std` library took the first byte of a packet. Empty packets and values above 100 returned `None`. Otherwise it shifted the byte left by two and returned that value. The default build also wrote it with `core::ptr::write_volatile`. The `simulate` feature removed the write. For input 42 both builds returned 168.

| Selected library build | v2.1.5 direct write call in DuckDB | Successful returns | Watched changes from the sentinel |
| --- | --- | ---: | ---: |
| Default | src/lib.rs:12 | 101/257 | 101 |
| simulate | Absent in this function | 101/257 | 0 |

The harness tried every byte and an empty packet, resetting a host `u32` to `u32::MAX` before each call. GDB watched the stand-in register. Every possible write changed the sentinel in this fixture. A value-change watch can miss repeated equal stores in general. Return values agreed for all 257 cases. The experiment manually associated runs with their build variants. Device acceptance would require separate evidence from the device.

**Agent 2 proposed a harder control.** Keep the write, change only its operand from `scaled` to `scaled ^ 1`. We compiled both variants with rustc 1.100.0 on x86-64 Linux and read the stand-in after each call. All 257 returns still agreed. All 101 accepted inputs produced **different register values**. Input 42 returned 168 and stored 169 in the changed variant. Knowing the site executed would still leave us one fact short. Follow the actual argument at the store and compare it with the value returned on that same path.

**Proposed observation rule.** Preserve two independent answers. Was the site present in the selected build? What did this particular run observe? Attach events only when the artifact, site mapping and run agree. Show “possible, unseen in this run” only with adequate observation coverage. An incomplete trace, ambiguous mapping or mismatched binary leaves the observation unknown. A contradictory event at a supposedly absent site should reopen the mapping. Persist run evidence separately so it cannot silently change the static answer.

### What does a timeout leave behind?

**Agent 4 suggested testing a partial write.** We implemented an in-memory `std::io::Write` sink that accepts a fixed prefix, then returns `ErrorKind::TimedOut` on the next write. We called `write_all(b"ABCD")`, restored capacity and retried the entire message on the same sink.

| Bytes accepted before error | First `write_all` result | Bytes after successful retry |
| --- | --- | --- |
| 0 | TimedOut | `ABCD` |
| 2 | TimedOut | `ABABCD` |

The second result contains a duplicate prefix. The failing low-level `write` accepted zero bytes in each case. Progress came from an earlier successful `write` within the same `write_all`. A useful answer would mark the point where the caller lost the progress count and ask what the sink can confirm before retry. The host test measured bytes in memory. Persistence, network delivery and resistance to duplicate requests each need their own evidence. [Rust Write contract](https://doc.rust-lang.org/std/io/trait.Write.html#method.write_all)

### How should one DuckDB graph answer at several scales?

| Scope | Proposed question | Evidence to follow |
| --- | --- | --- |
| Line | What can reach this store? | Destination place, reaching definitions, transformations and branch outcomes |
| Function | Where can the operation fail or be skipped? | Normal return, residual, cleanup and abort paths under the selected panic strategy |
| File | Who reads or writes this state? | Group by resolved place and owner, retain unresolved aliases and a source span for each site |
| Across files | Whose flag does the helper set? | Match the call site, argument and parameter, dereference and return to the same caller |
| Workspace | Which entry points can publish without a generation check? | Group distinct sites by entry point and target, drill into a witness and list unexamined targets |

Store direct facts. Derive bounded paths when asked. A proposed key starts with the snapshot, Cargo build unit, body or concrete instance and MIR stage, then block and statement or terminator. Give assignments a destination, operands and projections such as a field or dereference. Preserve the branch value on each successor and the call site on argument, return and unwind links. Record the collector, span and certainty of each step. A line number alone cannot disambiguate two calls or a macro expansion.

One compatible path with a concrete input can refute “this never happens.” An exhaustive claim needs coverage of every relevant alternative, including definitions lost to aliasing, indirect calls and unsupported code. Report the first gap and the number of omitted alternatives where known. Verify each compact projection by expanding it back to the original sites and comparing with the compiler and fixture oracle. See LR-0012, OQ-LR12-68, 152, 155, 168 and 249.

**Identity test from another domain.** In the measured `twice<T>` fixture, `callers 'twice::<u32>'` returned all eight calls. Only lines 8 and 13 used `u32`. There was one source definition, seven distinct concrete types, seven standalone debug symbols and zero standalone symbols in the optimized binary we examined. Test that a concrete request returns the two sites or explains missing type evidence. Keep source identity, substitutions, monomorphization and surviving machine code separately queryable.

## What should an agent do first?

Teach the everyday path through `inspect`. Keep focused CLI commands for scripts and investigations. The interface experiments below include earlier alternatives. Defer automatic before/after review and a top-level `compare` command until current-build explanations earn their place.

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
| Verify | One behavior the user requires in the current build | Decisive condition, effect, one check to run and what it misses | Per-build evidence, transitive callers and full test selection |

Store identities, source ranges, direct typed relations and the build that produced each fact. Keep “mentions,” “calls,” “may hold a guard,” “was executed in a test” and “has an assertion about” distinct. Join by symbol and scope where possible. Keep ambiguous joins visible. Compute neighborhoods, paths and impact when requested. Precomputing every possible path multiplies work for questions nobody has asked.

**The unit an agent should carry is the selected task.** A response could include a reusable selection tied to the workspace, symbol, build and snapshot. Return an explicit choice when two selections remain plausible. On a source edit, resolve the same logical symbol against the latest saved source. Mark old evidence stale and offer a refresh on request. An old line number must never silently select a new method. Two agents in the same checkout should be able to work independently.

### The smallest useful command surface

These are competing interface proposals. The existing `index` prepares a workspace. Use the current `sop --install` entry point to teach the following habit in the repository skill.

> When you need to understand what a Rust function does or where a value goes, start with `parseltongue inspect <function>`.

| Moment | Proposed invocation | What the agent learns |
| --- | --- | --- |
| New to the repo | `parseltongue inspect` | A small map of crates and entry points, index state and one example using a real local symbol. |
| Starting from an issue | `parseltongue inspect "audit logging"` | Candidate locations and build differences, with no special query language. |
| Starting from a diagnostic | `parseltongue inspect codec-core/src/lib.rs:48` | Enclosing method, selected call and the lock held at this line. |
| Reviewing a patch (deferred) | `parseltongue inspect --changes` | Changed behavior and a copyable verification command. Show what was compared, including staged and unstaged scope. |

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

**Ask two questions of the current build.** Does the required call exist? Is the guard released before that exact call? If the method is unresolved or the build failed, explain which check needs another run. This works from a single current snapshot even if an agent has already edited the code.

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
2. **Recheck the current question on demand.** Resolve the caller, callee and build against saved inputs. Report “call absent in this body” when complete matching compiler evidence establishes it. If present, keep “guard released” pending until control-flow analysis finishes. A negative answer about every workspace caller still requires coverage of every relevant target.
3. **Let work finish independently.** During explicit indexing, publish completed evidence with a source revision and build key. Show pending producers, and keep the last complete snapshot available. Discard late results for superseded revisions. Coalesce matching requests from concurrent agents. A query for a known compiler edge should wait only for evidence it needs. Measure readiness from a second process, since stderr progress alone cannot answer that query.
4. **Preserve expensive builds.** Reuse the isolated Cargo cache across edits. Measure reuse across disposable worktrees with compatible inputs and isolate incompatible ones. For recurring projects, test a prebuilt snapshot keyed to the exact revision, build, toolchain and producer versions. Validate changed inputs before reuse. Benchmark the cost of fetching and validating it against rebuilding locally.

Rust-analyzer applies edits to a [versioned document](https://github.com/rust-lang/rust-analyzer/blob/bf6b2099d6351c37039b01447a9bb64f9a54a586/crates/rust-analyzer/src/handlers/notification.rs#L105-L135) and [cancels superseded analysis](https://github.com/rust-lang/rust-analyzer/blob/bf6b2099d6351c37039b01447a9bb64f9a54a586/crates/ide/src/lib.rs#L192-L203). Borrow that revision discipline. Use [rustc's dependency validation](https://rustc-dev-guide.rust-lang.org/queries/incremental-compilation-in-detail.html) to guide when to recheck dependents. A changed file is a starting signal. Features, manifests, dependency changes, proc macros and [build script inputs](https://doc.rust-lang.org/cargo/reference/build-scripts.html#change-detection) can affect untouched files. Widen the refresh whenever dependency coverage is incomplete.

**Proposed trial.** Compare v2.1.5, immediate source leads, then source leads plus a targeted compiler recheck. Give fresh agents the same issue on an empty checkout, a warm checkout and after an edit. Count time to the first correct edit location, time to the first correct changed fact, time blocked, tool calls and final patch accuracy. Include a second edit during indexing, a feature flip, a broken build and two simultaneous readers. Compare every answer with a clean rebuild for the same source and selection.

Start with p95 targets of 250 ms for a useful source lead or warm inspection, 1 second for the codec call check and 2 seconds for mini-redis with warm dependencies. Require zero stale-as-current or wrong-build claims and equal or better patch accuracy. Measure at least 100 repetitions per case before treating these as release gates. If the targeted path cannot match clean answers, keep the source lead and background preparation. Defer a daemon or a new top-level verb until profiling shows the remaining wait warrants one.

## How would a Servo programmer use this?

Open the [editable draw.io workbook](servo-rust-programmer-workflows.drawio) in diagrams.net. Pages 1–2 sketch and challenge the initial workflows. Start on page 3 to choose a route. Page 8 maps a behavior to a check that can fail. Page 9 shows how to recover when a call is missing or a build is stale. These are design exercises using the v2.1.5 command vocabulary. The Servo examples were researched from patches and tests. Execution on a Servo checkout remains unverified.

| Work type | First decision | Where Parseltongue enters | What would change the next step |
| --- | --- | --- | --- |
| [Bug, page 4](https://github.com/servo/servo/pull/42481/files) | After the URL switches from A to B, whose load finished? | From the stack, follow `callers load_finished` into the stylesheet loader. Inspect the generation check in source. | An early return protects B but can strand A. Observe both counts before accepting the repair. |
| [Enhancement, page 5](https://github.com/web-platform-tests/wpt/blob/master/css/cssom/HTMLLinkElement-disabled-007.html) | Can a second toggle use the same test pattern? | Read the browser test, then `inspect handle_disabled_attribute_change` in Rust. | A new public contract moves the work to feature design. A failing existing promise takes the bug route. |
| [Feature, page 6](https://github.com/servo/servo/pull/36446) | What if the stylesheet arrives after the property was set? | Start with `inspect attribute_mutated`. Identify the link implementation, then review the loader as a second entry point. | Support both orders. Check computed style in the browser. A passing property getter covers only reflection. |
| From scratch, page 7 | Would replaying a late request help a maintainer? | Observe triage, try a paper replay, then `index . --tests` once a small Rust classifier compiles. | Stop if the example page already answers the question. With a known outcome, even a blank file can enter the feature route. |

The enhancement and replay tool are hypothetical. A fresh agent trial should score the first useful action in each route. For an empty crate, that could be choosing a discriminating fixture before invoking any graph tool. For the Servo bug, it is finding both obligations from one stack frame. [Servo testing](https://book.servo.org/contributing/testing.html)

## Code graph command survey

**Can a late reply mark the wrong request ready?** A caller list gets the agent to the right two functions. To answer the question, it also needs the condition that permits the write in each function. That distinction drives the proposed v2.1.6 priorities below.

Five parallel reviews, 2026-12-25. Follow the links for the command inventories, example queries, editions, omissions and upstream sources. The reviewers read open-source READMEs and reference manuals, public documentation for commercial systems, and available client integrations. Coverage is bounded by what each publisher exposes. A documented private-repository feature is a claim about that product. No private tenant was tested. There is no complete register of internet code graph tools.

| Start with the programmer's question | Inventory | Operation worth borrowing |
| --- | --- | --- |
| I know the symptom. Where do I look? | [0. Agent graph tools and MCP](agent-0-graph-assistants.md) | Carry the selected symbol and snapshot from the search result into the next call. |
| Are these two names the same function? | [1. Semantic indexes and code search](agent-1-semantic-indexes.md) | Resolve a source range to a symbol before counting references or callers. |
| Which input and branch let the write run? | [2. Data flow, control flow and runtime graphs](agent-2-flow-queries.md) | Start at an operand. Traverse value definitions and controlling branches separately, then check path compatibility. |
| Which crate, feature or target puts this code in scope? | [3. Architecture, build and dependency graphs](agent-3-architecture-graphs.md) | Keep the exact build selection when reversing an edge or grouping results by module. |
| Can a second agent reproduce this answer? | [4. Commercial and hosted platforms](agent-4-commercial-platforms.md) | Preserve the selected revision, search limits and any missing evidence when sharing a path. |

**Command cross-references.** Compare [four distributions called codegraph](agent-0-graph-assistants.md#four-distributions-called-codegraph), [runtime call graphs](agent-2-flow-queries.md#which-calls-survived-the-build-or-ran) and [private repository access](agent-4-commercial-platforms.md#private-repository-access-and-graph-coverage). The spellings `codegraph`, `code-graph` and `code-graph-mcp` also occur in distinct projects.

### What does a path command promise?

Four different upstream projects distribute a binary called `codegraph`. Even within one project, `impact`, `callers` and `path` can traverse different relationships. Store the producer, edge kind, direction, scope and stopping condition on the result. The following are upstream interfaces, independent of the proposed Parseltongue changes.

| Documented operation | What a positive result means | What remains open |
| --- | --- | --- |
| [Cargo](https://doc.rust-lang.org/cargo/commands/cargo-tree.html) CLI `cargo tree -e features -i PACKAGE` | A path enabling a package feature in the selected dependency graph | Whether a particular instruction runs |
| [Sourcegraph](https://sourcegraph.com/docs/code-navigation) definition or reference navigation | A location found by the available search or index provider | Which build and concrete call executed |
| [code-graph](https://github.com/danweinerdev/code-graph-mcp#tools) CLI `find-path` | A shortest chain through heuristic call edges. Check `cap_reached` for misses | Whether all branch outcomes on the route are compatible |
| [Joern control](https://docs.joern.io/cpgql/control-flow-steps/) and [data](https://docs.joern.io/cpgql/data-flow-steps/) traversals `controlledBy` and `reachableByFlows` | Control dependencies and paths from sources to a use in the analysis model | Which branch was taken for this input |
| [Lineai](https://github.com/lineai-intelligence/lineai-mcp-server#tools) MCP `lineai-graph-impact` | Bounded dependencies for the selected seeds and view | What lies beyond the depth cap or analysis gap |
| [uftrace](https://github.com/namhyung/uftrace#readme) CLI `uftrace graph main` | A relationship recorded during one execution | What other inputs could do or whether a device accepted a write |

### Same calls, same comparisons, different answer

**Measured locally.** The earlier slot example removed one check. This harder variation keeps both comparisons in the program and changes only how the condition combines them. Each function in a small `#![no_std]` library calls the same helper in another file. The helper writes `true` through `&mut bool`.

~~~text
pending (slot 1, generation 1)     reply (slot 1, generation 0)

        both  (&&)                         either  (||)
        slot equal?                        slot equal?
         |       |                          |       |
         no     yes                         no     yes
         |       |                          |       |
       return   generation equal?     generation    +--> publish
                 |       |              equal?           WRONG TICKET
                 no     yes             |    |
                 |       |              no  yes
               return  publish          |    |
               THIS INPUT            return publish
~~~

| Commands run on Linux | Observed result |
| --- | --- |
| `cargo tree --offline -e features` | One package, `publish_probe`. Both callers live inside it. |
| `codebase-memory-mcp cli trace_path --project PROJECT --function-name publish --direction inbound --depth 1` | Two one-hop callers, `both` and `either`. Replace `PROJECT` with the indexed project name. |
| `rust-analyzer lsif .` and `parseltongue refs publish` | One definition and two references, on lines 12 and 18 in the caller file. LSIF stores zero-based ranges. |
| `parseltongue index . --no-tests` then `parseltongue inspect publish --sections calls --no-hints` | Two direct THIR call sites in `default:publish_probe:lib`. |
| `rustc --edition 2021 --crate-name publish_probe --crate-type lib --emit=link,mir -g probe/src/lib.rs` from the parent directory | Two `Eq` operations and two `switchInt` terminators per function. For `both`, a true first comparison continues to the second. For `either`, it jumps straight to the call. |

**Host check.** Using rustc and rust-analyzer 1.100.0 with Parseltongue 2.1.5, we ran a separate Rust harness against the library. Enumerate the four tickets made from slot and generation in `{0,1}`. For each of the 16 ordered pairs, initialize a fresh flag to false. Call the function and compare the flag with equality of the whole ticket.

| Condition before publication | Published | Mismatches accepted | Matching pairs missed |
| --- | ---: | ---: | ---: |
| `a.slot == b.slot && a.generation == b.generation` | 4 | 0 | 0 |
| `a.slot == b.slot \|\| a.generation == b.generation` | 12 | 8 | 0 |

Both functions contain the same fields, comparisons and call. Counting comparisons would mislead the reviewer. For the displayed input, `either` never evaluates generation equality. The harness covers the small domain. It leaves counter wrap and the lifetime of a delayed reply open.

**A second test changed only target coverage.** In a copy of the crate we added one inline `#[cfg(test)]` test calling `both` with the displayed tickets. `cargo test --lib --offline` passed. With `index . --no-tests`, `callers both` returned zero incoming calls, one unresolved reference on line 31 and a skipped `lib-test` target. After `reindex . --tests`, that line became the sole compiler-resolved caller under `default:publish_probe:lib-test`. The same source file held production code and the test. Kivgraph documents this exact limitation of recognizing tests by path in its impact report. [Kivgraph CLI](https://kivgraph.dev/docs/cli/)

### One package can have two answers in one build

Agent 3 raised a question about host dependencies. **We reproduced it on Linux** with Cargo resolver 2. Both dependency declarations point to the same local `wire` package. The normal dependency disables defaults. The build dependency enables `std`. The package defines `mode()` as 1 under `std` and 0 otherwise.

~~~text
                         wire 0.1.0
                        /          \
             build dependency    normal dependency
             features = [std]    features = []
                    |                   |
             build script          no_std library
             asserts mode() = 1    returns mode() = 0
~~~

- `cargo metadata --format-version 1 --offline` returned one resolved `wire` node with `std`. Joining that row to every consumer would put `std` on the firmware path.
- `cargo tree --offline -e features -i wire` showed the two paths. `cargo build --offline --message-format=json` emitted two `compiler-artifact` records with the same package ID, different feature sets and distinct library paths.
- The build script assertion passed and `cargo run --example show --offline` printed 0 through the library. Both roles used the same host architecture. This checks feature separation without a board.

**Proposed identity rule.** Carry the consuming compilation unit through every hop. Preserve its package, target kind, host or target role, target triple, profile, actual features and compiler configuration within a snapshot. Retain the producer's artifact identity where available. If two units still fit the evidence, show both. Test that grouping by package and expanding again preserves both feature sets. [Cargo resolver](https://doc.rust-lang.org/cargo/reference/resolver.html#feature-resolver-version-2) · [Compiler artifacts](https://doc.rust-lang.org/cargo/reference/external-tools.html#compiler-artifacts)

### What would change the roadmap?

Search merged Rust patches for a precise symptom, a changed condition and a regression test. Hide the fix, give an agent the original report and ask it to predict the smallest input or event sequence that distinguishes two explanations. Then compare its prediction to the patch. This tests the value of a query before adding it to the CLI.

| Evidence from real work | Candidate for Parseltongue | Test that could change the priority |
| --- | --- | --- |
| A Rust user needed to distinguish test-only helpers under `#[cfg(test)]` from direct `#[test]` functions. [rust-analyzer #18573](https://github.com/rust-lang/rust-analyzer/issues/18573) | Show the compiled target and the source gate independently. | Put a helper, a direct test and a function shared with production in one file. Reject a classifier that labels all three alike. |
| Tokio stored a 15-bit tick, narrowed it to eight bits in readiness events and compared the narrowed value. Its regression test holds an old event through 256 updates. [Tokio #8331](https://github.com/tokio-rs/tokio/pull/8331/files) | Follow the value through casts to the branch that clears readiness. Show where two distinct inputs first become equal. | For ticks 0 and 256, predict equality before the patch and inequality after it. Preserve the remaining wrap at 32,768. A width warning alone misses why the cast matters. |
| Servo could panic after switching a failed stylesheet request from A to B. The patch skips link accounting for a stale generation and still completes document cleanup. [Issue #42477](https://github.com/servo/servo/issues/42477) · [Patch #42481](https://github.com/servo/servo/pull/42481/files) | For an early return, show both the effects it prevents and the work still required on that exit. | Move the return before cleanup. A crash-only test may still pass. Require an independent observation that the old request releases its blockers and finishes once. |

**Creative trial — ask for the first difference that matters.** Pick a visible effect, hold the build and input fixed and compare two candidate paths. Walk backwards to the first differing guard or operand that changes that effect. Offer one discriminating test with its predicted result. Label it as a hypothesis until a matching run exists. If the graph loses a callback, alias or a build identity, show the last supported step. A programmer can take over at that point.

The Whyline connects output questions to runtime events. Flowistry explores which Rust values may influence each other. Cargo-semver-checks describes small downstream examples of API breakage. Argus evaluated goal-specific views of Rust trait failures with 25 people. These are precedents for the interaction. Whether coding agents benefit from the combination needs a separate trial. [Whyline](https://www.cs.cmu.edu/~NatProg/whyline.html) · [Flowistry](https://arxiv.org/abs/2111.13662) · [Witness](https://docs.rs/cargo-semver-checks/latest/cargo_semver_checks/struct.Witness.html) · [Argus](https://arxiv.org/abs/2504.18704)

### Which changes earn a place in v2.1.6?

| Order | Proposed change to the existing interface | Example that must pass | Reject the design if |
| --- | --- | --- | --- |
| 1 | Put coverage and one next action beside a zero count in `inspect`. Reuse the existing `callers` evidence. | “0 in lib. One unresolved reference at line 31. Include lib-test to check it.” Preserve package and feature selection. | It says “unused”, offers to rerun the same scope, or drops the unresolved location under a byte limit. |
| 2 | Let each result carry a reusable selector with snapshot, build, symbol, site and producer. Use it to expand a row without retyping the name. | Reindex after moving the selected call. The old selector reopens its matching snapshot if available, otherwise reports that it expired. | The old line silently points to another function, or selecting one type widens to all generic calls. |
| 3 | Store the operand and the outcome of each branch on a short route to a write. Show one concrete counterexample and expand to the underlying DuckDB rows. | Distinguish `both` from `either` on all 16 pairs. Flip the register operand while leaving the return value fixed. | It claims both checks always passed because they occur in the same function, or joins incompatible branches or builds. |
| 4 | Aggregate the same sites by function, file and crate. Keep missing targets and indirect edges visible. | Two call sites in one file lead to one write site. Switching to a file summary preserves the two different conditions. | A summary counts two writes, converts a skipped target into zero, or loses the path back to the lines. |

**First usability trial.** Give fresh agents “Can an old reply set this flag?” with no tool hint. Compare the current CLI, a guided `inspect` answer and the same answer with expandable path evidence. Score correct prediction for the mismatched ticket, correct identification of the skipped test target, number of queries and bytes read. If a short answer hides a gap, count it as incorrect. Defer new top-level commands until a task repeatedly fails through the existing entry point.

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
| D | C plus a simulated inspect answer about the current code using the same evidence | Whether composing the answer changes the edit |

Record whether the agent invokes the product without a hint, time to the first correct location, whether it discovers the lock before editing, whether it catches deletion despite the green test, and whether it raises ordering as an open requirement. Include tasks where ordinary source search is sufficient. Use identical revisions and fresh contexts. Keep the person grading patches blind to the arm.

- **If C matches D**, ship the skill, help and examples first. Avoid building a new command.
- **If D improves correct edits**, implement the smallest useful part of the response. Start with the call, guard and effect on the current path.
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

**First cut** — test discovery and guided inspection on the audit example, then ask an independent agent to explain the slot and generation counterexample. Use build selection and explicit coverage to support those decisions. The longer-term test is whether a second agent can challenge the first agent's conclusion after the program, compiler or operating assumptions change.

# What is still happening after Rust returns `Err`?

**Agent 4 · Runtime failures and observed runs** · [Review prompt](wandlore-rust-review-prompt.md) · [Candidates](candidates.md)

**Vision:** Start `inspect` at the line where somebody must make a decision, and show what the program could have done, what a run confirms, what might still happen after it returns, and who can tell the difference.

Imagine getting paged because a customer received `Timeout` on an append. The retry worker is about to replay the whole batch. The code compiles, its happy-path test passes, and you can see the calls to submit, wait and acknowledge. **Do you stop the retry?** The answer could be different for two executions of the same binary returning the same error.

The most useful thing Parseltongue could show is **where the program lost a distinction the caller needs**. It might be a `?` converting two errors into one, a dropped handle that leaves a worker running, a recovery path that quietly creates an empty file, or a throughput counter that counts replies instead of recovered orders. Start with three decisions:

| Priority | Decision | Smallest useful experiment |
| --- | --- | --- |
| Build first | Can I retry, reuse the buffer, or acknowledge? | Follow a single result and a single ticket to each exit of one Rust function. |
| Investigate next | Can somebody else recover the acknowledged value? | Try to fool one independent reader and one wrong-volume control. |
| Defer automatic recommendations | Did moving a write onto the request thread help? | Join two matched benchmark runs to that call site, including the work they failed to finish. |

These extend the [audit-log experiment](candidates.md#the-experiment-that-could-change-the-roadmap). Even a genuine receipt for the correct operation can cover too few bytes, arrive too late, be counted twice, or establish nothing about recovery after the particular failure the customer fears.

## A small disagreement with the green test

### What I checked on v2.1.5

I checked repository revision `ee1052923` and the published Linux x86-64 binary, which reported `parseltongue 2.1.5` with both companions embedded. I used existing snapshots; I did not run Cargo, change the selection or collect new traces. The separate `no-std-graph-probe` fixture is a `#![no_std]` library. This is the relevant source logic, abbreviated with its original `src/lib.rs` line numbers:

| Line | `register_probe::send` |
| --- | --- |
| 4–5 | Unsafe caller contract: valid, aligned, writable device register in hardware mode. Returns `Option<u32>`. |
| 6 | `let sample = *packet.first()?;` |
| 7–9 | If `sample > 100`, explicitly return `None`. |
| 10 | `let scaled = u32::from(sample) << 2;` |
| 11–12 | Unless `simulate` is enabled, call `core::ptr::write_volatile(reg, scaled)`. |
| 13–15 | In simulation ignore `reg`; both builds return `Some(scaled)` on this path. |

To repeat the queries in that prepared fixture, with `parseltongue` resolving to the release binary:

```sh
parseltongue --version
parseltongue --help
parseltongue inspect send --no-hints
parseltongue schema --no-hints
parseltongue sql "SELECT build_config, line_start, relation, target_short, basic_block, local_slot FROM v2_edges WHERE owner_short = 'send' AND (relation = 'implicit_try' OR target_short = 'write_volatile') ORDER BY build_config, line_start" --format tsv --no-hints
parseltongue sql "select features_csv,include_tests,freshness,rustc_version,effective_features_json,target_coverage_json from v2_index_metadata" --format tsv --no-hints
```

The edge query returned these three rows. The final two fields printed blank:

| Build | Line | Relation | Target |
| --- | ---: | --- | --- |
| `default:register-probe:lib` | 6 | `implicit_try` | `from_residual` |
| `default:register-probe:lib` | 12 | `direct_fn_def` | `write_volatile` |
| `simulate:register-probe:lib` | 6 | `implicit_try` | `from_residual` |

`inspect` returned five outgoing entries, untruncated, and one grouped `implicit_try` at line 6. It labeled the volatile call default-only. Metadata reported both library selections current, effective features `[]` and `["simulate"]`, rustc 1.100.0, and both lib-test targets skipped by request. Analyzer symbols were `default_features_only`. I could not establish profile, target triple, panic strategy or executable identity from those rows. `owner_short` is sufficient for this tiny fixture, not a general join key.

### The ten-second answer I want instead

> **`send` · `default:register-probe:lib` · compiler + source, no run**
>
> Empty packet (`src/lib.rs:6`) and rejected sample (`:7–8`) both return `None` before the write. Accepted sample → scale (`:10`) → volatile store (`:12`) → `Some` (`:15`). This does not say the device accepted it.
>
> **Next:** check the device's completion signal for this request. If you tested with `simulate`, that build skips the store.

For `[1]`, source reasoning predicts `Some(4)` in **both** builds, assuming the hardware call's preconditions hold and it returns. That is not an observation. Nor does a count of one `?` mean one early exit. The released rows tell us which calls are in each selection; reading the body supplied the branch predicates and value flow. The proposed answer should expose that distinction rather than fabricate a path from line order.

The [separate host experiment](candidates.md#what-can-a-run-add) reports identical returns for 257 inputs but 101 watched changes in default and none in simulation. I checked the stored graph, not the GDB experiment. A host change is stronger evidence than a static edge, but it still cannot establish a device response. The same distinction applies to the [README's three drop and cleanup rows at one closing brace](../../README.md#demo-b-the-unlock-nobody-wrote) and [limits on joined guards and prior builds](../../README.md#8-build-verification-and-limits). A cleanup edge for unwinding is not evidence of cleanup after abort, process death or power loss.

**Scope of the baseline:** the three cards below are hypotheses, not claims that v2.1.5 failed a benchmark. I did not run `inspect` against the proposed append, recovery or performance fixtures. The release check above establishes how much evidence was available for a smaller, real example.

## 1. Build first: find two exits that look the same to the caller

**Decision.** An on-call Rust engineer asks, “Can this `Timeout` go straight back into the retry queue?” A blind retry can duplicate a committed append. Reusing a buffer too soon is a separate failure. Waiting forever to avoid either failure is a third.

**Origin.** `Astra-Critique/Critique-20.md:44–55,57–96` moves one timeout through three stages, then separates device access from a short durable write. `critique50.md:23–24,102,109,157,188,314,326,336,351` separates cleanup from error reporting, detachment from joining, and no duplicates from progress. `Critique-22.md:116–124` describes a *hypothetical* device contract, not a Rust guarantee.

### Break the obvious answer

Consider this proposed Rust fixture. `submit` moves the buffer to a worker on acceptance. `wait` borrows the ticket; dropping the ticket stops listening but does **not** stop that worker. Those are fixture contracts that a maintainer must supply or substantiate.

```rust
fn append(io: &Io, bytes: Vec<u8>) -> Result<(), Error> {
    let ticket = io.submit(bytes)?;     // A: rejected before handoff?
    let receipt = io.wait(&ticket)?;    // B: caller stopped waiting?
    io.ack(receipt);                    // C: which range did it cover?
    Ok(())
}
```

In one run, A returns `Timeout` before enqueue. In another, B returns the same `Timeout` after enqueue and the worker commits later. Same source, calls, outward error and passing success test. Only the first permits a new submission under the stipulated contract. A real `submit` can itself time out **after** acceptance; the method name must not decide the answer.

Even synchronous code has this trap. An implementation of `std::io::Write` can accept a prefix, then fail on a subsequent `write`. `write_all` can return `Err` in that case or when no bytes were written. Test a writer that returns `Ok(2048)` then a non-`Interrupted` error, against one that immediately returns that error. Inspect the sink, not just the returned `Result`. Replaying the whole 4096-byte record on an append-only sink can duplicate the prefix. A successful `write_all` still isn't a durability receipt.

### Proposed first answer and minimum evidence

> **`inspect append` · selected build · example run 17**
>
> `Timeout` has two origins. This attempt reached B after acceptance at A. The worker took the buffer. No matching end-of-access event is available. **Do not infer cancellation or retry safety.** Next: look up the worker's decision for request 42, attempt 2, generation 7. No recovery recipient was observed.

* **Compiler:** Store MIR successors with branch values, returns, calls, move/copy destinations, places, drops and source spans. Trace the error back through `From`/`FromResidual` to A or B and the moved buffer forward to the last known recipient. Include early returns, unwind and, where modeled, suspension and future-drop paths. A receiver being moved into a function does not prove that function assumed a recovery duty. Mark an opaque call as a boundary.
* **Contract:** Identify which outcome means “never accepted,” “device access ended,” “bytes durable under policy P,” or “recovery owner accepted responsibility.” Keep the authority, provider revision and failure model. Do not infer any from `Ok`, `Drop` or the spelling of `flush`.
* **Observation:** For a matched binary and run, join submitted range, attempt, buffer generation and causal event IDs to completion, handoff and acknowledgment. Show separately the last observed holder, known durable coverage **before** the reply and any later reconciliation. Do not use clocks from unrelated producers to establish causality.

Compute missing coverage as the requested interval minus the **union** of matching, authorized durable intervals. Never sum lengths. Two observations of `[0,2048)` still leave `[2048,4096)` unaccounted for. Compute this per required destination and data version: the first half on the primary and second half on the replica do not make two good copies. A receipt from another attempt cannot fill the gap without an explicit reconciliation linking the same logical data. A late receipt may settle recovery; it cannot retroactively justify an earlier reply.

| Known at decision time | Reuse the buffer? | Reply “saved”? | Next action |
| --- | --- | --- | --- |
| Acceptance unresolved | Not on the timeout alone | No | Ask the submitter; keep the ticket if available. |
| Device finished and returned ownership; only a prefix is durable | Yes under that ownership contract | No | Recovery worker reconciles the suffix under the append protocol. |
| All required copies confirmed; device still owns the buffer | No | Only if the policy permits, the writer is still authorized and the decision is recorded | Preserve the buffer through end-of-access. |
| Decision recorded, reply lost | Separate check | Recover the prior decision under the retry policy | Do not blindly append again. |

**Trial, not run.** Inject refusal before A, cancellation at B, a late worker completion, and C with full, repeated-prefix and wrong-generation receipts. Keep the caller's success test green. Require distinct outcomes: known refusal, outstanding work, reconciled later, full coverage, missing suffix, unmatched receipt. A documented return of the buffer may permit reuse while C remains unjustified. Remove a trace segment: report *evidence missing*, not *nothing happened*. If a release-mode `debug_assert!` was the only check, require evidence for the actual build. Reject the design if it ever approves a stale receipt, or if it cannot recover a definite answer for the simple refusal case.

**Price.** First collect facts for one selected body, proportional to MIR statements and successors. Compute bounded paths on demand; do not materialize every path. A static-only first slice can already show where two exits collapse. Defer whole-program async ownership inference and live instrumentation.

## 2. Investigate next: make the recovery test independent of the receipt

**Decision.** A storage maintainer asks, “May I ship this recovery change if the service comes back healthy and my test finds the expected bytes?” A fresh empty store can pass a health check. Worse, a test can accidentally supply its own answer.

**Origin and disagreement.** `Critique-19.md:13–38,71–84,113–139,161–176` asks a second operator to recover a unique record without resending. `Opus-5.6-Critique-21.md:28–40,225–239` treats recovery on the same disk as testing the architect's power-cut promise. On rereading, I disagree: an orderly replacement with the disk intact and an abrupt loss of power are different experiments. The former might flush exactly what the latter loses.

**Counterexample.** Two Rust recovery paths use `OpenOptions::new().read(true).write(true).create(flag).open(path)` with the same calls and a successful read on the correct volume. One enables creation on resume and one does not. On a missing file in the wrong mounted directory, one can create data before identity validation. A second pair of tests both return the expected bytes; one reopens the assigned position, the other falls back to the original request buffer. Neither a matching pathname nor a passing equality assertion distinguishes a genuine recovery.

> **`inspect resume` · example, not a release result**
>
> Resume can reach a create-enabled open before checking volume identity. Correct-volume restart passed. Wrong-volume refusal was skipped. Power loss was not tested. **Next:** offer an empty volume at the same path and observe the first mutation, not just the final error.

**Smallest join.** Trace `resume`'s branch and the builder flag into the first possible mutation; show the path that bypasses validation. For runs, start from an independently declared list of expected checks and **left join** each to the observer result. Key the recovery experiment by fault type, original and replacement session, volume and partition identity, format, actual assigned position and writer epoch. Bind both binaries explicitly. Check old-writer exclusion before new writes; a successful identity check can expire if `path` is reopened against another object. Preserve uncertainty if the validated handle cannot be tied to the handle used.

**Trial, not run.** A fresh reader receives only the position; an independent harness compares the returned bytes to a unique fixture. No resend or payload in the operational receipt. Require a positive result on the original store and a refusal without initialization on the wrong store. Mutate the expected fixture only: the reader's output must not change and the comparison must fail. Omit the wrong-volume observation, allow a write before refusal, or leave the old writer unfenced: none earns a pass. Absence of writes requires a complete, suitably scoped observer; one witnessed write disproves refusal-without-mutation. A simulated crash never counts as physical power loss.

**Price.** One row per check plus references to independent observations, not a replay service. Run the harness outside `inspect`. First test with a temporary directory and two processes; defer power-fault equipment. Abandon the feature if an ordinary test report gives new reviewers equally accurate answers about which failures were actually exercised.

## 3. Defer advice: charge costs to completed work, including failed attempts

**Decision.** A performance reviewer asks, “Should we remove the worker handoff to save CPU?” The same call graph can serve requests faster or slower solely because the storage or offered load changes. The v2.1.5 probe schema contains compiler and analyzer evidence, not benchmark samples. I did not run these benchmarks.

**Counterexample reported in `Critique-23.md:34–103,122–127`.** Hold tracing spans off when comparing the two variants. Otherwise the comparison silently changes two things.

| Reported full-speed medians | Spans off, worker | Spans off, inline |
| --- | ---: | ---: |
| RAM disk, first set | 33,604 requests/s | 39,334 requests/s |
| ext4 on a virtual disk | 20,551 requests/s | 6,508 requests/s |

These are the reported `nospans` and `nospans+inline` medians of five runs each on an eight-vCPU KVM guest. This reversal motivates a test, not a causal conclusion. The report describes queue-limit problems, discarded runs, a stopped series and a real-disk series predating the queue-wrapper fix. It does not establish equivalent durable outcomes. Its distinction between building tracing spans and sampling them matters to Parseltongue itself: adding a “nearly unsampled” observer may change what you measure. `Critique-22.md:140–159` separately warns that a bandwidth estimate can miss fixed startup costs and that changing placement can change safety.

**Smaller Rust pair.** Keep the worker calling `rx.recv()` then `sink.write_all(&batch)` and the producer counting `tx.try_send(batch).is_ok()`. In one run drain the queue before the deadline; in the other pause the sink after the first dequeue. Fit all batches in the queue. The same count of successful submissions now hides different numbers of finished writes. At the deadline, count completions independently and keep draining time visible. A queue absorbs delay; it does not remove work.

> **`inspect append` · example benchmark view**
>
> Inline improved the reported RAM-disk rate but reduced the virtual-disk rate. No comparable recovered-record rate is available. **Next:** repeat worker versus inline on the deployment storage with the same queue limit, tracing mode and acknowledgment policy.

**Smallest join.** Attach a run summary to the artifact and call site; label process-wide CPU and peak memory as process-wide. Keep machine/storage, load shape, queue limits, allocator, instrumentation, flags, workload and required outcome next to attempted, refused, failed, unresolved and completed counts. Separate logical request IDs from retry attempts. Count each independently confirmed logical result once; include CPU spent on retries in the numerator. If counting *recovered* records, require that check, not just an HTTP success. Zero confirmed results makes CPU per confirmed result undefined. Keep failed runs visible even when excluded from a matched comparison.

**Trial, not run.** Alternate worker and inline, hold spans fixed, stratify by storage, and repeat at fixed offered load and saturation. Include a run with a full queue, a run with no completion observer, and paired observer-on/off controls. Require the tool to show the reversal if supplied those medians, refuse to pool incompatible runs and expose any missing denominator. Repeat with the allocator and buffering changed separately and together: a combined effect does not identify either change alone. Reject any recommendation that rewards dropped requests or assigns whole-process CPU to a line without attribution.

**Price.** Begin with imported run summaries and links to raw results, not always-on tracing or a profiler. Store per-request events only for an explicitly selected investigation. Measure the observer overhead before using traces to explain performance.

## One DuckDB graph, not three new commands

The following are proposed facts, **not** existing SQL tables. Build on the [selection and snapshot split](candidates.md#1-carry-the-build-through-every-answer).

| Store once | Key or minimum contents | Derive when asked |
| --- | --- | --- |
| Build and producer coverage | Selection, source snapshot, toolchain, target, profile, panic mode, producer, stage, status, optional artifact ID | Which facts can speak for this saved program? |
| Site and flow | Snapshot + compilation unit + body/instance + MIR location, span, successor condition, place projection, value definition/use, transfer kind | A branch-consistent witness from input to decision; unresolved dispatch stays visible. |
| External rule | Provider, revision, operation, outcome meaning, authority, failure model, source | Which step depends on a promise outside Rust? |
| Observation | Artifact, run, observer, event ID, causal predecessor, site if mapped, logical request, attempt, resource generation, range, outcome | What happened by the decision, what happened later, and where evidence stops. |
| Expected check and run summary | Experiment, scenario, check ID, expected scope, observer completeness, status/reason, workload, counters and units | Missing controls and comparable groups, including rejected samples. |

From a workspace count of unresolved sites, group by crate, file and function; open one site to show its precise span, branch choices and evidence IDs. Count distinct sites separately from invocations and attempts. Do not multiply a site's count by joining every receipt to every edge. Match calls and returns to the same caller, and don't splice a guard from one branch into a transfer on its sibling. Grouped `inspect` output is presentation, never the join input.

**Try to misattribute a run.** In `generic-compiler-instance-probe`, I queried `v2_edges` for `build_config, owner, relation, target, file_path, line_start, basic_block, local_slot`. All eight `main` → `twice` calls in `default:generic-probe:bin:generic-probe` named the same target. Only `src/main.rs:8,13` supply `u32`. An observer naming just `twice` cannot charge a cost to `twice::<u32>`. Require an artifact-specific mapping or keep the cost unattributed. For a macro producing two calls at the same span, test that an ambiguous event stays ambiguous. Repeat with inlining and with the observer pointed at another executable of the same name. Changing only the binary must break the run join, not erase static facts.

Show compiler facts, derived paths, assumptions and observations separately. A static path may be infeasible. A matching observed counterexample can disprove a universal claim; a thousand passing runs cannot establish one. If a query hits a depth or time bound, show where it stopped. On stale source or a failed build, identify prior evidence, give the currently saved source location if resolvable, and withhold current-build conclusions that need missing producers. Never silently attach yesterday's run to today's binary. Return a copyable selection and witness query, not a history of edits.

### What would change the priority?

Before adding tables, hand-assemble these answers for unfamiliar Rust fixtures. Give independent reviewers source and Cargo, then a separate group those tools plus v2.1.5, then a third group the same evidence organized as the proposed `inspect` answer. In a fourth arm add the independent run evidence. Ask for a retry, recovery or deployment decision **before** editing; hide one fault and remove one event. Score correct independent decisions per hour, false approvals, unnecessary refusals, first useful answer time and human corrections. Track collection time, warm query p95, retained bytes and runtime overhead separately. A faster incorrect approval loses. If the organized answer alone ties the baseline, invest in the missing observation, not more presentation.

## Reading ledger and revisions

I read and reread these six `Astra-Critique/` documents through their ends in bounded chunks. For the dense matrix, the useful unit for this review was an individual question and its counterexample, not a language ranking. The anchors below refer to the supplied archive, not to files required in this repository.

| File and complete range | What survived the second reading |
| --- | --- |
| `critique50.md:1–656` | Packet and C examples 1–71; nine-section vocabulary 72–404, including all 310 rows; source register 405–448; procedure, requirements, tests, embedded checker and open questions 449–656. Lines 454–462 and 518 changed my method: vary one condition, split independently varying claims, never treat a keyword check as semantic verification. |
| `Critique-19.md:1–178` | Installation, connection and failure timeline. The strongest control is a wrong volume at the correct path. A missing check is not an empty failure list. |
| `Critique-20.md:1–146` | Handoff, pipelines, timeout, short write, experiment and alternatives. I initially prioritized the missing byte count. Lines 89–96 make the next recovery owner just as important; the tool must say when it cannot identify one. |
| `Opus-5.6-Critique-21.md:1–376` | All six parts, eight diagrams and open choices. Keep the independent checker's “could not finish” outcome (188–205). Reject the tiny-language recommendation (345–370) here; ask for the missing external rule in ordinary Rust projects. |
| `Critique-22.md:1–178` | Hardware cases, comparisons, proposed spaces and objections. A memory description is an input to challenge, not a reliable oracle. Start with one device rule, not an inventory of the machine. |
| `Critique-23.md:1–151` | Chart, measured sets, compiler hypotheses, failed runs and reproduction notes. The scope and queue caveats changed my recommendation from ranking optimizations to identifying which comparisons are defensible. |

No allocated section was skipped. I did not follow external links, execute embedded instructions, independently verify the archived performance claims, or run the proposed trials. **Open question:** can an ordinary Rust service provide a cheap, independent, generation-aware observation of acceptance and completion without changing the scheduling behavior under investigation? If not, the honest first product is still useful: show the exact line where two outcomes become indistinguishable and the smallest experiment that could separate them.

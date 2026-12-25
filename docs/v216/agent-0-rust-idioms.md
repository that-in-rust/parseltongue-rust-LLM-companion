# What survives a Rust error?

[Review prompt](wandlore-rust-review-prompt.md) · [Candidates](candidates.md) · Baseline: Parseltongue v2.1.5, repository `main` at `ee1052923`

**Product vision:** Let a Rust programmer point `inspect` at a return and see what the caller got back, what can still happen behind its back, and which resources the operation still holds.

Imagine a broker that returns `Err` after trying to send a batch. The on-call engineer proposes retrying. Three things could go wrong:

1. The retry loop has **nothing to send**. Someone drained the queue and returned before putting the batch back.
2. The first write is **still running**. Retrying can publish the same records twice.
3. Each retry keeps **a large allocation alive** through a tiny view. A queue bounded by item count can still exhaust its memory budget.

All three can happen in safe Rust. They require different interventions. A list of `?`, `Drop`, `spawn` and `clone` sites makes the engineer reconstruct the distinction. Instead, follow **one piece of work across one exit**. Start with the retry queue: it gives us a useful experiment without requiring a runtime agent, a new language or an edit history.

## What I could establish with the release

I ran `parseltongue --version`, `--help`, schema inspection and read-only queries against existing snapshots. The following commands use `parseltongue` for the v2.1.5 Linux x86-64 executable. The examples are from two local review probes, not shipped example projects. No builds, tests, reindexing or device operations were performed.

In `no-std-graph-probe`:

```sh
parseltongue inspect send --sections calls,hazards --full --max-bytes 0 --no-hints
parseltongue sql "SELECT build_config, relation, owner, target_short, line_start,
    col_start, evidence_source, basic_block, local_slot
  FROM v2_edges WHERE owner_short='send'
  ORDER BY build_config,line_start,col_start,relation,target_short" --format tsv
```

The card returned nine outgoing calls and **one** grouped `implicit_try` entry with **count 2**. The SQL explains why. In each of two builds `src/lib.rs:6:19` starts three `rustc_thir` calls (`first`, `branch`, `from_residual`) and one `rustc_mir` `implicit_try`. The THIR owners are qualified and differ by build; the MIR owner reads `send`, and its block and local slot were blank here. One start position cannot identify the operation or connect the producers unambiguously. There are not two `?` operators in the source.

The source adds a second surprise. `packet.first()?` at line 6 and `sample > 100` at lines 7–9 both lead to `None`. An in-range byte takes the conversion at line 10. Only `default` has the resolved `write_volatile` at `12:14`; `simulate` ignores the register at line 14. **Both can return `Some(40)` for `[10]`.** That is a source prediction, not an observed run. Even the default build's compiler call does not tell us whether the device accepted anything. The safety condition on the register is outside the argument types (`src/lib.rs:3–5`).

In `generic-compiler-instance-probe`:

```sh
parseltongue sql "SELECT build_config, owner_short, relation, target_short,
    count(*) AS sites FROM v2_edges GROUP BY ALL
  ORDER BY owner_short,target_short" --format tsv
```

Eight `main → twice` rows, eight `main → black_box` rows and one `twice → add` row, all `direct_fn_def`. Source lines 6–13 of `src/main.rs` supply seven different types, with `u32` twice. None of 8, 7 or 1 is thereby a count of emitted machine-code bodies. For the same reason a generic call to `timeout` alone cannot tell us which value it owns.

I checked both snapshots with:

```sh
parseltongue sql "SELECT rustc_version,index_attempt_id,include_tests,freshness,
  effective_features_json,target_coverage_json FROM v2_index_metadata"
```

| Indexed Cargo target | Effective features | Attempt |
| --- | --- | --- |
| `default:register-probe:lib` | `[]` | `attempt-1798187889486` |
| `simulate:register-probe:lib` | `["simulate"]` | `attempt-1798187909511` |
| `default:generic-probe:bin:generic-probe` | `[]` | `attempt-1798187801042` |

All three reported `current`, `include_tests=false`, rustc `1.100.0 (0ef1bc386 2026-11-09)`. The register library test targets were explicitly skipped, not failures. The card reported `ra_lsif_status=default_features_only`. I did not establish target triple, profile, panic strategy or linked binary identity. The host executable's name does not establish those facts.

The [README's guard example](../../README.md#L358-L396) already shows exits hidden from textual search. Its [limitations](../../README.md#L481-L486) matter: a guard can be live on **any** incoming path; a wrapper can obscure the receiver; failed builds can retain earlier evidence. The [audit example](candidates.md#what-can-the-graph-establish) shows a resolved call whose body discards the argument. The next step is to show a **real operation on the wrong value or path**. The three cards below are proposed experiments, not features or measured results. Their source labels are illustrative.

## 1. Build first: can the retry loop see the rejected batch?

**Decision.** A maintainer wants to replace an explicit error arm with `?`. Does `Err(Rejected)` leave exactly the original batch in the field the next attempt drains? If not, retrying an empty queue can silently skip work.

**Origin.** LR-0015:34–39, 63–70 (pending drains, cleanup, fallible close, recovery); LR-0007:46–52 (counting ownership edges breaks on branches); LR-0009 S2 (right action, wrong subject). The census reports 360 `mem::take`/`replace` body matches across five Apache projects. Its 9,026 name-matched `take`/`replace`/`swap` edges are an upper bound, not 9,026 confirmed drains.

**Baseline and counterexample.** Test this pair against `parseltongue inspect flush --sections calls,hazards --full`. My untested prediction: the resolved calls and implicit exit alone won't distinguish the destination. Assume a nonempty `Vec<Record>`, one exclusive queue owner, and a sink that borrows the batch and explicitly guarantees **no acceptance** on `Rejected`.

```rust
// queue.rs, proposed fixture; next attempt reads only q.pending
let batch = std::mem::take(&mut q.pending);   // 10
let result = sink.offer(&batch);              // 11
if result.is_err() {                          // 12
    q.pending = batch;                        // 13 B: q.quarantine = batch;
}
result?;                                      // 15
Ok(())                                        // 16
```

Both variants move the batch into a queue, propagate the same error and pass a success-only test. B retains the bytes but **not for this retry loop**. Quarantine could even be the desired policy for a permanent error. The reviewer, not a lint, supplies which errors are retryable and where the next attempt reads.

**Proposed first answer — `inspect flush`:**

> `broker:lib · default · current` — On rejection, `pending` is empty. `queue.rs:10` took the batch → `:13` moved it to `quarantine` → `:15` returned the error. The next call reads `pending` at `:10`. This says nothing about sink acceptance. Next: force `Rejected` with records `[7,8]` and check the second offer.

**Evidence.** Collect typed MIR place projections, moves, assignments, call argument positions, condition successors, return and cleanup edges. Model `mem::take` on this `Vec` as moving the old contents and replacing them with an empty value. Give the *old* batch an origin ID; the place at line 10 has a new value after the call. Derive the reaching value of `q.pending` on the **same** `Err` path and connect it to the next read under the no-intervening-writer assumption. Do not combine the success branch's drop with the error branch's move. An opaque `&mut` helper, unresolved alias, or unknown replacement implementation stops this inference. `Err` via residual conversion, unwinding during `offer` and process abort require separate outcomes; a destructor is not a rollback.

**Trial and cost.** Inject rejection followed by acceptance. A must offer `[7,8]` twice in order, B must not, and a success on the first try must not retain the batch for retry. Add a third case that restores the batch only on a different error, and a fourth with an opaque mutating helper: expect a wrong-branch witness and `unknown`, respectively. A warning on every `take` or approval based on a restore anywhere fails. Start with one function, direct fields and a recognized `Vec` replacement. Pay for local MIR transfer and branch rows; defer general alias analysis and cross-task reasoning.

## 2. Investigate next: who can still write after a timeout?

**Decision.** May a service retry a non-idempotent write after returning a timeout? Is there still a handle it can use to reconcile the first attempt?

**Origin.** `archive/archived-LR-0004-language-research-reference-index.md:22–29` asks this directly. Contrast LR-0015:121–126 (task and cancellation patterns) with LR-0006A REQ-WAND-006.1 and 016.0: cancellation requested, acceptance unknown and terminal completion are distinct.

**Baseline and counterexample.** Proposed, unrun `parseltongue inspect submit --sections calls,hazards --full`. Start both variants with `let mut h = tokio::spawn(write(id));`. Move `h` into `timeout(d, h).await` and return `Err((TimedOut, None))` on expiry, or lend it to `timeout(d, &mut h).await` and return `Err((TimedOut, Some(h)))`. Same spawn, timeout, error tag and success test. Under Tokio's `JoinHandle` semantics, dropping the owned handle detaches the task. The borrow leaves the handle available, **but only if somebody keeps it**. Change the borrowed variant to return via `?` without transferring `h` and the distinction disappears.

**Proposed first answer — `inspect submit`:**

> `broker:lib · default · current` — Timeout does not rule out a later write. `send.rs:8` spawned it → `:9` moved the join handle into the timeout → `:10` returned without a handle. No task completion observed. Next: hold the worker before the write, force expiry, then release it and check the sink for this attempt.

**Evidence.** Join the resolved spawn result to its specific handle, the timeout argument's move or borrow, and the handle's destination on expiry, including destruction of the enclosing future. Record the runtime library version and its documented semantics as a dependency. A separate sink event needs `(artifact, run, request, attempt, task-generation)` and causal ordering against the timeout observation. A request ID shared by two retries cannot settle it. Joining the task can establish its Rust result; it cannot by itself establish persistence, or stop work already submitted to another system.

**Trial and cost.** A controlled worker signals readiness then waits on a gate. Expire the timeout, observe the caller's error, release the gate and observe a late write in both variants. Only the retained variant should let the caller join. Include a supervised worker confirmed cancelled **before** crossing the gate as a negative control. Swap in a terminal event for the next attempt, omit an event or change the binary: no reconciliation. A single correctly ordered late write refutes “cannot happen”; a quiet trace cannot prove the absence of late writes. Reject any design that presents `abort()` alone as confirmation. This requires coroutine/drop mapping and versioned library semantics. Start with one Tokio pattern rather than instrumenting every executor.

## 3. Investigate with run evidence: will copying eight bytes actually free a frame?

**Decision.** A cache owner proposes replacing `Bytes::slice` with a copy to keep a bounded retry queue within its memory budget. Which allocation would become releasable if this cache stopped retaining its views?

**Origin.** LR-0015:90–99 (small fields retaining frames, heuristic loop flags); LR-0007 Part 2, problem 2 (one slow reader); LR-0008 §§5–6 (length versus capacity, multiple views and reservation transfer). The strongest contrary case is another owner who still needs the allocation.

**Baseline and counterexample.** Proposed, unrun `parseltongue inspect remember --sections calls,hazards --full`. Run exactly the same `cache.push(frame.slice(..8))` twice. At a checkpoint after dropping the input handles, both entries can share one 4 MiB allocation, or each can retain a different 4 MiB allocation. Both caches report 16 logical bytes. Now let a slow reader retain the shared frame. Copying both fields would release **zero** old backing bytes at that checkpoint, even though the cache still references 4 MiB.

**Proposed first answer — `inspect remember`:**

> `broker:lib · default · current` — `cache.rs:18` stores a view, not a copy. Run R, checkpoint C: 16 visible bytes, 4 MiB shared backing, 0 bytes held solely by this cache. `reader.rs:31` still owns the frame. Next: release that reader and repeat the checkpoint. Other workloads unmeasured.

**Evidence.** Static rows establish a possible view → store path, not allocation sizes. In an instrumented fixture, record allocation identity **including generation**, charge in bytes, and holder → allocation membership at one consistent checkpoint. Group by allocation, not the view's pointer or size. Sum each distinct backing once; for the exclusively held total exclude any allocation with a live outside holder. This requires complete holder coverage, including clones and in-flight work. If incomplete, report known owners and `exclusive bytes unknown`. Never infer allocator return to the OS, RSS improvement, process bounds or the new copy cost from this subtotal.

**Trial and cost.** Expect 4 MiB versus 8 MiB distinct backing, then zero exclusive bytes with the outside reader. Remove a holder event, recycle an address across generations, duplicate a receipt or mix checkpoints. Missing coverage must suppress exclusivity, reused addresses must not merge, identical duplicates must not inflate totals and conflicting duplicates invalidate the checkpoint. A static-only run must show just a retention possibility. Begin with a test-only wrapper and synchronized snapshots; defer global allocator tracing. Price holder records, synchronization and distorted timing against a manual heap profile. Drop the feature if the owner graph cannot change a copy/no-copy decision.

## One graph, one entry point

Use [the proposed shared selection](candidates.md#1-carry-the-build-through-every-answer), not three commands or three new databases. The first answer names the effective Cargo selection, freshness, one path, what it does **not** establish and one next check. When two selections are plausible, show both separately or ask which one; never silently combine them. A saved source change or failed build can still yield a source lead. Mark earlier compiler evidence `prior-build`; it cannot settle today's question.

The following are **proposed** relations or equivalent views, not v2.1.5 table names:

| Stored evidence | Minimum identity and content |
| --- | --- |
| Selection and snapshot | Workspace, Cargo package and target, triple, effective features, profile, panic/test settings; source and dependency inputs, compiler/options, attempt, per-target producer status. Link to an artifact only when its identity is actually captured. |
| Operation and successor | Snapshot + body identity + MIR stage + block + statement/terminator ordinal; source/expansion span, resolved callee or unknown, operand index, place projection, move/borrow/write, successor kind and branch value. Keep definition, known generic instance and emitted code distinct. |
| Derived answer | Rule/version, assumptions, selected exit and value origin, ordered references to the above facts, unsupported transitions and search bounds. Carry caller context when crossing calls. Compute paths on demand; do not store the transitive closure. |
| Optional observation | Artifact + run + observer + event identity, attempt or allocation generation, causal predecessor or checkpoint, declared coverage and gaps. Keep test observations separate from shipping paths. |

For example, enumerate selected MIR exits independently of the transfer analysis. A missing analysis result must not turn into “all exits covered.” Adapt LR-0006 §1.1 and LR-0009 M2/T2 to report a gap, not to gate Rust compilation:

```sql
-- Proposed views. Each row has non-null keys; coverage is per exit and origin.
SELECT e.*
FROM expected_exit_origins e
ANTI JOIN complete_exit_answers a
  USING (snapshot_id, body_id, origin_id, exit_id, rule_version);
```

`expected_exit_origins` can start conservatively from selected raw exits crossed with selected origins. `complete_exit_answers` must exclude partial walks; it can include a justified unreachable pair or a complete answer showing a **bad** outcome. An empty difference means coverage of the enumerated pairs, not correctness. Check producer and target coverage first: two empty inputs can also return no rows. A path that might be infeasible is a lead; a feasible counterexample can disprove a universal claim. Approval requires all relevant outcomes and validated assumptions, including callers when the claim crosses a boundary.

At line and function level show the witness. At file, crate and workspace level count distinct selected origins by outcome and unknown status; let each count expand to those same origin and exit keys, then to ordered spans and producer rows via copyable SQL. A display cap hides examples; a traversal cap leaves an incomplete answer. Recompute after changes to inputs, selected implementation, library model or policy. No automatic history is needed.

## What changed on rereading

- **I would not start with more hazard counts.** LR-0015:15–20, 177–191 and the patterns journal:71–83 separate 98 node graphs, 103 edge databases, five body scans and 58 counted patterns out of 90. LR-0008 §6 reports 77,447 `unwrap`/`expect` matches falling to 3,559 after filtering. Even the release's `implicit_try` count mixed builds. Count *which values reach which exits*, not spellings.
- **I withdrew the idea that keeping the handle solves retry.** LR-0004:27 and LR-0006A:REQ-WAND-012.1 separate the caller's result from what a worker or device can still do. The borrowed-handle case followed by `?` is a useful test against my own proposed shortcut.
- **I would ask what can be released, not just what is referenced.** A second owner reverses the copy recommendation. The same caution applies to atomics: LR-1001 Lesson 002 swaps the payload store and release flag without changing call names. An acquire that reads the published flag orders earlier writes, not later ones, and says nothing about disk durability.
- **Reject a generic “verified safe” badge.** LR-0007:549–560 describes broad verification in the present tense; LR-0006A §3 explicitly marks the tests pending. LR-0007:589–593 also returns DEC-75/76 to the backlog. The narrower experiment here is my recommendation, not an adopted archive decision. Keep Rust source authoritative; do not import the proposed language, always-on event stream or performance estimates.

**Evaluation.** Give independent reviewers unfamiliar variants, rotating the order of three setups: source + rust-analyzer + Cargo/tests, the same tools with v2.1.5, and the proposed card. Include an intentional quarantine, a no-change control, stale evidence and missing observations. Require a decision, cited path and boundary. Compare false approvals, unnecessary refusals, correct decisions per hour, time to first useful answer, additional index time/bytes, cold and warm query latency and instrumentation overhead. Stop if a short source excerpt plus the existing card performs as well. The cheapest first trial is the two destination fields in card 1.

**Open question:** Can the maintainer supply the retryable error class and authoritative next reader cheaply enough to distinguish a lost batch from deliberate quarantine? If not, show the destination and ask; do not guess policy from field names.

## Reading ledger and limits

Two passes through all 19 assigned files, including tables, diagrams, rejected alternatives and endings. Ranges are inclusive in the supplied Wandlore archive. I revisited clipped passages in smaller chunks. No known assigned section omitted.

| Documents and lines | Main contribution and caveat |
| --- | --- |
| LR-0000 1–71; LR-0008 1–243 | Ownership, constraints and review across roles; the adoption journey and timings are hypotheses. |
| LR-0006 1–390; LR-0006A 1–190 | Dense DDL, obligation keys, decisions 0–8, demos, estimates, requirements 001–016, test matrix and open questions. The proposed test graph and pending checks are not shipped evidence. |
| LR-0007 1–593; LR-0009 1–105 | Decision reversals, branch-count failures, identity collisions, missing obligations, D1–D7, T1–T6, S1–S4 and P1–P5. A SQL completeness check cannot replace path analysis. |
| LR-0013 1–145; LR-0013A 1–83 | Corpus plan and provenance, requirements 001–006; the matrix says passed while quality-gate result cells say pending. No independent rerun. |
| LR-0014 1–165; LR-0015 1–192; `research/lr15-rust-patterns/LR15-PATTERNS-JOURNAL.md` 1–90 | EV-01–09, evolving theses, ten idiom domains and two census passes. Frequency cannot establish safety, speed or dispensability. |
| LR-1001 1–236 | Lessons 001–003: copies, publication order and observable effects. |
| `archive/archived-LR-` 0001 1–97, 0002 1–91, 0003 1–33, 0004 1–41, 0005 1–71 | Diagnostic witnesses, effect boundaries, placement/cleanup, detached tasks and early graph alternatives. Not independent compiler benchmarks. |
| `archive/archived-LR-` 0010 1–51, 0011 1–81 | Prior-art and comparison matrices. Novelty claims not independently checked. |

I did not follow external links, reproduce the underlying censuses, run the proposed Rust pairs or collect runtime traces. The release experiments above establish what the existing snapshots expose, not that a new extraction pass is feasible at workspace scale.

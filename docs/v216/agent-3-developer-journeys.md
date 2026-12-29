# Can the next Rust maintainer tell why this change was safe?

Agent 3 · Developer journeys, review and handoff · [Review prompt](wandlore-rust-review-prompt.md) · [Candidates](candidates.md)

**Vision:** Let a Rust programmer start at a consequence, follow one value to the branch that decides it, and leave the next reviewer a small, repeatable check that can overturn the decision.

Consider a pull request that shrinks a write pool and increases the batch size. Both changes work alone. The combined version fits in RAM. Every write finishes at the device. The worker still hangs: the code that frees a page runs only when a page is already free.

Imagine reviewing the fix a month later. Someone wants to move an expensive poll below an early return. **Why must that line stay above the guard?** A useful answer shows a turn with zero free pages and three finished writes, points to the return, and tells you whether another worker could collect them. That last question could reverse the decision. It belongs in the handoff.

This is an example from a finite model, not a reported Rust bug. I would test the idea first on a much cheaper question that already exposes a problem in a real release: *Does this build even contain the write I am relying on?*

## 1. Build first: follow a value to the edge of what the compiler knows

**Decision.** A firmware reviewer sees a test of `send` returning `Some(28)` for `[7]`. Can they count this as a check of the register write? No. The return value is identical with that write compiled out.

**Proposed first ten seconds** of `parseltongue inspect send` when the current selection is known. This is a mock-up, including the explanation, not v2.1.5 output.

```text
simulate:register-probe:lib · current index · tests excluded
Some(28) does not require a register write.
src/lib.rs:6 first byte 7 → :7 passes limit → :10 widen and shift → :15 Some(28)
:13–14 ignores reg. The call at :12 is in the default build, not this one.
Limit: rust-analyzer covered defaults only. No device observation.
Next: compare :11–14 with the two build rows below; ask for a target run if needed.
```

**Baseline I ran.** Linux x86-64 `parseltongue 2.1.5` with embedded codebase-memory and rust-analyzer; repository reference `ee105292308477616b6b3d21efa97e63ff7e1a82`. I checked `--version`, `--help`, `schema`, `sql` and the following read-only inspections against existing probe indexes. The repository revision is **not** the probe's revision.

| Command and probe | What was actually available |
| --- | --- |
| `parseltongue inspect send --no-hints` in `no-std-graph-probe` | Both library configurations. MIR `implicit_try` at `src/lib.rs:6`; `write_volatile` at `:12` only under defaults. No query build selector in the release. |
| `parseltongue sql 'select * from v2_index_metadata'` there | Both current, rustc `1.100.0 (0ef1bc386 2026-11-09)`, effective features `[]` and `["simulate"]`, library tests skipped. Both analyzer statuses `default_features_only` on `simulate`. Null `git_rev`; no target triple or profile in these metadata rows. |
| `parseltongue inspect twice --no-hints` in `generic-compiler-instance-probe` | Current `default:generic-probe:bin:generic-probe`. Five of eight incoming sites displayed, `truncated=true`; one outgoing `Add::add`, `no_mir_edges`. Source `src/main.rs:6–13` has seven argument types, including two `u32` sites. Neither eight emitted functions nor five callers follows from that display. |

**Repeat the distinguishing check.** In the first indexed probe, run this v2.1.5 query. It starts with indexed targets so that a build with **no** matching edge still gets a row.

```sh
parseltongue sql "WITH builds AS (
  SELECT m.index_attempt_id, m.ra_lsif_status, m.features_csv,
         j.value->>'build_config' AS build_config
  FROM v2_index_metadata m, json_each(m.target_coverage_json) j
  WHERE (j.value->>'status') = 'indexed'
)
SELECT b.*, e.line_start, e.owner, e.evidence_source
FROM builds b LEFT JOIN v2_edges e
  ON b.build_config = e.build_config AND b.features_csv = e.features_csv
 AND e.owner_short = 'send' AND e.target_short = 'write_volatile'
WHERE b.build_config IN ('default:register-probe:lib', 'simulate:register-probe:lib')
ORDER BY b.build_config"
```

| Result I got | Attempt | Analyzer LSIF | Matching call |
| --- | --- | --- | --- |
| `default:register-probe:lib` | `attempt-1798187889486` | `ok` | `register_probe[a46d]::send`, line 12, `rustc_thir` |
| `simulate:register-probe:lib` | `attempt-1798187909511` | `default_features_only` | NULL |

NULL means **no matching row**. The complementary `cfg` clauses in `src/lib.rs:11–14` explain the exclusion. A failed or skipped target would disappear from this query, not earn a negative verdict. Check the requested set against metadata first. Short names and the metadata association work for this tiny fixture; `v2_edges` has no `index_attempt_id`. They are not safe general join keys. In the eleven raw `send` edges, even the MIR owner `send` and the THIR owner `register_probe[a46d]::send` differ in the default build. A join by exact owner text loses the `?`; a join by short name invites unrelated functions.

**Counterexample and trial.** Keep the same successful return in both builds, with a valid aligned register location in hardware mode. The default path takes the first byte, rejects values above 100, widens to `u32`, shifts left two and passes that value to the volatile store. Empty input exits through `?`; `[101]` returns `None` before the store. Those are source deductions, not executions. Test all three inputs in an isolated harness. An observed change to a test memory cell establishes that observation only; device acceptance needs an appropriate independent observer and a device contract. Switch build order, remove the feature index, and supply a trace for the wrong binary. Require, respectively, the same answer, **coverage missing**, and **observation inapplicable**. A wrong-build approval or suppressing the positive rustc fact because the analyzer missed it fails the trial.

**Origin and cost.** LR-0021 F21–F24 separates submission, return of access and authority to reply; LR-0035 J4 proposes parity across model, simulation and hardware. Critique-16, “What the proposal overclaims,” explains why common assumptions can mislead all three. Start with selection, spans and coverage, then add the smallest local value trace. The [repository's audit example](candidates.md#what-can-the-graph-establish) is a second control: the [call at line 48](../../test-fixtures/fixture-2/codec-core/src/lib.rs#L48) survives even when [the body discards the argument](../../test-fixtures/fixture-2/codec-core/src/lib.rs#L71-L74). Test whether showing the body suffices before paying for general effect analysis.

## 2. Investigate next: who gets the work back when the queue is full?

**Decision.** A storage maintainer asks, “After an uncertain close, may this function return an error and forget the writer?” A retryable close can return a usable writer. An uncertain outcome may instead require a lookup before anyone retries. Losing the distinction can lose an upload or publish it twice.

**Origin.** LR-0021 §§3.16, 5.3, 7.1 and 11.1 propose a failed-close test. There is a revealing gap in §7.1: the program passes `duty` into enqueue, matches `QueueFull { queue_id }`, then uses `duty` again. Which operation returned ownership? F19 calls a full queue an early refusal, but this caller already owes an outcome. A Rust channel's returned error payload makes that question concrete.

**Pair to try, not run.** Use ordinary `std::sync::mpsc::SyncSender<Recovery>` where `Recovery` is non-`Copy`, its destructor does not recover the operation, and the application requires an identifiable recovery owner. Let `Failure::Unsent` hold a `TrySendError<Recovery>`. Try these alternative bodies in `handoff(tx, duty) -> Result<(), Failure>`:

```rust
// A: caller gets the payload, including on disconnection.
tx.try_send(duty).map_err(Failure::Unsent)

// B: caller gets a reason, but no payload.
tx.try_send(duty).map_err(|_| Failure::Busy)
```

Both attempt one send, both can return `Err`, and both would pass a happy-path send test. A rustc diagnostic need not object to B. My untested baseline prediction: `inspect handoff` may distinguish the closure or drops, but won't say who now owes recovery. A's caller can still lose the payload in a subsequent error conversion. Even an accepted in-memory send does not establish durable recovery.

**Proposed first answer** for an illustrative `upload.rs` fixture:

```text
default library · upload.rs:18 Unknown(op, duty) → :24 try_send → :25 Full(duty)
:25 Busy drops this recovery value. No transfer on this arm.
Assumption: dropping Recovery does not resolve op. External journal unknown.
Next: fill the one-slot channel and check which op the caller receives back.
```

**Evidence.** Start with expected outcomes from the selected signature and a maintainer-supplied rule about what counts as settling that operation. Follow MIR places, projections, moves and drops through each successor, including `?`, closures, unwinding and the caller's next conversion. Store the originating operation separately from each retry and slot generation. Join each expected payload to its disposition **on that path**. Counting two transfers in mutually exclusive arms falsely rejects good code; counting one transfer from a producer with two outputs hides the missing one (Critique-14 §3B; Critique-15 §4). An opaque destructor, unexamined cancellation point or unknown abort/restart policy leaves the corresponding claim open. A destructor call alone cannot supply a commit receipt.

**Trial and priority.** Seed committed, retryable, retry-budget exhausted, full and disconnected cases. In A recover the original operation from the returned error; in B show exactly where it is lost. Add a caller that discards A's error and another with independent journal recovery. Change the contract to include `Unknown` under an existing wildcard arm: reopen dependent conclusions even if compilation stays green. Fail if the tool certifies A end-to-end, condemns journal recovery without looking, or combines dispositions from different arms. Try one function and its immediate caller before paying for workspace-wide interprocedural tracking. Compare against a typed Rust API, exhaustive matches and a focused channel test. No claim that v2.1.5 already performs this check.

## 3. Defer general replay; test a five-turn handoff now

**Decision.** Can a reviewer approve both tuning changes without stranding accepted work? The Rust pair below keeps the same calls. The baseline hypothesis is that inspecting callees alone cannot explain progress; no Rust scheduler trial was run.

```rust
// A: each invocation terminates.
if pool.is_full() { return; }
collect_ready(pool);
submit_batch(pool, limit);

// B: same calls, different first decision.
collect_ready(pool);
if pool.is_full() { return; }
submit_batch(pool, limit);
```

**Proposed first answer:** “In A, the full-pool return skips the only collector. On turn 3 three writes are ready and none is collected. In B all three are collected. Model only. Next: check for another poller and replay with one reader still holding a page.”

**Origin and witness.** Critique-16 K2–K4 and “The reproducible model”; Critique-17 “The DuckDB experiment”; LR-0035 `J2_cm`. Assume continuous demand, five pages, three submissions per turn at most, ready exactly two turns later, one collector that drains all ready writes, no other holders. This is the archive model worked through by hand:

| Turn | Free at entry in A | Ready | A collects | A submits |
| --- | ---: | ---: | ---: | ---: |
| 1 | 5 | 0 | 0 | 3 |
| 2 | 2 | 0 | 0 | 2 |
| 3 | 0 | 3 | 0 | 0 |
| 4 | 0 | 5 | 0 | 0 |
| 5 | 0 | 5 | 0 | 0 |

The first disagreement is turn 3. The evidence for a permanent stall **in this deterministic model** comes later: identical complete states at turns 4 and 5, zero intervening collections. The model stores a remaining delay per occupied page, not just a queue length. Its guard requires `pages > batch × delay`; equality fails. The archive reports 83/128 stalls for A and 0/128 for B, not production probabilities. Critique-17's different 16-combination query has only one choice meeting both objectives under its budget. Neither exercise measures real throughput.

**Trial and limits.** Link a guard's return successor to the skipped collection site and the pool it replenishes. Ask who else can release that same pool. Record the workload, scheduler version, capacities, service opportunities, state and transition order. Test `(pages,batch) = (7,2), (5,2), (7,3)` as progressing controls, `(5,3)` as the stall and collect-first as repair. Reduce delay to one and the original combination should progress. Introduce an unmapped callback: withdraw “only collector.” Add a bounded credit-return queue: a second worker can itself block. Fail if a cycle alone earns a deadlock verdict or if the new schedule receives completions for submissions it never made. Regenerate dependent events; never replay live side effects.

**Cost decision.** A hand-written deterministic Rust test might teach this better than a simulator. Compare it first. General replay adds state-space limits, maintenance after refactors and observer overhead. Stop at the source explanation if the next reviewer predicts an unseen schedule equally well without it.

## What the next shift actually receives

One explicit export from `inspect`, not a recording of edits. Keep Rust and Cargo authoritative. Make the small answer a view of detailed, queryable DuckDB facts:

1. **Select.** Record the question, saved source and dependency identity, toolchain, effective Cargo selection, platform, profile, panic mode, tests, collection attempt and per-producer coverage. Group package targets under that selection so a downstream caller need not share the defining crate's label. Never silently choose the most recent of incompatible builds.
2. **Trace.** Keep producer-native identities with an explicit mapping to a snapshot-scoped definition and, where known, compiler instance. Store call site, expansion, span, MIR block, statement, successor and place. Derive paths on demand with matched call/return context and consistent branch predicates. Workspace → crate → file → function → line should drill from a count of distinct sites to the same witness, including the omitted count. Unknown dispatch or exhausted bounds are visible; display truncation and incomplete analysis are different.
3. **Challenge.** Attach optional run events by artifact, session, run, producer and sequence, with causal parents, logical operation, physical attempt, queue, slot and generation where relevant. Deduplicate identical events; flag conflicts and gaps. An old completion cannot settle a reused slot. Nor does rejecting the event establish that the device stopped writing. A complete counterexample in a captured prefix can disprove a claim; no whole-run pass follows from a partial trace.
4. **Recheck.** Include the exact query, one counterexample, a passing control, bounds, contract version, unresolved question, responsible owner and next check. Compare the independently expected evidence with applicable rows, not just successful rows. LR-0021 §5.2 selects proof strength but matches only the obligation ID after filtering by candidate and status. That alone does not enforce the required strength or current assumptions. Recheck absence too: a newly added collector changes a conclusion without modifying the old collector. On failed refresh show the last good answer as prior evidence, never current.

The handoff test comes from LR-0035 `J5_jo`, `J5_s3` and Critique-18:615–776. Remove the author and chat. A second person must locate the prior record by identity and position on retained storage, **without resending it**. Substitute an empty volume at the same path; the check must refuse recovery without initializing anything. For Parseltongue, substitute a different binary at the same path. Could the next reviewer still distinguish what was checked from what merely has the same name?

## What changed on the second reading

- **I first wanted a complete path to success.** Critique-17's two joins and Critique-16 K1 changed that. An I/O error can end device access but leave the write unresolved; a durable write can still have readers. Display the answer to *reuse*, *reply* or *delivery* separately.
- **I first treated the failing turn as the proof.** K3 and the appendix distinguish the first skipped collection from the later repeated state. Critique-17 experiment 9 also invalidates replaying a captured suffix unchanged. The most useful handoff is the point where a reviewer can change one assumption and predict a different result.
- **Reject automatic promotion of an incident into a universal rule.** LR-0035 `J6_hs` treats a turn boundary as quiescence, while `J3_dma` explicitly carries device tickets across turns. `J5_ok` also overstates what replacement with a retained disk proves. Critique-18:660–664 rules out inferring power-loss survival. Keep the failing fixture and its safe control; do not promise permanent immunity, a new language or automatic edit history.

## Reading ledger and limits

Two passes through the assigned material, including examples, tables, code and diagram labels. The second pass worked back from handoff to the draft. I recovered truncated first-pass material including Critique-16:974–979. `C` below means `Astra-Critique/Critique-*.md`.

| Coverage | Most useful challenge for Rust |
| --- | --- |
| `LR-0021-wandlore-agent-coding-spec.md` 1–2136, §§0–11, F01–25, six worked programs | Branch-specific responsibility, failed close and expiry. Does the error actually return ownership? |
| `LR-0035-wandlore-end-to-end-user-journeys.drawio` J0–J6 | Parsed all 175 nonempty XML labels, including connectors: 33/27/30/22/22/22/19. Follow intent → zoom → proposals → checks → run → recovery → review. Labels, not rendered geometry. |
| C11:1–125; C12:1–129 | Regrouping saturating `i8` addition changes 107 to 120; a pool cap does not enforce a message limit. Show one decision at a time rather than requiring several diagrams. |
| C13:1–47; C14:1–48 | Reviews of different proposed drafts, not the checked-in v0.1. Missing loop exits, lost leases, global counts and incomplete signature checks undermine reassuring reports. |
| C15:1–238 | Eight 64-byte views can pin 32 KiB. Copying can free eight pages while increasing reserved memory. Does the consumer require the original address? |
| C16:1–1118 | First use through reproducible model, including storage, aggregation, booking, event gaps and ten probes. A lost request and a lost reply can look identical locally. |
| C17:1–1104 | Five views, four workspace options, twelve experiments and DuckDB comparison. Individually good changes can stall together; rejecting every bad partial combination can discard the winning design. |
| C18:1–988 | Authoring, reference rehearsal, installation, replacement, rollback and product study. The first incompatible durable record can end rollback eligibility before anyone changes executables again. |

Release cross-checks: [README](../../README.md) lines 220–309, 358–445, 460–491 and the [original candidates at ee1052923](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/ee105292308477616b6b3d21efa97e63ff7e1a82/docs/v216/candidates.md) lines 1–368, especially 242–269, 288–328 and 349–368. The external probe indexes are not bundled here. No rebuilding, indexing, hardware exercise, broker deployment, benchmark, archive script execution or user study. The SQL result above is mine; scheduler counts are the archive's. Proposed screens and Rust pairs are trial designs.

**Unanswered question:** Can an unfamiliar maintainer identify the *other* path that releases a resource cheaply enough to keep the “only collector” assumption trustworthy as callbacks and features change?

Run matched unfamiliar tasks with source tools and Cargo, then with v2.1.5, then a hand-assembled answer using identical evidence. Rotate order. Hand the result to a fresh reviewer without chat, change one assumption and ask for a prediction before revealing the outcome. Count correct independent decisions per total human hour, false approvals, unnecessary refusals, time to first useful answer, mapping upkeep, cold collection, warm query latency, retained bytes and trace overhead. If the scoped SQL and a Rust test tie the richer interface, ship the recipe.

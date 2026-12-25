# Agent 1 · What must be true before this line runs?

Data and control paths, memory budgets, `no_std`, device buffers and synchronization. A review of Wandlore LR-0012 and LR-0012A for Parseltongue v2.1.6.

[Review prompt](wandlore-rust-review-prompt.md) · [Candidates](candidates.md)

## Summary

An old completion for slot 7 arrives after the driver has given slot 7 to a new request. **Can we mark the new request ready?** Both handlers below compile. Both call exactly the same publishing function. Only one compares the generation. Even that comparison cannot tell us whether the old transfer has stopped.

**Vision.** Parseltongue should let a Rust programmer point at the line that publishes success, wakes a waiter, frees a buffer or writes a register, and see what was checked on the way there, in which build, and what no compiler fact can settle.

I read both documents end to end twice. Three candidates came out of it.

| # | Question a programmer asks | Status against v2.1.5 | Priority |
| --- | --- | --- | --- |
| 1 | Which checks stand between entry and this call? | Measured gap. Two callers have the same call shape but different guards. | Build first |
| 2 | When this function returns success, did the effect happen in this build? | Partly answered today. The call is separated by build. The link to the return value is missing. | Build with 1 |
| 3 | If this future is dropped here, what might a device still be using? | Untested hypothesis. I have no async fixture. | Investigate next |

Candidates 1 and 2 share an experiment: keep the branch structure and the operands that feed decisions inside one function, per build. For 2 we also need the value assigned to the return place. I have not checked how much of that the indexer already holds internally.

**Reject:** bringing Wandlore's eight words (`mark`, `wait`, `term` and the rest) into Rust as annotations or schema columns. **Defer:** a general memory budget view. A fixed pool can have a known ceiling; actual retention across outstanding requests needs more evidence.

## What was read and what was run

| Item | Detail |
| --- | --- |
| LR-0012 | Lines 1–1814, 50,953 words. Two passes in bounded chunks. |
| LR-0012A | Lines 1–275, 4,501 words. Read twice. |
| Truncated output | Long tables and dense prose exceeded terminal previews. Recovered cut material with narrower reads; no known missing range in the allocation. |
| Parseltongue | v2.1.5 Linux x86-64 release binary. Repository at `ee105292308477616b6b3d21efa97e63ff7e1a82`. |
| Compiler | rustc 1.100.0, as recorded in the index metadata of both probes. |
| Commands run | `--version`, `--help`, `schema`, `inspect`, `sql`. All read-only. |
| Probes | Two small crates that already existed in the shared workspace with a current index. I did not create, build or index them. |

**Not read.** Linked documents were outside my allocation: LR-0000, LR-0006, LR-0006A, LR-0008, LR-0021, the numbered critiques, the 66 compiler diagrams and every external link. Where LR-0012 summarises them, I am relying on its summary.

**Not verified.** The archive distinguishes guesses, reported figures and experiments (lines 20, 41, 276, 665, 962, 1034, 1565). I did not reproduce its measurements or use them as forecasts for Rust.

## Reading ledger

Line numbers refer to LR-0012 unless marked 12A. Kinds: V vision, M mechanism, R result measured by someone else, C claim still to test.

| Lines | IDs | Kind | Core idea | Rust question it becomes |
| --- | --- | --- | --- | --- |
| 1–126 | Priority legend, OQ-224–242 | V, C | Database design, copies, waits and RAM. Line 66 challenges universal speed claims. | Can the comparison keep the workload and guarantees fixed? |
| 127–141 | OQ-244, 245 | M | A check can expire before its use. A buffer returns to the pool only after the device reports done. | Which check guards this action, and is it still valid at the action? |
| 142–255 | OQ-246–273 | V, C | Browser workloads, RAM, rebuilds, runtimes and hardware. | Is a benefit from changing the design or the compiler? |
| 256–272 | OQ-274–281 | C | Agents read files and grep. A signature line should say what is true on return. | What does `Ok` mean at this return? |
| 274–285 | OQ-282–287 | R (constructed) | Python and DuckDB simulations. Of 56,280 edit pairs, 1,152 broke promises and calls alone exposed 96. | What do two otherwise unrelated callers charge to the same pool? |
| 287–329 | DEC-07–20 | V | Prototype choices, deferred verification and implementation routes. | What can we answer without a new compiler? |
| 330–363 | Call sheet, DEC-21–23 | M | A clone may share or copy. Syntax cannot tell which. | Is this a view or a copy, and what does it pin? |
| 366–391 | DEC-25–38 | M | Read-only report on existing Rust first (DEC-26). Unchanged caller text with a changed driver (DEC-27). Refused buffer returned once (DEC-29). Charge per backing allocation (DEC-32). | Matches the driver experiment in [Candidates](candidates.md). |
| 393–404 | DEC-39–44 | R | Bug classes that compiled cleanly in Rust: CPU work on an I/O runtime, commit on a read-only handle. | Type checks passed. The decision still went wrong. |
| 408–441 | Upgrades 1–4 | M | Scope changes the unwrap count from 77,447 to 3,559. A local pass is a hint. | Always state scope. Never promote a cached answer. |
| 444–550 | DEC-45–66, OQ-01–10, 32–46 | V | Permitted differences, minimalism, explicit transfer at suspension (DEC-50). | What is live across this `.await`? |
| 551–587 | OQ-47–67 | M | Print assumptions. Each gate must reject a known-bad case. Unknown fails. | Each query needs a planted case it must catch. |
| 589–662 | OQ-68–97 | M | Behavior, tests, agent authoring and architecture. | Can a reviewer query compiled code separately from a test double? |
| 663–801 | OQ-98–151 | C | Six cross-graph checks, language precedents and upgrades. | Which sites must a path pass through? |
| 730, 1044 | OQ-124, 172 | Conflict | A tick boundary is called a clean swap point. Later challenged, because a device may still hold a buffer. | An `.await` is no proof the device is finished. |
| 802–991 | OQ-152–161, notes | M | Several levels of explanation. A receipt for a prefix must not authorise the whole. GPU costs versus guarantees. | What should `inspect` show before the detail? |
| 992–1029 | OQ-162–169 | M | Five verdict strengths. Saved, not saved, unknown. Leak the buffer when a cancel is unconfirmed. Record absences. | An empty result needs its searched scope. |
| 1032–1205 | OQ-170–174 | Conflict | Storage and buffer are separate facts. The document's own samples merge them (1139–1152). The scorecard is not evidence (1195). | Report two answers, never one. |
| 1207–1244 | OQ-175–183 | M | Safety facts and speed facts. Moves are never silent. Valid Rust memory can be unreachable by a device. | Largely outside what a compiler fact can show. |
| 1246–1379 | OQ-184–192 | M, R | Eight recurring questions sorted from 78 diagrams, with source in Redis, PostgreSQL, Kafka and nginx. | Candidate 1. |
| 1381–1556 | OQ-193–198, withdrawn text and scale guardrail | V | Memory safety is the floor. Against Rust, legibility has to win, and that is untested. | Parseltongue's own bet. |
| 1557–1571 | OQ-199–203 | R | One Rust log server. A memory number must say what it counts. | Why the memory view is deferred. |
| 1573–1676 | D01–D66, OQ-204–209 | M | D51: rustc already keeps a graph that is hard for people to query. Build the tool first. | Direct support for this product. |
| 1678–1743 | OQ-210–223 | V | Facts with a source: proved, checked while running, assumed. Planned against actual. | Keep the source label on every row. |
| 1745–1814 | DEC-67–74 | C | Removal test. Retained frames (1753), estimates of compile time and memory. | Can a tool find a pinned allocation without a new type? |
| 12A 1–275 | Whole file | Map | Four root forks, eight stages, eight contradictions, seven blind spots. Covers DEC-07–74 and OQ-01–111 only. | The blind spot at line 249 is the debugging experience when a gate fails. |

**Densest passages.** Lines 462–487 are a single table whose cells run to several hundred words each. Lines 1050–1205 mix another author's unsupported ratings with the reviewers' corrections. Lines 1573–1650 pack 66 separate ideas into single bullets. I read each of these line by line on the second pass.

## Why the archive matters for Rust

LR-0012 is a backlog for a new language. I am not proposing one. What transfers is its list of decisions that stay wrong after the code compiles.

The strongest passage is lines 1255–1316. The archive describes Redis keeping its written position and its confirmed-on-disk position as two plain integers. Kafka checks, registers, then checks again so it cannot miss a wake-up. nginx uses one extra bit to detect an event for a connection that already closed. The archive's own reading (line 1314) is that strong systems already hold these rules in comments, assertions and integers, where a compiler cannot check them as one design.

Rust does not change that by default. A `u64` offset is a `u64` whether it means written or saved. The archive also lists failures that compiled cleanly in Rust (lines 393–404). A transaction on a read-only table could still report success.

The archive is equally clear about its limits. Line 1359 says the `mark` idea is disproved if ordinary Rust wrapper types catch the same mistakes. Line 1634 (D51) says to build a tool on Rust's own data first if it can answer the same design questions. That second line is the case for Parseltongue, so I treat the two as tests for every candidate below.

12A lines 129–136 set fine-grained ownership against tracking just the duties that cross an external boundary. Take the latter as a starting point. Lines 156–165 split SQL rollups from branch analysis. Keep both queryable, but do not ask a count to prove ordering. Lines 183–185 and 236 disagree on C11 versus a `no_std` Rust backend. Neither is a prerequisite: a `no_std` crate is already inspectable, as probe B shows.

## Baseline: what v2.1.5 returned

### Probe A · two guards, one call

```rust
pub struct Ticket { pub slot: u8, pub generation: u8 }

pub fn slot_only(pending: Ticket, done: Ticket, ready: &mut bool) {
    if pending.slot == done.slot {
        driver::publish(ready);
    }
}

pub fn checked(pending: Ticket, done: Ticket, ready: &mut bool) {
    if pending.slot == done.slot && pending.generation == done.generation {
        driver::publish(ready);
    }
}
```

`parseltongue inspect publish --full --no-hints` returned two incoming calls, both `direct_fn_def` from `rustc_thir` in build `default:completion:lib`, at `src/lib.rs:12` and `:18`. The hazards section for `publish` was empty with `l2_status: no_mir_edges`. Freshness was `current`. The library uses `#![no_std]`, no features enabled; the host binary was also indexed, the library test skipped.

A query over `v2_edges` for the two callers returned one row each. Apart from the owner, line and column, the rows are the same.

**Nothing in the output separates the caller that accepts a stale completion from the one that rejects it.** An existing MIR dump (`completion.mir:36–45,65–81`) shows the difference: `slot_only` reaches `publish` after one comparison on field 0, and `checked` after a second comparison on field 1. I did not generate that dump and cannot confirm the command that produced it. The sink is deliberately plain: `src/driver.rs:2` assigns `*ready = true`.

The probe's `src/main.rs:4–15` loops over 16 ticket pairs. I enumerated the same domain in v2.1.5 DuckDB using `parseltongue sql "<query>" --format tsv --no-hints`:

```sql
SELECT count(*) AS cases, count(*) FILTER (WHERE s=t) AS slot_only,
       count(*) FILTER (WHERE s=t AND g=h) AS checked,
       count(*) FILTER (WHERE s=t AND g<>h) AS stale
FROM range(2) p(s), range(2) pg(g), range(2) d(t), range(2) dg(h)
```

Result: `16, 8, 4, 4`. The four extra publications are the same slot with a different generation. This tests the predicates, not the executable. I did not run the binary.

### Probe B · a `no_std` register write behind a feature

```rust
#![no_std]
pub unsafe fn send(packet: &[u8], reg: *mut u32) -> Option<u32> {
    let sample = *packet.first()?;
    if sample > 100 { return None; }
    let scaled = u32::from(sample) << 2;
    #[cfg(not(feature = "simulate"))]
    unsafe { core::ptr::write_volatile(reg, scaled) };
    #[cfg(feature = "simulate")]
    let _ = reg;
    Some(scaled)
}
```

`parseltongue inspect send --full --no-hints` returned nine outgoing calls. Eight are four targets repeated across both builds. The ninth, `core::ptr::write_volatile` at `src/lib.rs:12`, appears only under `default:register-probe:lib`. One grouped `implicit_try` hazard at line 6 has count 2. Test targets were `skipped_not_requested`, and `ra_lsif_status` was `default_features_only`. The code excerpts omit comments and blank lines; locations refer to the probes.

**The shipped tool already separates the register write by build, on a `no_std` crate.** What it does not say is that `simulate` returns `Some(scaled)` with no write, or that both builds have two earlier exits returning `None`. That requires reading source or MIR, not just comparing calls.

### Repeat the build check today

In an index of probe B (package `register-probe`, Rust 2021, `simulate = []` feature), use the same `sql` command with this query. A direct `USING(build_config)` join failed: that column is on `v2_edges`, **not** on `v2_index_metadata`. The target list is nested. Starting from coverage keeps a skipped target visible even when it has no calls.

```sql
WITH scope AS (
  SELECT m.features_csv, m.freshness, m.index_attempt_id,
         j.value->>'build_config' AS build_config, j.value->>'status' AS status
  FROM v2_index_metadata m, json_each(m.target_coverage_json) j
)
SELECT s.build_config, s.status, s.freshness, count(e.owner) AS facts,
       count(e.owner) FILTER (WHERE e.target_short='write_volatile') AS stores
FROM scope s LEFT JOIN v2_edges e
  ON s.build_config=e.build_config AND s.features_csv=e.features_csv
 AND e.owner_short='send'
GROUP BY ALL ORDER BY 1
```

| Actual result, all `current` | Status | Facts | Store call rows |
| --- | --- | ---: | ---: |
| `default:register-probe:lib` | indexed | 6 | 1 |
| `default:register-probe:lib-test` | skipped_not_requested | 0 | 0 |
| `simulate:register-probe:lib` | indexed | 5 | 0 |
| `simulate:register-probe:lib-test` | skipped_not_requested | 0 | 0 |

The extra fact per indexed library is MIR's `implicit_try`. The two skipped zeros mean **not inspected**. To find the one store, select `e.owner, e.target, e.file_path, e.line_start, e.col_start, e.evidence_source` instead of the counts and drop the grouping. It is `rustc_thir`, line 12, column 14. Short names are only selectors in these unambiguous toy crates. Neither probe establishes the target triple, profile, panic mode, actual shipped binary or execution. The release executable's host architecture is not the crate's target.

## Candidate 1 · Which checks stand between entry and this call?

| Field | Content |
| --- | --- |
| Decision | An on-call engineer reviewing a completion handler asks whether a late completion for a reused slot can mark a new request done. Overlooking that route can publish unfinished data. |
| Origin | `term`, lines 1262, 1306 and 1363: reused slots, reopened connections and replaced leaders all need an old message recognised as old. `wait`, lines 1307 and 1361. Stale authority, line 278. Dissent at line 1363: a small counter can wrap, and rejecting an old message does not stop a device writing to old memory. |
| Baseline | Measured in probe A. Same call shape for both callers, no operands or branch outcomes. |
| Counterexample | `slot_only` and `checked`. Same callee, same call edge kind, same types. The `Ticket` type carries a generation in both, so a wrapper type alone does not catch it. A test that never reuses a slot passes for both. |
| Proposed answer | "`default:completion:lib` · `src/lib.rs:12` publishes on slot equality alone. Line 18 also requires both generations to match. This checks the tickets, not the device. Next: try pending `(0,1)` against done `(0,0)` at line 11." |
| Evidence | For one call site in one build: the branches that every path from function entry must take to reach it, and the places each branch compared, down to the field. Key: build, owner, basic block. Source label: `rustc_mir`. |
| Limits | One function body only. A check made in a caller, behind a trait object, inside a macro-generated helper or in another crate is not seen. The answer must say "no check found in this body", never "unchecked". |
| Priority | Build first. It is the smallest fact that changes a review decision in a measured case. |

**Trial.**

| Case | Setup | Expected |
| --- | --- | --- |
| Positive | Probe A as written. | Two sites, with different compared fields listed. |
| Misleading | Move the generation comparison into a helper that returns `bool`. | The site shows a call result as its condition and names the helper. It must not report "generation checked". |
| Value changed | Compare `pending.generation` with a constant. | The field name appears, but the other operand is not `done`. The output must show both operands. |
| Incomplete | Index with a failed build so only prior rows remain. | Rows are marked as prior. No claim about current conditions. |
| Wake-up variant | Check, register a waker, sleep. Then the same with a second check after registering. | The second version shows a read of the condition after the registration call. |

**The second read matters more than the call count.** Keep two loads and one registration in both variants. Return `Pending` using the first load in one and the second in the other. I modeled five signal times `(1,3,5,7,9)` in SQL: read at 2, register at 4, read at 6, return at 8. With a sticky ready bit and a guaranteed wake for signals after 4, the predicate `NOT (signal < 2) AND NOT (signal > 4)` misses one signal, at 3. Replacing 2 with 6 misses none. Those are constructed results under a single total order. Seeing two loads proves neither that the second feeds the decision nor that the producer published the data correctly. A missing synchronization contract, a changed waker or a competing consumer rules out a claim about progress.

Likewise, a retry can reuse a generation after wrap, and two identical completions can both pass the guard. A one-use right needs a separate consume step. If a handler checks a snapshot, releases a lock and then publishes into the current slot, show the intervening unlock; do not infer that the comparison still holds.

**Falsifier.** If reviewers given plain source and `cargo expand` separate the two callers as quickly and as accurately, the fact adds nothing. Two 4-line functions will not show a difference. The trial needs handlers of realistic size.

**Opportunity forgone.** This competes with the build selector and empty-answer work that [Candidates](candidates.md) lists as first release candidates. I would not put it ahead of those. A dominating-condition row is only trustworthy once the build is pinned.

## Candidate 2 · When this returns success, did the effect happen?

| Field | Content |
| --- | --- |
| Decision | A firmware engineer asks whether `Some(v)` from `send` means the register was written in the build being shipped. A wrong yes ships a simulator build to hardware. |
| Origin | Reply before save, lines 1355 and 1359. A receipt for a prefix must not authorise the whole, lines 881–902. Line 1151: the archive's own sample advances the durable mark on a completion that need not prove a flush. |
| Baseline | Partly measured in probe B. The write appears in one build only. No relation to the return is reported. |
| Counterexample | The `default` and `simulate` builds of `send`. Same signature, same return type, same `Some(scaled)` value. A test that checks the returned number passes in both. |
| Proposed answer | "`default:register-probe:lib` · every local `Some` path passes `write_volatile` at `src/lib.rs:12`. The `None` paths at lines 6 and 8 skip it. Device acceptance unknown. Next: compare the `simulate` row in the coverage query." |
| Evidence | The same branch structure as candidate 1, read forwards. For a chosen return site and a chosen call: on all paths, on some paths, on none. Key: build, owner, return block, call block. |
| Limits | A compiler call site is not an observed CPU store. A CPU store is not proof the device accepted it. The pointer's validity, alignment and hardware mapping come from the caller and the platform contract. |
| Priority | Build together with candidate 1, since it reads the same data. |

**Trial.**

Walk one value: `[25]` supplies byte `25`, passes the `<= 100` guard, widens to `u32`, shifts left by two bits to `100`, then feeds both the default write and `Some(100)`. `[]` leaves via `?`; `[101]` leaves at the explicit check. Neither touches the register. These are source deductions, not hardware observations.

The harder pair keeps the store **in both builds**. Change only `if enabled { write(v) } else { return None }` to `if enabled { write(v) }`, leaving the final `Some(v)` in place. These sketches predict identical call sets even with build filtering. `enabled = false` separates the returns. This pair is proposed, not run.

| Case | Setup | Expected |
| --- | --- | --- |
| Positive | Probe B, `default` build. | All `Some` paths pass the write. |
| Misleading | Probe B, `simulate` build. | No path passes the write. The answer names the build. |
| Partial | Write inside one arm of an `if`, `Some` returned from both. | "Some paths", with the one that skips it shown. |
| Wrong value | Write `sample` and return `scaled`. | The call is on all paths. The tool must not claim the written value equals the returned one. |
| Incomplete | Query a build that was never indexed. | Refuse with the list of indexed builds. No fallback to another build. |

**Falsifier.** If the "all, some, none" label is wrong on any case where panics or early returns from `?` create extra exits, the feature is unsafe to ship. README section 8 already notes that a guard can be reported at a branch join when it is live on any incoming path. The same may-versus-must confusion is the main risk here. Reuse candidate 1's extraction, but budget for tracking return variants rather than a cross-crate effect summary.

## Candidate 3 · If this future is dropped here, what might a device still be using?

| Field | Content |
| --- | --- |
| Decision | A storage engineer adds a timeout around an `io_uring` write. On timeout the future is dropped. Can the buffer be reused? A wrong yes could let the kernel read bytes belonging to a different request. |
| Origin | DEC-29, line 378: cancellation cannot reuse a buffer still held by hardware. OQ-166, line 1013: when a cancel cannot be confirmed, one project deliberately leaks the buffer. OQ-171, line 1042: "is it saved" and "can memory be reused" are separate. OQ-172, line 1044. OQ-245, line 141: the same rule for a graphics chip, in hand-written `unsafe` Rust. |
| Baseline | Untested. I have no async fixture and ran no query. Everything below is a hypothesis. |
| Counterexample | Two futures each retain a buffer handle and pass a pointer to the same low-level submit function. One driver keeps a second owning handle in a pending table until confirmed completion. The other stores only the pointer. Dropping the future drops one handle in both cases. Only in the second is that the last owner, assuming no other references or cleanup. Ordinary successful writes conceal the difference. |
| Proposed answer | "Selected library · the timeout drops the local buffer handle. A pointer to its backing storage reached `submit` before suspension. No evidence yet of who retains it. Reuse: unknown. Durability: unknown. Next: inspect the driver's `submit` and cancellation cleanup for this ticket." |
| Evidence | Join the pointer derivation and transfer to the suspension state, the conditional drop on that state's cleanup route, and any visible retained owner. Key by build, body, suspension, allocation and operation attempt. The cost and availability of these MIR facts remain open. |
| Limits | Dropping a Rust handle is not necessarily deallocation. A custom destructor may drain, transfer or quarantine. An opaque call can copy, retain or reject. No conclusion from the presence of `unsafe`, from a borrowed slice alone, or from the absence of a visible clone. |
| Priority | Investigate next. First hand-label one wrapper and its cleanup path rather than building general pointer tracking. Defer a trace collector until this changes a real decision. |

**Trial.** Use a simulated driver, not a live dangling pointer. Log a logical lease. Accept, delay completion, time out, drop, then try to recycle the slot. Require a witness to last-owner release before terminal confirmation in the pointer-only model. The retained-owner model must show the pending entry, not label the local drop an early free. Replace the driver with an unresolved trait call and expect `unknown`. Refuse a submission before handoff and require one return to the pool, not a second one on cleanup. Try panic with unwind separately from abort; do not promise cleanup on abort.

| Evidence for this exact attempt | Can the pool take it back? | May the caller report the whole write saved? |
| --- | --- | --- |
| Driver confirms transfer has stopped and returns exclusive ownership; flush result missing | Yes, for device use; other leases still matter | Unknown |
| Same return, durable receipt for only a prefix | Same | No full-range receipt |
| Cancellation requested, no confirmation | Do not recycle; retain or quarantine and charge it | Unknown |
| Storage receipt covers the right object, version and byte range; no evidence all users released this buffer | Unknown | Only under the named storage guarantee, with any required authority still valid |

A retry gets a new attempt. Link observations by `(binary, run, queue, operation, attempt, slot, generation)` and keep allocation identity separate. Deduplicate event IDs, reject stale generations and foreign binaries, and treat missing sequence ranges as gaps. A matched terminal event means only what the specific driver contract says. If the producer lied about persistence, the join still succeeds; LR-0012:278 reports this failure in its constructed broker. Never turn an observed success into a guarantee for all schedules.

**Falsifier.** If an established owning wrapper plus its documented cancellation guarantee lets reviewers settle the question just as reliably, recommend the wrapper. Line 141 raises the same objection for graphics. Merely finding an `unsafe` block will not separate the two drivers above.

## One queryable graph, not one verdict per function

Keep `inspect publish` as the front door. Show the selected current build, one contrasting site and the scope limit first. If there are several builds and no unambiguous selection, label the choices rather than merging them. Reproduce a disputed answer by sharing the build, source locations, query and witness, not the conversation.

**Proposed additions, not release tables:**

| Store | Minimum information | Derive when asked |
| --- | --- | --- |
| Build and body | Current saved input digest, compiler/options, Cargo package and target, effective features, tests, triple, profile, panic strategy, attempt; full owner, MIR phase and instance when available | Which evidence belongs together. Never treat generic MIR as a specific optimized binary. |
| Location and steps | Body, block, statement index, source span and macro context; successor with branch value, normal return, unwind or cleanup kind | Entry-to-site path and alternate exits. |
| Values | Definition and use of local plus field projection, operand origin, comparison, discriminant, call argument, move, drop, return assignment | Which particular read, value or result variant reached a decision. |
| Optional observations | Binary-to-build binding, run and event identity, operation and ownership keys above, event kind, covered bytes, observer and contract version | One witnessed order, not the set of possible orders. |

Rust source supplies names, intent and safety comments. rust-analyzer helps locate definitions and references, not feature completeness. Compiler calls select a target; MIR supplies local decisions. Link a MIR call to a source call only with unambiguous body and location evidence. Expose unmatched sites. The shipped `v2_edges` has `basic_block` and `local_slot`, not a complete control-flow graph or an `index_attempt_id`. The coverage join above is a check on a unique current snapshot, not proof that an arbitrary row came from that attempt.

**How to answer.** Walk backwards from the chosen sink. For each comparison, can entry still reach the sink if its matching branch is removed? Track the edge outcome, not just the block. For a `Some` return, identify the incoming assignments that actually construct `Some`, not the common `return` block shared with `None`. Search for a route around the store and another through it. Keep path-specific definitions together at joins. Do not stitch a value from one arm to a check from another. A feasible bypass refutes “all”; a syntactic walk with contradictory conditions does not. Report “all” only with reachable success and complete relevant coverage; a cap, unknown alias or unclassified return means `unknown`, not “none”. Track unwind and cancellation separately.

**Scale and freshness.** Group distinct sink sites by line, function, file, crate or workspace in one build. Keep the site and path IDs behind every count; selecting a count should recover e.g. `slot_only → bb0 (slot equal) → bb1 → publish:12`, then the operands. List skipped targets and unresolved bodies alongside the count. Persist direct facts, not every possible path. Invalidate on changed source, dependencies, target, flags, compiler, rule or driver contract; a new caller can break an absence claim. Failed or prior builds may offer context, not current permission. Recompute from saved inputs; no edit history required (LR-0012:281, 427–433, 1017).

**Cost and decision test.** Start with one body per request, at most 256 blocks and 2,000 def-use visits; disclose truncation and omit cross-body guarantees. These are trial limits, not measured capacity. Proposed stop conditions: over 20% extra indexing time, over 25% extra database bytes or over one second warm p95 per selected body. Measure cold collection and refresh after a one-line change separately. If too costly, extract just the requested body before expanding the schema.

Give independent reviewers unfamiliar handlers with renamed symbols, randomized across three arms: source + Cargo + rust-analyzer, those tools plus v2.1.5, and those tools plus a hand-prepared `inspect` answer. Include six pairs of correct and misleading cases and four incomplete cases. Require a decision and a source witness. Record correct decisions per hour, false approvals, unnecessary refusals and time to first useful answer. Aim for a useful answer within ten seconds, no false approvals and at least 20% more correct decisions per hour without more unnecessary refusals than the better baseline. These are proposed thresholds, not results. If a checklist wins, ship that first (DEC-26).

## Deferred · a memory budget view

The archive returns to memory often: charge per backing allocation (line 381), a view that pins a large frame (line 1753), keeping room to finish accepted work (line 1365).

A constructed example shows why this is hard to answer from source. Two 32-byte views can pin 8 MiB if they share one backing buffer, or 16 MiB if they do not. With a 16 MiB budget and 8 MiB needed to finish, the first plan has room and the second has none. The visible bytes are 64 in both. Counting distinct capacities gives 8 for both plans, which is wrong for the second. The key has to be the identity of the backing allocation.

I ran this arithmetic in v2.1.5 SQL: partition the two view rows by `(plan, backing)`, count capacity once where `row_number() = 1`, and subtract from 16. The observed model outputs were `(shared, 64, 8, 8, 8, true)` and `(split, 64, 8, 16, 0, false)` for plan, visible bytes, distinct capacities summed, pinned MiB, slack MiB and room to finish. No allocator was sampled.

A fixed `no_std` ring may expose element size and slot count statically; it does not tell us which views are simultaneously live. For a real sample, key by run, pool, allocation and lifetime generation. Count overlapping live intervals at a single instant, not all allocations ever seen. Include quarantined buffers and reservations without charging shared views twice. A missing release is not proof of a leak. Line 1565 distinguishes in-use, queued, freed but not returned, and process totals. Its server example reports that queue limits and returning freed memory helped most together, at a CPU cost.

**What would reopen it:** a cheap way to import allocation observations keyed to build and call site, and a case where a reviewer made a wrong decision that the import would have prevented.

## Reject · the eight words as Rust annotations

It is tempting to add `mark`, `term`, `wait`, `limit`, `turn`, `space`, `ticket` and `owner` as attributes or schema columns. I would not.

- The archive says the sorting of 78 diagrams into eight questions is a judgement, from one family of systems, with questions its authors chose (line 1257). Eight diagrams fit none of them.
- It says a Rust library with wrapper types may do as well, and that the comparison has not been run (lines 1359, 1375). The later decision to build a language regardless (line 1680) is a decision about Wandlore. It is not evidence about Rust.
- Annotations need someone to write them and keep them true. A wrong one gives a confident wrong answer, which is the risk line 1236 raises for machine descriptions.

Use the eight questions as a checklist for which fixtures to write. Keep the schema in terms of what the compiler saw.

Also reject as inputs: the 30-row scorecard, which line 1195 itself says not to use; the claim that a tick boundary is a clean swap point, withdrawn at line 1044; and every speed ratio.

## What changed on the second reading

| First reading | Second reading | What changed it |
| --- | --- | --- |
| A pool and budget rollup looked like the lead candidate for this allocation. | Deferred. | Lines 381, 1565 and 1753 put the deciding quantities at run time. The constructed example showed that the obvious count is wrong. |
| "Saved" could be one outcome with three values. | Storage and buffer are two answers. | Line 1042, and lines 1139–1152, where the archive's own design samples merge the two and drop the unconfirmed-cancel case. |
| A suspension point looked like a natural place to reason about ownership. | It says nothing about the device. | Line 1044 against line 730. |
| Candidate 2 was "find the hidden effect". | Narrowed to "relate the effect to the return". | Probe B. v2.1.5 already finds the effect per build. |
| The 66-diagram section looked like background. | It holds the most direct support for the product. | D51 at line 1634, and the conclusion at line 1667 that no single Wandlore part is unique. |

**What survived.** Candidate 1 survived the simplest wrapper-type objection at line 1359. In probe A the type already carries the generation and the faulty caller still compiles in safe Rust. A stronger API could hide the fields and require a validated token before publishing. Test against that alternative too.

## A question the material leaves open

Wandlore assumes the programmer writes the promise: this step needs `saved(order)` (lines 1686–1700). Ordinary Rust has no such statement. **Who tells the tool which call is the one that publishes success?**

If the programmer names the site on the command line, the tool stays honest and each question costs one extra argument. If the tool guesses from names such as `reply` or `ack`, it will be wrong in ways that look authoritative. The archive does not test either route on existing code. DEC-26 (line 375) proposes a read-only report on existing Rust and DEC-38 (line 387) defers a general importer, but neither says how sites are chosen.

The blind first-use trial in [Candidates](candidates.md) could measure this by comparing agents told the site with agents who must find it.

## Gaps in this review

- No new fixture was written and nothing was built or indexed. Candidate 3 has no measurement at all.
- The two probes are tiny. Neither shows that the proposed facts stay readable on a 200-line handler with nested matches.
- I did not read Parseltongue's indexer source. The proposed additions are based on the public schema; internal extraction costs are unknown.
- The MIR dump I cite was already present in the completion probe.
- Synchronization is covered only through the wake-up variant of candidate 1. Lock ordering and cross-thread access are not addressed. v2.1.5 already reports held guards, and I did not test that.
- LR-0012A's coverage index ends at DEC-74 and OQ-111. Later questions on spaces, the eight words and evidence need the backlog itself.

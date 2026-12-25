# Can I trust this `Ok`? Following a Rust decision past the compiler

**Agent 2 · Research for v2.1.6** · [Review prompt](wandlore-rust-review-prompt.md) · [Candidates](candidates.md)

A firmware reviewer sees `send(&[7], reg)` return `Some(28)`. The test passes. The call graph contains `write_volatile`. Can the reviewer tell the operator that the device got 28?

**No.** In the probe below, even the build that omits the register write returns `Some(28)`. In the other build, identifying the volatile call still leaves the emitted program, the executed path and the device's response to check.

**Product vision:** Let a Rust maintainer select a consequential claim, follow the value and the decision that authorizes it, and hand another reviewer the smallest reproducible example that breaks the claim or shows where the evidence ends.

This extends the [audit example](candidates.md#what-can-the-graph-establish). An audit call can discard its input. A register write can use the wrong input. A close can fail, leave the writer live, and oblige someone to do more work. Looking up the callee is useful in all three cases. The next question is **which fact would give me permission to act?**

## What I checked

I used the Linux x86-64 **Parseltongue 2.1.5** release (`--version`, `--help`, `schema`, `inspect`, `sql`) against two existing indexes. Repository comparison: `main` at `ee1052923`, [README, compiler evidence](../../README.md#L238-L254), [query behavior](../../README.md#L419-L442) and [v2.1.6 proposals](candidates.md#supporting-capabilities). That repository revision is not evidence of the release binary's source provenance.

Run the commands in the named, already indexed probe, with `parseltongue` resolving to the release. This query reports scope before interpreting the examples:

```sh
parseltongue sql 'SELECT index_attempt_id,rustc_version,features_csv,include_tests,freshness,target_coverage_json FROM v2_index_metadata' --format tsv
```

| Probe | Indexed Cargo unit | Index attempt | Effective features |
|---|---|---|---|
| `no-std-graph-probe` | `default:register-probe:lib` | `attempt-1798187889486` | none |
| Same | `simulate:register-probe:lib` | `attempt-1798187909511` | `simulate` |
| `generic-compiler-instance-probe` | `default:generic-probe:bin:generic-probe` | `attempt-1798187801042` | none |

All three reported `current`, `rustc 1.100.0 (0ef1bc386 2026-11-09)` and `include_tests=false`. Both library test targets were explicitly skipped. The simulation index reported `default_features_only` for rust-analyzer. These are index attempts, **not** link attempts. I did not establish the target triple, build profile, panic strategy, linked bytes or runtime behavior. The platform of the CLI does not establish the target of the code it inspected. No build, reindex, board test or benchmark was run.

The first two experiments below are reproducible release queries. The proposed displays, mutations of Rust code and failure tests are design trials, not shipped features or results.

## 1. Build first: does the successful return describe the write?

**Decision.** A driver maintainer wants to use the return as confirmation of what was written. A false approval can make a controller report the desired setting while the device still has another value.

**Baseline.** In `no-std-graph-probe`:

```sh
parseltongue inspect send --no-hints
parseltongue sql "SELECT build_config, evidence_source, line_start, relation, target_short FROM v2_edges WHERE owner_short='send' ORDER BY build_config, line_start, relation, target_short" --format tsv
```

`inspect` correctly labels the common calls with both configurations and the `write_volatile` call with default only. SQL confirms a `rustc_mir` `implicit_try` at line 6 in both builds and a `rustc_thir` `direct_fn_def` for the write at line 12 in default only. The line 7 comparison and the relationship between the two uses of `scaled` below come from **reading the source**, not those rows. The probe has one `send`; short names here are convenient filters, not safe identities in general.

**First answer I would want from `inspect send`, selecting the default library:**

> `src/lib.rs:5–15` · default library · current. Empty packet exits at `:6`; first byte over 100 exits at `:7–8`. Otherwise `:10` widens the byte and shifts left two bits. The write at `:12` and `Some` at `:15` use that same value. The caller owes a valid, aligned, writable register (`:3–4`). Device acceptance unknown. Next: compare the simulation path, then check the target's register observation for input `[7]`.

**Counterexample.** The feature switch is the easy case. Now keep the default call, guard, return and green `Some(28)` assertion intact. Change only the second argument to `scaled ^ 1`. Both graphs still name the same callee. Only the changed program asks to write 29. A test that observes the destination in an appropriate test harness can distinguish the programs; a return-only test cannot. A RAM stand-in would test the value, not the device protocol.

**Minimum evidence.** For one rustc body, retain each MIR place definition and use, operand position, basic block, statement or terminator position, successor condition and source span. Start from the write's value operand and the successful return payload. Follow their reaching definitions backwards **on the same predecessor path**; walk forward through normal, early and unwind exits. A join on `scaled` or line alone can splice two mutually exclusive arms together. A cheap first implementation handles straight-line assignments and simple integer branches, marking unresolved aliases, opaque calls and traversal limits unknown. This is additional extraction, not a claim about the [existing targeted MIR probe](candidates.md#can-we-check-one-call-first).

**Trial.** Check `[]`, `[101]`, `[100]` and `[7]`: the first two bypass the write, the boundary value yields 400, and the last exposes the changed operand. Simulation must say no configured write in this body, not “hardware failure.” Suppress the value producer: retain the positive call and withdraw the same-value claim. A single feasible mismatch refutes equality. Claiming it always holds requires covering every successful path. Fail the trial if the mutant passes or an unobserved board is reported as working.

**Cost and origin.** Start with a selected function rather than retaining every intermediate compiler dump. This gives up immediate whole-workspace proofs. `Astra-Critique/Critique-04.md:29–42` shows why input positions and predecessor identities matter; `Critique-03.md:96–100` and `Critique-07B.md:65–70` separate program order, device behavior and observation. The archive's device examples are not a specification for this register.

## 2. Build the coverage check now; defer automatic binary attribution

**Decision.** A reviewer asks, “Did we account for every use of this generic function, and did the compiler emit eight copies?” A mistaken yes can hide an unreviewed caller or justify an unnecessary rewrite for binary size.

**Baseline.** In `generic-compiler-instance-probe`, `parseltongue inspect twice --no-hints` returned **five of eight** incoming calls, explicitly truncated, with `no_mir_edges`. `src/main.rs:1–3` defines one `twice<T>`; `:6–13` contains eight calls with seven distinct argument types (`u32` twice at `:8` and `:13`). The outgoing edge at `:2` names `Add::add`. These facts count different things. Neither seven nor eight is an observed count of emitted bodies.

**First answer:** “`default:generic-probe:bin:generic-probe` · current. Eight rustc call sites, five displayed. `src/main.rs:8,13` share the argument type `u32`. Emitted copies unknown. Next: check all eight sites below; request linked-code evidence only if size is the decision.”

**A misleading pair I tested.** Keep the caller, callee, type and total identical. In a read-only query, replace the second `u32` site with a second report of the first. The expected list comes from separately reading this tiny source file, not from the rows being tested.

```sh
parseltongue sql "
WITH expected(site) AS (VALUES (6),(7),(8),(9),(10),(11),(12),(13)),
observed AS (
  SELECT line_start AS site FROM v2_edges
  WHERE build_config='default:generic-probe:bin:generic-probe'
    AND evidence_source='rustc_thir' AND file_path='src/main.rs'
    AND owner_short='main' AND target_short='twice'
),
bad AS (SELECT CASE WHEN site=13 THEN 8 ELSE site END AS site FROM observed)
SELECT (SELECT count(*) FROM observed) AS original,
       (SELECT count(*) FROM bad) AS reported,
       (SELECT count(*) FROM expected ANTI JOIN observed USING(site)) AS clean_gaps,
       (SELECT min(site) FROM expected ANTI JOIN bad USING(site)) AS missing,
       (SELECT min(site) FROM
          (SELECT site FROM bad GROUP BY site HAVING count(*)>1)) AS duplicated
" --format tsv
```

Observed: `original=8, reported=8, clean_gaps=0, missing=13, duplicated=8`. This is a fault injected into a query result, **not a defect observed in the index**. The anti join finds omissions; it does not detect duplicates. The query reports only the first of each. Line numbers suffice only because this fixture has one such call per line.

**Minimum evidence and trial.** Independently enumerate the selected build's required sites, record enumeration status, then compare with unique, non-null results keyed by attempt, subject kind, site, rule version and required scope. Check missing, unexpected and duplicate identities separately. A failed enumeration is not an empty program. Repeat with two calls on one line and a macro expansion. If a count still substitutes for identity, reject the feature.

For code generation, add an optional many-to-many mapping from concrete compiler instances to linked ranges, preserving inlining, merging and elimination **when reported**. A missing symbol alone cannot distinguish these cases. Try two builds with identical bytes, one with a missed-optimization remark and one with the pass disabled. Ask by digest alone: return ambiguity, not the first build's reason. Failed link: no new artifact. Dropped remarks: explanation unavailable, not “optimization refused.” A disassembly shows presence, not execution. Use existing compiler remarks and linker data before investing in a new collector.

**Cost and origin.** The independent fixture list is cheap. Complete discovery across generated code and downstream crates is not. Pay for detailed mappings on selected paths only; forgo a global size report. See `Critique-04.md:110–156`, `Critique-08.md:41–45`, `Critique-07B.md:82–88` (even the explanation can point to the wrong failure), `Critique-05.md:352–357,393–403` and `Critique-06.md:42–53`.

## 3. Investigate next: after a failed close, who still owes the bytes?

**Decision.** A storage maintainer has to decide whether retrying is safe. Losing the only retryable writer can lose data; retrying an already committed operation can duplicate it. This is a proposed Rust fixture, not a release query on OpenDAL. `Critique-10.md:15–57,119–121` describes a regression test the author read, not ran. The ambiguous outcome is a proposed extension, not a reported OpenDAL behavior.

**Pair.** Give two live writers the same type. Both variants call `close(&mut self)`, log a temporary failure and call `close` again. In one the receiver is the original writer; in the other it is a replacement. A smoke test checking only the last `Ok` passes either way. Read back the original object and check which writer was closed. A blanket “always propagate the error” rule is also wrong if a caller explicitly takes over recovery.

**Proposed `inspect finish` answer for a hypothetical fixture:** “Test build · `upload.rs:42` close failed on W7. `:44` retried W8. `:45` drops W7 with no recovery handoff found. Next: inject one temporary failure and read back W7 after retry.” This requires a stated backend contract; without one, report the branch and receiver change without declaring data loss.

**Minimum evidence.** Join the call receiver's origin through moves and reborrows to the result discriminant, successor, retry receiver and drop or transfer. Follow `?`, cancellation and cleanup as well as the happy path. Use a versioned external rule for which outcomes leave a duty live. Optional run evidence needs logical operation, writer generation, attempt and ordered event IDs. Never use a reused address as ownership evidence.

**Trial.** Retry W7, confirm its bytes and reject a post-close write. Swap in W8 and require the first unresolved W7 exit. Then let the backend lose the acknowledgement: preserve a recovery obligation, neither automatic retry nor success. Remove the terminal observation or change just the backend rule: withdraw the dependent conclusion. Compare against a well-designed Rust enum returning the writer on retry, not a weak untyped baseline. If that API catches the same mistakes as quickly, prefer it over a general protocol checker.

**Cost and dissent.** Start with one reviewed adapter and one bounded body. Tracking arbitrary aliases, tasks and recovery across crashes is deferred. `Critique-07.md:75–101` allows logical trim while physical cleanup remains owed. `Critique-04.md:180–204` separately tracks acceptance, reader release and durable byte range. A universal “done” flag loses all three distinctions.

## One graph, several strengths of answer

Keep `inspect` as the entry. Store detailed facts once in DuckDB and derive short paths on demand. These are proposed relationships, not claims that v2.1.5 stores them all:

| Boundary | Keep and join | Stop when |
|---|---|---|
| Saved Rust → compiler | Source snapshot and dependency inputs → Cargo selection and its units → producer attempt, coverage, owner, expansion context, byte span and operation ordinal | Stale source, skipped unit or failed producer: show prior evidence separately; retain current evidence from other producers |
| Compiler → derived decision | Body or concrete instance, caller context, operands, control-flow predecessors, assumptions and rule version | Incompatible branches, unresolved dispatch, missing contracts or traversal bound: name the gap |
| Compiler → binary | Actual toolchain, target, profile, flags and link inputs → build attempt → successful artifact binding and digest | Compiler edge without a linked mapping: no statement about shipped instructions |
| Binary → test or external observer | Artifact binding → run, input, observer, operation generation, attempt, event sequence and coverage window | Wrong binary, missing event or incomplete window: no claim beyond the surviving observation |

Group the same site IDs by line, function, file, crate or workspace. Keep selection membership across different Cargo units, not equality of a caller's and callee's package labels. Return a count with a witness ID, source span, exact query, producer and omitted scope. Selecting the witness should reproduce the path without the original chat. Store the inputs to the path, not every possible path or an automatic edit history. Retain optional records locally with explicit size and collection limits.

## What changed on rereading

- **I initially wanted an evidence ledger.** `Critique-02.md:283–298` already explains why an anti join can pass when discovery misses everything. `04:128–140` adds multiplicity; `08:43–45` adds identity collisions; `07B:84–88` shows that even a correctly blocked release can explain the wrong failure. The `twice` experiment convinced me to test the expected population before adding another status field.
- **I initially treated a matching final record as strong evidence of equivalence.** In `07B:15–47`, one flush finishes before a 5 ms deadline; another commits after the client times out. Same record, different reason to retry. Both may be allowed. Ask whose observation must match. Silence can even satisfy “every success is durable” while no request finishes (`07B:65`).
- **I would reject ranking designs by call counts, fewer copies or smaller memory alone.** `09:213–225,416` and `wandlore-change-review.html:163–200,230` make the counterexample tangible: eight 64-byte views can hold all eight 4 KiB pages. Independent copies use 512 bytes of payload after handoff, but require room while the pages are still held. The mockup excludes metadata and unused reservations. Its two 12 MiB plans also need different slot counts (`:120–146`). These are teaching calculations, not broker measurements.

## How to decide whether to ship

Give independent reviewers matched, unfamiliar cases in rotated order: source, rust-analyzer and Cargo; those tools plus v2.1.5; then the same evidence with the proposed short answer. Separately add the new facts to distinguish a clearer presentation from better coverage. Include a safe no-change case, a missing producer, a stale build and a deceptively green test. Require a second reviewer to reproduce the decision. Track correct decisions per hour, false approvals, needless refusals, justified unknowns, time to first useful answer, cold collection, warm p95, peak memory and retained bytes. A faster wrong approval fails. If a saved SQL recipe performs as well, ship the recipe.

**Open question:** Who maintains the versioned contract for a Rust adapter when a driver, firmware or service changes without touching the caller's source or the linked binary? Parseltongue can expose that dependency. It cannot infer a new guarantee from an unchanged signature.

## Reading ledger and limits

Two passes over the assigned `Wandlore/Astra-Critique` files, from line 1 through the endpoints below, including tables, diagrams, appendices and the mockup script. The second pass looked for counterexamples and conflicting revisions. No assigned section knowingly omitted. Links to other repositories and evidence cited inside the archive were not independently audited; the archive's studies, issue reports and timing estimates are not results of this review.

| File(s), inclusive lines | Question carried into the review |
|---|---|
| `Critique-0000.md` 1–70; `Critique-01.md` 1–500 | Can static and observed evidence disagree? Can local checks pass while progress stops? |
| `Critique-02.md` 1–483; `Critique-03.md` 1–380 | Which outcomes are allowed, and can lowering or a late completion change one? |
| `Critique-04.md` 1–316; `Critique-05.md` 1–471; `Critique-06.md` 1–225 | Which checks were owed, which decisions actually happened, and which bytes ran? |
| `Critique-07.md` 1–240; `Critique-07B.md` 1–128 | What survives failure and restart? Which observer can dispute the review? |
| `Critique-08.md` 1–247; `Critique-09.md` 1–416; `Critique-10.md` 1–178 | What does a lock, view or successful retry actually release? What do syntax counts miss? |
| `wandlore-change-review.html` 1–233 | Can a smaller plan block work despite meeting a memory budget? |

# Parseltongue v2.1.6 candidates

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

## Ranked candidates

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

**Only new verb worth trialing first.** Simulate `parseltongue compare alert --from default:pager:bin:pager --to live:pager:bin:pager` using stored rows. Show the added call, removed call and both locations. Reverse the inputs and require the inverse result. Missing coverage cannot establish a removal.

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

**First cut** — build selection and honest coverage, evaluated with the audit example. The longer-term test is whether a second agent can challenge the first agent's conclusion after the program, compiler or operating assumptions change.

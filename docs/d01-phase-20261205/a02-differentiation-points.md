
# Rust navigation: differentiation backlog

## 01. Show what `rustc` resolved for the build you ship

**Proposed, not shipped.** When a Rust infrastructure engineer asks “what does this call depend on?”, show the declaration `rustc` resolved, point to the source site, and distinguish that declaration from the implementation that can run. Include compiler-inserted operations such as cleanup even when the source contains no explicit `drop` call.

**Today.** On `scopeguard` 1.2.0, Codebase Memory MCP 0.12.1 found `ScopeGuard::with_strategy` from all three constructors; Parseltongue missed all three. Inside `ScopeGuard::drop`, the result reversed: Parseltongue preserved four call sites under the method, while MCP’s trace from the method returned none. Neither result is an overall accuracy score. [Measured comparison](../critique01/rust-graph-implementation-comparison.md)

**What should change.** Capture the compiler’s answers at index time rather than reimplementing its resolution rules. Store them with the revision, toolchain, target and features; query the published graph without rebuilding. If a callback body depends on the caller, name the known contract and leave the body open. Don’t present a fact from an older build as confirmed for an unbuilt edit. [Compiler evidence and proposed architecture](../critique01/compiler-grounded-graph-direction.md)

**Acceptance tests through the published CLI:**

- **Parity:** all three constructors lead to `ScopeGuard::with_strategy`; querying that declaration in reverse finds all three callers.
- **Depth:** under `ScopeGuard::drop`, retain all four source sites. Link line 474 to `Strategy::should_run` and line 475 to `FnOnce::call_once`, without inventing a specific policy or closure body.
- **Implicit cleanup:** given one function that lets a guard go out of scope and another that returns it, show cleanup at the first function’s exit, not the second’s. Check against compiler MIR and behavior tests. All three queries must work without launching `rustc`.

### The same idea from a destructor reviewer’s perspective

“Before I change this destructor, what cleanup must I preserve?” In `ScopeGuard::drop`, the reviewer needs four locations: where the saved value is read, where the saved cleanup action is read, where the policy decides whether to run it, and where the action is invoked. The measured advantage over DeusData’s Codebase Memory MCP 0.12.1 was finding those sites **under the destructor**. It was not proving which callback runs for every caller. Recovering the three constructor links that MCP already got right is parity, not a second win.

## 02. Find the callers of this implementation, not everything with its name

**Build this next for the [Rust systems programmer](a01-objective.md):** we have both a known wrong answer and an independent test of the right one.

**Reviewer’s question:** “If I change `Wrapper<u8>::new` but leave `Wrapper<u16>::new` alone, which caller needs review?” These are two separately written functions with the same name, not two uses of one generic function.

**Today — measured MCP miss; no Parseltongue win yet.** MCP merged the definitions into one `Wrapper.new` and traced both callers to it. `rustc` distinguished them. Changing only the `u8` body broke `narrow_contract`; `wide_contract` still passed. [Probe, compiler result and behavior check](../critique01/parseltongue-versus-codebase-memory.md#the-four-day-bet-same-name-different-definition)

**Pass:** from the published graph, `callers` on the `u8` definition returns only `narrow`; on the `u16` definition it returns only `wide`. Open each returned call site and follow `callees` back to the matching definition. Renaming the type or swapping definition order must not change the pairing. Returning both callers is a failure, even if the right one appears first.

## 03. Tell the maintainer which supported build loses an API

**Reviewer’s question:** “Can code shared by our standard-library and no-standard-library builds use `scopeguard::guard_on_unwind`?” Finding the function in the checkout does not answer whether the consumer can import it.

**Today — compiler result verified; neither graph graded.** In `scopeguard` 1.2.0, a consumer compiled against `guard` both with and without the crate’s `use_std` feature. The same check for `guard_on_unwind` compiled with `use_std` and failed without it (`E0432`, unresolved import). The [feature gate on the public function](https://github.com/bluss/scopeguard/blob/bb988222848d39b0b9037b29da3a3a1eb05ebf4b/src/lib.rs#L422-L430) explains the difference.

**Pass:** index both library builds at the same revision and target, then ask the same API question of each published graph. Show `guard_on_unwind` as available with `use_std` and gated out without it; point to the gate. Show `guard` as available in both. A bare “not found” fails: it cannot distinguish a deliberately excluded API from an indexing miss. If a build was never indexed, report that separately. Compare both tools against the four compile outcomes before claiming an advantage.

## Held-out systems review: does this help a DataFusion maintainer?

**Proposed benchmark, not a fourth product claim.** A maintainer changing query buffering asks: “If the consumer drops the stream with two messages still queued, who owns the outstanding reservation, and where is it returned to the pool?” Missing that path could leave the engine counting memory against a finished query. This is pool accounting, not a claim about how much RAM the OS reclaims.

Give Parseltongue, MCP, and rust-analyzer plus source search the same [pinned DataFusion source](https://github.com/apache/datafusion/blob/4926a018a405890e82862d93b24317d51c082967/datafusion/physical-plan/src/buffer.rs) and question. Keep the answer key out of the prompt. A passing answer points to who holds the reservation, the code that releases it, and `memory_gets_released_if_stream_drops`, which checks that the reservation falls from 7 to 0. Finding the test alone does not pass. Verify each source location and run the test before scoring correctness, confident errors, and time to the verified answer. No tools have been graded on this task here.

## Product decisions: what to build, what to test, what not to promise

**Proposed build spec, not a list of shipped features.** The user is the Rust systems programmer approving a change to a storage engine, runtime, network stack, or OS component. The unit of value is a decision: *which paths need review, which similar-looking paths do not, and what source or build evidence tells me the difference?* A graph with more edges that sends the reviewer to the wrong implementation is a worse product.

**Admission is cheaper than commitment.** An estimated 6-in-10 chance of helping this user is enough to put an idea here, provided we can name the decision, a plausible wrong answer, and a cheap way to disprove the advantage. It is not a measured probability, an accuracy score, or permission to market the feature. Keep related ideas separate when they lead to different decisions. Treat “MCP missed it,” “rustc can establish it,” “Parseltongue serves it,” and “a maintainer prefers it” as four distinct claims.

| Order of investment | Work | Why now / why wait |
|---|---|---|
| First engineering slice | 01 constructor parity → 02 exact implementation identity → 04 implicit error impact | 02 tests that we can identify the right body. 04 gives that capability a storage maintainer's job and a real Parquet case. Don't wait for a general compiler import to prove this slice. |
| Next independent slice | 05 generated dispatch and editable origin | MCP missed a generated caller; plain rust-analyzer already locates the editable input. Check our existing expansion adapter before buying or building another one. |
| Run bounded experiments | 03 build availability, 06 suspension, 07 layout, DataFusion review above | Each has an independent check. The value beyond two editor lookups, a compiler diagnostic, or reading a test still needs measurement. |
| Keep on the list at the 6/10 bar | 08–12 below | These are product hypotheses, not established competitor gaps. Promote one only after a matched baseline and a real maintainer task. |

### Evidence behind 04–07

The research used **Codebase Memory MCP 0.12.1 itself** to search and trace pinned subtrees of [rustc](https://github.com/rust-lang/rust/blob/1159e78c4747b02ef996e55082b704c09b970588/compiler/rustc_mir_transform/src/coroutine.rs#L1367-L1397), [rust-analyzer](https://github.com/rust-lang/rust-analyzer/blob/2a362a41a8eb6e090f1a12d9b712df85af6f0c33/crates/ide/src/lib.rs#L935-L940), and [MCP's Rust resolver](https://github.com/DeusData/codebase-memory-mcp/blob/809b60f7d2a05dfe37e08e0aaaecc489ea7dfb3d/internal/cbm/lsp/rust_lsp.c#L2091-L2111). Those were source inspections, not whole-repo benchmarks. The behavioral comparisons used full-mode MCP indexes of two small Rust workspaces, rustc 1.90.0 on `aarch64-apple-darwin`, and installed rust-analyzer 1.90.0 for the editor checks named below. The Parquet comparison used a full-mode index of `parquet/src`, not a compiled Arrow workspace. The new probes were **not run through Parseltongue**. Preserve those boundaries when quoting any result.

## 04. Find readers whose error policy changes behind `?`

**Decision.** A Parquet maintainer changes `From<io::Error> for ParquetError`. Which reads depend on that policy even though their source never names the converter? In the file-backed [`get_bytes`](https://github.com/apache/arrow-rs/blob/ae8e6c631abf6587ebffae7f87174f60af621855/parquet/src/file/reader.rs#L99-L112), clone, seek, and read can fail through `?`. A successful but short read constructs its own EOF error. Misclassifying that fourth path sends the reviewer to the wrong recovery policy.

**Observed.** MCP's outbound trace from that method returned no callees. A search for `errors.*ParquetError.*from$` returned one definition, the feature-gated encryption conversion, although the [source contains several distinct conversions](https://github.com/apache/arrow-rs/blob/ae8e6c631abf6587ebffae7f87174f60af621855/parquet/src/errors.rs#L91-L149). This does not mean every written conversion is active in one build. In the small probe, MCP recorded a use of an *explicitly named* converter but not the implicit `?` dependency. Plain rust-analyzer's go-to on `?` opened `Try::branch`; references on the concrete converter did not return the implicit site.

**Build.** Given a converter identity and a build, return the enclosing reader, the exact expression, and why that expression depends on the converter. For ordinary `Result`, preserve the distinction `?` → error branch → selected `FromResidual` implementation → selected `From` implementation. Label it conditional on error, not a direct call made on success. Obtain the selection from compiler facts; matching every `?` in the file is not an implementation. [Compiler lowering](https://github.com/rust-lang/rust/blob/1159e78c4747b02ef996e55082b704c09b970588/compiler/rustc_ast_lowering/src/expr.rs#L1936-L1991) · [`core` conversion](https://github.com/rust-lang/rust/blob/1159e78c4747b02ef996e55082b704c09b970588/library/core/src/result.rs#L2078-L2089).

**Acceptance, in order:**

1. Three readers call the same failing `load_sector`: `implicit` uses `?`; `explicit` passes `ReadErr::from` to `map_err`; `bypass` constructs its own error. Changing only the converter from `Retry` to `Corrupt` changed the first two results, not the third. Before making the edit, the published reverse query must return exactly `implicit` and `explicit`, with different explanations. Forward lookup at `?` must reach the same conversion.
2. On a pinned, successfully built Parquet configuration, restrict the query to the file-backed `get_bytes` body. Require the three source sites above; exclude the directly constructed EOF branch. The similarly named in-memory `Bytes::get_bytes` is not a match merely because of its name.
3. Swap in a converter for a different input error with the same output type. A result still attached to the first body fails even if the number of edges is unchanged. If the intermediate library implementation is unavailable, expose the missing step instead of claiming the final target.

## 05. Trace a generated dispatcher back to the table entry a maintainer edits

**Decision.** A network queue maintainer changes `reclaim_tx`. Which dispatch entries can reach it, and which handwritten line should be edited? Fixing the RX arm instead would change a different queue. Listing the macro definition alone does not answer either question.

**Observed.** In the probe a declarative macro generates `complete`, with `Rx → recycle_rx` and `Tx → reclaim_tx`. There is also a handwritten `direct_tx`. MCP found the direct caller and a file-level use, but not `complete` in the symbol search or a callee from `consume`. Both routing assertions passed. Plain rust-analyzer expanded both arms, jumped from `complete(q)` to the invocation, and found both the macro invocation and the direct TX reference. **Macro expansion alone is editor parity.** MCP also [implements macro expansion](https://github.com/DeusData/codebase-memory-mcp/blob/809b60f7d2a05dfe37e08e0aaaecc489ea7dfb3d/internal/cbm/lsp/rust_lsp.c#L3540-L3556); the miss is specific to this generated function.

**Build and pass.** Persist the generated function, its branch-specific call sites, and a mapping from each generated token range back to its editable invocation argument or macro definition. First try the [existing expansion adapter](../../crates/parseltongue-syntax-span-extractor/src/persisted-macro-expansion-adapter.rs) against this fixture; use [rust-analyzer's origin mapping](https://github.com/rust-lang/rust-analyzer/blob/2a362a41a8eb6e090f1a12d9b712df85af6f0c33/crates/ide/src/expand_macro.rs#L91-L125) where it adds evidence. From `reclaim_tx`, return `direct_tx` and the TX arm in `complete`, with the editable TX entry. From `consume`, show the two alternative paths through `complete`, not two unconditional calls. Redirect only the TX entry and reindex: the generated reverse edge must move; the handwritten caller and RX path must stay put. If expansion yields no unique editable token, return the best supported origin and say why it is not an edit target.

## 06. Find a lock guard that survives a particular `.await`

**Decision.** A runtime maintainer adds a suspension point in a worker. Does the worker still hold the queue lock while it can be suspended, or has it copied out a byte and released the lock? Two functions can list the same lock and the same awaited operation but give opposite review answers.

**Observed.** In `held`, a `MutexGuard` acquired before `.await` is used afterwards. In `released`, its scope ends first. MCP's project-only outgoing call traces were empty for both. Requiring a `Send` future compiled for `released` and failed for `held`; rustc identified the guard and the suspension. That diagnostic checks this fixture; reproducing the diagnostic on an already broken build is not the product, nor does holding the guard prove a deadlock. The editor was not benchmarked on this question.

**Build and pass.** Capture [rustc's per-suspension live locals](https://github.com/rust-lang/rust/blob/1159e78c4747b02ef996e55082b704c09b970588/compiler/rustc_mir_transform/src/coroutine.rs#L666-L679) from a successful build. Query by suspension site or by guard type; return the owning function, binding/acquisition span, and specific `.await` span. On the two-function fixture return the guard only for `held`. Add a second `.await` after the guard's scope: never report the guard there. Gate `Send` claims on separate type evidence; a saved local alone is not that proof. If the compiler only supplies a temporary rather than an editable binding, show the temporary and available span, not an invented source name.

## 07. Detect a layout change that a size check cannot see

**Decision.** A storage or device-interface maintainer changes a `repr(C)` descriptor. Is a consumer that reads a fixed byte offset now reading the wrong field, even though the record is still eight bytes? A consumer that serializes named fields in an explicit order is a different case.

**Observed.** In two compiled configurations of the same descriptor, `(size, alignment, slot offset, epoch offset)` changed from `(8, 4, 0, 4)` to `(8, 4, 4, 0)`. MCP found the field names; the inspected graph did not report both build-specific offsets. Plain rust-analyzer gave the **correct** layout for both configurations when queried separately. No downstream consumer was tested. A single-build size or layout display is not differentiation.

**Build and pass.** Compare two named builds of the same concrete type. Return both field offsets, size, alignment, target, and representation; distinguish “moved” from “added,” “removed,” or “identity unknown.” Use the [editor layout view](https://github.com/rust-lang/rust-analyzer/blob/2a362a41a8eb6e090f1a12d9b712df85af6f0c33/crates/ide/src/view_memory_layout.rs#L115-L150) for inspection and [compiler layout](https://github.com/rust-lang/rust/blob/1159e78c4747b02ef996e55082b704c09b970588/compiler/rustc_ty_utils/src/layout.rs#L33-L53) for build evidence. First pass: reproduce the tuple above and report an empty diff for a build compared with itself. Second pass: a pinned compatibility assertion on `offset_of!(Descriptor, slot)` must fail after the change; a named-field encoder that produces the same bytes must still pass. Cite each consumer before labelling it affected. Do not infer that a wire format, every caller, or an external device actually broke.

## More candidates worth testing at the 6/10 bar

The numbers below are IDs, not priority or implementation commitments. **No head-to-head advantage has been demonstrated for these queries.** Each can be rejected without first building a general-purpose analysis framework.

| ID / reviewer decision | Smallest useful answer and likely evidence | First disproof test / reason to park it |
|---|---|---|
| **08 · Cancellation cleanup.** A query-engine reviewer asks who returns a memory reservation when a consumer drops a pending stream. | Show which owner retains the reservation at that suspension, its release path on drop, and the cancellation test. Combine ownership, compiler drop paths, and a separate observed counter; do not equate pool accounting with OS memory release. | Use the DataFusion review above. Add a control with another live owner: dropping one handle must not be described as the final release. If source/test navigation alone yields the same verified decision just as quickly, don't build a separate cancellation command. |
| **09 · Dispatch per caller.** A runtime maintainer changes one trait implementation and wants the callers that select it, not every use of the trait. | Return the generic declaration, a selected instance *when established for that call site*, and a separate unresolved runtime choice. [Fixture 2](../../test-fixtures/fixture-2/README.md) already distinguishes two compiled integer instances; its generated-function list is not a site-to-instance map. | Make two typed callers and a third that accepts a trait object chosen at runtime. Reverse lookup must include the matching typed caller, exclude the other, and label the dynamic site possible/unknown rather than confirmed. Park if it only lists implementations like the editor. |
| **10 · Cross-crate public exposure.** A networking maintainer removes a platform type from a supposedly portable API. Who actually imports it through an alias? | Show the downstream type-use site, public re-export chain, concrete declaration and build. This is about a public contract: the dependency need not be a function call. | Three tiny crates: implementation → façade → consumer. Use an alias in a public signature, a private same-name type, and a second configuration where the export is absent. Change only the public export and compile both consumers. Fail on a private lookalike or a build that was never indexed. |
| **11 · Generated build inputs.** A driver maintainer edits a register description rather than the throwaway Rust file generated from it. Where should an agent edit? | Distinguish the compiled generated item, its `include!` site, the generating build step, and an editable input **only where provenance is recorded**. [Cargo supports generating Rust from a specification](https://doc.rust-lang.org/cargo/reference/build-scripts.html); a rebuild trigger by itself does not map an input line to an output item. | In a trusted fixture, change one input entry and rebuild. Its generated item must change; an unrelated entry must not be blamed. Without a source map, return the generator and unresolved input span. Do not run arbitrary build scripts just to answer a query. |
| **12 · Writes to a shared state field.** Before changing a queue state transition, which sites can write that exact field rather than merely read it? | Separate a read, a direct assignment, and a mutable borrow passed to a helper. Name the owning type and site; a mutable borrow is not proof of a write. Start with one typed helper, not whole-program alias analysis. [Existing producer gaps](../graph-producer/BACKLOG-deferred-work-open-decisions.md) and [the source-first field test proposal](../critique01/rust-navigation-coverage-backlog.md) are starting points, not evidence of a competitor miss. | Two types have a field called `state`. Add a read, direct write, helper that writes, and helper that takes `&mut` but does not write. Grade exact sites against source and exercised state transitions. A raw-pointer or opaque external call must stay unknown. Park if ordinary editor references already separate these cases adequately. |

## Build contract shared by the candidates

These are **proposed semantics, not existing CLI flags, schema fields, or a database migration**. Start with the current [query entry points](../../crates/parseltongue-graph-query-commands/src/lib.rs) and preserve the meaning of `callers`/`callees`. An affected error path, a live local, and a field offset are not all “calls.” Reuse direct-call queries for real direct calls; add a typed impact or comparison view where needed. See the [existing query contract proposal](../query-cli/CLI-query-backlog.md) for budgets and compatibility.

| Layer | Minimum implementation requirement | Refuse to infer |
|---|---|---|
| Build and coverage | Identify source revision/content, package and crate target, target triple, enabled features/cfg, dependency/toolchain identity, relevant generated inputs, producer version and published generation. When comparing builds, keep both keys. Report which crates and fact kinds were collected. | No matching rows from an unsupported, failed, stale, or unindexed build does not mean “no dependencies.” Never run a build from a read-only query. |
| Producer | Keep syntax as the source anchor. Reuse semantic rust-analyzer facts for editable source and macro origins; collect typed declarations, lowering, suspension, and layout from a toolchain-pinned rustc adapter at index time. Prefer importing ordinary build artifacts or explicitly authorized local builds. [Current ingredients](../critique01/who-resolves-rust-calls.md) · [compiler adapter proposal](../critique01/compiler-grounded-graph-direction.md). | The parser is not the trait solver. An unsaved editor buffer is not the last compiled artifact. On unsupported compiler versions fall back with a reason; never silently label a syntax guess compiler-confirmed. |
| Identity and relations | Record enclosing item, exact source digest and half-open byte range, relation kind, target declaration, optional selected instance and branch condition. Record generated and editable spans separately. Store field offsets per concrete type/build and locals per suspension, not as unscoped symbol attributes. | A method name, line number, impl ordinal, or shared byte range is not a cross-build identity. If a rename/move cannot be aligned, report an unmatched item instead of a spurious change. |
| Readback | Accept an exact subject, build (or pair), direction and bounded scope. Return source witnesses, relation kinds, evidence source and uncovered scope. An ambiguous name returns alternatives. Page without dropping the evidence that qualifies each row. Keep raw direct calls distinguishable from derived impact paths. | Keep “gated out,” “runtime choice,” “unknown target,” “unsupported producer,” “source changed,” and “truncated” distinct. A historical result may be shown but not advertised as current. |

**Example response contract, in words (04):** input = the `DiskErr → ReadErr` conversion in build B, reverse impact, three-reader fixture. Output = `implicit` at `?` via the error branch and the selected converter; `explicit` at the callback supplied to `map_err`; no row for `bypass`. Each returned site opens in the source matching B. If `core` wasn't indexed and the conversion step cannot otherwise be justified, return the known prefix and missing evidence. An empty, “complete” answer is wrong. This is an expected answer for a future test, not observed Parseltongue output.

## Delivery and promotion gates

1. **Make a falsifiable fixture before changing the mapper.** Pin crate, build and comparator versions. Freeze *which sites should and should not appear*, their owners, and the expected verdict. Promote the small conversion and queue fixtures into versioned project tests before implementation. Independently derive the answer from source, compiler output, and a behavior check where applicable; never seed the published graph with the answer key.
2. **Ship one narrow end-to-end slice.** For 04: see the real exported query fail → add the minimum producer facts → publish → run the exact forward and reverse queries → mutate only the conversion and verify the predicted readers. Rerun 01/02 and the existing query contract tests. A compiler printout, a green schema test, or matching edge counts are not completion.
3. **Attempt to fool it.** Swap two targets without changing the counts, reorder same-name impls, remove a supporting crate, edit the source after indexing, and interrupt a rebuild. Require a failed test, an explicit unknown, or a clearly labelled previous generation as appropriate. Query while compiler execution is disabled; a silently triggered compiler fails the read-path requirement.
4. **Measure the decision, not graph size.** Freeze a new maintenance task before tuning. Give Parseltongue, MCP plus source search, and plain rust-analyzer plus source search the same revision, build inputs, time budget and prompt. Allow each tool its natural workflow, including MCP usage edges and editor references. Grade expected sites found, incorrect sites confidently returned, justified abstentions, and time to the first **verified decision**. Record indexing time and query time separately. Credit ties; do not convert a synthetic win into a market claim.
5. **Decide whether to invest again.** Promote a candidate only after (a) both directions or both builds pass its explicit controls through the published interface, as applicable, and (b) a systems maintainer can use the evidence on a real review. If the incumbent gets the same verified answer just as easily, retain it as parity or stop. The ten-million-line objective has a separate scale gate: measure cold indexing, incremental updates versus a clean rebuild, peak memory, and repeated bounded-query latency on the same corpus. None of the cases here establishes that scale.

**First milestone excludes** a new database, a GUI, whole-kernel indexing, universal dynamic-dispatch resolution, and a claim that static analysis proves runtime safety. If time is short, cut the number of features—not the unaffected control, the compiler/build identity, or the final query readback.

### First implementation ticket: a reproducible 04 acceptance fixture

This fixture is intentionally small enough to copy out of this spec. Save it as `error_policy.rs`. `rustc --edition=2021 --test error_policy.rs -o baseline` and `rustc --edition=2021 --test --cfg changed_policy error_policy.rs -o edited` produce two test binaries. Run both. The checks in `snapshot` are evidence for the expected behavior; they are **not** an implementation of the graph query. Scope the reverse query to the three non-test reader functions so the test harness is not counted as a fourth reader.

```rust
#[derive(Debug)] struct DiskErr;
#[derive(Debug, PartialEq)] enum ReadErr { Retry, Corrupt }
impl From<DiskErr> for ReadErr {
    fn from(_: DiskErr) -> Self {
        if cfg!(changed_policy) { Self::Corrupt } else { Self::Retry }
    }
}
fn load_sector() -> Result<(), DiskErr> { Err(DiskErr) }
fn implicit() -> Result<(), ReadErr> { load_sector()?; Ok(()) }
fn explicit() -> Result<(), ReadErr> { load_sector().map_err(ReadErr::from) }
fn bypass() -> Result<(), ReadErr> { load_sector().map_err(|_| ReadErr::Corrupt) }

#[test]
fn snapshot() {
    let actual = (implicit(), explicit(), bypass());
    let expected = if cfg!(changed_policy) {
        (Err(ReadErr::Corrupt), Err(ReadErr::Corrupt), Err(ReadErr::Corrupt))
    } else {
        (Err(ReadErr::Retry), Err(ReadErr::Retry), Err(ReadErr::Corrupt))
    };
    assert_eq!(actual, expected);
}
```

**Expected query rows before turning on `changed_policy`:**

| Reader | What must be returned for reverse impact on the concrete conversion |
|---|---|
| `implicit` | One affected source site at `?`; the path explains why only the error branch uses this implementation. |
| `explicit` | One affected source site at `ReadErr::from`; `map_err` is given this function as a callback. Do not label it implicit. |
| `bypass` | No affected site. It reads the same sector and returns the same error type but its closure constructs the error independently. |

**Definition of done for the ticket:** freeze these expectations outside the indexer; publish an ordinary mapper generation; query it with the compiler unavailable; compare the exact set of `(reader, site, conversion, relation kind)` tuples. Then publish the changed build. The two dependencies should still exist although their error values changed: **a behavior change need not change the call graph**. Retain both generation keys. If implementing only a forward lookup makes the demo work, the ticket is not done—the maintainer starts from the conversion, not from a reader they already suspect.

# Master learning doc: when to use Parseltongue on a Rust repair

Use Parseltongue when a fact about a particular Rust build could change the edit or the test you choose. Do not index a workspace just to show that you used the tool. This is an addendum to the [agent SOP](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/69804ee1c87106b980bcbd1c6ea766db9fe1398e/docs/parseltongue-sop/SOP.md), not a replacement for its command reference.

## Add one question before the first edit

**What could I learn from this build that would make me change my next step?** Ask this after the first source read, while there is still a decision to make.

| If the uncertainty is… | Do this next | Stop when… |
|---|---|---|
| “Why did this command print an extra line?” | Reproduce it with the binary built from this checkout. Compare expected and actual output; read the code that writes it. | A focused test distinguishes the bug from the fix and the source explains it. Skipping both graphs is a valid outcome. |
| “Which callers or implementations should I inspect?” | Use Codebase Memory (CBM) for a short trace; open the returned definitions and call sites. | You have the edit site. If two candidates remain, say what would distinguish them before switching tools. |
| “Which candidate did this target compile?” or “Is this guard still held at that call?” | Name the package, target and features. Use `parseltongue index` for that configuration; query typed calls (`rustc_thir`) or guard and cleanup relations (`rustc_mir`) at the disputed site. | A fresh row distinguishes the alternatives, or you can say precisely why the answer is unknown. |

## What a useful handoff looks like

In the [pager fixture](fixtures/pager/src/main.rs), CBM correctly finds **both** `page` and `log_only` below `alert`. That is the answer to “where could I edit?” It is not the answer to “would editing `log_only` change the `live` binary?”

Indexing the default and `live` configurations separately gives `alert → log_only` at `src/main.rs:7` for default and `alert → page` at `src/main.rs:5` for `live`. So if the regression is in the `live` alert path, inspect `page`, not `log_only`; keep default as the unaffected control. Running the fixture prints `LOG ONLY` and `PAGE`, respectively. The compiler rows establish which call was compiled; the runs establish what those invocations actually printed. The [worked example](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/69804ee1c87106b980bcbd1c6ea766db9fe1398e/docs/parseltongue-sop/SOP.md#worked-conversation-with-the-cli) has the commands for all three checks.

## When the graph cannot settle it

- **Check the index report, not just the row.** Match the checkout, target and features to this indexing attempt. Check failed and skipped targets, `cbm_indexed`, and `level2_status` for MIR questions. A successful source index does not imply that rustc compiled the target, or vice versa.
- **A failed rebuild can leave a convincing old answer.** A stored `rustc_thir` row describes who produced it, not whether it came from the current edit. Use `ra-hir` for navigation or label an older row as prior evidence. Rebuild the affected configuration before making a current compiler claim. No matching row in an uncovered target means *unknown*, not *no call*.
- **Run the test that distinguishes the alternatives.** Use the same target and features before and after the edit. If you cannot run it, report what remains unverified. In a benchmark, the grader checks the reference fix separately: if even that fix cannot build because an offline dependency is missing, record “could not grade,” not “fix failed.” Restore the dependency and replay the original patches without exposing the reference fix to the agent.

## Record what the tool contributed

In a private Rust repair sweep, we inspected passing fixes made with Parseltongue available but never invoked. A passing test credits the patch; it cannot credit a tool the agent did not use. The useful change to the SOP is to record the choice, not to require a tool call.

At handoff, leave one line: **question → tool used or reason skipped → finding and build/site → decision → test result**. If a query failed or merely confirmed a decision already made, say so. For the pager: “Which callee is in `live`? → rustc THIR → `page` at `src/main.rs:5` → inspect `page`, leave `log_only` alone → `live` printed `PAGE`; default still printed `LOG ONLY`.”

## What the repair experiment taught me about testing this SOP

I could grade the patches without establishing that I had tested this workflow. Both agents passed the named tests on three issues without querying either graph. Neither could run a visible test while editing, and the Parseltongue agent could neither choose features nor re-index its changes. Those ties describe the restricted setup; they do not tell us whether the SOP helps.

For the next comparison, give both agents the same visible repair loop, keep hidden tests in a separate grader, and give the Parseltongue agent the real CLI and guide. Record whether a query changed an edit or test; do not require a query just to count it. Keep a failed grading setup separate from a failing patch.

[Read the field journal or give it to another LLM for review](journal/2026-12-10-rust-repair-experiment.md). It includes the three cases, the missing-dependency replay, the limits of the evidence, and a reviewer prompt that needs no chat history.

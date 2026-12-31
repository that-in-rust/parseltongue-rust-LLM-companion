# Parseltongue v2.1.9 backlog

## v2.1.9 scope · Get the map

**Candidate.** Plain index creates a missing map or returns the saved map with its last refresh time. Use the proposed `refresh_index_for_workspace` command to update it explicitly. Keep the public `--strict` option behind a release flag. [Draft PRD and acceptance checks](workspace-index-interface-prd.md)

## Future ideas

**v2.3.0 or later** · Revisit keeping the map up to date automatically and guiding users through stale results.

The remaining candidates have no assigned release.

### Show lock changes on the first review

The agent should be able to start with “Would you approve this change?” and the diff. It should need no hint about locks.

> The worker notification now runs while the queue lock is held. Was that intentional?
>
> Before · `rayon-core/src/registry.rs:487` · released
>
> After · `rayon-core/src/registry.rs:486` · held

In our local Rayon edit, all 23 broadcast tests passed. The v2.1.8 overview showed three of 15 calls made under the lock. The notification came last. We found it by asking about guards explicitly. A separate one-worker probe confirmed the change. [Review log](../../journals/v218-query-navigation-progress.md)

#### Review criteria

```mermaid
flowchart LR
    A["Save current build"] --> B["Edit and rebuild"]
    B --> C{"Same build settings<br/>and matching call?"}
    C -->|Yes| D["Show lock changes first"]
    C -->|No| E["Explain what is unknown"]
```

Start with one edited method and its direct calls. Compare the full compiler evidence before shortening the response. Let the developer judge intent and runtime impact.

| Priority order | Proposed behavior | Acceptance check |
|---|---|---|
| 1. Preserve the baseline | Keep an identifiable, successful pre-edit snapshot with source fingerprints including local edits, toolchain, packages, features and targets. | Start with uncommitted changes. Force a failed rebuild, then fix the build. The same baseline must survive both attempts. |
| 2. Match the call | Match the enclosing method, resolved callee and source context across line shifts. Require a unique match and evidence for the same lock. | Insert blank lines above the call. It still matches. Duplicate the call in indistinguishable contexts or remove it. Return `unknown` for the unmatched comparison and show the candidates or reason. |
| 3. Lead with the change | On the first default review, show the changed call, both file locations and both lock states within 8,192 bytes. | Run the Rayon cases below without a lock filter, expanded output or follow-up query. A hint to ask about locks counts as a miss. |
| 4. Explain uncertainty | Distinguish confirmed changes, confirmed unchanged states and missing evidence. Give the next command or selection needed to recover. | Try a missing baseline, stale source, failed target, different features and a branch-dependent guard. Each returns `unknown` with a specific reason. Strict mode rejects invalid builds. |

#### Proposed review test

Use [Rayon v1.11.0](https://github.com/rayon-rs/rayon/blob/7af20d7692d5decbcb4adcaa079cd607e3e50814/rayon-core/src/registry.rs#L465-L489). Save the original once and compare each edit independently against it. Start with the diff for `Registry::inject_broadcast`. Capture the first answer before running a focused query.

| Edit | Expected first answer | Independent check immediately before notification |
|---|---|---|
| Move the closing brace below the wake-up loop | Flag released → held, line 487 → 486 | `try_lock()` returns `WouldBlock` |
| Make the same move and add `drop(broadcasts)` before the loop | Released → released, no warning | `try_lock()` succeeds |
| Change only whitespace above the loop | Same state, no warning | `try_lock()` succeeds |

Run the broadcast tests and probe separately in disposable checkouts. Record the patch hashes, query history, first answers, timings and verdicts using the [review protocol](../../AGENTS.md#testing-the-review-experience). Count false alarms and unknowns separately. The first two edits have a v2.1.8 baseline. The whitespace case is new.

**First review task** — Turn the two recorded Rayon edits into a replay that fails when the first response omits the change or warns on the explicit drop. [Reproduction steps](../../README.md#is-the-mutex-held-at-the-wake-up) · [v2.1.8 open questions](../v218/PRD.md#product-decisions-still-open)

### Make repeated reviews cheaper

| Candidate | Check |
|---|---|
| Reduce source search and snippet latency | Each took about four seconds on the v2.1.8 replay. Compare ten cold and ten warm runs per command on the same checkout. Separate Codebase Memory startup from lookup, report median and p95, and verify identical source hits, snippets and three resolved callers. |
| Carry a selected graph result into Rust review | Search for `inject_broadcast`. Offer both methods. Select `Registry::inject_broadcast` once and retain its identity through the callers and comparison queries. A misspelled receiver must return zero unrelated rows. |
| Repair a missing Codebase Memory index | Reuse a current Rust snapshot built without the graph. Restore graph access, rerun indexing and verify that search works and the Rust build identity stays the same. |

### Longer term

- **Execution order.** Can a success reply bypass a failed write? Start with two opposite branches and require a source-linked path.
- **Broader comparisons.** Extend to changed callees, drops, cleanup paths and whole workspaces after call matching handles ambiguous cases.
- **Adoption.** Measure unprompted use and time to a correct decision with independent reviewers. The same-reviewer replay measures what the CLI surfaces.

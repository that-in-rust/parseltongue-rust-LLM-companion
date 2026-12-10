# D03 PRD: From a function name to a build answer in one query

**One-day release goal:** A Rust systems programmer who finds `alert` in Codebase Memory can ask which function it calls in a particular Rust build, without first searching for a compiler-generated name. This is a proposed workflow; the [recorded walkthrough](a01-p3-objective.md#run-the-demo-by-hand) shows what v1.9.0 does today.

**Phase boundary:** D02 owns failed rebuilds, preservation of the last good snapshot, and how its status is reported ([D02-00b](../history/d02-phase-20261207/backlog.md#L16)). Take that as given. D03 reads the selected snapshot; it does not change publication, define another freshness field, or gate release on D02 recovery tests. D02 also lists general name resolution under [D02-04](../history/d02-phase-20261207/backlog.md#L27). Use that work where available; do not build a second resolver.

## The decision at the terminal

Codebase Memory correctly finds `page` and `log_only` in the [pager source](pager/src/main.rs). The release decision is narrower: **if this binary is meant to page someone, can we ship this build?** After indexing, the proposed interaction is one command per build:

```sh
parseltongue callees --dataset-file-path live.db --entity alert
```

| Saved build | Verified v1.9.0 answer using the exact key | Decision for this example |
|---|---|---|
| Default | `src/main.rs:7 → log_only`, `default:pager:bin:pager`, `rustc_thir` | No: this build takes the logging route. |
| `live` | `src/main.rs:5 → page`, `live:pager:bin:pager`, `rustc_thir` | Yes: it includes the paging route. The toy only prints `PAGE`; it does not notify anyone. |

The evidence already exists. On v1.9.0, asking for `alert` directly in the live snapshot returned `not_found` (exit 3); `search` followed by exact-key `callees` returned the line-5 row. D03 removes that extra query without changing what counts as evidence.

## What `callees` must do

- **Exact key:** Keep the existing successful lookup and JSON rows unchanged. Existing scripts and the recorded demo must keep working.
- **One matching caller:** Accept a bare name matching the complete final `::` segment of a recorded caller identity in the selected dataset. Return the same target, source span, build key, and evidence source as the exact-key query. Do not combine results across builds.
- **Several matching callers:** Exit 3 with `status: ambiguous`, distinct exact candidate keys in stable order, and no rows. A candidate key can be used directly for a follow-up query.
- **No match:** Exit 3 with `status: not_found` and no rows. Do not guess from a substring or imply that a missing function has no callees.

## How we decide to ship

Test the release-candidate executable in a fresh process against saved datasets, without Cargo or rustc on `PATH`. Compare full result rows, not just counts.

| Gate | Pass condition |
|---|---|
| Unique name and build selection | One `callees --entity alert` per pager dataset returns exactly the corresponding row above; the other build's route is absent. No preliminary `search` or pasted hash. |
| Ambiguity and recovery | Give `a::alert` and `b::alert` different callees in one fixture. `alert` returns both exact keys and no rows; querying each exact key returns only its own rows. |
| Missing name | `aler` does not match `alert`. The command reports `not_found`, distinct from `ambiguous`. |
| Compatibility | The exact-key path from the v1.9.0 walkthrough still returns the same evidence rows. The new one-command path works on those same snapshots without rebuilding them. |

**First action:** run these gates against the integrated D02 CLI. If it already passes, D03 ships the verified one-command walkthrough, not duplicate implementation. Otherwise, change only the missing behavior at the [existing `callees` boundary](../../crates/parseltongue-v2-rustc-adapter/src/e2e_query_cli_runner.rs#L77-L98). Update the walkthrough only after the gates pass. If they do not pass in time, use the existing exact-key video and do not advertise the shortcut.

**Out of scope:** changes to `index`, new graph storage, new query verbs, automatic handoff between the tools, or a new video. The measure of success is two queries down to one for a unique name, with the same compiler evidence and no guessed target.

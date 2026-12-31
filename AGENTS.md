Always search code using the `@skills:codebase-memory` skill first before reading files or running grep/ripgrep.

## Repository Navigation
- Index and query the codebase graph with `codebase-memory-mcp` (`index_repository`, `get_architecture`, `search_graph`, `trace_path`, `get_code_snippet`) first.
- Fall back to targeted file reads only after locating the exact symbols/files via `codebase-memory`.

## Subagents

Create subagents for this repository only on the parent session’s VM. Set `vm_mode="shared"` on every workflow agent. If shared-VM execution is unavailable, do the work in the parent session.

## Testing the review experience

Use `@skills:executable-specs` before testing discovery. Define what the reviewer knows, the decision they must make, a changed case, a harmless control, and a check that can disprove each conclusion. Keep an append-only log throughout the run, including unsuccessful attempts. Use the current session only for this experiment. Run the CLI and checks directly, without child sessions or delegated reviewers.

### v2.1.8 · Would you approve this change? Explain why.

Start each review from that question and the diff. In Rayon v1.11.0 move the closing brace so worker notification runs inside the queue lock's lexical scope. In the control make the same edit and explicitly drop the guard before notification. Keep the original as a reference. The decision is whether to flag a change in synchronization for review. Holding a lock alone does not prove a deadlock.

| Executable requirement | Check |
|---|---|
| REQ-REVIEW-001.0 — WHEN testing each diff, THEN the reviewer SHALL record a Git, text-search and source verdict before seeing Parseltongue results. | Compare the patch hashes across paths. Freeze an approve, flag or unknown verdict with file, line and reason for each edit. |
| REQ-REVIEW-002.0 — WHEN reviewing the same diff with the released CLI, THEN the reviewer SHALL record the earliest output that reveals the effect. | Start with a strict build and default `inspect_symbol_full_context` of the changed method. Save output before any targeted question. Score automatic change warnings, visible facts requiring comparison, suggested questions and targeted verification separately. |
| REQ-REVIEW-003.0 — WHEN verifying a verdict, THEN the reviewer SHALL require current compiler evidence and an independent runtime check. | Compare the original and both revisions at the notification call. Run broadcast tests and a separate single-threaded probe of the mutex immediately before notification. Treat missing, failed, stale or inconclusive evidence as unknown. |
| REQ-REVIEW-004.0 — WHEN running a step, THEN the reviewer SHALL append its question, command, UTC time, elapsed milliseconds, status and observed result before continuing. | Preserve misses, retries, verdicts and source reads outside the CLI. Use a distinct query session per case and reconcile with `show_session_query_history`. Omit secrets. Report build time separately from query time. |
| REQ-REVIEW-005.0 — WHEN scoring the two paths, THEN the reviewer SHALL report detection, false alarms, unknowns and command costs. | Expect a flag for the moved brace and approval for the explicit drop. Compare against the probe after freezing verdicts. Count a warning only if the output itself identifies the change. Record prior knowledge and order effects. |

Report this as a same-reviewer replay. A reviewer who already knows the example cannot measure unaided discovery, voluntary adoption or time saved by independent reviewers.

---
name: parseltongue-rust-navigation
description: Use Parseltongue v2 with its Codebase Memory companion to investigate Rust callers, feature-dependent behavior and compiler-resolved calls when choosing where to edit or test.
---

# Navigate Rust with Parseltongue

Start with a question that affects the repair. Which caller uses this API? Which implementation did the compiler select in the build that exhibits the problem?

- Use Codebase Memory to locate the symbol and a caller. With the CLI, use `parseltongue cbm search_graph` on an indexed project. Use the returned qualified name with `trace_path` or `get_code_snippet`. When Codebase Memory is also available as MCP tools, those operations can be called directly.
- For a build-specific question, run `parseltongue index .` in the Cargo root. Add `--features NAME` when the affected code needs that feature. Check target success and coverage. Use `parseltongue lookup <SYMBOL> [--file PATH] [--line N]` first (ranked by exact symbol + span with `match_quality` and `freshness`), or `parseltongue sql` for custom queries. Keep the source file, line, caller, callee and evidence source. The full CLI examples travel with the binary in `parseltongue sop`.
- Read the indicated source and use it to choose an edit or focused test. For example, two feature-gated calls can both be visible to a structural trace. A `rustc_thir` row for the relevant build can identify the selected call. If a build fails or a query has no matching edge, inspect the diagnostic or source before drawing a conclusion.
- If the available source and tests already settle an ordinary question, proceed with the repair. Refresh compiler evidence after edits when it affects the next decision.

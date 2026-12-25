Always search code using the `@skills:codebase-memory` skill first before reading files or running grep/ripgrep.

## Repository Navigation
- Index and query the codebase graph with `codebase-memory-mcp` (`index_repository`, `get_architecture`, `search_graph`, `trace_path`, `get_code_snippet`) first.
- Fall back to targeted file reads only after locating the exact symbols/files via `codebase-memory`.

## Subagents

Create subagents for this repository only on the parent session’s VM. Set `vm_mode="shared"` on every workflow agent. If shared-VM execution is unavailable, do the work in the parent session.

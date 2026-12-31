# Parseltongue v2.1.9 PRD · Draft

## Candidate · Get the map or refresh it

**Get the map.** Check for a saved map matching the workspace and build settings. Create it if missing. Otherwise reuse it and report when it was last refreshed.

```sh
parseltongue index_workspace_code_graph .
```

Example response for an existing map, with an illustrative timestamp:

> Using the saved map. Last refreshed 2026-12-31 13:14:00 UTC.

**Refresh the map.** Proposed four-word command for an explicit refresh:

```sh
parseltongue refresh_index_for_workspace .
```

Reuse the existing rebuild behavior. Keep `rebuild_workspace_code_graph` and `index_workspace_code_graph --force` for existing scripts. Automatic updates are a [v2.3.0 or later topic](agent-edit-review-backlog.md#future-ideas).

## Acceptance checks

- **REQ-RUST-289.3** Run plain index twice on a clean project. Verify the first call creates a searchable map. The second reports `reused: true` and the same `last_refreshed_at` in UTC. Use the last successful index time, including for v2.1.8 maps. Report unknown if unavailable.
- **REQ-RUST-290.3** Edit a file. Repeat plain index before and after cooldown. Verify the snapshot and timestamp stay the same and neither Codebase Memory nor the compiler reindexes. Run the proposed refresh. Verify the edit appears and the timestamp advances. A failed refresh must report failure and preserve the previous successful timestamp.
- **REQ-RUST-291.1** Keep the underlying checks. With the release flag off by default, omit `--strict` from help, guides, examples and suggestions. Reject explicit use with exit 2 and explain how to enable it.
- **REQ-RUST-292.1** With the flag on, verify the [v2.1.8 strict behavior](../v218/PRD.md#req-rust-2851--build-freshness). A strict check alone must never trigger a refresh.

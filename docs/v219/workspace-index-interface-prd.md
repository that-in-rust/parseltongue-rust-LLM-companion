# Parseltongue v2.1.9 PRD · Draft

**Get the code map.** Create it on first use. Reuse the saved map for the same workspace and build settings.

```sh
parseltongue index_workspace_code_graph .
```

Refresh only on explicit request with `parseltongue rebuild_workspace_code_graph .` or the existing `--force` option. Automatic updates are a [v2.3.0 or later topic](agent-edit-review-backlog.md#future-ideas).

## Acceptance checks

- **REQ-RUST-289.2** Start with the plain command above on a working project. Verify that it creates a searchable map.
- **REQ-RUST-290.2** Edit a file. Repeat the plain command before and after cooldown expires. Both runs must reuse the same snapshot. Verify each explicit refresh path picks up the edit.
- **REQ-RUST-291.1** Keep the underlying checks. With the release flag off by default, omit `--strict` from help, guides, examples and suggestions. Reject explicit use with exit 2 and explain how to enable it.
- **REQ-RUST-292.1** With the flag on, verify the [v2.1.8 strict behavior](../v218/PRD.md#req-rust-2851--build-freshness). A strict check alone must never trigger a refresh.

# Parseltongue v2.1.9 PRD

## Priority 1 · Make the first index simple

A developer opening a Rust project should need one command. Parseltongue should tell them when the saved map is out of date and how to refresh it.

```sh
parseltongue index_workspace_code_graph .
```

If the source changed and indexing reused an older map, show this guidance for the default workspace.

> Your code changed since the last build. To update the map, run `parseltongue rebuild_workspace_code_graph .`

The rebuild command forces a refresh. Strict mode checks whether the result is current and the selected build succeeded. Keep that capability in every build. A release flag controls access to the public `--strict` option.

### Release behavior

| Release flag | What the user sees | What automation can do |
|---|---|---|
| Off by default | One indexing command. Help, examples, agent guides and suggested commands omit `--strict`. | Read freshness, build status and failed targets from JSON. Explicit `--strict` requests fail clearly. |
| On | The same first command. Advanced help documents `--strict`. | Existing v2.1.8 scripts can request strict exit codes. |

**Compatibility.** A script that passes `--strict` needs a release with the flag enabled. Document that in the release notes. A disabled option must never silently downgrade a strict request to an ordinary query.

### Acceptance checks

| Requirement | How to verify |
|---|---|
| REQ-RUST-289.1 · WHEN a user starts with a clean workspace, THEN the quickstart SHALL teach the plain command first. | Run the first example on a working project in both releases. Expect exit 0, current freshness and a successful build. |
| REQ-RUST-290.1 · WHEN indexing returns a stale map, THEN the CLI SHALL explain why and give a runnable rebuild command with the same workspace, package, features and targets. | Edit a file during cooldown. Check the message above, run the suggestion and verify current evidence. Repeat with a non-default selection. Keep stdout valid JSON and distinguish a compiler failure from stale reuse. |
| REQ-RUST-291.1 · WHEN the release flag is off, THEN every public CLI entry point SHALL disable the option and preserve internal freshness checks. | Check help, guide, examples and follow-up arguments. Pass `--strict` to index, rebuild, focused queries, full context, source search and snippets. Expect exit 2 with an explanation before execution. Exercise the internal checks on current, stale, failed and missing evidence. |
| REQ-RUST-292.1 · WHEN the release flag is on, THEN strict requests SHALL retain the v2.1.8 contract. | Repeat the [build freshness tests](../v218/PRD.md#req-rust-2851--build-freshness). Expect 0 for current success, 1 for stale or failed builds and 3 for a query missing its snapshot. Verify that `--strict` alone cannot force a rebuild. |

The next [backlog item](agent-edit-review-backlog.md) uses these checks internally when comparing two builds.

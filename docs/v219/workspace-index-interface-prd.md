# Parseltongue v2.1.9 PRD · Draft

**One job.** Help a developer or agent answer “Is my code map up to date?” and refresh it if needed.

```sh
parseltongue index_workspace_code_graph .
```

| Result | What the user sees |
|---|---|
| Current | Your code map is up to date. |
| Stale after an edit | Your code changed since the last build. To update the map, run `parseltongue rebuild_workspace_code_graph .` |
| Build failed | The build failed. Check the compiler errors. |

Use the existing JSON response. For stale results, give the agent the same rebuild command in `next_questions[].argv`, preserving the workspace, packages, features and targets.

## Acceptance checks

- **REQ-RUST-289.1** Start the quickstart with the plain command above. On a working project, verify exit 0, current freshness and a successful build.
- **REQ-RUST-290.1** Edit a file during cooldown. Run the suggested command and verify the map becomes current. Repeat with non-default build settings. Break the build and verify the CLI reports failure separately.
- **REQ-RUST-291.1** Keep freshness checks in every build. With the release flag off by default, omit `--strict` from help, examples, guides and suggestions. Reject explicit use with exit 2 and explain how to enable it. Mention the impact on existing scripts in the release notes.
- **REQ-RUST-292.1** With the flag on, rerun the [v2.1.8 strict checks](../v218/PRD.md#req-rust-2851--build-freshness) across all supported commands. Strict mode checks freshness. Rebuild forces a refresh.

[Future ideas](agent-edit-review-backlog.md#future-ideas)

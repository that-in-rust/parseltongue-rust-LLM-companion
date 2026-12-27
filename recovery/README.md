# Parseltongue local work recovery

This branch preserves the previous checkout at 1cc3e80ac, three loose text files and the original stash commits as additional parents. No stashes were applied to main.

| Commit | Work |
|---|---|
| 11c8ad731 | demo/mcp-rust-handoff |
| 5678dfc7f | eval01 |
| 714d8cb0d | D03 docs |

To inspect a stash, use `git stash show --include-untracked -p <commit>`. To recover it separately, start a clean worktree at its first parent and run `git stash apply --index <commit>`.

# demo01 · Technical cut: the two drops in mini-redis

New to Rust? Start with the [three-minute, three-file introduction](../demo01/README.md). This original 59-second cut applies the same handoff to mini-redis.

[Watch the narrated, captioned MP4](shutdown.mp4) · [Recorded evidence](receipt.json) · [Replay script](replay.py)

**Review request:** Move `drop(state)` below the notification in `Db::shutdown_purge_task`. Would that preserve the lock-release order? The video shows selected fields from actual tool output and the matching source, not a recording of an autonomous agent or a timing comparison.

1. **Scout.** Codebase Memory MCP 0.12.1 indexed the full [fixture](../../../test-fixtures/fixture-3/mini-redis). `search_graph` located the method at `src/db.rs:273–284`. Its one-hop `trace_path` correctly identified `DbDropGuard::drop` as the caller. The [source at line 116](../../../test-fixtures/fixture-3/mini-redis/src/db.rs#L113-L117) confirms it. Its *outbound* trace also suggested that destructor as a callee (`heuristic`, 0.75). That's a reason to check, not a claim that MCP can't show the source: `get_code_snippet` returns the entire method.
2. **Verify.** Parseltongue 1.9.0 indexed the same source, default features on macOS arm64, rustc 1.90.0; 3/3 targets succeeded. `search` supplied the build's owner key; `impact` returned the incoming line 116 and the outgoing targets at lines 282 and 283. The replay invokes the query binary by absolute path with `PATH=/nonexistent`. Compiler hashes can vary; the replay does not hard-code them.
3. **Decide.** At [line 276](../../../test-fixtures/fixture-3/mini-redis/src/db.rs#L273-L284) `state` takes the mutex guard. Rust selected `core::mem::drop` at 282, followed by `Notify::notify_one` at 283. Moving the drop below the notify would keep the guard through the notification. Preserve the order. This doesn't show the waiting task ran or measure the cost of contention.

## Replay both tools

From this checkout on macOS or Linux with Python 3, Git, tar, Cargo/rustc, `codebase-memory-mcp` and the [Parseltongue v1.9.0 binary](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/releases/tag/v1.9.0):

```sh
python3 docs/history/demo/replay.py --pt /absolute/path/to/parseltongue
```

The script extracts the committed fixture, builds both indexes in a fresh directory, checks target success, and prints the paths and evidence. The first build may fetch Cargo dependencies. All unabridged query JSON stays in the printed run directory, together with the DuckDB file and a `receipt.json` for comparison. Keep the parent path short on systems with Unix socket limits (`--work-parent /short/writable/path`). The compiler does not run during the readback. No indexing of your working tree, upload, model API, or MCP-to-Parseltongue plugin is required.

The fixture [provenance](../../../test-fixtures/fixture-3/SOURCE.json) identifies mini-redis `3d93b42bc363220f85af4fc9e1bebd35b588a4a3`. This is one matched review on one build, not a general error rate for either tool.

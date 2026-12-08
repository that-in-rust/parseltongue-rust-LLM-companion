# Parseltongue

**Use Codebase Memory MCP to find the code. Ask Parseltongue what Rust compiled at the line you’re about to change.**

Parseltongue saves selected compiler facts for one Rust build in a DuckDB file. A coding agent can query that file for call targets, source spans and operations Rust inserts without starting Cargo, rustc or an editor. It complements a repository graph; neither tool calls or requires the other.

[**Watch demo01: One slot, two jobs (3:00)**](docs/demo01/demo01.mp4) · [Replay the three-file example](docs/demo01/README.md)

A bad job takes the only worker slot and is rejected. Can the next job still get in? Codebase Memory traces the caller. Parseltongue shows the cleanup Rust inserted without a handwritten unlock. Run it, then change one line and watch the second job go from **accepted** to **busy**.

Already know Rust? The [59-second mini-redis cut](docs/demo/shutdown.mp4) follows a lock release during shutdown on a real codebase. [Replay it](docs/demo/README.md) · [Inspect the evidence](docs/demo/receipt.json)

## One review, two questions

In [mini-redis](test-fixtures/fixture-3/mini-redis/src/db.rs#L273-L284), a reviewer wants to move `drop(state)` below `notify_one()`. There are two different `drop`s in this shutdown path.

1. **Who starts shutdown?** Codebase Memory finds `Db::shutdown_purge_task` and correctly traces its caller to `DbDropGuard::drop`. Its snippet shows the method, including the lock and notification. Its outbound trace also proposes that destructor as a callee, marked heuristic.
2. **What does line 282 actually call?** Parseltongue’s `impact` result identifies `core::mem::drop` at `src/db.rs:282` (`rustc_thir`, `default:mini-redis:lib`). The destructor at [line 116](test-fixtures/fixture-3/mini-redis/src/db.rs#L113-L117) starts shutdown; it isn’t what this line invokes.

**Review decision:** keep the explicit drop before the notification. `state` is the mutex guard acquired at line 276. Moving the drop would hold that guard through the wake-up call at line 283. The source and compiler identify the ordering; neither tells us when the waiting task ran.

## How the pieces fit

```text
The agent carries the source location between tools.

Explore:  Agent --> Codebase Memory --> method and caller
Verify:   Agent --> Parseltongue    --> target, span and build

Index:    Cargo / rustc --> typed calls and MIR facts --> DuckDB
Read:     Saved DuckDB  --> offline Parseltongue CLI  --> JSON
```

If the first lookup and source already settle the question, stop there. Reach for the second tool when the edit depends on which Rust target was selected or on compiler-inserted behavior. There is no shared database or automatic handoff.

## Try the shipped CLI (v1.9.0)

Get the [prebuilt binary](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/releases/tag/v1.9.0) or build with `cargo build --release --bin parseltongue`. Indexing needs a compatible Rust toolchain and dependencies. The example assumes the binary is on `PATH`; `jq` is used only to select and display fields.

```sh
# Use a fresh output path. Check the report, not just the exit code.
work=$(mktemp -d)
db="$work/mini-redis.duckdb"
parseltongue index --workspace test-fixtures/fixture-3/mini-redis \
  --target-dir "$work/target" --output "$db" > "$work/index.json" &&
jq -e '.targets_succeeded == 3 and .targets_failed == []' "$work/index.json"
```

Only continue if the target check passed. Select the compiler owner from **this build**, not a hash copied from the video:

```sh
key=$(parseltongue search --dataset-file-path "$db" --query shutdown_purge_task |
  jq -er '[.matches[] | select(startswith("mini_redis[") and endswith("::shutdown_purge_task"))] | if length == 1 then .[0] else error("ambiguous or missing owner") end') &&
parseltongue impact --dataset-file-path "$db" --entity "$key" |
  jq '.outgoing[] | select(.file == "src/db.rs" and .line_columns[0] == 282) | {target, file, line_columns, evidence_source, build_config_key}'
```

`impact` shows incoming and outgoing edges. Use `callers` or `callees` for only one direction. For compiler-inserted operations, v1.9.0 also exposes `implicit-try`, `unwind-cleanup`, `live-guards` and `vtable-unsize`; run `parseltongue --help` for exact flags.

## Scope

- Answers describe the indexed configuration, not unbuilt edits or runtime behavior. A missing edge is not proof there are no callers. A trait-wide result is not a complete list for one concrete implementation.
- Keep the last good snapshot. A failed target can still produce an empty or partial database and exit zero. The rust-analyzer overlay is not on the ordinary v1.9.0 `index` path.
- This demo used Codebase Memory MCP 0.12.1 and Parseltongue 1.9.0 on the same [pinned source](test-fixtures/fixture-3/SOURCE.json). It establishes one decision, not a general accuracy or speed ranking.

[Detailed fixture comparison](differentiation-doc.md) · [Verification spec](docs/d01-phase-20261205/A05A-Proposal-3-Executable-Specs.md) · [Architecture proposals](docs/d01-phase-20261205/A03-Architecture-Proposals.md)

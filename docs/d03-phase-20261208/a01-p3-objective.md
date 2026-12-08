# D03: Starting architecture and architecture difference with Codebase MCP

**The demo question: does this build page the on-call engineer, or just write a log?** The source contains both choices. Codebase Memory MCP correctly shows where both live. Parseltongue can answer a narrower question: which call did the Rust compiler include in the build we're about to ship? In this tiny example, a person can also read the switch by hand. Its purpose is to make both tools' answers easy to check.

[Watch the 63-second narrated demo: Does this build page anyone?](pager-demo.mp4) The film is a paced playback of captured commands and results, with English captions. Read levels 1 and 4 to follow the story. Levels 2 and 3 show where the answers come from. The [manual replay](#run-the-demo-by-hand) uses released commands; the [CLI change](#one-day-shipping-decision) is a proposal, not part of the demo.

## Level 1 / The person at the terminal

Start with two questions about the same alert. Stop after the first if navigation is all you need.

```text
One source file. Two questions.

Who calls alert?       You --> Codebase Memory --> main calls alert
Which route is live?   You --> Parseltongue   --> build + line + target
```

MCP is how an agent can ask Codebase Memory questions. We use its terminal interface so a human can ask the same questions. A **caller** starts a call; a **callee** is what it calls. You carry the name `alert` between tools. Neither tool invokes the other, and they do not share a database.

## Level 2 / How the two indexes are made

An index is a saved set of facts you can look up later. Read each column downward. The important difference is who supplies the call target, not whether the file is SQLite or DuckDB.

```text
Two writers start from the same Rust source.

CODEBASE MEMORY                  PARSELTONGUE v1.9.0
---------------                  -------------------

Rust files and manifests         Cargo project and features
           |                                |
           v                                v
Tree-sitter parser               Cargo target discovery
           |                                |
           v                                v
Built-in Rust resolver           External Rust compiler
Names, scopes, type hints        Typed calls and control flow
           |                                |
           v                                v
SQLite project graph             Selected build facts in DuckDB
```

Codebase Memory does more than match text: its native resolver uses information about types and imports and can record the strategy and confidence for a call.[1][2] It reads a subset of `Cargo.toml`; that does not mean it ran Cargo with our `live` switch.[3]

On our side, [the CLI](../../crates/parseltongue-cli-dispatcher-binary/src/main.rs#L75-L122) asks [the collector](../../crates/parseltongue-v2-rustc-adapter/src/rustc_thir_mir_collector.rs#L72-L129) for two compiler views. **THIR** is where we read typed calls, including the pager target. **MIR** is where we read selected facts about error returns and cleanup. We collect those facts; we don't implement the Rust type checker, save the entire compiler, or record what happened at runtime.

## Level 3 / Inside the reader: follow one saved call

At query time neither tool needs to run the pager. Here is the path from a question to an answer in the versions tested.

```text
Follow a name in the source map, or a site in a saved build.

Codebase Memory
  trace_path(alert) --> project graph --> follow CALLS links one hop
                                         --> main, page, log_only

Parseltongue
  search(::alert)   --> chosen snapshot --> exact name for THIS build
  callees(name)     --> rows by caller  --> target, file, line, build
```

The [four Rust crates](../../Cargo.toml#L1-L7) play different roles: the CLI routes commands; `core-row-types` defines a fact; `table-store-traits` defines read/write operations; `v2-rustc-adapter` implements compiler collection, DuckDB storage and query handling. On a read, the CLI [opens the snapshot](../../crates/parseltongue-cli-dispatcher-binary/src/main.rs#L170-L190); the store [loads rows](../../crates/parseltongue-v2-rustc-adapter/src/indexed_adjacency_store.rs#L53-L70) and [looks up outgoing rows by owner](../../crates/parseltongue-v2-rustc-adapter/src/indexed_adjacency_store.rs#L370-L384). It is not a server keeping the compiler alive. We repeated the pager `callees` queries with Cargo and rustc off `PATH`.

## Level 4 / One source file, two different builds

In [the entire program](pager/src/main.rs), `fn` defines a function and `page();` says “run `page`.” Read `#[cfg(feature = "live")]` as “only compile the next statement if the `live` switch is on.” `not(...)` reverses the condition. This is a build choice, not an `if` checked when the program runs.[5] Both destination functions are written in the file; what changes is the call **inside `alert`**. Our toy `page` only prints `PAGE`; nobody gets paged.

```text
Predict the output before running the program.

SOURCE MAP                   CALL IN THIS BUILD             OUT
main --> alert               default build                  LOG ONLY
         |                     src/main.rs:7 --> log_only
         +--> page
         +--> log_only       live build                     PAGE
                               src/main.rs:5 --> page
```

This gives the audience a decision: **if this binary is supposed to page, don't ship the default build.** The graph identifies both routes; the compiler rows identify one route per build; running each binary independently checks our prediction. This is not a claim about notifications in a production system.

## Run the demo by hand

From the repository root, copy the [two-file example](pager/) to a fresh directory. Use Bash, Cargo/rustc (tested: 1.90.0), Codebase Memory MCP 0.12.1, Parseltongue 1.9.0 and `jq`. Set `PT` to the released executable on your machine. `jq` below displays selected fields; remove a pipe to see the original JSON. Keep both snapshots in separate files.

```sh
work=$(mktemp -d)
cp -R docs/d03-phase-20261208/pager "$work/pager"
cd "$work/pager"
PT="$HOME/Downloads/parseltongue-v1.9.0-macos-arm64"
export CARGO_TARGET_DIR="$work/target"
```

**1. Map the source.** Index once, then ask about calls one step in either direction from `alert`:

```sh
codebase-memory-mcp cli index_repository --repo-path "$PWD" --mode full | jq -r .status
codebase-memory-mcp cli trace_path --project "$PWD" --function-name alert \
  --direction both --depth 1 --format json | jq -r '
  (.callers.groups[].rows[] | "caller: " + .[0]),
  (.callees.groups[].rows[] | "callee: " + .[0])'
```

```console
indexed
caller: main
callee: page
callee: log_only
```

**2. Index the two builds.** Same source, one switch. Each command must report one success and no failures; do not read an empty index as evidence that no call exists.

```sh
"$PT" index --workspace . --target-dir "$work/target" --output "$work/default.db" \
  | jq -ce 'select(.targets_succeeded == 1 and .targets_failed == []) | {targets_succeeded,targets_failed}'
"$PT" index --workspace . --features live --target-dir "$work/target" --output "$work/live.db" \
  | jq -ce 'select(.targets_succeeded == 1 and .targets_failed == []) | {targets_succeeded,targets_failed}'
```

```console
{"targets_succeeded":1,"targets_failed":[]}
{"targets_succeeded":1,"targets_failed":[]}
```

**3. Ask what `alert` calls in each saved build.** `search` gives the compiler's exact name for this build; `callees` uses that name. The loop simply runs the same two commands on each file. The target name after the last `::` is what you would look up in the source.

```sh
for build in default live; do
  db="$work/$build.db"
  key=$("$PT" search --dataset-file-path "$db" --query '::alert' \
    | jq -er '.matches | select(length == 1) | .[0]') || break
  "$PT" callees --dataset-file-path "$db" --entity "$key" | jq -r '
    .rows[] | "\(.build_config_key)  \(.file):\(.line_columns[0])  \(.target|split("::")|last)  \(.evidence_source)"'
done
```

```console
default:pager:bin:pager  src/main.rs:7  log_only  rustc_thir
live:pager:bin:pager  src/main.rs:5  page  rustc_thir
```

**4. Test the prediction.** These are stdout lines; Cargo can also warn on stderr about the unused function in each build.

```sh
cargo run --quiet --offline
cargo run --quiet --offline --features live
```

```console
LOG ONLY
PAGE
```

## How Codebase Memory was used to draw this architecture

Two fresh **full-mode subtree indexes**, not two whole-repo audits: Parseltongue `crates/` at `5304b4f` (crate sources unchanged at `origin/main` `e80c5b1` and from release `v1.9.0`), and upstream Codebase Memory `internal/cbm/lsp/` at `809b60f`. Codebase Memory reported 766 nodes / 2,676 edges for the former and 3,437 / 18,972 for the latter. These are scope receipts, not performance scores.

| What we asked Codebase Memory | What it returned | What we checked in source |
|---|---|---|
| From `run_index_command`, trace outbound one hop. | 11 callees; among them `discover_workspace_targets`, `collect_level1_thir_calls`, `collect_level2_mir_lifecycle` and `persist_indexed_dataset_snapshot`. | The graph points at the write **trait**. The [CLI constructs `V2IndexedAdjacencyStore`](../../crates/parseltongue-cli-dispatcher-binary/src/main.rs#L85-L111); its [concrete implementation](../../crates/parseltongue-v2-rustc-adapter/src/indexed_adjacency_store.rs#L222-L265) creates `v2_edges` and `v2_build_coverage`. |
| Who calls Codebase Memory's own `rust_emit_resolved_call`? Trace inbound one hop. | Four callers, including `rust_resolve_call_expression_inner` and `rust_emit_operator_call`. | `get_code_snippet` found the emitter at `rust_lsp.c:4133-4136`; the adjacent function actually records caller, callee, strategy, confidence and source range.[2] |

To repeat, set `P` to the absolute `crates` path and `C` to the absolute `internal/cbm/lsp` path in the respective checkouts. `index_repository` has its own JSON output on this CLI version:

```sh
codebase-memory-mcp cli index_repository --repo-path "$P" --mode full
codebase-memory-mcp cli trace_path --project "$P" --function-name run_index_command --direction outbound --depth 1 --format json
codebase-memory-mcp cli index_repository --repo-path "$C" --mode full
codebase-memory-mcp cli trace_path --project "$C" --function-name rust_emit_resolved_call --direction inbound --depth 1 --format json
```

`search_graph` located the symbols; `get_code_snippet` and `check_index_coverage` guarded against drawing from names alone. No coverage issue was recorded for the five Parseltongue files checked or `rust_lsp.c` and `rust_cargo.h`. The upstream subtree did report nine partially parsed files elsewhere. The SQLite schema was checked separately in `src/store/store.c:398-409`, outside that subtree.[4] The trace is a way to find the implementation, not a correctness certificate.

## One-day shipping decision

Record the pager, not a compiler tutorial. Ask the audience to predict `PAGE` or `LOG ONLY`; show the source map, reveal the build row, then run the program. Unlike the bell loop, a wrong answer means shipping the wrong build. Unlike the lock demo, the explanation needs no ownership or mutex vocabulary.

**One CLI improvement worth trying:** let the existing `callees` accept an unambiguous short name. In the live snapshot, `--entity alert` actually returned `not_found` (exit 3), while the exact key returned `page`. If implemented, the same query with `alert` should return that same row; with two matching functions it must list both candidates instead of guessing. This would remove the `search` and shell variable from step 3, without changing the graph or either indexer. **Not shipped.** Record the working commands above rather than making the video depend on this change.

## D03 reliability objective (proposed, unchanged)

**Decision proposed, not yet shipped:** Open D03 without declaring D02 complete. Keep the compiler engine. Make one promise to a Rust systems programmer editing a crate: a failed rebuild must not erase what the previous build established or pass old evidence off as current.

### What we inherit

D01 shipped the compiler-backed index and offline queries in v1.9.0. D02 then [defined the broken-workspace objective](../history/d02-phase-20261207/a01-p2-objective.md), [simulated the agent workflow](../history/d02-phase-20261207/a02-bidirectional-agent-workflows.md), and [logged the snapshot overwrite as D02-00b](../history/d02-phase-20261207/backlog.md). On `origin/main` at `e80c5b1`, `git diff v1.9.0..e80c5b1 -- crates` is empty. There is a rust-analyzer adapter, but the [normal index path](../../crates/parseltongue-cli-dispatcher-binary/src/main.rs#L92-L125) records target failures and then writes the snapshot. A tested adapter is not a shipped fallback.

### First acceptance test

In a scratch copy of the [one-slot fixture](../history/demo01/one-slot/src/worker.rs), v1.9.0 indexed one target and `callees run_job` returned five rows. Replacing the final `"accepted"` with the number `42` made the program fail to compile. Indexing again to the **same database path** exited `0` with zero successful targets. The same offline query now returned `not_found` and no rows.

D03's first milestone passes when the CLI, not just a library test, passes this sequence:

1. Index the good program. Save the actual call sites for `run_job`.
2. Introduce the type error and reindex to the same path. Require a nonzero exit and a report naming the failed target. The saved call sites must remain readable and identifiable as belonging to the **last successful build**, not the broken edit.
3. Repair the error and reindex. The new build must become current and clear the failure state.

This is one target and one failure mode. Passing it would not establish that healthy siblings refresh correctly in a mixed workspace or that rust-analyzer can supply current facts for the broken target. Those are separate follow-up tests. No new graph engine, diff command, or demo is required for this milestone.

## Sources

[1] https://github.com/DeusData/codebase-memory-mcp/blob/809b60f7d2a05dfe37e08e0aaaecc489ea7dfb3d/README.md — Codebase Memory: parser and in-process resolution
[2] https://github.com/DeusData/codebase-memory-mcp/blob/809b60f7d2a05dfe37e08e0aaaecc489ea7dfb3d/internal/cbm/lsp/rust_lsp.c — Codebase Memory: Rust resolved call with strategy and confidence
[3] https://github.com/DeusData/codebase-memory-mcp/blob/809b60f7d2a05dfe37e08e0aaaecc489ea7dfb3d/internal/cbm/lsp/rust_cargo.h — Codebase Memory: Cargo manifest reader
[4] https://github.com/DeusData/codebase-memory-mcp/blob/809b60f7d2a05dfe37e08e0aaaecc489ea7dfb3d/src/store/store.c — Codebase Memory: persisted SQLite edges
[5] https://doc.rust-lang.org/reference/conditional-compilation.html — Rust Reference: conditional compilation

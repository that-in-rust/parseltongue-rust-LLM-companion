# D0301 · Codebase Memory maps the source. Parseltongue checks the build.

**Want to change what the bell says?** Ask Codebase Memory MCP where the code lives. **Want to know what Rust did with the loop?** Ask Parseltongue what the compiler recorded. Let's ask both about the same nine lines.

## One program: ring a bell twice

```rust
fn ring() {
    println!("ding");
}

fn main() {
    for _ in [1, 2] {
        ring();
    }
}
```

Read from `main`, where the program starts. `for _ in [1, 2]` means “do the next part once for each item.” The `_` means we don't care which number it is. `ring()` says “run the function named `ring`.” That function prints `ding`. When I ran it, the output was:

```console
ding
ding
```

## Two questions, two useful answers

**1. “Where do I change `ding` to `dong`?”** I asked Codebase Memory to trace one step out of `main`. It returned **`ring`**. Open `ring` and change the text there. That answers the question; no compiler lookup needed.

**2. “I see `ring()`, but where does the loop ask for the next item?”** I asked Parseltongue for the calls made by `main` in the saved build. Here are the source lines and short names from its answer:

```text
What the compiler recorded for main

line 6   for _ in [1, 2]   --> into_iter   prepare to visit the items
                           --> next        ask for the next item
line 7   ring()            --> ring        the call we wrote
```

The word `next` isn't in our source. Rust supplied that operation when it compiled `for`. Both tools found `ring`; the extra answer from Parseltongue is what Rust supplied **at line 6 in this build**. Those are places where calls occur, not a count of how often they ran. Running the program is how we checked it printed twice.

## Architecture: where each answer comes from

```text
Same Rust file, two independent paths. Read each column down.

Codebase Memory MCP                   Parseltongue (successful build)
-------------------                   -------------------------------

Source files and manifests            Source files and build options
           |                                       |
           v                                       v
Tree-sitter reads the syntax          Cargo runs the Rust compiler
Built-in resolver connects names      Parseltongue reads compiler facts
           |                                       |
           v                                       v
Project map saved in SQLite           Build facts saved in DuckDB
           |                                       |
           v                                       v
trace_path: follow a source link      callees: look up calls by function
```

Neither tool feeds the other. **You carry the name `main`** from one question to the next. You don't have to know either database to use them.

**What if the code doesn't compile?** In Parseltongue v1.9.1, a failed target can still get navigation hints from `rust-analyzer`. If neither toolchain path recovers it, a matching saved result can be marked `prior-build`. Read those as “the analyzer found this” or “the earlier build contained this,” **not** “the current build compiled this.” The three bell rows above were compiler-confirmed (`rustc_thir`).

### How we checked the diagram

We used Codebase Memory MCP on **the tools' own source**, not just on the bell. These are selected results from fresh full-mode indexes of the named directories, checked with `get_code_snippet`:

| Indexed directory | One-hop `trace_path` question | What we found |
|---|---|---|
| Codebase Memory's `internal/cbm/lsp/` at `809b60f` | Who calls `rust_emit_resolved_call`? | Four callers, including `rust_resolve_call_expression_inner`. The [emitter](https://github.com/DeusData/codebase-memory-mcp/blob/809b60f7d2a05dfe37e08e0aaaecc489ea7dfb3d/internal/cbm/lsp/rust_lsp.c#L4112-L4136) records how the source link was resolved. The [indexing pipeline](https://github.com/DeusData/codebase-memory-mcp/blob/809b60f7d2a05dfe37e08e0aaaecc489ea7dfb3d/README.md#L403-L411) documents the parser and SQLite store. |
| Parseltongue's `crates/` at `bd35263` | What does `run_index_command` call? | The trace found the compiler collector, the broken-workspace fallback, and the snapshot writer. The [dispatcher](../../crates/parseltongue-cli-dispatcher-binary/src/main.rs#L113-L209) shows which path runs on success or failure. |

**Try it by hand:** the [bell walkthrough](../history/demo03/README.md) gives the copyable index and query commands. This example was rerun with Codebase Memory MCP 0.12.1, Parseltongue 1.9.1, and rustc 1.90.0. For a case where the build answer changes a release decision, see [Does this build page anyone?](a01-p3-objective.md#level-4--one-source-file-two-different-builds).

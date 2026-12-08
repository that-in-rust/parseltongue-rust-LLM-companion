# Why reach for Parseltongue before editing Rust?

**Parseltongue can tell an agent “a call happens here” even when it can’t tell the agent “this is the function that runs.”** For someone reviewing a change to generic Rust code, that distinction matters. The unresolved call can be the very behavior the edit must preserve.

## The 30-second pitch

> Suppose you’re changing a Rust guard. Could your edit cause someone’s cleanup code to stop running? Let’s ask both tools what the destructor calls. Codebase Memory finds the destructor and returns zero callees. Parseltongue returns four call sites. Two read the guard’s fields. The other two are where the guard asks its strategy whether to run cleanup and where it invokes the caller’s closure. Watch the agent open those two lines. It can now explain what the edit must preserve. It can also tell you exactly what it still needs to learn about this particular caller.

## What is actually different?

Both products persist a graph and let an agent query it later. Codebase Memory uses local SQLite and can cache edge traversal in RAM. Parseltongue publishes to Turso and its query CLI reads a portable DuckDB copy. In this demo, the important choice is **what survives indexing when a call target is unknown**. [Codebase Memory storage](https://github.com/DeusData/codebase-memory-mcp/blob/809b60f7d2a05dfe37e08e0aaaecc489ea7dfb3d/README.md#L404-L411) · [Parseltongue graph rules](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/cea98cedce51959e158eddab700fae5c3aaf8332/AGENTS.md#rule-1--only-source-backed-facts-count)

I compared Codebase Memory MCP 0.12.1 and Parseltongue at `cea98cedc` on the same 595-line `scopeguard` 1.2.0 library. Codebase Memory’s on-disk graph contained 182 edges and zero outgoing edges from `ScopeGuard::drop`. Its source search still found `dropfn(value)` inside the correct method. Parseltongue’s callee query returned the following four source ranges, with byte offsets relative to the start of the file. [Pinned destructor source](https://github.com/bluss/scopeguard/blob/bb988222848d39b0b9037b29da3a3a1eb05ebf4b/src/lib.rs#L465-L477)

| Call expression | Byte range, end exclusive | Target or reason |
|---|---:|---|
| `ptr::read(&*self.value)` | 13680–13703 | `std::ptr::read` |
| `ptr::read(&*self.dropfn)` | 13705–13729 | `std::ptr::read` |
| `S::should_run()` | 13745–13760 | Unresolved · `TraitSolverNeeded` |
| `dropfn(value)` | 13775–13788 | Unresolved · `TraitSolverNeeded` |

**The agent’s next move follows from those last two rows.** Reading lines 474–475 confirms that the strategy’s return value gates the closure invocation. To name the actual strategy and cleanup body for one guard, the agent must inspect where that guard was constructed. The generic destructor alone leaves both open.

## Run it in the terminal

Start with the two prepared indexes. Set `DB` to the exported Parseltongue DuckDB file and `SCOPEGUARD` to the pinned source checkout. Run from the Parseltongue workspace with the query binary built.

```bash
# 1. Ask Codebase Memory for the destructor’s outgoing calls.
project=scopeguard-demo-bb988222
codebase-memory-mcp cli trace_path --project "$project" \
  --function-name "$project.src.lib.ScopeGuard.drop" \
  --direction outbound --depth 1 --include-evidence true --format json |
  jq '.callees_total'

# 2. Find the Drop implementation in Parseltongue and carry its exact key forward.
q=target/debug/parseltongue-graph-query-commands
key=$("$q" search --dataset-file-path "$DB" --query drop |
  jq -r '.results[].key | select(endswith("as Drop>::drop"))')
"$q" callees --dataset-file-path "$DB" --entity "$key" |
  jq -r '.results[] | [.call_source_text, (.target_key // .unresolved_reason),
                        .site.byte_start, .site.byte_end] | @tsv'

# 3. Check the control flow around the two unresolved calls.
nl -ba "$SCOPEGUARD/src/lib.rs" | sed -n '473,476p'
```

**If someone asks whether Parseltongue resolves more Rust calls overall**, show the constructor in the same library. Codebase Memory correctly linked `guard → with_strategy` with LSP confidence 0.93. Parseltongue recorded that call site as `MissingTarget`. The claim this demo earns is narrower and useful to a buyer: **when reviewing this destructor, the agent gets a source location for every call it needs to investigate, including the ones with an unknown target.** [Pinned constructor source](https://github.com/bluss/scopeguard/blob/bb988222848d39b0b9037b29da3a3a1eb05ebf4b/src/lib.rs#L372-L380)

## Choosing a smaller demo crate

`scopeguard` already shows that Parseltongue preserves unresolved call sites. A smaller crate earns a place in the demo if the audience can read the Rust and judge both tools' answers themselves.

- **Select for one generic call in a short function.** An example is `pin.set_high()` where the parameter is `P: OutputPin`. A viewer can ask where the call happens, which trait declares the method, and whether this function alone determines which hardware implementation runs.
- **`no_std` is optional.** It keeps dependencies few. The generic call is what gives the comparison its force.
- **Avoid pitching the parser.** "They use Tree-sitter, we use rust-analyzer's parser" does not establish a better answer. Tree-sitter recognizes both destructor call expressions too. The result depends on what each tool keeps in its graph and returns to the agent.
- **What the smaller crate should add.** Parseltongue naming the trait declaration and showing where evidence for a concrete implementation ends. This is a hypothesis to test before it is pitched. No such crate has been selected or run.

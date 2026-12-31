# Parseltongue

**The Rust compiler layer for [Codebase Memory MCP](https://github.com/DeusData/codebase-memory-mcp).**

Codebase Memory gives your coding agent a map of the code. Parseltongue adds what `rustc` resolved for a particular build. Index a Cargo workspace, then query the local snapshot for resolved calls, implicit drops and lock lifetimes.

**v2.1.8 · Work in progress** · [Install](#install) · [Try it on Rayon](#quickstart) · [Agent setup](#agent-setup) · [CLI reference](#cli-reference) · [Evidence limits](#evidence-limits)

## What does the compiler add?

Suppose you're reviewing a change to how Rayon wakes its workers. The diff moves this line into another block.

```rust
self.sleep.notify_worker_latch_is_set(i);
```

| Your question | Where to start |
|---|---|
| Where does this line occur? | Text search finds it in `rayon-core/src/registry.rs`. |
| How did we get here? | Codebase Memory puts it in `Registry::inject_broadcast` and lets you follow the call graph. |
| Is the queue mutex still held here? | Parseltongue uses the compiler's mid-level intermediate representation (MIR) to track the guard at the call. |

Rust releases the mutex when the guard drops. In the original code, a closing brace does that just before the notification loop. We moved the brace below the loop, then tried a second version with an explicit `drop(broadcasts)` before the loop. [Rayon v1.11.0 source](https://github.com/rayon-rs/rayon/blob/7af20d7692d5decbcb4adcaa079cd607e3e50814/rayon-core/src/registry.rs#L465-L489)

| Version | Broadcast tests | Guard query at the wake-up | `try_lock()` immediately before it |
|---|---|---|---|
| Original | 23 passed | Released, line 487 | Succeeded |
| Moved brace | 23 passed | **Held, line 486** | `WouldBlock` |
| Moved brace and explicit drop | 23 passed | Released, line 487 | Succeeded |

**The review question is whether the longer critical section was intentional.** A separate one-worker runtime probe confirmed the lock state in all three versions. Measuring contention or establishing a deadlock would take further work.

**What v2.1.8 missed.** The default `inspect_symbol_full_context` showed the release in the original but omitted the held state in the risky edit. The wake-up was the last of 15 calls made under the lock. The default response returned only three of those rows. The focused guard query below found it. You still have to compare the builds yourself. [Review log](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/main/journals/v218-query-navigation-progress.md)

For a small diff like this, reading the braces may be quicker. We'd use the index for repeated questions about the same build. On one Linux x86-64 run, indexing Rayon took 39 seconds and rebuilding after an edit took 13–17 seconds. A guard query took about 0.1 seconds. Searching for a line and resolving its callers took about 4 seconds.

## Install

The [release binaries](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/releases/tag/v2.1.8) bundle [Codebase Memory](https://github.com/DeusData/codebase-memory-mcp) and rust-analyzer. Indexing requires `cargo`, `rustc`, and your project's build dependencies. Once indexed, you can query the snapshot offline.

```sh
(
  set -e
  case "$(uname -s)-$(uname -m)" in
    Darwin-arm64)  asset=parseltongue-macos-arm64 ;;
    Darwin-x86_64) asset=parseltongue-macos-x86_64 ;;
    Linux-x86_64)  asset=parseltongue-linux-x86_64 ;;
    *) echo "No v2.1.8 binary for this platform. See Build from source." >&2; exit 1 ;;
  esac
  mkdir -p "$HOME/.local/bin"
  release=https://github.com/that-in-rust/parseltongue-rust-LLM-companion/releases/download/v2.1.8
  curl -fsSL "$release/$asset" -o "$HOME/.local/bin/parseltongue"
  chmod +x "$HOME/.local/bin/parseltongue"
)
export PATH="$HOME/.local/bin:$PATH"
parseltongue --version
```

## Quickstart

Use a fresh directory with Git, Cargo and `jq`. The example uses Rayon's default features.

```sh
git clone --depth 1 --branch v1.11.0 https://github.com/rayon-rs/rayon.git
cd rayon
export PARSELTONGUE_SESSION=rayon-review
parseltongue index_workspace_code_graph . --strict |
  jq -e '.freshness == "current" and .rustc_status == "ok" and (.targets_failed // []) == []'
```

Continue when the check prints `true`. If the build fails, inspect `parseltongue list_workspace_compiler_diagnostics --severity error` and fix the build first.

### Is the mutex held at the wake-up?

```sh
parseltongue check_function_mir_hazards Registry::inject_broadcast --kind guard --limit 0 --strict |
  jq -er 'select(.freshness == "current" and .truncated == false)
          | .hazard_summary[] | select(contains("notify_worker_latch_is_set"))'
```

```text
lock proved released before call at rayon-core/src/registry.rs:487: Sleep::notify_worker_latch_is_set
```

Save that line before editing. After each change, run `parseltongue rebuild_workspace_code_graph . --strict` with the same packages, features and targets. Repeat the guard query. If the line is missing, treat the answer as **unknown**.

<details>
<summary>Reproduce the two edits in the disposable checkout</summary>

Run `cargo test -p rayon-core --lib broadcast` on the original and after each edit. In `rayon-core/src/registry.rs`, change the end of `Registry::inject_broadcast` as follows.

```diff
                 worker.push(job_ref);
             }
-        }
-        for i in 0..self.num_threads() {
-            self.sleep.notify_worker_latch_is_set(i);
+            for i in 0..self.num_threads() {
+                self.sleep.notify_worker_latch_is_set(i);
+            }
         }
```

Rebuild and repeat the query. Look for `lock held` at line 486. Then insert `drop(broadcasts);` immediately before the notification loop, inside the same block. Rebuild and query again. The release should reappear at line 487.

</details>

### What if I only have a line from the diff?

Paste it into source search. With `--callers`, Parseltongue checks whether the match belongs to one Rust definition in the indexed build.

```sh
parseltongue search_workspace_source_text 'self.sleep.notify_worker_latch_is_set(i);' --callers --strict |
  jq '{caller_status, method: .matches[0].rust_candidate,
       callers: [.callers.incoming[]?.owner], questions: [.next_questions[]?.question]}'
```

On Rayon, `caller_status` is `resolved`. The three callers of **the enclosing method** are `broadcast_in`, `spawn_broadcast_in` and the scope implementation of `inject_broadcast`. One suggested question is “Which calls hold a lock?” An agent can pass the corresponding `next_questions[].argv` to Parseltongue.

If the match is ambiguous, narrow it with `--file-pattern`. For an assertion, try `injected_jobs.len()`. Both hits belong to the same method. [Walkthrough from a proposed API to its callers](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/v2.1.8/docs/v218/PRD.md#replay-the-core-acceptance-check)

## Agent setup

Install the guide in your workspace with `parseltongue show_agent_operating_guide --install --repo .`. Try this review prompt.

> Before editing, record who calls this method and which calls run under the mutex. After editing, rebuild with the same features. Show me any call where the lock state changed, cite both source locations and tell me where the evidence is incomplete.

By default, builds and queries append JSON events, including arguments, to `.parseltongue/logs/`. Set `PARSELTONGUE_LOG=0` to disable logging. Use `parseltongue show_session_query_history --session rayon-review` to retrace the CLI queries. Shell searches and editor reads are outside that history.

## How it works

```mermaid
flowchart TD
    A["Coding agent / engineer"] --> I["parseltongue index_workspace_code_graph ."]
    I --> CBM["Codebase Memory<br/>architecture and search"]
    I --> RA["rust-analyzer<br/>names, refs, diagnostics<br/>(+ fallback on broken builds)"]
    I --> R{"Does the workspace compile?"}
    R -->|yes| RC["rustc THIR / MIR<br/>per-build calls,<br/>locks, drops, unwinds, panics"]
    R -->|no| RA
    CBM --> G1[("CBM graph<br/>(auto-linked by project name)")]
    RC --> G2[(".parseltongue/graph.duckdb")]
    RA --> G2
    G1 --> Q1["show_workspace_architecture_map<br/>search_workspace_code_graph<br/>trace_workspace_call_path"]
    G1 --> S["search_workspace_source_text --callers"]
    G2 -->|Unique current Rust definition| S
    G2 --> Q2["inspect_symbol_full_context<br/>check_function_mir_hazards<br/>run_readonly_sql_query"]
```

Codebase Memory stores its graph separately. The index records the project name in DuckDB so the CLI can select it automatically. If `cbm_indexed` is false on a reused snapshot, run `rebuild_workspace_code_graph .` and check the index output again.

## CLI reference

Run `parseltongue --help` for all 23 commands. Start with a focused query when you know the symbol. Use `inspect_symbol_full_context` for an overview and check `section_totals` for omitted rows.

<details>
<summary>All 23 commands by task</summary>

### Index & Build Selection

| Command | What it does |
|---|---|
| `index_workspace_code_graph [DIR]` | Index workspace (`rustc` + `rust-analyzer` + CBM) or reuse a fresh snapshot. Supports `--package PKG`, `--features a,b`, `--all-features`, `--tests`, `--no-tests`, `--all-targets`. |
| `rebuild_workspace_code_graph [DIR]` | Force an immediate rebuild with the same selection flags. |
| `manage_workspace_index_config [--cooldown-secs N] [DIR]` | Read or set the re-index cooldown (default `300` seconds). |

### Wide-Map Queries (Codebase Memory, `--project` auto-injected)

| Command | What it does |
|---|---|
| `show_workspace_architecture_map [ARGS...]` | High-level workspace architecture summary via CBM. |
| `search_workspace_code_graph PATTERN [ARGS...]` | Search symbols, files, and graph nodes via CBM. Use `--format json` for machine-readable results. |
| `search_workspace_source_text TEXT [--regex] [--file-pattern P] [--callers]` | Find expressions and comments with source locations. Optionally resolve Rust callers in a current build. |
| `show_symbol_source_snippet QUALIFIED_NAME [--start-line N] [--max-lines N]` | Read a matched symbol or choose between matching short names. |
| `trace_workspace_call_path FUNCTION_NAME [ARGS...]` | Trace inbound/outbound call paths via CBM. |
| `run_codebase_memory_tool <TOOL> [ARGS...]` | Pass-through to any CBM CLI tool with automatic `--project` injection. |

### Compiler-Grounded Rust Queries

| Command | What it does |
|---|---|
| `find_symbol_exact_definition SYMBOL` | Exact definitions and supported aliases (`--include-deps` for dependencies). |
| `list_symbol_reference_sites SYMBOL` | Reference sites including non-call uses (`--include-deps` for dependencies). |
| `list_symbol_incoming_callers SYMBOL [--file PATH]` | Incoming callers across the workspace, optionally narrowed to definitions in `PATH`. |
| `list_symbol_outgoing_callees SYMBOL [--internal-only]` | Outgoing calls. `--internal-only` restricts to workspace targets and reports filtered external count. |
| `list_trait_type_implementations TRAIT_OR_TYPE [--full]` | Trait/type implementations with method lists and evidence sources. |
| `list_file_symbol_outline FILE` | Symbols and source spans in one file. |
| `check_feature_cfg_gates SYMBOL_OR_FILE` / `--feature NAME` | Feature gates and active/inactive status for the indexed build. |
| `list_workspace_compiler_diagnostics [FILE]` | Compiler/analyzer diagnostics (`--severity error`, `--include-inactive`). |
| `check_function_mir_hazards SYMBOL_OR_FILE` | Inspect early exits, drops, unwind cleanup, held and released guards, coercions, and panic sites in `hazard_summary` and the underlying rows. Filter with `--kind try\|drop\|guard\|vtable\|slice\|panic`. |
| `inspect_symbol_full_context SYMBOL_OR_FILE` | Bounded JSON context card combining defs, impls, calls, MIR hazards, cfg gates, diagnostics, and outline (`--sections`, `--full`, `--max-bytes`). |

### DuckDB & Agent Guide

| Command | What it does |
|---|---|
| `show_duckdb_graph_schema [--json]` | Print the 6 DuckDB tables, 3 views, columns, and enum values. |
| `run_readonly_sql_query "SELECT ..."` | Read-only SQL in JSON or `--format tsv` (default limit: 50 rows). |
| `show_agent_operating_guide [--install --repo .]` | Print the embedded agent SOP or install the repository skill. |
| `show_session_query_history [--session ID] [--limit N]` | Read recent local queries and outcomes. |

Focused queries default to 20 rows (`--limit 0` for all). `inspect_symbol_full_context` defaults to 5 rows per section and 8,192 bytes. Exit codes are `0` for a completed query or index (including analyzer fallback), `1` for unrecovered build or tool failure, `2` for invalid input, `3` for a missing resource, and `4` for database or I/O errors.

</details>

## Evidence limits

- **Freshness.** An ordinary index can reuse a stale snapshot during the five-minute cooldown. `--strict` exits nonzero for stale or failed builds. Even rewriting a file with identical contents triggered this check in our replay. Rebuild before relying on the answer.
- **Build coverage.** Compiler facts apply to the packages, targets and features you indexed. Use `--tests` to include test targets in a multi-crate workspace. On a broken build, rust-analyzer can still provide diagnostics and references. Rows marked `prior-build` describe an older build.
- **Missing evidence.** Check `empty_reason`, `truncated` and `hazard_scope`. Even an expanded overview can omit a call from `hazard_summary`. For a lock review, inspect `mir_hazards.lock_guards_held` and `mir_hazards.lock_guards_released` in the focused response.
- **Control flow.** At a branch join, a guard may be live on only one incoming path. A call edge records a compiler decision. Runtime inputs determine which path executes.

## Build from source

For **v2.1.8**, use a Rust toolchain with edition 2024 support and a C++ toolchain for DuckDB. Source builds use [Codebase Memory](https://github.com/DeusData/codebase-memory-mcp) (`codebase-memory-mcp`) and `rust-analyzer` from your `PATH`. Run these commands from the Parseltongue checkout at tag `v2.1.8`, then use the same shell for the Rayon quickstart.

```sh
cargo build --locked -p parseltongue-cli-dispatcher-binary
export PATH="$PWD/target/debug:$PATH"
parseltongue --version
```

### Development checks

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

[v2.1.8 executable spec](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/v2.1.8/docs/v218/PRD.md) · [Agent guide](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/v2.1.8/docs/parseltongue-sop/SOP.md) · [Development journal](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/main/journals/v218-query-navigation-progress.md)

Built during my AI residency at Lossfunk. MIT OR Apache-2.0.

# Parseltongue

**A Rust CLI that lets coding agents query what the compiler saw.**

Index a Cargo workspace once. Then ask which calls made it into a build, where a lock is held, or what Rust drops on an early return. Parseltongue saves compiler and rust-analyzer results in a local DuckDB database. The release binary also includes [Codebase Memory](https://github.com/DeusData/codebase-memory-mcp) for searching the wider code graph.

**v2.1.7** · [Install](#install) · [Quickstart](#quickstart) · [Agent setup](#agent-setup) · [CLI reference](#cli-reference) · [Evidence limits](#evidence-limits)

## Does mini-redis release the lock before waking a task?

In `Db::set`, waking the background task while holding the mutex could leave the task waiting for the same lock. The [implementation](test-fixtures/fixture-3/mini-redis/src/db.rs#L209-L217) calls `drop(state)` on line 212. To check what the compiler sees, run this from a checkout of this repository after [installing Parseltongue](#install).

```sh
cd test-fixtures/fixture-3/mini-redis
parseltongue index_workspace_code_graph . --no-tests
parseltongue check_function_mir_hazards Db::set --kind guard
```

The guard is **held during insertion** and **released before notification**. Two entries from the JSON response show the relevant calls.

```json
{
  "freshness": "current",
  "hazard_summary": [
    "lock held at src/db.rs:184: HashMap::<String, db::Entry>::insert (std::sync::MutexGuard<'_, db::State>)",
    "lock proved released before call at src/db.rs:217: Notify::notify_one"
  ]
}
```

## Install

The [release binaries](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/releases/tag/v2.1.7) bundle Codebase Memory and rust-analyzer. Indexing requires `cargo`, `rustc`, and your project's build dependencies. Once indexed, you can query the snapshot offline.

```sh
(
  set -e
  case "$(uname -s)-$(uname -m)" in
    Darwin-arm64)  asset=parseltongue-macos-arm64 ;;
    Darwin-x86_64) asset=parseltongue-macos-x86_64 ;;
    Linux-x86_64)  asset=parseltongue-linux-x86_64 ;;
    *) echo "No v2.1.7 binary for this platform. See Build from source." >&2; exit 1 ;;
  esac
  mkdir -p "$HOME/.local/bin"
  release=https://github.com/that-in-rust/parseltongue-rust-LLM-companion/releases/download/v2.1.7
  curl -fsSL "$release/$asset" -o "$HOME/.local/bin/parseltongue"
  chmod +x "$HOME/.local/bin/parseltongue"
)
export PATH="$HOME/.local/bin:$PATH"
parseltongue --version
```

## Quickstart

From your Cargo workspace, replace `main` with a function in your project.

```sh
parseltongue index_workspace_code_graph .
parseltongue show_workspace_architecture_map
parseltongue inspect_symbol_full_context main
parseltongue list_symbol_outgoing_callees main --internal-only
parseltongue check_function_mir_hazards main --kind guard
```

Check `rustc_status` and `targets_failed` in the index output. After an edit, use `rebuild_workspace_code_graph .` to bypass the default five-minute cooldown.

### Which call did Cargo enable?

The [pager example](docs/fixtures/pager/src/main.rs) has two calls in `alert()`. The `live` feature decides which one compiles. Run the following from the root of this repository to compare both builds.

```sh
cd docs/fixtures/pager
parseltongue index_workspace_code_graph . --no-tests
parseltongue index_workspace_code_graph . --no-tests --features live
parseltongue run_readonly_sql_query \
  "SELECT build_config, target_short, evidence_source FROM v2_call_edges
   WHERE owner_short = 'alert' ORDER BY build_config" --format tsv
```

| build_config | target_short | evidence_source |
|---|---|---|
| `default:pager:bin:pager` | `log_only` | `rustc_thir` |
| `live:pager:bin:pager` | `page` | `rustc_thir` |

## Agent setup

Run this in the workspace where you want to install the navigation guide. It writes `.agents/skills/parseltongue-rust-navigation/SKILL.md`. To print the guide, omit `--install --repo .`.

```sh
parseltongue show_agent_operating_guide --install --repo .
```

Try giving your agent this review task in the indexed mini-redis workspace.

> Review `Db::set`. Find the calls made under the mutex and check whether the guard is released before `notify_one`. Cite file and line numbers. Flag stale or missing compiler evidence.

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
    G2 --> Q2["inspect_symbol_full_context<br/>check_function_mir_hazards<br/>run_readonly_sql_query"]
```

Codebase Memory stores its graph separately. The index records the project name in DuckDB so the CLI can select it automatically. If `cbm_indexed` is false on a reused snapshot, run `rebuild_workspace_code_graph .` and check the index output again.

## CLI reference

Command names use four words to make the action and scope explicit for agents. For example, `list_symbol_incoming_callers` finds who calls a symbol. Legacy short names exit with code `2`.

Run `parseltongue --help` for argument order and options. Workspace queries default to the current directory. Use `--hints` or `--no-hints` to control follow-up examples on compiler queries.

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
| `search_workspace_code_graph PATTERN [ARGS...]` | Search symbols, files, and graph nodes via CBM. |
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

Focused queries default to 20 rows (`--limit 0` for all). `inspect_symbol_full_context` defaults to 5 rows per section and 8,192 bytes. Exit codes are `0` for success, `1` for build or tool failure, `2` for invalid input, `3` for a missing resource, and `4` for database or I/O errors.

## Evidence limits

- **Build and freshness.** `rustc_thir` and `rustc_mir` describe the indexed build. A call edge tells you what the compiler resolved. Actual execution depends on runtime inputs. Check `freshness` before relying on a result. Failed builds can retain `prior-build` rows from the last successful build.
- **Missing rows.** Under `ra_lsif_status: default_features_only`, definitions and references can miss symbols enabled by optional features. Check `check_feature_cfg_gates --feature NAME` and the relevant build's compiler edges.
- **Macros and wrappers.** Macro-generated implementations can retain templates such as `impl Integer for $t`. Hazard analysis follows wrappers one call deep. Check `delegation_ambiguous` for generic or dynamic receivers.
- **Paths.** At a branch join, a guard can appear as held if it is live on any incoming path. v2.1.7 reports specific guard-release facts. General questions such as whether a call succeeded on every path to a second call remain open.

## Build from source

Use a Rust toolchain with edition 2024 support and a C++ toolchain for DuckDB. Source builds use `codebase-memory-mcp` and `rust-analyzer` from your `PATH`.

```sh
cargo build --locked --release -p parseltongue-cli-dispatcher-binary
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

[Executable spec](docs/v217/a01-v217-four-word-cli-and-cbm-executable-specs.md) · [Agent guide](docs/parseltongue-sop/SOP.md) · [Development journal](docs/v217/journal01.md)

Built during my AI residency at Lossfunk. MIT OR Apache-2.0.

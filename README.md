# Parseltongue

**Review what a Rust edit changes about locks, drops and calls.** Parseltongue gives coding agents a local CLI for querying compiler evidence at the source line where it matters.

**[Install v2.1.7](#install)** · [Try it on Rayon](#quickstart) · [Search and review with v2.1.8-dev](#from-a-proposed-api-to-its-callers) · [Agent setup](#agent-setup) · [CLI reference](#cli-reference) · [Evidence limits](#evidence-limits)

## Did this refactor move a wake-up inside the lock?

Rayon queues a job for each worker, releases a mutex, then notifies the workers. In a local experiment, we moved one closing brace so the notification loop ran inside the lock. [Original Rayon code](https://github.com/rayon-rs/rayon/blob/7af20d7692d5decbcb4adcaa079cd607e3e50814/rayon-core/src/registry.rs#L465-L489)

| What we checked | Rayon v1.11.0 | Local edit |
|---|---|---|
| Broadcast tests in `rayon-core` | 23 passed | 23 passed |
| Internal call sites in `Registry::inject_broadcast` | 3 | Same 3 |
| **Broadcast mutex at the notification on line 487** | **Released** | **Held** |

```sh
parseltongue check_function_mir_hazards Registry::inject_broadcast --kind guard
```

Rust drops the guard when its scope ends. Parseltongue reads the compiler's mid-level intermediate representation (MIR) to show which calls run under that guard. In this review, the question becomes **should workers be notified while the mutex is held?** Measuring contention would take a runtime test.

> **Version matters.** In a second experiment we reacquired the mutex and put the guard in `Some(...)`. v2.1.7 reported “lock proved released” even though `try_lock()` returned `WouldBlock` immediately before notification. **v2.1.8-dev** tracks that move and reported the lock held in the same experiment.

## Install

The [release binaries](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/releases/tag/v2.1.7) bundle [Codebase Memory](https://github.com/DeusData/codebase-memory-mcp) and rust-analyzer. Indexing requires `cargo`, `rustc`, and your project's build dependencies. Once indexed, you can query the snapshot offline.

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

Run the example in a fresh directory with Git, Cargo and `jq`. Both versions support these steps. Here `jq` selects just the notification from 15 guard entries.

```sh
git clone --depth 1 --branch v1.11.0 https://github.com/rayon-rs/rayon.git
cd rayon
parseltongue index_workspace_code_graph . |
  jq -e '.rustc_status == "ok" and .freshness == "current" and (.targets_failed // []) == []'
```

Continue when the check prints `true`. If it prints `false`, run `parseltongue list_workspace_compiler_diagnostics --severity error` and check the build before relying on compiler results.

```sh
parseltongue check_function_mir_hazards Registry::inject_broadcast --kind guard |
  jq -er 'if .freshness != "current" then error("Rebuild the index and check rustc_status")
          else .hazard_summary[] | select(contains("notify_worker_latch_is_set")) end'
```

```text
lock proved released before call at rayon-core/src/registry.rs:487: Sleep::notify_worker_latch_is_set
```

On one Linux x86-64 run, indexing this checkout took 42.76 seconds. Reusing the index took 0.24 seconds. The guard query took 0.29 seconds.

<details>
<summary>Reproduce the edit and compare both builds</summary>

Run `cargo test -p rayon-core --lib broadcast` on the original checkout. In `rayon-core/src/registry.rs`, move the end of the lock scope below the notification loop.

```diff
                 worker.push(job_ref);
             }
-        }
-        for i in 0..self.num_threads() {
-            self.sleep.notify_worker_latch_is_set(i);
+
+            for i in 0..self.num_threads() {
+                self.sleep.notify_worker_latch_is_set(i);
+            }
         }
```

```sh
cargo test -p rayon-core --lib broadcast
parseltongue rebuild_workspace_code_graph . |
  jq -e '.rustc_status == "ok" and .freshness == "current" and (.targets_failed // []) == []'
```

When the check prints `true`, repeat the guard query. The entry for line 487 now starts with `lock held`. Compare the two query results yourself. Each query describes one snapshot.

</details>

## From a proposed API to its callers

**v2.1.8-dev** · [Build from source](#build-from-source), then run the quickstart on unmodified Rayon v1.11.0.

Can Rayon send a broadcast to idle workers only? Start with the proposed API name from [Rayon issue #1163](https://github.com/rayon-rs/rayon/issues/1163). The first search returns `no_text_matches` and suggests searching the graph for `broadcast`.

```sh
export PARSELTONGUE_SESSION=rayon-review
parseltongue search_workspace_source_text broadcast_idle | jq '{empty_reason, next_questions}'
graph=$(parseltongue search_workspace_code_graph broadcast . --format json)
printf '%s\n' "$graph" | jq -r '
  .groups[] | .qn_prefix as $prefix | .rows[] |
  select(.[1] == "Method") | $prefix + "." + .[0]'
```

Both `ScopeBase` and `Registry` have an `inject_broadcast` method. Read the registry method to see how jobs enter worker queues. Its first assertion requires exactly one job per thread.

```sh
method=$(printf '%s\n' "$graph" | jq -er '
  .groups[] | select(.qn_prefix | endswith(".Registry")) |
  .qn_prefix as $prefix | .rows[] | select(.[0] == "inject_broadcast") |
  $prefix + "." + .[0]')
parseltongue show_symbol_source_snippet "$method" | jq -r .source
```

**Who relies on that assumption?** Search for the expression in the assertion. If you already have it from a panic or diff, start here.

```sh
hit=$(parseltongue search_workspace_source_text 'injected_jobs.len()' --callers --strict)
printf '%s\n' "$hit" | jq '{freshness, caller_status, matches, callers: [.callers.incoming[]?.owner]}'
```

On Rayon, Codebase Memory grouped lines **466 and 481** under `Registry::inject_broadcast`. Rust's compiler identified **three callers** in this build — `broadcast_in`, `spawn_broadcast_in` and the scope implementation of `inject_broadcast`. Passing fewer jobs directly to the registry would trip the assertion on line 466. Review all three callers before changing that contract.

The result offers two follow-ups. Read the exact method using `matches[0].qualified_name`, then check the lock at the notification on line 487. An agent can pass each `next_questions[].argv` directly to Parseltongue. The [six-query replay](docs/v218/PRD.md#replay-the-core-acceptance-check) executes the suggestions and verifies the results. Use `--no-hints` to hide suggestions.

```sh
parseltongue show_symbol_source_snippet "$(printf '%s\n' "$hit" | jq -er '.matches[0].qualified_name')" | jq -r .source
parseltongue check_function_mir_hazards Registry::inject_broadcast . \
  --file rayon-core/src/registry.rs --kind guard --strict |
  jq -r '.hazard_summary[] | select(contains("notify_worker_latch_is_set"))'
parseltongue show_session_query_history --session rayon-review --limit 6
```

**Check the evidence.** With `--callers`, look for `caller_status: "resolved"`. Parseltongue attaches callers only when a complete search identifies one current Rust definition at the matching file and lines. For `ambiguous`, narrow the search with `--file-pattern`. For `unresolved_definition`, inspect the file outline. A missing symbol returns `symbol_not_found`. A known symbol with zero indexed callers returns `no_indexed_callers`.

Use `--strict` on index, rebuild, focused queries, inspect, text search and snippets. A stale or failed build exits 1. A missing snapshot exits 3 with an indexing suggestion.

### Local query history

By default, workspace queries and builds append one JSON event to `.parseltongue/logs/parseltongue-logYYYYMMDDHHSS.log`. Each event includes the full UTC timestamp, session, command, arguments, duration, exit status, outcome and available counts and freshness. The logger redacts arguments that match credential patterns. Set `PARSELTONGUE_LOG=0` to skip logging. History shows the latest 20 events in chronological order by default.

## Agent setup

Run this from your Cargo workspace to install the guide at `.agents/skills/parseltongue-rust-navigation/SKILL.md`.

```sh
parseltongue show_agent_operating_guide --install --repo .
```

Try this review prompt on your next change.

> Before editing, index the workspace and identify the callers of the method I'm changing. Record which calls run under a lock. After editing, rebuild with the same features and compare the guard results. Cite the changed call sites and flag any gaps in coverage.

**After an edit, use `rebuild_workspace_code_graph .`.** Ordinary indexing can reuse stale answers during the default five-minute cooldown. Even a failed build can exit `0` when analyzer data is available. Check `rustc_status`, `targets_failed` and `freshness` as in the quickstart.

| Review question | Query in the Rayon checkout |
|---|---|
| Which of the two methods named `inject_broadcast` do I mean? | `parseltongue search_workspace_code_graph inject_broadcast` |
| Who calls the one on `Registry`? | `parseltongue list_symbol_incoming_callers Registry::inject_broadcast` |
| What else could change here? | `parseltongue inspect_symbol_full_context Registry::inject_broadcast` |
| Which synchronization imports are active? | `parseltongue check_feature_cfg_gates --feature web_spin_lock` |

The default Rayon build uses `std::sync`. With only `web_spin_lock` indexed, the feature query selects `wasm_sync`. When both configurations are indexed together, `feature_enabled_in_snapshot` is `null`. Read `features_indexed` to see which builds contributed.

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
    G1 --> S["search_workspace_source_text --callers<br/>(v2.1.8-dev)"]
    G2 -->|Unique current Rust definition| S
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
| `search_workspace_code_graph PATTERN [ARGS...]` | Search symbols, files, and graph nodes via CBM. Use `--format json` for machine-readable results in v2.1.8-dev. |
| `search_workspace_source_text TEXT [--regex] [--file-pattern P] [--callers]` | Find expressions and comments with source locations. Optionally resolve Rust callers in a current build (v2.1.8-dev). |
| `show_symbol_source_snippet QUALIFIED_NAME [--start-line N] [--max-lines N]` | Read a matched symbol or choose between matching short names (v2.1.8-dev). |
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
| `show_session_query_history [--session ID] [--limit N]` | Read recent local queries and outcomes (v2.1.8-dev). |

Focused queries default to 20 rows (`--limit 0` for all). `inspect_symbol_full_context` defaults to 5 rows per section and 8,192 bytes. Exit codes are `0` for a completed query or index (including analyzer fallback), `1` for unrecovered build or tool failure, `2` for invalid input, `3` for a missing resource, and `4` for database or I/O errors.

## Evidence limits

- **Build and freshness.** `rustc_thir` and `rustc_mir` describe the indexed build. A call edge tells you what the compiler resolved. Actual execution depends on runtime inputs. Check `freshness` before relying on a result. Failed builds can retain `prior-build` rows from the last successful build.
- **Symbol matching in v2.1.7.** A misspelled function and a function with no matching guards can both return zero rows. A misspelled qualifier can also return references to other methods with the same short name. Confirm the definition, check each reference's `symbol_id` and inspect `hazard_scope`.
- **Feature coverage.** Under `ra_lsif_status: default_features_only`, definitions and references can miss symbols enabled by optional features. Check `check_feature_cfg_gates --feature NAME` and the relevant build's compiler edges.
- **Macros and wrappers.** Macro-generated implementations can retain templates such as `impl Integer for $t`. Hazard analysis follows wrappers one call deep. Check `delegation_ambiguous` for generic or dynamic receivers.
- **Paths.** At a branch join, a guard can appear as held if it is live on any incoming path. v2.1.7 reports specific guard-release facts. General questions such as whether a call succeeded on every path to a second call remain open.

## Build from source

For **v2.1.8-dev**, use a Rust toolchain with edition 2024 support and a C++ toolchain for DuckDB. Source builds use [Codebase Memory](https://github.com/DeusData/codebase-memory-mcp) (`codebase-memory-mcp`) and `rust-analyzer` from your `PATH`. Run these commands from the Parseltongue checkout on `main`, then use the same shell for the Rayon quickstart.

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

[v2.1.8 executable spec](docs/v218/PRD.md) · [Agent guide](docs/parseltongue-sop/SOP.md) · [Development journal](journals/v218-query-navigation-progress.md)

Built during my AI residency at Lossfunk. MIT OR Apache-2.0.

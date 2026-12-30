# Parseltongue

**Compiler-grounded Rust code intelligence for coding agents.**

`rust-analyzer` is the Rust LSP for humans. **Parseltongue** is the offline, queryable Rust LSP for AI coding agents — recording `rustc` THIR/MIR, `rust-analyzer`, and [Codebase Memory MCP](https://github.com/DeusData/codebase-memory-mcp) in a single self-contained binary.

**v2.1.7** · [Download binaries](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/releases/tag/v2.1.7) · [Quickstart](#install--quickstart) · [Agent setup](#use-with-coding-agents) · [CLI reference](#cli-reference) · [Limits](#build-verification--honest-limits)

---

## Why Parseltongue? Two things source search cannot prove

In Rust, critical runtime behavior is decided by the compiler and never written in the source: `#[cfg]` feature gates, implicit drops, lock releases, unwind cleanup, `?` exits, and vtable coercions.

### 1. Prove lock release order from `rustc` MIR (real `mini-redis` output)

In `mini-redis`, `Db::set` acquires a mutex, mutates state, drops the guard, and then wakes a background task (`Notify::notify_one`). Source search cannot prove the lock is released before the wake-up. Parseltongue asks `rustc` MIR once and answers instantly:

```sh
parseltongue check_function_mir_hazards Db::set --kind guard
```

```json
{
  "freshness": "current",
  "hazard_summary": [
    "lock held at src/db.rs:184: HashMap::<String, db::Entry>::insert (std::sync::MutexGuard<'_, db::State>)",
    "lock held at src/db.rs:198: BTreeSet::<(tokio::time::Instant, String)>::remove (std::sync::MutexGuard<'_, db::State>)",
    "lock held at src/db.rs:206: BTreeSet::<(tokio::time::Instant, String)>::insert (std::sync::MutexGuard<'_, db::State>)",
    "lock proved released before call at src/db.rs:217: Notify::notify_one"
  ]
}
```

### 2. Separate active calls per build (`#[cfg]` feature gates)

```rust
fn alert() {
    #[cfg(feature = "live")]
    page();
    #[cfg(not(feature = "live"))]
    log_only();
}
```

| Tool | What it sees | Answer for `alert()` |
|---|---|---|
| `grep` | Raw text | Both `page` and `log_only` appear |
| Codebase Memory (tree-sitter) | Syntax & structure across any language | `alert` calls `page` and `log_only` |
| **Parseltongue (`rustc` THIR)** | Exact per-build compiler decisions | `default` build -> `log_only`; `live` build -> `page` |

Parseltongue ships **Codebase Memory inside the same binary** so agents use CBM for the wide architecture map and `rustc` THIR/MIR for exact Rust compiler truth.

---

## Install & Quickstart

Release binaries bundle `codebase-memory-mcp` and `rust-analyzer`. Indexing a workspace also requires `cargo` and `rustc` on your `PATH`.

```sh
# macOS (Apple Silicon)
curl -fsSL https://github.com/that-in-rust/parseltongue-rust-LLM-companion/releases/download/v2.1.7/parseltongue-macos-arm64 -o ~/.local/bin/parseltongue && chmod +x ~/.local/bin/parseltongue

# macOS (Intel)
curl -fsSL https://github.com/that-in-rust/parseltongue-rust-LLM-companion/releases/download/v2.1.7/parseltongue-macos-x86_64 -o ~/.local/bin/parseltongue && chmod +x ~/.local/bin/parseltongue

# Linux (x86-64)
curl -fsSL https://github.com/that-in-rust/parseltongue-rust-LLM-companion/releases/download/v2.1.7/parseltongue-linux-x86_64 -o ~/.local/bin/parseltongue && chmod +x ~/.local/bin/parseltongue
```

Run from any Rust workspace:

```sh
parseltongue --version
parseltongue index_workspace_code_graph .
parseltongue show_workspace_architecture_map
parseltongue inspect_symbol_full_context main
parseltongue list_symbol_outgoing_callees main --internal-only
parseltongue check_function_mir_hazards main --kind guard
```

> **Why four-word commands?** Every supported subcommand has four explicit words (`a_b_c_d`) so LLMs choose the right query from the command name alone without guessing ambiguous short flags. Legacy short verbs (`index`, `def`, `hazards`, `inspect`, `cbm`, etc.) exit `2`.

---

## Use with Coding Agents

Install the bundled agent navigation skill directly into your repository (works with Claude Code, Codex, Cursor, and Devin):

```sh
parseltongue show_agent_operating_guide --install --repo .
```

Recommended agent loop:
1. **Index once** with `index_workspace_code_graph .` (runs `rustc` THIR/MIR, `rust-analyzer`, and CBM, and links the CBM project name in `.parseltongue/graph.duckdb`).
2. **Orient wide** with `show_workspace_architecture_map`, `search_workspace_code_graph`, and `trace_workspace_call_path` (`--project` is auto-injected).
3. **Verify compiler truth** with `inspect_symbol_full_context`, `check_function_mir_hazards`, `check_feature_cfg_gates`, and `list_trait_type_implementations`.
4. **Edit and run `cargo test`.**

---

## How It Works

```mermaid
flowchart TD
    A["Coding agent / engineer"] --> I["parseltongue index_workspace_code_graph ."]
    I --> CBM["Codebase Memory<br/>wide architecture & fuzzy graph"]
    I --> RA["rust-analyzer<br/>names, refs, diagnostics<br/>(+ fallback on broken builds)"]
    I --> R{"Does the workspace compile?"}
    R -->|yes| RC["rustc THIR / MIR<br/>exact per-build calls, cfg gates,<br/>locks, drops, unwinds, panics"]
    R -->|no| RA
    CBM --> G1[("CBM graph<br/>(auto-linked by project name)")]
    RC --> G2[(".parseltongue/graph.duckdb")]
    RA --> G2
    G1 --> Q1["show_workspace_architecture_map<br/>search_workspace_code_graph<br/>trace_workspace_call_path"]
    G2 --> Q2["inspect_symbol_full_context<br/>check_function_mir_hazards<br/>run_readonly_sql_query"]
```

Every stored row carries provenance (`evidence_source`) so agents never confuse a fallback with a compiler proof:
- `rustc_thir` / `rustc_mir` — extracted directly from the real Rust compiler for the selected build.
- `ra_lsif` / `ra-hir` — extracted from `rust-analyzer` (always used for references/diagnostics, and as fallback when a target does not compile).
- `prior-build` — retained from the last successful build when the current edit fails to compile.

---

## CLI Reference

Run `parseltongue --help` for full flag syntax. Workspace defaults to `.`; append a workspace path to query another repo's `.parseltongue/graph.duckdb`. Use `--hints` / `--no-hints` to control follow-up query examples.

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
| `search_workspace_code_graph [ARGS...]` | Search symbols, files, and graph nodes via CBM. |
| `trace_workspace_call_path [ARGS...]` | Trace inbound/outbound call paths via CBM. |
| `run_codebase_memory_tool <TOOL> [ARGS...]` | Pass-through to any CBM CLI tool with automatic `--project` injection. |

### Compiler-Grounded Rust Queries

| Command | What it does |
|---|---|
| `find_symbol_exact_definition SYMBOL` | Exact definitions and supported aliases (`--include-deps` for dependencies). |
| `list_symbol_reference_sites SYMBOL` | Reference sites including non-call uses (`--include-deps` for dependencies). |
| `list_symbol_incoming_callers SYMBOL [--file PATH]` | Incoming callers across the workspace, optionally narrowed to definitions in `PATH`. |
| `list_symbol_outgoing_callees SYMBOL [--internal-only]` | Outgoing calls; `--internal-only` restricts to workspace targets and reports filtered external count. |
| `list_trait_type_implementations TRAIT_OR_TYPE [--full]` | Trait/type implementations with method lists and evidence sources. |
| `list_file_symbol_outline FILE` | All symbols and source spans in one file. |
| `check_feature_cfg_gates SYMBOL_OR_FILE` / `--feature NAME` | Feature gates and active/inactive status for the indexed build. |
| `list_workspace_compiler_diagnostics [FILE]` | Compiler/analyzer diagnostics (`--severity error`, `--include-inactive`). |
| `check_function_mir_hazards SYMBOL_OR_FILE` | MIR buckets (`implicit_try`, `implicit_drop`, `lock_guards_held`, `lock_guards_released`, `vtable_unsize`, `slice_unsize`, `panic_abort`) plus a concise `hazard_summary`. Filter with `--kind try\|drop\|guard\|vtable\|slice\|panic`. |
| `inspect_symbol_full_context SYMBOL_OR_FILE` | Bounded JSON context card combining defs, impls, calls, MIR hazards, cfg gates, diagnostics, and outline (`--sections`, `--full`, `--max-bytes`). |

### DuckDB & Agent Guide

| Command | What it does |
|---|---|
| `show_duckdb_graph_schema [--json]` | Print the 6 DuckDB tables, 3 views, columns, and enum values. |
| `run_readonly_sql_query "SELECT ..."` | Read-only SQL in JSON or `--format tsv` (default limit: 50 rows). |
| `show_agent_operating_guide [--install --repo .]` | Print the embedded agent SOP or install the repository skill. |

**Limits & exit codes:** Focused queries default to 20 rows (`--limit 0` for all). `inspect_symbol_full_context` defaults to 5 rows/section and 8,192 bytes (`--max-bytes 0` disables the cap). Exit codes: `0` ok, `1` build/tool error, `2` invalid input, `3` missing resource, `4` DB/IO error.

---

## Build, Verification & Honest Limits

Building from source requires Rust (edition 2024), a C++ toolchain (for bundled DuckDB), and `codebase-memory-mcp` + `rust-analyzer` on your `PATH`.

```sh
cargo build --locked --release -p parseltongue-cli-dispatcher-binary
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets -- --test-threads=2
```

**v2.1.7 verification highlights:**
- Formatting and Clippy (`-D warnings`) pass with zero warnings; executable specs (`v217_guard_release_and_summary`, `v217_four_word_cli_and_cbm_e2e`) and migrated CLI/adapter suites pass.
- Live-verified on `mini-redis` (354 CBM nodes, 1,254 edges, 1,213 MIR facts; `Db::set` proves `MutexGuard` released before `Notify::notify_one` at `src/db.rs:217`) and `shop` (24 CBM nodes, 40 edges, 8 MIR facts).
- Standalone macOS ARM64, macOS x86-64, and Linux x86-64 release binaries pass embedded-companion smoke tests in CI.

**Known evidence limits (check `rustc_status`, `freshness`, and `evidence_source`):**
- **Feature-gated `rust-analyzer` defs/refs:** under `ra_lsif_status: default_features_only`, `check_feature_cfg_gates --feature NAME` sees active gates while `find_symbol_exact_definition` may return zero rows for non-default feature symbols.
- **Macro-generated `impl` templates:** e.g. `list_trait_type_implementations Integer --full` on `itoa` can retain `impl Integer for $t`.
- **Wrapper delegation:** MIR hazards follow wrappers one call deep and report `delegation_ambiguous` for generic/dynamic receivers.
- **Intra-function order:** v2.1.7 stores flat MIR hazard rows; persistent MIR basic-block CFGs and inter-procedural execution-order checking are planned for v2.1.8.

**Docs:** [v2.1.7 Executable Spec](docs/v217/a01-v217-four-word-cli-and-cbm-executable-specs.md) · [Agent SOP](docs/parseltongue-sop/SOP.md) · [v2.1.7 Journal](docs/v217/journal01.md) · [v2.1.8 Backlog](docs/v218/backlog.md)

---

Built during my AI residency at Lossfunk. License: MIT OR Apache-2.0.

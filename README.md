# Parseltongue

**The Rust compiler layer for [Codebase Memory MCP](https://github.com/DeusData/codebase-memory-mcp).**

AI coding agents work better when they have a map of the code. Codebase Memory builds that map. Parseltongue adds what only the Rust compiler knows, and ships with Codebase Memory inside, in one binary.

**v2.1.7** · [Download binaries](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/releases/tag/v2.1.7) · [CLI reference](#6-cli-reference) · [Build verification and limits](#8-build-verification-and-limits)

Built during my AI residency at Lossfunk. You do not need to know Rust to read this page.

Download the binary for Linux x86-64, macOS Apple Silicon or macOS Intel. Make it executable with `chmod +x`, rename it to `parseltongue` and put it on your `PATH`. The release bundles Codebase Memory and rust-analyzer. Indexing also needs Cargo, rustc and the build dependencies of the workspace.

From a Rust workspace, try these commands with a function name from your project.

```sh
parseltongue --version
parseltongue index_workspace_code_graph .
parseltongue show_workspace_architecture_map
parseltongue inspect_symbol_full_context main
parseltongue list_symbol_outgoing_callees main --internal-only
parseltongue check_function_mir_hazards main --kind guard
```

**What's new in v2.1.7**
- **20 explicit four-word commands** (`a_b_c_d`) designed so LLMs know what, where, and why from the command name alone; legacy short verbs (`index`, `def`, `hazards`, `inspect`, `cbm`, etc.) are removed and exit `2`.
- **Auto-linked Codebase Memory bridge:** indexing parses CBM's real JSON project name, persists it in `.parseltongue/graph.duckdb`, and auto-injects `--project` into `show_workspace_architecture_map`, `search_workspace_code_graph`, `trace_workspace_call_path`, and `run_codebase_memory_tool`.
- **Surfaced MIR guard-release facts:** `check_function_mir_hazards` and `inspect_symbol_full_context` now expose `lock_guards_released` (`negative_guard_released_before_call`) plus a concise `hazard_summary` alongside raw JSON facts.

**The story in four lines**

| Step | In one line |
|---|---|
| **Situation** | AI agents now edit large codebases. To do it well they need a map of the code. |
| **Complication** | In Rust, part of what a program does is decided by the compiler and never written in the source. A map made from source cannot show it. |
| **Question** | Can we hand agents the compiler's own answers, without making them run the compiler every time they have a question? |
| **Answer** | Parseltongue: ask the compiler once, store its answers in a small database next to the Codebase Memory map. |

---

## 1. Situation: agents need a map

An AI agent that fixes a bug does not read the whole codebase. It looks things up. The better its lookups, the fewer files it reads and the fewer wrong edits it makes.

There are three levels of lookup:

```text
  Level 1: grep            Level 2: a code graph       Level 3: compiler-grade analysis
  finds TEXT               knows STRUCTURE             knows WHAT THE COMPILER KNOWS
  "where is this word?"    "how is the code wired?"    "what will this build really do?"
```

Level 3 is static analysis done the way the Rust compiler does it. Parseltongue uses two engines for it. Code that builds, we build, and record what the real compiler decided. Code that does not build yet, we analyse with rust-analyzer, a library that simulates the compiler.

```text
                   Level 3: compiler-grade static analysis
                          "Does this code build?"
                 ┌───────────────────┴────────────────────┐
                YES                                   NO (half-edited, broken)
                 │                                        │
     rustc, the real compiler                rust-analyzer, a compiler simulator
     we build it and record                  reads Rust the way the compiler would,
     what it decided                         without finishing a build
                 │                                        │
     exact calls in each build               names, types, references,
     code the compiler inserts               error messages, the calls it can resolve
                 │                                        │
          DEEPER TRUTHS                       BEST AVAILABLE ANSWER, labelled as such
```

> **Note.** rust-analyzer runs on code that builds too, for names and references across files. Every stored fact says which engine produced it.

### Codebase Memory: the map agents already use

[Codebase Memory MCP](https://github.com/DeusData/codebase-memory-mcp) (CBM for short) is one of the most popular code tools for AI agents. In under a year it has gathered close to **50,000 stars** and over **4,000 forks** on GitHub. Developers recommend it to each other and run it beside their coding agents every day.

What it does, in one line: **it reads your code with tree-sitter, turns it into facts, and keeps those facts.**

- **Tree-sitter facts.** tree-sitter is the parser behind code highlighting and navigation in GitHub and editors like Neovim and Zed. CBM uses it to pull facts out of every file: this is a function, this calls that, this imports that.
- **A type-aware pass on top.** Its "Hybrid LSP" layer works out which function a call really points to, the way an editor's "Go to definition" does.
- **Persisted, not recomputed.** The facts live in a local graph database. The next question, and the next session, starts from the map instead of from zero.
- **Built for agents, private by default.** Agents query it through MCP, the standard way agents talk to tools. It runs on your machine: no server, no API key.
- **Research behind it.** Its design is written up in a paper on [arXiv](https://arxiv.org/abs/2603.27277).

Parseltongue exists because CBM is this good. We did not want to build another map. We wanted to add one layer to the best one.

---

## 2. Complication: in Rust, the source is not the whole program

Rust is a language used for systems that must not fail: browsers, databases, operating systems. To make that possible, the Rust compiler does a lot of work on the programmer's behalf. Two examples matter here:

- **Build switches.** Rust code can be marked "only include this when a switch is on". The same source file produces different programs depending on the switches.
- **Inserted code.** The compiler adds steps the programmer never typed, such as releasing a lock when a function ends.

A map drawn from source text cannot show either. Here is the smallest example we could find.

### One tiny program

A pager. When something breaks at night it either wakes a person up, or just writes a log line. A switch called `live`, chosen when the program is built, decides which.

```rust
fn alert() {
    #[cfg(feature = "live")]        // keep the next line only when the switch is ON
    page();                         // wake someone up
    #[cfg(not(feature = "live"))]   // keep the next line only when the switch is OFF
    log_only();                     // just write a log line
}
```

The question an engineer or agent needs answered: **"In the build we are shipping, does `alert` wake anyone up?"**

### Three tools, three answers

```text
grep "page\|log_only"           finds text
------------------------------------------------------------
  5:    page();
  7:    log_only();
  "Both words appear inside alert."


Codebase Memory (CBM)           understands structure
------------------------------------------------------------
  alert ──> page
        └─> log_only
  "alert is a function. It can call these two functions."


Parseltongue                    asks the Rust compiler
------------------------------------------------------------
  switch OFF (default):   alert ──> log_only
  switch ON  (live):      alert ──> page
  "In each build, alert calls exactly one. Here is which."
```

```mermaid
flowchart LR
    subgraph PT["Parseltongue: asks the compiler"]
        A2["alert<br/>switch OFF"] --> L2[log_only]
        A3["alert<br/>switch ON"] --> P3[page]
    end
    subgraph CBM["Codebase Memory: reads the source"]
        A1[alert] --> P1[page]
        A1 --> L1[log_only]
    end
```

> **Note.** Nobody is wrong. grep is right that both words are there. CBM is right that both calls are in the source, and it tells you they are calls between functions, which grep cannot. Parseltongue adds the last fact: which one is in the program you ship.

### Why the answers differ: three architectures

The three tools give different answers because they read different things. Follow the path a Rust program takes from text to running program, and see where each tool listens in.

```text
 what the programmer      what the Rust compiler does, step by step
 wrote
┌─────────────┐   ┌─────────────┐   ┌──────────────────┐   ┌──────────────────┐   ┌─────────┐
│ source text │──>│ syntax tree │──>│ switches applied │──>│ inserted code    │──>│ program │
│             │   │ (grammar)   │   │ names and types  │   │ (drops, unlocks, │   │         │
│             │   │             │   │ settled          │   │  error handling) │   │         │
└─────────────┘   └─────────────┘   └──────────────────┘   └──────────────────┘   └─────────┘
       ▲                 ▲                    ▲                      ▲
       │                 │                    │                      │
     grep         Codebase Memory        Parseltongue           Parseltongue
  reads letters   reads grammar         reads what the         reads what the
                  and types             compiler decided       compiler added
```

**grep: search the text, every time.**

```text
  your question ──> scan every file for matching letters ──> matching lines
                    (nothing is stored; the next question starts from zero)
```

**Codebase Memory: read once, build a map, answer from the map.**

```text
  all files ──> parse grammar ──> work out who calls whom ──> graph saved on disk
  (any language)  (tree-sitter)    (its own type-aware pass)   (things + arrows)
                                                                     │
  your question ─────────────────────────────────────────────────────┴──> answer
```

**Parseltongue: let the compiler build it, record what the compiler decided.**

```text
  Rust project ──> run the compiler ──> read resolved calls ──> rows saved on disk
  + switches       (rust-analyzer       and inserted code       (build + proof)
                    if it won't build)
                                                                      │
  your question ──────────────────────────────────────────────────────┴──> answer
```

```mermaid
flowchart TB
    subgraph G["grep: search the text"]
        direction LR
        G1["Source files"] --> G2["Scan for letters"] --> G3["Matching lines"]
    end
    subgraph C["Codebase Memory: map the structure"]
        direction LR
        C1["Source files<br/>any language"] --> C2["Parse the grammar<br/>resolve calls"] --> C3[("Graph<br/>things and arrows")] --> C4["Who calls what"]
    end
    subgraph P["Parseltongue: record the compiler"]
        direction LR
        P1["Rust project<br/>+ switches"] --> P2["Run rustc, or<br/>rust-analyzer if broken"] --> P3[("Rows<br/>per build, with proof")] --> P4["What this build does"]
    end
    G ~~~ C ~~~ P
```

| | grep | Codebase Memory | Parseltongue |
|---|---|---|---|
| **Reads** | Letters | Grammar and structure | The compiler's decisions, or rust-analyzer's if the code does not build |
| **Works on** | Any text | Almost every popular language | Rust only |
| **Stores** | Nothing | A graph of things and arrows | Rows with build and proof |
| **Needs the code to compile** | No | No | No. It builds what builds and simulates the rest |
| **Knows which build** | No | No | Yes |
| **Sees code the compiler inserts** | No | No | Yes |

> **Notes.**
> - Each tool is the right one for its layer. grep is unbeatable for "find this exact word". CBM is unbeatable for "show me how this codebase is wired", in any language, even when the code is broken.
> - CBM is smarter than a plain grammar reader: it has its own type-aware pass that works out which function a call refers to. It does this without running the compiler, which is why it is fast and works everywhere.
> - Parseltongue pays a price for its depth: it is Rust-only and it needs a build. That is why it is a layer on top of CBM and not a replacement.

### What the stored data looks like

Both tools save what they learn as rows. These are the real rows for the pager program.

**Codebase Memory stores things and arrows between them.**

```text
THINGS (nodes)                               ARROWS (edges)
kind       name       file         lines     from      relation   to
--------   --------   ----------   -----     -------   --------   --------
Function   main       src/main.rs  1-1       main.rs   DEFINES    alert
Function   alert      src/main.rs  3-8       main      CALLS      alert
Function   page       src/main.rs  10-10     alert     CALLS      page
Function   log_only   src/main.rs  11-11     alert     CALLS      log_only
```

Read it as: "there is a function called `alert` on lines 3 to 8, and it calls `page` and `log_only`". CBM stored 18 things and 20 arrows for this tiny project, including the files, the folder and the settings in `Cargo.toml`. Four of each are shown.

**Parseltongue stores one row per call the compiler actually kept, per build.**

```text
build     caller   calls      file         line   proof
-------   ------   --------   ----------   ----   ----------
default   main     alert      src/main.rs  1      rustc_thir
default   alert    log_only   src/main.rs  7      rustc_thir
live      main     alert      src/main.rs  1      rustc_thir
live      alert    page       src/main.rs  5      rustc_thir
```

In the `live` build, `alert` calls `page` on line 5. These four calls come from the two production builds. The full column names are `build_config`, `owner_short`, `target_short`, `file_path`, `line_start` and `evidence_source`.

> **Notes.**
> - The two extra columns are the whole idea: **build** (which program is this true for) and **proof** (who says so).
> - `rustc_thir` means the row came from the Rust compiler after it resolved every name and type.
> - CBM's rows are broader: files, folders, settings, any language. Parseltongue's rows are narrower and deeper: Rust only, checked by the compiler.

---

## 3. Question

The compiler already knows all of this. But asking it is slow, it has to be asked again for every question, and it answers nothing when the code is half-edited and does not compile.

**Can we give agents the compiler's answers as rows they can look up instantly, next to the CBM map they already use?**

---

## 4. Answer: Parseltongue

```mermaid
flowchart TD
    U["Coding agent or Rust programmer"] --> B["parseltongue<br/>one binary"]
    B --> I["parseltongue index_workspace_code_graph"]
    I --> C["Codebase Memory<br/>tree-sitter map: files, functions, calls"]
    I --> K{"Does it build?"}
    I --> RA["rust-analyzer, always<br/>names, types, references, errors"]
    K -->|yes| R["rustc, the real compiler<br/>exact calls per build, inserted code"]
    K -->|no| RF["rust-analyzer stands in<br/>the calls it can resolve"]
    C --> CS[("CBM graph")]
    R --> D[("graph.duckdb")]
    RF --> D
    RA --> D
    CS --> Q1["parseltongue show_workspace_architecture_map / search_workspace_code_graph / trace_workspace_call_path"]
    D --> Q2["parseltongue inspect_symbol_full_context / check_function_mir_hazards / run_readonly_sql_query"]
```

> **Notes.**
> - One command, `parseltongue index_workspace_code_graph`, runs all three at the same time.
> - CBM keeps its own graph. Parseltongue does not copy or change it. `parseltongue run_codebase_memory_tool ...` hands the command straight to CBM.
> - rust-analyzer is the engine behind Rust support in code editors. It simulates the first half of the compiler (names and types) without finishing a build, so it works on broken code. Parseltongue always runs it for names, references and errors, and uses it in place of the compiler for any part that does not build.
> - Every row records which engine produced it: `rustc_thir` or `rustc_mir` for the real compiler, `ra_lsif` or `ra-hir` for rust-analyzer, and `prior-build` for a fact kept from the last good build.
> - Everything is stored on your machine and can be queried without running the compiler again.

### Which tool for which question

```mermaid
flowchart LR
    Q{"What do I<br/>need to know?"}
    Q -->|"Where is it? Who might call it?"| C["Codebase Memory"]
    Q -->|"Which call is in this build?"| P1["Parseltongue<br/>inspect_symbol_full_context / run_readonly_sql_query"]
    Q -->|"What happens that the source does not show?"| P2["Parseltongue<br/>check_function_mir_hazards"]
    Q -->|"Who implements this interface?"| P3["Parseltongue<br/>list_trait_type_implementations"]
    C --> T["Then: edit, and run the tests"]
    P1 --> T
    P2 --> T
    P3 --> T
```

> **Note.** Start with CBM. Reach for Parseltongue when the answer depends on the build or on something the compiler inserted. Tests still decide whether the change is right.

---

## 5. Demo

Both examples start from the repository root. The tables show selected columns from v2.1.7. Use `--no-tests` to keep the examples scoped to production targets.

### Demo A: same function, different build, different call

```sh
cd docs/fixtures/pager

parseltongue index_workspace_code_graph . --no-tests
parseltongue index_workspace_code_graph . --no-tests --features live

# Ask Codebase Memory (--project is auto-injected from .parseltongue/graph.duckdb)
parseltongue trace_workspace_call_path \
    --function-name alert --direction outbound --depth 1

# Ask Parseltongue
parseltongue run_readonly_sql_query "SELECT build_config, owner_short, target_short, evidence_source
                  FROM v2_call_edges WHERE owner_short = 'alert' ORDER BY build_config" .
```

Codebase Memory:

```text
function: alert
callees: 2
  src.main.page
  src.main.log_only
```

Parseltongue:

```text
build_config               owner   target     evidence_source
default:pager:bin:pager    alert   log_only   rustc_thir
live:pager:bin:pager       alert   page       rustc_thir
```

Running the program confirms it:

```text
cargo run                   prints  LOG ONLY
cargo run --features live   prints  PAGE
```

> **Note.** `parseltongue index_workspace_code_graph` prints the CBM project name as `cbm_project_name`.

### Demo B: the unlock nobody wrote

A worker takes a lock (a "one at a time" ticket), checks the job, and returns.

```rust
// docs/fixtures/one-slot/src/worker.rs
pub fn run_job(slot: &Mutex<()>, valid: bool) -> &'static str {
    let Ok(_ticket) = slot.try_lock() else {   // take the ticket
        return "busy";
    };
    if !valid {
        return "rejected";                     // leave early
    }
    "accepted"                                 // leave normally
}                                              // line 11
```

The word "unlock" does not appear in this file. So when is the ticket given back?

```text
grep "unlock"            no matches

Codebase Memory          run_job: 0 callees
                         (correct: the source contains no call to release the lock)

Parseltongue             relation         owner     target       line
                         implicit_drop    run_job   MutexGuard   11
                         implicit_drop    run_job   MutexGuard   11
                         unwind_cleanup   run_job   MutexGuard   11
```

```sh
cd docs/fixtures/one-slot
parseltongue index_workspace_code_graph . --no-tests
parseltongue run_readonly_sql_query "SELECT relation, owner_short, target_short, line_start
                  FROM v2_edges
                  WHERE relation IN ('implicit_drop','unwind_cleanup')
                    AND target_short = 'MutexGuard'" .
```

> **Notes.**
> - `MutexGuard` is the ticket. `implicit_drop` means "the compiler gives it back here". `unwind_cleanup` means "and also here if the program crashes mid-way".
> - All three rows point at line 11, the closing brace. The compiler releases the lock on every way out of the function.
> - This is the kind of fact behind real bugs: a lock held longer than the programmer thought.

---

## 6. CLI reference

Run `parseltongue --help` for the full syntax. The workspace defaults to the current directory. Append a workspace path to a query to read its `.parseltongue/graph.duckdb`. Use `--hints` to include example queries or `--no-hints` to suppress them.

Every supported command has exactly four lowercase underscore-separated words. Legacy short names (`index`, `def`, `hazards`, `inspect`, `cbm`, etc.) are rejected with exit code `2`.

### Choose a build

| Command | What it does |
|---|---|
| `index_workspace_code_graph [DIR]` | Index the workspace (rustc THIR/MIR, rust-analyzer, and CBM) or reuse an existing snapshot. Select a member with `--package PKG`, features with `--features a,b` or `--features package/feature`, or all features with `--all-features`. |
| `rebuild_workspace_code_graph [DIR]` | Rebuild immediately with the same selection flags as `index_workspace_code_graph`. |
| `manage_workspace_index_config [--cooldown-secs N] [DIR]` | Read or set the workspace cooldown. The default is 300 seconds. |

Single-package workspaces and `--package` include tests by default. Multi-package workspaces default to library and binary targets. Choose `--tests`, `--no-tests` or `--all-targets` explicitly to control coverage. The last option adds benches.

### Wide-map queries (Codebase Memory, auto-linked)

| Command after `parseltongue` | Answer |
|---|---|
| `show_workspace_architecture_map [ARGS...]` | High-level workspace architecture summary via CBM (`--project` auto-injected). |
| `search_workspace_code_graph [ARGS...]` | Search symbols, files, and graph nodes via CBM (`--project` auto-injected). |
| `trace_workspace_call_path [ARGS...]` | Trace inbound/outbound call paths via CBM (`--project` auto-injected). |
| `run_codebase_memory_tool <TOOL> [ARGS...]` | Direct pass-through to any CBM CLI tool with automatic `--project` injection when omitted. |

### Exact compiler-grounded queries

| Command after `parseltongue` | Answer |
|---|---|
| `find_symbol_exact_definition SYMBOL` | Exact definitions, including supported aliases. Use `--include-deps` for dependencies. |
| `list_symbol_reference_sites SYMBOL` | Reference sites, including uses outside calls. Use `--include-deps` for dependencies. |
| `list_symbol_incoming_callers SYMBOL [--file PATH]` | Calls to definitions in that file (or across definitions when `--file` is omitted). |
| `list_symbol_outgoing_callees SYMBOL [--internal-only]` | Outgoing calls; `--internal-only` filters to workspace calls and reports external count. |
| `list_trait_type_implementations TRAIT_OR_TYPE [--full]` | Implementations with method lists and evidence sources. |
| `list_file_symbol_outline FILE` | Symbols and source spans in one file. |
| `check_feature_cfg_gates SYMBOL_OR_FILE` or `--feature NAME` | Feature gates and their active/inactive status. |
| `list_workspace_compiler_diagnostics [FILE]` | Compiler/analyzer diagnostics. Use `--severity error` or `--include-inactive`. |
| `check_function_mir_hazards SYMBOL_OR_FILE` | MIR hazard buckets (`implicit_try`, `implicit_drop`, `lock_guards_held`, `lock_guards_released`, `vtable_unsize`, `slice_unsize`, `panic_abort`) plus a concise `hazard_summary`. Filter with `--kind try\|drop\|guard\|vtable\|slice\|panic`. |
| `inspect_symbol_full_context SYMBOL_OR_FILE` | Unified summary card. Select sections with `--sections defs,impls,calls,hazards,cfg,diag,outline`. |

### DuckDB & agent guidance

| Command after `parseltongue` | Answer |
|---|---|
| `show_duckdb_graph_schema [--json]` | Six DuckDB tables, three views, columns and enum values. |
| `run_readonly_sql_query "SELECT * FROM v2_call_edges"` | Read-only SQL in JSON or `--format tsv`. Default limit is 50 rows. |
| `show_agent_operating_guide [--install --repo .]` | Print the embedded agent guide or install the repository navigation skill. |

Focused queries default to 20 results and report `total`, `returned` and `truncated`. Hazard limits apply per category. Use `--limit 0` for all rows. For two sites on the same line, query `v2_mir_control_flow` with `col_start` to distinguish them.

`inspect_symbol_full_context` defaults to five rows per section and 8,192 bytes. `--full` lifts the implicit row cap. Explicit limits still apply. `--max-bytes` covers the entire UTF-8 response including hints and the newline. Zero disables the byte cap. The smallest valid budget is three bytes for `{}` and a newline.

Exit codes are `0` for success, `1` for an unrecovered build or tool failure, `2` for invalid input, `3` for a missing resource and `4` for a database or I/O failure. A successful index can contain fallback evidence. Check `rustc_status`, `targets_failed`, `freshness` and `evidence_source` before relying on a result.

---

## 7. Where this is going: into the Codebase Memory ecosystem

The goal is for Parseltongue to be the Rust layer of Codebase Memory, not a separate product.

| Today | Next |
|---|---|
| CBM ships inside the Parseltongue binary | Parseltongue as the Rust layer CBM users can switch on |
| Wide-map commands (`show_workspace_architecture_map`, `search_workspace_code_graph`, `trace_workspace_call_path`) and `run_codebase_memory_tool` auto-inject the persisted CBM `--project` | One answer that merges both stores |
| Agents learn when to use which tool from `parseltongue show_agent_operating_guide` | Compiler rows that CBM itself can read |

[v2.1.7 executable requirements](docs/v217/a01-v217-four-word-cli-and-cbm-executable-specs.md) · [Agent guide](docs/parseltongue-sop/SOP.md)

---

## 8. Build verification and limits

A source build uses `codebase-memory-mcp` and `rust-analyzer` from your `PATH`. Building the bundled DuckDB library requires a C++ toolchain.

```sh
cargo build --locked --release -p parseltongue-cli-dispatcher-binary
./target/release/parseltongue --version
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets -- --test-threads=2
```

| Check | v2.1.7 result |
|---|---|
| Formatting & Clippy (`-D warnings`) | Passed with zero warnings |
| Executable specs & CLI E2E | `v217_guard_release_and_summary`, `v217_four_word_cli_and_cbm_e2e`, and migrated CLI/adapter suites passed |
| Live indexing & CBM bridge | Verified on `shop` (24 CBM nodes, 40 edges, 8 MIR facts) and `mini-redis` (354 CBM nodes, 1,254 edges, 1,213 MIR facts, `Db::set` lock proved released before `Notify::notify_one` at `src/db.rs:217`) |

**Where to check the evidence**

- With `ra_lsif_status: default_features_only`, definitions and references can miss symbols enabled by selected features. In the feature fixture, `check_feature_cfg_gates --feature audit` finds active gates while `find_symbol_exact_definition audit_log` can return zero rows.
- Macro-generated implementations can retain a template. For example, `list_trait_type_implementations Integer --full` on `itoa` shows `impl Integer for $t` and `list_trait_type_implementations u8` returns zero rows.
- Hazards can follow a wrapper one call deep. Check `delegation_ambiguous` for generic or dynamic receivers. At a branch join, a guard can appear if it remains live on any incoming path.
- A test function and its harness can share a name. Check the owner and source span when interpreting `list_symbol_outgoing_callees`. Failed builds can retain rows marked `prior-build` until the next successful index.

---

License: MIT

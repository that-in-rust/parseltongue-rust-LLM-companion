# Parseltongue

**The Rust compiler layer for [Codebase Memory MCP](https://github.com/DeusData/codebase-memory-mcp).**

AI coding agents work better when they have a map of the code. Codebase Memory builds that map. Parseltongue adds what only the Rust compiler knows, and ships with Codebase Memory inside, in one binary.

> **Note.** Version v2.0.3, with v2.0.4 work in progress on `main`. Built during my AI residency at Lossfunk. You do not need to know Rust to read this page.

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

Read it as: "in the `live` build, `alert` calls `page` on line 5, and the Rust compiler is the witness". These are all four rows in the database. Column names are shortened here; the real ones are `build_config`, `owner_short`, `target_short`, `file_path`, `line_start`, `evidence_source`.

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
    B --> I["parseltongue index"]
    I --> C["Codebase Memory<br/>tree-sitter map: files, functions, calls"]
    I --> K{"Does it build?"}
    I --> RA["rust-analyzer, always<br/>names, types, references, errors"]
    K -->|yes| R["rustc, the real compiler<br/>exact calls per build, inserted code"]
    K -->|no| RF["rust-analyzer stands in<br/>the calls it can resolve"]
    C --> CS[("CBM graph")]
    R --> D[("graph.duckdb")]
    RF --> D
    RA --> D
    CS --> Q1["parseltongue cbm ..."]
    D --> Q2["parseltongue inspect / sql"]
```

> **Notes.**
> - One command, `parseltongue index`, runs all three at the same time.
> - CBM keeps its own graph. Parseltongue does not copy or change it. `parseltongue cbm ...` hands the command straight to CBM.
> - rust-analyzer is the engine behind Rust support in code editors. It simulates the first half of the compiler (names and types) without finishing a build, so it works on broken code. Parseltongue always runs it for names, references and errors, and uses it in place of the compiler for any part that does not build.
> - Every row records which engine produced it: `rustc_thir` or `rustc_mir` for the real compiler, `ra_lsif` or `ra-hir` for rust-analyzer, and `prior-build` for a fact kept from the last good build.
> - Everything is stored on your machine and can be queried without running the compiler again.

### Which tool for which question

```mermaid
flowchart LR
    Q{"What do I<br/>need to know?"}
    Q -->|"Where is it? Who might call it?"| C["Codebase Memory"]
    Q -->|"Which call is in this build?"| P1["Parseltongue<br/>inspect / sql"]
    Q -->|"What happens that the source does not show?"| P2["Parseltongue<br/>compiler rows"]
    Q -->|"Who implements this interface?"| P3["Parseltongue<br/>inspect"]
    C --> T["Then: edit, and run the tests"]
    P1 --> T
    P2 --> T
    P3 --> T
```

> **Note.** Start with CBM. Reach for Parseltongue when the answer depends on the build or on something the compiler inserted. Tests still decide whether the change is right.

---

## 5. Demo

Two demos on tiny programs in this repository. Each takes about a minute. The output is what v2.0.3 printed, trimmed to the relevant columns.

### Demo A: same function, different build, different call

```sh
cd docs/fixtures/pager

parseltongue index .                    # the default build
parseltongue index . --features live    # the build with the switch on

# Ask Codebase Memory
parseltongue cbm trace_path --project <cbm-project-name> \
    --function-name alert --direction outbound --depth 1

# Ask Parseltongue
parseltongue sql "SELECT build_config, owner_short, target_short, evidence_source
                  FROM v2_edges WHERE owner_short = 'alert' ORDER BY build_config" .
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

> **Note.** `parseltongue index` prints the CBM project name as `cbm_project_name`.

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
parseltongue index .
parseltongue sql "SELECT relation, owner_short, target_short, line_start
                  FROM v2_edges
                  WHERE relation IN ('implicit_drop','unwind_cleanup')
                    AND target_short = 'MutexGuard'" .
```

> **Notes.**
> - `MutexGuard` is the ticket. `implicit_drop` means "the compiler gives it back here". `unwind_cleanup` means "and also here if the program crashes mid-way".
> - All three rows point at line 11, the closing brace. The compiler releases the lock on every way out of the function.
> - This is the kind of fact behind real bugs: a lock held longer than the programmer thought.

---

## 6. Commands

```sh
parseltongue index [DIR] [--features F1,F2]   # build the database
parseltongue reindex [DIR]                    # rebuild it now, after an edit
parseltongue inspect <SYMBOL_OR_FILE> [DIR]   # one summary of a symbol or file (--file PATH to narrow)
parseltongue sql "<QUERY>" [DIR]              # read-only SQL on the database
parseltongue schema [DIR]                     # tables, columns and allowed values
parseltongue cbm <ARGS...>                    # pass a command straight to Codebase Memory
parseltongue sop                              # the built-in guide for coding agents
```

Build from source:

```sh
cargo build --release --bin parseltongue
```

> **Note.** A source build uses the `codebase-memory-mcp` and `rust-analyzer` found on your `PATH`. The release binaries carry both inside.

---

## 7. Honest limits

- **You must name the switches.** A build you did not index is unknown, not empty.
- **Broken code gives fewer facts.** rust-analyzer can stand in for names, types and calls. Code the compiler inserts is only known after a real build.
- **rust-analyzer rows cover the default build only.** The per-build precision comes from the compiler rows.
- **Compiler facts are read from the compiler's printed output.** A new compiler version can change that output.
- **Two stores today.** CBM's graph and Parseltongue's database sit side by side and are queried separately.

---

## 8. Where this is going: into the Codebase Memory ecosystem

The goal is for Parseltongue to be the Rust layer of Codebase Memory, not a separate product.

| Today | Next |
|---|---|
| CBM ships inside the Parseltongue binary | Parseltongue as the Rust layer CBM users can switch on |
| `parseltongue cbm` passes commands through, and the database records the CBM project name | One answer that merges both stores |
| Agents learn when to use which tool from `parseltongue sop` | Compiler rows that CBM itself can read |

Plan: [v2.0.4 backlog](docs/v204/backlog.md) · Agent guide: [SOP](docs/parseltongue-sop/SOP.md)

---

## 9. Benchmarks

_To be added._

---

License: MIT

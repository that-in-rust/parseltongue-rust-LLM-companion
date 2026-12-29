# Parseltongue: previous context for v2.1.7

This file is self-contained. It is meant to be given to another LLM for a product discussion. It covers Parseltongue v2.1.5, the current release, and the ideas collected in `docs/v216` up to 27 December 2026.

**Parseltongue is a command-line tool that saves what the Rust compiler knows about a codebase, so an AI coding agent can look it up.** The open question is what it should become next.

## How to read this file

| Part | What it holds | Status |
|---:|---|---|
| 1 | Current architecture and capabilities | **Built** |
| 2 | Where the product discussion stands | **Undecided** |
| 3 | README | Built, except its section 7 on future plans |
| 4 | Agent guide (SOP) | Built |
| 5 | Workflows 01: fifteen programmer situations | Ideas |
| 6 | Candidates v02: end-to-end story and rated visions | Ideas |
| 7 | Candidates v01: first rated table | Ideas, mostly replaced by v02 |
| 8 | Candidates: research and experiments | Ideas, plus measurements of v2.1.5 |
| 9 | Minimalist backlog draft | Unapproved draft |
| 10 | What the ten research reports cover | Summary with links |

Short on space? Read parts 1, 2, 5 and 6.

**Rules for the reader**

- Anything called a mockup, proposal, candidate or vision is **not built**.
- All scores are an AI assistant's judgment in the style of Shreyas Doshi. He did not give them, and they are not measurements.
- The notes were written at different times and sometimes disagree. Part 2 lists the main disagreements.

---

# Part 1. Current architecture and capabilities

## The whole system

```mermaid
flowchart TD
    USER["AI coding agent or Rust programmer"] --> CLI["parseltongue<br/>one command-line program"]
    CLI -->|"index"| RUSTC["rustc<br/>calls, ? exits, drops, locks"]
    CLI -->|"index"| RA["rust-analyzer<br/>symbols, references, diagnostics"]
    CLI -->|"index"| CBM["Codebase Memory<br/>general code map"]
    RUSTC --> DB[("graph.duckdb<br/>inside the workspace")]
    RA --> DB
    CBM --> STORE[("Codebase Memory's<br/>own store")]
    DB --> Q["inspect, callers, hazards,<br/>sql and other queries"]
    STORE --> P["parseltongue cbm"]
    Q --> USER
    P --> USER
```

- **Queries do not recompile.** They read the saved database.
- **The two stores are not joined.** Parseltongue saves only Codebase Memory's project name and index status.
- **A broken build still gives answers.** Older facts are kept and marked `prior-build`. rust-analyzer fills in the calls it can resolve.
- **There is no AI inside the tool.** The agent asks fixed questions and explains the answers.

## The four crates

```mermaid
flowchart TD
    CLI["parseltongue-cli-dispatcher-binary<br/>2,620 lines<br/>commands, indexing, output"] --> ADAPTER["parseltongue-v2-rustc-adapter<br/>11,042 lines<br/>runs the tools, reads and writes DuckDB"]
    CLI --> TRAITS["parseltongue-table-store-traits<br/>108 lines<br/>shared interfaces"]
    CLI --> ROWS["parseltongue-core-row-types<br/>1,661 lines<br/>shared record types"]
    ADAPTER --> TRAITS
    ADAPTER --> ROWS
    TRAITS --> ROWS
```

Arrows point to the crate being depended on. Line counts cover `src` only.

| Adapter file | Lines | Job |
|---|---:|---|
| `readonly_sql_runner.rs` | 5,283 | Answers `inspect`, the focused queries and `sql` |
| `rustc_thir_mir_collector.rs` | 2,141 | Runs `cargo rustc` and reads two compiler forms, THIR and MIR |
| `rust_analyzer_overlay.rs` | 1,808 | Collects symbols, references, diagnostics and fallback calls |
| `indexed_adjacency_store.rs` | 1,198 | Loads the graph and saves it to DuckDB |
| `workspace_fingerprint_scanner.rs` | 343 | Detects source changes and applies the reindex cooldown |
| `vendor_binary_resolver.rs` | 247 | Finds or unpacks the bundled tools |

## What happens during an index

```mermaid
sequenceDiagram
    participant A as Agent
    participant P as parseltongue index
    participant T as rustc, rust-analyzer, Codebase Memory
    participant D as graph.duckdb
    A->>P: choose package, features and tests
    P->>P: has the source changed?
    alt unchanged, or still in the cooldown
        P-->>A: reuse the saved index, marked stale if the source changed
    else needs work
        P->>T: run the tools
        T-->>P: facts, or a build failure
        P->>D: write a temporary file, then swap it in
        P-->>A: coverage, failures and freshness
    end
    A->>D: ask questions through the CLI
```

The default cooldown is 300 seconds. `index --force` skips it.

## What it can answer today

| Question | Command | Evidence from |
|---|---|---|
| Where is this defined? | `def` | rust-analyzer |
| Who calls it, in this build? | `callers` | rustc |
| What does it call? | `callees` | rustc |
| Where is it mentioned? | `refs` | rust-analyzer |
| Who implements this trait? | `impls` | Source marked per row |
| Which `?` exits, drops, held locks, dynamic calls and panics are here? | `hazards` | rustc |
| Is this code switched on by a feature? | `cfg` | Saved feature and coverage data |
| What errors and warnings exist? | `diag` | rustc and rust-analyzer |
| What is in this file? | `outline` | rust-analyzer |
| Give me a short summary | `inspect` | All of the above |
| Something else | `sql`, `schema` | Six tables and three views |
| Search the general code map | `cbm` | Codebase Memory |

If a target does not build, `callers` and `callees` can use rust-analyzer or older facts instead. Each row says where it came from.

## What the database stores

| Table | One row is |
|---|---|
| `v2_edges` | One compiler fact at one place: a call, `?` exit, drop, cleanup, held lock, dynamic conversion or panic |
| `v2_ra_symbols` | One named item, with its signature and location |
| `v2_ra_references` | One mention of an item |
| `v2_trait_impls` | One implementation of a trait or type |
| `v2_diagnostics` | One error, warning or hint |
| `v2_index_metadata` | What was indexed: features, tests, compiler version, coverage and freshness |

## What it cannot do today

| Missing | Why it matters |
|---|---|
| Order of steps and branches | It cannot check "sync to disk before replying 'saved'" |
| How values and errors change | It cannot say that a timeout and a refusal became the same error |
| Before-and-after comparison | A new index replaces the old one |
| An architecture command | The calls are stored, but no command draws the map |
| Search from a phrase | `inspect "key expiration"` finds nothing. You need a name or file |
| Facts from a real run | It cannot say what happened, only what the code contains |
| One answer from both stores | Codebase Memory data is not used in `inspect` |

Three smaller limits also matter:

- Definitions and references can miss code that is only enabled by a non-default feature.
- Some macro-generated implementations are stored as templates such as `$t`, not real types.
- An empty answer is not always a real "none". Check the coverage and freshness fields.

## Design problems in Parseltongue itself

- **One crate does most of the work.** The adapter has about 72% of the source lines, and nearly half of those are in one file.
- **Indexing is one function of about 600 lines** in the CLI crate, `run_index_command`.
- **The interface crate does not separate much.** The CLI uses the adapter's concrete types directly.

## A trial: can the saved facts already draw an architecture map?

Yes, for direct calls in one small project. This came from one hand-written query on mini-redis, about 3,600 lines of Rust. The numbers are places in the source that make a direct call.

```mermaid
flowchart LR
    programs -->|8| clients
    programs -->|1| server
    clients -->|13| cmd
    clients -->|9| connection
    clients -->|12| frame
    server -->|2| cmd
    server -->|2| connection
    server -->|2| db
    server -->|3| shutdown
    cmd -->|4| db
    cmd -->|9| connection
    cmd -->|34| frame
    cmd -->|15| parse
    cmd -->|1| shutdown
    connection -->|2| frame
```

- Indexing took about 11 seconds. Two rebuilds of the same code gave the same map.
- We added a function that made the client read the database directly. It compiled, and the map gained exactly one arrow: `clients -> db`.
- The map leaves out dynamic calls, data passed between tasks, tests and builds that were not indexed. We have not tried it on a large project.

---

# Part 2. Where the product discussion stands

**Nothing here has been approved. The last recommendation is still waiting for the owner's answer.**

## What the owner has said he wants

- "rust analyzer is rust lsp for humans" and "parseltongue is rust lsp for agents".
- A code graph that imitates what the Rust compiler knows, available at once.
- Help to formalize system architecture at several levels of zoom.
- To look at the architecture of a codebase deterministically.
- One specific use case that Parseltongue solves especially well for Rust systems programmers.

## How the recommendation moved

| Step | Suggested focus | Why it changed |
|---:|---|---|
| 1 | Check that steps happen in the right order | A good agent could find the example bug by reading a short function |
| 2 | Architecture rules at every zoom level | Other tools already cover much of the map and module rules |
| 3 | Show what an edit changed | The owner asked whether people really think that way |
| 4 | Architecture map first | It works, but it is one of the least different ideas |
| 5 | **When Rust code fails halfway, what is left behind?** | The current recommendation |

## The current recommendation

Answer one question: **is a buffer still held, is a file half written, and is it safe to try again?** Start with reviewing a change, because the change is small and someone must decide now.

```rust
send(order).await.map_err(|_| Busy)?;
```

If `send` timed out, the order may already have gone through. The caller only sees `Busy`, retries, and may send it twice.

The latest scores rank ideas by **how different they are** from existing tools:

| Idea | Difference /100 |
|---|---:|
| Ownership after failure | 92 |
| The line that forgets (two different failures become one error) | 90 |
| Can it still make progress? | 84 |
| Order checker | 78 |
| Rules hiding in comments | 65 |
| Architecture map | 30 |
| Code lookup for agents | 20 |

The v01 and v02 scores measure **how valuable** an idea is. That is a different question, so the numbers do not match.

## Where the notes disagree

- **What to build first.** The backlog draft says an architecture map. v02 says a before-and-after report. `candidates.md` starts with build identity and a better `inspect`. Workflows 01 says failure answers during review.
- **What Parseltongue is.** The README sees it as the Rust layer of Codebase Memory. The later notes treat it as its own product.
- **How new the failure idea is.** Our surveys did not review Clippy, Miri, Loom, Kani or lock-bug checkers. "Nobody does this" is not proven.

## What we have not tested

- Whether a strong AI agent finds the same failure bugs just by reading the code. If it does, this is the wrong use case.
- Whether real Rust systems programmers want any of this.
- Whether the new compiler facts can be collected reliably on large projects.

## Questions to discuss

1. Is "what is left behind when this fails?" the right single use case? What would be better?
2. What is the cheapest test that could prove it wrong?
3. What is the smallest set of new compiler facts that would answer it?
4. Is the architecture map a product, a way in, or a distraction?
5. How should the tool say "I don't know" so that an agent does not read it as "safe"?
6. Should it stay a layer of Codebase Memory or stand alone?

---

# Part 3. README

> Source: `README.md`. Copied in full. Only heading levels and links were changed.

**The Rust compiler layer for [Codebase Memory MCP](https://github.com/DeusData/codebase-memory-mcp).**

AI coding agents work better when they have a map of the code. Codebase Memory builds that map. Parseltongue adds what only the Rust compiler knows, and ships with Codebase Memory inside, in one binary.

**v2.1.5** · [Download binaries](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/releases/tag/v2.1.5) · [CLI reference](#6-cli-reference) · [Build verification and limits](#8-build-verification-and-limits)

Built during my AI residency at Lossfunk. You do not need to know Rust to read this page.

Download the binary for Linux x86-64, macOS Apple Silicon or macOS Intel. Make it executable with `chmod +x`, rename it to `parseltongue` and put it on your `PATH`. The release bundles Codebase Memory and rust-analyzer. Indexing also needs Cargo, rustc and the build dependencies of the workspace.

From a Rust workspace, try these commands with a function name from your project.

```sh
parseltongue --version
parseltongue index .
parseltongue inspect main
parseltongue callees main --internal-only
parseltongue hazards main --kind panic
```

**The story in four lines**

| Step | In one line |
|---|---|
| **Situation** | AI agents now edit large codebases. To do it well they need a map of the code. |
| **Complication** | In Rust, part of what a program does is decided by the compiler and never written in the source. A map made from source cannot show it. |
| **Question** | Can we hand agents the compiler's own answers, without making them run the compiler every time they have a question? |
| **Answer** | Parseltongue: ask the compiler once, store its answers in a small database next to the Codebase Memory map. |

---

### 1. Situation: agents need a map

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

#### Codebase Memory: the map agents already use

[Codebase Memory MCP](https://github.com/DeusData/codebase-memory-mcp) (CBM for short) is one of the most popular code tools for AI agents. In under a year it has gathered close to **50,000 stars** and over **4,000 forks** on GitHub. Developers recommend it to each other and run it beside their coding agents every day.

What it does, in one line: **it reads your code with tree-sitter, turns it into facts, and keeps those facts.**

- **Tree-sitter facts.** tree-sitter is the parser behind code highlighting and navigation in GitHub and editors like Neovim and Zed. CBM uses it to pull facts out of every file: this is a function, this calls that, this imports that.
- **A type-aware pass on top.** Its "Hybrid LSP" layer works out which function a call really points to, the way an editor's "Go to definition" does.
- **Persisted, not recomputed.** The facts live in a local graph database. The next question, and the next session, starts from the map instead of from zero.
- **Built for agents, private by default.** Agents query it through MCP, the standard way agents talk to tools. It runs on your machine: no server, no API key.
- **Research behind it.** Its design is written up in a paper on [arXiv](https://arxiv.org/abs/2603.27277).

Parseltongue exists because CBM is this good. We did not want to build another map. We wanted to add one layer to the best one.

---

### 2. Complication: in Rust, the source is not the whole program

Rust is a language used for systems that must not fail: browsers, databases, operating systems. To make that possible, the Rust compiler does a lot of work on the programmer's behalf. Two examples matter here:

- **Build switches.** Rust code can be marked "only include this when a switch is on". The same source file produces different programs depending on the switches.
- **Inserted code.** The compiler adds steps the programmer never typed, such as releasing a lock when a function ends.

A map drawn from source text cannot show either. Here is the smallest example we could find.

#### One tiny program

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

#### Three tools, three answers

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

#### Why the answers differ: three architectures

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

#### What the stored data looks like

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

### 3. Question

The compiler already knows all of this. But asking it is slow, it has to be asked again for every question, and it answers nothing when the code is half-edited and does not compile.

**Can we give agents the compiler's answers as rows they can look up instantly, next to the CBM map they already use?**

---

### 4. Answer: Parseltongue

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

#### Which tool for which question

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

### 5. Demo

Both examples start from the repository root. The tables show selected columns from v2.1.5. Use `--no-tests` to keep the examples scoped to production targets.

#### Demo A: same function, different build, different call

```sh
cd docs/fixtures/pager

parseltongue index . --no-tests
parseltongue index . --no-tests --features live

# Ask Codebase Memory
parseltongue cbm trace_path --project <cbm-project-name> \
    --function-name alert --direction outbound --depth 1

# Ask Parseltongue
parseltongue sql "SELECT build_config, owner_short, target_short, evidence_source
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

> **Note.** `parseltongue index` prints the CBM project name as `cbm_project_name`.

#### Demo B: the unlock nobody wrote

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
parseltongue index . --no-tests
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

### 6. CLI reference

Run `parseltongue --help` for the full syntax. The workspace defaults to the current directory. Append a workspace path to a query to read its `.parseltongue/graph.duckdb`. Use `--hints` to include example queries or `--no-hints` to suppress them.

#### Choose a build

| Command | What it does |
|---|---|
| `index [DIR]` | Index the workspace or reuse an existing snapshot. Select a member with `--package PKG`, features with `--features a,b` or `--features package/feature`, or all features with `--all-features`. |
| `reindex [DIR]` | Rebuild immediately with the same selection flags as `index`. |
| `config [--cooldown-secs N] [DIR]` | Read or set the workspace cooldown. The default is 300 seconds. |

Single-package workspaces and `--package` include tests by default. Multi-package workspaces default to library and binary targets. Choose `--tests`, `--no-tests` or `--all-targets` explicitly to control coverage. The last option adds benches.

#### Query the snapshot

| Command after `parseltongue` | Answer |
|---|---|
| `def SYMBOL` or `lookup SYMBOL` | Definitions, including supported aliases. |
| `refs SYMBOL` | Reference sites, including uses outside calls. Use `--include-deps` with `def` or `refs` for dependencies. |
| `callers SYMBOL --file PATH` | Calls to definitions in that file, including callers elsewhere. Omit `--file` to search across definitions. |
| `callees SYMBOL --internal-only` | Workspace calls and the count of external calls filtered out. Omit the flag to include external calls. |
| `impls TRAIT_OR_TYPE --full` | Implementations with method lists and evidence sources. |
| `hazards SYMBOL_OR_FILE` | MIR sites. Select one category with `--kind try`, `drop`, `guard`, `vtable`, `slice` or `panic`. Use `--full` to include slices and lift implicit limits. |
| `cfg SYMBOL_OR_FILE` or `cfg --feature NAME` | Feature gates and their status. File and symbol totals count gates. Inactive diagnostics have a separate `cfg_status.inactive_region_count`. |
| `diag [FILE]` | Diagnostics. Use `--severity error` to narrow results or `--include-inactive` for inactive code. |
| `outline FILE` | Symbols and source spans in one file. |
| `inspect SYMBOL_OR_FILE` | A summary card. Select sections with `--sections defs,impls,calls,hazards,cfg,diag,outline`. |
| `schema --json` | Six DuckDB tables, three views, columns and enum values. |
| `sql "SELECT * FROM v2_call_edges"` | Read-only SQL. Choose JSON or `--format tsv`. The default limit is 50 rows. |
| `cbm list_projects` | List projects in Codebase Memory's separate graph store. |
| `sop` | Read the embedded guide. Use `sop --install --repo .` to install the agent skill. |

Focused queries default to 20 results and report `total`, `returned` and `truncated`. Hazard limits apply per category. Use `--limit 0` for all rows. For two sites on the same line, query `v2_mir_control_flow` with `col_start` to distinguish them.

`inspect` defaults to five rows per section and 8,192 bytes. `--full` lifts the implicit row cap. Explicit limits still apply. `--max-bytes` covers the entire UTF-8 response including hints and the newline. Zero disables the byte cap. The smallest valid budget is three bytes for `{}` and a newline.

Exit codes are `0` for success, `1` for an unrecovered build or tool failure, `2` for invalid input, `3` for a missing resource and `4` for a database or I/O failure. A successful index can contain fallback evidence. Check `rustc_status`, `targets_failed`, `freshness` and `evidence_source` before relying on a result.

---

### 7. Where this is going: into the Codebase Memory ecosystem

The goal is for Parseltongue to be the Rust layer of Codebase Memory, not a separate product.

| Today | Next |
|---|---|
| CBM ships inside the Parseltongue binary | Parseltongue as the Rust layer CBM users can switch on |
| `parseltongue cbm` passes commands through, and the database records the CBM project name | One answer that merges both stores |
| Agents learn when to use which tool from `parseltongue sop` | Compiler rows that CBM itself can read |

[v2.1.5 executable requirements](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/v215/a01-astra-regression-executable-specs.md) · [Agent guide](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/parseltongue-sop/SOP.md)

---

### 8. Build verification and limits

The v2.1.5 source build passed on Linux x86-64 with Rust 1.100.0. A source build uses `codebase-memory-mcp` and `rust-analyzer` from your `PATH`. Building the bundled DuckDB library requires a C++ toolchain.

```sh
cargo build --locked --release -p parseltongue-cli-dispatcher-binary
./target/release/parseltongue --version
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets -- --test-threads=2
python3 test-fixtures/fixture-3/check.py
```

| Check | v2.1.5 result |
|---|---|
| Formatting, Clippy and release build | Passed |
| Workspace tests | 209 passed, zero ignored. A subset of 57 tests also passed in release mode. |
| Independent fixture checks | 9 passed against the frozen mini-redis data. |
| Live indexing | `hex`, `itoa`, the multi-package feature fixture, mini-redis and Parseltongue's four crates all reported `rustc_status: ok` and `level2_status: complete`. |
| Recovery | A failed build excluded same-line test callers under `--no-tests`. Repair restored compiler evidence and removed stale overlay rows. |

**Where to check the evidence**

- With `ra_lsif_status: default_features_only`, definitions and references can miss symbols enabled by selected features. In the feature fixture, `cfg --feature audit` found both active gates while `def audit_log` returned zero rows.
- Macro-generated implementations can retain a template. For example, `impls Integer --full` on `itoa` shows `impl Integer for $t` and `impls u8` returns zero rows.
- Hazards can follow a wrapper one call deep. Check `delegation_ambiguous` for generic or dynamic receivers. At a branch join, a guard can appear if it remains live on any incoming path.
- A test function and its harness can share a name. Check the owner and source span when interpreting `callees`. Failed builds can retain rows marked `prior-build` until the next successful index.

---

License: MIT

---

# Part 4. Agent guide (SOP)

> Source: `docs/parseltongue-sop/SOP.md`. Copied in full. Only heading levels and links were changed.

Parseltongue is an **offline Rust LSP for coding agents**. Follow this exact workflow to locate the root cause fast, edit accurately, and verify with targeted tests. Install this SOP as an agent skill anytime with `parseltongue sop --install [--repo | --global]`.

---

### 1. Strict 6-Table Schema (`.parseltongue/graph.duckdb`)

`parseltongue index` runs `rustc` THIR/MIR + `rust-analyzer` LSIF/diagnostics + `codebase-memory-mcp` (CBM) and writes **exactly 6 tables + 3 views**:

| Table / View | Scope | Key Columns |
|---|---|---|
| `v2_edges` *(views: `v2_call_edges`, `v2_mir_control_flow`, `v2_mir_hazard_groups`)* | Per `--features` / `--package` | `build_config`, `crate_name`, `relation`, `owner`, `owner_short`, `target`, `target_short`, `file_path`, `line_start`, `guard_types_json`, `evidence_source` |
| `v2_trait_impls` | Compiler + RA span-resolved | `trait_name`, `impl_type`, `impl_kind` (`trait`\|`inherent`\|`macro_expanded`), `impl_header`, `file_path`, `line_start`, `line_end`, `overridden_methods_json`, `inherited_default_methods_json`, `default_methods_status`, `evidence_source` |
| `v2_ra_symbols` | Workspace default features | `symbol_id`, `symbol_short`, `symbol_kind`, `module_path`, `signature`, `def_file`, `def_line` |
| `v2_ra_references` | Workspace default features | `symbol_id`, `symbol_short`, `ref_kind`, `file_path`, `line_start`, `col_start` |
| `v2_diagnostics` | `rustc` (per `--features`) + RA (default features) | `crate_name`, `file_path`, `line_start`, `line_end`, `severity`, `code`, `message`, `evidence_source` (`rustc`\|`rust_analyzer`) |
| `v2_index_metadata` | Per `features_csv` (`""` for default) | `features_csv`, `available_features_json`, `inactive_code_files_json`, `cbm_project_name`, `freshness` |

**Boundary rule:** CBM data lives in CBM's own store (`cbm_project_name`), not DuckDB. Query DuckDB with the focused verbs, `inspect`, or `sql`, and CBM with `cbm`.
Use `parseltongue schema --json .` for tables, views, columns, and enum values. The text card summarizes tables.
**Hybrid rule:** Parseltongue **augments** literal `grep` / `ripgrep` rather than replacing it — use `grep` for exact literal strings/error messages, and use Parseltongue for compiler-resolved calls, trait dispatch, inherited default methods, macro-expanded impls, `#[cfg]` feature shards, and Level-2 MIR hazards (`Drop`, `MutexGuard`, `?`, `dyn` vtables).

---

### 2. Mandatory 4-Step Workflow

#### Step 1 — Feature-Aware Index (Turn 1)
1. Call `parseltongue index .` once. Test targets follow a conservative default: a single-package workspace (or any run with `--package P`) also indexes lib-test and integration-test targets; a multi-crate workspace indexes lib/bin targets only.
   - Need callers that live in `tests/` or `#[cfg(test)]` modules of a multi-crate workspace? Run `parseltongue index . --tests` (or `--package P`).
   - Need bench targets too? Run `parseltongue index . --all-targets`. Want the fastest lib-only index? Pass `--no-tests`.
   - Check `include_tests`, `all_targets`, `rustc_status` and `targets_failed`. Indexing can succeed with analyzer evidence after a compiler error. Rows marked `prior-build` describe the previous successful build. Repair the error and index again before relying on those rows.
   - When `callers` groups an unchanged caller across builds, `evidence_sources` lists the contributing sources. Use `v2_call_edges` for individual rows and columns. Identical calls on the same line can share a caller row.
2. Immediately inspect `available_features`, `inactive_code_files`, and `example_queries` in the JSON output:
   - If the issue involves an optional feature (e.g., `serde`, `alloc`, `full`) or a target file appears in `inactive_code_files`, run `parseltongue index . --features <F>` (or `parseltongue reindex . --features <F>` for a clean slate) **immediately before querying**.
   - Use `--features package/feature` to select a workspace member's feature. When `ra_lsif_status` is `default_features_only`, definitions and references can omit active code. Check `cfg` and compiler edges for the selected build. A null gate result means mixed or missing evidence.

#### Step 2 — Ask One Focused Question per Call (Turn 2)
Pick the verb that matches the question. Each returns **one section** as JSON with `{total, returned, truncated}`, ordered by `file_path, line_start`, and stays quiet (no hints) when it has data:

| Question | Command |
|---|---|
| Where is it defined? | `parseltongue def <SYMBOL> [--file PATH] [--include-deps] [--limit N] .` |
| Who calls it? | `parseltongue callers <SYMBOL> [--file PATH] [--limit N] .` |
| What does it call? | `parseltongue callees <SYMBOL> [--file PATH] [--internal-only] [--limit N] .` |
| Which impls exist for this trait or type? | `parseltongue impls <TRAIT_OR_TYPE> [--file PATH] [--limit N] [--full] .` |
| Hidden control flow (`?`, `Drop`, lock guards, `dyn` vtables, slices, panics)? | `parseltongue hazards <SYMBOL_OR_FILE> [--file PATH] [--kind try\|drop\|guard\|vtable\|slice\|panic] [--limit N] [--full] .` |
| Is this code compiled under the indexed features? | `parseltongue cfg [SYMBOL_OR_FILE] [--file PATH] [--feature F] [--limit N] .` |
| What do `rustc` / rust-analyzer report? | `parseltongue diag [FILE] [--severity error\|warning\|weak_warning\|hint] [--include-inactive] [--limit N] .` |
| Where is it referenced (non-call uses included)? | `parseltongue refs <SYMBOL> [--file PATH] [--include-deps] [--limit N] .` |
| What is in this file? | `parseltongue outline <FILE> [--limit N] .` (symbols and line spans only, zero call edges) |

- Focused verbs default to 20 rows. `--limit 0` removes the cap. For `impls` and `hazards`, `--full` lifts the default cap and honors any explicit limit.
- File and symbol `cfg` totals count gates. The same limit applies separately to inactive diagnostics, with `inactive_region_count` and `inactive_regions_truncated` under `cfg_status`.
- Hazard limits apply per category. Use `--kind slice` or `--full` for slice coercions. For distinct columns on a single line, query `v2_mir_control_flow` with `col_start`. The SQL summary groups sites by line.
- Check `hazard_scope` and `delegated_from_callees` for one-hop results. When `delegation_ambiguous` is true, multiple receivers or a generic or dynamic call can contribute candidate sites.
- `--file PATH` disambiguates same-named symbols (`new`, `fmt`, `from`) by scoping to one file.
- An empty result (`total: 0`) comes back with `sop_reminder` + `example_queries` so you can recover; check `cfg` / `inactive_code_files` and the `--features` / `--tests` you indexed before concluding the symbol is unused.

Use the bounded summary card when you need several sections at once:

`parseltongue inspect <SYMBOL_OR_FILE> [--file PATH] [--sections defs,impls,calls,hazards,cfg,diag] [--limit N] [--max-bytes N] [--include-deps] [--full] .`
- `--limit` applies per section (default `5`, `0` = unbounded). `--full` lifts the implicit limit. Explicit row and byte limits still apply.
- `--max-bytes` caps final UTF-8 JSON including guidance and newline (default `8192`, `0` = unbounded). Small budgets may return only a trim marker or `{}`. Budgets of 1 or 2 bytes produce a usage error.
- `--workspace-only` is the default. `--include-deps` adds dependency rows. For scoped callers, `--file` selects a definition and allows callers in other files. Check `file_scope.mode` for fallback to edge location.
- A live guard at a control-flow join means at least one incoming path can hold it. The analysis includes owned arguments and suspended coroutine fields. Array-to-slice coercions are `slice_unsize` even when elements contain trait objects.
- A file query (`*.rs` or a path containing `/`) returns the outline plus counts and diagnostics; add `--sections calls` to see its call edges.
- The card covers definitions, span-resolved impls, inherited methods, incoming and outgoing calls, MIR hazards (`implicit_try`, `implicit_drop`, `unwind_cleanup`, `live_guard_at_call`, `vtable_unsize`, `slice_unsize`, `panic_abort`), `#[cfg]` status and compiler and analyzer diagnostics.

**Hints policy:** `sop_reminder`, `example_queries`, and `agent_sop` appear only on `index` / `reindex` output and on empty query results (errors print the `parseltongue sop` pointer on stderr). Pass `--hints` to force them onto any query response; `--no-hints` or `PARSELTONGUE_HINTS=0` suppresses them everywhere.

#### Step 3 — Escalate to Targeted SQL or CBM Only When Needed (Max 2 SQL Calls Before Reading Source)
`parseltongue sql "<READ_ONLY_SELECT>" [--limit N] [--format json|tsv] .` returns at most **50 rows by default** and reports `{row_count, total_rows, truncated}`; pass `--limit 0` for every row. Use `--format tsv` (header line + tab-separated rows) for wide scans — it costs far fewer tokens than JSON.
- **Trait/default-method audit:**
  ```sql
  SELECT trait_name, impl_type, impl_kind, file_path, line_start, line_end, overridden_methods_json, inherited_default_methods_json
  FROM v2_trait_impls WHERE trait_name LIKE '%<Trait>%' OR impl_type LIKE '%<Type>%';
  ```
- **Hidden control flow, `Drop`, vtables, `?`, or lock guards (L2 MIR):**
  ```sql
  SELECT build_config, relation, owner_short, target_short, file_path, line_start, guard_types_json
  FROM v2_mir_control_flow
  WHERE relation IN ('implicit_try','implicit_drop','unwind_cleanup','live_guard_at_call','vtable_unsize','slice_unsize','panic_abort')
    AND file_path LIKE '%<file>%'
  ORDER BY line_start;
  ```
- **Compiler / `#[cfg]` inactive-code diagnostics:**
  ```sql
  SELECT crate_name, file_path, line_start, severity, code, message, evidence_source
  FROM v2_diagnostics WHERE severity IN ('error','warning') OR code LIKE '%inactive_code%';
  ```
- **Cross-file callers:**
  ```sql
  SELECT owner, target_short, file_path, line_start
  FROM v2_call_edges WHERE target_short = '<Symbol>' ORDER BY file_path, line_start;
  ```
- **CBM cross-file search (verified verbs only):** `index_repository`, `list_projects`, `get_architecture`, `search_graph`, `search_code`, `trace_path`, `get_code_snippet`, `query_graph`, `get_graph_schema`, `index_status`, `detect_changes`, `manage_adr`.

#### Step 4 — Edit Early, Test Immediately, Never Surrender With Zero Edits
1. **Stop exploring once grounded:** After the focused verbs (or one `inspect`) and at most 2 targeted `sql` queries, read the exact target lines and apply your edit. Do not run consecutive unfocused SQL loops before editing.
2. **Verify immediately after every edit:** Right after editing, run the targeted offline Cargo test (`cargo test --offline [--features F] --test <name>` or `-p <crate>`). Never end a session without running tests against your edit.
3. **Iterate on failures:** If tests fail or do not compile, read the exact error, inspect the relevant span (`parseltongue diag <FILE>` / `parseltongue inspect` / `read_file`), fix, and re-run until green. Never give up with zero edits.
4. **Stop as soon as verified:** Once the targeted test suite passes, reply with a concise summary and no tool calls.

---

### 3. CLI Reference

```bash
parseltongue index [WORKSPACE] [--features F1,F2] [--all-features] [--package P] [--tests | --no-tests | --all-targets] [--cooldown-secs N] [--force] [--no-hints]
parseltongue reindex [WORKSPACE] [--features F1,F2] [--package P] [--tests | --no-tests | --all-targets] [--no-hints]
parseltongue config [--cooldown-secs N] [WORKSPACE]

parseltongue def <SYMBOL> [--file PATH] [--include-deps] [--limit N] [--hints] [WORKSPACE]
parseltongue callers <SYMBOL> [--file PATH] [--limit N] [--hints] [WORKSPACE]
parseltongue callees <SYMBOL> [--file PATH] [--internal-only] [--limit N] [--hints] [WORKSPACE]
parseltongue impls <TRAIT_OR_TYPE> [--file PATH] [--limit N] [--full] [--hints] [WORKSPACE]
parseltongue hazards <SYMBOL_OR_FILE> [--file PATH] [--kind try|drop|guard|vtable|slice|panic] [--limit N] [--full] [--hints] [WORKSPACE]
parseltongue cfg [SYMBOL_OR_FILE] [--file PATH] [--feature F] [--limit N] [--hints] [WORKSPACE]
parseltongue diag [FILE] [--severity error|warning|weak_warning|hint] [--include-inactive] [--limit N] [--hints] [WORKSPACE]
parseltongue refs <SYMBOL> [--file PATH] [--include-deps] [--limit N] [--hints] [WORKSPACE]
parseltongue outline <FILE> [--limit N] [--hints] [WORKSPACE]

parseltongue inspect <SYMBOL_OR_FILE> [--file PATH] [--sections CSV] [--limit N] [--max-bytes N] [--workspace-only | --include-deps] [--full] [--hints | --no-hints] [WORKSPACE]
parseltongue sql "<READ_ONLY_SELECT>" [--limit N] [--format json|tsv] [--hints | --no-hints] [WORKSPACE]
parseltongue schema [--json] [WORKSPACE]
parseltongue cbm <TOOL> [--flag value ...]
parseltongue sop [--install [--repo [DIR] | --global]]
```

`WORKSPACE` defaults to `.`. Exit codes: `0` ok · `1` unrecovered build/tool failure · `2` malformed CLI/SQL · `3` snapshot or workspace not found · `4` DB/IO error.

---

# Part 5. Workflows 01: fifteen programmer situations

> Source: `docs/v216/workflows01.md`. Copied in full. Only heading levels and links were changed.

### The use case we would pick

**When this Rust code fails halfway, what is left behind?**

Is a buffer still held? Is a file half written? May the order have gone through already? Can we safely try again?

Rust checks that memory is used safely. It does not check that a failed step is cleaned up correctly, or that a retry is safe. Tests often cover the path where everything works.

```mermaid
flowchart LR
A["Something starts:<br/>take, write or send"] --> B{"Did it work?"}
B -->|"yes"| C["Usually tested"]
B -->|"no, or don't know"| D["What is left behind?"]:::help
D --> E["Who still holds it?"]:::help
D --> F["What may be half done?"]:::help
D --> G["Is it safe to retry?"]:::help
classDef help fill:#ffe08a,stroke:#8a6100,color:#222
```

**How to read the diagrams:** yellow boxes are questions Parseltongue should help with. White boxes are the programmer's own work, or a job for another tool.

**None of these answers is a finished feature.** Today (v2.1.5) stores calls, `?` exits, drops and held locks. It does not store the order of steps or how error values change, and most yellow boxes need one of those. All 15 situations are made-up examples.

### All fifteen at a glance

**Fit** means how well the situation matches this one use case. It is our judgment, not a measurement.

| # | Kind of work | Situation | Fit |
|---:|---|---|---|
| 1 | System design | [Drawing a new storage service](#1-drawing-a-new-storage-service) | Low |
| 2 | System design | [Choosing what happens when the queue is full](#2-choosing-what-happens-when-the-queue-is-full) | Medium |
| 3 | Writing new code | [Writing a function that can fail halfway](#3-writing-a-function-that-can-fail-halfway) | **High** |
| 4 | Writing new code | [Adding a timeout](#4-adding-a-timeout) | **High** |
| 5 | Bug fixing | [An order was charged twice](#5-an-order-was-charged-twice) | **High** |
| 6 | Bug fixing | [The server slowly runs out of connections](#6-the-server-slowly-runs-out-of-connections) | **High** |
| 7 | Bug fixing | [The program is stuck](#7-the-program-is-stuck) | Medium |
| 8 | Bug fixing | [A crash in unsafe code](#8-a-crash-in-unsafe-code) | Low |
| 9 | Changing old code | [Making writes faster](#9-making-writes-faster) | **High** |
| 10 | Changing old code | [Moving slow work out of a lock](#10-moving-slow-work-out-of-a-lock) | Medium |
| 11 | Changing old code | [Upgrading a library](#11-upgrading-a-library) | Medium |
| 12 | Reviewing | [Approving a change you did not write](#12-approving-a-change-you-did-not-write) | **High** |
| 13 | Running it | [Something broke at 3 am](#13-something-broke-at-3-am) | Medium |
| 14 | Running it | [Shutting down cleanly](#14-shutting-down-cleanly) | **High** |
| 15 | Learning a codebase | [First week on a big project](#15-first-week-on-a-big-project) | Medium |

**The pattern:** 7 are a high fit, 6 medium and 2 low. The high ones come from writing, fixing, changing, reviewing and running code. So the use case is not one kind of work. It is one question that keeps returning in most of them.

### 1. Drawing a new storage service

*System design.* You are deciding what "saved" means before any code exists.

```mermaid
flowchart TD
A["Sketch the parts:<br/>network, queue, disk"] --> B{"What does 'saved' mean?"}
B -->|"in memory"| C["Fast, but a crash loses it"]
B -->|"on disk"| D["Slower, but survives a crash"]
C --> E["Write the promise down"]
D --> E
E --> F["Write the first Rust code"]
F --> G["Does the code keep the promise?"]:::help
classDef help fill:#ffe08a,stroke:#8a6100,color:#222
```

**Parseltongue's part:** Little until code exists. After that, it checks the code against the promise.

### 2. Choosing what happens when the queue is full

*System design.* Every queue fills up one day. Someone has to decide what happens then.

```mermaid
flowchart TD
A["Work arrives faster<br/>than the disk can write"] --> B["The queue is full"]
B --> C{"What now?"}
C -->|"wait"| D["Callers slow down"]
C -->|"refuse"| E["Caller gets an error"]
C -->|"drop it"| F["Work disappears"]
E --> G["Does every caller<br/>handle that error?"]:::help
F --> G
classDef help fill:#ffe08a,stroke:#8a6100,color:#222
```

**Parseltongue's part:** Lists the callers that ignore or hide the "full" error.

### 3. Writing a function that can fail halfway

*Writing new code.* The happy path is easy. The exits in the middle are not.

```mermaid
flowchart TD
A["Take a buffer"] --> B["Write to disk"]
B -->|"works"| C["Tell the caller"]
C --> D["Give the buffer back"]
B -->|"fails: ? returns early"| E["Function ends here"]
E --> F["Was the buffer given back?<br/>Was half the data written?"]:::help
classDef help fill:#ffe08a,stroke:#8a6100,color:#222
```

**Parseltongue's part:** Shows what is still held or half done at each early exit.

### 4. Adding a timeout

*Writing new code.* A timeout stops the waiting. It may not stop the work.

```mermaid
flowchart TD
A["Send order 42"] --> B["Wait 5 seconds"]
B -->|"reply arrives"| C["Done"]
B -->|"time is up"| D["We stop waiting"]
D --> E["The other side<br/>may still finish"]
D --> F["Can we send again?<br/>Can we reuse the buffer?"]:::help
E --> F
classDef help fill:#ffe08a,stroke:#8a6100,color:#222
```

**Parseltongue's part:** Shows what the code does next with the order and buffer, and says the remote result is unknown.

### 5. An order was charged twice

*Bug fixing.* Two different failures were turned into the same error.

```mermaid
flowchart TD
A["Customer charged twice"] --> B["Find the retry"]
B --> C["Why did it retry?<br/>The error said 'Busy'"]
C --> D{"What did 'Busy' mean?"}
D -->|"refused"| E["Safe to retry"]
D -->|"timed out"| F["May already be charged"]
E --> G["Find the line that made<br/>both look the same"]:::help
F --> G
classDef help fill:#ffe08a,stroke:#8a6100,color:#222
```

**Parseltongue's part:** Points at the line that threw away the difference.

### 6. The server slowly runs out of connections

*Bug fixing.* Something is taken and not given back, but only sometimes.

```mermaid
flowchart TD
A["Works for days"] --> B["No connections left"]
B --> C["Restart fixes it"]
C --> A
B --> D["List every place that<br/>takes a connection"]
D --> E["For each one: which exit<br/>does not give it back?"]:::help
E --> F["Fix that exit"]
classDef help fill:#ffe08a,stroke:#8a6100,color:#222
```

**Parseltongue's part:** Follows each exit from "taken" to "given back", and lists the ones it could not follow.

### 7. The program is stuck

*Bug fixing.* Nothing crashed. Everyone is waiting for someone else.

```mermaid
flowchart TD
A["All buffers are in use"] --> B["New work waits<br/>for a free buffer"]
B --> C["The cleanup step would<br/>free one"]
C --> D["But cleanup also<br/>needs a buffer"]
D --> B
D --> E["Show the circle"]:::help
classDef help fill:#ffe08a,stroke:#8a6100,color:#222
```

**Parseltongue's part:** Shows the waiting circle, if every step in it is visible in the code. A stack dump may be quicker.

### 8. A crash in unsafe code

*Bug fixing.* The crash is in one place. The mistake is often somewhere else.

```mermaid
flowchart TD
A["Crash with a bad pointer"] --> B["Run Miri or a sanitizer"]
B --> C["Find the bad memory use"]
C --> D["Which safe code<br/>can reach it?"]:::help
D --> E["What did that code<br/>promise to keep true?"]
E --> F["Fix the caller<br/>or the unsafe block"]
classDef help fill:#ffe08a,stroke:#8a6100,color:#222
```

**Parseltongue's part:** Finds the callers. Miri and sanitizers are better at finding the bad memory use.

### 9. Making writes faster

*Changing old code.* A small speed-up can quietly break an old promise.

```mermaid
flowchart TD
A["Writes are slow"] --> B["Skip the disk sync<br/>in fast mode"]
B --> C["Tests pass, twice as fast"]
C --> D["Power cut"]
D --> E["Lost an order we<br/>said was saved"]
B --> F["Which path says 'saved'<br/>without the sync?"]:::help
classDef help fill:#ffe08a,stroke:#8a6100,color:#222
```

**Parseltongue's part:** Shows the one path that skips the sync before replying.

### 10. Moving slow work out of a lock

*Changing old code.* The goal is to hold the lock for less time, without losing the work.

```mermaid
flowchart TD
A["Everyone waits<br/>for one lock"] --> B["Find slow work<br/>done while holding it"]:::help
B --> C["Move it after the unlock"]
C --> D["Is the call still there?<br/>Is the lock free now?"]:::help
D --> E{"Does the order<br/>still matter?"}
E -->|"yes"| F["A person decides"]
E -->|"no"| G["Merge"]
classDef help fill:#ffe08a,stroke:#8a6100,color:#222
```

**Parseltongue's part:** Checks that the call is still there and the lock is released. It cannot say whether order matters.

### 11. Upgrading a library

*Changing old code.* The code still compiles, but the library behaves differently when it fails.

```mermaid
flowchart TD
A["Bump the version"] --> B["It compiles"]
B --> C["Read the changelog"]
C --> D["Which of our functions<br/>use the changed parts?"]:::help
D --> E["Do we handle<br/>the new failure?"]:::help
E --> F["Test those places"]
classDef help fill:#ffe08a,stroke:#8a6100,color:#222
```

**Parseltongue's part:** Finds the calls and how each error is handled. The library's new behaviour must come from its docs.

### 12. Approving a change you did not write

*Reviewing.* The diff shows what changed. It does not show what the change can leave behind.

```mermaid
flowchart TD
A["An agent sends 300 lines"] --> B["Tests are green"]
B --> C{"Can I approve this?"}
C --> D["What is left behind<br/>if each step fails?"]:::help
D --> E["Clear: approve"]
D --> F["Broken: send back<br/>with the exact path"]
D --> G["Unknown: ask one question"]
classDef help fill:#ffe08a,stroke:#8a6100,color:#222
```

**Parseltongue's part:** Gives the reviewer the failure paths the change touches, including the unknown ones.

### 13. Something broke at 3 am

*Running it.* You need to know if it is safe to press the button.

```mermaid
flowchart TD
A["Alert: a job is stuck"] --> B["Read logs and metrics"]
B --> C{"Safe to restart<br/>or retry?"}
C --> D["What could be half done<br/>at this line?"]:::help
D --> E["Check the disk or<br/>the remote service"]
E --> F["Restart, retry or wait"]
classDef help fill:#ffe08a,stroke:#8a6100,color:#222
```

**Parseltongue's part:** Lists what may be half done at that line. Only logs and the real system can say what happened.

### 14. Shutting down cleanly

*Running it.* Stopping is also a workflow, and it is rarely tested.

```mermaid
flowchart TD
A["Stop signal"] --> B["Refuse new work"]
B --> C["Finish work<br/>already accepted"]
C --> D["Save and close files"]
D --> E["Exit"]
C --> F["Does any task end early<br/>and lose its work?"]:::help
D --> G["What if closing<br/>the file fails?"]:::help
classDef help fill:#ffe08a,stroke:#8a6100,color:#222
```

**Parseltongue's part:** Finds work that is dropped and close errors that are ignored.

### 15. First week on a big project

*Learning a codebase.* You want the big picture before you touch anything.

```mermaid
flowchart TD
A["Clone the project"] --> B["Which parts exist,<br/>and who calls whom?"]
B --> C["Pick one request"]
C --> D["Follow it from<br/>network to disk"]
D --> E["Where can it fail,<br/>and who cleans up?"]:::help
E --> F["Make a first small change"]
classDef help fill:#ffe08a,stroke:#8a6100,color:#222
```

**Parseltongue's part:** Other tools already draw the map. Parseltongue would add the failure points.

### Where to start: reviewing a change (number 12)

The question returns in many places, but **review is the best place to answer it first**:

- The code already exists, so there is something to check.
- The change is small, so the answer can be short.
- Someone must decide now: approve, send back or ask.
- AI agents write more of the code, so reviewers see more code they did not write.

Numbers 3, 4, 5, 6, 9 and 14 are the kinds of mistake that review should catch.

```text
MOCKUP
This change adds a timeout to send_order.

If the timeout fires
  order 42      may already be sent         the caller only sees "Busy"
  buffer        given back                  line 88
  retry         happens in place_order      line 41, can send it twice

Not checked     what the payment service did
Ask the author  should a timeout have its own error?
```

### When we should not use Parseltongue

- **The function is short.** Read it.
- **You need the bad memory access.** Use Miri or a sanitizer.
- **You need to know what really happened.** Use logs and check the real system.
- **You only want a map of the modules.** Several tools already draw one.

### How we would know we are wrong

Take a few real Rust bugs from this list and write the "left behind" answer by hand. Give the same change to a good AI agent with and without that answer. If it finds the same problems by reading the code, this is not our use case.

### Sources

- [candidates.md](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/v216/candidates.md): retries after a partial write, dropped work and stuck systems
- [v01](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/v216/candidates-data-variant-v01.md) and [v02](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/v216/candidates-data-variant-v02.md): "ownership after failure", "the line that forgets", "order checker" and "can it still make progress?"
- [Architecture tools survey](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/v216/agent-3-architecture-graphs.md): tools that already draw Rust maps

---

# Part 6. Candidates v02

> Source: `docs/v216/candidates-data-variant-v02.md`. Copied in full. Only heading levels and links were changed.

[v01](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/v216/candidates-data-variant-v01.md) listed 16 visions as if they were 16 products. They are steps in one job: **changing a Rust system without breaking a promise it already makes.** This version walks through that job once, then rates each vision at the step where it helps.

**What is real:** "Today" means v2.1.5. Every screen marked *mockup* is a proposal. The scores are our judgment in the style of Shreyas Doshi. He did not rate them, and they are not measurements.

### The whole job on one page

```mermaid
flowchart LR
    M["1 Map<br/>What is here?"] --> P["2 Promise<br/>What must stay true?"]
    P --> E["3 Edit<br/>What does this touch?"]
    E --> C["4 Check<br/>Which path breaks it?"]
    C -->|"a path breaks it"| E
    C --> R["5 Review<br/>Can someone else decide?"]
    R --> O["6 Run<br/>What really happened?"]
    O --> L["7 Learn<br/>Never again"]
    L -->|"new promise"| P
```

One promise goes through all seven steps. If a step loses it, the next person has to work it out again.

Three parties share the work:

| Who | Does what |
|---|---|
| **Programmer or reviewer** | Decides which promises matter and whether to accept the change |
| **AI agent** | Edits code, runs Parseltongue and explains the answer |
| **Parseltongue** | Answers fixed questions from compiler facts, and says "unknown" when it has none |

### One change, start to finish

A broker stores orders. A customer sends order 42. The promise is: **reply "saved" only after the order is on disk.** An agent is asked to make writes faster, and adds this:

```rust
log.write_all(order)?;
if !fast {
    log.sync_all()?;
}
reply(client, "saved")
```

This is a small teaching example. In a real broker, the write and the reply may be several functions or crates apart, and that is where a tool could help.

| Step | The person asks | What Parseltongue should answer | Today |
|---|---|---|---|
| **1. Map** | Where does "saved" get sent? | The callers of `reply`, grouped by crate, module and function | Callers yes, grouped map no |
| **2. Promise** | What must stay true? | A draft rule for a person to approve: `sync_all` before `reply` | No |
| **3. Edit** | What does this change touch? | Callers and error exits of the changed function, in each build | Partly, with several queries |
| **4. Check** | Which path breaks the promise? | When `fast` is true, `reply` runs without `sync_all` | No. Both versions list the same calls |
| **5. Review** | Can I approve this without asking the author? | One card with the broken path, what is unknown and who acts next | No |
| **6. Run** | Did the disk really keep it? | Only what a recorded run showed, matched to that exact binary | No |
| **7. Learn** | How do we stop this returning? | The approved rule, checked on every later change | No |

The reviewer would get a card like this:

```text
MOCKUP
Promise      "saved" only after sync_all, for the same order
Result       BROKEN on 1 path
Path         write_all -> fast is true -> reply
Checked      1 of 2 places that send "saved"
Not checked  retry_reply: called through a trait we could not resolve
Applies to   this commit, default features, x86_64 Linux
Unknown      whether the disk keeps data after sync_all returns
Next         author: remove the fast path, or ask the owner to change the promise
```

#### Three ways a simple check gets fooled

| What goes wrong | Example | What the check must do |
|---|---|---|
| **Wrong order** | `sync_all` ran for order 41, then order 42 got "saved" | Follow the same order from write to reply, or say "unknown" |
| **Another way out** | The normal path is correct, but a retry helper also sends "saved" | List every place that sends "saved", then check each one |
| **Nothing was checked** | The check timed out or skipped a crate, so it found 0 problems | Say "not checked". Never show it as a pass |

So each promise needs one of four answers: **holds in the code checked, broken, unknown or not checked.** Each answer belongs to one commit and one build. If either changes, the check runs again.

The agent may propose a promise, but only a person can approve or change it. Otherwise the agent could pass by weakening the rule.

**Some things need a real run.** Writing the order, sending the reply and the client receiving it are three separate facts, and source code proves none of them happened. A server that never replies also satisfies "never reply early". That gap is listed below as "Can it still make progress?".

### Stand on one line and look around

"Bidirectional" became confusing because there are more than two directions. This way of looking keeps them together. Pick the line that matters, here `reply(client, "saved")`, and ask six questions:

| Look | Question | Answer for this line |
|---|---|---|
| **Before** | What had to be true to get here? | This order was synced |
| **After** | What is still unfinished? | The client may never receive the reply |
| **Beside** | Who else can affect it? | A retry helper, or other work using the same buffers |
| **Beneath** | Which build put this line here? | Default features, x86_64 Linux |
| **Above** | Which part of the design owns it? | The broker's reply module, not the disk module |
| **Later** | What would make this answer out of date? | A new caller, a new feature or a changed `sync_all` wrapper |

The same questions work at every zoom level. For a crate, "before" means what it depends on and "beside" means what shares its resources. **Order 42 must stay order 42 at every level**, so a reader can go from "can we tell the customer yes?" down to one `sync_all` and back.

A command needs only four choices, plus one question about proof:

1. **Which version?** This commit, or before and after an edit.
2. **Start where?** A line, a function, a crate or everything that changed.
3. **Follow what?** Calls, owners, order or build choices.
4. **Show it how?** Text, JSON or a picture.
5. **What allows this step to happen?** The evidence, and what is missing.

### Eight questions systems programmers keep asking

LR-0012 sorted 78 Kafka, Linux and Iggy diagrams by their main question. Eight diagrams did not fit. The counts are a judgment about one family of systems, not a measurement of all Rust code. The Rust examples and the last column are ours.

| Question | Diagrams | How it goes wrong in Rust | Vision that answers it |
|---|---:|---|---|
| **How far has this got?** | 14 | `written` and `saved` are both `u64`, so one is passed as the other | Order checker |
| **Is this still current?** | 11 | A slot index is reused, and an old reply lands on the new request | Is this answer still current? |
| **What is it waiting for, and what wakes it?** | 10 | A task waits, but the code that would wake it returned early | Can it still make progress? |
| **What happens when it is full?** | 10 | `try_send` fails and the error is ignored, so the message disappears | Can it still make progress?, Memory and capacity map |
| **Who goes next?** | 8 | A `biased` `select!` keeps choosing its first branch and starves the rest | None yet |
| **Where are the bytes, and can they move?** | 6 | A small view keeps a large buffer alive | Memory and capacity map, Machine facts |
| **Has the device finished?** | 6 | A timeout returns, and the buffer is reused while the device still writes to it | Ownership after failure |
| **Who may change this?** | 5 | Safe Rust answers much of this. `unsafe`, locks and shared state need more | Unsafe boundary map, Lock map |

**"Is it saved?" and "can I reuse the buffer?" need separate answers.** A timeout can leave both unknown. A finished transfer can make the buffer safe to reuse while the save is still unknown.

This also gives a rule for what to show. Show a fact if getting it wrong could **lose data, break safety, get the program stuck, or make it much slower.** Leave everything else one zoom level down.

### The visions, rated by step

Value is out of 100 and ignores build cost. **L** (leverage) deserves our best work, **N** (neutral) a solid job, and **O** (overhead) as little as possible.

| Step | Vision | Two-line description | Value | v01 | LNO | Status |
|---|---|---|---:|---:|:---:|---|
| 1 Map | **Architecture at every zoom** | Shows the system from workspace to crate, function and single step.<br>You approve rules at any level, and each build is checked against them. | 87 | 87 | L | Partly. Direct-call rules work through hand-written SQL |
| 1 Map | **Build truth map** | Shows what code exists for each feature, target and build role.<br>Example: the `simulate` build skips the register write. | 82 | 82 | L | Partly. No target-triple option |
| 1 Map | **Trait and generic resolver** | Shows which concrete code runs behind a trait, generic or macro.<br>Example: which driver a `dyn Device` call can reach. | 70 | 70 | N | Partly |
| 1 Map | **Rust LSP for agents** | Gives agents fast lookups for callers, types and references.<br>Each answer says which build and tool it came from. | 67 | 67 | N | Yes. This is the product now |
| 1 Map | **Visual zoom map** | Opens a clickable map from workspace down to a line.<br>Uses the same facts as the CLI. | 55 | 55 | N | No |
| 2 Promise | **Unsafe boundary map** | Shows which safe code reaches `unsafe`, FFI or registers.<br>Lists the promise each caller must keep. | 86 | 86 | L | No. `unsafe` blocks are not recorded |
| 2 Promise | **Machine facts** | Records what the hardware requires of a buffer or address.<br>Example: a valid Rust slice sits in flash, which the device cannot read. | 72 | new | N | No. A person must supply the facts |
| 3 Edit | **Do two safe edits break together?** | Checks the combined result of edits that each pass alone.<br>Example: a smaller buffer pool plus a larger batch stops the worker. | 78 | new | N | No |
| 4 Check | **Ownership after failure** | Shows who still holds a buffer, lock or permit after an error or timeout.<br>Example: closing a file fails and can be retried, but the code logs the error and drops the writer. | 94 | 91 | L | Partly. Lists `?` exits and drops, but does not connect them |
| 4 Check | **Order checker** | Shows what must happen before what, on every path.<br>Example: no path replies "saved" before `sync_all` for the same order. | 90 | 93 | L | No. Branch order is not stored |
| 4 Check | **Why does this line run?** | Follows conditions and values back from a write or call.<br>Example: an old reply marks a new request as done. | 89 | 89 | L | No. Conditions and values are not stored |
| 4 Check | **Can it still make progress?** | Finds the code that frees a buffer or permit, and asks if it can run when none are left.<br>Example: "if the pool is empty, return" sits above the only code that refills it. | 85 | new | L | No |
| 4 Check | **Lock, drop and panic map** | Shows what runs while a lock is held, plus hidden drops and panic exits.<br>Example: a slow call made while holding a mutex. | 79 | 79 | L | Mostly. `hazards` looks one call deep |
| 4 Check | **Memory and capacity map** | Shows what keeps memory alive.<br>Example: an 8-byte view keeps a 4 MiB frame alive. | 68 | 71 | N | No |
| 5 Review | **Change reviewer** | Compares the code before and after an edit.<br>Shows the first broken path, and which earlier answers still hold. | 91 | 84 | L | Partly. You compare two indexes yourself |
| 5 Review | **Handoff card** | Lets a new person or agent continue without the old chat.<br>States what is known, what is missing and who acts next. | 80 | new | L | No |
| 5 Review | **Smallest useful test** | Suggests one input or event order that separates two explanations.<br>Example: hold an old event through 256 updates. | 73 | 73 | N | No |
| 6 Run | **Planned versus observed** | Matches a test run or trace to the exact binary and code path.<br>Shows which possible paths have never run. | 74 | 74 | N | No |
| 6 Run | **Hidden cost map** | Points at tracing, thread handoffs and queued data on a hot path.<br>A measurement on the real machine decides whether they matter. | 62 | new | N | No |
| 7 Learn | **Incident becomes a rule** | Turns a fixed bug into a promise that every later change is checked against.<br>Example: "cleanup is done" needs proof that the file was deleted. | 81 | new | L | No |
| None | **Code graph for every language** | Extends Parseltongue beyond Rust.<br>Competes on general code maps. | 15 | 15 | O | No |
| None | **New verified language** | Builds Wandlore's language inside Parseltongue.<br>Programmers rewrite code to get stronger guarantees. | 10 | 10 | O | No |

#### More visions, from reading all of Wandlore

These add to the table above, whose scores have not changed. None of these is a finished feature today.

| Step | Vision | Two-line description | Value | LNO | What it starts from |
|---|---|---|---:|:---:|---|
| 2 Promise | **Promise line for every public function** | Shows what is true when it returns, what it can wait for and how it can stop.<br>Each part is checked, or marked unknown. | 88 | L | Partly stored: `?` exits, locks and some panics |
| 2 Promise | **Rules hiding in comments** | Turns comments, asserts and `SAFETY` notes into draft promises.<br>Example: "only one append at a time" becomes a rule a person can approve. | 84 | L | Source text, then a person |
| 3 Edit | **What if?** | Answers "what would break if this changed?" before the edit.<br>Example: replay and live writes start sharing one buffer pool. | 64 | N | The combined-edit check |
| 3 Edit | **Enough, go edit** | Tells the agent when more queries will not change its next step.<br>If reading the source already answers the question, it stays quiet. | 71 | N | Our own trials, where agents sometimes kept querying instead of editing |
| 4 Check | **Every way this can lose data** | Asks one question and lists every path, including the ones it could not follow.<br>It joins the order, ownership and failure checks in one answer. | 88 | L | Those three checks |
| 4 Check | **The line that forgets** | Finds where two different situations become the same value.<br>Example: `map_err(\|_\| Busy)` hides whether the write was refused or may have happened. | 83 | L | New compiler facts about values |
| 4 Check | **Is this answer still current?** | Finds a check that can go out of date before it is used.<br>Example: scan a folder, then delete it after its contents changed. | 80 | L | New order and value facts |
| 4 Check | **What we looked for and did not find** | Records where it searched before saying "no other path exists".<br>A new path or an unread crate cancels the old answer. | 79 | L | Index coverage |
| 4 Check | **Slow work in the wrong place** | Finds blocking disk or CPU work on a thread that serves requests.<br>Example: `std::fs` called inside an async handler. | 72 | N | Stored calls, plus a list of blocking functions |
| 5 Review | **New reach alert** | Shows when an edit lets code reach the disk, network or FFI for the first time.<br>Example: a parser that can now open files. | 77 | L | Stored calls, before and after |
| 5 Review | **Assumption list** | Prints what the answer relies on but did not check.<br>Example: the disk is honest, and a C library keeps its contract. | 75 | N | Unresolved calls, plus a person |
| 7 Learn | **Break it on purpose** | Plants a known mistake to prove that a rule still catches it.<br>It must fail for the expected reason, not by accident. | 76 | N | Saved rules |

**The two I like most are the promise line and the rules hiding in comments.** The biggest risk in this plan is that nobody will write promises. Many teams have already written some, in places no tool checks. Parseltongue could collect them, and a person would only have to say yes, no or change it.

A promise line could look like this:

```text
MOCKUP
save_order(log, order) -> Result<(), SaveError>

True on Ok        order written, then sync_all returned Ok     checked
On Err            the order may or may not be on disk          checked
Can wait for      the log mutex, the disk                      checked
Can stop at       expect("poisoned"), line 31                  checked
After a crash     unknown if it stopped before Ok              assumed
Not known         how long sync_all can take                   unknown
```

A reader should understand it in about ten seconds. If it needs a manual, it has failed.

#### The promise also says what may change

A rule that freezes everything will be ignored. A useful promise has four parts:

| Part | Example |
|---|---|
| **Must never change** | "saved" only after `sync_all`, for the same order |
| **Free to change** | Batch size, thread count, memory layout |
| **Within a limit** | At most 64 MiB of waiting orders |
| **Allowed outcomes** | "saved", "not saved" or "don't know" |

"Don't know" matters. If the save times out, "not saved" may be false, and a client that trusts it may send the order twice.

#### What each vision needs

| Needs | Visions |
|---|---|
| **Mostly facts we store today** | Rust LSP for agents, architecture rules for direct calls, visual zoom map, lock map, a first change report |
| **New facts from the compiler** | Order checker, ownership after failure, why does this line run, can it still make progress, unsafe boundary map |
| **Facts a person must supply** | The promises themselves, machine facts, the shared limit in "Do two safe edits break together?" |
| **Evidence from a real run** | Planned versus observed, hidden cost map |

#### Why some scores moved

- **Change reviewer, 84 to 91.** Wandlore's own plan starts with a read-only report on real Rust changes (LR-0008). It is also the one screen where the other checks become a decision.
- **Ownership after failure, 91 to 94.** It applies widely. The Wandlore census found types named like guards, permits and tickets in 90 of 103 Rust code graphs (LR-0015).
- **Order checker, 93 to 90.** The same census found `sync_all` or `fsync` calls in only 13 of 103. The disk example is serious but narrow, so the checker must handle any "A before B" rule.
- **Memory and capacity map, 71 to 68.** Its "what if the queue is full?" half moved to "Can it still make progress?".

The census matched names, not resolved types, so treat those counts as rough.

### What to build, in order

| Order | Build | What it proves | Needs |
|---:|---|---|---|
| 1 | **A before-and-after report** for one Rust change | Whether a reviewer decides better with it | Mostly facts we already store |
| 2 | **One rule, "A before B"**, inside that report | That we can find the broken path | Branch order from the compiler |
| 3 | **Who still holds it, and can it be freed?** | The same method works for buffers, locks and permits | Build 2, plus drops and releases joined to paths |
| 4 | **Saved rules** that run on every change | The promise survives after its author leaves | Builds 1 and 2 |
| 5 | **Matching test runs** to the exact binary | Which paths have really run | A recorder and a build identity |

Start with the report because it is useful without new compiler work, and every later check needs somewhere to show its answer.

**Where the added visions fit.** They extend these builds, so the order stays the same.

| Build | Add to it |
|---:|---|
| 1 | New reach alert, assumption list, and what we looked for and did not find |
| 2 | Rules hiding in comments, as the source of the first draft rules |
| 3 | Promise line, the line that forgets, and every way this can lose data |
| 4 | Break it on purpose, so a saved rule cannot quietly stop working |
| 5 | Two lists: what ran but was not on the map, and what is on the map but never ran |

**A real case to try first:** [Apache Iggy #5382](https://github.com/apache/iggy/issues/5382). The issue shows cleanup counting a file as removed while it is still on disk, and never retrying. We read the issue but did not reproduce it. The question for our report is: *can this code say "cleaned up" while the file is still there?*

**A small test set for build 3.** Take one writer whose close can fail and be retried. The check should accept a retry. It should flag code that drops the writer after a failed close, and code that writes again after a successful one.

**Stop rule.** Give the same agent the same changes in three setups:

1. Its normal tools
2. The same tools plus the report
3. The report plus the exact broken path

Include correct changes, to catch false alarms, and changes where the right answer is "unknown". Count wrong approvals, false alarms and time to a decision. If setup 2 is no better than setup 1, do not build the "A before B" rule. Nobody has run this trial yet.

**Three small tests that need no new code.** Make the cards by hand and try them on people and agents:

- **Ten seconds:** show one promise line. Ask what the function changes, what can go wrong and what survives a crash.
- **Five minutes:** show the map to an engineer who is new to the project. Ask them to explain where work waits, where it fills up and where it fails.
- **Fresh start:** give a new agent only the patch and the card, without the old chat. Count what it has to find out again.

Compare each card with a plain checklist. If the checklist works as well, use the checklist.

### Where Parseltongue ends and Wandlore begins

| Parseltongue | Wandlore |
|---|---|
| Works on existing Rust | Asks people to write in a new language |
| Reads facts from the Rust compiler | Makes the program itself a graph |
| Drafts promises, and a person approves them | Requires promises before code |
| Says what the code can do | Also aims to control the build, the machine and recovery |

The Wandlore documents disagree on which should come first. One critique prefers a tiny language because Rust code often does not say what was promised (Critique 21). It also says to choose the Rust checker if the language does not make reviewers faster. **We choose the Rust checker**, and accept that weakness: every check depends on people approving the promises.

### What would change this plan

- **The Check scores fall** if agents find the same bugs by reading the source.
- **The "A before B" rule fails** if people will not approve or maintain promises, even from a draft.
- **"Can it still make progress?" falls** if real cases are rare. Its example comes from a small model, where the early return stalled 83 of 128 setups and collecting first stalled none (Critique 16). That is not a failure rate for real software.

- **The added visions fall** if a promise line is no clearer than a good comment, or if draft rules from comments are mostly wrong or out of date.
- **Parseltongue has to earn each query.** In our own small repair trials, ordinary search was enough for some fixes. The clearest help came from listing trait implementations. That does not yet show an overall win.

### Sources

The labels below refer to the Wandlore archive, which is not in this repository.

- **LR-0008:** first users and the review workflow, section 6
- **LR-0015:** Rust pattern census, rows D1.07 and D6.03
- **Critique 16:** the page-pool model
- **Critique 21:** the three possible products
- **Critiques 02, 03 and 04:** the wrong order, the retry helper and the check that never ran
- **Critique 10 and LR-0021:** the failed close and its test cases
- **Critique 11:** the three-setup trial
- The handoff card comes from Critique 20, machine facts from Critique 22, hidden costs from Critique 23, and combined edits from Critique 17 and the simulations
- Earlier Parseltongue evidence is in [candidates.md](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/v216/candidates.md)
- **LR-0012:** the eight questions (OQ-184 to 192), the four choices and the proof question (OQ-152 and its notes), promise lines and the ten-second test (OQ-279 to 281), rules in comments (OQ-234), what may change (DEC-45), saved versus reusable (OQ-171), "don't know" (OQ-165), searches that found nothing (OQ-168), planted mistakes (OQ-163) and the five-minute test (OQ-220)
- "Stand on one line", "The line that forgets" and "Enough, go edit" are our own combinations of these notes and our trials. Nobody has tested them

---

# Part 7. Candidates v01

> Source: `docs/v216/candidates-data-variant-v01.md`. Copied in full. Only heading levels and links were changed.

Each row is one possible vision for Parseltongue. Several overlap, and the last two are included as contrasts.

**These scores are our judgment in the style of Shreyas Doshi. He did not rate them, and they are not measurements.** The score answers one question: how valuable would this be to someone writing or reviewing Rust systems code, such as drivers, storage, runtimes and `no_std` firmware?

- **Value** is out of 100. It ignores build cost, so read it alongside the last column.
- **LNO** is Doshi's effort label. **L** (leverage) deserves our best work, **N** (neutral) deserves a solid job, and **O** (overhead) deserves as little as possible.
- **Today** describes v2.1.5.

| # | Vision | Two-line description | Value | LNO | Why this score | Today |
|---:|---|---|---:|:---:|---|---|
| 1 | **Order checker** | Shows what must happen before what, on every path.<br>Example: no path replies "saved" before `sync_all`. | 93 | L | Rust's types rarely enforce this order, and a mistake can lose data. | No. Branch order is not stored. |
| 2 | **Ownership after failure** | Shows who still holds a buffer, lock or request after an error, timeout or cancellation.<br>Example: a future is dropped while a device can still write to its buffer. | 91 | L | The borrow checker cannot see what a device or the kernel still holds. | Partly. Lists `?` exits and drops, but does not connect them. |
| 3 | **Why does this line run?** | Follows conditions and values back from a write or call.<br>Example: an old reply marks a new request as done. | 89 | L | [Tokio #8331](https://github.com/tokio-rs/tokio/pull/8331) and [Servo #42481](https://github.com/servo/servo/pull/42481) both fixed stale-event bugs of this kind. | No. Conditions and values are not stored. |
| 4 | **Architecture rules at every zoom** | You declare rules for crates, modules, functions and steps.<br>Parseltongue checks each build and shows the line that breaks a rule. | 87 | L | It gives rows 1, 2 and 5 one home. Crate and module rules alone would score about 60, because similar tools exist. | Partly. Direct-call rules work through hand-written SQL. |
| 5 | **Unsafe boundary map** | Shows which safe functions reach `unsafe` code, FFI or device registers.<br>Lists the promise each caller must keep. | 86 | L | Reviewers must check these promises by hand, and systems code has many of them. | No. `unsafe` blocks are not recorded. |
| 6 | **Change reviewer** | Compares the code before and after an edit.<br>Reports which promise changed, and says "unknown" when evidence is missing. | 84 | L | In our fixture, tests still passed after the audit call was deleted. | Partly. You compare two indexes yourself. |
| 7 | **Build truth map** | Shows what code exists for each feature, target and build role.<br>Example: the `simulate` build silently skips the register write. | 82 | L | `no_std` and driver code changes heavily between builds, so other answers depend on this one. | Partly. Tracks features and Cargo targets, but has no target-triple option. |
| 8 | **Lock, drop and panic map** | Shows what runs while a lock is held, plus hidden drops and panic exits.<br>Example: a slow call made while holding a mutex. | 79 | L | Hidden work causes stalls and deadlocks, and the compiler already knows where drops happen. | Mostly. `hazards` covers it one call deep. |
| 9 | **Planned versus observed** | Matches a test run or trace to the exact binary and code path.<br>Shows which possible paths have never run. | 74 | N | It covers what static analysis cannot know, but matching runs to binaries is hard. | No. |
| 10 | **Smallest useful test** | Suggests one input or event order that separates two explanations.<br>Example: hold an old event through 256 updates. | 73 | N | It turns an analysis into proof, but depends on row 3. | No. |
| 11 | **Memory and capacity map** | Shows what keeps memory alive and what happens when a queue is full.<br>Example: an 8-byte view keeps a 4 MiB frame alive. | 71 | N | It matters for bounded-memory systems, but exact sizes need runtime evidence. | No. |
| 12 | **Trait and generic resolver** | Shows which concrete code runs behind a trait, generic or macro.<br>Example: which driver a `dyn Device` call can reach. | 70 | N | It makes the other answers more complete, but rarely settles a decision alone. | Partly. Lists impls and vtable sites. |
| 13 | **Rust LSP for agents** | Gives agents fast lookups for callers, callees, types and references.<br>Each answer says which build and tool it came from. | 67 | N | Every other row needs it, but lookup alone is hard to tell apart from other tools. | Yes. This is the product now. |
| 14 | **Visual zoom map** | Opens a clickable map from workspace to crate, function and line.<br>Uses the same facts as the CLI. | 55 | N | It helps people learn a codebase, but a picture does not catch a bug. | No. |
| 15 | **Code graph for every language** | Extends Parseltongue beyond Rust.<br>Competes on search and general code maps. | 15 | O | It gives up the Rust compiler advantage, and Codebase Memory already does this. | No. |
| 16 | **New verified language** | Builds Wandlore's language and compiler inside Parseltongue.<br>Programmers rewrite code to get stronger guarantees. | 10 | O | The idea may be valuable, but it does not help existing Rust code. | No. |

### What the table suggests

Use **row 4 as the product** and **row 1 as the first rule that proves it**. Rows 7 and 13 are the foundation.

Rows 1 to 3 all need the same missing data: branch order, conditions and the values that flow through them. Collecting it once would serve all three.

### What could change these scores

- **Rows 1 to 3 fall** if agents with ordinary source access find these bugs just as reliably.
- **Row 4 falls** if maintainers will not write or approve rules, even with a generated draft.
- **Row 5 is the least researched.** It comes from general Rust systems practice, not from a trial in our reports.

Supporting evidence is in [candidates.md](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/v216/candidates.md).

---

# Part 8. Candidates: research and experiments

> Source: `docs/v216/candidates.md`. Copied in full. Only heading levels and links were changed. Images are linked, so a text-only reader sees just their descriptions.

[Servo workflows](#how-would-a-servo-programmer-use-this) · [Code graph command survey](#code-graph-command-survey) · [Five Rust decisions](#five-rust-decisions-in-pictures) · [Proposed priorities](#which-changes-earn-a-place-in-v216)

### Five Rust decisions in pictures

**What can I safely do next?** A Rust programmer may need to retry a write, reuse a buffer or trust a success response. The five Wandlore reviews suggest giving the programmer one path through the current build, the specific value on that path and a way to challenge the answer.

The diagrams below combine the [review prompt](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/v216/wandlore-rust-review-prompt.md), five independent reviews of 50 files and follow-up Rust experiments. The experiments ran separately from Parseltongue. The proposed `inspect` experience would put their evidence together.

~~~text
                  parseltongue inspect <function>
                                |
                     Which saved build?
                                |
            +-------------------+-------------------+
            |                   |                   |
      Cargo + rustc       rust-analyzer       optional test run
      calls, branches     names, spans        artifact, event,
      and operands        and references      input and result
            |                   |                   |
            +-------------------+-------------------+
                                |
                   one queryable DuckDB graph
                 /              |              \
        where a value     which branches    what a matching
        came from         let it through    run observed
                 \              |              /
                  +-------------+-------------+
                                |
                  one short answer with lines
                  one limit and one next check
~~~

v2.1.5 already stores compiler calls, selected MIR hazards, symbols, references and build metadata. The proposed additions include field-level value flow, branch outcomes, matched calls and returns, and optional observations tied to a particular artifact. The programmer starts with the same command throughout.

#### Agent 0 — Where did my rejected batch go?

~~~text
 pending [7,8] --mem::take--> batch [7,8]   pending []
                                  |
                            offer rejected
                             /          \
            restore pending              move to quarantine
                  |                              |
           return Rejected                return Rejected
                  |                              |
         next offer [7,8]                  next offer []
~~~

We ran both functions with a sink that rejected the first offer and accepted the second. Their v2.1.5 rows had the same six direct call targets and the same kinds and counts of try, drop and cleanup edges. **The destination field decided whether retry found the records.** Show the move on the error path and the field the next attempt reads. Only the caller's policy can tell us whether quarantine was intended. [Agent 0 · Rust idioms and intent, 19 files](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/v216/agent-0-rust-idioms.md)

#### Agent 1 — Did the right operation finish?

~~~text
  Pending request  (slot 1, generation 1)
  Late completion  (slot 1, generation 0)
                         |
                 same slot? yes
                   /          \
          slot_only            checked
              |                    |
              |            same generation? no
              v                    v
       publish ready          skip publish
       WRONG REQUEST

  After 256 reuses of an 8-bit counter:
  old (1,0) == current (1,0)  -->  even both checks pass
~~~

Both functions call the same helper. Follow both operands of each comparison through the branch to the write. The counterexample asks how long a late completion can survive. For DMA, ask separately when the device stops accessing the buffer. [Agent 1 · Memory and control, LR-0012 and LR-0012A](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/v216/agent-1-memory-control.md)

#### Agent 2 — Did we write what we returned?

~~~text
  send([42]) --> 42 <= 100 --> 42 << 2 = 168
                                   |
             +---------------------+---------------------+
             |                     |                     |
          default               simulate           changed operand
          write 168             skip write         write 168 ^ 1
             |                     |                     |
          Some(168)             Some(168)             Some(168)
             |                     |                     |
  host       168                unchanged                169
~~~

The same assertion on the return value passes in all three cases. Inspect the actual write argument, the feature selection and the observer. A device response remains an independent question. Coverage also needs identities. In Agent 2's SQL control, duplicating line 8 concealed missing line 13 while the reported count stayed eight. [Agent 2 · Compiler and build trust, 13 files](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/v216/agent-2-compiler-trust.md)

#### Agent 3 — Can the system still make progress?

~~~text
  Five pages. Submit up to three per turn. Ready two turns later.

  turn 1       turn 2       turn 3                 turn 4
  3 in use --> 5 in use --> 3 ready                5 ready
                            pool full? yes ------> pool full? yes --+
                            return                 return           |
                                                   ^                |
                                                   +----------------+
                                only collector keeps getting skipped

  Change the order on turn 3:
  collect 3 ready pages --> 3 free --> submit 3 --> work continues
~~~

We ran a deterministic Rust model for 12 turns with continuous demand. Checking capacity first collected **0** pages. Collecting first reclaimed **25**. Reducing the delay to one turn restored progress even with the original order. The next reviewer needs the assumptions, particularly whether another collector can run. This model measures a schedule, never production throughput. [Agent 3 · Developer journeys and handoff, 10 files](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/v216/agent-3-developer-journeys.md)

#### Agent 4 — Can I retry the whole write?

~~~text
                 write_all("ABCD")
                   /            \
            accepted ""       accepted "AB"
                   |                |
               TimedOut         TimedOut
                   |                |
           retry "ABCD"        retry "ABCD"
                   |                |
                "ABCD"           "ABABCD"
                                  ^^ duplicate prefix
~~~

The caller sees the same error after different amounts of progress. Show where that distinction disappeared. For an asynchronous write, the worker could still finish after timeout. A reviewer needs to know which attempt owns the buffer, which byte ranges the sink confirmed and who can reconcile an uncertain result. [Agent 4 · Runtime and failure paths, 6 files](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/v216/agent-4-runtime-failures.md)

#### Where the reviews disagree

Agent 0 wants to know whether copying a small view would release a large frame. Agent 1 would defer memory accounting until observations are available. We tested the question with two eight-byte ranges backed by `Arc<Vec<u8>>`. Weak references let us check which payloads lost their last strong owner after the views were dropped.

~~~text
  visible       backing payloads                 released on drop

   8 + 8  ----> [ one 4 MiB frame ]                   4 MiB
   8 + 8  ----> [ one 4 MiB frame ] <--- reader       0 MiB
   8 + 8  ----> [ 4 MiB ] [ 4 MiB ]                   8 MiB
~~~

All three exposed 16 bytes. These are payload lengths in a controlled model. Allocator overhead and process RSS were outside the measurement. Show which view can retain which owner first. Quote releasable bytes only with a consistent checkpoint and evidence about other owners.

#### Which candidates should go first?

| Priority | Candidate and decision | What would disprove its value |
| --- | --- | --- |
| First | Pin the selected build and freshness. Let `inspect` explain one branch, the value it guards and one write across a direct call. Start with the register and reused-slot examples. | Reviewers using the same source spans and v2.1.5 answer unfamiliar variants just as accurately and quickly. |
| Next | Follow what survives `?`, rejection and cancellation. Connect the exact field, writer or handle to its next use. Show where the path becomes unknown. | The answer treats an intentional quarantine as data loss, or a dropped handle as confirmed cancellation. |
| Next experiment | Attach one controlled run and its missing checks. Let another reviewer replay the counterexample without chat. Compare expected site identities against observed identities. | A duplicated site hides an omission, or a different executable at the same path inherits the previous result. |
| Later | Explain shared memory, wake-ups and progress using explicit assumptions about owners, capacity and scheduling. | A second reader or collector changes the outcome and the answer stays the same. |

Keep the Rust source authoritative. Defer a general simulator, permanent tracing, automatic edit comparisons and separate commands for every view. The candidate to test first is a short explanation assembled by hand. A second reviewer should predict the result of changing one condition before running the test.

### What lets this write happen?

**Start with `parseltongue inspect <function>`. Let a Rust systems programmer follow one value to a write, see which checks let it through and find a case where those checks fall short.** An agent should be able to explain the current build in a few lines. A reviewer should be able to challenge each line using the underlying DuckDB rows.

#### Can an old completion mark a new request ready?

A driver reuses numbered slots. Each use gets a generation number. A late completion arrives for slot 1, generation 0. The pending request is slot 1, generation 1. Can that completion set the pending request's flag?

Here is the proposed first answer to `inspect slot_only` in a small Rust example.

~~~text
Yes, if the caller supplies that old completion.  default:completion:lib
src/lib.rs:11    slot 1 == 1 passes. Generation is ignored.
src/lib.rs:12    publish receives the pending flag.
src/driver.rs:2  *ready becomes true.
Next check       Can the caller deliver a completion after slot reuse?
~~~

**Measured on v2.1.5.** In a disposable `#![no_std]` library, `callers publish` found both caller sites. Each has one direct edge to the same helper in another file. We read the field comparisons and branch destinations in rustc MIR separately. The helper does one thing, `*ready = true`. A host harness initialized each flag to false, called each function on all 16 ordered pairs of tickets with both fields in {0, 1}, then checked the flag against equality of both fields.

| Function and condition for calling `publish` | Site | Ready | Ready for a mismatched ticket | Matching ticket missed |
| --- | --- | ---: | ---: | ---: |
| `slot_only` · slots equal | src/lib.rs:12 | 8/16 | 4 | 0 |
| `checked` · slots equal and generations equal | src/lib.rs:18 | 4/16 | 0 | 0 |

**The passing check still has a limit.** Both fields are `u8`. In a second run we saved the original completion, advanced the pending generation with `wrapping_add(1)` on every reuse of the same slot and called `checked` each time. The stale completion passed twice, at reuses **256 and 512**. The test deliberately kept the completion alive. To judge a driver we need its actual lifetime and reuse rules, including reset behavior. A comparison establishes equality at the branch. Whether the ticket still identifies one operation depends on the protocol. See LR-0012, OQ-LR12-186 and the eight systems questions, lines 1255–1268.

**Proposed first trial.** Reproduce the table from a path through the caller and callee. Invert the generation comparison, add an early exit, then hide the callee behind an unresolved function pointer. Require the path to change with the branch and stop at the unresolved call. Fail the trial if the answer infers a store from a name, combines mutually exclusive branches or declares reuse safe from equality alone.

#### What can a run add?

In a second Linux host experiment, `send` in a `no_std` library took the first byte of a packet. Empty packets and values above 100 returned `None`. Otherwise it shifted the byte left by two and returned that value. The default build also wrote it with `core::ptr::write_volatile`. The `simulate` feature removed the write. For input 42 both builds returned 168.

| Selected library build | v2.1.5 direct write call in DuckDB | Successful returns | Watched changes from the sentinel |
| --- | --- | ---: | ---: |
| Default | src/lib.rs:12 | 101/257 | 101 |
| simulate | Absent in this function | 101/257 | 0 |

The harness tried every byte and an empty packet, resetting a host `u32` to `u32::MAX` before each call. GDB watched the stand-in register. Every possible write changed the sentinel in this fixture. A value-change watch can miss repeated equal stores in general. Return values agreed for all 257 cases. The experiment manually associated runs with their build variants. Device acceptance would require separate evidence from the device.

**Agent 2 proposed a harder control.** Keep the write, change only its operand from `scaled` to `scaled ^ 1`. We compiled both variants with rustc 1.100.0 on x86-64 Linux and read the stand-in after each call. All 257 returns still agreed. All 101 accepted inputs produced **different register values**. Input 42 returned 168 and stored 169 in the changed variant. Knowing the site executed would still leave us one fact short. Follow the actual argument at the store and compare it with the value returned on that same path.

**Proposed observation rule.** Preserve two independent answers. Was the site present in the selected build? What did this particular run observe? Attach events only when the artifact, site mapping and run agree. Show “possible, unseen in this run” only with adequate observation coverage. An incomplete trace, ambiguous mapping or mismatched binary leaves the observation unknown. A contradictory event at a supposedly absent site should reopen the mapping. Persist run evidence separately so it cannot silently change the static answer.

#### What does a timeout leave behind?

**Agent 4 suggested testing a partial write.** We implemented an in-memory `std::io::Write` sink that accepts a fixed prefix, then returns `ErrorKind::TimedOut` on the next write. We called `write_all(b"ABCD")`, restored capacity and retried the entire message on the same sink.

| Bytes accepted before error | First `write_all` result | Bytes after successful retry |
| --- | --- | --- |
| 0 | TimedOut | `ABCD` |
| 2 | TimedOut | `ABABCD` |

The second result contains a duplicate prefix. The failing low-level `write` accepted zero bytes in each case. Progress came from an earlier successful `write` within the same `write_all`. A useful answer would mark the point where the caller lost the progress count and ask what the sink can confirm before retry. The host test measured bytes in memory. Persistence, network delivery and resistance to duplicate requests each need their own evidence. [Rust Write contract](https://doc.rust-lang.org/std/io/trait.Write.html#method.write_all)

#### How should one DuckDB graph answer at several scales?

| Scope | Proposed question | Evidence to follow |
| --- | --- | --- |
| Line | What can reach this store? | Destination place, reaching definitions, transformations and branch outcomes |
| Function | Where can the operation fail or be skipped? | Normal return, residual, cleanup and abort paths under the selected panic strategy |
| File | Who reads or writes this state? | Group by resolved place and owner, retain unresolved aliases and a source span for each site |
| Across files | Whose flag does the helper set? | Match the call site, argument and parameter, dereference and return to the same caller |
| Workspace | Which entry points can publish without a generation check? | Group distinct sites by entry point and target, drill into a witness and list unexamined targets |

Store direct facts. Derive bounded paths when asked. A proposed key starts with the snapshot, Cargo build unit, body or concrete instance and MIR stage, then block and statement or terminator. Give assignments a destination, operands and projections such as a field or dereference. Preserve the branch value on each successor and the call site on argument, return and unwind links. Record the collector, span and certainty of each step. A line number alone cannot disambiguate two calls or a macro expansion.

One compatible path with a concrete input can refute “this never happens.” An exhaustive claim needs coverage of every relevant alternative, including definitions lost to aliasing, indirect calls and unsupported code. Report the first gap and the number of omitted alternatives where known. Verify each compact projection by expanding it back to the original sites and comparing with the compiler and fixture oracle. See LR-0012, OQ-LR12-68, 152, 155, 168 and 249.

**Identity test from another domain.** In the measured `twice<T>` fixture, `callers 'twice::<u32>'` returned all eight calls. Only lines 8 and 13 used `u32`. There was one source definition, seven distinct concrete types, seven standalone debug symbols and zero standalone symbols in the optimized binary we examined. Test that a concrete request returns the two sites or explains missing type evidence. Keep source identity, substitutions, monomorphization and surviving machine code separately queryable.

### What should an agent do first?

Teach the everyday path through `inspect`. Keep focused CLI commands for scripts and investigations. The interface experiments below include earlier alternatives. Defer automatic before/after review and a top-level `compare` command until current-build explanations earn their place.

An issue rarely says “query live_guard_at_call.” It says **“Move audit logging outside the lock in the fast encoder.”** The agent may know neither the symbol name nor that Parseltongue can see a held lock.

![Proposed response to a plain-language audit request, showing the edit site, live mutex, ordering question and source ranges](https://raw.githubusercontent.com/that-in-rust/parseltongue-rust-LLM-companion/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/v216/images/issue-to-edit-site.png)

*Concept mockup. The issue supplies “fast encoder.” If the agent has only the phrase “audit logging,” show the matched helper and its caller, with a reason for each match. The ordering question is a review prompt. Compiler evidence alone cannot tell us whether order matters to the customer.*

#### Where the current experience breaks

I tried these entry points on v2.1.5 against [fixture-2](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/tree/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/test-fixtures/fixture-2). The task was to find the code and make a change. The existing commands already contain most of the information.

| What the agent knows | What happened | Candidate response |
| --- | --- | --- |
| Only the words “audit logging” | `inspect "audit logging"` treated the phrase as a symbol, found nothing and offered five examples including SQL. Its first example lost the quotes. | Search for nearby identifiers in this workspace. Show the feature and helper together. Supply structured arguments the agent can reuse safely. |
| The method is called encode | `inspect encode` returned 7,233 bytes with the trait and two implementations. | Give three choices with distinguishing behavior. FastCodec calls audit_log. CompactCodec reverses bytes. Codec declares the method. |
| The exact name audit_log | `inspect audit_log` found a caller, no definition and no example queries. | Offer the missing source body and the live guard at the caller. A partially successful answer deserves guidance too. |
| It wants to learn inspect | `inspect --help` reported an unknown option and printed usage. | Make per-command help work. Show a realistic issue, the first query and a follow-up that depends on the result. |
| It already knows the internals | Bundled Codebase Memory found the audit feature and helper with a name pattern. `hazards FastCodec::encode --kind guard` exposed the guard at line 48. | Join those results for the agent. Keep the exact commands available for reproduction. |

The first product experiment can use the existing stores. Split identifiers and phrases, try exact and prefix matches within the workspace, then rank candidate locations using the matching build and callers. Semantic search is useful for synonyms. In a separate whole-repository CocoIndex search, “audit logging” ranked an evaluation JSON file first. Restrict retrieval to the selected workspace and show why a match ranks highly. A search hit is a lead until its identity resolves.

#### One graph or several?

![Three views of the same code, selecting the implementation, following a guard through the call and reviewing the edit](https://raw.githubusercontent.com/that-in-rust/parseltongue-rust-LLM-companion/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/v216/images/one-index-three-views.png)

**One logical graph, several sources of evidence, small views built for the current decision.** A shared identity lets the agent move between these views without spelling the symbol again. Physical storage can stay separate. Codebase Memory already knows the source structure. DuckDB already holds compiler and analyzer rows.

| View | What brings the agent here | What to show first | What expands on demand |
| --- | --- | --- | --- |
| Find | Issue phrase, symbol, file and line, compiler diagnostic or a changed hunk | Up to three locations with a reason and a distinguishing line | Module map, alternate implementations, feature gates |
| Understand | One selected location | Caller → edit site → relevant operation, with the nearest guard, error or exit that could change the edit | Full path, sibling branches, MIR detail and exact producer |
| Verify | One behavior the user requires in the current build | Decisive condition, effect, one check to run and what it misses | Per-build evidence, transitive callers and full test selection |

Store identities, source ranges, direct typed relations and the build that produced each fact. Keep “mentions,” “calls,” “may hold a guard,” “was executed in a test” and “has an assertion about” distinct. Join by symbol and scope where possible. Keep ambiguous joins visible. Compute neighborhoods, paths and impact when requested. Precomputing every possible path multiplies work for questions nobody has asked.

**The unit an agent should carry is the selected task.** A response could include a reusable selection tied to the workspace, symbol, build and snapshot. Return an explicit choice when two selections remain plausible. On a source edit, resolve the same logical symbol against the latest saved source. Mark old evidence stale and offer a refresh on request. An old line number must never silently select a new method. Two agents in the same checkout should be able to work independently.

#### The smallest useful command surface

These are competing interface proposals. The existing `index` prepares a workspace. Use the current `sop --install` entry point to teach the following habit in the repository skill.

> When you need to understand what a Rust function does or where a value goes, start with `parseltongue inspect <function>`.

| Moment | Proposed invocation | What the agent learns |
| --- | --- | --- |
| New to the repo | `parseltongue inspect` | A small map of crates and entry points, index state and one example using a real local symbol. |
| Starting from an issue | `parseltongue inspect "audit logging"` | Candidate locations and build differences, with no special query language. |
| Starting from a diagnostic | `parseltongue inspect codec-core/src/lib.rs:48` | Enclosing method, selected call and the lock held at this line. |
| Reviewing a patch (deferred) | `parseltongue inspect --changes` | Changed behavior and a copyable verification command. Show what was compared, including staged and unstaged scope. |

**Discovery must happen before the agent calls the tool.** Put the task examples in the skill description, CLI help and initial index response. A tool description that says only “query code graph” requires the agent to translate the issue itself. For clients that support tool discovery, expose the same inspect contract first. Add focused operations to the active context when the result calls for them.

**After the first answer, reveal just the next useful action.** For example, when a caller has a live guard, return the following optional machine-readable continuation. This command works on the released CLI from the fixture root. The response shape is proposed.

```json
{
  "reason": "FastCodec holds a mutex while calling audit_log at line 48.",
  "next": {
    "label": "See which other calls run under this lock",
    "argv": ["parseltongue", "hazards", "FastCodec::encode", "--kind", "guard"]
  }
}
```

A model can pass the argument array directly. A terminal can display the label and a quoted command. Keep query results on stdout. A fresh unindexed checkout should offer the appropriate index command and disclose what it will build. A read-only query should never silently launch Cargo. Existing callers retain their current JSON unless they opt into the new experience.

### A real edit that the tests missed

![Measured smoke-test results and graph checks for the original, moved and deleted audit call](https://raw.githubusercontent.com/that-in-rust/parseltongue-rust-LLM-companion/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/v216/images/three-green-test-runs.png)

I ran the same [smoke test](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/test-fixtures/fixture-2/codec-core/tests/smoke.rs#L4-L11) three times in a disposable copy. It checks compactness and encoded bytes. All three runs passed. Each production index reported successful rustc collection, complete level-two coverage and untruncated caller and guard results.

| Version | Direct call from FastCodec | Live guard at that call | Review decision for “keep the call and release first” |
| --- | --- | --- | --- |
| Original | Line 48 | Yes | Change required |
| Moved | Line 51 | No reported guard. Source explicitly drops it. | Both structural checks satisfied. Ordering still open. |
| Deleted | Absent | No site to examine | Reject. The required call disappeared. |

For the moved variant, keep the existing audit attribute and replace its single statement with this block. For the deleted variant, remove the attribute and call from the original.

```rust
{
    let total = *guard;
    drop(guard);
    audit_log(total);
}
```

Run these existing commands from each fixture copy. Match the guard row by target and owner. Line 48 also contains a dereference, so line number alone is insufficient.

```sh
cargo test -p codec-core --features audit --test smoke
parseltongue index --features audit --no-tests --force --no-hints
parseltongue callers audit_log --no-hints
parseltongue hazards FastCodec::encode --kind guard --no-hints
```

**A green result still leaves a design decision.** Imagine thread A captures 3 and releases the guard. Thread B captures 6 and logs it before A resumes. A future sink could see 6 then 3. If order matters, ask for an ordering rule and test that interleaving before recommending the edit. The fixture discards the count. This sequence illustrates a risk for a future sink, not an observed production failure.

**Ask two questions of the current build.** Does the required call exist? Is the guard released before that exact call? If the method is unresolved or the build failed, explain which check needs another run. This works from a single current snapshot even if an agent has already edited the code.

### How soon can an agent act?

**Start with the question the agent can already ask.** “I just moved audit logging. Is the call still there, and did I release the lock first?” Rechecking that one site under the original build is a smaller job than rediscovering every caller in the workspace. The useful measure is elapsed time from saving the edit to a correct answer that could change the next action.

#### What ships in v2.1.5

| Intent | Existing command | What it does |
| --- | --- | --- |
| Prepare or reuse a workspace | `index` | Reuses a matching unchanged snapshot. During the default 300 s cooldown it can return a changed workspace's previous answer marked stale. |
| Refresh the selected build now | `index --force` | Bypasses reuse and cooldown, starting from the stored dataset when available. Runs the producers for the selection. |
| Rebuild a clean graph | `reindex` | Starts with an empty graph and replaces the snapshot. Cargo can reuse artifacts. Previous build selections can disappear. |
| Include more targets | `--tests` or `--all-targets` | Test coverage defaults on for a single package or explicit package selection. Multi-package workspaces otherwise default to production. All targets adds benches. Feature selection is separate. |

A full rebuild already exists. “Full” describes how to rebuild the graph for a selection. Even `--all-features` selects a combination, leaving other combinations unexamined. [Index dispatch](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/crates/parseltongue-cli-dispatcher-binary/src/main.rs#L559-L866) · [Compiler collection](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/crates/parseltongue-v2-rustc-adapter/src/rustc_thir_mir_collector.rs#L303-L343)

#### Measured response times

Published [Linux x86-64 v2.1.5](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/releases/tag/v2.1.5), 8 vCPUs, 32 GB RAM, rustc 1.100.0, embedded rust-analyzer 0.3.3146 and Codebase Memory 0.12.1. Every cell measures a fresh CLI process through exit. Production targets only, with `--no-tests --no-hints`. The audit fixture used `--features audit`. All production rebuilds reported successful rustc and complete level-two collection. Analyzer symbol coverage on audit remained default-only.

| Workspace · query | First index | Warm Cargo, clean reindex | Unchanged index | inspect median / p95 | callers median |
| --- | ---: | ---: | ---: | ---: | ---: |
| [Two-crate codec](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/tree/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/test-fixtures/fixture-2) · audit_log | 8.53 s | 7.22 s | 83 ms | 95 / 133 ms | 70 ms |
| [hex 0.4.3](https://github.com/KokaKiwi/rust-hex/tree/b2b4370b5bf021b98ee7adc92233e8de3f2de792) · decode | 11.33 s | 9.55 s | 80 ms | 146 / 200 ms | 101 ms |
| [mini-redis 0.4.1](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/tree/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/test-fixtures/fixture-3/mini-redis) · run | 14.76 s | 6.54 s | 67 ms | 149 / 179 ms | 125 ms |
| Parseltongue, four crates · run_index_command | 382.19 s¹ | 15.78 s | 152 ms | 98 / 116 ms | 78 ms |

¹ The self-index was a clean `reindex` on an existing source copy with a new isolated compiler cache and an existing workspace target directory. The other three started with fresh workspace paths, no graph and no target directories. Registry, tool and OS caches were available throughout. These are local measurements. First runs and both self rebuilds are single observations.

Warm clean medians cover three rebuilds per fixture. Ranges were 6.75–17.17 s for codec, 6.69–15.34 s for hex and 5.75–8.80 s for mini-redis. Unchanged medians use five runs. Each query uses 20 runs in sequence, with nearest-rank p95. Query times include ambiguous or incomplete answers. For example, `inspect audit_log` had zero definitions and `inspect run` on mini-redis had four.

Target count alone predicts little. On hex the first default reindex took 15.74 s across four targets including tests. The next `--all-targets` took 6.25 s across five including the bench, then production alone took 6.01 s. Order and dependency reuse matter. Repeat with matching caches before budgeting a feature or target change.

#### Where the wait goes

![A stale result in 142 ms and a 14.58 second forced refresh, with concurrent analyzer and Codebase Memory timings](https://raw.githubusercontent.com/that-in-rust/parseltongue-rust-LLM-companion/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/v216/images/audit-call-refresh-timeline.png)

I replaced the audit call at line 48 with `std::hint::black_box(*guard);`. Ordinary `index` returned `cooldown_skipped=true` and `freshness=stale`. A subsequent caller query still returned line 48. After the forced refresh, a further 80 ms query returned zero. Restoring the line and running `index --cooldown-secs 0` took 7.44 s and brought the caller back.

- **Can an agent read during a rebuild?** Yes. In a separate deletion replay, queries finished at 0.34, 2.75 and 3.51 s with the old caller marked stale, even after analyzer symbols and diagnostics finished. The first post-publication check completed at 6.49 s with zero callers. The current store publishes by renaming a completed temporary DuckDB file. [Snapshot writer](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/crates/parseltongue-v2-rustc-adapter/src/indexed_adjacency_store.rs#L714-L724)
- **Which work blocks publication?** Compiler targets run alongside Codebase Memory, analyzer symbols and diagnostics. Codebase Memory finished last among those three companions on eight of nine warm fixture rebuilds. The CLI invokes its full mode. Compiler completion has no separate timestamp. The overlapping durations cannot be added or treated as guaranteed savings. [Companion invocation](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/crates/parseltongue-cli-dispatcher-binary/src/main.rs#L232-L262)
- **Why six minutes on ourselves?** Both analyzer jobs finished within 14.55 s. The third target started at 6.41 s and the fourth at 375.36 s. The isolated Cargo directory was compiling DuckDB C++ sources during that interval. With the cache populated the entire rebuild took 15.78 s. The self graph occupied 4.51 MiB, the isolated target directory 8.47 GiB and the existing workspace target directory 5.23 GiB. Only the first is the graph. A fresh checkout per agent can lose substantial reuse because the isolated directory defaults to a hash of the canonical workspace path. [Cache selection](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/crates/parseltongue-cli-dispatcher-binary/src/main.rs#L198-L220)

#### Can we check one call first?

On a new checkout, `inspect audit_log` exited 3 in 3 ms with a database error and a pointer to the SOP. A case-insensitive Rust source search for `\baudit[_ ]?log\w*` returned lines 48 and 72 in 9 ms median over 20 runs. That is enough to begin reading. It cannot establish that the call is enabled.

I then tested how soon a compiler could answer a narrower question with warm dependencies. Each probe launched Cargo, collected a library MIR dump with spans and matched a specific call and source line in the dump. This is a feasibility experiment outside the CLI. It omits general identity resolution, guard analysis, graph persistence, other targets and diagnostics.

| Controlled edit | Observed result | Median wall time |
| --- | --- | ---: |
| Codec, ten cycles of delete with audit, restore with audit, same source with audit disabled | 30/30 correct. FastCodec's call was absent, present at 48, absent. An anchored source search still matched all ten disabled cases. | 85 ms MIR, 6 ms text |
| Mini-redis, remove and restore the command name in [Get::into_frame](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/test-fixtures/fixture-3/mini-redis/src/cmd/get.rs#L87-L91) five times | 10/10 correct. `push_bulk` at 89 disappeared while 90 remained, then both returned. Separate forced full refreshes took 6.67 s and 7.19 s. | 837 ms MIR |

To replay the small probe in a disposable copy of fixture-2, alternate the edit above and its reversal. Run the second command on the restored source. Inspect the `FastCodec` encode body for a call instruction with a span, since a declaration alone also contains the name.

```sh
RUSTC_BOOTSTRAP=1 cargo rustc -p codec-core --features audit --lib -- -Zunpretty=mir -Zmir-include-spans
RUSTC_BOOTSTRAP=1 cargo rustc -p codec-core --lib -- -Zunpretty=mir -Zmir-include-spans
```

#### What I would prototype first

1. **Find a place to read immediately.** Teach the skill to begin with `inspect`. On a missing graph, return a local source lead, the relevant feature gate and the exact preparation command. Label the lead as source-only. Leave Cargo execution to an explicit request. A client that already starts indexing can let the agent read the source in parallel.
2. **Recheck the current question on demand.** Resolve the caller, callee and build against saved inputs. Report “call absent in this body” when complete matching compiler evidence establishes it. If present, keep “guard released” pending until control-flow analysis finishes. A negative answer about every workspace caller still requires coverage of every relevant target.
3. **Let work finish independently.** During explicit indexing, publish completed evidence with a source revision and build key. Show pending producers, and keep the last complete snapshot available. Discard late results for superseded revisions. Coalesce matching requests from concurrent agents. A query for a known compiler edge should wait only for evidence it needs. Measure readiness from a second process, since stderr progress alone cannot answer that query.
4. **Preserve expensive builds.** Reuse the isolated Cargo cache across edits. Measure reuse across disposable worktrees with compatible inputs and isolate incompatible ones. For recurring projects, test a prebuilt snapshot keyed to the exact revision, build, toolchain and producer versions. Validate changed inputs before reuse. Benchmark the cost of fetching and validating it against rebuilding locally.

Rust-analyzer applies edits to a [versioned document](https://github.com/rust-lang/rust-analyzer/blob/bf6b2099d6351c37039b01447a9bb64f9a54a586/crates/rust-analyzer/src/handlers/notification.rs#L105-L135) and [cancels superseded analysis](https://github.com/rust-lang/rust-analyzer/blob/bf6b2099d6351c37039b01447a9bb64f9a54a586/crates/ide/src/lib.rs#L192-L203). Borrow that revision discipline. Use [rustc's dependency validation](https://rustc-dev-guide.rust-lang.org/queries/incremental-compilation-in-detail.html) to guide when to recheck dependents. A changed file is a starting signal. Features, manifests, dependency changes, proc macros and [build script inputs](https://doc.rust-lang.org/cargo/reference/build-scripts.html#change-detection) can affect untouched files. Widen the refresh whenever dependency coverage is incomplete.

**Proposed trial.** Compare v2.1.5, immediate source leads, then source leads plus a targeted compiler recheck. Give fresh agents the same issue on an empty checkout, a warm checkout and after an edit. Count time to the first correct edit location, time to the first correct changed fact, time blocked, tool calls and final patch accuracy. Include a second edit during indexing, a feature flip, a broken build and two simultaneous readers. Compare every answer with a clean rebuild for the same source and selection.

Start with p95 targets of 250 ms for a useful source lead or warm inspection, 1 second for the codec call check and 2 seconds for mini-redis with warm dependencies. Require zero stale-as-current or wrong-build claims and equal or better patch accuracy. Measure at least 100 repetitions per case before treating these as release gates. If the targeted path cannot match clean answers, keep the source lead and background preparation. Defer a daemon or a new top-level verb until profiling shows the remaining wait warrants one.

### How would a Servo programmer use this?

Open the [editable draw.io workbook](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/v216/servo-rust-programmer-workflows.drawio) in diagrams.net. Pages 1–2 sketch and challenge the initial workflows. Start on page 3 to choose a route. Page 8 maps a behavior to a check that can fail. Page 9 shows how to recover when a call is missing or a build is stale. These are design exercises using the v2.1.5 command vocabulary. The Servo examples were researched from patches and tests. Execution on a Servo checkout remains unverified.

| Work type | First decision | Where Parseltongue enters | What would change the next step |
| --- | --- | --- | --- |
| [Bug, page 4](https://github.com/servo/servo/pull/42481/files) | After the URL switches from A to B, whose load finished? | From the stack, follow `callers load_finished` into the stylesheet loader. Inspect the generation check in source. | An early return protects B but can strand A. Observe both counts before accepting the repair. |
| [Enhancement, page 5](https://github.com/web-platform-tests/wpt/blob/master/css/cssom/HTMLLinkElement-disabled-007.html) | Can a second toggle use the same test pattern? | Read the browser test, then `inspect handle_disabled_attribute_change` in Rust. | A new public contract moves the work to feature design. A failing existing promise takes the bug route. |
| [Feature, page 6](https://github.com/servo/servo/pull/36446) | What if the stylesheet arrives after the property was set? | Start with `inspect attribute_mutated`. Identify the link implementation, then review the loader as a second entry point. | Support both orders. Check computed style in the browser. A passing property getter covers only reflection. |
| From scratch, page 7 | Would replaying a late request help a maintainer? | Observe triage, try a paper replay, then `index . --tests` once a small Rust classifier compiles. | Stop if the example page already answers the question. With a known outcome, even a blank file can enter the feature route. |

The enhancement and replay tool are hypothetical. A fresh agent trial should score the first useful action in each route. For an empty crate, that could be choosing a discriminating fixture before invoking any graph tool. For the Servo bug, it is finding both obligations from one stack frame. [Servo testing](https://book.servo.org/contributing/testing.html)

### Code graph command survey

**Can a late reply mark the wrong request ready?** A caller list gets the agent to the right two functions. To answer the question, it also needs the condition that permits the write in each function. That distinction drives the proposed v2.1.6 priorities below.

Five parallel reviews, 2026-12-25. Follow the links for the command inventories, example queries, editions, omissions and upstream sources. The reviewers read open-source READMEs and reference manuals, public documentation for commercial systems, and available client integrations. Coverage is bounded by what each publisher exposes. A documented private-repository feature is a claim about that product. No private tenant was tested. There is no complete register of internet code graph tools.

| Start with the programmer's question | Inventory | Operation worth borrowing |
| --- | --- | --- |
| I know the symptom. Where do I look? | [0. Agent graph tools and MCP](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/v216/agent-0-graph-assistants.md) | Carry the selected symbol and snapshot from the search result into the next call. |
| Are these two names the same function? | [1. Semantic indexes and code search](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/v216/agent-1-semantic-indexes.md) | Resolve a source range to a symbol before counting references or callers. |
| Which input and branch let the write run? | [2. Data flow, control flow and runtime graphs](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/v216/agent-2-flow-queries.md) | Start at an operand. Traverse value definitions and controlling branches separately, then check path compatibility. |
| Which crate, feature or target puts this code in scope? | [3. Architecture, build and dependency graphs](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/v216/agent-3-architecture-graphs.md) | Keep the exact build selection when reversing an edge or grouping results by module. |
| Can a second agent reproduce this answer? | [4. Commercial and hosted platforms](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/v216/agent-4-commercial-platforms.md) | Preserve the selected revision, search limits and any missing evidence when sharing a path. |

**Command cross-references.** Compare [four distributions called codegraph](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/v216/agent-0-graph-assistants.md#four-distributions-called-codegraph), [runtime call graphs](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/v216/agent-2-flow-queries.md#which-calls-survived-the-build-or-ran) and [private repository access](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/v216/agent-4-commercial-platforms.md#private-repository-access-and-graph-coverage). The spellings `codegraph`, `code-graph` and `code-graph-mcp` also occur in distinct projects.

#### What does a path command promise?

Four different upstream projects distribute a binary called `codegraph`. Even within one project, `impact`, `callers` and `path` can traverse different relationships. Store the producer, edge kind, direction, scope and stopping condition on the result. The following are upstream interfaces, independent of the proposed Parseltongue changes.

| Documented operation | What a positive result means | What remains open |
| --- | --- | --- |
| [Cargo](https://doc.rust-lang.org/cargo/commands/cargo-tree.html) CLI `cargo tree -e features -i PACKAGE` | A path enabling a package feature in the selected dependency graph | Whether a particular instruction runs |
| [Sourcegraph](https://sourcegraph.com/docs/code-navigation) definition or reference navigation | A location found by the available search or index provider | Which build and concrete call executed |
| [code-graph](https://github.com/danweinerdev/code-graph-mcp#tools) CLI `find-path` | A shortest chain through heuristic call edges. Check `cap_reached` for misses | Whether all branch outcomes on the route are compatible |
| [Joern control](https://docs.joern.io/cpgql/control-flow-steps/) and [data](https://docs.joern.io/cpgql/data-flow-steps/) traversals `controlledBy` and `reachableByFlows` | Control dependencies and paths from sources to a use in the analysis model | Which branch was taken for this input |
| [Lineai](https://github.com/lineai-intelligence/lineai-mcp-server#tools) MCP `lineai-graph-impact` | Bounded dependencies for the selected seeds and view | What lies beyond the depth cap or analysis gap |
| [uftrace](https://github.com/namhyung/uftrace#readme) CLI `uftrace graph main` | A relationship recorded during one execution | What other inputs could do or whether a device accepted a write |

#### Same calls, same comparisons, different answer

**Measured locally.** The earlier slot example removed one check. This harder variation keeps both comparisons in the program and changes only how the condition combines them. Each function in a small `#![no_std]` library calls the same helper in another file. The helper writes `true` through `&mut bool`.

~~~text
pending (slot 1, generation 1)     reply (slot 1, generation 0)

        both  (&&)                         either  (||)
        slot equal?                        slot equal?
         |       |                          |       |
         no     yes                         no     yes
         |       |                          |       |
       return   generation equal?     generation    +--> publish
                 |       |              equal?           WRONG TICKET
                 no     yes             |    |
                 |       |              no  yes
               return  publish          |    |
               THIS INPUT            return publish
~~~

| Commands run on Linux | Observed result |
| --- | --- |
| `cargo tree --offline -e features` | One package, `publish_probe`. Both callers live inside it. |
| `codebase-memory-mcp cli trace_path --project PROJECT --function-name publish --direction inbound --depth 1` | Two one-hop callers, `both` and `either`. Replace `PROJECT` with the indexed project name. |
| `rust-analyzer lsif .` and `parseltongue refs publish` | One definition and two references, on lines 12 and 18 in the caller file. LSIF stores zero-based ranges. |
| `parseltongue index . --no-tests` then `parseltongue inspect publish --sections calls --no-hints` | Two direct THIR call sites in `default:publish_probe:lib`. |
| `rustc --edition 2021 --crate-name publish_probe --crate-type lib --emit=link,mir -g probe/src/lib.rs` from the parent directory | Two `Eq` operations and two `switchInt` terminators per function. For `both`, a true first comparison continues to the second. For `either`, it jumps straight to the call. |

**Host check.** Using rustc and rust-analyzer 1.100.0 with Parseltongue 2.1.5, we ran a separate Rust harness against the library. Enumerate the four tickets made from slot and generation in `{0,1}`. For each of the 16 ordered pairs, initialize a fresh flag to false. Call the function and compare the flag with equality of the whole ticket.

| Condition before publication | Published | Mismatches accepted | Matching pairs missed |
| --- | ---: | ---: | ---: |
| `a.slot == b.slot && a.generation == b.generation` | 4 | 0 | 0 |
| `a.slot == b.slot \|\| a.generation == b.generation` | 12 | 8 | 0 |

Both functions contain the same fields, comparisons and call. Counting comparisons would mislead the reviewer. For the displayed input, `either` never evaluates generation equality. The harness covers the small domain. It leaves counter wrap and the lifetime of a delayed reply open.

**A second test changed only target coverage.** In a copy of the crate we added one inline `#[cfg(test)]` test calling `both` with the displayed tickets. `cargo test --lib --offline` passed. With `index . --no-tests`, `callers both` returned zero incoming calls, one unresolved reference on line 31 and a skipped `lib-test` target. After `reindex . --tests`, that line became the sole compiler-resolved caller under `default:publish_probe:lib-test`. The same source file held production code and the test. Kivgraph documents this exact limitation of recognizing tests by path in its impact report. [Kivgraph CLI](https://kivgraph.dev/docs/cli/)

#### One package can have two answers in one build

Agent 3 raised a question about host dependencies. **We reproduced it on Linux** with Cargo resolver 2. Both dependency declarations point to the same local `wire` package. The normal dependency disables defaults. The build dependency enables `std`. The package defines `mode()` as 1 under `std` and 0 otherwise.

~~~text
                         wire 0.1.0
                        /          \
             build dependency    normal dependency
             features = [std]    features = []
                    |                   |
             build script          no_std library
             asserts mode() = 1    returns mode() = 0
~~~

- `cargo metadata --format-version 1 --offline` returned one resolved `wire` node with `std`. Joining that row to every consumer would put `std` on the firmware path.
- `cargo tree --offline -e features -i wire` showed the two paths. `cargo build --offline --message-format=json` emitted two `compiler-artifact` records with the same package ID, different feature sets and distinct library paths.
- The build script assertion passed and `cargo run --example show --offline` printed 0 through the library. Both roles used the same host architecture. This checks feature separation without a board.

**Proposed identity rule.** Carry the consuming compilation unit through every hop. Preserve its package, target kind, host or target role, target triple, profile, actual features and compiler configuration within a snapshot. Retain the producer's artifact identity where available. If two units still fit the evidence, show both. Test that grouping by package and expanding again preserves both feature sets. [Cargo resolver](https://doc.rust-lang.org/cargo/reference/resolver.html#feature-resolver-version-2) · [Compiler artifacts](https://doc.rust-lang.org/cargo/reference/external-tools.html#compiler-artifacts)

#### What would change the roadmap?

Search merged Rust patches for a precise symptom, a changed condition and a regression test. Hide the fix, give an agent the original report and ask it to predict the smallest input or event sequence that distinguishes two explanations. Then compare its prediction to the patch. This tests the value of a query before adding it to the CLI.

| Evidence from real work | Candidate for Parseltongue | Test that could change the priority |
| --- | --- | --- |
| A Rust user needed to distinguish test-only helpers under `#[cfg(test)]` from direct `#[test]` functions. [rust-analyzer #18573](https://github.com/rust-lang/rust-analyzer/issues/18573) | Show the compiled target and the source gate independently. | Put a helper, a direct test and a function shared with production in one file. Reject a classifier that labels all three alike. |
| Tokio stored a 15-bit tick, narrowed it to eight bits in readiness events and compared the narrowed value. Its regression test holds an old event through 256 updates. [Tokio #8331](https://github.com/tokio-rs/tokio/pull/8331/files) | Follow the value through casts to the branch that clears readiness. Show where two distinct inputs first become equal. | For ticks 0 and 256, predict equality before the patch and inequality after it. Preserve the remaining wrap at 32,768. A width warning alone misses why the cast matters. |
| Servo could panic after switching a failed stylesheet request from A to B. The patch skips link accounting for a stale generation and still completes document cleanup. [Issue #42477](https://github.com/servo/servo/issues/42477) · [Patch #42481](https://github.com/servo/servo/pull/42481/files) | For an early return, show both the effects it prevents and the work still required on that exit. | Move the return before cleanup. A crash-only test may still pass. Require an independent observation that the old request releases its blockers and finishes once. |

**Creative trial — ask for the first difference that matters.** Pick a visible effect, hold the build and input fixed and compare two candidate paths. Walk backwards to the first differing guard or operand that changes that effect. Offer one discriminating test with its predicted result. Label it as a hypothesis until a matching run exists. If the graph loses a callback, alias or a build identity, show the last supported step. A programmer can take over at that point.

The Whyline connects output questions to runtime events. Flowistry explores which Rust values may influence each other. Cargo-semver-checks describes small downstream examples of API breakage. Argus evaluated goal-specific views of Rust trait failures with 25 people. These are precedents for the interaction. Whether coding agents benefit from the combination needs a separate trial. [Whyline](https://www.cs.cmu.edu/~NatProg/whyline.html) · [Flowistry](https://arxiv.org/abs/2111.13662) · [Witness](https://docs.rs/cargo-semver-checks/latest/cargo_semver_checks/struct.Witness.html) · [Argus](https://arxiv.org/abs/2504.18704)

#### Which changes earn a place in v2.1.6?

| Order | Proposed change to the existing interface | Example that must pass | Reject the design if |
| --- | --- | --- | --- |
| 1 | Put coverage and one next action beside a zero count in `inspect`. Reuse the existing `callers` evidence. | “0 in lib. One unresolved reference at line 31. Include lib-test to check it.” Preserve package and feature selection. | It says “unused”, offers to rerun the same scope, or drops the unresolved location under a byte limit. |
| 2 | Let each result carry a reusable selector with snapshot, build, symbol, site and producer. Use it to expand a row without retyping the name. | Reindex after moving the selected call. The old selector reopens its matching snapshot if available, otherwise reports that it expired. | The old line silently points to another function, or selecting one type widens to all generic calls. |
| 3 | Store the operand and the outcome of each branch on a short route to a write. Show one concrete counterexample and expand to the underlying DuckDB rows. | Distinguish `both` from `either` on all 16 pairs. Flip the register operand while leaving the return value fixed. | It claims both checks always passed because they occur in the same function, or joins incompatible branches or builds. |
| 4 | Aggregate the same sites by function, file and crate. Keep missing targets and indirect edges visible. | Two call sites in one file lead to one write site. Switching to a file summary preserves the two different conditions. | A summary counts two writes, converts a skipped target into zero, or loses the path back to the lines. |

**First usability trial.** Give fresh agents “Can an old reply set this flag?” with no tool hint. Compare the current CLI, a guided `inspect` answer and the same answer with expandable path evidence. Score correct prediction for the mismatched ticket, correct identification of the skipped test target, number of queries and bytes read. If a short answer hides a gap, count it as incorrect. Defer new top-level commands until a task repeatedly fails through the existing entry point.

### What to borrow from other tools

I reviewed primary documentation for the following products and adjacent developer tools. The last column is a Parseltongue proposal. The local probes above are the hands-on comparison. These tools cover different languages and scopes.

#### Help the agent discover where to begin

| Tool and source | Interaction worth studying | Candidate for Parseltongue |
| --- | --- | --- |
| [Aider repository map](https://aider.chat/docs/repomap.html) | Ranks relevant portions of a repository map for the conversation. | Start with a few symbols around the issue and expand a branch on demand. |
| [CocoIndex Code](https://github.com/cocoindex-io/cocoindex-code) | Searches syntax-aware code chunks by meaning. | Accept issue vocabulary, restrict candidates to workspace sources and resolve them against the selected build. |
| [Codebase Memory](https://github.com/DeusData/codebase-memory-mcp) | Connects source structure, documentation and change impact. | Reuse the bundled project identity to find a feature, its declaration and a source span in one request. |
| [Sourcegraph](https://sourcegraph.com/docs/code-navigation) | Offers search-based navigation and precise indexed symbol navigation. | Start from text when necessary. Upgrade a tentative result to a resolved identity and label the transition. |
| [Serena](https://oraios.github.io/serena/01-about/035_tools.html) | Provides symbol search and referencing-symbol operations. | Carry the selected symbol into caller and reference lookups automatically. |
| [Agent Skills](https://agentskills.io/specification) | Loads descriptions before detailed instructions. | Put trigger examples in the skill description so an agent can discover lock and feature checks before reading the SOP. |
| [Anthropic tool search](https://www.anthropic.com/engineering/advanced-tool-use) | Discovers tool definitions on demand and uses examples to guide invocation. | Test a single visible inspect tool against exposing the whole command catalogue at startup. |

#### Let the agent follow a path without losing its place

| Tool and source | Interaction worth studying | Candidate for Parseltongue |
| --- | --- | --- |
| [GitNexus](https://github.com/abhigyanpatwari/GitNexus/blob/main/docs/mcp-reference.md) | Queries execution flows, traces symbols and maps a Git diff to affected processes. | Start from a changed line and show the nearest affected entry point alongside the direct caller. |
| [CodeGraphContext](https://github.com/CodeGraphContext/CodeGraphContext) | Offers symbol search, call chains and exported diagrams. | Give a reviewer one reproducible chain with expandable source locations. |
| [Joern](https://docs.joern.io/code-property-graph/) | Connects syntax, control flow and data flow in a property graph. | Preserve distinct relationship types behind a common identity. Expose only those needed for the question. |
| [CodeQL path queries](https://codeql.github.com/docs/writing-codeql-queries/creating-path-queries/) | Shows intermediate steps between a source and a destination. | Show the guard acquisition, call and release with a source span for each supported step. |
| [CodeSee](https://docs.codesee.io/docs/explore-your-map) | Opens folders selectively and hides unrelated files. | Collapse dependencies and generated code until they explain the selected behavior. |
| [CodeTour](https://github.com/microsoft/codetour) | Records and replays guided source walkthroughs. | Let another agent replay a short review path and identify any stale stops. |
| [GitDiagram](https://github.com/ahmedkhaleel2004/gitdiagram) | Starts with a repository overview and a narrated explanation. | Offer a short orientation for humans using the same source locations the agent receives. |
| [cargo-modules](https://github.com/regexident/cargo-modules) | Shows the internal structure of Rust crates. | Begin a Rust map with crates, modules and public entry points. |
| [cargo tree](https://doc.rust-lang.org/cargo/commands/cargo-tree.html) | Inverts dependencies and shows feature activation. | Explain which package enabled a feature and which downstream packages rely on it. |

#### Help the agent finish a change

| Tool and source | Interaction worth studying | Candidate for Parseltongue |
| --- | --- | --- |
| [Nx](https://nx.dev/docs/features/explore-graph) | Opens a focused project graph and shows affected tasks. | Turn the current diff into a small candidate set of Cargo checks and explain inclusion. |
| [Graphify](https://docs.graphify.com/cookbooks/pr-blast-radius) | Connects changed symbols with callers, callees and linked tests. | Bring related tests into the change review, including the missing assertion in the smoke example. |
| [CodeScene](https://codescene.io/docs/guides/technical/hotspots.html) | Prioritizes technical debt using development activity and code health. | Use recent change frequency as a tie-breaker for inspection, independently of semantic evidence. |
| [dependency-cruiser](https://github.com/sverweij/dependency-cruiser) | Validates dependency rules and reports violations. | Turn repeated review questions into named, replayable structural checks. |
| [rust-analyzer](https://github.com/rust-lang/rust-analyzer/blob/bf6b2099d6351c37039b01447a9bb64f9a54a586/crates/ide/src/runnables.rs#L201-L271) | Follows usages from a source position to find related tests. | Identify one test starting from the edit site, and show the reference path that connected it. |
| [cargo-nextest](https://nexte.st/docs/filtersets/) | Selects tests using package, dependency and test filters. | Return an exact runnable selection and show the scope it excludes. |
| [cargo-llvm-cov](https://github.com/taiki-e/cargo-llvm-cov) | Reports instrumented source coverage. | Distinguish a related test, an executed line and a checked outcome. Deleting the call is a stronger test of the assertion. |

### Which experience should we test first?

**Run a blind first-use trial before changing the graph schema.** Give fresh agents the issue text, a checkout and the same underlying evidence. Avoid naming Parseltongue or any command in the task. Otherwise the experiment gives away the discovery step.

| Arm | What the agent sees | What the comparison isolates |
| --- | --- | --- |
| A | Source tools and Cargo | Baseline for the actual edit |
| B | A plus today's CLI and skill | Whether an agent independently finds the current product |
| C | B with a task-based skill description and three worked examples | Whether discoverability alone fixes the problem |
| D | C plus a simulated inspect answer about the current code using the same evidence | Whether composing the answer changes the edit |

Record whether the agent invokes the product without a hint, time to the first correct location, whether it discovers the lock before editing, whether it catches deletion despite the green test, and whether it raises ordering as an open requirement. Include tasks where ordinary source search is sufficient. Use identical revisions and fresh contexts. Keep the person grading patches blind to the arm.

- **If C matches D**, ship the skill, help and examples first. Avoid building a new command.
- **If D improves correct edits**, implement the smallest useful part of the response. Start with the call, guard and effect on the current path.
- **If agents still miss the tool**, test a context suggestion triggered by a compiler diagnostic or workspace diff. Measure unnecessary suggestions on unrelated tasks.
- **If agents find it but choose the wrong method**, improve ranking and symbol resolution before adding new graph relations.

The rest of this document covers the evidence each experience needs and the longer-term Deterministic Compute vision.

### What can the graph establish?

**Can an agent tell the difference between calling an audit function and recording an audit event?**

In our own fixture, [FastCodec::encode](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/test-fixtures/fixture-2/codec-core/src/lib.rs#L40-L52) calls `audit_log(*guard)` when the audit feature is enabled. The [entire implementation](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/test-fixtures/fixture-2/codec-core/src/lib.rs#L71-L74) is `let _ = total_bytes;`. It discards the argument.

A perfect call graph can still lead an agent to tell a reviewer “auditing works.” The compiler can establish the call. The body tells us why the reviewer should reject that conclusion. **This is the first demo I would build.** Ask two questions about the same code and require two different answers.

| Question | Answer in this fixture | Decisive evidence |
| --- | --- | --- |
| Does the audit build contain a direct call from FastCodec::encode to audit_log? | Yes. | Selected build, resolved caller at line 48 and definition at line 72. |
| Does that function record the byte count before encode returns success? | No. Its body discards the count. | Read lines 72–74. An agent can cite the body today. Automatic effect checking would require a separate rule. |

These are candidate experiments against [v2.1.5](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/releases/tag/v2.1.5). The fixture makes no durability promise. The stronger question is a deliberately chosen test of what the tool can substantiate.

### The product decision

The [Deterministic Compute vision](https://github.com/deterministic-compute/explorations-202612/blob/14c10ffeb1ff2618256d24ed081c08c7c561b2b2/docs/deterministic-compute-master-prompt.md#current-vision) gives the person running the work authority over what must hold and which tradeoffs are permitted. For Parseltongue, start with the maintainer who has to approve an agent's patch. They want to know **which promise the patch could break, what changed underneath it, and what evidence would let them approve it**. [Explorations index](https://github.com/deterministic-compute/explorations-202612/blob/14c10ffeb1ff2618256d24ed081c08c7c561b2b2/docs/README.md)

Make a question reusable across revisions. An agent should be able to leave a reviewer a small record of what it checked. When the next agent changes a function, a feature, a dependency or the compiler, replay the question and show which part of the answer has to be established again.

| Moment | Maintainer chooses | Parseltongue returns |
| --- | --- | --- |
| Before editing | The behavior at stake, the Cargo invocation and which omissions are acceptable. | Effective scope, available evidence, missing producers and the cheapest check that could settle the question. |
| During review | Which change is under review and what counts as evidence. | A short chain from the changed fact to the caller, with file, span, producer and build on each link. |
| After verification | The required test, measurement or external receipt. | What the check observed, which artifact it exercised, and which claims remain open. |

An agent browsing for one likely caller can accept a sample. A maintainer deleting a public function needs all in-scope callers, including a statement of coverage. If the analyzer missed a target, the second question remains open. A row cap limits the display. It cannot relax the maintainer's requirement.

### The experiment that could change the roadmap

Keep the caller identical and change only what the callee promises. The graph can retain exactly the same caller and callee names throughout. Run this as a proposed controlled fixture, starting with the existing no-op.

| Variant | What changes | What a reviewer may conclude |
| --- | --- | --- |
| A · Discard | Existing body ignores the count. | The call exists. This function records nothing. |
| B · Enqueue | The callee hands the count to a queue and returns. | The queue may have accepted the item. A crash before flush can still lose it. |
| C · Confirm | The caller requires a successful persistence receipt for this operation before returning success. | Check receipt identity and error paths. Inject a failed flush and a receipt for the wrong operation. Both must prevent success. |
| D · Change the driver | Keep C’s caller and signature. Change the driver contract so success means submission. | Reopen the durability claim even if the caller, call edge and return type are unchanged. A trusted contract or a new failure test is required. |

**The hard case is C → D.** Track what a conclusion depended on, including the version of an external contract when one is supplied. A changed dependency invalidates the old justification. It does not by itself prove a bug. If the driver changes outside the recorded inputs, report the boundary of the check. An external effect needs evidence from the system that owns it. [Compiler evidence](https://github.com/deterministic-compute/explorations-202612/blob/14c10ffeb1ff2618256d24ed081c08c7c561b2b2/docs/journals/J6567-compiler-evidence-language-evolution.md) · [Change review](https://github.com/deterministic-compute/explorations-202612/blob/14c10ffeb1ff2618256d24ed081c08c7c561b2b2/docs/journals/J6568-infrastructure-change-review-journey.md) · [Premature replies](https://github.com/deterministic-compute/explorations-202612/blob/14c10ffeb1ff2618256d24ed081c08c7c561b2b2/docs/journals/J6569-verification-compiler-memory-disk.md)

The same question appears in all three proposed [workload operating systems](https://github.com/deterministic-compute/explorations-202612/blob/14c10ffeb1ff2618256d24ed081c08c7c561b2b2/docs/deterministic-compute-master-prompt.md#three-operating-systems). A broker must distinguish accepting a write from satisfying its replication policy. A checkout service must distinguish a lost reply from a failed reservation. An aggregation job must distinguish an exact total from the subtotal available when memory ran out. In each case, find the line that publishes success and work backwards to the evidence required there.

### Supporting capabilities

#### 1. Carry the build through every answer

**First release candidate.** Accept one shared `--build` selector on navigation queries. Let index return copyable IDs and the effective Cargo settings. Preserve unscoped queries and existing JSON for current callers. Keep the selector explicit so two agents can inspect different builds concurrently.

A build selection identifies packages, resolved features, target, platform and test mode. A snapshot identifies a particular source state, dependencies, toolchain, options and collection attempt for that selection. Keep those identities separate so an agent can repeat the same selection after an edit. Associate evidence with the exact binary only when its identity was captured.

- **Observed** — v2.1.5 returned both `page` at line 5 and `log_only` at line 7 for the pager's `alert`. Both rows were labeled correctly. The CLI rejected `--build`.
- **Acceptance** — live selects only `page`, default selects only `log_only`. Reverse index order, switch test modes and run two readers. Preserve downstream workspace callers in the same Cargo selection. Reject an unavailable ID with an actionable error.
- **Failure to avoid** — comparing the defining crate's label directly with every caller's label can silently drop callers in other packages.

#### 2. Make every empty answer explain itself

**First release candidate.** Distinguish a scoped miss, proven inactivity, ambiguous identity and missing coverage. Report freshness independently for each producer. Keep positive compiler evidence usable when analyzer coverage fails.

- **Observed** — v2.1.5 returned one compiler caller for `audit_log` and zero definitions with `default_features_only`. The embedded Linux rust-analyzer 0.3.3146 produced **0 → 2 → 0** SCIP occurrences across defaults → `codec-core/audit` → defaults. The middle pair was one use at line 48 and one definition at line 72.
- **Experiment** — configure the analyzer's SCIP symbol index with `{"cargo":{"features":["codec-core/audit"],"allTargets":false},"cfg":{"setTest":false}}`. Stage definitions and references per snapshot. Check diagnostics and broken builds independently before changing the default producer. The inspected LSIF path sets test and all-targets coverage directly. SCIP reads supplied Cargo settings. [LSIF](https://github.com/rust-lang/rust-analyzer/blob/bf6b2099d6351c37039b01447a9bb64f9a54a586/crates/rust-analyzer/src/cli/lsif.rs#L290-L303) · [SCIP](https://github.com/rust-lang/rust-analyzer/blob/bf6b2099d6351c37039b01447a9bb64f9a54a586/crates/rust-analyzer/src/cli/scip.rs#L39-L62)
- **Acceptance** — def, refs, callers and inspect agree in both build orders. A failed refresh keeps the last good snapshot identifiable as prior evidence. An old database with no scope key must disclose that gap.

#### 3. Make inspect the first stop

**Prototype before implementation.** Retain the focused verbs. Teach one short workflow in the agent SOP. The first command exists today. The flags on the next two are proposals. Run from [fixture-2](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/tree/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/test-fixtures/fixture-2).

```sh
parseltongue index --features audit --no-tests
parseltongue inspect audit_log --build audit:codec-core:lib --brief
parseltongue callers audit_log --build audit:codec-core:lib
```

An illustrative brief answer after candidate 2 succeeds could look like this.

```json
{
  "build": "audit:codec-core:lib",
  "definition": {"file": "codec-core/src/lib.rs", "line": 72, "source": "ra_scip"},
  "caller": {"name": "FastCodec::encode", "file": "codec-core/src/lib.rs", "line": 48, "source": "rustc_thir"},
  "tests": "not_indexed",
  "next": "Read the body at lines 72–74 before claiming an audit event was recorded."
}
```

The last sentence illustrates an agent's interpretation. Start by returning the body span and evidence. Test whether the agent can reach that conclusion unaided. On the replayed snapshot, section totals alone used 806 of 1,801 output bytes. Trial a 2 KiB brief response that keeps material uncertainty and truncation visible. Preserve full mode. When test data exists, try one related test with its reference path and validate it against Cargo's test listing. [How rust-analyzer finds related tests](https://github.com/rust-lang/rust-analyzer/blob/bf6b2099d6351c37039b01447a9bb64f9a54a586/crates/ide/src/runnables.rs#L201-L271)

#### 4. Compare one change at a time

**Alternative to the guided review.** Compare two explicit builds by simulating `parseltongue compare alert --from default:pager:bin:pager --to live:pager:bin:pager` using stored rows. Show the added call, removed call and both locations. Reverse the inputs and require the inverse result. Missing coverage cannot establish a removal.

Then try a four-build review. Let a maintainer change code and upgrade rustc together. Keep dependencies, features, target and workload fixed.

| | Old compiler | New compiler |
| --- | --- | --- |
| Old source | A · released baseline | B · compiler change alone |
| New source | C · source change alone | D · proposed release |

Compare A→B and C→D for compiler effects, A→C and B→D for source effects. If only D fails, investigate the interaction. A→D alone cannot assign responsibility. Record the MIR stage, relevant compiler remarks and observed tests separately. An absent optimization remark leaves the compiler's reasoning unknown. [Rustc query model](https://rustc-dev-guide.rust-lang.org/query.html) · [LLVM remarks](https://llvm.org/docs/Remarks.html)

#### 5. Recover concrete macro identities

**Independent accuracy experiment.** On the [small itoa fixture](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/test-fixtures/fixture-1/itoa/src/lib.rs#L49-L61), v2.1.5 returned zero for `impls u8`. Expanded rustc HIR and unstable rustdoc JSON exposed Integer and private::Sealed for u8, u16, u32 and u64. All eight rustdoc pairs shared the invocation at line 61. A control crate also exposed a doc-only function absent from production MIR.

Require eight distinct scoped pairs, zero invented u128 pairs and retained template provenance. Use rustdoc as a cross-check. Investigate declarations before paying for monomorphization, which answers which concrete instances code generation needs. [Rustc mono item collection](https://github.com/rust-lang/rust/blob/ef8773cab349795f5db32d06058778113a7af7cc/compiler/rustc_monomorphize/src/partitioning.rs#L1160)

### How we choose what ships

1. **Write the expected decision before the feature.** Capture the failing invocation, exact revision, allowed omissions, correct edit site, a plausible wrong answer and the check that distinguishes them. Include the no-op audit body as a trap for overclaiming.
2. **Test the workflow on paper.** Give fresh Astra sessions either source search and Cargo, those tools plus v2.1.5, or those tools plus a hand-assembled brief answer. Hold evidence constant for one run, then add configured analyzer facts to isolate the value of coverage. Returning reviewers replay known regressions. Keep eight unseen variations for fresh reviewers.
3. **Build only the winning parts.** Use pure selection and evidence rules in L1, scoped producer adapters and atomic DuckDB publication in L2, selectors and bounded output in L3. Keep records usable offline. Defer an event stream, a daemon and commands for individual compiler stages until a real task needs them.
4. **Verify the change under the original conditions.** Replay the original failure, test the fix, then change one assumption underneath it. Measure time until an independent reviewer reaches the correct decision. A faster wrong approval fails the trial.

#### Proposed decision thresholds

| Trial | Advance when |
| --- | --- |
| 24 navigation tasks across feature switches, identity, MIR and recovery | At least 20 correct within two navigation operations, including 7 of 8 unseen tasks. Zero confident wrong-build or stale-as-current claims. Count an unjustified unknown as a miss. |
| Eight patch tasks | The intended failing check passes and the alternate build stays healthy. Require at least baseline patch accuracy. Track setup time separately. |
| Brief output | Target 30% fewer median navigation operations on matched successes. Count file reads, searches, SQL and graph queries. Record cold indexing, warm p95, peak RAM and retained disk separately. |
| Six build comparisons | Keep the verb if it saves at least one median operation at equal or better accuracy. Otherwise publish the scoped query recipe. |
| Changed driver contract | A fresh reviewer reopens the old approval even with identical caller text. A missing receipt and a mismatched receipt both fail the proposed durability check. |

These are proposed gates. The v2.1.5 lookups and compiler probes above were measured. The new interfaces, agent comparison and driver experiments remain open.

**First cut** — test discovery and guided inspection on the audit example, then ask an independent agent to explain the slot and generation counterexample. Use build selection and explicit coverage to support those decisions. The longer-term test is whether a second agent can challenge the first agent's conclusion after the program, compiler or operating assumptions change.

---

# Part 9. Minimalist backlog draft

> Source: `docs/v216/minimalist-v216-backlog.md`. **Unapproved, and older than the recommendation in part 2.** It still puts the architecture map first. Copied in full. Only heading levels and links were changed.

**Status: draft for approval. The commands proposed here are not built.**

### The experience in one line

**See the real architecture of a Rust codebase, from the compiler, and zoom in. After an edit, see where that architecture changed.**

The same code and the same build should always give the same map. No AI draws it. The agent explains it, and a person decides whether it is right.

### What it is like today (v2.1.5)

We ran it on mini-redis, a small Redis server in about 3,600 lines of Rust.

| You do | You get |
|---|---|
| `parseltongue index` | A full index in about 11 seconds |
| `parseltongue inspect` | An error: it wants a symbol or a file |
| `parseltongue inspect "key expiration"` | Nothing found |
| `parseltongue inspect Db::set` | A long JSON answer about that one function |

**You must already know a name before you can ask anything.** No command says "here is how this system fits together".

### The experiences we want, in order

| # | Experience | The user should feel |
|---:|---|---|
| 1 | **Show me the architecture** | "I can see the parts and who calls whom." |
| 2 | **Let me zoom in** | "I clicked an arrow and reached the exact lines behind it." |
| 3 | **Show me when the architecture changes** | "My edit added an arrow that was not there before." |

One rule covers all three: **never let a gap look like a pass.** The map says which builds and which kinds of call it does not cover.

### The map is already in our data

We drew this from the saved compiler facts with one hand-written query. The numbers are places in the source that make a direct call.

| From | Calls into |
|---|---|
| **programs** (`src/bin`) | clients 8, server 1 |
| **clients** | cmd 13, frame 12, connection 9 |
| **server** | shutdown 3, cmd 2, connection 2, db 2 |
| **cmd** | frame 34, parse 15, connection 9, db 4, shutdown 1 |
| **connection** | frame 2 |

- **It repeats.** Two clean rebuilds of the same code gave the same map, byte for byte.
- **It shows change.** We added a function that made the client read the database directly. The code compiled, and one new row appeared:

```text
new arrow   clients -> db   3 calls   first at src/clients/client.rs:511
```

That is a useful edit report without comparing every line. It shows a change in shape, not whether the change is correct.

**What this map leaves out:** calls through trait objects and function pointers, data passed between tasks, tests, and builds we did not index. It is one small project, so it does not show that the map stays readable on a large one.

### What it could look like

```text
MOCKUP
$ parseltongue map

programs   -> clients, server
clients    -> cmd, connection, frame
server     -> cmd, db, connection, shutdown
cmd        -> db, connection, frame, parse, shutdown
connection -> frame

Covers       direct calls, default features, library and programs
Not covered  tests, the otel feature, calls through trait objects
Next         parseltongue map cmd db
```

### Backlog

| Order | Item | Done when |
|---:|---|---|
| 0 | **Try the map by hand** on one larger project | Someone new to the code can explain how it fits together in five minutes, and does better than with the file tree and README. If not, stop here |
| 1 | **`map`**: crates and modules | The same code and build always give the same map, and every arrow has a count |
| 2 | **Zoom**: `map cmd db` | Each arrow opens to the functions and exact lines behind it |
| 3 | **Coverage line** | A failed build, an old index or a skipped target is always named |
| 4 | **Map changes**: before and after an edit | The client-to-database example shows exactly one new arrow. This needs a saved "before" map, because each index replaces the last |

### Not in v2.1.6

| Idea | When it comes back |
|---|---|
| Architecture rules, such as "clients never call db" | Next. The map gives people something to approve |
| Clickable picture | After the text map is clear |
| Changes inside a function, such as a deleted call or a lock | After map changes prove useful |
| "A before B" promises, such as sync before "saved" | After architecture rules work. Needs new compiler facts |
| Search from a phrase | If the map does not help people find the right place |
| Ownership after failure, matching real runs | Later |
| Other languages, or a new language | Not planned |

### Why this might be wrong

- **Drawing module maps is not new.** Codebase Memory already gives an architecture summary. Ours must win by being exact, repeatable, and open about gaps.
- **Large projects may turn into a hairball.** Item 0 tests this before we build.
- **We have not watched programmers use it.** That they want the map first is our belief, not a finding.

---

# Part 10. What the ten research reports cover

These reports are about 54,000 words together, so they are summarized and linked here. `candidates.md` in part 8 already draws on them.

## Five reviews of Rust systems problems

| Report | Main question |
|---|---|
| [What survives a Rust error?](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/v216/agent-0-rust-idioms.md) | After an `Err`, what did the caller get back, and what does the operation still hold? |
| [Memory and control](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/v216/agent-1-memory-control.md) | What must be true before this line runs? |
| [Compiler trust](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/v216/agent-2-compiler-trust.md) | Does a returned `Ok` mean the write happened? In the test, a build with no write returned the same value |
| [Developer journeys](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/v216/agent-3-developer-journeys.md) | Can the next maintainer tell why a change was safe? |
| [Runtime failures](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/v216/agent-4-runtime-failures.md) | What is still happening after Rust returns `Err`? |

## Five surveys of existing tools

| Report | Useful finding |
|---|---|
| [Code graphs for agents](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/v216/agent-0-graph-assistants.md) | A clean function body can still have an out-of-date caller, so both need checking |
| [Compiler and search indexes](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/v216/agent-1-semantic-indexes.md) | Finding a name, proving a call and proving a write are three different answers |
| [Data and control flow tools](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/v216/agent-2-flow-queries.md) | CodeQL, Joern and Flowistry already follow values. Flowistry stays inside one function |
| [Architecture tools](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/v216/agent-3-architecture-graphs.md) | `rustograph`, `crawk` and `cargo-modules` already draw Rust structure. The first two also check rules |
| [Commercial platforms](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/caf2dc164c6eb81c2af1bbd9953f05e916880fc9/docs/v216/agent-4-commercial-platforms.md) | Good tools refuse to call an answer complete when they cannot know |

## Background: Wandlore

Several notes mention Wandlore. It is a set of design notes for a possible new language in which the system map is the program. Parseltongue borrows its questions, such as "who owns this buffer?" and "what if the machine stops here?". It does not plan to build that language. Part 6 has the ideas taken from it.

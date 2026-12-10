# eval02 journal — Can code navigation improve Rust repairs?

10–11 December 2026 · Branch `eval02`

## Three fresh issues with per-call logging

GNU grep and Codebase Memory each passed 3/3 on async-trait #227, bincode #217 and tracing #1619. The combined setup passed bincode and tracing. On async-trait, Codebase Memory found the source, but the compiler CLI exited 1 after discovering zero targets in the procedural-macro crate. Requiring a compiler row before editing therefore prevented a repair the other setups made. On bincode and tracing the combined agents progressed from a compiler lookup to edits on turns 8 and 6 respectively. Both first rows were in relevant files but concerned different methods from those that needed changing. This round demonstrates the cost of enforcing compiler evidence where target coverage is missing and the difference between recording a lookup and establishing that it helped. [Results, nine traces, patches and replay](native-pilot/traced/README.md)

The user-level Parseltongue skill installed before this round taught the 1.7.2 HTTP interface. The v2 navigation skill is now also installed for future sessions. Both directed experiments explicitly supplied the repository’s v2 skill and embedded SOP to combined agents. The compiler runs as an ordinary executable independently of skill installation.

## First native follow-up

The 11 December follow-up ran all nine attempts on this Mac. GNU grep, CBM, and CBM with Parseltongue each passed Chrono and missed Clap and Bytes. None of the combined-arm solvers invoked the compiler CLI. The feature-gated pager did produce distinct compiler edges, independently confirmed by both binaries. The report includes the controls, budgets, patches, per-action receipts and a one-command replay. [Native pilot results](native-pilot/README.md)

## 11 December directed replication

We gave the three setups explicit navigation assignments and supplied the combined agents with the v2 skill and the binary’s SOP before their first model action. All three queried Codebase Memory and retrieved compiler evidence. They repeatedly indexed unchanged source and reached the request budget without editing. The grep and CBM arms each resolved Chrono. This changes the practical question from how to trigger a tool to how to carry a useful finding forward into an edit and test. [Directed results, infrastructure retries and replay](native-pilot/assigned/README.md)

### Where the repair loop stopped

In the directed Chrono and Clap runs, all five repeat index calls came while the previous successful compiler lookup was still visible in the model’s last five action/result pairs. For example, Clap had already found the call to `spec_vals` at `src/output/help.rs:329`. It could then read the formatting code, edit it and test how a default value appeared in help. It indexed the same build again. This rules out a forgotten lookup as the sole explanation for those five calls. The runner kept repeating the original prerequisite and stopped reminding the model about navigation once it succeeded. It never gave the agent a persistent record of the completed step and the source location. [Assigned runner](native-pilot/solver.py) · [Action receipts](native-pilot/assigned/results.json)

The full guide occupied 13,569 bytes. In the last Chrono request the runner considered, the five retained tool observations alone occupied 23,852 bytes after removing duplicate copies of the guide. The budget check added those bytes to 71,259 tokens already used and reserved another 5,000 for the response. That subtotal already exceeded 100,000 before the issue and instructions were counted. The agent had permission to edit before the cutoff and had attempted zero edits. A follow-up should save the first useful location across turns, prompt for an edit or a focused test there, and use a tokenizer to budget the next request. Keep the full SOP available on demand. The present runs cannot isolate how much each change would help.

### Local CLI loading check

The benchmark invoked the pinned development binary by absolute path. In a separate shell check, that binary initially had no command on `PATH`. After making the same binary available by name, a fresh pager checkout indexed with both the default features and `--features live`. Both reports showed `cbm_indexed: true`. The compiler lookup found `log_only` for the default configuration and `page` for the live configuration, matching the two executables.

On this Mac the default `cbm list_projects` also reported a daemon coordination error through both Parseltongue and standalone Codebase Memory. With a dedicated cache **and** a dedicated, short runtime directory created first, the same query succeeded without interrupting other sessions. Changing only the cache directory failed. The scored runs already used private directories and returned compiler rows in all three cases.

## 10 December rehearsal and protocol

**All three solvers fixed the ripgrep issue in our rehearsal.** We also verified that Parseltongue could identify which of two candidate calls rustc compiled for a particular feature set. Whether that information helps an agent fix more real issues, or reach the same fix at lower cost, remains open. The next experiment has three pinned issues and nine planned submissions. At this checkpoint, none of those nine has been run. [Rehearsal and replay](README.md) · [Pilot protocol](benchmark-selection.md)

## What we ran on eval02

We branched from updated `main` at `8419edc9d` and gave three fresh `gpt-6.2-astra` sessions the same ripgrep source and issue. With `--multiline --replace`, the program printed lines beyond the intended replacement. Every solver could edit, build, and run visible tests. The first setup used **ripgrep (`rg`)** for text search. The second and third also retained `rg`. [Rehearsal design](README.md#one-swe-bench-multilingual-issue)

| Navigation offered | What the solver reported using | Hidden named regression |
|---|---|---|
| `rg` and source reads | `rg` and reads | Passed |
| Above plus Codebase Memory MCP (CBM) | `rg`, reads, CBM indexing, search, and tracing | Passed |
| Above plus Parseltongue | `rg` and reads | Passed |

At `cec6632b3` we saved the three distinct patches and the native grader. On macOS arm64, `regression::r2208` failed on the unchanged source and an applicable README-only patch. It passed on the reference fix and each submission. The dataset lists zero pass-to-pass tests for this issue. It was a familiar pilot issue, the shared host relied on instructions to separate the solvers, and comparable time, token, and cost measurements were unavailable. One pass each establishes a tie on this check. It leaves the reasons for skipping a tool unknown. [Grades and patch hashes](ripgrep/grades.json) · [Replay script](ripgrep/replay.py)

## What we learned from the separate 43-issue experiment

The private SWE-bench Multilingual sweep compared CBM with CBM plus two restricted Parseltongue actions. During repair, the agents could search and edit source. They could neither run visible tests nor select features, issue arbitrary SQL, or rebuild the compiler graph after an edit. A patch submitted under those conditions tells us little about an agent following the shipped SOP. [Field journal at the reviewed commit](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/2e37e8bc6a35730cf2704823917e402ef721a6ab/docs/journal/2026-12-10-rust-repair-experiment.md)

At the journal’s **14:02 UTC checkpoint**, the primary grader validated controls on 12 of 43 issues. The paired submissions had a different tally: both patches passed on three issues, three pairs were ungradable, and 37 pairs awaited grading. All six passing submissions used zero graph queries. Ripgrep #2209 passed its one regression. Tokio #6752 passed one regression and 32 tests expected to stay green. For Ruff #15626, a missing dependency initially prevented testing. Restoring it and replaying the **same patches** produced passes on both regressions and all 34 other required tests. Reading an issue, submitting a patch, and grading it are separate milestones. The repeated ripgrep issue counts once within each experiment. [Grader controls and replay](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/2e37e8bc6a35730cf2704823917e402ef721a6ab/docs/journal/2026-12-10-rust-repair-experiment.md#why-the-patch-grades-still-mean-something)

## How the shipped tools work together

The CLI, row types, storage interfaces, and Rust adapter form the four-crate workspace. The distributed binary includes CBM. Its structural graph gives an agent symbols, callers, candidate callees, and snippets. During `parseltongue index`, the Rust adapter also extracts typed calls from THIR and compiler-generated operations from MIR per Cargo target and feature set. The adapter stores the rows in DuckDB for read-only SQL. The index report matters because a broken build can yield a rust-analyzer overlay or preserve older compiler evidence. [Architecture trace](README.md#what-the-compiler-adds) · [Operating guide](../parseltongue-sop/SOP.md)

In a fresh pager checkout, CBM traced `main → alert` and found two candidate callees of `alert`. The snippet showed the feature guards. We queried the compiler edges, then independently ran the two configurations. [Fixture source](../fixtures/pager/src/main.rs)

| Build | Compiler edge | Observed stdout |
|---|---|---|
| Default | `alert → log_only` | `LOG ONLY` |
| `--features live` | `alert → page` | `PAGE` |

A source reader could also work out both answers. What Parseltongue supplied was a queryable edge attributed to each build. The smoke check used a v2.0.1 development binary with external CBM 0.12.1. In a repair, the useful question is whether resolving that ambiguity changes the file edited or the test run. [Repair decision guide](../master%20learning%20doc.md)

## What changed in the CLI and SOP

We published the embedded guide on `main` at `bf87ae4f2`. Every invocation points to `parseltongue sop` on stderr, and index reports and successful SQL responses also carry `agent_sop` in JSON. The command prints the guide offline. Setting `PARSELTONGUE_SOP=full` includes the guide with each response while keeping stdout usable by scripts. At `3e7068da4` we made the bundled CBM workflow explicit: find the symbol, trace both directions, check coverage, read the call site, then query the compiler if the build configuration affects the decision. [Permanent SOP](../parseltongue-sop/SOP.md#use-the-bundled-codebase-memory-mcp-and-compiler-together)

All nine CLI integration tests passed when the guide was added. All four documented SQL examples ran against a fresh index. The wider workspace check also exposed five adapter failures on this host: one SQL timing assertion and four fixture-parity assertions. All five reproduced on unchanged `main`. For the pilot, expose the SOP command in the initial tool inventory. A response footer can help only after the first invocation. Give both CBM setups the same usage card and coding instructions. The installed 1.7.2 runner skill targets an older interface. [CLI integration tests](../../crates/parseltongue-cli-dispatcher-binary/tests/d04_v2_cli_e2e.rs) · [Skill selection](README.md#the-study-that-could-support-an-advantage)

## Which benchmark and what counts as a win

At `eb037204b` we chose **Rust-SWE-Bench**, with 500 test-graded repository tasks across 34 Rust projects. SWE-bench Multilingual’s 43 Rust issues remain useful for historical comparisons, but earlier work had exposed members of that pool. RepoQA would answer a narrower question about finding a function from a description. XRepoTest would measure the quality of a generated test through execution and mutation testing. For the repair pilot we selected one issue by a deterministic hash within each of three fresh repositories, before reading the descriptions. [Benchmark alternatives, selection rule, and pinned revisions](benchmark-selection.md)

| Rust-SWE-Bench issue | Change requested |
|---|---|
| `chronotope__chrono-711` | Make conversion from a naive date-time to a zoned date-time easier to use. |
| `clap-rs__clap-2135` | Control how default values appear in CLI help. |
| `tokio-rs__bytes-186` | Support trait objects for buffer operations. |

At `49f1e9b42` we settled on **three distinct navigation setups**. The first uses ordinary GNU `grep`. The second uses CBM alone, including its native text search. The third uses the same CBM plus the actual Parseltongue CLI and full SOP. Everyone gets the same source reads, edits, Cargo/rustc, and visible tests. Comparing the second setup with the first measures the switch from grep to CBM. Comparing the third with the second measures the added compiler tooling and guide together. Isolating the guide’s individual effect would require a separate study. [Three-setup protocol](benchmark-selection.md#three-issues-three-tool-setups)

Before running solvers, validate the base, applicable wrong patch, and reference fix in each pinned grader. Give each solver a fresh checkout and enforce its navigation inventory. Randomize setup order per issue, start graphs cold, and apply the same proposed limits of 30 minutes, 50 model calls, or 100,000 cumulative tokens, whichever comes first. Keep grading tests, reference fixes, and other submissions outside the solver environment. Record each patch hash, grade, actual tool calls, total time and tokens, including indexing and repeated guide text. If a grader fails, retain the submission and replay it after the environment is repaired. [Grading workflow](benchmark-selection.md#workflow-for-a-graded-repair)

The first results table should report all nine attempts, including ties, tool non-use, and ungradable patches. A pass unique to the combined setup would be a reason to inspect its trace for the compiler fact that changed the repair. Equal pass counts with higher cost would also be informative. Three issues can reveal either outcome. A claim about typical Rust repairs needs a larger preselected sample.

# Which benchmark to run after shipping the CLI guide

**Use Rust-SWE-Bench for the next repair pilot.** It provides 500 real repository tasks from 34 Rust projects, pinned base commits, and a Docker-based patch grader. Rust is the language for which Parseltongue supplies compiler-derived evidence. Three selected issues offer a small way to check whether agents discover the new SOP, apply its advice, and submit passing fixes. This document records a proposed run. It contains no new benchmark scores. [Authors’ harness](https://github.com/GhabiX/Rust-SWE-Bench/tree/f2dcd3dfd019fd27169b155a18ddbeb8ce6b6e90) · [Dataset revision](https://huggingface.co/datasets/user2f86/rustbench/tree/25020a91c4bba218e4a143ff315d93beb328c78b)

## Three issues, three tool setups

Build the Parseltongue binary from `3e7068da450eefae2e4788768ed3ace8366818ab`. Save its binary hash with the benchmark configuration so the embedded guide and compiler queries can be reproduced together. [SOP in the pilot build](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/3e7068da450eefae2e4788768ed3ace8366818ab/docs/parseltongue-sop/SOP.md)

Each issue receives three fresh sessions. For continuity with the first rehearsal, use one pinned deployment of `gpt-6.2-astra` at the same reasoning setting. Record the serving revision if the provider exposes it. Give all three the same issue, machine resources, dependency cache, directory listing, bounded file reads, editor, Cargo/rustc and visible tests. Only the repository navigation tools vary. The earlier ripgrep rehearsal used `rg` and is separate from this pilot.

| Setup | Code navigation available |
|---|---|
| 1. Ordinary grep | GNU `grep` in the Linux solver image. Record its version. |
| 2. Codebase Memory MCP | CBM as the search interface, including its native text search, structural queries, traces, snippets and coverage checks. |
| 3. Codebase Memory MCP and Parseltongue | The same CBM operations plus the actual Parseltongue CLI, feature selection, re-indexing after edits, schema, SQL and the embedded SOP. |

Give the model a neutral tool inventory before its first action. For setup 3, name `parseltongue sop` and set `PARSELTONGUE_SOP=full` to evaluate the shipped tools with the full guide. Match the standalone CBM binary to the companion in setup 3 by digest, index options and available queries. Supply the same CBM usage card in both. Classify `parseltongue cbm trace_path` as a CBM action. Record a compiler query separately from CBM use or automatic CBM indexing. Let the model choose whether it needs a graph.

| Issue | Public task | Base commit |
|---|---|---|
| `chronotope__chrono-711` | Make the conversion from a naive date-time to a zoned date-time easier to use | `13e1d483657a2e4d0f06a8692432cb90c4e98e9a` |
| `clap-rs__clap-2135` | Control how default values appear in help text | `49f857166fe7b2d8abf9ccf8d4d89be072fce550` |
| `tokio-rs__bytes-186` | Support trait objects for buffer operations | `86c83959dc0f72c94bcb2b6aa57efc178f6a7fa2` |

The three repositories cover date/time, CLI parsing and buffers. All three are outside the seven repositories in the earlier SWE-bench Multilingual Rust evaluation. Within each repository, select the ID with the smallest SHA-256 digest of UTF-8 `eval02-sop-v1/<instance_id>` with no trailing newline. Selection used only repository, ID and base commit. The public descriptions were read afterward. The published file has 500 rows in its split named `train`, with SHA-256 `70dbae3490ee1ec9876359bd5b0e437a6e15aaa7342d4851d50f32e1746426c3`. Keep answer patches, test patches, grader logs and later commits outside solver checkouts. [Pinned dataset file](https://huggingface.co/datasets/user2f86/rustbench/blob/25020a91c4bba218e4a143ff315d93beb328c78b/data/train-00000-of-00001.parquet)

## Workflow for a graded repair

1. **Validate the grader.** Use a Docker-capable worker with the pinned harness and images. On each issue check that the unchanged base and an applicable docs-only edit fail the designated regressions, the reference patch fixes them, and the required pass-to-pass tests stay green. An unavailable dependency or ambiguous test output leaves the issue ungradable. Record and repair infrastructure separately before interpreting results. [Harness setup and evaluation](https://github.com/GhabiX/Rust-SWE-Bench/tree/f2dcd3dfd019fd27169b155a18ddbeb8ce6b6e90#evaluation)
2. **Enforce the inventories.** Give the solver structured actions for listing, reading, editing, building, testing and its assigned navigation tools. Keep unrestricted shell, alternate repository search commands, future commits, network, grader material and other arms' logs outside that interface. Support normal Cargo and rustc workflows in all setups. Before scored sessions, exercise allowed and disallowed search calls on a disposable checkout, including native CBM text search and setup 3's real `index --features` and `sql`. Retain tool call logs to audit which interface actually ran.
3. **Run peers under equal budgets.** Start from identical clean sources with cold graphs and equally staged dependencies. Randomize arm order per issue. Use a fresh session per attempt, with the same limit of 30 minutes, 50 model calls or 100,000 cumulative input and output tokens, whichever comes first. These are proposed pilot limits. Include indexing and every copy of the guide delivered to the model. Allow each agent to reproduce the symptom, inspect source, edit, run visible tests and submit one patch. No forced graph call. Keep zero-use attempts.
4. **Grade and explain.** Apply each saved patch in a clean, separate grader with a distinct run ID. Record the patch hash and test outcomes. Publish a row per issue showing resolved, unresolved or ungradable for each setup. For each pair, count wins in each direction and ties. Also report tokens, total elapsed time, indexing time, tool successes and failures. If a query changed the next edit or test, show the query result and subsequent action. Distinguish a guide delivered, a guide command invoked, and a compiler result actually consulted.

Setup 2 versus 1 compares replacing ordinary grep with CBM for navigation. Setup 3 versus 2 tests what the compiler CLI and its SOP add to the same CBM. That second comparison includes the cost of the guide and cannot isolate the prose's effect. Three issues yield nine attempts and establish pilot feasibility. Broader conclusions need a larger, prospectively chosen sample and paired uncertainty estimates. Freeze the per-issue comparison before examining outcomes.

As a separate capability check, ask which function `alert()` calls in the pager fixture under default and `live` builds. The source and CBM expose two candidates. Compiler evidence can identify a call per build. Run both binaries to verify the answers. This check explains a possible mechanism and is scored separately from issue repairs.

## Other benchmarks considered

| Candidate | What it measures | When to choose it |
|---|---|---|
| SWE-bench Multilingual, Rust subset | Test-graded patch resolution on 43 Rust issues across seven repos | Useful for historical comparison. Prior local work already explored issues from this pool. [Official breakdown](https://www.swebench.com/multilingual.html) |
| RepoQA, Rust function search | Find a function from a natural-language description | Useful for locating code, independently of editing or the ability to compile a fix. The published task supplies code in the prompt. Report a checkout-and-tools adaptation as RepoQA-derived. [Paper](https://arxiv.org/abs/2406.06025) · [Scorer](https://github.com/evalplus/repoqa#compute-scores) |
| XRepoTest, Rust | Generate a test for a given function. Its evaluator uses Cargo and mutation testing | Useful when the question is whether the agent understood the function well enough to detect a behavior change. The grade concerns test quality. [Evaluator and Rust support](https://github.com/solis-team/XRepoTest#-benchmark-overview) |

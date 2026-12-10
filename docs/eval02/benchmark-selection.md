# Which benchmark to run after shipping the CLI guide

**Use Rust-SWE-Bench for the next repair pilot.** It provides 500 real repository tasks from 34 Rust projects, pinned base commits, and a Docker-based patch grader. Rust is the language for which Parseltongue supplies compiler-derived evidence. Three selected issues offer a small way to check whether agents discover the new SOP, apply its advice, and submit passing fixes. This document records a proposed run. It contains no new benchmark scores. [Authors’ harness](https://github.com/GhabiX/Rust-SWE-Bench/tree/f2dcd3dfd019fd27169b155a18ddbeb8ce6b6e90) · [Dataset revision](https://huggingface.co/datasets/user2f86/rustbench/tree/25020a91c4bba218e4a143ff315d93beb328c78b)

## Three issues, three tool setups

Build the Parseltongue binary from `bf87ae4f299d2e11d8d852da12c7393426a73b14`. Save its binary hash with the benchmark configuration so the embedded guide and compiler queries can be reproduced together. [SOP in the pilot build](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/bf87ae4f299d2e11d8d852da12c7393426a73b14/docs/parseltongue-sop/SOP.md)

Each issue receives three fresh sessions. For continuity with the first rehearsal, use one pinned deployment of `gpt-6.2-astra` at the same reasoning setting. Use the same issue text, time and token budgets, CPU, RAM and dependency cache in every setup. Record the serving revision if the provider exposes it. All three have the same editor, Cargo/rustc, visible tests and source reads. All may use `rg`. Give each session a neutral inventory of its available tools before its first action. A footer cannot help an agent discover a CLI it has never invoked.

| Setup | Code navigation available |
|---|---|
| 1. Grep | `rg` and source reads |
| 2. Codebase Memory MCP | Setup 1 plus CBM symbol search, call tracing and coverage checks |
| 3. Codebase Memory MCP and Parseltongue | Setup 2 plus the pinned Parseltongue binary, compiler indexing, schema, SQL and the embedded SOP |

For this pilot, set `PARSELTONGUE_SOP=full` in setup 3 and name `parseltongue sop` in its tool inventory. This tests the full-guide experience as a whole. Let the agent decide if and when to invoke either graph. Use identical CBM versions and instructions in setups 2 and 3. Charge cold indexing and every copy of the guide passed to the model against the same budgets. Record the actual bytes sent if the runner truncates stderr.

| Issue | Public task | Base commit |
|---|---|---|
| `chronotope__chrono-711` | Make the conversion from a naive date-time to a zoned date-time easier to use | `13e1d483657a2e4d0f06a8692432cb90c4e98e9a` |
| `clap-rs__clap-2135` | Control how default values appear in help text | `49f857166fe7b2d8abf9ccf8d4d89be072fce550` |
| `tokio-rs__bytes-186` | Support trait objects for buffer operations | `86c83959dc0f72c94bcb2b6aa57efc178f6a7fa2` |

The three repositories cover date/time, CLI parsing and buffers. All three are outside the seven repositories in the earlier SWE-bench Multilingual Rust evaluation. Within each repository, select the ID with the smallest SHA-256 digest of UTF-8 `eval02-sop-v1/<instance_id>` with no trailing newline. Selection used only repository, ID and base commit. The public descriptions were read afterward. The published file has 500 rows in its split named `train`, with SHA-256 `70dbae3490ee1ec9876359bd5b0e437a6e15aaa7342d4851d50f32e1746426c3`. Keep answer patches, test patches, grader logs and later commits outside solver checkouts. [Pinned dataset file](https://huggingface.co/datasets/user2f86/rustbench/blob/25020a91c4bba218e4a143ff315d93beb328c78b/data/train-00000-of-00001.parquet)

**Run and interpret.** Use a Docker-capable worker. The authors recommend x86-64, at least 120 GB of free storage, 16 GB RAM and eight cores. Before launching model sessions, confirm that each base fails the issue-specific checks and the reference patch passes in the grader. Check that each assigned tool can run on the relevant base. Preserve unsupported tooling and infrastructure failures in the results. Give each arm a separate clean checkout, randomize arm order within issue and use a distinct grade ID per patch. [Harness setup and evaluation](https://github.com/GhabiX/Rust-SWE-Bench/tree/f2dcd3dfd019fd27169b155a18ddbeb8ce6b6e90#evaluation)

Nine submissions yield three matched comparisons. Publish each issue's pass/fail for all three. Setup 2 versus 1 estimates the change from adding CBM. Setup 3 versus 2 estimates the change from adding Parseltongue with its SOP. Record tool calls, guide delivery and subsequent actions, input and output tokens, wall time including indexing, and failures. Delivery establishes that the model received text. A subsequent query that uses the advice gives stronger evidence about its behavior. This design cannot isolate the guide's effect from the compiler tool. Three issues test the workflow and can reveal specific wins or failures. A general superiority claim requires a larger, preselected sample and paired uncertainty estimates.

## Other benchmarks considered

| Candidate | What it measures | When to choose it |
|---|---|---|
| SWE-bench Multilingual, Rust subset | Test-graded patch resolution on 43 Rust issues across seven repos | Useful for historical comparison. Prior local work already explored issues from this pool. [Official breakdown](https://www.swebench.com/multilingual.html) |
| RepoQA, Rust function search | Find a function from a natural-language description | Useful for locating code, independently of editing or the ability to compile a fix. The published task supplies code in the prompt. Report a checkout-and-tools adaptation as RepoQA-derived. [Paper](https://arxiv.org/abs/2406.06025) · [Scorer](https://github.com/evalplus/repoqa#compute-scores) |
| XRepoTest, Rust | Generate a test for a given function. Its evaluator uses Cargo and mutation testing | Useful when the question is whether the agent understood the function well enough to detect a behavior change. The grade concerns test quality. [Evaluator and Rust support](https://github.com/solis-team/XRepoTest#-benchmark-overview) |

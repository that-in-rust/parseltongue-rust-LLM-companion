# Does Parseltongue help the same model fix more Rust bugs?

**11 December update.** On three fresh Rust issues, GNU grep and Codebase Memory each resolved all three. Codebase Memory plus required Parseltongue resolved two. The third repository exposed a procedural-macro target coverage gap. [Nine tool traces, results and replay](native-pilot/traced/README.md) · [First pilot](native-pilot/README.md)

We compared three tool setups on one real ripgrep issue. All three independently produced patches that passed the issue’s native regression. The solver offered Parseltongue finished with text search and direct reads. We also checked what extra information Parseltongue exposes on a small Rust program with two feature configurations. The issue measures a repair outcome. The fixture lets us check a compiler-derived answer against a running program.

The [eval02 investigation journal](eval02-rust-repair-journal.md) connects this rehearsal to the bundled CBM workflow, the separate 43-issue checkpoint, and the proposed GNU grep comparison.

The [eval02 backlog](backlog.md) tracks the fixes, their acceptance checks and the proposed schedule for the next runs.

## One SWE-bench Multilingual issue

Issue `burntsushi__ripgrep-2209` concerns `rg --multiline --replace` printing lines outside the expected replacement. We chose it because prior evaluation work had established a working native grader. The issue was already familiar to the study organizers. It is a pilot, with one attempt per setup. [Pinned dataset](https://huggingface.co/datasets/SWE-bench/SWE-bench_Multilingual/tree/846e647b9f33c0b51b739d005d13d85493c9af09/data)

| Setup | Navigation the solver reported using | Native regression |
|---|---|---|
| A. Text search and file reads | `rg` and direct reads | Passed |
| B. A plus Codebase Memory MCP | `rg`, direct reads, CBM index, symbol search and call tracing | Passed |
| C. B plus Parseltongue 2.0.1 | `rg` and direct reads | Passed |

Three fresh Codex sessions inherited the same `gpt-6.2-astra` configuration, with ultra reasoning effort. Each received only its own assignment, the same public issue, and a new local Git repository made from the base source. No parent conversation was passed. All three could edit, build and run visible tests. Graph use was optional. The prompts differed only in checkout paths and short descriptions of available tools. They asked for one submission within eight minutes. The machine enforced filesystem sandboxing, but access to each arm's materials and tools was instruction-scoped on a shared host. The available telemetry identifies the model alias. It leaves the serving snapshot, comparable token usage, cost and time unknown.

A separate native Cargo invocation on macOS arm64 graded each submitted patch in a fresh checkout at `4dc6c73c5a9203c5a8a89ce2161feca542329812`. The grader applied the pinned dataset's test patch and required Cargo to execute the exact named test, `regression::r2208`. This issue has one fail-to-pass test and zero pass-to-pass tests in the dataset. The unchanged code and an applicable README-only change failed the test. The dataset reference fix passed. Docker was unavailable on the host. [Grades and patch hashes](ripgrep/grades.json) · [Official SWE-bench grading procedure](https://www.swebench.com/SWE-bench/guides/evaluation/)

**Replay.** Obtain the pinned dataset file above and a local ripgrep Git repository containing the base commit. Check out that commit and run `cargo fetch --locked` there once to populate Cargo's cache. From the Parseltongue root, run the following command with those two paths. It regrades the saved submissions and all three controls. The script verifies the dataset digest and uses temporary checkouts and offline Cargo. [A patch](ripgrep/A.patch) · [B patch](ripgrep/B.patch) · [C patch](ripgrep/C.patch) · [Replay script](ripgrep/replay.py)

```sh
uv run --script docs/eval02/ripgrep/replay.py \
  --dataset /path/to/test-00000-of-00001.parquet \
  --base-repo /path/to/ripgrep
```

The three solvers' source trees had Git tree ID `971467dc62dfc2357560f3f9431e34401a32514d`. The public issue text SHA-256 was `157d4832e3c01a514183fc7fa1e75cc34db749d3075005ce5587b598b8705617`. The supplied Parseltongue executable's SHA-256 was `9abfdf8cfa1a1069e5c9f6bc932768189cd55076c3a05adcac02ec3a69924fd1`. It reported version 2.0.1 and resolved external companions. The local Codebase Memory CLI reported 0.12.1.

## What the compiler adds

The Cargo workspace at `8419edc9d` has four crates. The CLI dispatches `cbm`, `index`, `schema` and `sql`. During `index`, it launches CBM for structural navigation and the Rust adapter collects THIR calls and MIR evidence per target and feature configuration. The core crate defines rows carrying the relation, build identity, evidence source and span. The port crate defines read, write and diagnostic interfaces. The adapter persists build-specific rows to DuckDB and serves read-only SQL. When compiler extraction fails, the CLI attempts a rust-analyzer overlay and reports coverage. A prior snapshot or overlay can have different evidentiary value from a successful current compilation. The Codebase Memory trace and source agree on this path. [Workspace](../../Cargo.toml) · [Index orchestration](../../crates/parseltongue-cli-dispatcher-binary/src/main.rs#L153) · [Edge rows](../../crates/parseltongue-core-row-types/src/v2-graph-row-records.rs) · [Ports](../../crates/parseltongue-table-store-traits/src/v2-adjacency-query-port.rs) · [Storage](../../crates/parseltongue-v2-rustc-adapter/src/indexed_adjacency_store.rs)

We asked which function `alert()` calls in the existing pager fixture. An `rg -A 5` read shows both call sites with their complementary `#[cfg]` attributes. A one-hop outbound Codebase Memory trace from the exact `alert` symbol returns both `log_only` and `page`. Parseltongue successfully indexed each configuration, and one SQL query returned one compiler-attributed edge for each. We independently ran the executable in both configurations. [Fixture source](../fixtures/pager/src/main.rs)

| Cargo configuration | SQL target | Evidence source | Actual stdout |
|---|---|---|---|
| default | `log_only` | `rustc_thir` | `LOG ONLY` |
| `--features live` | `page` | `rustc_thir` | `PAGE` |

These two compiler rows matched both executions. A reader can also derive both answers from the source. What this demonstrates is a queryable build identity on each edge. It leaves comparative accuracy, speed, token savings and downstream repair gains on realistic tasks open.

To repeat, copy `docs/fixtures/pager` to a temporary directory, open it there and use a v2.0.1 binary. For the CBM comparison, index the fixture, find the `alert` function, and trace it outbound at depth one.

```sh
rg -n -A 5 '^fn alert\(' src/main.rs
parseltongue index .
parseltongue index . --features live
parseltongue sql "SELECT build_config, owner_short, target_short, relation, evidence_source FROM v2_edges WHERE owner_short='alert' ORDER BY build_config" .
cargo run --locked --offline --quiet
cargo run --locked --offline --quiet --features live
```

## The study that could support an advantage

1. **Use real Rust repairs.** SWE-bench Multilingual contains 43 Rust issues across seven repositories. Testing all three setups once takes 129 attempts. Existing eval01 work has already exposed members of this set. Report the full Rust subset transparently as an exploratory benchmark. Reserve a genuinely untouched set for confirmation if prompts, skills or tools are tuned on these tasks. Public issue exposure during model training also limits generalization. [SWE-bench language and repository counts](https://www.swebench.com/multilingual.html)
2. **Change one capability at a time.** Give all arms the same pinned model, base prompt, ordinary file tools, Cargo/rustc, visible tests, edits, dependency cache, hardware and enforced budgets. B adds CBM and C adds Parseltongue with the same CBM version. Never require an optional tool call to count a task. Randomize arm order per issue. Start each attempt in an isolated base checkout with no later Git history, outside network, previous attempts, hidden tests or grader access. Charge cold indexing to its arm and distinguish warm-index measurements.
3. **Grade outside the solver.** Run the official harness on a Docker-capable worker. Validate task images with an unchanged base, an applicable irrelevant patch and the reference fix. Keep issue-by-arm patch hashes, tool calls, usage, elapsed time and grader results, including infrastructure failures. Use distinct run IDs. The primary outcome is the paired difference in issues resolved by C and B. B versus A measures CBM's contribution.
4. **Report where the difference comes from.** Publish issues solved only by C, only by B, by both and by neither. Give the net change in percentage points and a paired uncertainty interval. With few discordant pairs it may be wide. Compare tokens, cost and total time on the same issues, including failures. Report graph availability and use separately. When patches tie but one setup is cheaper, the supported claim is an efficiency result. C versus B isolates the extra capability supplied by Parseltongue.
5. **Keep skill quality a separate question.** Use the installed `codebase-memory` skill for architecture discovery and coverage checks. For a scored run, give B and C the same neutral CBM instructions. Give C a short current v2 `index/schema/sql` guide. Omit the skill's unmeasured performance claim. The `run-parseltongue-1-7-2` skill describes a different release. Hold Rust coding skills constant across arms. Use `executable-specs` to freeze success criteria and `review-verify-debug` to check the grader controls. Later, compare instructions enabled versus disabled at fixed tool access to measure whether the skills themselves improve repair rates.

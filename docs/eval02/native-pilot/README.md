# Three Rust repairs on one Mac

This pilot compares three tool inventories on the same public Rust issues. Every attempt used a fresh `gpt-6.2-astra` session. The scored outcome is whether its submitted patch passed a native Cargo suite built from the benchmark's held-out test patch. [Issue selection and pinned upstream sources](../benchmark-selection.md)

**Each setup resolved one of three issues.** Every pair tied on all three primary grades. No solver in C invoked Parseltongue, opened its guide, or requested a compiler query. The run measures what happened when each inventory was offered. A repair advantage attributable to compiler evidence remains unmeasured.

| Native repair grade | GNU grep | CBM | CBM + Parseltongue |
|---|---|---|---|
| Chrono #711, time-zone conversion | Pass · 37,942 tokens | Pass · 68,868 | Pass · 35,139 |
| Clap #2135, whitespace in help text | Fail · 36,533 | Fail · 59,227 | Fail · 53,814 |
| Bytes #186, trait-object buffer access | Fail · 86,160 | Fail · 88,001 | Fail · 83,830 |
| **Issues resolved / total tokens** | **1/3 · 160,635** | **1/3 · 216,096** | **1/3 · 172,783** |

These three issues were fixed in advance from three different repositories. Bytes offered a compiler-sensitive trait question. Clap's help renderer offered a place to trace values between modules. Chrono named the source and destination types directly, making it a useful check on text search. Each issue received one attempt per setup. Tokens include provider-reported cumulative input and output across calls, including repeated context. The totals describe these nine sessions.

- **Chrono.** All three patches passed all 145 reference tests. Both CBM-equipped solvers used text search. The combined setup also ran a visible Cargo check without default features.
- **Clap.** Every patch edited help rendering and passed its own whitespace example. The benchmark also checks how *possible values* are displayed. Each candidate passed the same 77 tests and failed the same three held-out assertions. Both CBM-equipped solvers searched for `[default:` and then read `src/output/help.rs` and `tests/help.rs`.
- **Bytes.** All three budget-limited patches lacked part of the endian-accessor API expected by the held-out suite. On the separate public `Box<dyn Buf>` check, **grep and the combined setup passed, and CBM alone failed**. The combined solver used CBM text search and source reads and made no Parseltongue call, so the split cannot be attributed to Parseltongue.

The separate pager check below answers a different question. For a follow-up intended to measure compiler-guided repairs, select issues from the public descriptions that turn on feature selection, implementation dispatch or implicit conversions. Give all three peers the same concrete question to resolve before editing and record the source span, graph result or build/test that answers it. Keep tool choice voluntary when measuring adoption. If compiler use is required, label that run as a guided workflow and keep its scores separate.

A second run explicitly assigned the tools and required positive lookups before editing. All three combined agents used the compiler. [Directed replication](assigned/README.md)

## How the comparison worked

| Setup | Navigation available before the first action |
|---|---|
| A | GNU grep 3.12. The model could search literals or regular expressions and page the results. |
| B | Codebase Memory MCP 0.12.1. The same short usage card described text search, symbol search, traces, snippets and coverage. |
| C | B's card, operations and identical CBM binary, plus Parseltongue `sop`, `index` with feature selection, `schema`, `sql` and CBM passthrough. The inventory named the guide before the first action. `PARSELTONGUE_SOP=full` was active. |

All three received the dataset's public issue text, directory listing, bounded numbered source reads, the same editor and offline Cargo commands. The controller exported only the pinned source tree into each solver's working directory and kept Git history, answer patches, grading tests and other attempts outside it. We exercised the arm allowlists, denied access to a grader file and denied a connection to a live loopback listener. Graphs started cold. The registry cache and per-issue dependency lock were the same. Each arm used its own build target, graph state and test checkout. No repair or navigation skill was silently preloaded into an arm. The provider supplied the same default reasoning setting. It did not expose an immutable serving revision.

The local adaptation used macOS 14.6 on Apple Silicon with Rust and Cargo 1.90.0, package defaults, and the test targets below. The tests record what passes in this configuration. The upstream Linux images, historical dependency resolution, other targets and the complete published test lists would be required to report the authors' benchmark score. Several sessions and builds overlapped, so elapsed times include contention and are descriptive. Setup order followed grader and tool readiness.

The limits were 50 turns, 30 minutes and 100,000 cumulative input and output tokens per attempt. To stay within the token cap, the controller reserved the next prompt's UTF-8 byte count plus a response allowance before making a call. This conservative check can stop a session with tokens left. At that point the grader takes the latest saved edits. The model saw the issue, tool card and five most recent action/result pairs. The controller accepted one JSON action per turn. Invalid actions still consumed tokens. [Solver and exact prompt](solver.py) · [Offline environment](native.py)

## Grader controls

| Issue | Native targets | Unchanged and documentation-only controls | Published reference |
|---|---|---|---|
| Bytes #186 | Package library and integration tests, default features | Held-out integration tests did not compile because the expected endian accessors were missing | 72 passed |
| Chrono #711 | Package library tests, default features | Held-out library test did not compile because `and_local_timezone` was missing | 145 passed |
| Clap #2135 | `help` and `possible_values` integration targets | The same three assertions failed in each control. The other 77 passed | 80 passed |

A passing candidate must exit successfully and pass every named reference test in the chosen targets, including repeated names. An additional independent Bytes probe constructs a `Box<dyn Buf>`, reads a byte and verifies the remaining length. Both negative controls failed to compile that probe and the reference passed. The probe measures a narrower requirement from the public issue and is reported separately. [Probe source](bytes_object.rs)

Clap solvers added tests to the same file as the held-out tests. One candidate and the benchmark appended at the same location, which caused raw patch application to fail. For the scored replay of **every** Clap candidate, the grader restored the two integration-test files from the pinned base, then applied the benchmark test patch. This kept all production edits and gave each candidate the identical 80 tests. Each solver also ran its own newly added example successfully in its original checkout. Four solver worktrees needed the controller to re-export their final diffs after Git rejected an ignored path in the export command. The action logs and final trees were intact. No session received another model turn during export. The affected rows identify the recovered times. [Grader](grade.py) · [Per-attempt records](results.json)

## A compiler question the tools could distinguish

In the pager fixture, a GNU grep on `fn alert` showed two feature-gated calls. CBM's outbound trace returned both `log_only` and `page`. Parseltongue indexed the default and `live` configurations and attributed one `rustc_thir` edge to each build. Running the two programs independently printed `LOG ONLY` and `PAGE`. A reader could also deduce the answer from the feature gates. The compiler result identifies which call actually compiled and gives a source for that answer. [Fixture](../../fixtures/pager/src/main.rs) · [Commands and SQL](../../parseltongue-sop/SOP.md)

## Replay a saved patch

On an Apple Silicon Mac with the Command Line Tools, Rust 1.90.0, Git and `uv`, run from this directory:

```sh
uv run --with duckdb replay.py chrono A
```

Use `bytes`, `chrono` or `clap` and arm `A`, `B` or `C`. This command downloads the pinned public inputs, checks the dataset hash, uses the saved Cargo lock, and grades the published reference and saved patch in separate working directories. It requires no model call, Docker, paid VM or hosted runner. `--parquet PATH` reuses the dataset download. Chrono A was independently replayed through this entry point. [Replay script](replay.py) · [Nine candidate patches](patches) · [Dependency locks](locks)

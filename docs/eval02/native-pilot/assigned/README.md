# Directed three-tool repair comparison

We repeated Chrono #711, Clap #2135 and Bytes #186 on the same Mac with the same model, repository revisions, dependency locks and held-out tests as the first pilot. Each agent got a fresh source tree and model session. This time the prompt assigned a specific navigation workflow before the first edit. [Original voluntary pilot](../README.md) · [Exact assigned prompts and evidence checks](../guided.py)

**All nine agents used their assigned navigation tools.** Every C agent retrieved both a structural symbol and an issue-related row produced by rustc. Each then reached the next-request budget check with an empty patch. The grep and CBM agents each passed Chrono and missed Clap and Bytes.

| Held-out native grade | Only GNU grep | Only CBM | CBM + Parseltongue |
|---|---:|---:|---:|
| Chrono #711 | Pass · 47,966 tokens | Pass · 49,277 | Fail · 71,259 |
| Clap #2135 | Fail · 52,913 | Fail · 31,984 | Fail · 74,712 |
| Bytes #186 | Fail · 88,384 | Fail · 82,008 | Fail · 78,102 |
| **Resolved / tokens** | **1/3 · 189,263** | **1/3 · 163,269** | **0/3 · 224,073** |

The earlier inventory-only run scored 1/3 in each arm and saw zero Parseltongue calls. The directed C agents issued ten index commands and eight compiler lookups across three pristine checkouts. None edited a file. The gate had already been satisfied, but each agent repeated structural and compiler searches. The runner kept five action/result pairs in the conversation window and repeated the assignment in every request. Its conservative byte reservation stopped the C sessions at 71k–78k cumulative tokens, below their nominal 100k ceiling. These observations identify costs of this workflow. This experiment changed the prompt, skill, guide delivery and action gate together, so their effects cannot be separated.

| C session | First compiler evidence returned | Index calls / lookups | Successful edits |
|---|---|---:|---:|
| Chrono | THIR placed the call from `and_time` to `from_local_datetime` at `src/date.rs:85`. | 3 / 3 | 0 |
| Clap | THIR placed the call from `val` to `spec_vals` at `src/output/help.rs:329`. | 4 / 3 | 0 |
| Bytes | MIR returned a row for `get_u16` with target `&mut [u8]` at `src/buf/buf.rs:293`. This row alone does not establish trait-object compatibility. | 3 / 2 | 0 |

In the separate public Bytes check, the grep patch supported reading through `Box<dyn Buf>`. Both MCP-equipped attempts failed that check. A useful next comparison would keep one sentence of state visible after the first lookup: *Evidence collected at file and line; use it to make or test the change. Refresh the index if the source, features or question change.* Keep the full guide available through `parseltongue sop` and measure whether more agents submit a passing patch. That variation has yet to be run.

## What each agent was told

| Arm | Instruction | Evidence required before an edit or submission |
|---|---|---|
| A | Use only GNU grep for repository search. | A successful grep with a returned match. |
| B | Use only Codebase Memory MCP for repository search. | A structural symbol search returning a source file and symbol. |
| C | Use Codebase Memory MCP and Parseltongue for repository search. | The same CBM lookup, a successful fresh index for a build, and a nonempty compiler query for an agent-selected symbol or source file in that build. |

All three retained ordinary source reads, edits, Cargo and visible tests. The C controller loaded the repository's v2 skill and ran `parseltongue sop` before the first model call. The exact SOP from the tested binary went into that request. The model chose the symbol or file to investigate. The structured `pt lookup` action executed a real read-only `parseltongue sql` query. The controller's SOP fetch, automatic structural indexing and model-requested compiler queries are recorded separately. [Reusable skill](../../../../.agents/skills/parseltongue-rust-navigation/SKILL.md)

The pinned product and grader match the original pilot. The directed instructions were committed as `de31bd472`; `88d49f4ad` and `183e2813e` record the runtime fixes used for the affected replays. The same turn, time and cumulative-token ceilings applied. The full SOP accompanying a tool response was visible on the following turn. Older copies of the same SOP in retained tool responses were replaced with a reference. Included text counted toward provider usage. The runner conservatively reserved a complete next request before each call and graded the current patch at the budget boundary. One sample per issue and setup, shared host load and the combined effects of instructions, required actions, guide and tools limit causal interpretation.

## Infrastructure retries

Four attempts were excluded for runner failures. The first Chrono B and C runs could not open Codebase Memory’s coordination endpoint in the longer macOS work path. The same binary and checkout indexed successfully from a shorter runtime path. The first Clap C run hit the runner’s 240-second indexing timeout. A fresh retry with the full remaining session budget exposed the underlying sandbox issue: macOS denied rust-analyzer’s signal to its own proc-macro helper during shutdown. A process sample showed rust-analyzer waiting for that child. We fixed the profile for Parseltongue and verified it could signal its child while a separate live process was protected.

Fresh affected sessions used the same model, issue text, tool binaries and score criteria. The runner now checks CBM startup before inference and allows indexing to use the time left in the session. The four excluded attempts consumed 124,311 provider-reported tokens across 43 completed calls. Those tokens are additional experiment overhead and are excluded from the per-arm repair totals. [Runtime fixes](../native.py) · [Assigned runner](../guided.py)

## Replay

From the parent `native-pilot` directory, run:

```sh
uv run --with duckdb replay.py chrono C --mode assigned
```

Replace the issue and arm to replay any saved patch. To generate a new directed attempt with the native solver, select `--mode assigned` and use a short private directory for `--work`. The default `inventory` mode retains the original instructions. [Grader](../grade.py) · [Per-attempt evidence](results.json) · [Saved patches](patches)

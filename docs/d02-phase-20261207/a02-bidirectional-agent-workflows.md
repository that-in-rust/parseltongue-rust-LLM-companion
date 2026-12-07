# Phase 2 · Bidirectional Agent Workflows (5-Command Protocol Simulation)

**Lineage:** Synthesizes our earlier work in [`docs/critique01/part-01-agent-lsp-direction.md`](../critique01/part-01-agent-lsp-direction.md), [`part-02-user-segment-and-journey.md`](../critique01/part-02-user-segment-and-journey.md), [`REVIEW-A-20261201-agent-journeys-api.md`](../history/query-cli/reviews/REVIEW-A-20261201-agent-journeys-api.md), and the *"Resolver builds, LLM steers"* thesis.

---

## 1. The Shreyas Doshi Lens: Why One-Way Graph CLIs Fail Agents

Most code-graph tools treat the CLI as a **dumb database lookup**: Agent asks → Tool dumps JSON rows → Agent guesses what to ask next. That fails systems programmers in three ways:

1. **Silent incompleteness looks like safety.** As `REVIEW-A` proved, if a reverse walk stops at hop 2, hits a `dyn Trait` dispatch boundary, or skips a crate that failed to compile, a one-way CLI returns a clean list and the agent *trusts it* and ships a bug.
2. **High-friction key choreography.** Agents burn 4–6 turns grepping for exact compiler keys (`mini_redis[30ff]::db::{impl#2}::set`), re-querying callers, then callees, then guards separately.
3. **No edit-time gate.** A static graph sitting on disk doesn't stop an agent from moving a call above `drop(state)` unless the tool speaks back at the exact moment of decision.

**The Bidirectional Shift:** Every one of our **5 commands** (`index`, `find`, `impact`, `flow`, `diff`) returns the same **4-part conversational envelope**:

```json
{
  "command": "impact",
  "result": { "...": "compiler-proven L1 + L2 answer" },
  "evidence": { "source": "rustc_thir+rustc_mir", "build_config_key": "default:mini-redis:lib", "fresh": true },
  "gaps": [
    { "kind": "hop_limit_reached", "detail": "5 more callers exist at hop 3" }
  ],
  "next_actions": [
    "parseltongue impact --dataset-file-path db.duckdb --entity '<KEY>' --hops 3"
  ]
}
```

- **Agent brings:** intent, hypothesis, and edit scope.
- **Parseltongue replies with:** compiler-proven facts (`result`), trust provenance (`evidence`), explicit blind spots (`gaps`), and copy-pasteable steering commands (`next_actions`).

```mermaid
sequenceDiagram
    participant A as Coding Agent (Intent & Edits)
    participant P as Parseltongue CLI (rustc + DuckDB)
    A->>P: 1. index --workspace . --output graph.duckdb
    P-->>A: Shard coverage + broken-crate warnings + L2 risk summary + next_actions
    A->>P: 2. find --query set
    P-->>A: Disambiguated exact keys (Db::set vs BlockingClient::set) + impact hints
    A->>P: 3. impact --entity 'Db::set' --hops 2
    P-->>A: Callers + callees + inline L2 warnings (MutexGuard live across 4 calls) + gaps
    A->>P: 4. flow --kind live-guards --file src/db.rs
    P-->>A: Exact MIR guard sites (0 FP on drop(state) before notify_one)
    Note over A: Agent edits src/db.rs
    A->>P: 5. diff --base base.duckdb --head head.duckdb
    P-->>A: Semantic Risk Delta (+1 new live guard? broken callers? L2 unavailable?)
```

---

## 2. Simulated Bidirectional Workflows (4 Real Systems-Rust Journeys)

### Workflow 1 · Safe Refactor Under Lock Pressure (`mini-redis` `Db::set`)

**User asks agent:** *"Add metrics logging inside `Db::set` when a key expires."*

- **Turn 1 — Agent → `find --query set`:**
  - **Tool → Agent:** Returns 3 candidates (`Db::set`, `Client::set`, `BlockingClient::set`) with file/line spans and `evidence: rustc_thir`. Never picks one silently. Emits `next_actions: ["parseltongue impact ... --entity 'mini_redis[30ff]::db::{impl#2}::set'"]`.
- **Turn 2 — Agent → `impact --entity 'mini_redis[30ff]::db::{impl#2}::set' --hops 2`:**
  - **Tool → Agent:** Returns callers (`Set::apply`), callees (`HashMap::insert`, `core::mem::drop`, `Notify::notify_one`), **AND inline Level 2 warnings**:
    - `live_guard_at_call`: `MutexGuard<'_, db::State>` held across 4 calls (lines 168–208).
    - `guard_released`: `core::mem::drop(state)` at line 212 releases guard before `notify_one()` at line 215.
    - `next_actions`: `["Run parseltongue diff after editing to verify no call was added while MutexGuard is live."]`
- **Turn 3 — Agent edits `src/db.rs`**, re-indexes to `head.duckdb`, and runs **`diff --base base.duckdb --head head.duckdb`**:
  - **Tool → Agent (if agent put logging *above* `drop(state)`):** `verdict: "regression_detected"`, `new_live_guards: [+1 at src/db.rs:210]`, `next_actions: ["Move call after drop(state) at src/db.rs:212 and re-run diff."]`.
  - **Tool → Agent (after fix):** `verdict: "clean"`, `new_live_guards: 0`, `broken_callers: 0`.

---

### Workflow 2 · Debugging Hidden `?` Error Propagation & Unwind Cleanup (`Connection::read_frame` / DataFusion)

**User asks agent:** *"Why does `read_frame` drop buffered state or convert errors unexpectedly on EOF?"*

- **Turn 1 — Agent → `impact --entity 'mini_redis[30ff]::connection::{impl#0}::read_frame'`:**
  - **Tool → Agent:** Shows 4 callers, plus inline L2 summary: **`23 implicit_try (?)` conversions in `src/connection.rs`** and **`2 unwind_cleanup` paths**. Suggests `parseltongue flow --kind implicit-try --file src/connection.rs`.
- **Turn 2 — Agent → `flow --kind implicit-try --file src/connection.rs`:**
  - **Tool → Agent:** Lists exact `FromResidual` / `From<E>::from` target types at every `?` line (`src/connection.rs:60`, etc.) with byte ranges.
- **Turn 3 — Agent → `flow --from 'server::Handler::run' --to 'frame::Frame::check'`:**
  - **Tool → Agent:** Returns shortest compiler-proven call path across files, marking every `?` early-exit and `Drop` edge along the chain.

---

### Workflow 3 · Always-Broken Mid-Edit Workspace (Half-Refactored Multi-Crate Repo)

**Situation:** Agent is mid-refactor; crate `B` has a borrowck error (`E0382`), while crates `A` and `C` still compile cleanly.

- **Turn 1 — Agent → `index --workspace . --output head.duckdb`:**
  - **Tool → Agent:** Does **not** wipe the graph. Reports:
    - Crates `A`, `C`: `evidence: rustc_thir+rustc_mir` (preserved / updated).
    - Crate `B`: `rustc` failed (`E0382` at `src/db.rs:172`); fell back to external `rust-analyzer` overlay (`L1: ra-hir`, `L2: unavailable`).
- **Turn 2 — Agent → `impact --entity '<fn in crate B>'`:**
  - **Tool → Agent:** Returns callers in crates `A` and `C` tagged `evidence: prior-build`, L1 callees in `B` tagged `evidence: ra-hir`, and explicit `gaps: [{ kind: "level2_unavailable", reason: "crate B failed rustc with E0382" }]`.
  - **Steering:** Tells the agent: *"Do not trust `live-guards` or `diff` for crate B until `E0382` is resolved."*

---

### Workflow 4 · Pre-Commit / PR Review Gate (`diff`)

**User / CI asks:** *"Review this PR for hidden Rust control-flow regressions before merge."*

- **Turn 1 — Agent → `diff --base main.duckdb --head pr.duckdb`:**
  - **Tool → Agent:** Outputs a compact **Semantic Risk Delta**:
    - `added_live_guards`: exact sites where a `MutexGuard`/`RwLockGuard` is now held across a call or `.await`.
    - `added_unwind_cleanups`: new panic-unwind `Drop` edges.
    - `added_implicit_try`: new `?` error conversions.
    - `changed_callers`: functions whose caller set or `dyn Trait` unsizing sites changed.
    - `next_actions`: exact `parseltongue impact --entity '<OWNER>'` for each flagged regression.

---

## 3. Design Guardrails (Shreyas Doshi LNO Filter)

- **Leverage (build first):** The 4-part bidirectional envelope (`result`, `evidence`, `gaps`, `next_actions`), suffix-friendly entity lookup in `find`/`impact`, broken-crate `ra-hir` overlay in `index`, and `diff`.
- **Neutral (keep minimal):** Pretty ASCII tables, extra formatting flags, or redundant subcommands (`callees`/`callers` can stay as compatibility aliases, but the primary surface stays 5 verbs).
- **Overhead (explicitly reject):** Vanity graph metrics (`sqale`, `entropy`, `ck-metrics`), multi-language heuristic wrappers, and human GUI apps before the 5-command agent loop is proven on real multi-crate Rust repos.

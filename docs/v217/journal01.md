# v2.1.7 journal 01

A running record of what we discuss and decide for v2.1.7. New entries go at the bottom.
Earlier context is in [v217_previous_context.md](v217_previous_context.md).

## Where things stand

| Item | Status |
|---|---|
| Product direction for v2.1.7 | Not decided |
| Leading proposal: a path checker | Proposed by Devin, not approved |
| Test on five real bugs, agent with and without path answers | Proposed, not approved, not started |
| Walk through the CLI one command at a time | In progress |

## 2026-12-27: What should Parseltongue become?

### What the user said

- v2.1.7 is where we need to think clearly about what to build. Deciding what to build is harder than building it.
- The CLI is hard to understand and needs to change a little.
- Parseltongue may lack depth, some "dimensions", and a real feel for what a Rust programmer looks for.
- Go through the CLI one command at a time.
- Keep this journal so the discussion isn't lost.

### What we found in the CLI

The CLI is organised by what the tools produce, not by what a programmer wants to know.

| Dimension | Question | Commands | Today |
|---|---|---|---|
| Structure | What is connected to what? | `def` `refs` `callers` `callees` `impls` `outline` | Good, but other tools do much of this |
| Build | Is this code in my build? | `cfg` `diag` | Useful, with gaps |
| Inside a function | What is held, dropped or able to panic? | `hazards` | Distinctive, but hard to read |
| Order and failure | What happens first, and what is left if it fails? | None | Missing |

Example: mini-redis `Db::set` must release its lock before it wakes a background task.
`hazards Db::set` returned 4,738 bytes and 16 entries without saying this rule holds.
The database already has the fact, as `negative_guard_released_before_call` on line 217. The command leaves it out.

### What we found in the architecture

The adapter reads rustc's MIR, which contains every path through a function. `guard_flow.rs` follows those
paths to work out which locks are held. Only the resulting facts are saved. The links between steps are not.

```text
rustc -> every path through a function -> separate facts -> DuckDB
                    ^
        we read this, then throw it away
```

### Proposal: a path checker

It would answer one question: **can this happen without that happening first?**
Its answers would be "found a path", "no path in the code checked" or "can't tell".

A throwaway script tried this on the same kind of compiler output:

| Code | Result |
|---|---|
| Skips the sync when `fast` is on | Correct: found the path |
| Always syncs before replying | Correct: no bad path |
| mini-redis wakes a task after releasing the lock (two functions) | Correct: no bad path |
| Syncs inside a helper function | Wrong: false alarm |
| Syncs but ignores the error | Wrong: missed it |

All but the mini-redis row are tiny examples written for this test. Async code was not tested.

**Biggest risk:** a good AI agent may already find these bugs by reading the code.
**Proposed test:** take five real Rust ordering bugs and compare an agent with and without path answers.
If the answers don't help, drop the idea.

## 2026-12-27: The CLI from scratch

Real v2.1.5 output on a 39-line program. Indexing took 8.5 seconds.

```rust
use std::sync::Mutex;

trait Notify {
    fn send(&self, text: &str);
}

struct Email;

impl Notify for Email {
    fn send(&self, text: &str) {
        println!("email: {text}");
    }
}

struct Shop {
    orders: Mutex<Vec<String>>,
}

impl Shop {
    fn save(&self, item: &str) {
        let mut orders = self.orders.lock().unwrap();
        orders.push(item.to_string());
    }

    fn buy(&self, item: &str, notify: &Email) {
        self.save(item);
        notify.send("saved");
    }
}

#[cfg(feature = "loud")]
fn cheer() {
    println!("hooray");
}

fn main() {
    let shop = Shop { orders: Mutex::new(Vec::new()) };
    shop.buy("book", &Email);
}
```

| Question | Command | Answer |
|---|---|---|
| Read my code | `index .` | Creates `.parseltongue/graph.duckdb` |
| What is in this file? | `outline src/main.rs` | Its symbols, with line numbers |
| Where is `save`? | `def Shop::save` | Line 20 |
| Who calls `save`? | `callers Shop::save` | `buy`, line 26 |
| What does `buy` call? | `callees Shop::buy` | `save` on line 26, `send` on line 27 |
| Where is `save` mentioned? | `refs Shop::save` | Lines 20 and 26 |
| Who implements `Notify`? | `impls Notify` | `Email`, lines 9 to 13 |
| What is hidden inside `save`? | `hazards Shop::save` | Can panic on 21, holds a lock on 22, releases it on 23 |
| Is the `loud` code in my build? | `cfg --feature loud` | No: `cheer` on line 31 is off |
| Any compiler complaints? | `diag` | None |
| Tell me about `save` in one go | `inspect Shop::save` | A summary of the answers above, 4,864 bytes |
| Anything else | `sql "..."`, with `schema` for the tables | Rows from the database |

Setup and helper commands: `reindex`, `config`, `sop`, `cbm`. `lookup` is an old name for `def`.

**What this shows:** `callees Shop::buy` lists `save` and `send`, but never says that `save` always finishes first.
That is the missing order.


---

## 2026-12-30 — v2.1.7 built & verified (four-word CLI + CBM bridge + surfaced MIR guard release)

### Decisions locked in
1. **Pure four-word `a_b_c_d` CLI surface (20 commands), no legacy aliases.** Every old short verb (`index`, `def`, `hazards`, `inspect`, `cbm`, etc.) now exits `2`.
2. **Fixed CBM bridge (`cbm_bridge.rs`):** `index_workspace_code_graph` parses CBM's actual JSON stdout (`project`, `nodes`, `edges`, `status`) instead of guessing from the path, persists `cbm_project_name` in `v2_index_metadata`, and auto-injects `--project` into `show_workspace_architecture_map`, `search_workspace_code_graph`, `trace_workspace_call_path`, and `run_codebase_memory_tool`.
3. **Surfaced hidden MIR truth:** `negative_guard_released_before_call` is now mapped to `lock_guards_released` (visible in default output and `--kind guard`) alongside a concise `hazard_summary` array in both `check_function_mir_hazards` and `inspect_symbol_full_context`.
4. **Deferred to v2.1.8:** persistent MIR CFG edges and cross-function path checking.

### Live verification
- **`~/work/shop`:** `rebuild_workspace_code_graph` indexed CBM (`home-ubuntu-work-shop`, 24 nodes, 40 edges); `show_workspace_architecture_map` succeeded without `--project`; `check_function_mir_hazards Shop::save` reported held lock at line 22, implicit drop/unwind at line 23, and panic at line 21 in `hazard_summary`.
- **`~/work/mr` (mini-redis):** `rebuild_workspace_code_graph` indexed CBM (`home-ubuntu-work-mr`, 354 nodes, 1,254 edges); `check_function_mir_hazards Db::set --kind guard` surfaced `lock proved released before call at src/db.rs:217: Notify::notify_one` in `hazard_summary` and `lock_guards_released`.
- **Gates:** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and full workspace `cargo test` all green.

## 2026-12-30 — Release, README and the next product question

**Decision.** v2.1.7 shipped for Linux x86-64 and both macOS architectures. Amul asked to publish the revised README and move the discussion to v2.1.8. The README now starts with the mini-redis lock question.

**Verified with the Linux release.** A fresh index of the checked-in mini-redis fixture reported the guard held at the insertion on line 184 and released before the notification on line 217. In the pager fixture, the same SQL query returned `log_only` for the default build and `page` for the live build. The agent guide installed into a temporary repository.

**A limitation in v2.1.7.** In a separate scratch crate, `file.sync_all()?` produced an `implicit_try` row. Discarding the result with `let _ = file.sync_all()` produced an `implicit_drop` of `Result`. Both functions contained a subsequent `reply_saved()` call. A harder pair used these conditions.

```rust
if file.sync_all().is_ok()  { reply_saved(); }
if !file.sync_all().is_ok() { reply_saved(); }
```

Each function had the same six relation/target pairs in `v2_edges` after excluding owner and location. Both called `sync_all`, `is_ok` and `reply_saved`, with two drops and one unwind cleanup. Only the second replies on failure. Counting calls and drops loses the deciding branch.

**Correction to the backlog draft.** In `guard_flow.rs`, `analyze` skips bodies without guard-like types and `Block::push` stops parsing successors at `unwind`. A general path query needs collection across function bodies, labelled branches and explicit coverage for omitted edges. A normal call return can carry `Err`. The query also needs to connect the returned value to its check.

**Proposal for discussion.** Start with one function and one build. Can a success reply be reached without a successful prerequisite? Return a source-linked path for a skipped, ignored or failed prerequisite. Distinguish a covered negative result from an unknown outcome when helpers, dispatch or missing evidence prevent a conclusion. The first acceptance case would require opposite answers for the two conditions above. Cross-function traversal, a full failure cleanup report and snapshot comparison remain open scope decisions.

## 2026-12-30 — Testing the published CLI on Rayon

**Question.** What decision would a Rust reviewer make differently after using the tool? Amul asked for a terminal test of the release on one repository. The README now leads with a lock-scope change and puts installation and reproduction ahead of the command reference.

**Setup.** Used the published Linux x86-64 v2.1.7 binary, matching the SHA-256 digest on GitHub, with rustc 1.100.0 and a fresh [Rayon v1.11.0 checkout](https://github.com/rayon-rs/rayon/tree/7af20d7692d5decbcb4adcaa079cd607e3e50814). Exercised all 20 commands. The first index took 42.76 s, reuse took 0.237 s, and the first targeted guard query took 0.292 s. These are individual measurements from this VM.

**Experiment.** Moved the closing brace ending the broadcast mutex scope below the notification loop in a disposable checkout. All 23 tests selected by `cargo test -p rayon-core --lib broadcast` passed on each version. The two internal callee responses were byte-identical. The guard query changed from released to held at line 487 after rebuilding. Restoring the source and rebuilding recovered the original result. This checks a review question about lock scope. The experiment measured neither contention nor a defect in upstream Rayon.

**Friction observed.**

- `main` led to demo code. `inject_broadcast` matched two methods. A qualified Rust name found the three direct callers of the registry method. Codebase Memory required its own qualified name to disambiguate the trace and showed two direct callers. Use compiler rows for exact calls.
- The guard query returned 8,491 bytes for 15 entries. The README now shows how to extract the relevant entry and reject stale evidence.
- During cooldown the old answer remained visible with `freshness: stale`. A deliberate type error caused all four targets to fail, yet indexing returned exit code 0 with `rustc_status: failed`. Both diagnostic sources identified E0308. The repaired build had zero error diagnostics.
- The `web_spin_lock` query returned false for the default index, true for a separate feature-only index and null for both builds together. A package index with tests included nine successful targets.

**Product proposal.** Prioritize a compact before/after answer for a selected call and make stale or unavailable evidence hard to mistake for a current result. Compare that workflow with the proposed execution-order checker before locking v2.1.8 scope.

## 2026-12-30 — Release assessment and two reproducible defects

Amul asked which bugs we found and what to prioritize. After the initial 58 CLI invocations, I checked two more cases with the published Linux v2.1.7 binary on the same Rayon checkout.

**Guard ownership.** Immediately after the original broadcast guard went out of scope, I reacquired the same mutex before the notification loop. I compared `let _hold = self.broadcasts.lock().unwrap();` with `let _hold = Some(self.broadcasts.lock().unwrap());`. In both versions, `broadcast::test::broadcast_pool` passed and `try_lock()` returned `WouldBlock` immediately before each of seven notifications. A fresh rebuild succeeded for all four targets in each case. At line 490 the CLI reported held for the direct guard and “lock proved released” for the wrapped guard. I restored the disposable source and rebuilt, recovering the original line 487 result.

The guard analysis remembers an earlier release and tracks recognized guard places. Moving a guard into an option can remove the last tracked place while the option still owns it. Start with this pair as a regression test. Require held or an explicit unknown when ownership escapes tracking. Check both the stored relation and the summary.

**Symbol identity.** `Imaginary::inject_broadcast` resolved to zero definitions. The reference command returned two definitions and five uses across `Registry` and `ScopeBase`. Incoming callers reported zero resolved calls and five unresolved sites. A qualified miss should produce a reason and keep possible alternatives out of the requested symbol's rows.

**Proposal, pending scope approval.** Fix both defects, give scripts a current-build requirement, and distinguish missing, ambiguous and uncovered queries from a valid empty answer. Then compare one call before and after an edit under the same build. Keep the single-function execution-order experiment next. Its negative answers need the same safeguards.

## 2026-12-30 — When would a Rust developer switch tools?

Amul asked for three draw.io journeys through the same review using Shreyas Doshi’s product lens. The question in each was whether the wake-up moved inside the mutex scope. The delivered diagrams cover text search and Git, Codebase Memory, and Parseltongue. The last includes all 20 commands verified against the Linux release help.

| Starting situation | What the tool contributes | Work left for the reviewer |
|---|---|---|
| The small diff is open in the editor | Search finds nine lines containing `inject_broadcast` in `rayon-core/src`. The brace shows where the guard drops. | Identify the right method, follow the scope and check ownership. |
| The module is unfamiliar | Codebase Memory finds two methods and traces the Registry method to worker notification. | Inspect the brace and cross-check callers. This trace showed two direct callers and missed the ScopeBase call on line 662. |
| An agent has refactored the code | Parseltongue finds all three direct callers in this build and exposes the change at line 487 even as the internal calls and test outcomes stay the same. | Rebuild, validate freshness, compare two outputs and check for lost guard ownership. Decide whether to accept the longer critical section. |

**Product judgment.** Reading the diff is likely cheaper on this one small edit. The opportunity is a repeated review after agent edits, when the developer may have no reason to search for a lock change. A focused report could bring the changed call and evidence to them. Fix false claims first. Measure time to a correct review decision and missed changes on repeated reviews before claiming a time saving. The Rayon experiment established a detectable change, and review speed remains unmeasured.

## 2026-12-30 — What does the agent actually ask?

Amul challenged the assumption that a developer would ask about a lock. The brace experiment tested verification with advance knowledge of the edit. The [LLM-native development principles](https://github.com/that-in-rust/agent-room-of-requirements/blob/main/A00-LLM-Principles01.md) suggest turning wrong answers into executable regressions and measuring discovery separately.

For the revised draw.io journey, I used [Rayon issue #1163](https://github.com/rayon-rs/rayon/issues/1163). The author wants to send work to idle threads and know how many will participate before setting up a barrier. I reused the current Rayon v1.11.0 index and recorded 13 commands, their questions, exit codes, durations and output sizes with an external wrapper. The questions were my task labels. I already knew this part of Rayon.

- `parseltongue search_workspace_code_graph broadcast_idle` returned zero matches and exit 0. `rg -n broadcast_idle .` confirmed the miss. Searching for `^broadcast$` found the existing public functions. Reading the free function exposed `broadcast_in`.
- `parseltongue list_symbol_outgoing_callees broadcast_in --internal-only` located the worker count, dispatch and wait. Source lines 107–119 use the whole pool. The incoming caller query found three users of the shared queue in the indexed build. The definition query led to the assertion at registry.rs:466 requiring one job per worker.
- `parseltongue search_workspace_code_graph idle --limit 6` located an idle counter and a per-worker state. The count cannot guarantee that those workers will still be free. The design suggestion is to obtain commitments before deciding how many participants the barrier expects.

**Usage logging proposal.** Amul asked about bundling Apache Iggy. A CLI-only log would see six of the thirteen investigation steps. The other seven were searches or source reads outside Parseltongue. Capture session IDs, command order, elapsed time, result counts, freshness and outcomes locally. Let the agent provide the task description and link external reads when a user opts in. Keep raw code and queries out of shared telemetry by default. Consider an optional Iggy exporter when multiple installations need centralized collection. The three Codebase Memory searches took 14.202 s combined in this single run. Measure startup and query time separately before assigning a cause.

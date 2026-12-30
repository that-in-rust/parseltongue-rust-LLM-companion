# Parseltongue v2.1.8 PRD · From a failing assertion to its callers

**Draft for Amul · 31 December 2026 · Rust work mode — Spec, Delivery, Reliability**
Evidence comes from the 2.1.8-dev working tree. The published baseline is v2.1.7.

## What the developer needs

A developer wants to send a broadcast to idle workers only. Before changing the queue, the coding agent needs to find the assumption that every worker gets a job, identify affected callers and check when the queue lock drops. The initial request supplies a proposed name, `broadcast_idle`. The assertion and the Rust method name emerge during investigation. [Rayon issue #1163](https://github.com/rayon-rs/rayon/issues/1163)

In v2.1.7, the agent had to leave the CLI to find literal expressions or invoke a low-level Codebase Memory tool. It then translated a graph name into a Rust symbol and file. On Rayon the graph reported two incoming edges. Rust resolved three callers. Picking the wrong method or reusing a stale answer could mislead the review.

**Success for this release** means that once the agent has the expression, one query returns both locations and all three callers in the current indexed build. The agent can run the next question directly. The developer can replay the searches later.

### The journey on Rayon v1.11.0

| What the agent knows | What it asks | What it learns |
|---|---|---|
| The proposed API name | `search_workspace_source_text broadcast_idle` | Zero hits. The CLI suggests `search_workspace_code_graph broadcast . --format json`. |
| The broader term | Search for `broadcast`, inspect the queueing method and read its assertions | The method checks `assert_eq!(self.num_threads(), injected_jobs.len());`. The choice to investigate queueing is the agent’s. |
| The expression | `search_workspace_source_text 'injected_jobs.len()' --callers --strict` | Lines 466 and 481 in `rayon-core/src/registry.rs` belong to one method, `Registry::inject_broadcast`. |
| The owning method | Execute the returned snippet and guard questions | Read the enclosing method and verify that the original code releases the lock before notifying workers at line 487. |
| The session name | `show_session_query_history --session rayon-review` | Recover the initial miss and subsequent CLI queries in time order. |

The review now has a concrete constraint. Passing fewer jobs into the existing method violates its length assertion. Check the three callers before changing that contract — `broadcast_in`, `spawn_broadcast_in` and the scope implementation of `inject_broadcast`.

## Executable requirements

The existing 20 four-word commands remain available. Three additions bring the total to 23. Commands below use the current workspace by default. The three new commands return JSON on stdout and diagnostics on stderr.

### REQ-RUST-283.1 · Guard ownership

**WHEN** a function releases a lock, reacquires it, wraps the guard in `Some` and moves the wrapper, **THEN** MIR analysis SHALL report the guard held at calls before the wrapper drops.
**WHEN** that wrapper drops, **THEN** the next probe SHALL show release.
**WHEN** only one incoming branch carries the guard, **THEN** the join SHALL retain possible liveness.

### REQ-RUST-284.1 · Qualified names

**WHEN** the receiver in `Imaginary::wake` is missing but `Store::wake` exists, **THEN** references, callers and hazards SHALL return zero rows with `symbol_not_found`.
**AND** callers SHALL attribute zero unresolved sites to the missing receiver.
**WHEN** the definition exists and the requested evidence is empty, **THEN** the response SHALL distinguish `no_indexed_callers`, `no_indexed_references` or `no_indexed_hazards` as appropriate.

### REQ-RUST-285.1 · Build freshness

**WHEN** the agent requests `--strict` on index, rebuild, focused compiler queries, full context, source search or snippets, **THEN** the CLI SHALL expose build freshness and use the following outcomes.

| Condition | Expected result |
|---|---|
| Successful current query or index | Exit 0 with `freshness=current`. A valid empty answer can still exit 0. |
| Source edited during index cooldown | Exit 1 with stale JSON. A caller handoff requires a current build. |
| Compiler failure during rebuild | Exit 1 with build status and diagnostics available for inspection. |
| Missing snapshot on a strict query | Exit 3 with `freshness=unavailable`, `empty_reason=snapshot_not_found` and an index suggestion when hints are enabled. |
| Malformed CLI arguments | Exit 2 with an actionable diagnostic. |

### REQ-RUST-286.1 · Source search and compiler handoff

**WHEN** the agent supplies text, **THEN** `search_workspace_source_text` SHALL search literally by default, with explicit `--regex`, `--file-pattern` and `--limit` controls.
**AND** it SHALL expose the source file, symbol span, matching lines and graph qualified name for grouped hits, and preserve ungrouped hits in `raw_matches`.
**WHEN** the agent passes a returned qualified name to `show_symbol_source_snippet`, **THEN** it SHALL return source with graph provenance and support `--start-line` and `--max-lines`.
**WHEN** the agent requests `--callers`, **THEN** the CLI SHALL attach compiler results only in the resolved case below.

| Condition | `caller_status` | Useful next action |
|---|---|---|
| Build stale or unavailable with a readable index | `requires_current_build` | Rebuild with `--strict` |
| Complete search with zero hits | `no_text_matches` | Try a broader symbol search |
| Multiple owners or incomplete search | `ambiguous` | Choose a qualified snippet or narrow the file pattern |
| Single raw hit, non-callable symbol or non-Rust file | `no_callable_symbol` | Inspect the file and line |
| Rust name, definition file, span or resolved symbol ID disagree | `unresolved_definition` | Inspect the file outline |
| One complete Rust owner, current build, unique definition in the matched file and span, same ID in caller lookup | `resolved` | Read the source or check lock evidence |

### REQ-RUST-287.1 · Local query history

**WHEN** a workspace query completes, **THEN** the CLI SHALL attempt one JSON Lines append under `.parseltongue/logs/parseltongue-logYYYYMMDDHHSS.log` by default.
**AND** each event SHALL carry `timestamp`, `session`, `command`, `args`, `elapsed_ms`, `exit_code`, `result_count`, `freshness`, `outcome` and `reason`. Unavailable metadata may be null.
**WHEN** arguments contain recognized credential markers, **THEN** the logger SHALL replace the argument list with `["[redacted]"]`.
**WHEN** logging fails or `PARSELTONGUE_LOG=0`, **THEN** the query SHALL preserve its stdout and exit status.
**WHEN** the user runs `show_session_query_history`, **THEN** the CLI SHALL return the latest 20 events by default in chronological order, with optional `--session` filtering and positive `--limit`.

The UTC filename contains hour and second, omitting minutes as requested. Several events can share a file. Read the full UTC event timestamp for ordering. `PARSELTONGUE_SESSION` defaults to `default`. History reads exclude themselves. Ordinary arguments are stored locally. Redaction relies on recognized patterns. External editor reads and shell searches are outside this history.

### REQ-RUST-288.1 · Executable follow-up questions

**WHEN** a source search identifies one owner, **THEN** the CLI SHALL offer a snippet and, for a current Rust candidate, a caller or guard question appropriate to the evidence already returned.
**WHEN** a name is ambiguous, **THEN** the CLI SHALL offer distinct qualified choices when available.
**WHEN** a complete literal search misses and contains an identifier, **THEN** the CLI SHALL return `empty_reason=no_text_matches` and a broader graph question that requests JSON. Direct graph searches default to tree output.
**WHEN** hints are enabled, **THEN** each question SHALL carry an executable argument array excluding the binary. `--no-hints` SHALL suppress these questions.

Example from the actual miss, with arguments passed directly to the executable.

```json
{"question":"Which symbols contain broadcast?","argv":["search_workspace_code_graph","broadcast",".","--format","json"]}
```

## Rust design

| Layer | Responsibility |
|---|---|
| L1 · Decisions | Carry guard ownership through moves, compare qualified paths, and classify complete, ambiguous, stale and empty evidence. |
| L2 · Queries | Join the Codebase Memory candidate to the indexed definition and its compiler caller IDs. Keep graph evidence, rustc evidence and coverage visible. |
| L3 · Boundaries | Parse CLI arguments, invoke CBM, query DuckDB, emit JSON and append local history. Reuse existing adapter APIs and storage traits. |

## Verification matrix

| Requirement | Check and type | Pass condition | Evidence on development build |
|---|---|---|---|
| 283.1 | `test_preserve_wrapped_guard_ownership` · real rustc | Held at probes 23, 24 and 26, released at 25 | Passed. Modified Rayon confirmed contention with `try_lock()` and reported held at line 489. |
| 284.1 | `test_reject_unrelated_method_references` · CLI | Positive control resolves, imaginary receiver returns zero attributed sites | Passed. An unused Rust function returned the empty caller and hazard reasons. A file-scoped Rayon lookup returned `no_indexed_references`. |
| 285.1 | `test_strict_build_status_checks`, `test_explain_missing_strict_snapshot` · CLI | Current, stale, broken and absent fixtures match the exit table | Passed for tested verbs. |
| 286.1 | `test_search_then_inspect_callers` · deterministic CBM plus real Rust | One correct caller on fixture, none attached for ambiguous, raw or mismatched hits | Passed. Rayon returned three callers. Regex with `*.rs` found both lines, `*.toml` found zero, and a two-line snippet covered 466–467. |
| 287.1 | `test_log_concurrent_query_history` · process integration | Four writers, valid filename, session isolation, limit, redaction, opt-out and unwritable destination | Passed. A separate two-file test sorted by event timestamp and counted two malformed lines. |
| 288.1 | `test_follow_empty_search_suggestion`, `test_search_then_inspect_callers` plus Rayon replay · CLI | Run returned arguments directly, recover from a miss and check both follow-ups | Passed. The graph returned JSON, the short name offered two choices and `--no-hints` suppressed questions for search and snippet. |

### Replay the core acceptance check

Use the development executable on PATH, Python 3 and an indexed, clean Rayon v1.11.0 checkout with a current build. Run from its root.

```sh
export PARSELTONGUE_SESSION=rayon-review
python3 - <<'PY'
import json
import subprocess

def ask(*args):
    return json.loads(subprocess.check_output(["parseltongue", *args]))

miss = ask("search_workspace_source_text", "broadcast_idle")
assert miss["empty_reason"] == "no_text_matches"
graph = ask(*miss["next_questions"][0]["argv"])
methods = [
    group["qn_prefix"] + "." + name
    for group in graph["groups"]
    for name, kind, *_ in group["rows"]
    if name == "inject_broadcast" and kind == "Method"
]
assert len(methods) == 2
registry, = [name for name in methods if name.endswith(".Registry.inject_broadcast")]
source = ask("show_symbol_source_snippet", registry)
assert "assert_eq!(self.num_threads(), injected_jobs.len());" in source["source"]
hit = ask("search_workspace_source_text", "injected_jobs.len()", "--callers", "--strict")
assert hit["freshness"] == "current" and hit["caller_status"] == "resolved"
assert hit["matches"][0]["matches"] == [466, 481]
assert hit["matches"][0]["qualified_name"] == registry
assert hit["callers"]["total"] == 3
assert {row["owner"] for row in hit["callers"]["incoming"] if row["evidence_source"] == "rustc_thir"} == {
    "rayon_core::broadcast::broadcast_in",
    "rayon_core::broadcast::spawn_broadcast_in",
    "rayon_core::scope::{impl#2}::inject_broadcast",
}
body, guards = [ask(*question["argv"]) for question in hit["next_questions"]]
assert "injected_jobs.len()" in body["source"]
assert "lock proved released before call at rayon-core/src/registry.rs:487" in str(guards["hazard_summary"])
history = ask("show_session_query_history", "--session", "rayon-review", "--limit", "6")
assert [e["command"] for e in history["events"]] == [
    "search_workspace_source_text", "search_workspace_code_graph",
    "show_symbol_source_snippet", "search_workspace_source_text",
    "show_symbol_source_snippet", "check_function_mir_hazards",
]
PY
```

## Implementation and quality gates

**STUB → RED** — The v2.1.7 baseline lost wrapped ownership, returned unrelated references and rejected the new commands and strict flags. The missing-snapshot test also caught empty stdout.

**GREEN → REFACTOR** — Carry the moved guard, enforce qualified lookup, validate the source-to-compiler join and record outcomes at dispatch. A sixth navigation test caught a text tree in the recovery path. The suggested graph command now requests JSON.

**VERIFY** — All 222 workspace tests passed, including 25 across the guide, CLI, navigation and guard suites. Formatting, Clippy and the six-query Rayon replay passed. The first workspace run exposed an outdated guide assertion and a nested Cargo override that changed the frozen mini-redis crate IDs. Both checks passed on rerun. See the [verification journal](../../journals/v218-query-navigation-progress.md) for the exact conditions.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --test v218_query_navigation_e2e --test v215_guard_flow
cargo test --workspace
git diff --check
```

## Product decisions still open

- **Search speed.** One local Rayon search with callers took 5.96 seconds. Engineering should time repeated cold and warm invocations separately, including CBM startup. Amul can set a release threshold after seeing that distribution.
- **Agent adoption.** Give a fresh agent the issue alone. Record whether it finds the assertion, names the three callers and checks the lock without prompting. Compare with ordinary search using the same task. The scripted replay measures correctness only.
- **Later scope.** Keep Apache Iggy transport, automatic before/after comparisons, additional CBM wrappers and MIR execution-order analysis in the backlog.

**Next action** — Amul can decide when to tag v2.1.8 after reviewing the [single-binary checks on main](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/actions/workflows/verify-single-binary.yml) and search latency.

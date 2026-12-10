# Parseltongue CLI operating guide for agents

Read this guide with `parseltongue sop` from any directory, including on a machine with only the binary. The CLI prints a reminder on stderr. Successful SQL queries and index reports also carry the command in the JSON field `agent_sop`. To include the complete guide on stderr for each call, set `PARSELTONGUE_SOP=full` in the calling environment. Capture stdout and stderr separately when consuming JSON or forwarding Codebase Memory output.

## Use the bundled Codebase Memory MCP and compiler together

The distributed Parseltongue binary includes Codebase Memory MCP (CBM). Use `parseltongue cbm` for CBM operations and `parseltongue index`, `lookup`, `schema` and `sql` for Rust build evidence. Prefer `parseltongue lookup <SYMBOL> [--file PATH] [--line N]` for targeted symbol lookups (ranked with `match_quality` and `freshness`) before writing raw SQL. `parseltongue index` skips unchanged builds in milliseconds (`reused: true`; pass `--force` to rebuild). Run `parseltongue --version` to see which companion your binary resolved. A development build can use an external companion.

1. **Find where a change could matter.** For a question about callers or definitions alone, run `parseltongue cbm index_repository --repo-path "$PWD" --mode full` from the project root. If you already need Rust build evidence, start with `parseltongue index .`. A true `cbm_indexed` field means that run also built the structural index.
2. **Use CBM to choose the next file.** Search for the symbol, copy its qualified name, and trace one hop inbound for callers or outbound for callees. Read the definition and a relevant caller. If that answers the question, move on to the edit or test.
3. **Ask the compiler the remaining question.** If CBM shows two possible callees and your edit depends on which one compiles, take the crate, file and function from the snippet. Index the relevant features. Query that build and inspect the returned source span. CBM names and compiler names can differ, even for the same Rust function.
4. **Check the decision.** Use the CBM caller to choose a behavior to exercise and the compiler row to choose the target or features. Run the focused test. After editing, refresh any index you will rely on again.

## Choose the first question

| What you need to know | First action | Evidence to keep |
|---|---|---|
| Where is an error string, flag or known identifier? | Search with `rg -n -F` and read the surrounding code. | File and line for the literal or definition. |
| Where is a symbol defined? Who might call it across modules or languages? | Search and trace with `parseltongue cbm`. | Qualified symbol, paths and source snippets. |
| Which Rust call was compiled for a particular Cargo target and feature set? | Run `parseltongue index` for that build and query its THIR edges. | Current index report, build configuration, call site and evidence source. |
| What implicit conversion, drop, guard or trait-object coercion did the compiler emit? | Query MIR relations for a successfully indexed target. | Relation, compiler evidence, source span and relevant block or type. |
| Does a proposed fix change observable behavior? | Run the reproducer or a focused test before and after the edit. | Test name, build flags, observed failure and subsequent result. |

Start with a single uncertainty that would affect your next action. If a source read answers it, proceed. Reach for the compiler graph when the answer depends on features, generated or implicit Rust behavior, or how two plausible source paths differ in a build.

## Worked conversation with the CLI

**Agent asks “Which function does `alert` call in the default build, and what changes with the `live` feature?”** The included pager fixture has both call sites in the same source file. From the Parseltongue checkout, enter the fixture directory. On another project use its Cargo workspace root and substitute its symbol and features.

```sh
cd docs/fixtures/pager
parseltongue --version
rg -n -A 5 '^fn alert\(' src/main.rs
parseltongue index .
```

The source shows `page()` and `log_only()` behind complementary `#[cfg]` conditions. Read the index report before using either graph. For the healthy default pager build, expect one successful target and a coverage row labeled `default:pager:bin:pager`. The report also tells you whether the parallel Codebase Memory index succeeded.

**Agent asks “What callers or callees should I inspect?”** If `cbm_indexed` is true, the structural graph is already available. These commands use the absolute project directory. For other checkouts, `list_projects` also returns the registered project name and root.

```sh
parseltongue cbm list_projects --format json
parseltongue cbm index_status --project "$PWD" --format json
parseltongue cbm search_graph --project "$PWD" --label Function --name-pattern '^alert$' --limit 10
```

Copy the exact qualified name from the result into `SYMBOL` in the commands below. This avoids homonyms and lets the CLI show precisely which file contributed the answer.

```sh
SYMBOL='paste the qualified name returned above'
parseltongue cbm trace_path --project "$PWD" --function-name "$SYMBOL" --direction outbound --depth 1
parseltongue cbm trace_path --project "$PWD" --function-name "$SYMBOL" --direction inbound --depth 1
parseltongue cbm get_code_snippet --project "$PWD" --qualified-name "$SYMBOL" --max-lines 30
parseltongue cbm check_index_coverage --project "$PWD" --paths '["src/main.rs"]' --format json
```

For the pager fixture, the inbound trace finds `main`, and the outbound trace finds both `page` and `log_only`. That gives you an executable entry point and two candidate call sites. The snippet shows the feature gates between them. A coverage result of `no_recorded_issue` is a best-effort check of that file. Read source directly for partial or stale ranges and follow pagination when you need all matches. Discover further options with `parseltongue cbm trace_path --help`.

**Agent asks “Which candidate did rustc select for each build?”** Keep the default report, index the second configuration and inspect the database at this same root.

```sh
parseltongue index . --features live
parseltongue schema .
parseltongue sql "SELECT build_config, target_short, evidence_source, file_path, line_start
  FROM v2_edges
  WHERE crate_name = 'pager' AND owner_short = 'alert'
    AND relation = 'direct_fn_def' AND evidence_source = 'rustc_thir'
    AND build_config IN ('default:pager:bin:pager', 'live:pager:bin:pager')
  ORDER BY build_config, file_path, line_start LIMIT 10" .
```

The default row selects `log_only` at `src/main.rs:7`. The live row selects `page` at `src/main.rs:5`. The rows identify the compiled call sites. To answer what a user actually sees, run the executable in both configurations.

```sh
cargo run --quiet --locked
cargo run --quiet --locked --features live
```

The expected stdout is `LOG ONLY` and `PAGE`, respectively. On a repair task, use the same pattern with a regression test that distinguishes the broken and fixed behavior.

## Read the index report before trusting a query

`index [DIR] [--features F1,F2]` uses Cargo to discover library and binary targets. It writes `DIR/.parseltongue/graph.duckdb`. Omitted directories default to the current directory. Use the same root for `index`, `schema` and `sql`. Select feature names declared by the package and compare the resulting `build_config` labels with the ones the task requires. A gated binary may appear under `targets_skipped` if its required features are absent.

| Index report field | How it affects the answer |
|---|---|
| `workspace_root`, `output_db_path` | Confirm the checkout and the snapshot you are about to query. |
| `targets_discovered`, `targets_succeeded`, `targets_skipped`, `targets_failed` | Identify which target builds ran, which were skipped, and which errors need investigation. |
| `cbm_indexed`, `cbm_error` | Tell whether structural indexing completed. Compiler extraction has its own outcome. |
| `level2_status` | `complete`, `partial_unavailable`, or `unavailable` summarizes MIR extraction for this run. Check individual targets as well. |
| `targets_ra_overlay`, `ra_sample_diagnostics`, `ra_fallback_error`, `targets_prior_preserved` | Explain degraded builds. An overlay can provide navigation after compiler extraction fails. |
| `build_coverage` | Lists stored configurations, edge counts and a summary evidence source per shard. Inspect each selected edge's own `evidence_source`. |

The database can contain earlier runs and several configurations. An overlay can coexist with an older compiler row for the same symbol. A failed run may leave a previously usable database on disk. A `rustc_mir` or `rustc_thir` label describes how a row was obtained. Pair it with a successful indexing run for the current source, package, target and features. Re-index every configuration you intend to compare after source, dependency, toolchain or feature changes.

## Query Rust evidence precisely

`schema` prints table columns and the relation and evidence labels actually present. `sql` accepts a read-only DuckDB query. Its JSON has `columns`, `rows` and `row_count`. A limit caps returned rows, so interpret that count in the context of your query. To see which configurations are stored, run the following query.

```sh
parseltongue sql "SELECT crate_name, build_config, edge_count, evidence_source
  FROM v2_build_coverage ORDER BY crate_name, build_config LIMIT 50" .
```

Use `owner_short` or `target_short` to discover candidate symbols. Inspect full `owner` and `target`, the crate and file before attributing a same-named method. Rustc paths may include a crate hash that differs across builds. A CBM qualified name and a rustc path belong to different indexes. Bridge them using the source location.

For outgoing calls, filter on `owner`. For incoming calls, filter on `target`. Use the observed full name when it is ambiguous. Keep a single build and evidence source in scope at each hop. For example, to find compiled direct callers of `page` in the small live pager build, run the following query.

```sh
parseltongue sql "SELECT owner, target, file_path, line_start, byte_start, byte_end
  FROM v2_edges
  WHERE crate_name = 'pager' AND build_config = 'live:pager:bin:pager'
    AND target_short = 'page' AND relation = 'direct_fn_def'
    AND evidence_source = 'rustc_thir'
  ORDER BY file_path, line_start LIMIT 20" .
```

For compiler-generated behavior, replace the two sample labels below with an observed crate and build from your project. Narrow by owner or file on a larger workspace. Open the reported source span and inspect the associated operation.

```sh
parseltongue sql "SELECT owner, relation, target, detail_label, secondary_type,
         guard_types_json, basic_block, local_slot, file_path, line_start
  FROM v2_edges
  WHERE crate_name = 'pager' AND build_config = 'live:pager:bin:pager'
    AND evidence_source = 'rustc_mir'
    AND relation IN ('implicit_try', 'implicit_drop', 'unwind_cleanup',
                     'live_guard_at_call', 'negative_guard_released_before_call',
                     'vtable_unsize')
  ORDER BY file_path, line_start, relation LIMIT 25" .
```

| Relation | What to inspect |
|---|---|
| `direct_fn_def`, `indirect_fn_ptr`, `other_callable` | A known direct callee, a function pointer or another callable expression. Runtime dispatch can require additional evidence. |
| `implicit_try` | A MIR `from_residual` call associated with error propagation. Inspect `detail_label` and `secondary_type` for the parsed result and residual types. |
| `implicit_drop`, `unwind_cleanup` | A drop in normal control flow or on an unwind cleanup path. Inspect the target, local slot and basic block. |
| `live_guard_at_call`, `negative_guard_released_before_call` | A recognized guard appears live or explicitly released before a call in the collected MIR. Inspect the block and source before drawing a concurrency conclusion. |
| `vtable_unsize` | A coercion to a trait object. Use the target type and source span to investigate possible dispatch. |

The pager illustrates a case with zero matching MIR rows in this query. For a surprising empty result, confirm the current build report, use `schema` to discover the available relation labels, and widen one filter at a time. Zero matches alone cannot establish that a runtime path is impossible.

## Recovery and handoff

- On a broken build, `ra-hir` rows can help locate definitions and calls. `prior-build` identifies preserved evidence from an earlier build. For a claim about current compiler behavior, repair the build and collect fresh compiler rows. If the issue persists, give the diagnostic and identify the part of the question you could still answer from source.
- Capture the exit status and stderr separately from stdout. CLI usage or SQL errors normally exit 2. A missing workspace or database exits 3. A database or I/O failure can exit 4. Index discovery/build failures can exit 1. `cbm` propagates the companion's exit code. Inspect its own message and `parseltongue --version` for companion availability.
- For a missing database, confirm the directory passed to `sql` and run `index` there. For a missing column, start with the current `schema`. For build failures, reproduce the Cargo build for the relevant package and features, then retry indexing. For partially indexed workspaces, say which targets your answer covers.
- Report the revision or working-tree state, target, feature set, evidence source, file and line. Mention the focused test or reproducer and its observed result when you claim a behavior change. A useful pager handoff is “With `live`, rustc recorded `alert → page` at `src/main.rs:5`. Running that build printed `PAGE`.”

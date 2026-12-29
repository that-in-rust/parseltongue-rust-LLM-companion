---
name: parseltongue-rust-navigation
description: Use Parseltongue v2 with rustc THIR/MIR, rust-analyzer, and Codebase Memory to investigate Rust callers, trait impls, feature-gated modules, and Level-2 MIR hazards.
---

# Parseltongue v2.1.5 — Rust Compiler + rust-analyzer + CBM Operating Procedure (SOP)

Parseltongue is an **offline Rust LSP for coding agents**. Follow this exact workflow to locate the root cause fast, edit accurately, and verify with targeted tests. Install this SOP as an agent skill anytime with `parseltongue sop --install [--repo | --global]`.

---

## 1. Strict 6-Table Schema (`.parseltongue/graph.duckdb`)

`parseltongue index` runs `rustc` THIR/MIR + `rust-analyzer` LSIF/diagnostics + `codebase-memory-mcp` (CBM) and writes **exactly 6 tables + 3 views**:

| Table / View | Scope | Key Columns |
|---|---|---|
| `v2_edges` *(views: `v2_call_edges`, `v2_mir_control_flow`, `v2_mir_hazard_groups`)* | Per `--features` / `--package` | `build_config`, `crate_name`, `relation`, `owner`, `owner_short`, `target`, `target_short`, `file_path`, `line_start`, `guard_types_json`, `evidence_source` |
| `v2_trait_impls` | Compiler + RA span-resolved | `trait_name`, `impl_type`, `impl_kind` (`trait`\|`inherent`\|`macro_expanded`), `impl_header`, `file_path`, `line_start`, `line_end`, `overridden_methods_json`, `inherited_default_methods_json`, `default_methods_status`, `evidence_source` |
| `v2_ra_symbols` | Workspace default features | `symbol_id`, `symbol_short`, `symbol_kind`, `module_path`, `signature`, `def_file`, `def_line` |
| `v2_ra_references` | Workspace default features | `symbol_id`, `symbol_short`, `ref_kind`, `file_path`, `line_start`, `col_start` |
| `v2_diagnostics` | `rustc` (per `--features`) + RA (default features) | `crate_name`, `file_path`, `line_start`, `line_end`, `severity`, `code`, `message`, `evidence_source` (`rustc`\|`rust_analyzer`) |
| `v2_index_metadata` | Per `features_csv` (`""` for default) | `features_csv`, `available_features_json`, `inactive_code_files_json`, `cbm_project_name`, `freshness` |

**Boundary rule:** CBM data lives in CBM's own store (`cbm_project_name`), not DuckDB. Query DuckDB with the focused verbs, `inspect`, or `sql`, and CBM with `cbm`.
Use `parseltongue schema --json .` for tables, views, columns, and enum values. The text card summarizes tables.
**Hybrid rule:** Parseltongue **augments** literal `grep` / `ripgrep` rather than replacing it — use `grep` for exact literal strings/error messages, and use Parseltongue for compiler-resolved calls, trait dispatch, inherited default methods, macro-expanded impls, `#[cfg]` feature shards, and Level-2 MIR hazards (`Drop`, `MutexGuard`, `?`, `dyn` vtables).

---

## 2. Mandatory 4-Step Workflow

### Step 1 — Feature-Aware Index (Turn 1)
1. Call `parseltongue index .` once. Test targets follow a conservative default: a single-package workspace (or any run with `--package P`) also indexes lib-test and integration-test targets; a multi-crate workspace indexes lib/bin targets only.
   - Need callers that live in `tests/` or `#[cfg(test)]` modules of a multi-crate workspace? Run `parseltongue index . --tests` (or `--package P`).
   - Need bench targets too? Run `parseltongue index . --all-targets`. Want the fastest lib-only index? Pass `--no-tests`.
   - Check `include_tests`, `all_targets`, `rustc_status` and `targets_failed`. Indexing can succeed with analyzer evidence after a compiler error. Rows marked `prior-build` describe the previous successful build. Repair the error and index again before relying on those rows.
   - When `callers` groups an unchanged caller across builds, `evidence_sources` lists the contributing sources. Use `v2_call_edges` for individual rows and columns. Identical calls on the same line can share a caller row.
2. Immediately inspect `available_features`, `inactive_code_files`, and `example_queries` in the JSON output:
   - If the issue involves an optional feature (e.g., `serde`, `alloc`, `full`) or a target file appears in `inactive_code_files`, run `parseltongue index . --features <F>` (or `parseltongue reindex . --features <F>` for a clean slate) **immediately before querying**.
   - Use `--features package/feature` to select a workspace member's feature. When `ra_lsif_status` is `default_features_only`, definitions and references can omit active code. Check `cfg` and compiler edges for the selected build. A null gate result means mixed or missing evidence.

### Step 2 — Ask One Focused Question per Call (Turn 2)
Pick the verb that matches the question. Each returns **one section** as JSON with `{total, returned, truncated}`, ordered by `file_path, line_start`, and stays quiet (no hints) when it has data:

| Question | Command |
|---|---|
| Where is it defined? | `parseltongue def <SYMBOL> [--file PATH] [--include-deps] [--limit N] .` |
| Who calls it? | `parseltongue callers <SYMBOL> [--file PATH] [--limit N] .` |
| What does it call? | `parseltongue callees <SYMBOL> [--file PATH] [--internal-only] [--limit N] .` |
| Which impls exist for this trait or type? | `parseltongue impls <TRAIT_OR_TYPE> [--file PATH] [--limit N] [--full] .` |
| Hidden control flow (`?`, `Drop`, lock guards, `dyn` vtables, slices, panics)? | `parseltongue hazards <SYMBOL_OR_FILE> [--file PATH] [--kind try\|drop\|guard\|vtable\|slice\|panic] [--limit N] [--full] .` |
| Is this code compiled under the indexed features? | `parseltongue cfg [SYMBOL_OR_FILE] [--file PATH] [--feature F] [--limit N] .` |
| What do `rustc` / rust-analyzer report? | `parseltongue diag [FILE] [--severity error\|warning\|weak_warning\|hint] [--include-inactive] [--limit N] .` |
| Where is it referenced (non-call uses included)? | `parseltongue refs <SYMBOL> [--file PATH] [--include-deps] [--limit N] .` |
| What is in this file? | `parseltongue outline <FILE> [--limit N] .` (symbols and line spans only, zero call edges) |

- Focused verbs default to 20 rows. `--limit 0` removes the cap. For `impls` and `hazards`, `--full` lifts the default cap and honors any explicit limit.
- File and symbol `cfg` totals count gates. The same limit applies separately to inactive diagnostics, with `inactive_region_count` and `inactive_regions_truncated` under `cfg_status`.
- Hazard limits apply per category. Use `--kind slice` or `--full` for slice coercions. For distinct columns on a single line, query `v2_mir_control_flow` with `col_start`. The SQL summary groups sites by line.
- Check `hazard_scope` and `delegated_from_callees` for one-hop results. When `delegation_ambiguous` is true, multiple receivers or a generic or dynamic call can contribute candidate sites.
- `--file PATH` disambiguates same-named symbols (`new`, `fmt`, `from`) by scoping to one file.
- An empty result (`total: 0`) comes back with `sop_reminder` + `example_queries` so you can recover; check `cfg` / `inactive_code_files` and the `--features` / `--tests` you indexed before concluding the symbol is unused.

Use the bounded summary card when you need several sections at once:

`parseltongue inspect <SYMBOL_OR_FILE> [--file PATH] [--sections defs,impls,calls,hazards,cfg,diag] [--limit N] [--max-bytes N] [--include-deps] [--full] .`
- `--limit` applies per section (default `5`, `0` = unbounded). `--full` lifts the implicit limit. Explicit row and byte limits still apply.
- `--max-bytes` caps final UTF-8 JSON including guidance and newline (default `8192`, `0` = unbounded). Small budgets may return only a trim marker or `{}`. Budgets of 1 or 2 bytes produce a usage error.
- `--workspace-only` is the default. `--include-deps` adds dependency rows. For scoped callers, `--file` selects a definition and allows callers in other files. Check `file_scope.mode` for fallback to edge location.
- A live guard at a control-flow join means at least one incoming path can hold it. The analysis includes owned arguments and suspended coroutine fields. Array-to-slice coercions are `slice_unsize` even when elements contain trait objects.
- A file query (`*.rs` or a path containing `/`) returns the outline plus counts and diagnostics; add `--sections calls` to see its call edges.
- The card covers definitions, span-resolved impls, inherited methods, incoming and outgoing calls, MIR hazards (`implicit_try`, `implicit_drop`, `unwind_cleanup`, `live_guard_at_call`, `vtable_unsize`, `slice_unsize`, `panic_abort`), `#[cfg]` status and compiler and analyzer diagnostics.

**Hints policy:** `sop_reminder`, `example_queries`, and `agent_sop` appear only on `index` / `reindex` output and on empty query results (errors print the `parseltongue sop` pointer on stderr). Pass `--hints` to force them onto any query response; `--no-hints` or `PARSELTONGUE_HINTS=0` suppresses them everywhere.

### Step 3 — Escalate to Targeted SQL or CBM Only When Needed (Max 2 SQL Calls Before Reading Source)
`parseltongue sql "<READ_ONLY_SELECT>" [--limit N] [--format json|tsv] .` returns at most **50 rows by default** and reports `{row_count, total_rows, truncated}`; pass `--limit 0` for every row. Use `--format tsv` (header line + tab-separated rows) for wide scans — it costs far fewer tokens than JSON.
- **Trait/default-method audit:**
  ```sql
  SELECT trait_name, impl_type, impl_kind, file_path, line_start, line_end, overridden_methods_json, inherited_default_methods_json
  FROM v2_trait_impls WHERE trait_name LIKE '%<Trait>%' OR impl_type LIKE '%<Type>%';
  ```
- **Hidden control flow, `Drop`, vtables, `?`, or lock guards (L2 MIR):**
  ```sql
  SELECT build_config, relation, owner_short, target_short, file_path, line_start, guard_types_json
  FROM v2_mir_control_flow
  WHERE relation IN ('implicit_try','implicit_drop','unwind_cleanup','live_guard_at_call','vtable_unsize','slice_unsize','panic_abort')
    AND file_path LIKE '%<file>%'
  ORDER BY line_start;
  ```
- **Compiler / `#[cfg]` inactive-code diagnostics:**
  ```sql
  SELECT crate_name, file_path, line_start, severity, code, message, evidence_source
  FROM v2_diagnostics WHERE severity IN ('error','warning') OR code LIKE '%inactive_code%';
  ```
- **Cross-file callers:**
  ```sql
  SELECT owner, target_short, file_path, line_start
  FROM v2_call_edges WHERE target_short = '<Symbol>' ORDER BY file_path, line_start;
  ```
- **CBM cross-file search (verified verbs only):** `index_repository`, `list_projects`, `get_architecture`, `search_graph`, `search_code`, `trace_path`, `get_code_snippet`, `query_graph`, `get_graph_schema`, `index_status`, `detect_changes`, `manage_adr`.

### Step 4 — Edit Early, Test Immediately, Never Surrender With Zero Edits
1. **Stop exploring once grounded:** After the focused verbs (or one `inspect`) and at most 2 targeted `sql` queries, read the exact target lines and apply your edit. Do not run consecutive unfocused SQL loops before editing.
2. **Verify immediately after every edit:** Right after editing, run the targeted offline Cargo test (`cargo test --offline [--features F] --test <name>` or `-p <crate>`). Never end a session without running tests against your edit.
3. **Iterate on failures:** If tests fail or do not compile, read the exact error, inspect the relevant span (`parseltongue diag <FILE>` / `parseltongue inspect` / `read_file`), fix, and re-run until green. Never give up with zero edits.
4. **Stop as soon as verified:** Once the targeted test suite passes, reply with a concise summary and no tool calls.

---

## 3. CLI Reference

```bash
parseltongue index [WORKSPACE] [--features F1,F2] [--all-features] [--package P] [--tests | --no-tests | --all-targets] [--cooldown-secs N] [--force] [--no-hints]
parseltongue reindex [WORKSPACE] [--features F1,F2] [--package P] [--tests | --no-tests | --all-targets] [--no-hints]
parseltongue config [--cooldown-secs N] [WORKSPACE]

parseltongue def <SYMBOL> [--file PATH] [--include-deps] [--limit N] [--hints] [WORKSPACE]
parseltongue callers <SYMBOL> [--file PATH] [--limit N] [--hints] [WORKSPACE]
parseltongue callees <SYMBOL> [--file PATH] [--internal-only] [--limit N] [--hints] [WORKSPACE]
parseltongue impls <TRAIT_OR_TYPE> [--file PATH] [--limit N] [--full] [--hints] [WORKSPACE]
parseltongue hazards <SYMBOL_OR_FILE> [--file PATH] [--kind try|drop|guard|vtable|slice|panic] [--limit N] [--full] [--hints] [WORKSPACE]
parseltongue cfg [SYMBOL_OR_FILE] [--file PATH] [--feature F] [--limit N] [--hints] [WORKSPACE]
parseltongue diag [FILE] [--severity error|warning|weak_warning|hint] [--include-inactive] [--limit N] [--hints] [WORKSPACE]
parseltongue refs <SYMBOL> [--file PATH] [--include-deps] [--limit N] [--hints] [WORKSPACE]
parseltongue outline <FILE> [--limit N] [--hints] [WORKSPACE]

parseltongue inspect <SYMBOL_OR_FILE> [--file PATH] [--sections CSV] [--limit N] [--max-bytes N] [--workspace-only | --include-deps] [--full] [--hints | --no-hints] [WORKSPACE]
parseltongue sql "<READ_ONLY_SELECT>" [--limit N] [--format json|tsv] [--hints | --no-hints] [WORKSPACE]
parseltongue schema [--json] [WORKSPACE]
parseltongue cbm <TOOL> [--flag value ...]
parseltongue sop [--install [--repo [DIR] | --global]]
```

`WORKSPACE` defaults to `.`. Exit codes: `0` ok · `1` unrecovered build/tool failure · `2` malformed CLI/SQL · `3` snapshot or workspace not found · `4` DB/IO error.

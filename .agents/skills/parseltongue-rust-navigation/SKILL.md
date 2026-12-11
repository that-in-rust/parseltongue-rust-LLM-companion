---
name: parseltongue-rust-navigation
description: Use Parseltongue v2 with rustc THIR/MIR, rust-analyzer, and Codebase Memory to investigate Rust callers, trait impls, feature-gated modules, and Level-2 MIR hazards.
---

# Parseltongue v2.0.5 — Rust Compiler + rust-analyzer + CBM Operating Procedure (SOP)

Parseltongue is an **offline Rust LSP for coding agents**. Follow this exact workflow to locate the root cause fast, edit accurately, and verify with targeted tests. Install this SOP as an agent skill anytime with `parseltongue sop --install [--repo | --global]`.

---

## 1. Strict 6-Table Schema (`.parseltongue/graph.duckdb`)

`parseltongue index` runs `rustc` THIR/MIR + `rust-analyzer` LSIF/diagnostics + `codebase-memory-mcp` (CBM) and writes **exactly 6 tables + 2 views**:

| Table / View | Scope | Key Columns |
|---|---|---|
| `v2_edges` *(views: `v2_call_edges`, `v2_mir_control_flow`)* | Per `--features` / `--package` | `build_config`, `crate_name`, `relation`, `owner`, `owner_short`, `target`, `target_short`, `file_path`, `line_start`, `guard_types_json`, `evidence_source` |
| `v2_trait_impls` | Compiler + RA span-resolved | `trait_name`, `impl_type`, `impl_kind` (`trait`\|`inherent`\|`macro_expanded`), `impl_header`, `file_path`, `line_start`, `line_end`, `overridden_methods_json`, `inherited_default_methods_json`, `default_methods_status`, `evidence_source` |
| `v2_ra_symbols` | Workspace default features | `symbol_id`, `symbol_short`, `symbol_kind`, `module_path`, `signature`, `def_file`, `def_line` |
| `v2_ra_references` | Workspace default features | `symbol_id`, `symbol_short`, `ref_kind`, `file_path`, `line_start`, `col_start` |
| `v2_diagnostics` | `rustc` (per `--features`) + RA (default features) | `crate_name`, `file_path`, `line_start`, `line_end`, `severity`, `code`, `message`, `evidence_source` (`rustc`\|`rust_analyzer`) |
| `v2_index_metadata` | Per `features_csv` (`""` for default) | `features_csv`, `available_features_json`, `inactive_code_files_json`, `cbm_project_name`, `freshness` |

**Boundary rule:** CBM data lives in CBM's own store (`cbm_project_name`), not DuckDB. Query DuckDB with `inspect`/`sql`, and CBM with `cbm`.
**Hybrid rule:** Parseltongue **augments** literal `grep` / `ripgrep` rather than replacing it — use `grep` for exact literal strings/error messages, and use Parseltongue for compiler-resolved calls, trait dispatch, inherited default methods, macro-expanded impls, `#[cfg]` feature shards, and Level-2 MIR hazards (`Drop`, `MutexGuard`, `?`, `dyn` vtables).

---

## 2. Mandatory 4-Step Workflow

### Step 1 — Feature-Aware Index (Turn 1)
1. Call `parseltongue index .` once.
2. Immediately inspect `available_features`, `inactive_code_files`, and `example_queries` in the JSON output:
   - If the issue involves an optional feature (e.g., `serde`, `alloc`, `full`) or a target file appears in `inactive_code_files`, run `parseltongue index . --features <F>` (or `parseltongue reindex . --features <F>` for a clean slate) **immediately before querying**.
   - Remember `v2_ra_symbols`/`v2_ra_references` reflect **default features**; `v2_edges` and `parseltongue inspect` cover active `--features` shards directly.

### Step 2 — One-Shot `inspect` First (Turn 2)
Run `parseltongue inspect <SYMBOL_OR_FILE> [--file PATH] .` for the primary symbol, trait, or `.rs` file in the issue. One call returns:
- Exact definitions & references
- Span-resolved `trait`, `inherent`, and `macro_expanded` impls (including zero-call derives) + `inherited_default_methods`
- Incoming/outgoing calls resolved by narrowest impl span
- Inline Level-2 MIR hazards (`implicit_try`, `implicit_drop`, `unwind_cleanup`, `live_guard_at_call`, `vtable_unsize`)
- `#[cfg]` `inactive_code_files` hints, unified `rustc` + `rust_analyzer` diagnostics, and 5–6 ready-to-run `example_queries`

### Step 3 — Escalate to Targeted SQL or CBM Only When Needed (Max 2 SQL Calls Before Reading Source)
- **Trait/default-method audit:**
  ```sql
  SELECT trait_name, impl_type, impl_kind, file_path, line_start, line_end, overridden_methods_json, inherited_default_methods_json
  FROM v2_trait_impls WHERE trait_name LIKE '%<Trait>%' OR impl_type LIKE '%<Type>%';
  ```
- **Hidden control flow, `Drop`, vtables, `?`, or lock guards (L2 MIR):**
  ```sql
  SELECT build_config, relation, owner_short, target_short, file_path, line_start, guard_types_json
  FROM v2_mir_control_flow
  WHERE relation IN ('implicit_try','implicit_drop','unwind_cleanup','live_guard_at_call','vtable_unsize')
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
1. **Stop exploring once grounded:** After `inspect` and at most 2 targeted `sql` queries, read the exact target lines and apply your edit. Do not run consecutive unfocused SQL loops before editing.
2. **Verify immediately after every edit:** Right after editing, run the targeted offline Cargo test (`cargo test --offline [--features F] --test <name>` or `-p <crate>`). Never end a session without running tests against your edit.
3. **Iterate on failures:** If tests fail or do not compile, read the exact error, inspect the relevant span (`parseltongue inspect` / `read_file`), fix, and re-run until green. Never give up with zero edits.
4. **Stop as soon as verified:** Once the targeted test suite passes, reply with a concise summary and no tool calls.

---

## 3. CLI Reference

```bash
parseltongue index [DIR] [--features F1,F2] [--package P] [--cooldown-secs N] [--force] [--no-hints]
parseltongue reindex [DIR] [--features F1,F2] [--package P] [--no-hints]
parseltongue config [--cooldown-secs N] [DIR]
parseltongue inspect <SYMBOL_OR_FILE> [--file PATH] [DIR] [--no-hints]
parseltongue sql "<READ_ONLY_SELECT>" [DIR] [--no-hints]
parseltongue schema [DIR]
parseltongue cbm <TOOL> [--flag value ...]
parseltongue sop [--install [--repo [DIR] | --global]]
```

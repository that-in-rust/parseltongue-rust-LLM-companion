# Parseltongue v2.0.4 — Rust Compiler + rust-analyzer + CBM Operating Procedure (SOP)

Parseltongue is an **offline Rust LSP for coding agents**. Follow this exact workflow to locate the root cause fast, edit accurately, and verify with targeted tests.

---

## 1. Strict 6-Table Schema (`.parseltongue/graph.duckdb`)

`parseltongue index` runs `rustc` THIR/MIR + `rust-analyzer` LSIF/diagnostics + `codebase-memory-mcp` (CBM) and writes **exactly 6 tables + 2 views**:

| Table / View | Scope | Key Columns |
|---|---|---|
| `v2_edges` *(views: `v2_call_edges`, `v2_mir_control_flow`)* | Per `--features` / `--package` | `build_config`, `crate_name`, `relation`, `owner`, `owner_short`, `target`, `target_short`, `file_path`, `line_start`, `guard_types_json`, `evidence_source` |
| `v2_trait_impls` | Compiler + RA span-resolved | `trait_name`, `impl_type`, `impl_kind` (`trait`\|`inherent`\|`macro_expanded`), `impl_header`, `file_path`, `line_start`, `line_end`, `overridden_methods_json`, `inherited_default_methods_json`, `default_methods_status`, `evidence_source` |
| `v2_ra_symbols` | Workspace default features | `symbol_id`, `symbol_short`, `symbol_kind`, `module_path`, `signature`, `def_file`, `def_line` |
| `v2_ra_references` | Workspace default features | `symbol_id`, `symbol_short`, `ref_kind`, `file_path`, `line_start`, `col_start` |
| `v2_diagnostics` | `rustc` (per `--features`) + RA (default features) | `crate_name`, `file_path`, `line_start`, `line_end`, `severity`, `code`, `message`, `evidence_source` (`rustc`\|`ra_diagnostics`) |
| `v2_index_metadata` | Per `features_csv` | `features_csv`, `available_features_json`, `inactive_code_files_json`, `cbm_project_name`, `freshness` |

**Boundary rule:** CBM data lives in CBM's own store (`cbm_project_name`), not DuckDB. Query DuckDB with `inspect`/`sql`, and CBM with `cbm`.

---

## 2. Mandatory 4-Step Workflow

### Step 1 — Feature-Aware Index (Turn 1)
1. Call `parseltongue index .` once.
2. Immediately inspect `available_features` and `inactive_code_files` in the JSON output:
   - If the issue involves an optional feature (e.g., `serde`, `alloc`, `full`) or a target file appears in `inactive_code_files`, run `parseltongue index . --features <F>` (or `parseltongue reindex . --features <F>` for a clean slate) **immediately before querying**.
   - Remember `v2_ra_symbols`/`v2_ra_references` reflect **default features**; `v2_edges` and `pt_inspect` cover active `--features` shards directly.

### Step 2 — One-Shot `inspect` First (Turn 2)
Run `parseltongue inspect <SYMBOL_OR_FILE> [--file PATH] .` for the primary symbol, trait, or `.rs` file in the issue. One call returns:
- Exact definitions & references
- Span-resolved `trait`, `inherent`, and `macro_expanded` impls + `inherited_default_methods`
- Incoming/outgoing calls resolved by narrowest impl span
- Inline Level-2 MIR hazards (`implicit_try`, `implicit_drop`, `unwind_cleanup`, `live_guard_at_call`, `vtable_unsize`)
- `#[cfg]` `inactive_code_files` hints and unified `rustc` + RA diagnostics

### Step 3 — Escalate to Targeted SQL or CBM Only When Needed
- **Trait/default-method audit:**
  ```sql
  SELECT trait_name, impl_type, impl_kind, file_path, line_start, line_end, overridden_methods_json, inherited_default_methods_json
  FROM v2_trait_impls WHERE trait_name LIKE '%<Trait>%' OR impl_type LIKE '%<Type>%';
  ```
- **Hidden control flow, `Drop`, vtables, `?`, or lock guards (L2 MIR):**
  ```sql
  SELECT build_config, relation, owner_short, target_short, file_path, line_start, guard_types_json
  FROM v2_edges
  WHERE relation IN ('implicit_try','implicit_drop','unwind_cleanup','live_guard_at_call','vtable_unsize')
    AND file_path LIKE '%<file>%'
  ORDER BY line_start;
  ```
- **Compiler / `#[cfg]` inactive-code diagnostics:**
  ```sql
  SELECT crate_name, file_path, line_start, severity, code, message, evidence_source
  FROM v2_diagnostics WHERE severity IN ('error','warning') OR code LIKE '%inactive_code%';
  ```
- **CBM cross-file search (verified verbs only):** `index_repository`, `list_projects`, `get_architecture`, `search_graph`, `search_code`, `trace_path`, `get_code_snippet`, `query_graph`, `get_graph_schema`, `index_status`, `detect_changes`, `manage_adr`.

### Step 4 — Edit Early, Test Immediately, Never Surrender With Zero Edits
1. **Stop exploring once grounded:** As soon as you locate the buggy function/impl, read its exact lines and apply the edit. Do not spend extra turns on tangential files.
2. **Verify immediately after every edit:** Right after editing, run the targeted offline Cargo test (`cargo test --offline [--features F] --test <name>` or `-p <crate>`). Never end a session without running tests against your edit.
3. **Iterate on failures:** If tests fail or do not compile, read the exact error, inspect the relevant span (`pt_inspect` / `read_file`), fix, and re-run until green. Never give up with zero edits.
4. **Stop as soon as verified:** Once the targeted test suite passes, reply with a concise summary and no tool calls.

---

## 3. CLI Reference

```bash
parseltongue index [DIR] [--features F1,F2] [--package P] [--force]
parseltongue reindex [DIR] [--features F1,F2] [--package P]
parseltongue inspect <SYMBOL_OR_FILE> [--file PATH] [DIR]
parseltongue sql "<READ_ONLY_SELECT>" [DIR]
parseltongue schema [DIR]
parseltongue cbm <TOOL> [--flag value ...]
parseltongue sop
```

# Proposed v2.0.4 SOP Changes (`docs/parseltongue-sop/SOP.md`)

> **Goal:** Solve every failure mode seen in v2.0.3 traces (`bincode-475` default-feature blind spot, `bytes-361` unused MIR control-flow, `clap-2529` exploratory SQL + CBM tool-name churn) while **preserving 100% of the 6-table deep reference depth**.

## What Changes in `SOP.md`

### 1. Add Section 0 at the Very Top: **Mandatory 4-Step Triage Protocol**
Before any SQL schema or recipe, give the agent an unmistakable operational checklist:

1. **Step 1 — Feature-Aware Index (Turn 1):**
   - Run `parseltongue index .` (or `--features <F>` / `--all-features` immediately if the issue mentions a feature flag such as `serde`, `alloc`, `no_std`, or `tokio`).
   - Inspect `available_features` and `inactive_code_files` in the JSON response. If any file relevant to the issue appears in `inactive_code_files`, **re-index with `--features <F>` or `--all-features` before running any query.**
2. **Step 2 — Route to the Right One-Shot Verb First (Turn 2):**
   Use the verb table before writing custom SQL:

   | Question | Mandatory First Command | Why |
   |---|---|---|
   | Who implements trait `T` / what methods are overridden or inherited? | `parseltongue impls <TraitOrType> .` | Separates `impl` blocks from `use`/`where` in `< 50 ms` |
   | Hidden `?`, `Drop`, unwind cleanup, or held lock guards? | `parseltongue flow <Symbol> [--file PATH] .` | Surfaces Level 2 MIR control-flow directly |
   | Is this file/branch compiled under active `#[cfg]` features? | `parseltongue cfg <FileOrSymbol> .` | Combines `v2_build_coverage` + `v2_ra_diagnostics` `inactive_code` |
   | Exact callers, callees, or symbol references? | `parseltongue lookup <Symbol> [--file PATH] [--line N] .` | Ranked `v2_edges` + `v2_ra_symbols` + `v2_ra_references` |
   | Cross-table analytical joins or bulk audits? | `parseltongue sql "<SQL>" .` | Full read-only DuckDB access across all 6 tables |

3. **Step 3 — Edit Horizon Rule (Prevent Exploratory Churn):**
   - Once a verb identifies the target file and span, read the file and make the edit.
   - Do **not** run more than 3 consecutive exploratory SQL/CBM queries without reading or editing source code.
   - Never guess CBM tool names — use only the exact verified CBM verbs listed in the CBM Quick Reference.
4. **Step 4 — Targeted Verification + Diagnostics Check:**
   - Run only the targeted test (`cargo test --offline [--features F] --test <name>` or `-p <crate>`), never a blanket `cargo test` across unrelated crates.
   - Check `v2_ra_diagnostics` for newly introduced `error` / `warning` spans if needed, then stop once tests pass.

### 2. Add a Concrete **CBM Exact Verb Cheat-Sheet** (Fixes `clap2529-C` T06-T11)
Include the exact 5 valid CBM tool names and JSON argument shapes so the agent never invents `search_code` or `search_pattern`:
- `list_projects` (`{}`)
- `index_repository` (`{"repo_path": "."}`)
- `search_graph` (`{"project": "<name>", "name_pattern": "..."}`)
- `trace_call_path` (`{"project": "<name>", "function_name": "..."}`)
- `get_code_snippet` (`{"project": "<name>", "qualified_name": "..."}`)

### 3. Add a **Feature-Flag & `#[cfg]` Diagnostic Playbook** (Fixes `bincode475-C`)
- Explicitly warn that `v2_ra_symbols`, `v2_ra_references`, and `v2_ra_diagnostics` reflect workspace default features, while `v2_edges` reflects the exact `--features` / `--all-features` passed to `parseltongue index`.
- Provide the exact 2-step recipe when `lookup` returns `not_found` on a feature-gated symbol:
  1. Check `v2_ra_diagnostics WHERE code = 'inactive_code'` (or `parseltongue cfg <file>`).
  2. Re-run `parseltongue index --features <F> .` (or `--all-features`) and query `v2_edges WHERE build_config LIKE '<F>:%'`.

### 4. Keep 100% of Existing Deep 6-Table Reference Intact
- Retain all 6 table schemas (`v2_edges`, `v2_ra_symbols`, `v2_ra_references`, `v2_ra_diagnostics`, `v2_build_coverage`, `v2_index_metadata`), provenance rules, broken-target semantics, and full SQL recipes verbatim below the triage protocol.

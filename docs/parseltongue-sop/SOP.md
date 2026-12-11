# Parseltongue v2 — Deep Rust Compiler + rust-analyzer + CBM Operating Procedure (SOP)

Parseltongue is an **offline Rust LSP for coding agents**. Deep-Work Principle: **depth and truthfulness come first** — never guess missing compiler facts, never skip escalation rungs, and never truncate exhaustive audits with arbitrary `LIMIT`s when completeness matters.

---

## 0. Architecture & Artifact Map (What Actually Runs Behind the Scenes)

`parseltongue index` runs **four concurrent jobs** and persists into **two separate local stores**:

| Store | Engine / Job | Tables / Views (Strict 6 Tables + 2 Views) | Feature Scope | Works on Broken Repos? |
|---|---|---|---|---|
| `.parseltongue/graph.duckdb` | **1. `rustc` THIR + MIR** | `v2_edges` (views: `v2_call_edges`, `v2_mir_control_flow`), `v2_trait_impls`, `v2_index_metadata` | **Exact per `--features` / `--package`** (`features_csv`) | L1 fallback + `rustc` JSON errors in `v2_diagnostics` |
| `.parseltongue/graph.duckdb` | **2. `rust-analyzer lsif`** | `v2_ra_symbols`, `v2_ra_references`, structural rows in `v2_trait_impls` | **Workspace default features only** | Yes |
| `.parseltongue/graph.duckdb` | **3. Unified Diagnostics (`rustc` + RA)** | `v2_diagnostics` (`evidence_source = 'rustc' \| 'rust_analyzer'`), bounded by `--ra-timeout-secs` (default `60s`) | `rustc` per `--features`; RA default features | Yes (`E0382`/`E0053` + RA) |
| CBM local graph DB | **4. `codebase-memory-mcp` (v0.12.1)** | Separate structural graph (use `cbm_project_name` from `v2_index_metadata`) | Source-level, feature-agnostic | Yes |

> **4-Command Primary Interface:** Use **`index` / `reindex`**, **`inspect <SYMBOL_OR_FILE>`** (one-shot `< 50 ms` context card covering definitions, verified vs. structural trait impls, callers/callees, inline MIR hazards, `#[cfg]` status, and `rustc` + RA diagnostics), **`sql`**, and **`cbm`** (`lookup` and `impls` remain supported as backward-compatible aliases).
>
> **Critical boundary rule:** CBM data does **not** live inside `.parseltongue/graph.duckdb`. Query DuckDB with `inspect` / `sql` (or `lookup` / `impls`), and query CBM with `parseltongue cbm <tool> --flags...`.

---

## 1. Mandatory Operating Procedure (P0 -> P4)

Follow these phases in order. Most agent failures happen in the gaps between commands (wrong feature shard, wrong escalation rung, or exploratory churn).

### P0 — Feature & Symptom Triage (<= 2 reads)
1. Read the issue / failing test and inspect `Cargo.toml` `[features]`.
2. Classify the question:
   - **(a) Trait / default-method coverage** (e.g., *"all `impl Trait` must override `foo`"*) -> route to **`parseltongue impls` FIRST**.
   - **(b) Hidden control flow** (`?`, implicit `Drop`, panic/unwind cleanup, lock guards held across calls) -> route to **Level 2 `v2_edges` MIR SQL**.
   - **(c) Feature-gated / `#[cfg]` behavior** -> record the exact feature names (e.g., `serde`, `full`, `alloc`).
   - **(d) Callers / callees / macro-expanded call sites** -> route to **`parseltongue lookup`**.

### P1 — Feature-Aware Index & Coverage Gate (Mandatory Before Any Graph Query)
```bash
# Default build (reuses unchanged snapshot in ~100ms; 180s cooldown on repeated .rs edits)
parseltongue index .
# Manual immediate rebuild (bypasses 3-minute cooldown)
parseltongue reindex .
# Feature-enabled or single-package build (MANDATORY when touching #[cfg(feature = "...")] or large monorepos)
parseltongue index . --features serde,alloc
parseltongue index . --package my-crate
# One-shot context card for any symbol, trait, or .rs file (< 50 ms offline!)
parseltongue inspect FastCodec .
parseltongue inspect src/bin/server.rs .
```
**Post-index coverage gate (mandatory on feature-sensitive tasks):**
```sql
SELECT features_csv, available_features_json, inactive_code_files_json, freshness, cbm_indexed FROM v2_index_metadata;
SELECT build_config, crate_name, COUNT(*) AS edge_count, evidence_source FROM v2_edges GROUP BY 1, 2, 4 ORDER BY 1;
```
- If the target feature is missing from `features_csv`, or an on-disk file appears in `inactive_code_files_json`, **re-index with `--features <F>` immediately**. Never treat absence from a default-only shard as absence from the codebase.
- If `ra_diagnostics_timed_out` is `true`, `v2_diagnostics` (RA rows) is **incomplete**, not clean — re-run with a higher `--ra-timeout-secs`.

### P2 — Normative Query Escalation Ladder
Use the right verb first; escalate cleanly instead of repeating failed queries:

| Rung | Trigger | Exact Command | Next-Rung Rule |
|---|---|---|---|
| **1. Trait Impls** | Any trait / implementor / default-method audit | `parseltongue impls <TRAIT_OR_TYPE> [--file PATH] .` | Separates `impl` blocks from `use`/`where` in `< 50ms`. Cross-check with Recipe A if needed. |
| **2. Ranked Lookup** | Symbol callers, callees, or span discovery | `parseltongue lookup <SYMBOL> [--file PATH] [--line N] [--limit K] .` | If `exact_symbol_span`/`exact_symbol`, trust edges and read source. If `file_only`/`not_found`, go to Rung 3. |
| **3. RA Semantic + Diagnostics SQL** | `inspect` missed or need full signatures / `#[cfg]` inactive blocks | `parseltongue sql "<SELECT ... FROM v2_ra_symbols/references/diagnostics>" .` | Check `v2_diagnostics` for `inactive_code` if symbol seems missing. |
| **4. Level 2 MIR SQL** | **Mandatory** for any `Drop`, unwind, `?`, or lock-guard hypothesis (or after `lookup` returns `not_found`) | `parseltongue sql "SELECT relation, owner_short, target_short, file_path, line_start, guard_types_json FROM v2_edges WHERE relation IN ('implicit_try','implicit_drop','unwind_cleanup','live_guard_at_call','negative_guard_released_before_call') AND file_path LIKE '%<file>' ORDER BY line_start" .` | Never conclude "no edge" on a memory/cleanup/panic bug without running this query. |
| **5. CBM Structural Graph** | Cross-file architecture, call/data-flow path tracing, or source-level search | `parseltongue cbm <tool> --project <P> ...` (exact flags in Section 3) | Use verified flag syntax only; never guess tool names. |

### P3 — Edit Horizon & Anti-Churn Guardrails
- **Stop exploring once grounded:** As soon as the target file and span are located, read the source and make the edit. Allow **at most 1 further exploratory query** after identifying the edit site.
- **No blind repetition:** After 2 consecutive queries returning zero new information, switch rung (e.g., `lookup` -> Level 2 SQL -> feature re-index -> `cbm`) or read the file directly.
- **No zero-edit surrender:** Never conclude "nothing to fix" before completing the relevant rungs (including Level 2 MIR and feature-shard verification).

### P4 — Targeted Verification
- Run only the targeted test (`cargo test --offline [--features F] --test <name>` or `-p <crate>`), not a blanket `cargo test` across unrelated workspace members.
- Optionally query `v2_diagnostics` for `severity IN ('error', 'warning')` after re-indexing to confirm no new warnings/errors.

---

## 2. Complete CLI Reference

```bash
parseltongue index [DIR] [--features F1,F2] [--force] [--ra-timeout-secs N]
parseltongue lookup <SYMBOL> [--file PATH] [--line N] [--limit K] [DIR]
parseltongue impls <TRAIT_OR_TYPE> [--file PATH] [DIR]
parseltongue sql "<READ_ONLY_SELECT>" [DIR]
parseltongue schema [DIR]
parseltongue cbm <TOOL> [--flag value ...]
parseltongue sop
```

---

## 3. Codebase Memory MCP (`parseltongue cbm`) Exact Reference

`parseltongue cbm` passes arguments directly to `codebase-memory-mcp cli`. **Use flag syntax only** (raw JSON args are deprecated). First discover the project name with `list_projects`:

```bash
# 1. Discover exact project name
parseltongue cbm list_projects

# 2. High-level architecture (21 node labels, 23 edge types, entry points, hotspots)
parseltongue cbm get_architecture --project <P> --aspects all

# 3. Search symbols in the graph (NOTE: --name-pattern, NOT --query)
parseltongue cbm search_graph --project <P> --name-pattern "Serializer|SizeChecker" --label Struct

# 4. Search source text (NOTE: --pattern, NOT --query)
parseltongue cbm search_code --project <P> --pattern "CannotBorrowOwnedData" --file-pattern "*.rs"

# 5. Trace call or data-flow paths (NOTE: trace_path, NOT trace_call_path)
parseltongue cbm trace_path --project <P> --function-name "expand" --direction both --mode calls
parseltongue cbm trace_path --project <P> --function-name "rebuild_vec" --direction outbound --mode data_flow

# 6. Fetch exact source snippet for a graph node
parseltongue cbm get_code_snippet --project <P> --qualified-name "<QN>"
```

**Banned CBM hallucinations:** Never invoke `--query` on `search_code`, never prefix `cli` (`parseltongue cbm cli ...`), never invent `search_pattern` or `search_codebase`, and never pass raw JSON when flags are available.

---

## 4. Complete DuckDB Schema (All 6 Tables in `.parseltongue/graph.duckdb`)

All `parseltongue sql` queries are **read-only `SELECT` / `WITH` / `EXPLAIN`** (`INSERT`, `UPDATE`, `DELETE`, `ATTACH` are rejected). Always include deterministic `ORDER BY`; omit `LIMIT` when performing exhaustive audits.

### 1. `v2_edges` — Compiler Call Graph & Level 2 MIR/THIR Control Flow (`rustc`)
| Column | Meaning |
|---|---|
| `crate_name`, `build_config` | Package & build target key (e.g., `default:async-trait:proc-macro`, `features=serde:bincode:lib`). Always include `build_config` in cross-feature queries to avoid double-counting. |
| `relation` | L1: `direct_fn_def`, `indirect_fn_ptr`, `other_callable`, `vtable_unsize`. L2: `implicit_try` (`?`), `implicit_drop`, `unwind_cleanup`, `live_guard_at_call`, `negative_guard_released_before_call`. |
| `owner`, `owner_short` | Enclosing function/method (full DefPath and short name). |
| `target`, `target_short` | Callee or dropped/guarded type (full DefPath and short name). |
| `file_path`, `line_start`, `col_start`, `line_end`, `col_end` | Exact compiler-resolved 1-based source span. |
| `evidence_source` | `rustc_thir`, `rustc_mir`, `ra-hir` (broken-code L1 fallback), or `prior-build` (preserved stale shard). |
| `detail_label`, `secondary_type`, `guard_types_json` | Extra L2 metadata (held `MutexGuard`/`RwLockGuard` types, macro/expansion context). |

### 2. `v2_ra_symbols` — Type-Resolved Symbols & Signatures (`rust-analyzer` LSIF, default features)
| Column | Meaning |
|---|---|
| `symbol_id` | Canonical LSIF moniker or resultSet identifier (e.g., `serde_core::ser::Serializer`). |
| `symbol_short` | Short Rust identifier (e.g., `Serializer`, `SizeChecker`). |
| `module_path` | Resolved defining module path (workspace and external dependencies). |
| `symbol_kind` | `trait`, `struct`, `enum`, `type`, `fn`, `const`, `static`, `mod`, `macro`, `field`, `unknown`. |
| `signature` | Full type-resolved Rust signature from `rust-analyzer` hover. |
| `def_file`, `def_line` | Workspace-relative definition location (`NULL` for external crate items). |
| `ref_count` | Workspace-local reference count. |
| `evidence_source` | `ra_lsif`. |

### 3. `v2_ra_references` — Cross-File Definition & Reference Sites (`rust-analyzer` LSIF, default features)
| Column | Meaning |
|---|---|
| `symbol_id`, `symbol_short`, `symbol_kind` | Joins to `v2_ra_symbols.symbol_id`. |
| `ref_kind` | `definition` or `reference`. |
| `file_path`, `line_start`, `col_start` | Workspace-relative file and 1-based line/column. |
| `evidence_source` | `ra_lsif`. |

### 4. `v2_trait_impls` — Span-Resolved Trait, Inherent & Macro Impls
| Column | Meaning |
|---|---|
| `trait_name`, `impl_type`, `impl_kind` | Trait name (empty for `inherent`/`macro_expanded`), implementing type (or compiler `{impl#N}`), and `trait` \| `inherent` \| `macro_expanded`. |
| `impl_header`, `file_path`, `line_start`, `line_end` | Source header and enclosing 1-based line span. |
| `overridden_methods_json`, `inherited_default_methods_json`, `default_methods_status` | Methods defined in the impl block, inherited defaults, and `enumerated` \| `external_trait_defaults_not_enumerated` \| `not_applicable`. |
| `evidence_source` | `rustc_thir_verified`, `rustc_thir_macro_impl`, or `ra_lsif_source_scan`. |

### 5. `v2_diagnostics` — Unified `rustc` + `rust-analyzer` Errors, Warnings & `#[cfg]` Inactive Code
| Column | Meaning |
|---|---|
| `crate_name` | Workspace crate emitting the diagnostic. |
| `file_path`, `line_start`, `line_end`, `col_start` | Workspace-relative path and 1-based span. |
| `severity` | `error`, `warning`, `weak_warning`, `hint`. |
| `code` | Diagnostic code (e.g., `E0382`, `E0053`, `RaLint("inactive_code")`). |
| `message` | Full multi-line diagnostic message. |
| `evidence_source` | `rustc` or `rust_analyzer`. |

### 6. `v2_index_metadata` — Per-Feature Freshness, Features & Inactive Files
Keyed by `features_csv`. Stores `file_count`, `max_mtime_ns`, `total_bytes`, `rustc_version`, `git_rev`, `index_attempt_id`, `indexed_at_epoch_ms`, `cbm_indexed`, `freshness` (`current` | `stale` | `unavailable`), `available_features_json`, `indexed_packages_csv`, `cbm_project_name`, `ra_lsif_status`, `ra_diagnostics_status`, `manifest_mtime_ns`, and `inactive_code_files_json`.

---

## 5. High-Value SQL & CLI Cookbook

### A. Exhaustive Trait Implementation Audit (Run `parseltongue impls` First)
```bash
parseltongue impls serde::Serializer .
parseltongue impls MyWorkspaceTrait --file src/ .
```
Cross-check with `v2_ra_symbols` + `v2_ra_references` (filter by `symbol_kind = 'trait'` so same-named structs do not collide):
```sql
SELECT s.symbol_id, s.module_path, r.ref_kind, r.file_path, r.line_start, s.signature
FROM v2_ra_symbols s
JOIN v2_ra_references r ON s.symbol_id = r.symbol_id
WHERE s.symbol_short = 'Serializer' AND s.symbol_kind = 'trait'
ORDER BY r.file_path, r.line_start;
```

### B. Audit `#[cfg(feature = ...)]` Active vs. Inactive Code Paths
1. Check `#[cfg]`-disabled blocks in `v2_diagnostics`:
```sql
SELECT crate_name, file_path, line_start, line_end, message
FROM v2_diagnostics
WHERE code LIKE '%inactive_code%'
ORDER BY file_path, line_start;
```
2. Index the feature build (`parseltongue index . --features <F>`) and compare `build_config` shards:
```sql
SELECT build_config, owner_short, target_short, file_path, line_start
FROM v2_edges
WHERE file_path LIKE '%serde%'
ORDER BY build_config, file_path, line_start;
```

### C. Trace Hidden Control Flow: `?`, Implicit `Drop`, Unwind Cleanup & Held Lock Guards (L2 MIR)
```sql
SELECT build_config, relation, owner_short, target_short, file_path, line_start, guard_types_json
FROM v2_edges
WHERE relation IN ('implicit_try', 'implicit_drop', 'unwind_cleanup', 'live_guard_at_call', 'negative_guard_released_before_call')
  AND file_path LIKE '%bytes.rs'
ORDER BY file_path, line_start;
```

### D. Active Compiler/Analyzer Errors & Warnings (Excluding Hints & Inactive Code)
```sql
SELECT crate_name, file_path, line_start, severity, code, message, evidence_source
FROM v2_diagnostics
WHERE severity IN ('error', 'warning')
  AND code NOT LIKE '%inactive_code%'
ORDER BY file_path, line_start;
```

---

## 6. Failure-Recovery Playbooks

- **PB1 — File/symbol missing from `v2_edges`:** Confirm file exists on disk -> check `v2_build_coverage` and `v2_ra_diagnostics` (`inactive_code`) -> re-index with `--features <F>`. Never re-query the same incomplete shard.
- **PB2 — `lookup` returns `file_only` or `not_found`:** Escalate through Rung 1 (`impls`), Rung 3 (`v2_ra_symbols`/`references`), Rung 4 (L2 MIR relations), and Rung 5 (`cbm search_code`).
- **PB3 — `cbm` CLI error:** Stop guessing flags. Run `parseltongue cbm list_projects` and use only the exact verified flag syntax from Section 3.
- **PB4 — `freshness = 'stale'` or `ra_diagnostics_timed_out = true`:** Re-run `parseltongue index . [--features ...] [--ra-timeout-secs 180]` before trusting rows.

---

## 7. Truthfulness & Provenance Rules
- **Cite `evidence_source`** (`rustc_thir`, `rustc_mir`, `ra_lsif`, `ra_diagnostics`, `ra-hir`, `prior-build`) when making compiler-grounded claims.
- **Check `freshness` per `features_csv`**: `prior-build` shards are preserved from earlier runs and may be stale relative to current edits.
- **Feature-scope honesty**: `v2_edges` is exact per `--features` `build_config`; `v2_ra_symbols`, `v2_ra_references`, and `v2_ra_diagnostics` reflect workspace default features only.
- **Broken workspaces**: Use `v2_ra_diagnostics` to locate compile errors, `v2_ra_symbols`/`references` + CBM for navigation, and treat Level 2 MIR control-flow facts as explicitly `unavailable` until the crate compiles. Never guess missing L2 facts.

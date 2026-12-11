# Parseltongue v2 — Deep Rust Compiler + rust-analyzer Graph SOP

Parseltongue is an **offline Rust LSP for coding agents**. During `parseltongue index`, it runs **three complementary engines in parallel** and persists their ground truth into a single DuckDB database (`.parseltongue/graph.duckdb`):

1. **`rustc` THIR + MIR (`v2_edges`, `v2_build_coverage`)**: Exact build-active call graph, `#[cfg(feature = ...)]` compiled branches, proc-macro & declarative-macro expanded calls, Level 2 `?` early-return desugaring, and Level 2 MIR `Drop`, unwind cleanup, and live lock-guard lifetimes.
2. **`rust-analyzer` LSIF (`v2_ra_symbols`, `v2_ra_references`)**: Runs on **both clean and broken workspaces** to enrich the graph with full type-resolved Rust signatures (`hoverResult`), traits, structs, enums, type aliases, fields, canonical monikers, and every workspace definition/reference site (including every `impl Trait for Type` reference site).
3. **Codebase Memory MCP (`parseltongue cbm ...`)**: Fast source-level structural search across the entire repository.

---

## Quick Command Reference

```bash
# 1. Index workspace (reuses unchanged snapshot in ~100ms; pass --force to rebuild, --features foo,bar for feature builds)
parseltongue index .
parseltongue index --features full .

# 2. Ranked symbol + span + rust-analyzer semantic lookup (start here before custom SQL!)
parseltongue lookup <SYMBOL> [--file <PATH>] [--line <N>] [--limit <K>] .

# 3. Inspect DuckDB schema and run read-only analytical SQL
parseltongue schema .
parseltongue sql "<READ_ONLY_SELECT>" .
```

---

## Complete DuckDB Schema (All 5 Tables)

### 1. `v2_edges` — Compiler Call Graph & Level 2 MIR/THIR Control Flow (`rustc`)
| Column | Meaning |
|---|---|
| `crate_name`, `build_config` | Package & build target key (e.g. `default:async-trait:proc-macro`, `features=full:tokio:lib`). |
| `relation` | `direct_fn_def`, `indirect_fn_ptr`, `other_callable`, `implicit_try` (`?`), `implicit_drop`, `unwind_cleanup`, `live_guard_at_call`, `negative_guard_released_before_call`, `vtable_unsize`. |
| `owner`, `owner_short` | Enclosing function/method (full DefPath and short name). |
| `target`, `target_short` | Callee or dropped/guarded type (full DefPath and short name). |
| `file_path`, `line_start`, `col_start`, `line_end`, `col_end` | Exact compiler-resolved source span. |
| `evidence_source` | `rustc_thir`, `rustc_mir`, `ra-hir` (broken-code fallback), or `prior-build` (preserved stale shard). |
| `detail_label`, `secondary_type`, `guard_types_json` | Extra L2 metadata (e.g. held `MutexGuard`/`RwLockGuard` types across calls). |

### 2. `v2_ra_symbols` — Type-Resolved Symbols & Signatures (`rust-analyzer` LSIF)
| Column | Meaning |
|---|---|
| `symbol_id` | Canonical LSIF moniker or resultSet identifier (e.g. `serde_core::ser::Serializer`). |
| `symbol_short` | Short Rust identifier (e.g. `Serializer`, `SizeChecker`, `Layer`). |
| `module_path` | Resolved defining module path (works for both workspace and external dependency traits/types). |
| `symbol_kind` | `trait`, `struct`, `enum`, `type`, `fn`, `const`, `static`, `mod`, `macro`, `field`, `unknown`. |
| `signature` | Full type-resolved Rust signature from `rust-analyzer` hover (generics, `where` bounds, type alias targets). |
| `def_file`, `def_line` | Workspace-relative definition location (`NULL` for external crate items such as `serde::Serializer`). |
| `ref_count` | Number of workspace-local references to this symbol. |
| `evidence_source` | `ra_lsif`. |

### 3. `v2_ra_references` — Cross-File Definition & Reference Sites (`rust-analyzer` LSIF)
| Column | Meaning |
|---|---|
| `symbol_id`, `symbol_short`, `symbol_kind` | Links back to `v2_ra_symbols`. |
| `ref_kind` | `definition` or `reference`. |
| `file_path`, `line_start`, `col_start` | Exact workspace-relative file and 1-based line/column of every reference site. |
| `evidence_source` | `ra_lsif`. |

### 4. `v2_build_coverage` — Per-Target Compilation & Provenance Coverage
Tracks `build_config`, `crate_name`, `edge_count`, and `evidence_source` for every indexed Cargo target (including `lib`, `bin`, and `proc-macro`).

### 5. `v2_index_metadata` — Per-Feature Freshness & Workspace Stamp
Keyed by `features_csv`. Stores `file_count`, `max_mtime_ns`, `total_bytes`, `rustc_version`, `git_rev`, `index_attempt_id`, `indexed_at_epoch_ms`, `cbm_indexed`, and `freshness` (`current` | `stale` | `unavailable`). Every `sql` and `lookup` response reports live `freshness` without spawning `rustc`.

---

## High-Value Deep Investigation Recipes

### A. Find EVERY `impl Trait` or Reference Site Across the Workspace (e.g., `serde::Serializer`, `Layer`)
When auditing a trait or missing default-method override (such as `is_human_readable` or `downcast_raw`), **do not stop at `v2_edges` call sites** — query `parseltongue lookup <Trait>` (which returns `semantic_symbols` + `semantic_references`) or run:
```sql
SELECT s.symbol_kind, s.module_path, s.symbol_short, r.ref_kind, r.file_path, r.line_start, s.signature
FROM v2_ra_symbols s
JOIN v2_ra_references r ON s.symbol_id = r.symbol_id
WHERE s.symbol_short = 'Serializer'
ORDER BY r.file_path, r.line_start
LIMIT 30;
```
This reveals every type and `impl` block referencing that trait across the entire workspace — including helper types like `SizeChecker` that share the same trait.

### B. Inspect Full Type-Resolved Signatures & Type Aliases
```sql
SELECT symbol_kind, module_path, symbol_short, def_file, def_line, signature
FROM v2_ra_symbols
WHERE symbol_short IN ('Serializer', 'SizeChecker', 'Deserializer')
ORDER BY def_file, def_line;
```

### C. Audit `#[cfg(feature = ...)]` Active vs. Inactive Code Paths
Index default and feature-enabled builds into the same DuckDB snapshot, then compare `build_config`:
```sql
SELECT build_config, owner_short, target_short, file_path, line_start
FROM v2_edges
WHERE owner_short = 'my_fn'
ORDER BY build_config, line_start;
```

### D. Trace Hidden Control Flow: `?` Early Returns, Implicit `Drop`, Unwind, & Held Lock Guards
```sql
SELECT relation, owner_short, target_short, file_path, line_start, guard_types_json
FROM v2_edges
WHERE relation IN ('implicit_try', 'implicit_drop', 'unwind_cleanup', 'live_guard_at_call')
  AND file_path LIKE '%db.rs'
ORDER BY line_start
LIMIT 30;
```

---

### E. Source-Classified Trait Impls & Overridden vs. Inherited Methods (`parseltongue impls`)
Use `parseltongue impls` to separate actual `impl Trait for Type` blocks from `use` imports and `where` bounds, and inspect overridden vs. inherited default methods offline in `< 50 ms`:
```bash
parseltongue impls serde::Serializer .
parseltongue impls MyWorkspaceTrait --file src/ .
```

### F. Query `v2_ra_diagnostics` (Errors, Warnings, & `#[cfg]` Inactive Code)
`v2_ra_diagnostics(crate_name, file_path, line_start, line_end, col_start, severity, code, message, evidence_source)` persists `rust-analyzer diagnostics` across the entire workspace (1-based line/column spans, `evidence_source = 'ra_diagnostics'`):
```sql
-- Active errors & warnings (excluding #[cfg] inactive_code hints)
SELECT crate_name, file_path, line_start, severity, code, message
FROM v2_ra_diagnostics
WHERE code NOT LIKE '%inactive_code%'
ORDER BY file_path, line_start
LIMIT 40;

-- Specifically audit #[cfg]-disabled blocks
SELECT crate_name, file_path, line_start, line_end, message
FROM v2_ra_diagnostics
WHERE code LIKE '%inactive_code%'
ORDER BY file_path, line_start;
```

---

## Truthfulness & Provenance Rules
- **Check `freshness`**: If `freshness` is `stale`, source files changed since indexing — re-run `parseltongue index .` before trusting compiler rows.
- **Feature-scope caveat (`v2_edges` vs. `v2_ra_*`)**: `rustc` THIR/MIR `v2_edges` is exact per `--features` build (`build_config`). `v2_ra_symbols`, `v2_ra_references`, and `v2_ra_diagnostics` reflect workspace default features (`rust-analyzer` CLI default-feature scope).
- **Check `match_quality` on `lookup`**: `exact_symbol_span` / `exact_symbol` means direct compiler call-edge hits; `file_only` / `not_found` means no direct call edge matched, so inspect `semantic_symbols`, `semantic_references`, or run `parseltongue impls <TRAIT>`.
- **Broken workspaces**: Level 1 navigation falls back to `ra-hir` / `ra_lsif` + `v2_ra_diagnostics`, while Level 2 MIR/THIR control-flow facts are explicitly `unavailable` until the crate compiles. Never guess missing L2 facts.

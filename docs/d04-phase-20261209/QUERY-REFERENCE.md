# Parseltongue v2.0.0 — DuckDB SQL Query Reference

Every SQL block in this file is executed by `cargo test` (`REQ-RUST-207.1`) against a real DuckDB snapshot produced by `parseltongue index`.

Run any query with:
```sh
parseltongue sql "<QUERY>"
```

## Schema Overview

Run `parseltongue schema` to see live tables, columns, and distinct enum values in `.parseltongue/graph.duckdb`.
- **`v2_edges`**: `crate_name`, `build_config`, `relation`, `owner`, `owner_short`, `target`, `target_short`, `file_path`, `line_start`, `col_start`, `line_end`, `col_end`, `byte_start`, `byte_end`, `evidence_source`, `from_hir_call`, `syntax_context`, `detail_label`, `secondary_type`, `basic_block`, `local_slot`, `guard_types_json`.
- **`v2_build_coverage`**: `build_config`, `crate_name`, `edge_count`, `evidence_source`.

---

## 1. Search Symbols (replaces `search`)

```sql
SELECT DISTINCT owner, owner_short, crate_name, evidence_source
FROM v2_edges
WHERE owner_short ILIKE '%alert%' OR owner ILIKE '%alert%'
ORDER BY owner
LIMIT 25;
```

## 2. Direct Callees of a Function (replaces `callees`)

```sql
SELECT owner_short, target_short, target, file_path, line_start, evidence_source
FROM v2_edges
WHERE owner_short = 'alert'
  AND relation IN ('direct_fn_def', 'indirect_fn_ptr', 'other_callable')
ORDER BY file_path, line_start;
```

## 3. Multi-Hop Callers — Cycle-Safe `WITH RECURSIVE` (replaces `callers` & `impact`)

```sql
WITH RECURSIVE callers(sym, sym_short, depth, visited) AS (
    SELECT owner, owner_short, 1, [target, owner]
    FROM v2_edges
    WHERE target_short = 'page'
      AND relation IN ('direct_fn_def', 'indirect_fn_ptr', 'other_callable')
    UNION ALL
    SELECT e.owner, e.owner_short, c.depth + 1, list_append(c.visited, e.owner)
    FROM v2_edges e
    JOIN callers c ON e.target = c.sym
    WHERE c.depth < 4
      AND e.relation IN ('direct_fn_def', 'indirect_fn_ptr', 'other_callable')
      AND NOT list_contains(c.visited, e.owner)
)
SELECT DISTINCT sym, sym_short, min(depth) AS hops
FROM callers
GROUP BY sym, sym_short
ORDER BY hops, sym;
```

## 4. Implicit `?` Conversions (replaces `implicit-try`)

```sql
SELECT owner_short, target, detail_label AS target_type, secondary_type AS residual_type,
       file_path, line_start, byte_start, byte_end
FROM v2_edges
WHERE relation = 'implicit_try'
ORDER BY file_path, line_start;
```

## 5. Lock Guards Held Across Calls (replaces `live-guards`)

```sql
SELECT owner_short, target_short, guard_types_json, basic_block, file_path, line_start
FROM v2_edges
WHERE relation = 'live_guard_at_call'
ORDER BY file_path, line_start;
```

## 6. Panic Unwind Cleanup Drops (replaces `unwind-cleanup`)

```sql
SELECT owner_short, target AS dropped_type, basic_block, local_slot, file_path, line_start
FROM v2_edges
WHERE relation = 'unwind_cleanup'
ORDER BY file_path, line_start;
```

## 7. `dyn Trait` Vtable Unsize Coercions (replaces `vtable-unsize`)

```sql
SELECT owner_short, target AS dyn_target_type, basic_block, file_path, line_start
FROM v2_edges
WHERE relation = 'vtable_unsize'
ORDER BY file_path, line_start;
```

## 8. Build Coverage & Broken-Target Provenance

```sql
SELECT crate_name, build_config, edge_count, evidence_source
FROM v2_build_coverage
ORDER BY crate_name, build_config;
```

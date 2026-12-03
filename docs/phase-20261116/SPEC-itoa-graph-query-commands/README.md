# SPEC — the three graph query commands, index

Status on 2026-12-03: parts 1 and 2 built (`80d1f592e`, `9f287627e`); part 3 written; part 4 is a stub.

Serves the [PRD](../PRD-itoa-graph-query-commands.md) and the
[ARCH](../ARCH-itoa-graph-query-commands.md). Requirements are numbered REQ-RUST-101 and
up, so they never collide with the producer's REQ-RUST-001 to 073.

| Part | Target | PRD checks | Status |
| --- | --- | --- | --- |
| [1](part-1-dataset-reader-and-search.md) | Crate, read-only dataset reader, `code-entities-search-fuzzy` | V-01, V-09 to V-14, V-16, V-17 (search) | built |
| [2](part-2-forward-callees.md) | `forward-callees-query-graph`, locations, exit 3 | V-02, V-03, V-15 | built |
| [3](part-3-reverse-callers.md) | `reverse-callers-query-graph`, gaps, frontier | V-04 to V-08 | written |
| 4 | Whole-graph properties, oracle 1, schema, read-only, determinism, SOP | V-18 to V-29 | stub |

Build order is the table order. A part starts only when the previous one is built.

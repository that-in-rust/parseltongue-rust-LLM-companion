# SPEC — the three graph query commands, index

Status on 2026-12-04: parts 1–5 built (all 29 PRD checks V-01..V-29 plus external-repo E2E test passing: 43/43 query-crate tests, 64/64 producer itoa acceptance tests).

Serves the [PRD](../PRD-itoa-graph-query-commands.md) and the
[ARCH](../ARCH-itoa-graph-query-commands.md). Requirements are numbered REQ-RUST-101 and
up, so they never collide with the producer's REQ-RUST-001 to 073.

| Part | Target | PRD checks | Status |
| --- | --- | --- | --- |
| [1](part-1-dataset-reader-and-search.md) | Crate, read-only dataset reader, `code-entities-search-fuzzy` | V-01, V-09 to V-14, V-16, V-17 (search) | built |
| [2](part-2-forward-callees.md) | `forward-callees-query-graph`, locations, exit 3 | V-02, V-03, V-15 | built |
| [3](part-3-reverse-callers.md) | `reverse-callers-query-graph`, gaps, frontier | V-04 to V-08 | built |
| [4](part-4-hardening-and-whole-graph-checks.md) | Whole-graph properties, synthetic V-23, read-only, determinism, `--help`, parked chinks | V-18, V-20..V-23, V-25..V-29 | built |
| [5](part-5-oracle-schema-and-new-repo-e2e.md) | Oracle 1 diff, frozen JSON Schema v1, CLI SOP, new-repo E2E test | V-19, V-24, V-28, V-29 | built |

Build order is the table order. A part starts only when the previous one is built.

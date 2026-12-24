# Parseltongue v2.1.5 — Astra regression contracts

## Rust work mode

CLI and compiler adapter. Spec, delivery and reliability modes. The baseline is 28cb13011. The four audits overlap, so the release criteria use observable invariants.

## Executable requirements

- REQ-RUST-267.1 WHEN indexing Rust panic paths THEN the CLI and SQL SHALL surface real Option/Result impl unwrap, expect and error variants, explicit panic, abort and bounds assertions with source locations. Safe fallbacks and user-defined names SHALL stay out.
- REQ-RUST-268.1 WHEN a wrapper delegates THEN hazards SHALL follow the selected method and concrete receiver when known, disclose ambiguity otherwise and count each build/site once even in full mode. Qualified queries SHALL retain hazards.
- REQ-RUST-269.1 WHEN querying a feature or file THEN the answer SHALL use Cargo defaults and selected feature closure, Boolean predicates, enclosing gates and the relevant package. Other builds' diagnostics SHALL not override compiler facts. Reject unknown features and honor package-qualified ones. Exclude nonmembers. Surface uncertainty for mixed or missing evidence.
- REQ-RUST-270.1 WHEN narrowing by definition THEN calls SHALL preserve cross-file callers and exclude namesakes. Qualified and alias lookups SHALL honor module paths, including multiline grouped imports. Internal callees SHALL require workspace membership.
- REQ-RUST-271.1 WHEN a guard moves, drops, branches or crosses a suspension THEN guard evidence SHALL reflect per-path ownership, including arguments and projected locals. Distinguish shutdown hooks from locks and array-to-slice from outer dyn coercion.
- REQ-RUST-272.1 WHEN builds fail, recover or change target modes THEN retained evidence SHALL disclose provenance and failures, repair SHALL remove obsolete overlay facts and indexed targets SHALL match requested coverage on reuse and force.
- REQ-RUST-273.1 WHEN inspect emits JSON THEN final UTF-8 stdout including hints, freshness and newline SHALL fit the positive byte budget or reject an impossible size. Full mode SHALL lift implicit section limits. Missing symbols SHALL receive no unrelated feature advice.
- REQ-RUST-274.1 WHEN SQL selects NULL THEN JSON and TSV SHALL represent the cell without a panic or losing adjacent values.

## Rust design

L1 owns pure identity, predicate and MIR classification. L2 uses the existing store traits, compiler evidence and DuckDB adapter to scope, aggregate and validate snapshots. L3 owns Cargo/CLI inputs, final output and errors. Exercise the existing public entry points before introducing new seams.

## Verification matrix

| req_id | test_id | test_type | assertion | metric |
| --- | --- | --- | --- | --- |
| 267 | panic | compiler + CLI | real sites and negative controls | 26/26 synthetic sites, zero fallback matches |
| 267 | panic payloads | compiler + fixture 3 | Rust 2018 macro locations survive MIR lowering | 14 panic rows including frame lines 47 and 61, 3,402 other rows |
| 268 | delegation | compiler + adapter | Vec receiver and safe sibling | zero unrelated methods, counts match stored sites |
| 268 | delegated closure | compiler + CLI | nested closure retains the selected method identity | one try site per build for bare and qualified queries |
| 268 | dynamic dispatch | compiler + CLI | dyn receiver discloses ambiguity, plain drops allow delegation | one try site for each wrapper |
| 273 | full hazards | CLI | only explicit limits cap full results | 26/26 panic sites, 2 with explicit limit |
| 269 | features | Cargo + CLI | all(a,not(b)), any(a,c) | eight combinations, zero contradictions |
| 269 | file gate counts | CLI | report matching gates even with no inactive diagnostics | three gates, one returned with limit one |
| 270 | identity | compiler + CLI | scoped callers, defs, aliases, dependencies | 1→1→1→2, 2→2→3, zero external leaks |
| 270 | internal targets | CLI | custom library and binary names survive filtering | one internal callee each, zero external |
| 271 | guards | compiler + adapter | nested locks, release, await, dyn elements | no post-release or slice vtable false positives |
| 272 | lifecycle | CLI | fail, repair and switch targets | one repaired call, 2→4→6→2 target callers |
| 272 | overlay | CLI + SQL | failed builds honor test selection and group evidence | 2→7→2 callers, two raw sources for one unchanged site |
| 272 | same-line overlay | CLI + SQL | production and test functions can share source lines | three production owners, zero test calls under --no-tests |
| 269, 272 | cache | CLI | switching feature shards restores matching diagnostics | both build orders, zero coverage conflicts |
| 273 | budget | CLI | hints on/off, long queries and full mode | 128/512/4096/8192 byte caps, >5 definitions |
| 274 | null | CLI | JSON and TSV | exit 0, preserved column count |

## Implementation plan

Run STUB → RED → GREEN → REFACTOR per boundary. Integrate isolated compiler, feature, MIR and lifecycle changes with query and CLI changes. Run formatting, workspace Clippy with warnings denied, all-target tests, release build and live Astra replays.

# Parseltongue v2.0.9 backlog

**Give agents focused, bounded query verbs backed by accurate compiler facts.** v2.0.9 expands the narrow `inspect`-only scope of [v2.0.8](../v208/backlog.md) after GLM-4.7's 4/10 review on `hex` (~700 lines) and a 4-track codebase audit exposed two coupled problems: the CLI offers only one firehose verb (`inspect`) plus raw SQL, and several indexed facts are incomplete or mislabeled.

All v2.0.8 scope-before-ranking, compact-region, evidence-backed hint, and metamorphic invariants are folded into v2.0.9.

## P0 · [Focused agent verbs and size-bounded JSON](./a01-agent-query-api-and-accuracy-executable-specs.md#req-rust-2531)

`inspect src/lib.rs` returned 59 KB and `inspect FromHex` returned 56 KB on a 700-line crate, truncating mid-JSON under agent tool caps. Meanwhile `lookup` and `impls` are wired in `main.rs` but missing from `--help` and the SOP, `sql` has no default row cap, and `example_queries` repeats `MyType` boilerplate on every call.

- Expose focused single-purpose verbs: `def`, `callers`, `callees`, `impls`, `hazards`, `cfg`, `diag`, `refs`, `outline`.
- Turn `inspect` into a compact summary card with `--sections`, `--limit`, `--max-bytes` (default 8192), and `{total, returned, truncated}` on every list.
- Cap `sql` at 50 rows by default (`--limit 0` for all), add `--format json|tsv`, add `schema --json` with views, and emit guidance hints only on `index`, empty results, or errors (or with `--hints`).

## P0 · [Honest target coverage, trait callers, and two-step `--file`](./a01-agent-query-api-and-accuracy-executable-specs.md#req-rust-2541)

Only `lib`, `proc-macro`, and `bin` targets are discovered; test/bench/example targets vanish silently, so `encode_to_slice` returned 0 callers even though 3 test callers existed in `v2_ra_references`. `inspect FromHex` returned `incoming: []` because 163 `implicit_try` rows mentioning `FromHexError` consumed the single unordered `LIMIT 120` before the `decode -> FromHex::from_hex` call edge. And `--file` currently filters edge locations after global limits, hiding cross-file callers (`format_trace` dropped from 1 to 0).

- Discover all Cargo target kinds, record explicit `target_coverage` statuses, and add `--tests` / `--all-targets` sharding.
- Report `incoming_coverage` on caller queries and surface unmatched `v2_ra_references` sites as separately labeled `unresolved_reference_sites`.
- Split edge queries into per-bucket ordered queries, resolve trait/type queries to their method identities, and apply `--file` in SQL to disambiguate the definition while keeping cross-file callers visible.

## P0 · [Accurate macro impls, blanket bounds, symbol kinds, and workspace isolation](./a01-agent-query-api-and-accuracy-executable-specs.md#req-rust-2551)

On `hex`, 162 macro-generated impls stored `trait_name: ""` and `impl_type: "{impl#N}"` pinned to body line 213, blanket `impl<T: AsRef<[u8]>> ToHex for T` dropped its bound to bare `"T"`, `symbol_kind` mislabeled impls as `"struct"` and generic params as `"field"`, closure owners ended in trailing `::`, and dev-dependency `rustc_hex::FromHex` (`def_file: null`) mixed into local `FromHex` lookups.

- Recover macro impl `trait_name`, header line, and self-type template from MIR `<impl at span>` owners and stop skipping `$` headers.
- Persist `impl_generics`, `where_clause`, and `is_blanket` on `v2_trait_impls`.
- Fix RA hover kind inference and MIR closure owner parsing, and tag `v2_ra_symbols` with `origin` (`workspace` | `dependency` | `sysroot`) so workspace lookups exclude external collisions by default.

## P1 · [Signal-first MIR hazards and server-side aggregation](./a01-agent-query-api-and-accuracy-executable-specs.md#req-rust-2561)

Line 213 in `hex` exploded into 159 `implicit_try` and 159 `vtable_unsize` rows (46 KB on `inspect FromHex`), array-to-slice coercions were mislabeled `vtable_unsize`, and `implicit_drop` had `target: "unknown"` while flooding output with ordinary `Vec`/`String` drops.

- Classify `PointerCoercion(Unsize)` by target type (`vtable_unsize` only for `dyn `, `slice_unsize` for `[T]`/`str`).
- Capture MIR signature arguments and nested-scope locals for drop targets, classify drops into `guard` / `resource` / `plain`, and broaden guard detection beyond `MutexGuard`.
- Aggregate repeated MIR rows server-side by `(relation, file_path, line_start, normalized_target, drop_class)` with `count`, `owner_count`, and `sample_owners`.

## P1 · [Normalized diagnostics and evidence-backed `cfg_status`](./a01-agent-query-api-and-accuracy-executable-specs.md#req-rust-2571)

`v2_diagnostics.code` stored raw Rust `Debug` strings (`RaLint("inactive_code", WeakWarning)`) with `severity: "weak_warning"`, mismatching SOP SQL queries, while `inactive_feature_hint` fired on active `FromHex` and recommended already-enabled `alloc` on `tracing`.

- Parse diagnostic codes into clean `code`, `code_source`, and `severity_rank` at ingestion.
- Parse `inactive_code` messages into structured `{cfg_atom_kind, cfg_feature, cfg_polarity}` and emit activation hints only when a disabled feature gate covers the requested file or matched definition span and is absent from that package's expanded effective indexed features.

## Deferred beyond v2.0.9

- Multi-hop graph traversal (`--hops 2+`) and connectivity-degree ranking.
- Full `rustc_driver` (`rustc_private`) callback replacing `-Zunpretty` text dumps (tracked as a v2.2 architectural upgrade if macro self-type templates prove insufficient).
- `rust-analyzer scip` protobuf ingestion replacing LSIF hover heuristics.
- SWE-bench harness grader fixes and 6×3 rerun (tracked in [v2.0.6 backlog](../v206/backlog.md)).

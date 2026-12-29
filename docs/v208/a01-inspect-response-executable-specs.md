# Parseltongue v2.0.8 inspect response

Packet revision **2** · **review_ready** · All four claims **Proposed**
Baseline `f777ae2c76c7484785966be6d365dd5df2e89435` · [Backlog](./backlog.md) · Next action **review scope, JSON compatibility and hint policy**.

## Rust Work Mode

**Spec + Reliability** for the Rust 2024 CLI. An agent needs to distinguish an inactive region in a related file from an inactive symbol, follow a call and choose a useful next query. Scope covers the read-only `inspect` query scope, JSON projection and guidance.

The [previous guidance contract](../v205/a01-v205-executable-specs.md) requires 5–6 examples. This proposal revises its **inspect** template selection. It retains the command count, SOP reminder and opt-out. The six tables, two views, indexing, SQL output, other commands’ guidance, graph traversal, ranking criteria, cap values and benchmark runner are outside this change.

## Executable Requirements

### REQ-RUST-252.1

**Resolve scope before selecting rows.** This prerequisite for 249–251 adds a testable rule for every scoped lookup.

- **A. WHEN** `inspect <symbol> --file <path>` selects definitions, impls or edges, **THEN** it **SHALL** apply the existing normalized path-component suffix predicate to the appropriate stored path before ranking and each cap. Use the definition file for definitions, the impl file for impls and the edge location for edges. Keep the existing ranking criteria and caps within the eligible rows. Preserve build identity on edges.
- **B. WHEN** resolving the answer, **THEN** the adapter **SHALL** retain the matched identities, locations, evidence source, applicable build and freshness together through guidance selection. Distinguish a diagnostic covering the definition from a branch inside its body or a caller’s file. Related context may appear in the card. Only evidence meeting 249.B can justify activation. For multiple builds with ambiguous attribution, return a null hint and omit activation examples.
- **C. WHEN** a fixture gains unrelated rows at fixed freshness, **THEN** the scoped identities, activation decision and follow-up commands **SHALL** be invariant under the paired changes below. Compare identities as multisets with their build and location where present. Compare commands as parsed arguments. Allow workspace counts and related diagnostic context to reflect the new rows.

**Paired checks.** Start each pair from a fresh, controlled snapshot. Run the same CLI invocation before and after one change. Use a positive control for each pair so an implementation that always returns empty results fails.

1. Seed two matching `new` definitions in the requested file, an impl and a call. Add 100 higher-ranked same-name definitions plus enough matching impls and edges in other files to exceed the 60 and 120 caps. Include a path ending in `otherlog_tracer.rs` for the short filter `log_tracer.rs`. Assert the original identities survive. Add an eligible definition in the requested file and expect three.
2. Add an alphabetically first feature belonging to an unrelated package. Exercise both a missing symbol and a resolved function with no gate. Assert null advice and zero activation commands in both runs. Then give the resolved function a known, explicitly disabled gate in the applicable build and require the supported hint.
3. With a caller already linked, add an inactive diagnostic in its file, then separately in a branch below the callee’s definition line. Neither establishes that the callee is disabled. Move the single supported gate to cover the definition and expect advice. Introduce conflicting build evidence and require abstention again.

### REQ-RUST-249.1

**Compact inactive regions and explain feature state.**

- **A. WHEN** a lookup returns scoped `inactive_code` diagnostics, **THEN** each existing deduplicated region **SHALL** appear once in `cfg_status.inactive_regions` with exactly `file_path`, `line_start`, `line_end`, `message` and `evidence_source`. Preserve the original values. Other warnings and errors **SHALL** retain their full records in `diagnostics`. Preserve scoped inactive paths, workspace count, feature count, indexed features, freshness and MIR availability. The full diagnostic record remains queryable in `v2_diagnostics`.
- **B. WHEN** a current snapshot ties one unambiguous, explicitly disabled Cargo feature to the requested file or a matched definition inside the reported span, **THEN** `inactive_feature_hint` **SHALL** identify that feature and the supporting location. A suggested `index --features` command **SHALL** require a known available feature absent from the indexed feature set and no conflicting enabled evidence. Both hint and examples use the same decision.
- **C. WHEN** evidence is missing, stale, conflicting, unrelated, ambiguous, already enabled, unrecognized or solely a non-feature condition such as `test` or `doc`, **THEN** the hint **SHALL** be JSON `null` and examples **SHALL** omit feature activation. A file-level warning alone cannot establish that a particular symbol is inactive. Empty scoped results **SHALL** yield empty arrays. Never infer a gate from feature order, a filename or the absence of a feature in `features_indexed` alone.

Example of a compact region on the tracing snapshot

```json
{"file_path":"tracing-core/src/dispatcher.rs","line_start":166,"line_end":167,"message":"code is inactive due to #[cfg] directives: feature = \"alloc\" is enabled","evidence_source":"rust_analyzer"}
```

### REQ-RUST-250.1

**Omit empty call metadata.**

- **A. WHEN** serializing `calls.incoming[]` or `calls.outgoing[]`, **THEN** the CLI **SHALL** omit `detail_label` only for JSON null and `guard_types` only for an empty array. Preserve an empty string label and every populated value.
- **B. WHEN** consumers restore omitted fields as `null` and `[]` respectively, **THEN** the two lists **SHALL** equal the lists before projection for the same ordered, scoped input, including multiplicity, `relation` (even `direct_fn_def`), `build_config`, `owner`, `target`, `file_path`, `line_start` and `evidence_source`. Keep empty directions as arrays. Apply this projection only to calls. Preserve MIR hazard objects and trait and definition evidence in full.

### REQ-RUST-251.1

**Give the agent distinct next queries.**

- **A. WHEN** `inspect` succeeds with guidance, **THEN** it **SHALL** emit `sop_reminder` containing `parseltongue sop` and 5–6 distinct commands runnable from the inspected root. Exclude the original lookup even if arguments are reordered or the directory is spelled differently. A narrower `inspect --file` must add a real disambiguating constraint.
- **B. WHEN** choosing examples, **THEN** exact symbol matches **SHALL** take precedence over substring hits. For a function, cover definitions, callers, callees, MIR and diagnostics scoped to a matched file. For a type or trait include a corresponding impl query. For a file, scope examples by path. For mixed exact kinds or missing matches, use candidate definitions, paths and scoped searches to narrow the query. Avoid a guessed kind or feature. Apply an explicit `--file` where relevant. A feature command is optional only under 249.B. Empty SQL results are valid.
- **C. WHEN** names or paths contain quotes, whitespace or shell metacharacters, **THEN** examples **SHALL** preserve the literal input through argument and SQL parsing. Use safe fallback queries if a value cannot be represented. **WHEN** `--no-hints` is set, **THEN** omit only `sop_reminder` and `example_queries` from the normal card. Keep CFG evidence including the nullable hint. Preserve existing invalid-input and missing-snapshot error paths.

Five proposed follow-ups for `inspect set_global_default` on the tracing snapshot

```sh
parseltongue sql "SELECT def_file, def_line, signature FROM v2_ra_symbols WHERE symbol_short = 'set_global_default' AND symbol_kind = 'fn' LIMIT 20" .
parseltongue sql "SELECT owner, file_path, line_start FROM v2_call_edges WHERE target_short = 'set_global_default' LIMIT 20" .
parseltongue sql "SELECT target, file_path, line_start FROM v2_call_edges WHERE owner_short = 'set_global_default' LIMIT 20" .
parseltongue sql "SELECT relation, file_path, line_start FROM v2_mir_control_flow WHERE owner_short = 'set_global_default' LIMIT 20" .
parseltongue sql "SELECT * FROM v2_diagnostics WHERE file_path = 'tracing-core/src/dispatcher.rs' ORDER BY line_start LIMIT 20" .
```

The caller SQL matches three call sites. One forwarding function has the same short name as its target, so the card classifies that edge as outgoing. Compare edge identities when checking the card. A SQL row count alone would set the wrong expectation of three incoming calls.

## Rust Design (L1/L2/L3 + Traits)

- **L1** — Keep the existing row types and `CliGuidancePayload`. Use borrowed evidence to decide whether a feature recommendation is supported. Keep full diagnostics in storage.
- **L2** — In the Rust adapter’s `readonly_sql_runner.rs`, apply scope before limits in `execute_unified_symbol_inspect`. Carry resolved candidates and evidence in one internal Rust value through deduplication and selection. Determine feature eligibility before removing diagnostic fields. Select examples from query kind, exact definitions, locations and that same decision. Keep the public `build_cli_guidance_payload` entry point for existing callers.
- **L3** — In the CLI’s `run_inspect_command`, render the answer and commands from that single resolved context. Skip the separate workspace metadata read for `inspect`. The current `load_snapshot_guidance_context` merges workspace features across builds, so it cannot establish activation. Keep output serialization, error mapping and `--no-hints` at the CLI boundary.
- **Trait seam** — Reuse the existing store and read-only DuckDB boundary. Exercise pure selection with input values and persistence with `V2IndexedAdjacencyStore` snapshots. No new service, dependency or schema migration is needed.

## Verification Matrix

All tests below are planned unless explicitly described as baseline checks. Use controlled DuckDB rows for evidence states, including fresh versus stale, so cached third-party graphs are optional.

| Requirement | Test | Level | Failing condition | Status |
| --- | --- | --- | --- | --- |
| REQ-RUST-252.1 A, C | `test_scope_before_row_limits` | Adapter + CLI | Out-of-scope rows displace an eligible definition, impl or edge, a partial filename passes, build identity changes or a third eligible definition is missing | Pending |
| REQ-RUST-252.1 B–C | `test_isolate_scoped_inspect_guidance` | Adapter + CLI | An unrelated feature, caller or branch changes the decision or commands, the positive control fails, or conflicting evidence permits advice | Pending |
| REQ-RUST-249.1 A | `test_project_scoped_inactive_regions` | Adapter | Extra keys, duplicate or missing regions, lost source, changed rustc error, counts or partial MIR status, or missing raw SQL fields | Pending |
| REQ-RUST-249.1 B–C | `test_require_disabled_feature_evidence` | Unit + adapter | A current file with a single explicit disabled gate lacks advice, or an enabled, unrelated, ambiguous, unknown, stale, conflicting, `doc`, `test` or empty case suggests activation | Pending |
| REQ-RUST-250.1 A–B | `test_preserve_normalized_call_edges` | Adapter | Missing keys restore incorrectly for incoming/outgoing, direct/indirect, populated, empty string, empty array or zero-call cases. Compare full MIR, definitions and impls separately | Pending |
| REQ-RUST-251.1 A–B | `test_select_contextual_inspect_examples` | CLI | Repeated lookup, wrong impl filter, ignored file constraint, invalid example, missing SOP or wrong count on function, type, trait, file, mixed, unmatched or narrowed queries | Pending |
| REQ-RUST-251.1 C | `test_preserve_literal_query_arguments` | CLI | Quoted path or symbol changes after parsing, quiet card differs beyond two keys, missing `--file` value exits other than 2, or missing DB produces a success card | Pending |
| REQ-RUST-252.1 A–B, REQ-RUST-249.1 A–C, REQ-RUST-250.1 A–B, REQ-RUST-251.1 A–C | `test_replay_inspect_response_contract` | CLI | Cached cases violate the checks below, or generated SQL fails on fixtures 1–3 | Baseline only |

**Regression review.** Update `test_inspect_scopes_cfg_and_features` and `test_inspect_file_returns_cfg_hint` to check evidence instead of sample feature names. Fixture 2 declares `serde_bridge` behind `serde_mode` in its parent `lib.rs`. Its child-file test currently expects that name. Require a proven link to that declaration before giving the advice, otherwise assert the null fallback. Preserve a separate positive case with a directly supported gate. Extend `test_cli_responses_include_example_queries` to execute the **inspect** examples as well as the index examples. Keep coverage for `index`, `reindex` and `sql`.

## Implementation Plan

1. **STUB** — Build the paired fixtures from 252. Pin hand-written expected cards and a CLI example parser. Define the evidence, projection and guidance seams. Run `cargo check --workspace`.
2. **RED** — Start with the CLI checks, then isolate adapter failures. Reproduce lost matches and guidance on a missing symbol first. Capture the alphabetical suggestion, redundant region fields, empty call keys and repeated lookup independently.
3. **GREEN** — Apply path scope before each cap, resolve feature evidence once, project regions and calls, then generate follow-ups from that context. Execute SQL through `parseltongue sql --no-hints` and verify any indexing example in a disposable fixture copy.
4. **REFACTOR** — Remove redundant inspect metadata reads and rerun the paired checks. Document missing-key defaults and the full diagnostic SQL route in the SOP and its installed skill.
5. **VERIFY** — Run the matrix and gates. Record revision, fixture, command, result and stdout bytes for each replay. Keep expected fixtures independent of captured output.

## Quality Gate Results

Baseline replay used the Linux debug CLI from `f777ae2c7` with each cached database copied to an empty root under `.parseltongue/graph.duckdb`. Both snapshots reported `stale`. These checks exercise offline responses. They cannot establish current source coverage.

| Case | Baseline stdout | Acceptance on the same snapshot |
| --- | ---: | --- |
| `tracing-1045` / `new --file tracing-log/src/log_tracer.rs` | 0 definitions despite 2 SQL matches at global ranks 54 and 101 | Both functions at lines 98 and 201 |
| `tracing-1045` / `zzzzz_unmatchedzzzzz` | 0 matches, null hint, first example activates three features | Null hint and no feature activation command |
| `tracing-1045` / `set_global_default` | 9,066 bytes | 11 compact regions, 2 incoming and 6 outgoing calls, no activation advice, smaller valid JSON |
| `tokio-7111` / `tokio/src/macros/select.rs` | 3,538 bytes | 1 scoped inactive file out of 98, 1 disabled `doc` region, 0 calls, no activation advice, smaller valid JSON |

Measure raw UTF-8 stdout including the newline, with hints on and stderr separate. Compare parsed fields before comparing size. On the tracing card a projection omitting empty call metadata reduced compact `calls` JSON from 2,554 to 2,258 bytes. The five SQL examples above returned 3, 3, 6, 0 and 10 rows respectively. No absolute size target or agent success rate is inferred.

**Implementation gates pending** — run from the workspace root with the vendor binaries provisioned for the all-features build.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets --all-features -- --test-threads=2
cargo build --workspace --all-targets --all-features
```

## Open Questions

**CLI owner** — Is a narrower region object and optional call metadata acceptable for existing JSON consumers? This proposal uses the compact shape by default. Consumers needing column, crate, severity or lint code can query `v2_diagnostics`. If fixed keys are required, revise the wire contract before implementation.

**CLI owner** — For an inactive child module with evidence only in its parent, this proposal prefers a null hint until the module-to-gate link is established. Confirm whether resolving that link belongs in this release.

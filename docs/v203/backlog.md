# Parseltongue v2.0.3 Backlog

Trace-backed follow-ups from the `v2.0.2` 3-arm × 3-task `glm-4.7` SWE-bench run (`docs/v202/journal/002-v202-swe-benchmark-tracking.md`).

| ID | Priority | Item | Evidence from `v2.0.2` Traces | Expected Benchmark Impact |
|---|---|---|---|---|
| **V203-01** | **P0** | **Compiler-grounded `v2_trait_impls` table + `lookup` trait support** | On `bincode-C` T04, the agent queried `pt lookup serde::Serializer` and got `file_only`, missing the third `impl serde::Serializer` on `SizeChecker` (32/33 tests). | Lifts Arm C on `bincode #217` from **32/33 → 33/33** (`3/3` overall, beating both GNU grep and CBM). |
| **V203-02** | **P1** | **Inherited trait-default / overridden-method listing per `impl`** | In `bincode #217` (`is_human_readable`) and `tracing #1619` (`downcast_raw`), the bug is an un-overridden trait default method. Listing which methods each `impl Trait for Type` explicitly overrides vs inherits answers the exact bug question in one query. | Eliminates guesswork when auditing multiple trait impls for missing overrides. |
| **V203-03** | **P1** | **Focused test-target hint & compact edit-to-test guidance in SOP/lookup** | On `tracing-C`, the agent wrote the passing fix on **T05** (20.3k tok) after `pt lookup` hit `exact_symbol_span`, then burned **T06–T20 (+85k tok)** chasing unrelated `cargo test --lib` failures without feature flags. | Cuts wasted post-edit turns and token spend by ~70% on multi-crate / feature-gated workspaces. |
| **V203-04** | **P2** | **Fix `d02_broken_overlay_checks` debug timing flake & release `v2.0.2`/`v2.0.3`** | `test_query_overlay_edges_offline` measures ~67 ms in unoptimized debug builds vs its `< 50 ms` assertion (`V210-08`); `Cargo.toml` is still `2.0.1`. | 100% green `cargo test --workspace` gate and clean versioned release binaries. |

## Detailed Notes

### V203-01: `v2_trait_impls` (`impl Trait for Type` extraction)
- **What to store:** `(build_config, crate_name, trait_full, trait_short, self_type_full, self_type_short, file_path, line_start, overridden_methods, evidence_source)`.
- **How `parseltongue lookup <SYMBOL>` should use it:** When `<SYMBOL>` matches a trait or type in `v2_trait_impls` (e.g., `serde::Serializer`, `Layer`, `SizeChecker`), return matching `impl` rows alongside or ahead of `file_only` fallback so an agent sees **every** implementing type in the compiled build (including `#[cfg]`-gated impls) in one shot.

### V203-02: Overridden vs. Inherited Methods
- For each `impl Trait for Type`, record the set of explicitly defined methods in that `impl` block.
- When an agent asks about a trait + method (e.g., `serde::Serializer` + `is_human_readable`), Parseltongue can immediately highlight which impls override it and which inherit the default.

### V203-03: Preventing Post-Fix Test-Loop Burn
- Surface the crate's discovered targets/features (already known from `cargo metadata`) cleanly in `parseltongue index` / `SOP.md`, and remind agents to run the narrowest matching test target rather than broad unflagged `cargo test --lib` loops.

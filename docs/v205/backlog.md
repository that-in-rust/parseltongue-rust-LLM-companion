# Parseltongue v2.0.5 Backlog

Prioritized follow-up items grounded in the v2.0.4 live Fixture 1–3 audit, the 3×3 SWE-bench comparison (`clap-2529`, `bincode-475`, `bytes-361`), and Codebase Memory symbol traces.

---

## 1. Rich CLI Responses (`index`, `inspect`, `sql`) With 5–6 Example Queries + SOP Reminder
- **Target code:** `run_index_command` (`main.rs:266-793`), `run_inspect_command` (`main.rs:941-977`), `run_sql_command` (`main.rs:1065-1092`) in `crates/parseltongue-cli-dispatcher-binary/src/main.rs`.
- **Why:** Agents always read the CLI JSON response even when they have not opened `SOP.md`. Embedding 5–6 concrete, copy-pasteable example queries + an explicit reminder to run `parseltongue sop` (or invoke the installed skill) makes every command self-teaching.
- **Scope:**
  - Add a `sop_reminder` field (e.g., `"Run 'parseltongue sop' or invoke the parseltongue-rust-navigation skill for the full workflow."`) and an `example_queries` array (5–6 high-value, repo-aware commands) to `index`, `inspect`, and `sql` JSON outputs:
    1. Feature-aware reindex when `available_features` / `inactive_code_files` are present (`parseltongue index --features <FEAT> .`).
    2. One-shot symbol/file inspection (`parseltongue inspect <SYMBOL> .` / `parseltongue inspect <SYMBOL> --file <PATH> .`).
    3. Trait overrides + inherited defaults (`SELECT trait_name, impl_type, impl_kind, overridden_methods_json, inherited_default_methods_json FROM v2_trait_impls WHERE impl_type LIKE '%<SYM>%'`).
    4. Level-2 MIR control-flow hazards (`SELECT owner, relation, target_short, file_path, line_start FROM v2_mir_control_flow WHERE relation IN ('implicit_try','implicit_drop','unwind_cleanup','live_guard_at_call','vtable_unsize')`).
    5. Unified compiler + RA diagnostics (`SELECT file_path, line_start, severity, code, message, evidence_source FROM v2_diagnostics ORDER BY severity, file_path, line_start`).
    6. Cross-file callers / references (`SELECT owner, target_short, file_path, line_start FROM v2_call_edges WHERE target_short = '<SYM>'`).
  - Provide an optional `--no-hints` / `--quiet` flag for scripts that want bare rows only.

## 2. Significant `SOP.md` + Installable Agent Skill (`parseltongue-rust-navigation`)
- **Target files:** `docs/parseltongue-sop/SOP.md`, `.agents/skills/parseltongue-rust-navigation/SKILL.md` (currently 13 lines and still referencing legacy `parseltongue lookup`), plus CLI skill installation support.
- **Why:** Keep `SOP.md` rich and comprehensive (do **not** gut or over-compress it), ensure agents are reminded to use it, and ship it as an installable skill so any coding agent gets the full v2.0.5 workflow automatically.
- **Scope:**
  - Upgrade `.agents/skills/parseltongue-rust-navigation/SKILL.md` to mirror the full v2.0.5 SOP (strict 6-table + 2-view schema, `inspect`-first, feature shards, L2 MIR queries, unified diagnostics, CBM companion verbs, and edit-then-test discipline).
  - Add `parseltongue sop --install [--repo | --global]` (single source of truth from `docs/parseltongue-sop/SOP.md`, keeping the minimal CLI surface) writing valid `SKILL.md` YAML frontmatter + full `SOP.md` body atomically.

## 3. Systematic SOP Improvement Methods
- **Why:** Evolve `SOP.md` using trace evidence instead of guesswork.
- **Methods to standardize in v2.0.5:**
  1. **Trace-Bucket Failure Taxonomy:** Classify every failed or high-turn benchmark trace into one of 4 buckets: *(a) missed feature shard*, *(b) over-queried SQL before editing*, *(c) missed trait/MIR fact*, or *(d) model/harness quirk*. Every SOP rule must map to a real observed bucket.
  2. **A/B Prompt Ablation on the 3×3 Harness:** Benchmark `(pass_rate, median_turns, median_tokens)` before and after every SOP revision on the same task set; keep changes that improve accuracy or cut wasted turns, revert regressions.
  3. **Concrete Exploration-to-Edit Guardrail:** Address the `clap-2529-C` trace (7 consecutive `pt_sql` calls before editing) with explicit guidance to transition to reading/editing after `inspect` + targeted SQL, and document hybrid usage alongside fast literal `grep_search` (Parseltongue augments `grep`, never artificially replaces it).
  4. **Fixture-Driven Query Verification:** Keep every SQL query in `SOP.md` and CLI `example_queries` executed in CI against Fixtures 1–3 so no stale table/column name ever ships.

## 4. Fix Pure Re-Export Barrel Files in `inactive_code_files`
- **Target code:** `run_index_command` (`main.rs:266-793`) and `V2IndexMetadataRecord` (`crates/parseltongue-core-row-types/src/v2-graph-row-records.rs:177-192`).
- **Observed (Fixture 3):** `src/lib.rs` and `src/clients/mod.rs` are falsely listed in `v2_index_metadata.inactive_code_files_json` because they contain only `mod ...;` / `pub use ...;` re-exports (zero function bodies -> zero compiler edges).
- **Fix:** Exclude files whose non-comment items are purely `mod` / `use` / `extern crate` / type-alias declarations (or that have symbols/references in `v2_ra_symbols` / `v2_ra_references`) from `inactive_code_files`.
- **Acceptance:** Fixture 3 (`mini-redis`) default index reports `inactive_code_files_json = []` while Fixture 2 default index still flags `codec-core/src/serde_bridge.rs`.

## 5. Capture Zero-Call Macro-Expanded Impls in `v2_trait_impls`
- **Target code:** `extract_thir_trait_impls` (`crates/parseltongue-v2-rustc-adapter/src/readonly_sql_runner.rs:913-969`).
- **Observed (Fixture 2):** `#[derive(CodecTag)]` generates `const fn codec_tag() -> &'static str` with zero outgoing calls, so THIR emits zero call edges and no `{impl#N}` row appears in `v2_trait_impls` (whereas `#[derive(Debug, Eq, PartialEq)]` emits call edges and does appear).
- **Fix:** Emit `{impl#N}` trait/impl discovery directly from compiler HIR/THIR impl items even when the method body has zero outgoing calls.
- **Acceptance:** Fixture 2 `v2_trait_impls` includes both `#[derive(CodecTag)]` macro impls for `FastCodec` and `CompactCodec` alongside `#[derive(Debug, Eq, PartialEq)]`.

## 6. Normalize Schema Label Conventions & Sync Fixture 1–3 Expected Snapshots
- **Target code & docs:** `V2RaDiagnosticRecord.evidence_source` (`v2-graph-row-records.rs:324`), `V2IndexMetadataRecord` (`v2-graph-row-records.rs:177-192`), and `test-fixtures/fixture-{1,2,3}/expected-6-table-spec.md`.
- **Observed:**
  - `v2_diagnostics.evidence_source` emits `"ra_diagnostics"` while the v2.0.4 spec documents `"rust_analyzer"` (paired with `"rustc"`).
  - `v2_index_metadata.features_csv` stores `"default"` for default builds while the spec documents `""`.
  - Fixture 1 `expected-6-table-spec.md` expected 0 rows in `v2_diagnostics`, whereas RA legitimately reports 1 `inactive_code` diagnostic at `src/lib.rs:63` (`#[cfg(feature = "no-panic")]`).
- **Fix:** Standardize `v2_diagnostics.evidence_source` to `"rust_analyzer"` (symmetric with `"rustc"`) and default `v2_index_metadata.features_csv` to `""` (empty string for default features), and keep Fixture 1–3 `expected-6-table-spec.md` snapshots 100% synced.

## 7. Checked-In High-Differentiation Rust SWE-Bench Runner (`benchmarks/swe-bench-rust/`)
- **Why:** Replace throwaway `/tmp` scripts and small single-file tasks (where literal `grep` gets a 0.01s hit) with Rust SWE-bench tasks that are genuinely hard for both `grep` and tree-sitter CBM (hidden multi-file targets, `#[cfg]` feature gates, proc-macros/derives, trait dispatch, and `Drop`/guard/async MIR hazards).
- **6 High-Differentiation Candidate Tasks:**
  1. `tokio-rs__tokio-7111` (Multi-SWE-bench, 4 files, 3/4 hidden) — proc-macro `select!` budget-aware + `#[cfg]` + `Future`/`Poll`.
  2. `tokio-rs__tracing-1045` (Multi-SWE-bench, 5 files, 5/5 hidden) — cross-crate `Dispatch` ref ripple + `#[cfg]` + `Drop`/guard.
  3. `tokio-rs__tracing-1252` (RustBench, 5 files) — non-contextual span enter/leave (`Entered` guard / `Drop` + trait impls + `#[cfg]`).
  4. `tokio-rs__tokio-6345` (RustBench + Multi-SWE-bench, 4 files, 4/4 hidden) — `AsyncFd::new` return inner on error (`Drop`/guard + `?` `implicit_try` + `Pin`/`Future`).
  5. `serde-rs__serde-2709` (RustBench + Multi-SWE-bench, 4 files, 4/4 hidden) — `Serialize`/`Deserialize` for `Saturating<T>` (`#[cfg(feature)]` / `no_std` + macro trait impls).
  6. `boa-dev__boa-667` (RustBench, 10 files, 6/10 hidden) — self-mutating call borrow panic (live borrow/guard held across call).
- **Runner Design:**
  - Declarative `suite.json` + pre-flight gold-patch sanity check (`base + test_patch` fails, `base + patch + test_patch` passes before any LLM call).
  - Realistic hybrid 3-arm matrix: Arm A (`grep`), Arm B (`grep` + CBM), Arm C (`grep` + CBM + Parseltongue).
  - Isolated `git worktree` per run, shared `CARGO_TARGET_DIR`, and automatic trace-bucket classification (`pass`, `missed_feature`, `sql_loop`, `missed_mir`, `api_empty_abort`).

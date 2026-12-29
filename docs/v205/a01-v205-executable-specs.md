# Spec: Parseltongue v2.0.5 Self-Teaching CLI, Skill & Fixture Parity    packet revision: 2   state: implementation_ready

> Authored via `default:executable-specs`. Builds directly on shipped `v2.0.4` (`d07ebe124`, 73/73 tests green, strict 6-table + 2-view schema).
>
> - **Current Revision Observed:** `8f8dc2efe` (main; synced Fixtures 1–3 + v2.0.5 backlog)
> - **Next Authorized Action:** Implement Slices 1–3 via `STUB -> RED -> GREEN -> REFACTOR -> VERIFY`, then run pre-flight + hybrid 3-arm evaluation on the 6 high-differentiation Rust SWE-bench tasks.
> - **Out of Scope for v2.0.5:** Adding new DuckDB tables/views beyond the strict 6-table + 2-view schema, `rustc_private` custom driver, `cargo expand`, cross-repo SQL federation, `parseltongue watch`, or shrinking `docs/parseltongue-sop/SOP.md`.

---

## 0. Outcome & Unchanged Baseline

### Outcome
Coding agents and systems programmers using Parseltongue v2.0.5 get:
1. **Self-teaching CLI JSON responses** on `index`/`reindex`, `inspect`, and `sql` that include a `sop_reminder` plus **5–6 repo-aware `example_queries`** (with an opt-out `--no-hints` flag for bare-data scripting).
2. **A substantial `SOP.md` + installable `parseltongue-rust-navigation` skill** generated from a single source of truth so agents always have the full v2.0.5 workflow without trimming `SOP.md`.
3. **Zero false-positive barrel files in `inactive_code_files`** (Fixture 3 `src/lib.rs` and `src/clients/mod.rs` excluded) and **zero-call macro impl discovery** (Fixture 2 `#[derive(CodecTag)]` captured in `v2_trait_impls` via `thir-tree` item headers).
4. **100% label and row-level parity** between live DuckDB outputs and all three concrete `expected-6-table-spec.md` snapshots, plus a documented SOP-improvement loop and hybrid multi-model 3×3 SWE-bench validation.

### Unchanged Baseline (Must Keep Working)
- Strict 6-table + 2-view DuckDB schema (`v2_edges`, `v2_ra_symbols`, `v2_ra_references`, `v2_trait_impls`, `v2_diagnostics`, `v2_index_metadata`; views `v2_call_edges`, `v2_mir_control_flow`) with zero legacy tables/views.
- All 73 existing workspace tests, Fixture 3 frozen 3,384 L1+L2 oracle parity checks, 180s routine-index cooldown, clean fresh-store `reindex`, and read-only query guarantees (`inspect`, `sql`, `schema` never spawn `rustc`/`cargo`/`rust-analyzer`).
- Existing release pipeline (`.github/workflows/release.yml`) producing standalone `macos-arm64`, `macos-x86_64`, and `linux-x86_64` binaries.

---

## 1. Rust Work Mode

- **Component Type:** Multi-crate Rust CLI + compiler/analyzer DuckDB adapter library (`parseltongue-core-row-types`, `parseltongue-table-store-traits`, `parseltongue-v2-rustc-adapter`, `parseltongue-cli-dispatcher-binary`).
- **Active Modes:** `Spec` + `Delivery` + `Reliability`.
- **Naming Policy:** Local convention for public CLI/JSON fields; four-word `verb_constraint_target_qualifier` for new test functions and internal helpers.

---

## 2. Executable Requirements (`REQ-RUST-240.1` – `REQ-RUST-246.1`)

### REQ-RUST-240.1 — Rich CLI Responses With `sop_reminder` & 5–6 Repo-Aware `example_queries` (`Claim: Accepted`)
- **WHEN** `parseltongue index`, `parseltongue reindex`, `parseltongue inspect`, or `parseltongue sql` completes successfully without `--no-hints`,
- **THEN** the JSON output **SHALL** include:
  - `sop_reminder`: a non-empty string reminding the agent to read `parseltongue sop` (or invoke the installed `parseltongue-rust-navigation` skill), AND
  - `example_queries`: an array of **5 to 6** concrete, runnable CLI commands tailored to the current repository/query context (covering feature-aware reindex when `available_features` is non-empty, `inspect`, `v2_trait_impls`, `v2_mir_control_flow`, `v2_diagnostics`, and `v2_call_edges`),
- **AND** every SQL query emitted in `example_queries` **SHALL** execute with exit code `0` against any indexed v2.0.5 DuckDB snapshot.
- **Failure / Negative case:** Passing `--no-hints` **SHALL** omit both `sop_reminder` and `example_queries` from the JSON response while keeping all data fields identical.

### REQ-RUST-241.1 — Significant `SOP.md` & Installable `parseltongue-rust-navigation` Skill (`Claim: Accepted`)
- **WHEN** the user or an agent runs `parseltongue sop --install [--repo | --global]` (defaulting to `--repo` `.agents/skills/parseltongue-rust-navigation/SKILL.md`, or `--global` `~/.agents/skills/parseltongue-rust-navigation/SKILL.md`),
- **THEN** the CLI **SHALL** write a valid `SKILL.md` with YAML frontmatter (`name: parseltongue-rust-navigation`, `description: ...`) followed by the full embedded `docs/parseltongue-sop/SOP.md` body (zero truncation, zero legacy `lookup` references),
- **AND** the repository's `.agents/skills/parseltongue-rust-navigation/SKILL.md` **SHALL** stay synchronized with `docs/parseltongue-sop/SOP.md` (verified by a unit test).
- **Failure / Negative case:** If the target directory is unwritable, the command **SHALL** exit non-zero with a typed I/O error without leaving a partial file.

### REQ-RUST-242.1 — Systematic SOP Improvement Process & CI Query Verification (`Claim: Accepted`)
- **WHEN** `docs/parseltongue-sop/SOP.md` is updated in v2.0.5,
- **THEN** it **SHALL** retain substantial coverage of all 6 tables + 2 views, document the hybrid `grep_search` + Parseltongue workflow and the exploration-to-edit guardrail (avoiding consecutive unfocused `sql` loops after `inspect`),
- **AND** CI tests **SHALL** execute every fenced SQL query in `docs/parseltongue-sop/SOP.md` and every SQL query in CLI `example_queries` against Fixtures 1–3, failing on any schema/column mismatch.
- **Failure / Negative case:** Any SQL query in `SOP.md` or `example_queries` referencing a removed legacy table (`v2_build_coverage`, `v2_ra_diagnostics`, `v2_workspace_files`) or nonexistent column **SHALL** fail `cargo test`.

### REQ-RUST-243.1 — Exclude Pure Re-Export Barrel Files From `inactive_code_files` (`Claim: Accepted`)
- **WHEN** `parseltongue index` or `reindex` computes `v2_index_metadata.inactive_code_files_json`,
- **THEN** a `.rs` file with `edge_count == 0` whose non-comment, non-attribute top-level items consist solely of module/import/re-export/type-alias declarations (`mod`, `pub mod`, `use`, `pub use`, `extern crate`, `type`) **SHALL NOT** be flagged in `inactive_code_files_json`.
- **Failure / Negative case:** A feature-gated `.rs` file containing executable items (`fn`, `impl`) with `edge_count == 0` under default features (e.g., Fixture 2 `codec-core/src/serde_bridge.rs`) **SHALL** continue to appear in `inactive_code_files_json`; Fixture 3 (`mini-redis`) default index **SHALL** report `inactive_code_files_json = []`.

### REQ-RUST-244.1 — Zero-Call Macro-Expanded Impls in `v2_trait_impls` (`Claim: Accepted`)
- **WHEN** `rustc -Z unpretty=thir-tree` emits an impl item header (`{impl#N}::method`) whose body contains zero outgoing call expressions (such as `#[derive(CodecTag)]` generating `const fn codec_tag() -> &'static str`),
- **THEN** `v2_trait_impls` **SHALL** still record a `macro_expanded` row keyed by compiler `{impl#N}` identity with `overridden_methods_json` containing the method name, `default_methods_status = "not_applicable"`, and `evidence_source = "rustc_thir_macro_impl"`.
- **Failure / Negative case:** Macro-expanded impls with outgoing calls (Fixture 1 `impl_unsigned!` `{impl#4,#6,#8,#10}` and `#[derive(Clone)]` `{impl#2}`) **SHALL NOT** be duplicated or collapsed.

### REQ-RUST-245.1 — Normalized Schema Labels & Synced Fixture 1–3 Parity (`Claim: Accepted`)
- **WHEN** `parseltongue index` persists `v2_diagnostics` and `v2_index_metadata`,
- **THEN** `v2_diagnostics.evidence_source` **SHALL** use `"rust_analyzer"` (symmetric with `"rustc"`) and default `v2_index_metadata.features_csv` **SHALL** use `""` (empty string for default features),
- **AND** live DuckDB outputs for Fixtures 1, 2, and 3 **SHALL** match their respective `expected-6-table-spec.md` snapshots (`test-fixtures/fixture-{1,2,3}/expected-6-table-spec.md`).
- **Failure / Negative case:** Any drift between code constants and fixture spec labels **SHALL** fail the fixture E2E tests.

### REQ-RUST-246.1 — Checked-In High-Differentiation Rust SWE-Bench Runner (`Claim: Accepted`)
- **WHEN** the checked-in runner at `benchmarks/swe-bench-rust/` runs the high-differentiation suite (`tokio-rs__tokio-7111`, `tokio-rs__tracing-1045`, `tokio-rs__tracing-1252`, `tokio-rs__tokio-6345`, `serde-rs__serde-2709`, `boa-dev__boa-667` — chosen for hidden multi-file targets, `#[cfg]` gates, proc-macros, trait dispatch, and `Drop`/guard/async MIR hazards where both `grep` and tree-sitter CBM struggle),
- **THEN** it **SHALL** first pass a pre-flight gold-patch sanity check (`base + test_patch` fails; `base + patch + test_patch` passes) for each task before invoking any LLM,
- **AND** it **SHALL** evaluate the realistic hybrid 3-arm matrix (`Arm A: grep`, `Arm B: grep + CBM`, `Arm C: grep + CBM + Parseltongue`) in isolated `git worktree`s with shared `CARGO_TARGET_DIR`, recording pass rate, turns, tokens, wall time, and automatic trace-bucket diagnosis (`pass`, `missed_feature`, `sql_loop`, `missed_mir`, `api_empty_abort`) in `docs/v205/journal.md`.
- **Failure / Negative case:** Any task whose pre-flight gold-patch check fails **SHALL** be flagged and skipped before spending LLM tokens; model API empty-completion aborts **SHALL** be logged as `api_empty_abort` rather than conflated with navigation failures.

---

## 3. Rust Design (L1 / L2 / L3)

- **L1 (`parseltongue-core-row-types`):**
  - Keep strict 6-table record types unchanged; align `evidence_source` / default `features_csv` label constants per `OQ-2`.
  - Add pure L1 helper struct `CliGuidancePayload { sop_reminder: String, example_queries: Vec<String> }` (serializable, omitted when `--no-hints`).
- **L2 (`parseltongue-v2-rustc-adapter`):**
  - Pure barrel-file classifier `is_pure_reexport_barrel_file(source: &str) -> bool` used during `inactive_code_files` filtering.
  - Extend `thir-tree` parser to collect zero-call `{impl#N}::method` headers alongside call-bearing bodies before `extract_thir_trait_impls`.
- **L3 (`parseltongue-cli-dispatcher-binary`):**
  - Wire `CliGuidancePayload` into `run_index_command`, `run_inspect_command`, and `run_sql_command` (with `--no-hints` flag).
  - Add skill installation command (per `OQ-1`) writing YAML frontmatter + `include_str!("../../../docs/parseltongue-sop/SOP.md")` atomically via temp-file rename.

---

## 4. Verification Matrix

| req_id | test_id | test_type | assertion | metric | status |
|---|---|---|---|---|---|
| `REQ-RUST-240.1` | `test_cli_responses_include_example_queries` | integration | `index`/`inspect`/`sql` JSON contains `sop_reminder` + 5–6 runnable `example_queries`; `--no-hints` omits both | 5–6 valid queries, exit 0 | `pending` |
| `REQ-RUST-241.1` | `test_skill_install_matches_embedded_sop` | integration | Installed `SKILL.md` has valid frontmatter + exact `SOP.md` body; repo `SKILL.md` matches | 0 drift | `pending` |
| `REQ-RUST-242.1` | `test_sop_and_hint_queries_execute` | integration | Every SQL query in `SOP.md` and `example_queries` runs cleanly on Fixtures 1–3 | 0 SQL errors | `pending` |
| `REQ-RUST-243.1` | `test_barrel_files_excluded_from_inactive` | unit + E2E | Fixture 3 `inactive_code_files == []`; Fixture 2 default still flags `serde_bridge.rs` | 0 false positives | `pending` |
| `REQ-RUST-244.1` | `test_zero_call_macro_impls_captured` | unit + E2E | Fixture 2 `v2_trait_impls` contains both `#[derive(CodecTag)]` rows without duplicating Fixture 1 rows | +2 `CodecTag` rows | `pending` |
| `REQ-RUST-245.1` | `test_fixture_labels_match_canonical_specs` | E2E | `v2_diagnostics.evidence_source` and `v2_index_metadata.features_csv` match Fixtures 1–3 specs | 3/3 fixtures exact | `pending` |
| `REQ-RUST-246.1` | `swe_bench_v205_hybrid_3x3` | benchmark | 3×3 run logged in `docs/v205/journal.md` with trace-bucket breakdown | 9/9 runs logged | `pending` |

---

## 5. Resolved Decisions & Remaining Open Note

- **OQ-1 (Resolved):** `parseltongue sop --install [--repo | --global]` (preserves minimal CLI; single source of truth from `docs/parseltongue-sop/SOP.md`).
- **OQ-2 (Resolved):** `v2_diagnostics.evidence_source = "rust_analyzer"` (paired with `"rustc"`) and default `v2_index_metadata.features_csv = ""`.
- **Benchmark Model Note (`REQ-RUST-246.1`):** Runner will be model-agnostic (OpenAI-compatible endpoint + model flag), defaulting to configured Z.AI credentials and ready to run on any stronger model when credentials are supplied.

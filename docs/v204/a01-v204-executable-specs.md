# Parseltongue v2.0.4 — Executable Specifications (`a01-v204-executable-specs.md`)

> Authored via `rust-executable-specs-01` and audited against live `rustc 1.100` THIR/MIR, `rust-analyzer 1.100` LSIF/diagnostics, and `codebase-memory-mcp` graph inspection (`3,324` nodes / `7,696` edges).

---

## 1. Rust Work Mode

- **Component Type:** Multi-crate Rust CLI + compiler/analyzer graph adapter library (`parseltongue-core-row-types`, `parseltongue-table-store-traits`, `parseltongue-v2-rustc-adapter`, `parseltongue-cli-dispatcher-binary`).
- **Active Modes:** `Spec Mode` + `Delivery Mode` + `Reliability Mode` + `Review Mode`.
- **Primary Risk Surface:**
  1. Spec-vs-compiler format drift (`rustc` THIR `{impl#N}` and MIR `<impl at file:line>` vs. human-readable trait/type names).
  2. Feature-flag blind spots (`#[cfg(feature = "...")]`) and stale cross-feature shard mixing on edits.
  3. Broken mid-edit repos where `rust-analyzer` succeeds structurally while `rustc` borrowck/typecheck fails (`E0382`, `E0053`).
  4. Agent CLI sprawl causing LLM turn waste.

---

## 2. Rubber-Duck Audit (5 Real Bugs Caught Against Live Compiler & CBM Evidence)

Inspecting our own Checkpoints 1–2 code against live `rustc 1.100` output on `test-fixtures/fixture-1/itoa` and `test-fixtures/fixture-2` surfaced **5 concrete flaws** that this specification fixes:

| # | Flaw Discovered | Live Compiler / Code Evidence | Spec Requirement That Fixes It |
|---|---|---|---|
| **1** | **`rustc` THIR/MIR `owner` does NOT contain type/trait names** | On Fixture 2, THIR emits `codec_core[0629]::{impl#3}::encode` and MIR emits `<impl at codec-core/src/lib.rs:37:1: 37:25>::encode` — NOT `<impl Codec for FastCodec>::encode`. Consequently, `inspect FastCodec` querying `owner LIKE '%FastCodec%'` missed `FastCodec::encode`'s THIR calls and MIR `MutexGuard` hazards, and `extract_thir_trait_impls` returned `0` rows on real crates. | **`REQ-RUST-234.1` & `REQ-RUST-235.1`**: Add `line_end` to `v2_trait_impls`, resolve `{impl#N}` / `<impl at file:line>` via `(file_path, line_start..=line_end)` span containment, and classify macro-generated `{impl#N}` blocks truthfully as `rustc_thir_macro_impl`. |
| **2** | **`v2_workspace_files.package_name` is empty `""`** | `main.rs` wrote `package_name: String::new()` instead of resolving Cargo package ownership. | **`REQ-RUST-231.1`**: Map every workspace `.rs` file to its owning Cargo package via longest-prefix match against `cargo metadata` package `manifest_path`. |
| **3** | **RA `inactive_code` false positive after `--features` indexing** | Running `parseltongue index --features audit,serde_mode test-fixtures/fixture-2` compiled `audit_log` and `serde_bridge` cleanly (`31` edges), yet `inactive_code_files` still flagged `codec-core/src/lib.rs` because RA always runs under default features. | **`REQ-RUST-231.2`**: Report `inactive_code_files` from `v2_workspace_files` where `edge_count == 0` under active indexed shards, and tag RA `inactive_code` diagnostics as `ra_default_features_only`. |
| **4** | **`--package` shards collide on `v2_index_metadata.features_csv`** | Indexing `--package codec-core` then `--package codec-macro` on the same `file_stamp` both use `features_csv = ""`, overwriting metadata. | **`REQ-RUST-232.2`**: Key metadata by `(features_csv, indexed_packages_csv)` so package-scoped shards remain independently addressable. |
| **5** | **Incomplete `stage_timings_ms`** | `index` JSON only emitted `duckdb_write_ms` and `total_ms`, hiding `rustc` vs. RA vs. CBM latency on large workspaces. | **`REQ-RUST-236.1`**: Emit per-stage timings `rustc_ms`, `ra_lsif_ms`, `ra_diag_ms`, `cbm_ms`, `duckdb_write_ms`, and `total_ms`. |

### Round 2 — Adversarial Spec-Level Rubber-Duck Audit (6 Deeper Flaws Caught Before Coding)

Stress-testing our own proposed fixes above against real Rust workspaces (`bincode`, `clap`, `tokio`, `mini-redis`) exposed **6 additional spec-level flaws**:

| # | Flaw in Our Own Spec | Failure Scenario | Spec Hardening |
|---|---|---|---|
| **A** | **`inspect <SYMBOL>` lacks `--file` / `--line` and uses blind `LIKE '%q%'`** | `inspect Error` or `inspect new` on `clap`/`mini-redis` matches 25 unrelated symbols and hits `LIMIT 120` silently, dropping real callers/hazards. | Add optional `--file PATH` & `--line N` to `inspect`, rank exact `symbol_short`/`owner_short` first, and emit `ambiguous_candidates` + `truncated` flags. |
| **B** | **Span join via `v2_trait_impls` misses inherent `impl Type { fn new() }` blocks** | On Fixture 2, `FastCodec::new` has THIR owner `codec_core[0629]::{impl#0}::new` (an inherent impl, not a trait impl), so `inspect FastCodec` would still miss `new()`. | Add `impl_kind` (`'trait' | 'inherent' | 'macro_expanded'`) to `v2_trait_impls` so both trait AND inherent `impl` spans are indexed in one pass. |
| **C** | **RA LSIF runs with default features only, hiding `#[cfg(feature)]` trait impls** | Under `--features serde_mode`, `rustc` compiles `serde_bridge.rs` + feature-gated impls, but default-feature RA LSIF emits `0` symbols/refs for them. | Also resolve MIR `<impl at file:line>` owners directly against source lines when outside any RA ref, and record `ra_features_scope = "default_only"` in metadata. |
| **D** | **`v2_workspace_files` flags `tests/*.rs`, `benches/*.rs`, `examples/*.rs` as inactive** | `rustc` only indexes `lib`/`bin`/`proc-macro` targets, so every integration test file has `edge_count == 0` and spams `inactive_code_files`. | Classify file role (`src_target` vs. `test_bench_example` vs. `build_script`) and only report `src_target` files in `inactive_code_files`. |
| **E** | **Total build failure without RA drops `v2_diagnostics` on the floor** | `main.rs` sets `should_persist = targets_succeeded > 0 || targets_ra_overlay > 0 || targets_prior_preserved > 0`, skipping DB write even when `rustc_diagnostics_indexed > 0`. | Persist snapshot whenever `rustc_diagnostics_indexed > 0 || ra_diagnostics_indexed > 0` so `inspect` always surfaces `E0382`/`E0053`. |
| **F** | **`drop_stale_feature_shards` runs BEFORE knowing if the new build succeeds** | Editing a file with a syntax error and running `reindex` deletes older feature shards before discovering the new build failed. | Run `drop_stale_feature_shards` **only after** `targets_succeeded > 0` (clean build confirmed). |

---

## 3. Executable Requirements (`REQ-RUST-230.1` – `REQ-RUST-238.1`)

### REQ-RUST-230.1 — Unconditional Simplified DuckDB Schema & Unified Diagnostics
- **WHEN** `parseltongue index [DIR]` persists `.parseltongue/graph.duckdb` (even for a clean zero-warning crate or empty store),
- **THEN** `V2IndexedAdjacencyStore::persist_indexed_dataset_snapshot` **SHALL** unconditionally create all 8 tables (`v2_edges`, `v2_build_coverage`, `v2_index_metadata`, `v2_ra_symbols`, `v2_ra_references`, `v2_diagnostics`, `v2_workspace_files`, `v2_trait_impls`) and 3 views (`v2_call_edges`, `v2_mir_control_flow`, `v2_ra_diagnostics`),
- **AND** `v2_edges` and `v2_build_coverage` **SHALL** include typed `features_csv VARCHAR NOT NULL`,
- **AND** `v2_edges` **SHALL** be appended sorted by `(file_path, line_start, col_start)` for DuckDB zone-map pruning,
- **AND** `v2_diagnostics` **SHALL** unify `rustc` (`evidence_source = 'rustc'`, captured via `cargo check --message-format=json` whenever any target fails or uses RA fallback) and `rust-analyzer` (`evidence_source = 'rust_analyzer'`) diagnostics, with `v2_ra_diagnostics` preserved as a SQL view filtering `evidence_source = 'rust_analyzer'`.
- **Negative case:** Executing `SELECT COUNT(*) FROM v2_diagnostics` or `SELECT COUNT(*) FROM v2_ra_diagnostics` on a zero-warning crate **SHALL** return `0` with exit code `0` (never a DuckDB `Catalog Error`).

### REQ-RUST-231.1 — Workspace Feature & File Manifest with Package Ownership
- **WHEN** `parseltongue index [DIR]` runs on a Cargo workspace,
- **THEN** `RustcThirMirCollector::discover_workspace_features` **SHALL** extract all non-`default` Cargo features and store them in `v2_index_metadata.available_features_json` and in the `index` JSON `available_features` array,
- **AND** `v2_workspace_files` **SHALL** record every workspace `.rs` file with its owning Cargo `package_name` (longest-prefix match from `cargo metadata`), `indexed_in_features_csv`, `edge_count`, and `inactive_diag_count`.

### REQ-RUST-231.2 — Truthful `#[cfg(feature)]` Inactivity Reporting
- **WHEN** a workspace is indexed under default features and a file has `edge_count == 0` (or `inactive_diag_count > 0`) while `available_features` is non-empty,
- **THEN** `index` JSON `inactive_code_files` and `inspect` `cfg_status.inactive_feature_hint` **SHALL** name the inactive file(s) and suggest `parseltongue index --features <...>`.
- **Negative case:** When a file HAS `edge_count > 0` under the currently indexed `--features` shard, OR when a file is a `tests/`, `benches/`, `examples/`, or `build.rs` file (not a `lib`/`bin`/`proc-macro` source file), `index` JSON `inactive_code_files` **SHALL NOT** falsely report it as feature-inactive.

### REQ-RUST-232.1 — Clean Stale Feature-Shard Dropping & 3-Minute Cooldown + `reindex`
- **WHEN** `parseltongue index [DIR]` runs on an already-indexed `(features_csv, indexed_packages_csv)` after a `.rs` edit,
- **THEN**:
  1. If `!force`, `cooldown_secs > 0` (default `180`), `Cargo.toml`/`Cargo.lock` mtime did not change, and `elapsed < cooldown_secs`, it **SHALL** skip re-indexing in `< 100 ms`, returning `cooldown_skipped: true`, `freshness: "stale"`, `age_secs`, and `next_reindex_in_secs`.
  2. If `parseltongue reindex` (manual full reset) runs, it **SHALL** build into a **fresh empty in-memory store** (zero carried-over shards from the previous DB) and **SHALL** atomically swap the new temp DB over `.parseltongue/graph.duckdb` once the build completes — leaving the old DB untouched only if the build fails with zero edges AND zero diagnostics.
  3. If `parseltongue index` runs (normal/cooldown-elapsed/new-feature), it **SHALL** run a full end-to-end build and — **only after `targets_succeeded > 0`** — **SHALL** drop any carried-over feature shards whose `file_stamp` differs from the current workspace stamp, reporting `dropped_stale_feature_shards`. If all targets fail to compile, prior shards **SHALL** be preserved as `prior-build` and `rustc` diagnostics **SHALL** still be persisted into `v2_diagnostics`.
- **Negative case:** Query commands (`inspect`, `sql`, `schema`, `lookup`, `impls`) **SHALL** remain strictly read-only (`< 50 ms`) and never spawn `rustc`.

### REQ-RUST-232.2 — Package-Scoped & Opt-In All-Features Indexing
- **WHEN** the caller passes `--package <PKG>` / `-p <PKG>` (repeatable) or opt-in `--all-features`,
- **THEN** `RustcThirMirCollector::discover_workspace_targets_filtered` **SHALL** restrict `rustc` THIR/MIR extraction to the requested package(s) / feature set,
- **AND** `v2_index_metadata` **SHALL** key rows by `(features_csv, indexed_packages_csv)` and store `cbm_project_name`, `ra_lsif_status`, `ra_diagnostics_status`, and `manifest_mtime_ns`.

### REQ-RUST-232.3 — Per-Repo Artifact Isolation & Multi-Repo Storage Contract
- **WHEN** `parseltongue index [DIR]` or `parseltongue reindex [DIR]` runs on one or more repositories on the same machine,
- **THEN** each repository **SHALL** persist its DuckDB graph locally at `<DIR>/.parseltongue/graph.duckdb` with an auto-generated `<DIR>/.parseltongue/.gitignore` containing `*`,
- **AND** `rustc` THIR/MIR build artifacts **SHALL** be isolated outside the repo at `/tmp/parseltongue-target-<canonical-path-hash>` (configurable via `PARSELTONGUE_TARGET_DIR`),
- **AND** CBM's central SQLite store (`~/.cache/codebase-memory-mcp/`) **SHALL** be linked via `v2_index_metadata.cbm_project_name`.
- **Known Downsides & Tradeoffs (Explicitly Documented):**
  1. **Fresh-store `reindex` wipes other `--features` shards:** Running `parseltongue reindex .` after indexing `--features serde` drops the `serde` shard unless `--features serde` is passed again (deliberate trade for zero stale state).
  2. **Fresh-store `reindex` on a broken mid-edit repo loses `prior-build` L2 MIR edges:** If `rustc` fails during a manual `reindex`, the new DB contains RA overlay + `rustc` `E0382`/`E0053` diagnostics, NOT stale pre-edit L2 MIR edges.
  3. **Per-repo `.parseltongue/` cannot do cross-repo SQL joins** and fails on read-only mounted repos (until an optional `--db-path` / `~/.cache/parseltongue/` override is added).
  4. **`/tmp/parseltongue-target-<hash>` is wiped on OS reboot**, causing one cold dependency rebuild after a restart (avoidable by pointing `PARSELTONGUE_TARGET_DIR` to `~/.cache/parseltongue/targets/`).

### REQ-RUST-233.1 — 4-Command Primary CLI Surface + Backward-Compatible Aliases
- **WHEN** an agent invokes `parseltongue`,
- **THEN** the primary documented workflow **SHALL** consist of 4 commands: `index`/`reindex`, `inspect <SYMBOL_OR_FILE> [DIR]`, `sql "<QUERY>" [DIR]`, and `cbm <TOOL> <ARGS...>` (plus `schema` and `sop`),
- **AND** `lookup` and `impls` **SHALL** remain functional backward-compatible aliases so existing v2.0.2/v2.0.3 scripts and tests pass without modification.

### REQ-RUST-234.1 — Compiler-Accurate Materialized `v2_trait_impls` (Span-Resolved + Macro-Aware)
- **WHEN** `parseltongue index` materializes `v2_trait_impls`,
- **THEN** each `V2TraitImplRecord` **SHALL** persist `(trait_name, impl_type, impl_header, file_path, line_start, line_end, overridden_methods_json, inherited_default_methods_json, default_methods_status, evidence_source)`,
- **AND** explicit workspace impl blocks parsed from RA LSIF references **SHALL** be cross-verified against `rustc` THIR/MIR edges whose `(file_path, line_start)` falls inside `[line_start, line_end]` (upgrading provenance to `rustc_thir_verified` when compiler edges exist inside the impl block, or keeping `ra_lsif_source_scan` when `rustc` failed/skipped that block),
- **AND** macro-generated `{impl#N}` blocks in THIR that do not fall inside any literal `impl ... {` source span (e.g., `itoa`'s `macro_rules! impl_unsigned!`) **SHALL** be recorded with `evidence_source = 'rustc_thir_macro_impl'` and their macro call-site `(file_path, line_start)` + method names.

### REQ-RUST-235.1 — One-Shot `< 50 ms` Offline `parseltongue inspect <SYMBOL_OR_FILE>` Context Card
- **WHEN** an agent runs `parseltongue inspect <SYMBOL_OR_FILE> [--file PATH] [--line N] [DIR]`,
- **THEN** it **SHALL** execute read-only against `.parseltongue/graph.duckdb` in `<= 50 ms` (p95 on Fixture 3) and return ONE bounded JSON context card containing:
  - `query`, `query_kind` (`"symbol"` | `"file"`), `freshness`, `features_indexed`, `available_features`, `cbm_project_name`,
  - `definitions` (`v2_ra_symbols`),
  - `trait_impls` (`verified_impls` vs. `structural_impls`),
  - `calls` (`outgoing` + `incoming` resolved by **both** symbol name AND `v2_trait_impls` `[line_start..=line_end]` span containment so `{impl#N}` and `<impl at file:line>` owners are ALWAYS matched!),
  - `mir_hazards` (`l2_status`, `implicit_try`, `drops_and_unwind`, `lock_guards_held`, `vtables`),
  - `cfg_status` (`workspace_files`, `inactive_regions`, `inactive_feature_hint`),
  - `diagnostics` (pinned `rustc` + `rust_analyzer` rows from `v2_diagnostics` for related files).
- **Negative case (broken mid-edit repo):** When `rustc` fails with `E0382` / `E0053`, `inspect` **SHALL** set `mir_hazards.l2_status = "unavailable_or_partial_rustc_failed"`, keep unverified impls in `structural_impls` (not `verified_impls`), and surface the `rustc` error rows in `diagnostics`.

### REQ-RUST-236.1 — CBM CLI Guardrails & Per-Stage Index Telemetry
- **WHEN** a caller invokes `parseltongue cbm <TOOL> ...` without a test binary override,
- **THEN** `validate_cbm_tool_name` **SHALL** allow all 12 real CBM `0.12.1` tools plus `--help`/`-h`/`--version`/`-V` and reject unknown/hallucinated tool names with exit code `2` and an error naming valid verbs and flags.
- **WHEN** `parseltongue index` finishes,
- **THEN** its JSON output **SHALL** include `stage_timings_ms: { rustc_ms, ra_lsif_ms, ra_diag_ms, cbm_ms, duckdb_write_ms, total_ms }`.

### REQ-RUST-237.1 — Repaired Self-Contained Fixtures 1, 2 & 3
- **Fixture 1 (`test-fixtures/fixture-1/itoa/`):** Zero dangling symlinks; self-contained leaf crate verifying macro-expanded `rustc_thir_macro_impl` extraction, `no-panic` feature discovery, and 0-row `v2_diagnostics` without `Catalog Error`.
- **Fixture 2 (`test-fixtures/fixture-2/`):** Self-contained 2-crate workspace (`codec-macro` `proc-macro = true` + `codec-core`) verifying `Codec` overrides vs. inherited defaults, `MutexGuard` `LiveGuardAtCall` + `?` under `--features audit`, `serde_bridge.rs` inactive-file detection under default vs. `--features serde_mode`, `--package`, 180s cooldown, and `reindex`.
- **Fixture 3 (`test-fixtures/fixture-3/mini-redis/`):** Preserves all 3,384 frozen L1+L2 parity checks plus `otel` feature manifest, `impl Drop for DbDropGuard`, and `inspect src/bin/server.rs` checks.

### REQ-RUST-238.1 — Fixed-Harness SWE-bench Verification Gate
- **WHEN** `v2.0.4` code and `SOP.md` are complete,
- **THEN** all 4 compiler-only benchmark tasks (`bincode-217`, `bincode-475`, `clap-2529`, `bytes-361`) **SHALL** be re-run with `max_tokens >= 16384`, `finish_reason` logging, isolated `CARGO_TARGET_DIR`, and `300k` deep-work budget, with results logged in `docs/v204/journal.md`.

---

## 4. Rust Design (L1 / L2 / L3 + Traits)

```mermaid
flowchart TB
  subgraph L3_Entry["L3 Entry — parseltongue-cli-dispatcher-binary"]
    CLI["main.rs (index | reindex | inspect | sql | cbm | schema | sop)"]
  end
  subgraph L3_Adapter["L3 Adapters — parseltongue-v2-rustc-adapter"]
    COLLECT["rustc_thir_mir_collector.rs (THIR/MIR + cargo check JSON + metadata)"]
    SCAN["workspace_fingerprint_scanner.rs (stamp, manifest mtime, 180s cooldown)"]
    STORE["indexed_adjacency_store.rs (unconditional 8-table + 3-view DuckDB)"]
    QUERY["readonly_sql_runner.rs (inspect card, span-resolved trait impls, CBM guardrail)"]
  end
  subgraph L1_Ports["L1/L2 Core & Traits (zero DuckDB/process deps)"]
    TRAITS["parseltongue-table-store-traits (V2AdjacencyQueryPort, V2AdjacencyWritePort)"]
    TYPES["parseltongue-core-row-types (V2IndexMetadataRecord, V2WorkspaceFileRecord, V2TraitImplRecord, V2CooldownEvaluationResult)"]
  end
  CLI --> COLLECT
  CLI --> SCAN
  CLI --> STORE
  CLI --> QUERY
  STORE -.implements.-> TRAITS
  COLLECT --> TYPES
  SCAN --> TYPES
  STORE --> TYPES
  QUERY --> TYPES
  TRAITS --> TYPES
```

- **Error Discipline:** Library crates return typed `V2StoreQueryError` (`thiserror`), zero production `unsafe`, `unwrap()`, `expect()`, or `panic!()`.
- **Span-Containment Join (Key Fix for Bug 1):**
  - `V2TraitImplRecord` gains `pub line_end: u32` (already computed by brace matching in `extract_methods_from_impl_block`).
  - `materialize_workspace_trait_impls` matches THIR/MIR edges against `(file_path, line_start..=line_end)` to upgrade verified impls to `rustc_thir_verified`, and collects remaining unmatched `{impl#N}` edges as `rustc_thir_macro_impl`.
  - `execute_unified_symbol_inspect` collects all `(file_path, line_start, line_end)` spans for matching `v2_trait_impls` and `v2_ra_symbols`, then queries `v2_edges` by **symbol match OR span containment** so `FastCodec::encode`'s THIR calls and MIR `MutexGuard` hazards are returned reliably in one call!

---

## 5. Verification Matrix

| req_id | test_id | test_type | assertion | metric |
|---|---|---|---|---|
| `REQ-RUST-230.1` | `test_create_unconditional_empty_tables` | integration | All 8 tables + 3 views queryable on empty DB | 0 `Catalog Error` |
| `REQ-RUST-230.1` | `test_persist_unified_diagnostics_sources` | integration | `v2_diagnostics` holds `rustc` + RA; `v2_ra_diagnostics` filters RA | 2 total, 1 RA |
| `REQ-RUST-231.1` | `test_extract_features_and_files` | integration | `available_features` + `v2_workspace_files.package_name` populated | non-empty pkg |
| `REQ-RUST-231.2` | `test_fixture2_multifeature_inspect_cooldown_and_cbm_guardrail` | e2e | Inactive under default; active & cleared under `--features` | 0 false positives |
| `REQ-RUST-232.1` | `test_drop_stale_feature_shards` + `test_enforce_cooldown_gate_policy` | integration + e2e | Stale shards dropped; 180s cooldown skips; `reindex` bypasses | `< 100 ms` skip |
| `REQ-RUST-232.2` | `test_discover_filtered_features_targets` | integration | `--package` filters targets; metadata keyed by `(features, packages)` | exact pkg match |
| `REQ-RUST-234.1` | `test_fixture1_itoa_macro_impls_and_empty_diags` | e2e | 4 macro `{impl#N}` rows + explicit `Buffer` impls materialized | `>= 4` verified |
| `REQ-RUST-235.1` | `test_inspect_symbol_returns_hazards` + `test_fixture2_...` | integration + e2e | `inspect FastCodec` returns `verified_impls` + `MutexGuard` via span join | `<= 50 ms` |
| `REQ-RUST-236.1` | `test_validate_cbm_tool_guardrails` | unit + e2e | 12 CBM verbs allowed; `search_pattern` exits `2` with hint; 6 timings | exit code `2` |
| `REQ-RUST-237.1` | `fixture3_parity_checks` + `v204_cli_and_fixtures_e2e` | e2e | All 3 fixtures pass end-to-end | 100% pass |
| `REQ-RUST-238.1` | `rustbench` 4-task suite | benchmark | `bincode-217`, `bincode-475`, `clap-2529`, `bytes-361` | `max_tokens >= 16384` |

---

## 6. Implementation Plan (Remaining Work After Spec Sign-Off)

Checkpoints 1 (`1fad67a61`) and 2 (`94c0fee42`) already landed the foundational schema, cooldown, `inspect`, CBM guardrails, and `SOP.md` sync (**70/70** tests green). Once you approve this spec, the remaining work is cleanly bounded:

1. **Apply the 5 Rubber-Duck Fixes (TDD RED -> GREEN -> REFACTOR):**
   - Add `line_end` to `V2TraitImplRecord` + span-containment join in `materialize_workspace_trait_impls` & `execute_unified_symbol_inspect` + `rustc_thir_macro_impl` extraction (Bug 1).
   - Populate `v2_workspace_files.package_name` from `cargo metadata` (Bug 2).
   - Compute `inactive_code_files` truthfully against active indexed shards (Bug 3).
   - Key `v2_index_metadata` by `(features_csv, indexed_packages_csv)` (Bug 4).
   - Record all 6 `stage_timings_ms` fields (`rustc_ms`, `ra_lsif_ms`, `ra_diag_ms`, `cbm_ms`, `duckdb_write_ms`, `total_ms`) (Bug 5).
2. **Finish Checkpoint 3 (Fixtures 1, 2 & 3 E2E):** Verify `v204_cli_and_fixtures_e2e` + full `cargo test --workspace` green, commit & push.
3. **Run Fixed-Harness 4-Task Benchmark Gate (`REQ-RUST-238.1`):** Log results in `docs/v204/journal.md`.

---

## 7. Quality Gate Results (Current Baseline)

- `cargo fmt --all -- --check`: **PASS** (as of `94c0fee42`)
- `cargo clippy --workspace --all-targets -- -D warnings`: **PASS** (0 warnings, 0 production `unsafe`/`unwrap`/`expect`/`panic`)
- `cargo test --workspace`: **70/70 PASS** (unit + integration + Fixture 3 parity; new Fixture 1 & 2 E2E tests are currently **RED** on Bug 1, confirming our TDD loop caught the exact compiler-format mismatch!)

---

## 8. Open Questions

None blocking — one confirmation before I apply the 5 rubber-duck fixes and finish Checkpoint 3:
- For **Bug 1 (macro-expanded `{impl#N}` blocks in `itoa`)**: tagging them `evidence_source = "rustc_thir_macro_impl"` with macro call-site `(file_path, line_start)` + method name (`write`) is 100% truthful with zero extra compiler passes. Good to proceed with that, or do you want us to also invoke `cargo expand` (extra dependency)? *(Recommendation: keep zero extra passes and use `rustc_thir_macro_impl`.)*

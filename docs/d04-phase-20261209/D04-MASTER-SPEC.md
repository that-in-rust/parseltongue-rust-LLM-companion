# D04 Executable Specification (v2.0.0)

**Target Version:** `v2.0.0` (branch `devin/1796805756-experiment`, branched from `v1.9.1` `bd3526357`).
**Profile:** `standard` (new public CLI contract + schema extension + single-binary vendor packaging).
**Date:** 2026-12-09.

---

## 1. Outcome & Scope

**Outcome:** Ship Parseltongue `v2.0.0` as a minimalist, single-binary Rust compiler ingestion + DuckDB SQL companion to Codebase Memory MCP:
1. `parseltongue index [DIR] [--features F1,F2]` ingests both vendored `codebase-memory-mcp v0.12.1` and `rustc` THIR/MIR (with vendored `rust-analyzer` fallback on broken targets) into `<DIR>/.parseltongue/graph.duckdb`.
2. `parseltongue cbm <ARGS...>` forwards all Codebase Memory MCP CLI queries verbatim to vendored `codebase-memory-mcp v0.12.1`.
3. `parseltongue schema` prints the DuckDB table/column schema and exact enum values for LLMs.
4. `parseltongue sql "<QUERY>"` executes read-only SQL against `.parseltongue/graph.duckdb` using bundled `libduckdb`.

```text
                       SINGLE BINARY: parseltongue v2.0.0
   +--------------------------------------------------------------------+
   |  1. parseltongue index [DIR] [--features F1,F2]                    |
   |       +--> Vendored codebase-memory-mcp cli index_repository       |
   |       +--> External cargo/rustc (THIR + MIR)                       |
   |       +--> On compile error: vendored rust-analyzer (LSIF)         |
   |       +--> Writes <DIR>/.parseltongue/graph.duckdb                 |
   |            (plus <DIR>/.parseltongue/.gitignore containing `*`)    |
   |                                                                    |
   |  2. parseltongue cbm <ARGS...>   (verbatim passthrough to CBM CLI) |
   |  3. parseltongue schema          (20-line DuckDB schema + enums)   |
   |  4. parseltongue sql "<QUERY>"   (read-only bundled DuckDB runner) |
   +--------------------------------------------------------------------+
```

**Single-binary bundle math (measured from real release assets):**
- `parseltongue` core + `libduckdb`: ~45–53 MB
- `codebase-memory-mcp` v0.12.1 (MIT, Copyright 2025 DeusData): ~47 MB compressed
- `rust-analyzer` (`2026-12-07`, MIT/Apache-2.0): ~14–15 MB compressed (`13.7 MB` macOS arm64, `14.9 MB` Linux x86_64)
- **External (NOT bundled):** `cargo` and `rustc` on `PATH` (500+ MB; must match the user's exact Rust toolchain).
- **Dev vs Release bundling (rubber-duck refinement):** Never commit 62 MB binaries into git. Release builds enable Cargo feature `bundle-vendor-bins` to embed compressed payloads; at runtime, vendor resolution checks (1) embedded payload extracted once with SHA-256 to `~/.cache/parseltongue/vendor/<ver>/`, (2) existing cache, (3) `PATH` fallback for fast local `cargo test`.

---

## 2. Unchanged Baseline (Must Not Regress)

- **Non-destructive snapshots:** A failed `index` run must never overwrite an existing good snapshot with an empty database; untouched targets retain `rustc_thir` facts, and unrecovered targets keep prior edges marked `prior_build`.
- **Provenance honesty:** Every row in `v2_edges` and `v2_build_coverage` carries an explicit `evidence_source` (`rustc_thir`, `rustc_mir`, `ra-hir`, `prior_build`).
- **Rust safety & quality floor:** Zero production `unwrap`, `expect`, `panic`, or `unsafe`; `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` must all pass.
- **Preserved fixtures:** `docs/fixtures/pager`, `docs/fixtures/one-slot`, and `docs/fixtures/rust-book-navigation` remain intact and indexable.

---

## 3. Verified Bug Register (Observed on `tokio` `feddb7f` & v1.9.1)

- **`BUG-01` (Critical):** `is_workspace_source_path` and `load_source_lines` in `rustc_thir_mir_collector.rs` hardcode `src/` and `crates/`, silently dropping 100% of Level-2 MIR edges (`level2_implicit_try = 0`, `level2_mir_lifecycle = 0`) and `byte_range` on `tokio` (`tokio/src/`, `tokio-util/src/`, `tokio-stream/src/`).
- **`BUG-02` (Critical):** `discover_workspace_targets` passes `--features` blindly to every workspace crate (crashing `tokio-test` which lacks `full`) and attempts `bin` targets with unmet `required-features` (crashing `tests-integration`).
- **`BUG-03` (High):** `main.rs` silently swallows `RustAnalyzerExternalOverlay` errors, emitting `"rust_analyzer_version": null` with no explanation.
- **`BUG-04` (Medium):** `collect_thir_and_mir` spawns `cargo rustc` twice per target (`-Zunpretty=thir-flat` + `-Zunpretty=mir`), causing 48.3 s cold / 17.9 s warm on `tokio --features full`. *(Tracked for optimization in `BACKLOG.md` `BL-02`.)*
- **`BUG-05` (Low):** `usage_text()` hardcodes `v1.9.0` instead of `env!("CARGO_PKG_VERSION")`.
- **`BUG-06` (High):** v1.9.1 Linux release binary required GLIBC 2.38/2.39, failing on Ubuntu 22.04 (GLIBC 2.35).
- **`BUG-07` (High):** `v2_edges` has no `owner_short`/`target_short` columns, no `.parseltongue/graph.duckdb` default, and no bundled `sql` / `schema` commands.

---

## 4. Executable Contracts (`REQ-RUST-200.1` – `REQ-RUST-208.1`)

**Exit codes (global contract):** `0` ok | `1` unrecovered build/tool failure | `2` malformed CLI or invalid SQL | `3` missing DB or target path | `4` DuckDB/IO error.

### `REQ-RUST-200.1`: Dynamic Workspace Source-Root Discovery (`BUG-01`)
**WHEN** `RustcThirMirCollector` indexes any Cargo workspace (including non-`src/`/`crates/` member paths such as `tokio/src/`, `tokio-util/src/`, `alpha/src/`)
**THEN** the collector SHALL derive workspace source directories from `cargo metadata --no-deps` package manifest directories
**AND** SHALL retain all Level-2 MIR edges (`implicit_try`, `live_guard`, `unwind_cleanup`, `vtable_unsize`) belonging to any workspace member
**AND** SHALL populate non-null `[byte_start, byte_end]` in `byte_range` for every workspace source file
**SHALL** exclude external registry and sysroot paths from workspace-only Level-2 MIR filters.

### `REQ-RUST-201.1`: Feature-Aware & Required-Features-Aware Target Discovery (`BUG-02`)
**WHEN** `discover_workspace_targets` runs with zero or more `--features`
**THEN** the collector SHALL pass a requested feature only to workspace packages that declare that feature in `cargo metadata`
**AND** SHALL skip `bin` targets whose `required-features` are not all enabled for that package, recording them in `targets_skipped` rather than `targets_failed`
**SHALL** include all `lib` targets and all `bin` targets whose `required-features` are empty or satisfied.

### `REQ-RUST-202.1`: Explicit `rust-analyzer` Fallback Reporting & Snapshot Preservation (`BUG-03`)
**WHEN** `cargo rustc` fails on a target and `rust-analyzer` overlay also fails or is unavailable
**THEN** `parseltongue index` SHALL include a non-null `ra_fallback_error` string in stdout JSON
**AND** SHALL write an actionable diagnostic message to stderr
**AND** SHALL preserve any prior good snapshot edges for that target marked `prior_build` without overwriting the DB with an empty snapshot
**SHALL** exit with code `1` when zero targets succeed via `rustc` or `rust-analyzer`.

### `REQ-RUST-203.1`: Short-Name Columns & Auto-Gitignored Snapshot Layout (`BUG-07`)
**WHEN** `parseltongue index [DIR]` persists a snapshot
**THEN** `v2_edges` SHALL include `owner_short VARCHAR NOT NULL` and `target_short VARCHAR NOT NULL`, computed by stripping balanced trailing `<...>` generics and taking the final `::`-delimited identifier
**AND** `parseltongue index [DIR]` SHALL default `[DIR]` to `.` and output to `<DIR>/.parseltongue/graph.duckdb`
**AND** SHALL create `<DIR>/.parseltongue/.gitignore` containing `*` if it does not already exist
**SHALL** place Cargo build artifacts in a cache directory outside `<DIR>/target` so normal developer builds are not invalidated.

### `REQ-RUST-204.1`: Read-Only `parseltongue sql` & `parseltongue schema` (`BUG-07`)
**WHEN** a user or agent runs `parseltongue sql "<QUERY>"`
**THEN** the CLI SHALL open `.parseltongue/graph.duckdb` using DuckDB's engine-level `AccessMode::ReadOnly`
**AND** SHALL return rows as compact JSON (or table on TTY) and exit `0`
**AND** SHALL reject any write/DDL statement (`INSERT`, `UPDATE`, `DELETE`, `DROP`, `CREATE`) with a non-zero exit code (`2` or `4`) and leave the DB file byte-identical
**AND** WHEN `parseltongue schema` runs, it SHALL print the exact `v2_edges` and `v2_build_coverage` columns plus distinct `relation` and `evidence_source` values present in the DB
**SHALL** exit `3` with a clear stderr message if `.parseltongue/graph.duckdb` does not exist.

### `REQ-RUST-205.1`: Minimal 4-Verb v2.0.0 CLI Surface (`BUG-05`)
**WHEN** `parseltongue` is invoked
**THEN** it SHALL expose exactly 4 verbs (`index`, `cbm`, `schema`, `sql`) plus `--help`, `--version` (derived from `env!("CARGO_PKG_VERSION")`), and `--licenses`
**AND** SHALL remove all 8 legacy v1.9.1 query subcommands (`search`, `callees`, `callers`, `impact`, `implicit-try`, `live-guards`, `unwind-cleanup`, `vtable-unsize`)
**SHALL** exit `2` with usage text on unknown subcommands or missing required arguments.

### `REQ-RUST-206.1`: Vendored `codebase-memory-mcp` & `rust-analyzer` + Verbatim `cbm` Passthrough
**WHEN** `parseltongue index [DIR]` runs
**THEN** it SHALL invoke vendored `codebase-memory-mcp v0.12.1` (`cli index_repository --repo-path <ABS_DIR> --mode full`) and `rustc` THIR/MIR (falling back to vendored `rust-analyzer` on compile failure)
**AND** WHEN `parseltongue cbm <ARGS...>` runs, it SHALL forward `<ARGS...>` verbatim to `<vendored-cbm> cli <ARGS...>` inheriting stdin/stdout/stderr and exit code
**AND** WHEN `parseltongue --licenses` runs, it SHALL print DeusData's MIT notice and `rust-analyzer`'s MIT/Apache-2.0 notice
**SHALL** extract embedded binaries once to `~/.cache/parseltongue/vendor/<version>/` verified by SHA-256 (falling back to cached/PATH binaries when compiled without `bundle-vendor-bins`).

### `REQ-RUST-207.1`: CI-Tested `QUERY-REFERENCE.md`
**WHEN** `cargo test --workspace` runs
**THEN** an automated test SHALL parse and execute every SQL code block in `docs/d04-phase-20261209/QUERY-REFERENCE.md` (covering all 8 replaced query patterns including a cycle-safe `WITH RECURSIVE` caller query) against a real DuckDB snapshot
**AND** every query SHALL succeed with exit `0` and non-error results.

### `REQ-RUST-208.1`: Official `tokio` (`feddb7f`) Benchmark Gate
**WHEN** `parseltongue index /tmp/tokio-bench --features full` runs against pinned `tokio` (`feddb7f`)
**THEN** it SHALL exit `0` with `targets_failed: []`
**AND** SHALL report `level1_calls > 0`, `level2_implicit_try > 0`, and `level2_mir_lifecycle > 0`
**AND** sampled edges in `tokio/src/` SHALL have non-null `byte_range` and valid `owner_short` / `target_short`.

---

## 5. Traceability Matrix (Clause -> Check)

Every test uses the four-word naming convention (`test_verb_constraint_target_qualifier`) from `tdd-workflow-for-rust-stub-red-green-refactor`.

- **`REQ-RUST-200.1`** -> `test_collect_nonstandard_workspace_level2` (integration, `parseltongue-v2-rustc-adapter`): verifies `alpha/src/lib.rs` emits non-empty `implicit_try`, `live_guard`, `unwind_cleanup`, `vtable_unsize`, and non-null `byte_range`.
- **`REQ-RUST-201.1`** -> `test_discover_filtered_features_targets` (integration, `parseltongue-v2-rustc-adapter`): verifies `full` applies only to `alpha`, `beta` compiles without `full`, and `beta`'s `required-features = ["secret"]` bin is recorded in `targets_skipped`.
- **`REQ-RUST-202.1`** -> `test_report_missing_analyzer_error` (integration, `parseltongue-cli-dispatcher-binary`): verifies broken crate without RA emits non-null `ra_fallback_error`, stderr hint, preserves prior snapshot, and exits `1`.
- **`REQ-RUST-203.1`** -> `test_extract_short_symbol_names` (unit) + `test_persist_default_snapshot_gitignore` (integration): verifies generic stripping (`Option::<Foo::Bar>::unwrap` -> `unwrap`), `owner_short`/`target_short` persistence, and `.parseltongue/.gitignore`.
- **`REQ-RUST-204.1`** -> `test_execute_readonly_sql_queries` + `test_reject_mutating_sql_statements` + `test_print_database_schema_summary` (integration): verifies `sql` reads rows, rejects `DROP TABLE`/`DELETE`, and `schema` prints columns + enums.
- **`REQ-RUST-205.1`** -> `test_dispatch_v2_minimal_cli` (integration, `parseltongue-cli-dispatcher-binary`): verifies `--version` matches `CARGO_PKG_VERSION`, `--help` lists 4 verbs, and removed v1.9.1 verbs exit `2`.
- **`REQ-RUST-206.1`** -> `test_forward_cbm_arguments_verbatim` + `test_print_vendored_thirdparty_licenses` (integration): verifies `parseltongue cbm trace_path ...` matches direct `codebase-memory-mcp cli trace_path ...` output byte-for-byte and `--licenses` includes DeusData MIT.
- **`REQ-RUST-207.1`** -> `test_execute_reference_markdown_queries` (integration): parses all `sql` fenced blocks from `QUERY-REFERENCE.md` and executes them against a cyclic + multi-relation DuckDB snapshot.
- **`REQ-RUST-208.1`** -> Live benchmark check on `/tmp/tokio-bench` (`feddb7f`) with `--features full` + `parseltongue sql` spot-checks on the 4 `tokio/src/` probes (`read_buf.rs:277`, `park.rs:97`, `worker.rs:377`, `typeid.rs:43`).

---

## 6. Execution Plan (STUB -> RED -> GREEN -> REFACTOR -> VERIFY)

- **Milestone 1 (Ingestion reliability — `REQ-RUST-200.1`, `REQ-RUST-201.1`, `REQ-RUST-202.1`, `REQ-RUST-208.1`):**
  Fix workspace source roots, feature/required-feature discovery, and explicit RA fallback reporting; verify live on `tokio` (`feddb7f`).
- **Milestone 2 (v2.0.0 CLI + SQL + `QUERY-REFERENCE.md` — `REQ-RUST-203.1`, `REQ-RUST-204.1`, `REQ-RUST-205.1`, `REQ-RUST-207.1`):**
  Bump workspace version to `2.0.0`, add `owner_short`/`target_short`, `.parseltongue/graph.duckdb` + `.gitignore`, `sql` + `schema`, remove 8 legacy query commands, migrate `d02_cli_broken_repo_e2e.rs`, and CI-test `QUERY-REFERENCE.md`.
- **Milestone 3 (Single-binary bundling + `cbm` passthrough — `REQ-RUST-206.1` + `BUG-06`):**
  Wire vendor extraction (`codebase-memory-mcp v0.12.1` + `rust-analyzer`), `parseltongue cbm` passthrough, dual `index` (CBM + `rustc`), `--licenses`, and Ubuntu 22.04 GLIBC 2.35 release workflow.

---

## 7. Open Questions (Owner Sign-Off Before Code)

1. **Broken workspace exit code:** When *some* targets succeed via `rustc` and *some* fail (with `rust-analyzer` overlay or `prior_build`), `index` exits `0` and labels the broken targets in `v2_build_coverage`; when *zero* targets succeed, `index` exits `1`. Confirm this matches your expectation?
2. **Cargo workspace version bump:** Bump `Cargo.toml` workspace version to `2.0.0` at the start of Milestone 2 (when the 8 legacy query subcommands are removed), keeping Milestone 1 focused purely on fixing the `tokio` ingestion bugs first?

# D04 Master Spec (v2.0.0): Single-Binary Ingestion + DuckDB SQL + Codebase Memory MCP Passthrough

**Target Version:** `v2.0.0` (branch `devin/1796805756-experiment`, branched from `v1.9.1` `bd3526357`).
**Date:** 2026-12-09.

---

## 1. Product Architecture (v2.0.0)

Parseltongue v2.0.0 is a **minimalist, single-binary Rust compiler ingestion tool + DuckDB SQL companion** that bundles pinned, unmodified `codebase-memory-mcp v0.12.1` (MIT) and `rust-analyzer` (MIT/Apache-2.0) alongside `libduckdb`.

```text
                       SINGLE BINARY: parseltongue v2.0.0
   +--------------------------------------------------------------------+
   |                                                                    |
   |  1. parseltongue index [DIR] [--features F1,F2]                    |
   |       +--> Vendored codebase-memory-mcp cli index_repository       |
   |       +--> External cargo/rustc (THIR + MIR)                       |
   |       +--> On compile error: vendored rust-analyzer (LSIF)         |
   |       +--> Writes <DIR>/.parseltongue/graph.duckdb                 |
   |                                                                    |
   |  2. parseltongue cbm <ARGS...>   (verbatim passthrough to CBM CLI) |
   |  3. parseltongue schema          (20-line DuckDB schema + enums)   |
   |  4. parseltongue sql "<QUERY>"   (read-only bundled DuckDB runner) |
   +--------------------------------------------------------------------+
```

**No legacy query subcommands:** All 8 v1.9.1 query commands (`search`, `callees`, `callers`, `impact`, `implicit-try`, `live-guards`, `unwind-cleanup`, `vtable-unsize`) are replaced by `parseltongue sql` + a CI-tested `QUERY-REFERENCE.md` so coding agents run arbitrary SQL directly.

**Single-binary bundle math (measured):**
- `parseltongue` core + `libduckdb`: ~45–53 MB
- `codebase-memory-mcp` v0.12.1 (MIT, Copyright 2025 DeusData): ~47 MB compressed
- `rust-analyzer` (`2026-12-07`, MIT/Apache-2.0): ~14–15 MB compressed
- Total: ~106–115 MB extracted once to `~/.cache/parseltongue/vendor/<ver>/` with SHA-256 verification. `cargo`/`rustc` stay external to match the user's exact toolchain.

---

## 2. Bug Register (Verified Live on `tokio` `feddb7f` & v1.9.1)

- **`BUG-01` (Critical):** `is_workspace_source_path` and `load_source_lines` hardcode `src/` and `crates/`, silently dropping 100% of Level-2 MIR edges (`level2_implicit_try = 0`, `level2_mir_lifecycle = 0`) and `byte_range` on `tokio` (`tokio/src/`, `tokio-util/src/`, `tokio-stream/src/`).
- **`BUG-02` (Critical):** Blind `--features` fan-out fails sibling workspace crates that do not declare those features (`tokio-test`) and binary targets with unmet `required-features` (`tests-integration`).
- **`BUG-03` (High):** `main.rs` silently swallows `RustAnalyzerExternalOverlay` errors (`"rust_analyzer_version": null` with no explanation).
- **`BUG-04` (Medium):** `collect_thir_and_mir` runs `cargo rustc` twice per target (`-Zunpretty=thir-flat` + `-Zunpretty=mir`).
- **`BUG-05` (Low):** `usage_text()` hardcodes `v1.9.0` instead of `env!("CARGO_PKG_VERSION")`.
- **`BUG-06` (High):** Linux release binary required GLIBC 2.38/2.39, failing on Ubuntu 22.04 (GLIBC 2.35).
- **`BUG-07` (High):** `v2_edges` lacks `owner_short`/`target_short` columns, has no `.parseltongue/graph.duckdb` default, and has no bundled `parseltongue sql` or `parseltongue schema`.

---

## 3. Executable Specifications (`REQ-RUST-200.1` – `REQ-RUST-207.1`)

### `REQ-RUST-200.1` — Dynamic Workspace Source-Root Discovery (Fixes `BUG-01`)
- **WHEN** `RustcThirMirCollector` indexes any Cargo workspace (regardless of directory layout such as `src/`, `crates/`, `tokio/src/`, `tokio-util/src/`),
- **THEN** it **SHALL** derive valid workspace source directories from `cargo metadata --no-deps` package manifest directories,
- **AND** it **SHALL** retain all Level-2 MIR edges (`implicit_try`, `live_guard`, `unwind_cleanup`, `vtable_unsize`) and populate non-null `byte_range` for every workspace source file.

### `REQ-RUST-201.1` — Feature-Aware & Required-Features-Aware Target Discovery (Fixes `BUG-02`)
- **WHEN** `discover_workspace_targets` runs with `--features <F1,F2>` (or default features),
- **THEN** it **SHALL** pass a requested feature only to workspace packages that declare that feature in `cargo metadata`,
- **AND** it **SHALL** skip binary targets whose `required-features` are not satisfied (reporting them in `targets_skipped` rather than `targets_failed`).

### `REQ-RUST-202.1` — Explicit `rust-analyzer` Fallback Error Reporting (Fixes `BUG-03`)
- **WHEN** `cargo rustc` fails on a target and `rust-analyzer` fallback also fails,
- **THEN** `parseltongue index` **SHALL** record `ra_fallback_error` in stdout JSON, emit an actionable stderr message, and preserve any prior good snapshot labeled `prior_build` without wiping it.

### `REQ-RUST-203.1` — `v2_edges` Short-Name Columns & Bundled `sql` + `schema` Commands (Fixes `BUG-07`)
- **WHEN** `parseltongue index` writes `<DIR>/.parseltongue/graph.duckdb`,
- **THEN** `v2_edges` **SHALL** include `owner_short VARCHAR NOT NULL` and `target_short VARCHAR NOT NULL` (the final `::`-delimited symbol name),
- **AND** `parseltongue schema` **SHALL** print the exact table/column schema and distinct `relation` / `evidence_source` values,
- **AND** `parseltongue sql "<QUERY>"` **SHALL** execute read-only SQL against `.parseltongue/graph.duckdb` using bundled `libduckdb` and reject write/DDL statements.

### `REQ-RUST-204.1` — Minimal 4-Verb v2.0.0 CLI Surface (Fixes `BUG-05`)
- **WHEN** invoked, `parseltongue` **SHALL** expose exactly 4 verbs (`index`, `cbm`, `schema`, `sql`) plus `--help`, `--version` (using `env!("CARGO_PKG_VERSION")`), and `--licenses`,
- **AND** `parseltongue index [DIR] [--features F1,F2]` **SHALL** default `[DIR]` to `.` and output to `<DIR>/.parseltongue/graph.duckdb`.

### `REQ-RUST-205.1` — Vendored `codebase-memory-mcp` & `rust-analyzer` Single Binary
- **WHEN** `parseltongue index` runs, it **SHALL** invoke vendored `codebase-memory-mcp v0.12.1` (extracted once with SHA-256 verification to `~/.cache/parseltongue/vendor/`) and `rustc` THIR/MIR (with vendored `rust-analyzer` fallback on compile failure),
- **AND** `parseltongue cbm <ARGS...>` **SHALL** forward `<ARGS...>` verbatim to `<vendored-cbm> cli <ARGS...>` with inherited stdin/stdout/stderr and exit code,
- **AND** `parseltongue --licenses` **SHALL** print DeusData's MIT notice and `rust-analyzer`'s MIT/Apache-2.0 notice.

### `REQ-RUST-206.1` — CI-Tested `QUERY-REFERENCE.md`
- **WHEN** `cargo test --workspace` runs,
- **THEN** every SQL example in `docs/d04-phase-20261209/QUERY-REFERENCE.md` (covering all 8 replaced query patterns including cycle-safe `WITH RECURSIVE` callers) **SHALL** execute cleanly against a test DuckDB snapshot.

### `REQ-RUST-207.1` — Official `tokio` (`feddb7f`) Benchmark Gate
- **WHEN** `parseltongue index /tmp/tokio-bench --features full` runs against pinned `tokio` (`feddb7f`),
- **THEN** it **SHALL** report `targets_failed: []`, non-zero `level1_calls`, non-zero `level2_implicit_try`, non-zero `level2_mir_lifecycle`, and non-null `byte_range` on workspace edges.

---

## 4. Official Benchmark Fixture: `tokio` (`feddb7f`)

- **Clone:** `git clone --depth 1 https://github.com/tokio-rs/tokio.git /tmp/tokio-bench` (`feddb7f`)
- **Measured v1.9.1 baseline (8-core Linux VM, `rustc 1.100.0`):**
  - `codebase-memory-mcp 0.12.1`: **6.86 s** — 12,612 nodes, 64,396 edges, 0 skipped, 0 errors
  - `parseltongue v1.9.1` default (cold): **16.1 s** — 7/9 succeeded, 2 failed, 2,000 L1, **0 L2 (BUG-01)**
  - `parseltongue v1.9.1` `--features full` (cold): **48.3 s** — 6/9 succeeded, 3 failed, 16,677 L1, **0 L2 (BUG-01)**
  - `parseltongue v1.9.1` `--features full` (warm): **17.9 s**
- **Probes in `tokio/src/`:**
  - `#[cfg(feature)]`: `tokio/src/io/read_buf.rs:277` (`io-util`), `tokio/src/runtime/context.rs:38` (`rt`)
  - `live-guards`: `tokio/src/runtime/park.rs:97,212`
  - `unwind-cleanup`: `tokio/src/runtime/scheduler/multi_thread/worker.rs:377,548`, `tokio/src/runtime/io/registration.rs:252`
  - `vtable-unsize`: `tokio/src/util/typeid.rs:43`

---

## 5. Milestones
- **M1:** Implement `REQ-RUST-200.1`, `REQ-RUST-201.1`, `REQ-RUST-202.1` + prove on `tokio` (`feddb7f`).
- **M2:** Implement `REQ-RUST-203.1`, `REQ-RUST-204.1`, `REQ-RUST-206.1` (v2.0.0 4-verb CLI, `owner_short`/`target_short`, `sql`, `schema`, CI-tested `QUERY-REFERENCE.md`).
- **M3:** Implement `REQ-RUST-205.1` (vendored single-binary packaging for `codebase-memory-mcp` + `rust-analyzer`, `cbm` passthrough, `--licenses`).

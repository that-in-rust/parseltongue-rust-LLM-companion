# D04 Master Spec: Single-Binary Architecture, Bug Register, Minimal Ingestion + SQL CLI, and Tokio Benchmark Fixture

**Status:** Master specification on branch `devin/1796805756-experiment` (branched from `v1.9.1`, `bd3526357`).
**Date:** 2026-12-09.

---

## 1. Core Architecture: Single Binary + Ingestion-First + CBM Passthrough

### The single-binary packaging target
Everything a developer or coding agent needs ships inside **one `parseltongue` binary** (~106–115 MB total, measured from real release assets):

- **`parseltongue` core + bundled `libduckdb`:** ~45–53 MB (existing v1.9.1 binary).
- **`codebase-memory-mcp` v0.12.1 (MIT License, Copyright 2025 DeusData):** ~47 MB compressed per platform (self-contained binary with Tree-sitter, SQLite, Nomic embeddings).
- **`rust-analyzer` (`2026-12-07`, MIT/Apache-2.0):** ~14–15 MB compressed (`13.7 MB` macOS arm64, `14.9 MB` Linux x86_64).
- **External requirement (NOT bundled):** `cargo` and `rustc` on `PATH`. A Rust toolchain is 500+ MB and must match the exact compiler version and target the user is shipping.

**Runtime extraction model:**
On first use, `parseltongue` extracts the embedded `codebase-memory-mcp` and `rust-analyzer` binaries once into `~/.cache/parseltongue/bin/<version>/` with SHA-256 verification (plus `--cbm-bin` / `--ra-bin` overrides for custom binaries, and `parseltongue --licenses` outputting DeusData MIT + rust-analyzer MIT/Apache-2.0 notices).
*(Watch-out for macOS releases: extracted executables must be ad-hoc or Developer-ID signed so Gatekeeper does not quarantine them.)*

### How Codebase Memory MCP and Parseltongue work together

```text
                       SINGLE BINARY: parseltongue
   +------------------------------------------------------------------+
   |                                                                  |
   |  1. parseltongue index [DIR] [--package PKG] [--features F1,F2]  |
   |       |                                                          |
   |       +--> Bundled codebase-memory-mcp cli index_repository      |
   |       |      (fast whole-repo source map, all languages)         |
   |       |                                                          |
   |       +--> External cargo/rustc (THIR + MIR)                     |
   |              |                                                   |
   |              +--> On compile error: Bundled rust-analyzer (LSIF) |
   |              +--> Writes .parseltongue/graph.duckdb              |
   |                                                                  |
   |  2. Queries (zero reinvention)                                   |
   |       +--> parseltongue cbm <ARGS...>   (passthrough to CBM CLI) |
   |       +--> parseltongue mcp             (passthrough to CBM MCP) |
   |       +--> parseltongue sql "<SQL>"     (bundled DuckDB reader)  |
   |       +--> parseltongue schema          (20-line LLM SQL card)   |
   +------------------------------------------------------------------+
```

**Why this works:**
- **Codebase Memory MCP queries stay 100% Codebase Memory MCP:** `codebase-memory-mcp` runs in two native modes — **MCP stdio server** (no args: JSON-RPC over stdin/stdout for Claude Code, Cursor, Devin, Codex) and **CLI mode** (`codebase-memory-mcp cli <tool> --flags...` for all 17 tools). `parseltongue mcp` spawns the bundled binary with inherited stdin/stdout/stderr and exit code; `parseltongue cbm <ARGS...>` forwards `<ARGS...>` verbatim to `<bundled-cbm> cli <ARGS...>` with inherited stdio and exit code. Zero JSON translation, zero schema drift, guaranteed byte-identical output (verified by an integration test comparing `parseltongue cbm ...` against calling `codebase-memory-mcp` directly).
- **Parseltongue exists for ingestion + compiler truth:** `parseltongue index` runs CBM + `rustc` THIR/MIR (with bundled `rust-analyzer` fallback) and writes `.parseltongue/graph.duckdb`.
- **LLMs query DuckDB directly:** `parseltongue sql "<SQL>"` uses our already-bundled `libduckdb` (eliminating external `duckdb` CLI installs and DuckDB storage-version mismatches), backed by `parseltongue schema` and a CI-tested `QUERY-REFERENCE.md` (with `owner_short`/`target_short` columns and a cycle-safe `WITH RECURSIVE` template).

---

## 2. Complete Error & Bug Register (Verified Live on v1.9.1)

### BUG-01 (Critical) — Level-2 MIR silently drops 100% of edges in non-`src/`/`crates/` workspaces
- **Observed on `tokio` (`feddb7f`):** `level2_implicit_try = 0` and `level2_mir_lifecycle = 0` despite 16,677 Level-1 calls.
- **Root cause:** `crates/parseltongue-v2-rustc-adapter/src/rustc_thir_mir_collector.rs` hardcodes `path.starts_with("src/") || path.starts_with("crates/")` in `is_workspace_source_path` (lines 296–298) and `load_source_lines` (lines 155–164). Tokio's crates live at `tokio/src/`, `tokio-util/src/`, `tokio-stream/src/`, so every Level-2 edge was discarded and `byte_range` was `None`.
- **Fix:** Derive workspace source roots from `cargo metadata --no-deps` package manifest directories.

### BUG-02 (Critical) — Blind `--features` fan-out breaks sibling crates & feature-gated binaries
- **Observed on `tokio` (`feddb7f`):** Passing `--features full` failed 3 of 9 targets (`tokio-test` has no `full` feature; `tests-integration` binaries `test-mem` and `test-process-signal` require `rt-net` / `rt-process-signal`). There is also no `--package` (`-p`) flag to scope indexing.
- **Fix:** Read each package's declared `features` and each target's `required-features` from `cargo metadata`. Skip targets with unmet `required-features` (reporting `targets_skipped`), apply `--features` only to packages that declare them, and add `-p` / `--package <NAME>`.

### BUG-03 (High) — Silent `rust-analyzer` fallback failure
- **Observed on this VM:** `/home/ubuntu/.cargo/bin/rust-analyzer` exited with `Unknown binary 'rust-analyzer' in official toolchain 'stable-x86_64-unknown-linux-gnu'`. In `crates/parseltongue-cli-dispatcher-binary/src/main.rs` (lines 186–192), the error was silently swallowed and JSON only reported `"rust_analyzer_version": null, "targets_ra_overlay": 0`.
- **Fix:** Bundle `rust-analyzer` inside the single binary (eliminating missing-component failures completely) AND always surface `ra_fallback_error` in JSON + stderr if invocation ever fails.

### BUG-04 (Medium) — Double `cargo rustc` invocation per target
- **Observed on `tokio` (`feddb7f`):** `collect_thir_and_mir` (lines 88–89) spawns `cargo rustc` twice per target (`-Zunpretty=thir-flat` then `-Zunpretty=mir`), contributing to 48.3 s cold / 17.9 s warm on `tokio --features full`.
- **Fix:** Measure and optimize (single-pass or safe target-level concurrency) and report per-phase timings (`cbm_ms`, `thir_ms`, `mir_ms`, `duckdb_ms`).

### BUG-05 (Low) — Stale version string in `--help`
- **Observed in `main.rs` (line 22):** `usage_text()` hardcodes `Parseltongue v1.9.0` on a `v1.9.1` binary.
- **Fix:** Use `env!("CARGO_PKG_VERSION")`.

### BUG-06 (High) — Linux release binary GLIBC incompatibility on Ubuntu 22.04
- **Observed on this VM:** Running the GitHub `v1.9.1` release asset `parseltongue-linux-x86_64` failed immediately with:
  `GLIBC_2.38 not found`, `GLIBC_2.39 not found`, `CXXABI_1.3.15 not found`.
- **Fix:** Build Linux release binaries on an Ubuntu 22.04 (GLIBC 2.35) runner or manylinux container so they run on Ubuntu 22.04+ and modern Linux distros.

### BUG-07 (High) — Unfriendly v1.9.1 query ergonomics for LLMs and humans
- **Observed in `main.rs` & `indexed_adjacency_store.rs`:**
  - `owner` and `target` store full internal compiler keys (`pager::alert`) with no `owner_short` / `target_short` columns, so naive queries fail with 0 rows.
  - Mandatory 20-character `--dataset-file-path` with no `.parseltongue/graph.duckdb` default.
  - No bundled `parseltongue sql "<SQL>"` runner or `parseltongue schema` card.
- **Fix:** Add `owner_short` and `target_short` columns to `v2_edges`, default DB path to `.parseltongue/graph.duckdb`, add read-only `parseltongue sql` + `parseltongue schema`, and ship a CI-tested `QUERY-REFERENCE.md`.

---

## 3. Official Large-Repo Benchmark Fixture: `tokio` (`feddb7f`)

`tokio` is the official large-workspace benchmark fixture for D04.

### Pinned fixture setup
```sh
git clone --depth 1 https://github.com/tokio-rs/tokio.git /tmp/tokio-bench
# Verified commit: feddb7f (codec: test `max_frame_length` is checked before `length_adjustment` (#8626))
```

### Baseline measurements (v1.9.1 vs `codebase-memory-mcp` 0.12.1, 8-core Linux VM, `rustc 1.100.0`)

**Codebase Memory MCP 0.12.1 (whole `tokio` repo, `--mode full`):**
- Time: **6.86 s**
- Output: **12,612 nodes**, **64,396 edges**, **0 skipped**, **0 parse errors**

**Parseltongue v1.9.1 — default features (cold build, whole workspace):**
- Time: **16.1 s**
- Output: 7 of 9 targets succeeded, **2 failed**, **2,000** L1 edges, **0 L2 edges (BUG-01)**, **1.3 MB** DuckDB

**Parseltongue v1.9.1 — `--features full` (cold build):**
- Time: **48.3 s**
- Output: 6 of 9 targets succeeded, **3 failed**, **16,677** L1 edges, **0 L2 edges (BUG-01)**, **2.6 MB** DuckDB

**Parseltongue v1.9.1 — `--features full` (warm `--target-dir`):**
- Time: **17.9 s**

### Concrete `tokio` verification probes (real files in `feddb7f`)

Every D04 milestone is gated against these real sites inside `tokio/src/`:

1. **Build-switch (`#[cfg(feature = "...")]`) probe:**
   - `tokio/src/io/read_buf.rs:277` (`#[cfg(feature = "io-util")]`)
   - `tokio/src/runtime/context.rs:38` (`#[cfg(feature = "rt")]`)
   - **Pass criterion:** Default build excludes them; `--features full` compiles them and records `rustc_thir` edges with non-null `byte_range`.

2. **Held lock guard (`live-guards`) probe:**
   - `tokio/src/runtime/park.rs:97` and `:212` (`self.mutex.lock()`)
   - **Pass criterion:** Non-zero `live_guard` / `mir_lifecycle` rows emitted for `tokio/src/runtime/park.rs` with valid `byte_range`.

3. **Panic unwind cleanup (`unwind-cleanup`) probe:**
   - `tokio/src/runtime/scheduler/multi_thread/worker.rs:377` (`impl Drop for Reset`) and `:548` (`impl Drop for AbortOnPanic`)
   - `tokio/src/runtime/io/registration.rs:252` (`impl Drop for Registration`)
   - **Pass criterion:** Non-zero `unwind_cleanup` rows emitted inside `tokio/src/runtime/`.

4. **Dynamic dispatch (`vtable-unsize`) probe:**
   - `tokio/src/util/typeid.rs:43` (`&dyn NonStaticAny`) and trait-object coercions in `tokio/src/runtime/`.
   - **Pass criterion:** Non-zero `vtable_unsize` rows emitted for `tokio` under `--features full`.

5. **Broken-code fallback probe:**
   - Copy `tokio` to scratch dir, index cleanly, introduce a deliberate type error in one file in `tokio/src/`, re-run `parseltongue index -p tokio --features full`.
   - **Pass criterion:** Bundled `rust-analyzer` overlay runs automatically (no missing-binary failure), prior `rustc` snapshot is preserved rather than wiped, and provenance clearly labels `rust_analyzer` / `prior_build`.

---

## 4. Executable Requirements (`REQ-D04-001` – `REQ-D04-008`)

- **`REQ-D04-001` (Workspace source roots):** Derive valid workspace source roots from `cargo metadata --no-deps`; emit Level-2 MIR edges and non-null `byte_range` for any workspace layout (`tokio/src/`, `crates/`, `src/`).
- **`REQ-D04-002` (Feature & package scoping):** Apply `--features` only to packages declaring them; skip targets with unmet `required-features` (report `targets_skipped`); add `-p` / `--package <NAME>`.
- **`REQ-D04-003` (Bundled `rust-analyzer` + explicit error reporting):** Embed `rust-analyzer` in the single binary (extracted once with SHA-256 check, `--ra-bin` override); never swallow RA errors (`ra_fallback_error` in JSON + stderr).
- **`REQ-D04-004` (Bundled `codebase-memory-mcp` + passthrough):** Embed `codebase-memory-mcp` v0.12.1 (MIT notice in `--licenses`, `--cbm-bin` override); run CBM indexing during `parseltongue index` (opt-out via `--no-cbm`); expose `parseltongue cbm <ARGS...>` and `parseltongue mcp` passthrough.
- **`REQ-D04-005` (DuckDB SQL + short-name columns + schema card):** Add `owner_short` and `target_short` columns to `v2_edges`; default DB to `.parseltongue/graph.duckdb`; add read-only `parseltongue sql "<SQL>"` and `parseltongue schema`; ship a CI-tested `QUERY-REFERENCE.md` (including a cycle-safe `WITH RECURSIVE` caller query).
- **`REQ-D04-006` (Dynamic version + GLIBC 2.35 Linux build):** Use `env!("CARGO_PKG_VERSION")` in `--help`; build Linux releases on Ubuntu 22.04 (GLIBC 2.35).
- **`REQ-D04-007` (Backwards compatibility):** Keep all v1.9.1 query subcommands and flags working as legacy aliases.
- **`REQ-D04-008` (Quality gates):** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, zero production `unwrap`/`expect`/`panic`/`unsafe`.

---

## 5. Execution Milestones

- **M1 — Fix ingestion bugs on `tokio` (`REQ-D04-001`, `REQ-D04-002`, `REQ-D04-006`):** Fix BUG-01, BUG-02, BUG-03 (error reporting), BUG-05, and re-measure on `tokio` (`feddb7f`) to verify 0 target failures, non-zero Level-1 + Level-2 MIR edges, and valid byte ranges.
- **M2 — Ingestion + SQL UX (`REQ-D04-005`, `REQ-D04-007`):** Add `owner_short`/`target_short`, `.parseltongue/graph.duckdb` default, `parseltongue sql`, `parseltongue schema`, and CI-tested `QUERY-REFERENCE.md`.
- **M3 — Single-binary bundling & CBM passthrough (`REQ-D04-003`, `REQ-D04-004`):** Embed `codebase-memory-mcp` + `rust-analyzer`, wire `parseltongue index` (CBM + `rustc`), `parseltongue cbm`, `parseltongue mcp`, `--licenses`, and verify all 5 `tokio` probes end-to-end.

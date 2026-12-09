# PRD-D04: Parseltongue as Rust Compiler Sidekick — Reliability Fixes, Minimal CLI, and Binary Model

**Status:** Proposed PRD on branch `devin/1796805756-experiment` (branched from `v1.9.1`, `bd3526357`).
**Date:** 2026-12-09.

---

## 1. Holistic Vision: The Sidekick Model

Systems programmers and coding agents need three things when working in a Rust repository:

1. **Find it** across the whole codebase (any language, semantic or structural search).
2. **Trace it** (backward callers, forward callees, blast radius).
3. **Prove what `rustc` actually compiled** — including the 5 things invisible in source text (`#[cfg]` build switches, `?` `From::from` conversions, held RAII lock guards, panic unwind `Drop` cleanup, and `dyn Trait` vtable coercions).

**Division of roles (no replacement, no forks):**
- **Codebase Memory MCP** (`DeusData/codebase-memory-mcp`, MIT License) is the **broad codebase map** — multi-language, semantic search, architecture overview, git-diff tracking, fast navigation.
- **Parseltongue** is the **Rust compiler sidekick** — invoked alongside Codebase Memory MCP (or fed its JSON output) to verify which Rust calls actually compile in a chosen build and to expose compiler-only MIR behavior.

```text
User / Coding Agent
   |
   +--> Codebase Memory MCP (fast source map: all languages, semantic search, all #[cfg] branches)
   |         |
   |         |  hands symbol name (e.g. `alert`) or `trace_path --format json`
   |         v
   +--> Parseltongue (Rust compiler sidekick)
             |
             +--> Tier 1: rustc (THIR + MIR)     --> exact compiled truth for active build
             +--> Tier 2: rust-analyzer (LSIF)   --> best-effort typed overlay when rustc fails
             +--> Tier 3: last good snapshot     --> preserved with explicit `prior_build` label
```

---

## 2. Binary & Dependency Model (What Is a Binary, What Gets Bundled)

### `rustc` and `cargo` — External binaries (DO NOT bundle)
- **How Parseltongue uses them today:** Parseltongue does **not** link `rustc` as a library. It shells out to the user's `cargo` and `rustc` binaries on `PATH` (`cargo rustc -- -Zunpretty=thir-flat` and `-Zunpretty=mir -Zmir-include-spans` with `RUSTC_BOOTSTRAP=1`).
- **Why not bundle:** A Rust toolchain is 500+ MB and must match the exact `rustc` version and target triple the user ships. Every Rust developer already has `cargo` and `rustc`.

### `rust-analyzer` — External binary via `rustup` (DO NOT bundle by default; fix silent failure)
- **How Parseltongue uses it today:** Shells out to `rust-analyzer lsif` and `rust-analyzer diagnostics` when `cargo rustc` fails on broken code.
- **Current gap (verified on this VM):** If `rustup component add rust-analyzer` was not run, the `rustup` shim exits with `Unknown binary 'rust-analyzer'`, and `main.rs` **silently swallows the error**, reporting `"rust_analyzer_version": null` with no explanation.
- **Decision:** Keep `rust-analyzer` (~45–50 MB) as a `rustup`-managed external binary (so it matches the user's toolchain), **never** swallow its error, and provide `parseltongue doctor` plus an actionable stderr hint (`rustup component add rust-analyzer`). Revisit bundling only if targeting air-gapped CI/agent VMs where `rustup` components cannot be installed.

### `codebase-memory-mcp` — MIT-licensed (~47 MB) — Sidecar or Embedded Bundle (Open Decision)
- **Verified facts:** `codebase-memory-mcp` v0.12.1 is MIT-licensed (`Copyright (c) 2025 DeusData`), ~46–48 MB compressed per platform, and already exposes a clean flag-based CLI (`codebase-memory-mcp cli trace_path ... --format json`) and MCP server.
- **Option A (Recommended first — Sidecar bundle + `PATH` discovery):** Ship `parseltongue` and unmodified `codebase-memory-mcp` side by side in one release archive / Homebrew formula (with DeusData's MIT notice), plus `--cbm-bin <PATH>` override. Avoids macOS Gatekeeper runtime-extraction issues and keeps `parseltongue` at ~45 MB.
- **Option B (Single embedded binary):** Embed compressed `codebase-memory-mcp` inside `parseltongue` (~95 MB total), extract once to `~/.cache/parseltongue/bin/` with SHA-256 verification. Requires macOS signing/notarization handling for the extracted executable.

---

## 3. Minimal Holistic CLI Design

Designed around the three real user questions — **find it**, **trace it (forward + backward)**, **check compiler-hidden Rust hazards** — plus **verify** (sidekick mode with Codebase Memory MCP) and **doctor** (environment check).

### Global conventions
- **Smart defaults:** `index` defaults workspace to `.` and DB to `.parseltongue/graph.duckdb`. Every query auto-discovers `.parseltongue/graph.duckdb` (override with `-d <DB>` / `--db <DB>`; `--dataset-file-path` kept as a backwards-compatible alias).
- **Positional arguments:** No mandatory `--query` or `--entity` flags for the primary subject.
- **Short-name resolution:** Accepts short unambiguous names (`alert`) or `file:line` (`src/main.rs:7`). If 1 match, runs immediately; if 2+ matches, prints the candidate keys and exits `3` instead of guessing.
- **Readable default + `--json`:** Compact human-readable text on a TTY (matching `codebase-memory-mcp`'s default `--format tree` philosophy); structured JSON with `--json` (or when piped if desired).

### The minimal command set (6 verbs)

**1. `parseltongue index [DIR]`**
Build or refresh the compiler snapshot.
- Flags: `-p, --package <PKG>`, `--features <F1,F2>`, `-o, --output <DB>`, `--target-dir <DIR>`, `--json`
- Example: `parseltongue index -p tokio --features full`

**2. `parseltongue find <QUERY>`** *(alias: `search`)*
Can we find this symbol in the compiled build?
- Flags: `-d, --db <DB>`, `--limit <N>`, `--json`
- Example: `parseltongue find alert`

**3. `parseltongue trace <SYMBOL>`** *(aliases: `callees`, `callers`, `impact`)*
Show backward callers and forward callees in one command (mirrors `codebase-memory-mcp cli trace_path --direction both`).
- Flags: `--in` (callers only), `--out` (callees only), `--hops <N>` (default `1`), `-d, --db <DB>`, `--json`
- Example: `parseltongue trace alert` (returns both callers and callees for the compiled build)

**4. `parseltongue check [SYMBOL]`** *(aliases: `implicit-try`, `live-guards`, `unwind-cleanup`, `vtable-unsize`)*
Show compiler-hidden Rust hazards, optionally filtered to one symbol or file.
- Flags: `--kind <try|guards|unwind|vtable|all>` (default `all`), `-d, --db <DB>`, `--json`
- Example: `parseltongue check update --kind guards`

**5. `parseltongue verify`** *(sidekick mode with Codebase Memory MCP)*
Read `codebase-memory-mcp cli trace_path ... --format json` on stdin (or invoke `codebase-memory-mcp` directly when `--symbol <NAME>` is given) and classify every edge against the compiled DuckDB snapshot:
- `compiled`: proven in this build by `rustc` THIR.
- `compiled_out`: present in CBM source map, eliminated by `#[cfg]` / `--features` in this build.
- `compiler_only`: invisible to CBM, proven by `rustc` MIR (`?`, `Drop`/guards, unwind, vtable).
- Example: `codebase-memory-mcp cli trace_path --project . --function-name alert --direction both --depth 1 --format json | parseltongue verify`

**6. `parseltongue doctor`**
Verify `cargo`, `rustc`, `rust-analyzer`, and `codebase-memory-mcp` availability in <1 s and print exact install commands for any missing external binary.

---

## 4. Bug Register & Executable Requirements

### Reliability & Accuracy Bugs (Found on Live `tokio` `feddb7f` Benchmark)

**`REQ-D04-001` — Workspace source-root discovery (Fixes 0 Level-2 MIR edges on `tokio`)**
- **Bug:** `crates/parseltongue-v2-rustc-adapter/src/rustc_thir_mir_collector.rs` hardcodes `path.starts_with("src/") || path.starts_with("crates/")` in `is_workspace_source_path` and `load_source_lines`. On `tokio` (`tokio/src/`, `tokio-util/src/`, `tokio-stream/src/`), 100% of Level-2 MIR edges were silently dropped and byte offsets were `None`.
- **Requirement:** WHEN indexing any Cargo workspace, THE collector SHALL derive valid workspace source directories from `cargo metadata --no-deps` package manifest directories rather than hardcoded `src/` or `crates/` prefixes, and SHALL populate byte ranges for all workspace source files.

**`REQ-D04-002` — Feature-aware target discovery & `--package` scoping (Fixes sibling crate failures on `tokio`)**
- **Bug:** `discover_workspace_targets` passes `--features full` to every workspace member even when a crate does not declare that feature (`tokio-test`), and attempts to compile `bin` targets whose `required-features` are not enabled (`tests-integration`).
- **Requirement:** WHEN `--features` is supplied, THE collector SHALL apply features only to packages that declare them (or fail clearly when `--package` explicitly requests an unknown feature), SHALL skip targets whose `required-features` are unmet (reporting them as `targets_skipped` rather than build failures), and SHALL support `-p` / `--package <NAME>` on `index`.

**`REQ-D04-003` — Explicit `rust-analyzer` fallback diagnostics & `doctor` command**
- **Bug:** `crates/parseltongue-cli-dispatcher-binary/src/main.rs` silently swallows `RustAnalyzerExternalOverlay` errors, emitting `"rust_analyzer_version": null` with no explanation.
- **Requirement:** WHEN `cargo rustc` fails and `rust-analyzer` cannot run, THE CLI SHALL record `ra_fallback_error` in JSON output, print an actionable stderr hint (`rustup component add rust-analyzer`), and preserve any prior good snapshot. `parseltongue doctor` SHALL report availability and versions of `cargo`, `rustc`, `rust-analyzer`, and `codebase-memory-mcp`.

**`REQ-D04-004` — Index latency reduction (Eliminate redundant compiler work)**
- **Bug:** `collect_thir_and_mir` runs `cargo rustc` twice per target (once for `-Zunpretty=thir-flat`, once for `-Zunpretty=mir`), resulting in 48.3 s cold / 17.9 s warm on `tokio --features full`.
- **Requirement:** THE collector SHALL measure and document whether THIR + MIR can be extracted in a single pass or parallelized across targets without corrupting `CARGO_TARGET_DIR`, and SHALL report per-phase timings in `index` JSON output.

**`REQ-D04-005` — Dynamic version reporting**
- **Bug:** `usage_text()` hardcodes `Parseltongue v1.9.0` on a `v1.9.1` binary.
- **Requirement:** `--help` and `--version` SHALL both derive the version from `env!("CARGO_PKG_VERSION")`.

### Minimal CLI & Sidekick Requirements

**`REQ-D04-006` — Defaults, positional arguments, and backwards compatibility**
- **Requirement:** THE CLI SHALL support `.` and `.parseltongue/graph.duckdb` defaults, positional primary arguments for `index`, `find`, `trace`, and `check`, and SHALL retain all v1.9.1 subcommands and flags (`search`, `callees`, `callers`, `impact`, `implicit-try`, `live-guards`, `unwind-cleanup`, `vtable-unsize`, `--dataset-file-path`, `--entity`, `--query`) as backwards-compatible aliases.

**`REQ-D04-007` — Short-name and `file:line` symbol resolution**
- **Requirement:** WHEN a user passes a short symbol name (e.g. `alert`) or `file:line` (e.g. `src/main.rs:7`) to `trace` or `check`, THE CLI SHALL resolve it automatically if unambiguous (1 match), and SHALL print all matching full keys and exit with code `3` if ambiguous (2+ matches).

**`REQ-D04-008` — Symbol/file filtering on Level-2 MIR checks**
- **Requirement:** `parseltongue check [SYMBOL]` (and the 4 legacy MIR subcommands) SHALL accept an optional symbol or file filter instead of dumping the entire database.

**`REQ-D04-009` — Human-readable TTY output + `--json` machine output**
- **Requirement:** THE CLI SHALL emit compact, readable terminal output by default on a TTY and deterministic JSON when `--json` is passed.

**`REQ-D04-010` — Codebase Memory MCP sidekick `verify` command**
- **Requirement:** `parseltongue verify` SHALL accept `codebase-memory-mcp cli trace_path ... --format json` on stdin, cross-check against the compiled DuckDB snapshot, and emit each edge classified as `compiled`, `compiled_out`, or `compiler_only` with explicit `evidence_source` provenance. Any distribution bundling `codebase-memory-mcp` SHALL include DeusData's MIT license notice.

---

## 5. Verification & Acceptance Gates (Measured, Not Asserted)

1. **`tokio` real-workspace gate (`REQ-D04-001`, `REQ-D04-002`):**
   - `parseltongue index /tmp/tokio -p tokio --features full` exits `0` with `targets_failed: []`, non-zero `level1_calls`, non-zero `level2_implicit_try` and `level2_mir_lifecycle`, and non-null `byte_range` on sampled workspace edges.
2. **`pager` sidekick demo gate (`REQ-D04-006`, `REQ-D04-007`, `REQ-D04-010`):**
   - `parseltongue index --features live` followed by `parseltongue trace alert` succeeds in one command (no `search`, no `--dataset-file-path`) and shows `main -> alert -> page`.
   - `codebase-memory-mcp cli trace_path --project . --function-name alert --direction both --depth 1 --format json | parseltongue verify` outputs `page [compiled]` and `log_only [compiled_out]`.
3. **Broken-code + missing-RA gate (`REQ-D04-003`):**
   - Indexing a broken crate without `rust-analyzer` installed preserves the prior snapshot, prints `ra_fallback_error` in JSON, and prints the `rustup component add rust-analyzer` hint to stderr.
4. **Rust quality gates:**
   - `cargo fmt --all -- --check`
   - `cargo clippy --workspace --all-targets -- -D warnings`
   - `cargo test --workspace`
   - Zero production `unwrap`, `expect`, `panic`, or `unsafe`.

---

## 6. Suggested Execution Order & Open Decisions

**Milestones:**
- **M1 (Reliability first):** `REQ-D04-001` through `REQ-D04-005` -> re-measure on `tokio` and prove non-zero Level-2 MIR + 0 target failures + clear `doctor` output.
- **M2 (Minimal CLI):** `REQ-D04-006` through `REQ-D04-009` -> one-command `trace alert` and filtered `check` with readable output + `--json`.
- **M3 (Sidekick integration & packaging):** `REQ-D04-010` -> `verify` pipe against live `codebase-memory-mcp` on `pager` + packaging choice.

**Open decisions for sign-off:**
1. **Packaging for `codebase-memory-mcp`:** Option A (sidecar archive/Homebrew) or Option B (single embedded binary)?
2. **Keep `rust-analyzer` as a `rustup`-managed external binary** (recommended) rather than bundling it?
3. **Start Milestone 1 (fixing the `tokio` bugs + `doctor`) on `devin/1796805756-experiment` now?**

# Phase `d02-phase-20261207` · Backlog & Strategic Ideas

**Positioning:** *`rust-analyzer` is the Rust LSP for humans. Parseltongue is the Rust LSP for coding agents.*  
**Target User:** Systems programmers running coding agents (Claude Code, Codex, Cursor, Devin) on real Rust codebases.  
**Core Moat:** Compiler-grounded Level 1 + Level 2 control-flow simulation (`rustc` THIR/MIR + external `rust-analyzer` overlay) persisted into an offline DuckDB graph — deeper and more truthful than tree-sitter heuristics.

*(Status: Ideation / Backlog — nothing here is committed to implementation until we pick the phase scope and freeze executable specs.)*

---

## Priority 0 · Known Bugs to Explore & Fix

| ID | Bug | Root Cause / Observation | Candidate Fix & Proof |
|---|---|---|---|
| **D02-00** | **Linux release binary fails to start on Ubuntu 22.04 (glibc / `libstdc++` version mismatch)** | Same downloaded `parseltongue-linux-x86_64` binary fails on Ubuntu 22.04's built-in system libraries (too old) because `.github/workflows/release.yml` builds on `ubuntu-latest` (Ubuntu 24.04 / glibc 2.39 + newer `libstdc++` via bundled `libduckdb-sys`); supplying newer shared libraries alongside makes it start and index `mini-redis`. | Pin Linux release build runner to `ubuntu-22.04` (or `manylinux_2_28` container / static `libstdc++` + `libgcc`); verify `ldd` symbol floor (`<= GLIBC_2.35`) and clean startup on stock Ubuntu 22.04 without bundled `.so` overrides. |

---

## Priority 1 · Close the Live CLI Gaps from `v1.9.0` (High Leverage, Low Risk)

| ID | Idea | Why It Matters | Concrete Proof / Acceptance Signal |
|---|---|---|---|
| **D02-01** | **Wire external `rust-analyzer` broken-crate overlay into `parseltongue index`** | Today `RustAnalyzerExternalOverlay` passes in `fixture3_parity_checks`, but `parseltongue index` only reports failed crates in `targets_failed`. Wiring it makes always-broken workspace truthfulness 100% live in the CLI. | On a workspace where crate B has a syntax / `E0308` / `E0382` error, `parseltongue index` preserves clean crates' `rustc_mir` shards and writes an `evidence_source = ra-hir` L1 shard + explicit `L2 = unavailable` for crate B. |
| **D02-02** | **Workspace-wide `RUSTC_WRAPPER` passthrough** | Per-target `cargo rustc` loops re-invoke Cargo per crate and struggle on 50–100+ crate workspaces. `RUSTC_WRAPPER=parseltongue-shim cargo check --workspace --all-targets` lets Cargo parallelize, pass through external crates.io deps at zero overhead, and capture workspace crates in one pass. | Indexing a multi-crate workspace runs in one Cargo invocation; shard keys remain unique per `(package, target_kind, target_name, build_config_key)`. |
| **D02-03** | **`parseltongue pr-diff` (base vs. head control-flow diff)** | The killer PR-review wedge for systems teams and coding agents: compare two DuckDB snapshots and surface *newly introduced* live lock guards across calls/`.await`, new panic-unwind cleanups, new `?` error conversions, and new `dyn Trait` unsizing sites. | Single JSON diff command between `base.duckdb` and `head.duckdb` with zero false positives on released guards. |
| **D02-04** | **Clean shard-key & entity-key ergonomics** | Fix any shard-key collision when a package has both `lib` and `bin` targets under the same build config, and make `impact` / `callees` / `callers` accept unambiguous suffix or normalized paths (not just raw `crate[hash]::path`). | Running `impact --entity 'db::Db::shutdown_purge_task'` resolves unambiguously or returns exit code 3 with exact candidate keys. |

---

## Priority 2 · Zero-Friction Agent Distribution

| ID | Idea | Why It Matters | Concrete Proof / Acceptance Signal |
|---|---|---|---|
| **D02-05** | **`parseltongue mcp` (thin stdio MCP mode over the same DuckDB file)** | Agents in Claude Code, Cursor, and Codex discover MCP tools automatically without custom prompt boilerplate or shell quoting, while keeping the exact same offline `0.12 ms` in-process DuckDB query speed (no `~150 ms` CLI process startup per query!). | One binary supports both `parseltongue <cmd>` CLI and `parseltongue mcp --dataset-file-path <DB>` stdio MCP exposing `search`, `impact`, `callees`, `callers`, `live_guards`, `implicit_try`, `unwind_cleanup`, `vtable_unsize`. |
| **D02-06** | **Pre-built agent skill / install one-liner** | Reduces Time-to-Value from minutes to seconds for systems programmers trying Parseltongue on their own repo. | `curl ... | sh` or `brew` install + ready-to-copy `SKILL.md` / `CLAUDE.md` / `.cursorrules` snippet. |

---

## Priority 3 · Systems-Rust Stress Gauntlet (Real-World Hardening)

| ID | Idea | Why It Matters | Concrete Proof / Acceptance Signal |
|---|---|---|---|
| **D02-07** | **Index & benchmark 3–5 large, messy Rust workspaces** | Proves Parseltongue beyond `mini-redis` and `knight-bus` on real systems crates (`ripgrep`, `tokio`, `hyper`, `clap`, `tauri`) with heavy proc-macros, `build.rs` / `OUT_DIR`, `unsafe`/FFI, and multi-feature matrices. | Reproducible benchmark table in `differentiation-doc.md` with index time, DB size, edge counts, and zero silent parse mismatches. |
| **D02-08** | **Async `.await` suspension + lock-guard-across-`.await` precision** | Distinguishes sync lock guards held across normal calls vs. guards held live across coroutine `.await` suspension points (the classic Tokio deadlock / `!Send` future bug, `A02A #36`). | Dedicated frozen fixture + MIR coroutine state check with 0 false positives. |
| **D02-09** | **`OUT_DIR` & macro-origin editable span mapping (`a02 #08, #11`)** | Agents cannot edit generated code in `target/.../out/`; they need the exact macro call site or `build.rs` / spec origin alongside the compiler-resolved call. | Every macro-generated or `include!` edge carries both the compiler target and the editable origin span (or explicit generator path). |

---

## Priority 4 · Level 3 Dataflow (Deferred Until Priorities 1–3 Are Solid)

| ID | Idea | Why It Matters | Reference |
|---|---|---|---|
| **D02-10** | **Field-write vs. `&mut` read-only mutation graph** | Tells a systems reviewer whether passing `&mut self` to a helper actually mutates a specific field or only reads it. | `a02 #12`, `A02A #23` |
| **D02-11** | **`Send` / `Sync` & interior-mutability blast radius** | Shows which futures/types lose `Send` or `Sync` when a field type changes. | `A02A #24` |
| **D02-12** | **MIR / Polonius dependency slices & taint flow** | Backward/forward dataflow slices for safe refactoring and security review. | `A02A #22, #25–#27` |

---

## Explicitly Out of Scope (Archived from `roadmap-20261203.md`)

These ideas were archived in [`docs/history/roadmap-2026/roadmap-20261203.md`](../history/roadmap-2026/roadmap-20261203.md) because they dilute the **Rust LSP for coding agents** moat:
- **Wrapping `codebase-memory-mcp` for Python/TS/Java:** Introduces name-matched heuristic edges that contradict our compiler-grounded promise.
- **GPUI desktop viewer for humans:** `rust-analyzer` + IDEs already serve humans; our leverage is making coding agents compiler-accurate.
- **Two-machine-only target cap:** Already superseded by standalone 4-platform `v1.9.0` CI releases.

---

## Open Decisions Before Starting `d02`

1. **What is the single highest-leverage `v1.9.1` / `v2.0` slice to build first?**
   - Option A: `D02-01` + `D02-05` (wire broken-file `ra-hir` overlay into CLI + add `parseltongue mcp` for instant `<1 ms` agent adoption).
   - Option B: `D02-02` + `D02-07` (`RUSTC_WRAPPER` workspace passthrough + 5-repo Systems-Rust Gauntlet).
   - Option C: `D02-03` (`parseltongue pr-diff` as a killer PR-review wedge).
2. **Should `parseltongue mcp` stay strictly read-only over an existing `.duckdb` file, or also expose an `index_workspace` tool?**

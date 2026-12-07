# Phase `d02-phase-20261207` · Backlog & Strategic Ideas

**Positioning:** *`rust-analyzer` is the Rust LSP for humans. Parseltongue is the Rust LSP for coding agents.*  
**Target User:** Systems programmers running coding agents (Claude Code, Codex, Cursor, Devin) on real Rust codebases.  
**Core Moat:** Compiler-grounded Level 1 + Level 2 control-flow simulation (`rustc` THIR/MIR + external `rust-analyzer` overlay) persisted into an offline DuckDB graph — deeper and more truthful than tree-sitter heuristics.

*(Status: Ideation / Backlog — nothing here is committed to implementation until we pick the phase scope and freeze executable specs.)*

---

## Priority 0 · Known Bugs to Explore & Fix

| ID | Bug | Root Cause / Observation | Candidate Fix & Proof |
|---|---|---|---|
| **D02-00a** | **Linux release binary fails to start on Ubuntu 22.04 (glibc / `libstdc++` version mismatch)** | Same downloaded `parseltongue-linux-x86_64` binary fails on Ubuntu 22.04's built-in system libraries (too old) because `.github/workflows/release.yml` builds on `ubuntu-latest` (Ubuntu 24.04 / glibc 2.39 + newer `libstdc++` via bundled `libduckdb-sys`); supplying newer shared libraries alongside makes it start and index `mini-redis`. | Pin Linux release build runner to `ubuntu-22.04` (or `manylinux_2_28` container / static `libstdc++` + `libgcc`); verify `ldd` symbol floor (`<= GLIBC_2.35`) and clean startup on stock Ubuntu 22.04 without bundled `.so` overrides. |
| **D02-00b** | **Failed `parseltongue index` exits 0 and overwrites a valid snapshot with an empty DB (Bet #20)** | Verified on released `v1.9.0`: indexing a valid fixture, breaking one function, and re-indexing to the same `--output` exited `0`, reported 0 successful targets, and replaced the 12-edge snapshot with an empty one — making a broken build look like dependencies disappeared. | Never confuse *"nothing found"* with *"we don't know"*: preserve the last good snapshot, label failed targets `stale` / `unavailable` (or `ra-hir` overlay), and exit non-zero when targets fail. |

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

## 20 Product Bets · *"Which Lines I Didn't Edit Now Do Something Different?"*

**Core Thesis:** A PR review tool for Rust storage and query-engine maintainers that compares two compiler-grounded builds and surfaces: (1) the unchanged line whose meaning changed, (2) a similar neighboring line that did *not* change, and (3) the compiler evidence separating the two.

*(Verified on released `v1.9.0`: changing one import in a small crate left both `commit` and `checksum` untouched — `commit` switched `buffered::flush` → `journaled::flush` while `checksum` stayed `buffered::flush`; both graphs had 2 calls, so counts hid it while target-at-unchanged-line caught it.)*

### For the person approving a change (Bets 1–5)

| # | Product Bet | Concrete Example / Acceptance Signal |
|---:|---|---|
| **B01** | **Show changes outside the diff** *(first bet)* | Post directly on PR: *"You edited the import. Review `commit` at line 4 (`buffered::flush` → `journaled::flush`). Similar call at line 5 (`checksum`) still reaches `buffered::flush`."* |
| **B02** | **Show who depends on this exact concrete implementation** | On `bytes`, `BytesMut::clone` appeared among 66 generic `Deref` callers, while querying concrete `BytesMut` returned `not_found`. Resolve concrete impl callers directly so reviewers don't wade through 66 trait callers. |
| **B03** | **Show who inherits an error-policy change** | When an error conversion changes, show the `?` caller and explicit-conversion caller that changed alongside the unaffected third caller that chose its own error — not a dump of every `?`. |
| **B04** | **Show the second branch a reviewer might miss** | If hash and range partitioning call the same helper from two sites in one function, "1 caller" misleads; surface both sites and ask which one the regression test exercises. |
| **B05** | **Review a dependency upgrade from the consumer's side** | On a lockfile-only PR, suppress crate-hash identity churn and show only engine call sites whose source-level resolution changed. |

### For the person shipping the build (Bets 6–10)

| # | Product Bet | Concrete Example / Acceptance Signal |
|---:|---|---|
| **B06** | **Separate production paths from test-only paths** | Before removing a fallback, show whether the server binary reaches it, only a test harness reaches it, or relevant targets were not indexed. |
| **B07** | **Compare two shipping configurations** | *"This unwind constructor exists with `use_std`; ordinary guard exists in both."* Compare feature builds directly instead of dumping inactive lines. |
| **B08** | **Mark where static knowledge ends** | For a plugin/`dyn Trait` call, distinguish *"this build calls impl A"*, *"this build can construct A"*, and *"runtime chooses."* |
| **B09** | **Take generated behavior back to editable source** | When a networking/derive macro introduces a runtime call, point to the editable attribute or macro invocation, not only the expansion. |
| **B10** | **Answer for the deployed artifact** | Given a release ID, answer from that exact build's snapshot and refuse to substitute today's checkout. |

### For the person debugging a systems invariant (Bets 11–15)

| # | Product Bet | Concrete Example / Acceptance Signal |
|---:|---|---|
| **B11** | **Check release-before-notify ordering** | In `mini-redis` (`src/db.rs:212` & `:282` drops before `:217` & `:283` notifications): move one drop below its notify and prove Parseltongue flags that path while leaving the untouched one clean. |
| **B12** | **Follow a memory reservation through a handoff** | Track ownership transfer vs. capacity release (e.g., DataFusion `#24739` sorter workspace); pair with constrained-memory regression tests rather than overclaiming static OOM proof. |
| **B13** | **Review cancellation at a network read** | On a `select!` race, distinguish cancel-safe `read` from non-cancel-safe `read_exact` per Tokio's contract and verify with an interrupted-reader test. |
| **B14** | **Compare cleanup by exit** | For a single permit or buffer, contrast normal return vs. early `?` error vs. panic unwind — highlight *which exit differs*, not raw destructor counts. |
| **B15** | **Find a new copy in a hot path** | Flag a parser branch that switched from borrowing bytes to a copying API while excluding neighboring ref-counted handle clones (`Arc`/`Bytes`); pair with allocation measurement. |

### For a team whose answers must survive beyond one session (Bets 16–20)

| # | Product Bet | Concrete Example / Acceptance Signal |
|---:|---|---|
| **B16** | **Save an architecture rule as a check** | E.g. *"Planner must not call disk writer directly"* — report the first violating call site and ignore harmless type imports. |
| **B17** | **Find the first build where an answer changed** | *"When did this request path start reaching the fallback allocator?"* Return earliest indexed build with evidence and disclose history gaps. |
| **B18** | **Recommend tests that distinguish the paths** | Suggest hash and range tests separately with the exact source sites each should exercise; confirm via test execution rather than calling static reachability coverage. |
| **B19** | **Hand off a reproducible review answer** | Persist question, build ID, affected line, unaffected near-match, and remaining unknown so a second engineer or agent can reopen evidence without recompiling. |
| **B20** | **Never confuse "nothing found" with "we don't know"** *(promoted to P0 `D02-00b`)* | Preserve last good snapshot labeled stale on build failure; never replace a valid DB with an empty one. |

**Recommended Sequencing from This Note:** Fix **B20 (`D02-00b`)** first → prototype **B01** (*changes outside the diff*) on green CI builds using **B02** and **B03** as acceptance tests → validate with two maintainers on three unfamiliar PRs against `rust-analyzer`/`rg`/MCP before building dashboards or general dataflow.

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

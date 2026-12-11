# Parseltongue v2.0.3 Test Plan

**Dataset:** `user2f86/rustbench` (revision `25020a91c4bba218e4a143ff315d93beb328c78b`, parquet SHA-256 `70dbae3490ee1ec9876359bd5b0e437a6e15aaa7342d4851d50f32e1746426c3`)
**Deep-Work Principle:** Token efficiency is **not** a pass/fail constraint. Primary success criteria are **held-out test pass rate**, **semantic completeness**, and **truthful compiler/analyzer provenance** across all 5 DuckDB tables (`v2_edges`, `v2_ra_symbols`, `v2_ra_references`, `v2_build_coverage`, `v2_index_metadata`).

---

## 1. Automated Rust Quality Gates (Pre-Benchmark)

Every `v2.0.3` build must pass these before running any SWE-bench arm:

| Gate | Command | Required Result |
|---|---|---|
| Formatting | `cargo fmt --all -- --check` | Exit `0` |
| Lint / Safety | `cargo clippy --workspace --all-targets -- -D warnings` | `0` warnings, `0` production `unsafe`/`unwrap`/`expect`/`panic` |
| V203 RA Enrichment | `cargo test -p parseltongue-v2-rustc-adapter --test v203_ra_enrichment_checks` | `5/5` PASS |
| V202 Spec Regression | `cargo test -p parseltongue-v2-rustc-adapter --test v202_spec_checks` | `9/9` PASS |
| V202 CLI E2E | `cargo test -p parseltongue-cli-dispatcher-binary --test v202_cli_e2e` | `5/5` PASS |
| Fresh Binary | `cargo build --release --bin parseltongue` | Clean release binary on `PATH` |

---

## 2. The 4 Compiler-Only SWE-bench (`rustbench`) Evaluation Tests

These 4 tasks specifically target Rust bug classes where plain text `grep` and tree-sitter (CBM) are structurally incomplete, while Parseltongue's combined `rustc` THIR/MIR + `rust-analyzer` LSIF graph provides compiler-grounded answers:

| # | Bug Class | `rustbench` Instance ID | Repo & Base Commit | Held-Out Test Target | Compiler / Analyzer Signal Exercised | What Proves Arm C Advantage |
|---|---|---|---|---|---|---|
| **T1** | **Trait-impl / multi-type ownership** | `bincode-org__bincode-217` | `bincode-org/bincode` @ `882224363716` | `cargo test --offline --locked --test test` | `v2_ra_symbols` + `v2_ra_references` for `serde::Serializer` | Arm C finds **both** `Serializer` (`src/ser/mod.rs:34`) and `SizeChecker` (`src/ser/mod.rs:227`) in one `lookup` and flips from **32/33 → 33/33** (beating Arm A `0/33` and Arm B `32/33`). |
| **T2** | **`#[cfg]` / feature-gated compilation** | `bincode-org__bincode-475` | `bincode-org/bincode` @ `f33abb21b45f` | `cargo test --offline --locked --features serde --test issues` | Multi-feature `v2_edges.build_config` + per-feature `v2_index_metadata` (`default` vs `--features serde`) | Arm C indexes `--features serde` without clobbering `default`, isolating `src/features/serde/de_owned.rs` with live `freshness: current`. |
| **T3** | **Macro / `#[derive]` proc-macro + consumer** | `clap-rs__clap-2529` | `clap-rs/clap` @ `e3bfa50e8f45` | `cargo test --offline --locked -p clap_derive --test arg_enum` | `proc-macro` target indexing (`clap_derive`) + `v2_ra_symbols` + `v2_edges` across derive & consumer | Arm C indexes the `clap_derive` proc-macro target cleanly and maps `ArgEnum::from_str` derive generation without `targets_discovered: 0`. |
| **T4** | **Hidden control-flow (`Drop` / unwind)** | `tokio-rs__bytes-361` | `tokio-rs/bytes` @ `729bc7c2084a` | `cargo test --offline --locked --test test_bytes_odd_alloc --test test_bytes_vec_alloc` | Level 2 MIR `mir_drop_call` + `mir_unwind_cleanup` + `v2_ra_references` in `src/bytes.rs` | Arm C surfaces explicit `Drop` / unwind call edges on `Bytes` that are invisible to lexical `grep`. |

### Regression Baselines (Carry-Forward from `v2.0.2`)
- `dtolnay__async-trait-227` (`6050c94c`, 3 held-out tests): must remain **PASS (3/3)** on Arm C.
- `tokio-rs__tracing-1619` (`7dda7f5e`, 18 held-out tests): must remain **PASS (18/18)** on Arm C.

---

## 3. Experimental Arms & Pre-Run Controls

Run every task across **3 identical isolated arms** using the same model, turn budget, and offline Cargo environment:
- **Arm A (Baseline):** GNU `grep` + file read/edit + `cargo test`
- **Arm B (Structural):** Codebase Memory MCP (CBM) + file read/edit + `cargo test`
- **Arm C (Compiler-Grounded):** CBM + **Parseltongue `v2.0.3`** (`rustc` THIR/MIR + `rust-analyzer` LSIF + deep 5-table SOP) + file read/edit + `cargo test`

**Mandatory Grader Controls (12 checks for 4 tasks — must be 12/12 before any LLM call):**
1. **Unchanged base checkout** + held-out `test_patch` → must **FAIL**
2. **Docs-only edit** (`README.md`) + held-out `test_patch` → must **FAIL**
3. **Gold `reference.patch`** + held-out `test_patch` → must **PASS**

---

## 4. Tracking & Reporting Matrix

Record every benchmark campaign in `docs/v203/journal/NNN-<campaign-slug>.md` using the TDD checkpoint format:

| Task | Controls (Base/Docs/Gold) | Arm A (Pass, Tests, Turns) | Arm B (Pass, Tests, Turns) | Arm C (Pass, Tests, Turns) | Arm C Trace Verdict (`lookup` / `sql` / `freshness`) |
|---|---|---|---|---|---|
| `bincode-org__bincode-217` | PENDING | PENDING | PENDING | PENDING | Verify `Serializer` + `SizeChecker` hit |
| `bincode-org__bincode-475` | PENDING | PENDING | PENDING | PENDING | Verify `--features serde` build_config hit |
| `clap-rs__clap-2529` | PENDING | PENDING | PENDING | PENDING | Verify `proc-macro` + `ArgEnum` hit |
| `tokio-rs__bytes-361` | PENDING | PENDING | PENDING | PENDING | Verify Level 2 `mir_drop_call` hit |

**Pass Criteria for `v2.0.3` Release:**
- **12/12** grader controls green.
- Arm C **beats or ties** Arm A and Arm B on all 4 tasks, with **strictly higher pass rate on `bincode #217`** (33/33) and **zero tool crashes or stale-index falsehoods** in `trace.jsonl`.

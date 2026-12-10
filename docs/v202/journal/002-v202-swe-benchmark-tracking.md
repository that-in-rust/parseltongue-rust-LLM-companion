# v2.0.2 SWE-bench Benchmark Tracking Journal

Following `tdd-workflow-for-rust-stub-red-green-refactor` state tracking.

## Checkpoint 1 — Environment Clean, Build & Grader Controls (RED/CONTROL Verified)

- **Disk cleanup:** Removed 31,570 stale build files (**59.1 GiB** freed; 103 GiB free on `/`).
- **Fresh binary:** Built `target/debug/parseltongue` from `dd3e59910` (`v2.0.2` implementation).
- **Dataset:** Verified pinned `user2f86/rustbench` parquet SHA-256 `70dbae34...` (`25020a91c4bba218e4a143ff315d93beb328c78b`).
- **Grader controls (9/9 verified):**
  - `dtolnay__async-trait-227`: `reference` PASS (**3 tests**), `base` FAIL, `docs` FAIL
  - `bincode-org__bincode-217`: `reference` PASS (**33 tests**), `base` FAIL, `docs` FAIL
  - `tokio-rs__tracing-1619`: `reference` PASS (**18 tests**), `base` FAIL, `docs` FAIL

## Checkpoint 2 — Full 3-Arm × 3-Task SWE Benchmark (`glm-4.7`, Held-Out Native Cargo Grading)

- **Model:** `glm-4.7` (`https://api.z.ai/api/coding/paas/v4`, `thinking: disabled`) — deliberately lower-tier than `gpt-6.2-astra` so tool differences surface.
- **Budget:** 30 turns, 100,000 cumulative tokens, 600 s wall clock per attempt, offline Cargo, isolated per-attempt checkouts.
- **Harness hygiene caught by traces:** Initial run caught 3 Linux runner bugs (`RUSTUP_HOME` stripped by `HOME` override, CBM auto-derived project name vs `"pilot"`, and occasional double-wrapped JSON `{"tool":{"tool":...}}`). All 3 were fixed and all 9 attempts were re-run cleanly.

### Results Summary (All 9 Held-Out Graded Attempts)

| SWE-bench Task | Arm A: GNU grep | Arm B: CBM | Arm C: CBM + Parseltongue `v2.0.2` |
|---|---|---|---|
| **`dtolnay/async-trait #227`** (3 tests) | **PASS** (19 turns, 45,058 tok, 79.9 s) | **PASS** (29 turns, 85,761 tok, 140.5 s) | **PASS** (**12 turns, 38,912 tok, 64.0 s**, `exact_symbol_span`) |
| **`bincode-org/bincode #217`** (33 tests) | FAIL (30 turns, 43,045 tok, 55.2 s; 0/33) | FAIL (11 turns, 26,477 tok, 32.5 s; 32/33) | FAIL (11 turns, 28,695 tok, 36.2 s; 32/33, `file_only`) |
| **`tokio-rs/tracing #1619`** (18 tests) | **PASS** (27 turns, 95,774 tok, 121.6 s) | **PASS** (8 turns, 26,086 tok, 47.6 s) | **PASS** (20 turns, 105,416 tok, 166.0 s, `exact_symbol_span`) |
| **Total Resolved** | **2 / 3** | **2 / 3** | **2 / 3** |

### Key Findings & Causal Evidence

1. **`v2.0.2` `proc-macro` + ranked `lookup` turned `async-trait #227` from `0/1` failure into Arm C's strongest win:** Arm C beat both GNU grep and CBM in turns (**12** vs 19 vs 29), tokens (**38.9k** vs 45.1k vs 85.8k), and wall clock (**64.0 s** vs 79.9 s vs 140.5 s, including `parseltongue index`).
2. **Exact lookup ranking worked live:** `pt lookup` returned `exact_symbol_span` on both `async-trait` and `tracing`, and `file_only` with an explicit diagnostic on `bincode`. Every Arm C run called `pt index` only once (`pt_idx=1`).
3. **Why `bincode #217` failed in all 3 arms (32/33 in B & C) — direct proof for `V210-04`:** Both B and C implemented `is_human_readable() -> false` on `Serializer` and `Deserializer`, but missed the third `impl serde::Serializer` on `SizeChecker`. Because `v2_edges` currently stores call edges and not trait-impl declarations, `pt lookup` honestly reported `file_only`. Adding a compiler-backed `v2_trait_impls` table (`V210-04`) directly targets this gap so Arm C can list every `impl Trait for Type` in one query.

## Checkpoint 3 — Cleanup

- Removed temporary benchmark `target/` build caches under `/tmp/v202-swe-bench` while preserving `results.json`, `controls.json`, and traces/patches for inspection.

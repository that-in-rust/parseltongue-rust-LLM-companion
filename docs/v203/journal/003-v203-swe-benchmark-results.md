# TDD Benchmark Journal 003 — v2.0.3 4-Task Compiler-Only SWE-Bench Results

- **Date:** 2026-12-11
- **Binary:** `parseltongue v2.0.3` (commit `54b44a4d8`, release `v2.0.3` with `macos-arm64`, `macos-x86_64`, `linux-x86_64` assets)
- **Model:** `glm-4.7` (Z.ai Coding Plan, `temperature=0.0`, `MAX_TURNS=30`, `MAX_TOKENS_BUDGET=100,000`)
- **Dataset:** `user2f86/rustbench` @ `25020a91c4bba218e4a143ff315d93beb328c78b` (SHA-256 `70dbae34...` verified)

## 1. Mandatory Grader Controls (12 / 12 PASS)

| Task | Base Control | Docs Control | Reference Control | Grader Notes |
|---|---|---|---|---|
| `bincode-org__bincode-217` | FAIL (32/1) | FAIL (32/1) | **PASS (33/0)** | Pinned `bincode.lock`, `--offline --locked` |
| `bincode-org__bincode-475` | FAIL (0/0) | FAIL (0/0) | **PASS (4/0)** | Pre-fetched `uuid 0.8.2` test dev-dep, `--offline --features serde` |
| `clap-rs__clap-2529` | FAIL (11/1) | FAIL (11/1) | **PASS (12/0)** | `--offline --locked -p clap_derive --test arg_enum` |
| `tokio-rs__bytes-361` | FAIL (4/2) | FAIL (4/2) | **PASS (6/0)** | `RUSTFLAGS="--cap-lints=allow"` for 2019 `#![deny(warnings)]` |

## 2. True Graded Results (Isolated per-grade `CARGO_TARGET_DIR`)

| Task | Arm A: GNU grep | Arm B: CBM | Arm C: CBM + Parseltongue `v2.0.3` |
|---|---|---|---|
| **`bincode-org__bincode-217`** (33 tests) | **PASS** (33/33, 13t, 109.5k tok, 86.4 s) | **PASS** (33/33, 10t, 123.4k tok, 112.9 s) | **PASS** (**33/33, 10t, 98.5k tok, 70.5 s**, `completed`, `pt_impls` = 0.04 s) |
| **`bincode-org__bincode-475`** (4 tests) | FAIL (0/4, 10t, 118.9k tok, 0B) | FAIL (0/4, 9t, 117.8k tok, 2006B) | FAIL (0/4, 9t, 113.0k tok, 0B, `token_budget`) |
| **`clap-rs__clap-2529`** (12 tests) | **PASS** (12/12, 19t, 110.2k tok, 54.6 s) | **PASS** (12/12, 15t, 109.8k tok, 80.8 s) | FAIL (11/12, 7t, 106.5k tok, 0B, `token_budget`) |
| **`tokio-rs__bytes-361`** (6 tests) | FAIL (4/6, 6t, 32.2k tok, 0B) | FAIL (4/6, 3t, 11.2k tok, 0B) | FAIL (4/6, 4t, 28.2k tok, 0B) |
| **Resolved** | **2 / 4** | **2 / 4** | **1 / 4** |

## 3. Trace-Backed Findings & Failure Taxonomy

1. **`bincode217-C` — Complete `v2.0.3` Validation (`32/33` → `33/33`):**
   - T01: `pt_index` (`7.87 s`).
   - T02: `pt_impls("serde::Serializer")` (`0.04 s`) + `pt_impls("serde::Deserializer")` (`0.04 s`).
   - T03–T07: Immediately read `Serializer`, `SizeChecker` (line 227), and `Deserializer`, edited all 3 in one shot, and finished cleanly (`completed`) with the **lowest tokens (`98.5k`) and fastest wall time (`70.5 s`) of all 3 arms**.
2. **`clap2529-C` — `BUDGET_EXHAUSTION` (Not a Semantic Gap):**
   - Under a fixed `100k` cumulative-token cap, injecting the full 17.6 KB deep SOP on every turn (~5k tok/turn) plus `pt_index`/`pt_sql` JSON cut Arm C off at Turn 7 (`106.5k` tok) right before editing. Re-running with a deep-work budget (`>= 250k` tokens or uncapped turns) is required to evaluate deep-SOP agents fairly.
3. **`bincode475-C` — Feature-Flag Selection + Budget Cap:**
   - Agent called `pt_index({})` without `features="serde"`, then hit the `100k` cap at Turn 9 before editing.
4. **`bytes361` (All Arms) — Model Reasoning Limit:**
   - `glm-4.7` stopped after 3–6 turns with `0B` edits across all 3 arms without modifying `src/bytes.rs`.
5. **Grader Pitfall #6 Caught:**
   - Reusing a shared `CARGO_TARGET_DIR` across grading runs let Cargo's mtime cache reuse the `reference` control's compiled test binary on `0B` patches. Isolating `CARGO_TARGET_DIR` per grade run eliminated the false positives immediately.

# TDD Benchmark Journal 004 — v2.0.3 Deep-Work Budget (`300k`) Re-Run

- **Date:** 2026-12-11
- **Binary:** `parseltongue v2.0.3` (release `v2.0.3`, commit `54b44a4d8`)
- **Model:** `glm-4.7` (`temperature=0.0`, `MAX_TURNS=30`, `MAX_TOKENS_BUDGET=300,000`)
- **Grader:** Isolated per-grade `CARGO_TARGET_DIR` (Pitfall 6 fixed; every passing patch verified `patch_bytes > 0`)

## 1. Deep-Work Re-Run Results (`clap-2529` & `bincode-475`)

| Task | Arm A: GNU grep | Arm B: CBM | Arm C: CBM + Parseltongue `v2.0.3` |
|---|---|---|---|
| **`clap-rs__clap-2529`** (12 tests) | **PASS** (12/12, 18t, 182.6k tok, 95.1 s, 1690B) | **PASS** (12/12, 10t, 134.8k tok, 170.1 s, 1406B) | **PASS** (**12/12, 18t, 306.6k tok, 197.6 s, 1382B**) |
| **`bincode-org__bincode-475`** (4 tests) | FAIL (0/4, 19t, 302.6k tok, 2272B) | FAIL (0/4, 4t, 25.3k tok, 0B) | FAIL (0/4, 18t, 316.3k tok, 0B) |

## 2. Combined v2.0.3 4-Task Scoreboard (Deep-Work Budget)

| Task | Arm A (grep) | Arm B (CBM) | Arm C (CBM + PT `v2.0.3`) |
|---|---|---|---|
| `bincode-org__bincode-217` | **PASS** (33/33) | **PASS** (33/33) | **PASS** (**33/33**, fastest + lowest tok) |
| `clap-rs__clap-2529` | **PASS** (12/12) | **PASS** (12/12) | **PASS** (**12/12**) |
| `bincode-org__bincode-475` | FAIL (0/4) | FAIL (0/4) | FAIL (0/4) |
| `tokio-rs__bytes-361` | FAIL (4/6) | FAIL (4/6) | FAIL (4/6) |
| **Resolved** | **2 / 4** | **2 / 4** | **2 / 4** |

## 3. Trace-Backed Lessons for Next Iteration

1. **Confirmed `clap2529-C` was strictly `BUDGET_EXHAUSTION`:** Under `300k`, Arm C edited `clap_derive/src/derives/arg_enum.rs` (T14) + `clap_derive/tests/arg_enum.rs` (T15), passed `12/12` at T16, and even queried `v2_ra_diagnostics` at T17 to audit warnings.
2. **Default-feature blind spot on `bincode475-C`:** Even with `300k`, the agent called `pt_index({})` without `features="serde"`, so `v2_edges` contained only default-feature rows and missed `src/features/serde/`. **Actionable next feature:** have `parseltongue index` detect optional Cargo features (or report inactive feature-gated files via `v2_ra_diagnostics` `inactive_code` in the index JSON summary) so agents immediately know to pass `--features <name>`.

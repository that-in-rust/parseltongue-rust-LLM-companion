# TDD Journal 001 · Fixture 3 Verification Dataset (`tokio-rs/mini-redis`)

Tracked via **STUB → RED → GREEN → REFACTOR** per `tdd-workflow-for-rust-stub-red-green-refactor`.

```mermaid
flowchart LR
    S[Phase 1: STUB<br/>extract_oracle.py stubs] --> R[Phase 2: RED<br/>9/9 failing in check.py]
    R --> G[Phase 3: GREEN<br/>rustc THIR/MIR + RA LSIF/diag<br/>8/9 pass + 1 empirical finding]
    G --> RF[Phase 4: REFACTOR<br/>portable paths + E0382 assertion<br/>9/9 OK in 36.3s]
```

---

## Checkpoint 1 · Phase 1: STUB

- **Current TDD phase:** STUB
- **Artifacts created:** `test-fixtures/fixture-3/extract_oracle.py` (8 public functions raising `NotImplementedError`), `test-fixtures/fixture-3/expected-dataset/`
- **Decisions & rationale:**
  - Pinned compiler verified: `rustc 1.100.0 (0ef1bc386059596dada8fb65b50425aab2ea637a)` — exact same compiler commit as Fixture 2.
  - Installed matching `rust-analyzer 1.100.0 (0ef1bc3 2026-11-09)` for independent LSIF and diagnostic cross-checks.
  - Verified `mini-redis` compiles cleanly offline under both default features (6.04s) and `--features otel` (14.71s) using an isolated `CARGO_TARGET_DIR` so the vendored source tree stays clean.
- **Tests status:** pending (0/9)
- **Next steps:** Write failing verification tests in `test-fixtures/fixture-3/check.py`.

---

## Checkpoint 2 · Phase 2: RED

- **Current TDD phase:** RED
- **Tests written (Four-Word Naming Convention):**
  1. `test_verify_pinned_source_digests` — **failing** (`NotImplementedError`)
  2. `test_extract_compiler_level1_calls` — **failing** (`NotImplementedError`)
  3. `test_verify_otel_feature_delta` — **failing** (`NotImplementedError`)
  4. `test_extract_implicit_try_chains` — **failing** (`NotImplementedError`)
  5. `test_extract_drop_unwind_edges` — **failing** (`NotImplementedError`)
  6. `test_verify_moved_guard_exclusion` — **failing** (`NotImplementedError`)
  7. `test_extract_vtable_unsize_sites` — **failing** (`NotImplementedError`)
  8. `test_crosscheck_analyzer_diagnostic_alignment` — **failing** (`NotImplementedError`)
  9. `test_verify_broken_overlay_cases` — **failing** (`NotImplementedError`)
- **Command:** `python3 test-fixtures/fixture-3/check.py` → **Ran 9 tests, FAILED (errors=9)**.
- **Next steps:** Implement the independent `rustc` THIR/MIR + `rust-analyzer` LSIF/diagnostics oracle in `extract_oracle.py` and freeze all 5 datasets.

---

## Checkpoint 3 · Phase 3: GREEN

- **Current TDD phase:** GREEN (8/9 pass, 1 empirical discovery)
- **Frozen datasets generated:**
  - `expected-dataset/l1-calls-and-items.jsonl` — **2,902 rows** (`sha256: 18a7cc6653844c2f89388c72380103bb6af0444e1aa83efccc79819ee736fda5`) across `default:lib`, `default:bin:mini-redis-cli`, `default:bin:mini-redis-server`, and `otel:bin:mini-redis-server`.
  - `expected-dataset/l2-implicit-try.jsonl` — **138 rows** (`sha256: 9110631a7814a6a1485263f009e6209ceb544ebb5011d379ac62032db97056e8`) from MIR `FromResidual::from_residual`.
  - `expected-dataset/l2-drop-guards-vtables.jsonl` — **344 rows** (`sha256: 4f0e9b51ed6ce21ec0ef1f6a206b9fc1544afae4f40545d6226640f104ddd6c2`): `157 unwind_cleanup`, `87 implicit_drop`, `63 vtable_unsize`, `33 live_guard_at_call`, `4 negative_guard_released_before_call`.
  - `expected-dataset/broken-overlay-cases.json` — **3 fault cases** (`sha256: 45d1534071e630f12340170c9588660a29e1c3ce2c00c0524b1ba191fa06f716`).
  - `expected-dataset/manifest.json` — source digests, toolchain pin, and `rust-analyzer 1.100.0` cross-check (**11,399 LSIF vertices**, **14,604 LSIF edges**, **144 documents**, **5 confirmed `otel` `inactive_code` regions** in `src/bin/server.rs`).
- **Empirical finding from `test_verify_broken_overlay_cases`:**
  - `B1-syntax-error-server`: `rustc` exit 101 + `rust-analyzer` reported **3 errors**.
  - `B2-type-error-cmd-get`: `rustc` `E0308` + `rust-analyzer` reported **1 error**.
  - `B3-borrowck-error-db` (`drop(state); let _use_after_move = state.shutdown;`): `rustc` caught **`E0382`**, while `rust-analyzer` emitted **0 diagnostics**. This empirically confirms the `A03` architecture decision: `rustc` must be authoritative for move-aware `Drop` and borrowck facts, while `rust-analyzer` serves as the live overlay.

---

## Checkpoint 4 · Phase 4: REFACTOR

- **Current TDD phase:** REFACTOR (complete)
- **Changes made:**
  - Normalized `otel_inactive_regions` in `extract_oracle.py` to strip local machine absolute paths so `manifest.json` is 100% portable across machines and CI.
  - Updated `test_verify_broken_overlay_cases` in `check.py` to assert the exact empirical contract (`B1`/`B2` caught by both `rustc` and `rust-analyzer`; `B3` caught by `rustc E0382` with `ra_diagnostic_count == 0`).
- **Quality gate verification:** `python3 test-fixtures/fixture-3/extract_oracle.py && python3 test-fixtures/fixture-3/check.py` → **Ran 9 tests in 36.330s — OK (9/9 passing)**.
- **Blockers:** None.

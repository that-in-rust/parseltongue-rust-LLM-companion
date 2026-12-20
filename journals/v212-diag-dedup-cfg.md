# TDD Progress Journal — Parseltongue v2.1.2 (`diag`, Cross-Shard Dedup, `cfg --feature`)

- **Workstream:** Parseltongue v2.1.2 (`REQ-RUST-258.1`, `REQ-RUST-259.1`, `REQ-RUST-260.1`)
- **Spec:** `docs/v212/a01-diag-dedup-cfg-executable-specs.md`
- **Repository:** `/home/ubuntu/repos/parseltongue-rust-LLM-companion`
- **Base commit:** `ce002a19e` (`main`)

---

## Checkpoint 1 — Init (2026-12-20)

- **Phase:** `Init`
- **Tests:** `0/9` v2.1.2 tests written; `135/135` baseline workspace tests passing on `ce002a19e`.
- **Implementation:** Spec and backlog created (`docs/v212/backlog.md`, `docs/v212/a01-diag-dedup-cfg-executable-specs.md`).
- **Focus:** Start Cycle 1 (`REQ-RUST-258.1` — `diag` hidden-inactive disclosure).
- **Next steps:**
  1. Write failing test `test_diag_discloses_hidden_inactive_count_and_note` in `crates/parseltongue-v2-rustc-adapter/tests/v212_diag_dedup_cfg.rs` (STUB -> RED).
  2. Witness RED failure for expected reason (`hidden_inactive_count` missing).
  3. Implement minimal fix in `execute_diagnostics_query` and CLI quiet check (GREEN).
- **Notes:** Follow strict STUB -> RED -> GREEN -> REFACTOR per requirement; no production edit before witnessing RED.
- **Metrics:** Baseline GLM-4.7 score on `hex` = `6/10` (`167.6s`, 23 tool calls).

---

## Checkpoint 2 — Cycle 1 (`REQ-RUST-258.1`) RED -> GREEN (2026-12-20)

- **Phase:** `Green`
- **Tests:** `1/1` passing (`test_diag_discloses_hidden_inactive_count_and_note`).
  - Witnessed RED: `assertion left == right failed: left: None, right: Some(false)` on `res["include_inactive"]`.
  - Witnessed GREEN: `1 passed; 0 failed` (`0.42s`).
- **Implementation:**
  - `crates/parseltongue-v2-rustc-adapter/src/readonly_sql_runner.rs`: `execute_diagnostics_query` now computes `hidden_inactive_count` before filtering, emits `include_inactive` + `hidden_inactive_count`, and adds actionable `note` when `hidden_inactive_count > 0`.
  - `crates/parseltongue-cli-dispatcher-binary/src/main.rs`: `focused_response_is_empty` treats `diag` with `hidden_inactive_count > 0` (and `cfg` with `file_active == false`) as non-empty so boilerplate hints stay quiet unless `--hints` is passed.
- **Focus:** Start Cycle 2 (`REQ-RUST-259.1` — cross-shard & disambiguator dedup).
- **Next steps:**
  1. Add L1 stub `strip_crate_disambiguator` and 3 Cycle 2 tests in `v212_diag_dedup_cfg.rs` (STUB -> RED).
  2. Witness RED on all 3 tests.
  3. Implement L1 `strip_crate_disambiguator` + `normalize_mir_target_for_grouping` update + L2 cross-shard dedup in `collect_call_bucket`, `collect_hazard_rows`, `aggregate_hazard_rows` (GREEN).
- **Notes:** No regressions; `diag` with `--include-inactive` keeps `hidden_inactive_count: 0` and omits `note`.
- **Metrics:** `1/9` v2.1.2 tests green.

---

## Checkpoint 3 — Cycle 2 (`REQ-RUST-259.1`) RED -> GREEN (2026-12-20)

- **Phase:** `Green`
- **Tests:** `4/4` passing in `v212_diag_dedup_cfg.rs` (`test_diag_discloses_hidden_inactive_count_and_note`, `test_strip_crate_disambiguator_preserves_arrays_and_impls`, `test_callers_and_callees_dedup_across_build_shards`, `test_hazards_dedup_across_shards_and_disambiguators`).
  - Witnessed RED: all 3 new Cycle 2 tests failed for exact expected reasons (`hex[fc23]::decode` unstripped, 2 duplicate shard rows on callers/callees, 2 duplicate hazard groups/rows across shards).
  - Witnessed GREEN: `4 passed; 0 failed` (`0.91s`).
- **Implementation:**
  - `crates/parseltongue-core-row-types/src/v2-graph-row-records.rs`: added `strip_crate_disambiguator` and wired it into `normalize_mir_target_for_grouping`.
  - `crates/parseltongue-v2-rustc-adapter/src/readonly_sql_runner.rs`: added `build_configs` to `ScopedEdgeRow`, merged cross-shard duplicates in `collect_call_bucket` when `!opts.full`, and deduplicated MIR hazard sites across shards/disambiguators in `collect_hazard_rows` + `aggregate_hazard_rows`.
- **Focus:** Start Cycle 3 (`REQ-RUST-260.1` — `#[cfg]` feature-gate metadata + `file_active` + `cfg --feature <F>`).
- **Next steps:**
  1. Add L1 stubs (`CfgFeatureSite`, `extract_cfg_feature_gates`, `scan_source_for_feature_cfgs`) + `V2QueryOptions.feature_filter` and write 3 Cycle 3 tests in `v212_diag_dedup_cfg.rs` (STUB -> RED).
  2. Witness RED on all 3 tests.
  3. Implement L1 parser, L2 `impls`/`defs`/`cfg` wiring, and L3 CLI `cfg --feature <F>` + CLI E2E tests (GREEN).
- **Notes:** `--full` preserves raw per-shard rows so full-fidelity inspection is never lost.
- **Metrics:** `4/9` v2.1.2 tests green.

---

## Checkpoint 4 — Cycle 3 (`REQ-RUST-260.1`) RED -> GREEN (2026-12-20)

- **Phase:** `Green`
- **Tests:** `10/10` v2.1.2 tests passing (`8/8` in `v212_diag_dedup_cfg.rs` + `2/2` in `v212_cli_e2e.rs`).
  - Witnessed RED: all 4 Cycle 3 adapter tests failed for exact expected reasons (`extract_cfg_feature_gates` empty, `feature_gates` Null, `file_active` None, `feature` None).
  - Witnessed GREEN: `8 passed; 0 failed` (`0.91s`) and `2 passed; 0 failed` (`0.57s`).
- **Implementation:**
  - `crates/parseltongue-core-row-types/src/v2-graph-row-records.rs`: implemented `parse_cfg_feature_atoms`, `extract_cfg_feature_gates`, and `scan_source_for_feature_cfgs` (pure L1, panic-free, respects `not(...)` nesting and multi-line attributes).
  - `crates/parseltongue-v2-rustc-adapter/src/readonly_sql_runner.rs`: attached `feature_gates` to `impls` and `defs` (per-query file cache), emitted `file_active` + `file_inactive_reason` in `cfg`, and added `cfg --feature <F>` workspace scan.
  - `crates/parseltongue-cli-dispatcher-binary/src/main.rs`: added `--feature` flag to `cfg` (optional positional when `--feature` is passed) and updated empty-response detection for `feature_sites`.
  - `Cargo.toml`: bumped workspace version to `2.1.2`.
- **Focus:** Run full workspace quality gates (`fmt`, `clippy -D warnings`, full `cargo test --workspace`, release build), push to `origin/main`, and re-test with Z.ai GLM-4.7 on `hex`.
- **Next steps:**
  1. Run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --all-targets -- --test-threads=2`, and `cargo build --release -p parseltongue-cli-dispatcher-binary`.
  2. Commit and push v2.1.2 to `origin/main`.
  3. Re-index `hex` and run Z.ai GLM-4.7 (`zai_review_v210.py` updated with `cfg --feature`), then close journal with verified before/after evidence.
- **Notes:** None.
- **Metrics:** `10/10` v2.1.2 tests green.

---

## Checkpoint 5 — Verify, Live Smoke Check Fixes, and Close (2026-12-20)

- **Phase:** `Closed (Verified)`
- **Tests:** `145/145` workspace tests passing (`0 failed`):
  - `parseltongue-core-row-types`: all unit tests passing
  - `parseltongue-v2-rustc-adapter`: `104/104` passing (including `10/10` in `v212_diag_dedup_cfg.rs`, adding 2 regression tests caught by live smoke-testing `hex`: distinct macro array count preservation + Cargo.toml transitive default feature resolution)
  - `parseltongue-cli-dispatcher-binary`: `41/41` passing (including `2/2` in `v212_cli_e2e.rs`)
- **Quality Gates:**
  - `cargo fmt --all -- --check`: PASS
  - `cargo clippy --workspace --all-targets -- -D warnings`: PASS
  - `cargo test --workspace --all-targets -- --test-threads=2`: PASS (`145/145`)
  - `cargo build --release -p parseltongue-cli-dispatcher-binary`: PASS (`11.64s`)
- **Live Verification on `hex`:**
  - `diag`: `243 B`, `hidden_inactive_count: 8`, `include_inactive: false`, actionable `note`, zero boilerplate.
  - `callees encode_to_slice`: `22 -> 12` deduplicated sites with `build_configs: ["default:hex:lib", "default:hex:lib-test"]`.
  - `hazards src/lib.rs --kind try`: `totals: { groups: 5, rows: 163 }` (line 199: 2, line 213: exact `count: 159`, line 323: 2).
  - `impls FromHex`: `feature_gates: ["alloc"]` attached to `impl FromHex for Vec<u8>`.
  - `cfg src/serde.rs`: `492 B`, `file_active: false`, `file_inactive_reason` citing `src/lib.rs:50`.
  - `cfg --feature alloc`: `enabled: true`, `total: 27`; `cfg --feature serde`: `enabled: false`, `total: 4`.
- **Z.ai GLM-4.7 Re-Evaluation (`runs/glm47-v212/review.md`):**
  - All 3 v2.1.2 fixes confirmed working in live agent trace (`pt_diag` immediately led agent to `--include-inactive`, zero duplicate shard rows in `callers`/`callees`, `feature_gates` on `FromHex`, `file_active: false` on `src/serde.rs`).
  - Deeper 36-call exploration surfaced next-version (v2.1.3) candidates: `pt_hazards <fn>` following 1-hop trait-method callees (`decode -> FromHex::from_hex`) and showing active `#[cfg]` gates on per-file `pt_cfg <FILE>`.
- **Notes:** Workstream closed cleanly.

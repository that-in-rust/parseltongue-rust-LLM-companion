# TDD Progress Journal — v2.1.7 Four-Word CLI, CBM Bridge & Surfaced MIR Hazards

## TDD Session State: 2026-12-30

- **Phase:** SPEC / STUB
- **Spec:** `docs/v217/a01-v217-four-word-cli-and-cbm-executable-specs.md`
- **Branch:** current working branch (`devin/*-v217-four-word-cli`)
- **Active focus:** Write failing tests (RED) for REQ-RUST-280.1, then implement GREEN + REFACTOR in idiomatic functional Rust.
- **Next steps:**
  1. RED -> GREEN -> REFACTOR for REQ-RUST-280.1 (`lock_guards_released` + `hazard_summary`)
  2. RED -> GREEN -> REFACTOR for REQ-RUST-281.1 (CBM bridge + wide-map commands)
  3. RED -> GREEN -> REFACTOR for REQ-RUST-282.1 (20 four-word commands, remove short aliases, bump 2.1.7)
  4. Migrate existing CLI E2E tests, SOP, skill, README, `docs/v217/journal01.md`
  5. Full workspace quality gates + live verification on `shop` and `mini-redis`

## 2026-12-30 REQ-RUST-280.1 GREEN
- **RED:** `v217_guard_release_and_summary` failed with `lock_guards_released bucket must be present`.
- **GREEN:** Added `lock_guards_released` bucket in `HAZARD_BUCKETS`, mapped `negative_guard_released_before_call`, included it in `all` and `--kind guard`, added pure functional `build_hazard_summary_lines`, wired into `execute_symbol_hazards` and `execute_unified_symbol_inspect_with_options`, and added `read_snapshot_cbm_project_name`.
- **Witnessed pass:** `cargo test -p parseltongue-v2-rustc-adapter --test v217_guard_release_and_summary` (1 passed, 0 failed).

---

## 2026-12-30 — REQ-RUST-281.1 & REQ-RUST-282.1 GREEN

### Phase
GREEN (all three new v2.1.7 requirements passing; next: migrate legacy CLI E2E tests + docs)

### Witnessed GREEN
- `cargo test -p parseltongue-cli-dispatcher-binary --bin parseltongue` -> 11 passed (including 3 `cbm_bridge` unit tests)
- `cargo test -p parseltongue-cli-dispatcher-binary --test v217_four_word_cli_and_cbm_e2e` -> 2 passed:
  - `req_rust_282_1_version_help_and_rejected_legacy_commands`
  - `req_rust_281_1_cbm_bridge_and_end_to_end_four_word_flow`

### Next Steps
1. Migrate existing CLI E2E tests in `crates/parseltongue-cli-dispatcher-binary/tests/` to four-word commands.
2. Update `docs/parseltongue-sop/SOP.md`, `.agents/skills/parseltongue-rust-navigation/SKILL.md`, `README.md`, and `docs/v217/journal01.md`.
3. Run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace`.
4. Verify live on `~/work/shop` and mini-redis (`~/work/mr`).

---

## 2026-12-30 — VERIFY (All Gates + Live Verification Passed)

### Phase
VERIFY — Complete

### Quality Gates
- `cargo fmt --all -- --check` -> PASS (0 diffs)
- `cargo clippy --workspace --all-targets -- -D warnings` -> PASS (0 warnings, 0 errors)
- `cargo test -p parseltongue-cli-dispatcher-binary` -> PASS (all unit + 13 E2E suites green, including `v217_four_word_cli_and_cbm_e2e`)
- `cargo test -p parseltongue-core-row-types -p parseltongue-table-store-traits -p parseltongue-v2-rustc-adapter` -> PASS (all 18 adapter test suites green, including `v217_guard_release_and_summary`)
- Live verification on `~/work/shop` and mini-redis (`~/work/mr`) -> PASS

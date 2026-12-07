# LOG — CLI query phase progress (`docs/query-cli/`)

Tracks the query-CLI PRD phase end-to-end using the `tdd-workflow-for-rust-stub-red-green-refactor`
workflow (STUB → RED → GREEN → REFACTOR) with a checkpoint after each phase.

## Current state (2026-12-04)

- **Parts 1–5 (COMPLETE):** all 3 CLI commands and all 29 PRD checks (V-01..V-29) plus the external-repo E2E test (`test-fixtures/test-repos/heck`) are built and passing (**43/43** `parseltongue-graph-query-commands` tests, **64/64** producer itoa acceptance tests, V-28 release timings 0.05–0.09 s / ≤46.8 MiB RSS).
- **Workspace note:** workspace `cargo test` remains NOT PASS solely because `test_lang_items_in_sysroot` is skipped per `AGENTS.md`.

## Checkpoints

### Checkpoint 0 — SPEC Part 5 & frozen schema (2026-12-04)
- **Current TDD phase:** SPEC (pre-STUB)
- **Artifacts written:**
  - `docs/query-cli/SPEC-itoa-graph-query-commands/schema-v1-query-responses.json`
  - `docs/query-cli/SPEC-itoa-graph-query-commands/part-5-oracle-schema-and-new-repo-e2e.md`
  - `docs/query-cli/SPEC-itoa-graph-query-commands/README.md` (added Part 5)
- **Tests written and status:** 0 new tests yet (40/40 existing tests passing from Parts 1–4).
- **Decisions & rationale:**
  - Validate V-24 against a real frozen JSON Schema Draft 2020-12 file using a pure-Rust validator in tests (no new external crate dependencies in `Cargo.toml`).
  - Map DuckDB node keys to oracle-1 labels using the exact `derive_expected_graph_label` rule from `test_itoa_declarations_graph_equality`.
- **Next steps:** set up `test-fixtures/` + `.gitignore` + shallow-clone first test repo, then enter **Phase 1: STUB**.
- **Blockers:** none.

### Checkpoint 1 — Phase 1: STUB (2026-12-04)
- **Current TDD phase:** STUB (complete)
- **Artifacts written:**
  - `crates/parseltongue-graph-query-commands/tests/itoa-oracle-schema-acceptance-checks.rs`
  - `crates/parseltongue-graph-query-commands/tests/external-repo-pipeline-journey-checks.rs`
- **Tests written and status:**
  - `test_verify_oracle_calls_closure` — pending (`todo!()`)
  - `test_validate_schema_responses_v1` — pending (`todo!()`)
  - `test_index_query_external_repo` — pending (`todo!()`)
- **Gate:** `cargo fmt --all -- --check` and `cargo check --release -p parseltongue-graph-query-commands --tests` pass (0.64 s).
- **Next steps:** **Phase 2: RED** — write full failing assertions for all 3 tests and confirm 3/3 fail.
- **Blockers:** none.

### Checkpoint 2 — Phase 2: RED (2026-12-04)
- **Current TDD phase:** RED (complete — 3/3 failing as required)
- **Tests written and status:**
  - `test_index_query_external_repo` — **FAIL** (`todo!()` in `build_external_repo_dataset`, 0.00 s)
  - `test_validate_schema_responses_v1` — **FAIL** (`todo!()` in `validate_json_against_schema`)
  - `test_verify_oracle_calls_closure` — **FAIL** (`todo!()` in `load_oracle_calls_adjacency`, 30.64 s combined)
- **Commands:**
  - `cargo test --release -p parseltongue-graph-query-commands --test external-repo-pipeline-journey-checks -- --test-threads=1` (0 passed, 1 failed)
  - `cargo test --release -p parseltongue-graph-query-commands --test itoa-oracle-schema-acceptance-checks -- --test-threads=1` (0 passed, 2 failed)
- **Next steps:** **Phase 3: GREEN** — implement oracle-1 loader/BFS closure, pure-Rust JSON Schema Draft 2020-12 validator, and external-repo pipeline runner.
- **Blockers:** none.

### Checkpoint 3 — Phase 3: GREEN (2026-12-04)
- **Current TDD phase:** GREEN (complete — 3/3 new tests passing)
- **Tests written and status:**
  - `test_verify_oracle_calls_closure` (V-19) — **PASS** (173/173 itoa entities match oracle 1 for callees, hop-1 callers, and hop-10 BFS closure)
  - `test_validate_schema_responses_v1` (V-24) — **PASS** (search, callees, callers, and exit-3 error documents validate against frozen `schema-v1-query-responses.json`; mutated doc rejected; 34.19 s combined)
  - `test_index_query_external_repo` (REQ-RUST-503.0) — **PASS** (9.63 s end-to-end on shallow-cloned `withoutboats/heck` at `252c1906`, 9 files / 866 LOC, zero `itoa::` keys)
- **Decisions & rationale:**
  - Added `exclude = ["test-fixtures"]` to root `Cargo.toml` so Cargo isolates shallow-cloned repos under `test-fixtures/test-repos/` from the workspace.
  - Library crates on GitHub omit `Cargo.lock`; `cargo generate-lockfile` satisfies `parseltongue-crate-graph-loader` without modifying production code.
- **Next steps:** **Phase 4: REFACTOR** — remove unused attributes/helpers, run full crate + itoa acceptance gates + V-28 timings, write CLI SOP, update stale PRD/ReadMe headers, re-index `codebase-memory`.
- **Blockers:** none.

### Checkpoint 4 — Phase 4: REFACTOR + VERIFY (2026-12-04)
- **Current TDD phase:** REFACTOR (complete — PRD phase closed)
- **Changes:** removed temporary `dead_code, unused_variables` allow attributes in `itoa-oracle-schema-acceptance-checks.rs`, added `docs/query-cli/SOP-itoa-graph-query-commands.md`, updated `docs/query-cli/ReadMe.md`, `PRD-itoa-graph-query-commands.md`, `SPEC/README.md`, and `SPEC/part-5`.
- **Gates:**
  - `cargo fmt --all -- --check`: **PASS**
  - `cargo clippy --release -p parseltongue-graph-query-commands --all-targets --all-features -- -D warnings`: **PASS** (0 warnings, 0.16 s)
  - `cargo test --release -p parseltongue-graph-query-commands --all-targets --all-features -- --test-threads=1`: **PASS (43/43, 139.90 s, 437,188 KiB)**
  - `cargo test --release -p parseltongue-cli-dispatcher-binary --test itoa-source-acceptance-tests -- --test-threads=1`: **PASS (64/64)**
  - V-28 release timings: 0.05–0.09 s wall, 45,844–46,812 KiB RSS (well under 2.00 s kill limit)
  - Workspace `cargo test`: **NOT PASS** (`test_lang_items_in_sysroot` skipped per `AGENTS.md`)
- **Next steps:** run the remaining 4 planned <5,000 LOC Rust repos in `test-fixtures/README.md` (`cfg-if`, `fnv`, `scopeguard`, `hex`).
- **Blockers:** none.

### Checkpoint 5 — All 5 external <5,000 LOC Rust repos verified (2026-12-04)
- **Changes:** shallow-cloned `cfg-if` (`14432a28`), `fnv` (`4e55052a`), `scopeguard` (`bb988222`), and `hex` (`e25a8701`) into gitignored `test-fixtures/test-repos/` (with `cargo generate-lockfile` + `cargo fetch`), added `test_index_query_four_fixtures` in `external-repo-pipeline-journey-checks.rs`, and recorded measured stored-row counts in `test-fixtures/README.md`.
- **Gate:** `cargo fmt --all -- --check`, `cargo clippy --release -p parseltongue-graph-query-commands --all-targets --all-features -- -D warnings`, and `cargo test --release -p parseltongue-graph-query-commands --test external-repo-pipeline-journey-checks -- --test-threads=1` — **PASS (2/2 tests covering all 5 repos, 18.08 s wall, 252,840 KiB peak RSS)**; total query-crate tests now **44**.
- **Measured stored rows:** `cfg-if` (3 nodes / 2 edges, 2.14 s), `fnv` (25 / 51, 2.32 s), `scopeguard` (44 / 81, 2.92 s), `hex` (71 / 480, 3.57 s), `heck` (124 / 342, 3.78 s).
- **Blockers:** none.

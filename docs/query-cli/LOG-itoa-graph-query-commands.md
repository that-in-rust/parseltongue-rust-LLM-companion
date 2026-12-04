# LOG — CLI query phase progress (`docs/query-cli/`)

Tracks the query-CLI PRD phase end-to-end using the `tdd-workflow-for-rust-stub-red-green-refactor`
workflow (STUB → RED → GREEN → REFACTOR) with a checkpoint after each phase.

## Current state (2026-12-04)

- **Parts 1–4:** built and passing (40/40 `parseltongue-graph-query-commands` tests covering V-01..V-18, V-20..V-23, V-25..V-27, partial V-28/V-29).
- **Part 5 (in progress):** V-19 (oracle 1 whole-graph diff), V-24 (frozen JSON Schema v1), CLI SOP, and end-to-end index+query test on a shallow-cloned Rust repo in gitignored `test-fixtures/test-repos/`.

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

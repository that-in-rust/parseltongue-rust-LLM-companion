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

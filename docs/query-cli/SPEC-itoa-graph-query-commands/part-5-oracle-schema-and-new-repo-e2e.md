# Part 5 — Oracle 1 diff (V-19), JSON Schema v1 (V-24), CLI SOP, and new-repo E2E test

Back to the [index](README.md).

Status on 2026-12-04: **built** (STUB `b02e9a63e` → RED `d18bc3364` → GREEN `918265170` → REFACTOR).

**Closes the last two open PRD checks (V-19 whole-graph comparison against oracle 1 and V-24 frozen JSON Schema v1 validation), adds the CLI acceptance SOP and TDD progress log in `docs/query-cli/`, and proves that the production pipeline can index and query a newly shallow-cloned Rust repository inside gitignored `test-fixtures/test-repos/`.**

## 1 — Rust work mode

Spec Mode + Delivery Mode + Reliability Mode, following `tdd-workflow-for-rust-stub-red-green-refactor` (STUB → RED → GREEN → REFACTOR) with checkpoints recorded in `docs/query-cli/LOG-itoa-graph-query-commands.md`. No changes to the graph producer or loader; all new Rust code lives in `crates/parseltongue-graph-query-commands/tests/` (and test helpers).

## 2 — Executable requirements

### REQ-RUST-501.0 — Whole-graph comparison against oracle 1 (PRD V-19)

- **WHEN** `forward-callees-query-graph`, `reverse-callers-query-graph --hops 1`, and
  `reverse-callers-query-graph --hops 10` are run across all 173 keys of the accepted itoa
  DuckDB dataset, and each node key is mapped to its oracle label by the label rule of
  `test_itoa_declarations_graph_equality`,
  **THEN**:
  1. For every entity, the multiset of `(target_label, site_range_or_origin)` from `callees`
     **SHALL** equal oracle 1 (`docs/graph-producer/itoa-target-dataset/itoa-expected-declarations-graph-edges.json`,
     `relation == "calls"`).
  2. For every entity, the set of `(caller_label, site_count)` from `callers --hops 1`
     **SHALL** equal oracle 1's incoming `calls` edges.
  3. For every entity, the set of `(caller_label, hop)` from `callers --hops 10`
     **SHALL** equal the reverse BFS closure computed directly from oracle 1's `calls` edges.

### REQ-RUST-502.0 — Frozen JSON Schema v1 validation (PRD V-24)

- **WHEN** any stdout JSON document produced by `code-entities-search-fuzzy`,
  `forward-callees-query-graph`, `reverse-callers-query-graph`, or exit-3 lookup error
  is validated against the frozen schema
  `docs/query-cli/SPEC-itoa-graph-query-commands/schema-v1-query-responses.json`,
  **THEN** every document **SHALL** validate with zero schema violations (`required`,
  `additionalProperties: false`, `type`, `const`, `enum`, `minimum`/`maximum`, `items`,
  `$ref`, `oneOf`).
- A mutated document (missing required key, extra unexpected key, wrong `schema_version`,
  or invalid gap kind) **SHALL** be rejected by the validator.

### REQ-RUST-503.0 — End-to-end index and query on a new Rust repository (`test-fixtures/test-repos/`)

- **WHEN** a new Rust repository (not itoa) is shallow-cloned into the gitignored directory
  `test-fixtures/test-repos/<repo>`,
  **THEN** running the production pipeline (`parseltongue map-workspace-full-run` with
  `--sysroot-source-scope-kind declarations`, `export-published-stage-rows` for nodes and
  edges, `parseltongue-graph-dataset-loader`, and `parseltongue-graph-query-commands`
  `search`, `callees`, `callers`) **SHALL**:
  1. succeed with exit `0` at every stage;
  2. produce a non-empty DuckDB dataset whose query outputs validate against
     `schema-v1-query-responses.json`;
  3. return real symbols and call relationships from the cloned repository, with zero
     `itoa::` keys in the dataset.
- If the gitignored repo directory is absent (e.g. fresh clone before running the clone
  commands in `test-fixtures/README.md`), the test **SHALL** surface a clear message or
  be runnable on demand without breaking offline runs.

### REQ-RUST-504.0 — CLI acceptance SOP, V-28 timings, and documentation sync

- Write `docs/query-cli/SOP-itoa-graph-query-commands.md` defining the reproducible CLI
  acceptance procedure (producer freeze check → V-01..V-29 → V-28 timing/RSS table → gates).
- Update stale "nothing is built yet" headers in `docs/query-cli/ReadMe.md` and
  `docs/query-cli/PRD-itoa-graph-query-commands.md`.
- Maintain TDD phase checkpoints (STUB → RED → GREEN → REFACTOR) in
  `docs/query-cli/LOG-itoa-graph-query-commands.md`.

## 3 — Architecture and L1/L2/L3 design

- **No production crate API changes** are required unless V-19, V-24, or the new-repo E2E run
  uncovers a real defect.
- **Test module `tests/itoa-oracle-schema-acceptance-checks.rs`:**
  - Pure-Rust JSON Schema Draft 2020-12 subset validator (L1 pure function) reading
    `schema-v1-query-responses.json`.
  - Pure-Rust oracle-1 loader and reverse-BFS closure builder (L1 pure function) reading
    `itoa-expected-declarations-graph-edges.json`.
  - Integration tests driving the compiled `parseltongue-graph-query-commands` binary on the
    accepted itoa DuckDB fixture (L3).
- **Test module `tests/external-repo-pipeline-journey-checks.rs`:**
  - Runs the full 4-step production pipeline (`map-workspace-full-run` → `export` → `loader` →
    `search`/`callees`/`callers`) against a shallow-cloned repository under
    `test-fixtures/test-repos/`.

## 4 — Verification matrix

| req_id | test_id | type | assertion |
| --- | --- | --- | --- |
| REQ-RUST-501.0 | `test_verify_oracle_calls_closure` | integration (real itoa + oracle 1) | all 173 keys match oracle 1 for callees (targets + sites), hop-1 callers, and hop-10 BFS closure |
| REQ-RUST-502.0 | `test_validate_schema_responses_v1` | integration (real itoa + schema v1) | search, callees, callers, and exit-3 error documents validate against `schema-v1-query-responses.json`; mutated docs fail |
| REQ-RUST-503.0 | `test_index_query_external_repo` | integration (real external repo) | full production pipeline indexes and queries a shallow-cloned Rust repo in `test-fixtures/test-repos/`, validates against schema v1, zero `itoa::` keys |

## 5 — Implementation plan (TDD: STUB → RED → GREEN → REFACTOR)

1. **STUB:** create `tests/itoa-oracle-schema-acceptance-checks.rs` and `tests/external-repo-pipeline-journey-checks.rs` with public/helper signatures and `todo!()` bodies; verify `cargo check --tests`. Record STUB checkpoint in `docs/query-cli/LOG-itoa-graph-query-commands.md`.
2. **RED:** write full assertions for `test_verify_oracle_calls_closure`, `test_validate_schema_responses_v1`, and `test_index_query_external_repo` (leaving validator/oracle helpers as `todo!()`); run `cargo test` and confirm 3/3 fail. Record RED checkpoint.
3. **GREEN:** implement the oracle-1 comparator, JSON Schema v1 validator, and external-repo pipeline runner with minimum clean code; run `cargo test` and confirm all pass. Record GREEN checkpoint.
4. **REFACTOR + VERIFY:** refine to idiomatic functional Rust, run `cargo fmt`, `cargo clippy -D warnings`, all query-crate tests, 64 producer itoa tests, V-28 timings, write `SOP-itoa-graph-query-commands.md`, update stale docs, re-index `codebase-memory`, and record REFACTOR checkpoint.

## 6 — Quality gate results

Measured on 2026-12-04 on `main`:

| Gate | Command | Result | Wall time | Peak RSS |
| --- | --- | --- | --- | --- |
| STUB (`b02e9a63e`) | `cargo check --release -p parseltongue-graph-query-commands --tests` | **PASS** | 0.64 s | — |
| RED (`d18bc3364`) | `cargo test --release -p parseltongue-graph-query-commands --test external-repo-pipeline-journey-checks --test itoa-oracle-schema-acceptance-checks -- --test-threads=1` | **3/3 FAIL** on `todo!()` | 30.64 s | — |
| Format | `cargo fmt --all -- --check` | **PASS** (0 diffs) | <1 s | — |
| Clippy (crate) | `cargo clippy --release -p parseltongue-graph-query-commands --all-targets --all-features -- -D warnings` | **PASS** (0 warnings) | 0.16 s | — |
| Query crate tests | `cargo test --release -p parseltongue-graph-query-commands --all-targets --all-features -- --test-threads=1` | **PASS: 43 passed**, 0 failed, 0 ignored | 139.90 s | 437,188 KiB |
| V-28 release timings | 5 release CLI queries on accepted itoa DuckDB | **PASS** (0.05–0.09 s, kill limit 2.00 s) | 0.05–0.09 s | 45,844–46,812 KiB |
| Producer itoa tests | `cargo test --release -p parseltongue-cli-dispatcher-binary --test itoa-source-acceptance-tests -- --test-threads=1` | **PASS: 64 passed**, 0 failed | — | — |
| Workspace `test` | `test_lang_items_in_sysroot` skipped per `AGENTS.md` | **NOT PASS** (open sysroot defect) | — | — |

## 7 — Open questions

- None blocking Part 5. Expanding from 1 shallow-cloned repo in `test-fixtures/test-repos/` to all 5 planned repos in `test-fixtures/README.md` is tracked as the next benchmark milestone.

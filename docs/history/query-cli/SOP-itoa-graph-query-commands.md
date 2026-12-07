# SOP — Acceptance of the three graph query commands (`docs/query-cli/`)

## The answer

**The query-CLI phase passes when one release build of `parseltongue-graph-query-commands` passes all 29 checks (V-01..V-29) of the [PRD](PRD-itoa-graph-query-commands.md) against a DuckDB file produced from the frozen pinned itoa 1.0.18 `declarations` run, plus crate gates (`fmt`, `clippy -D warnings`, all query-crate tests) and the 64 producer itoa acceptance tests.**

Status on 2026-12-04: **All 29 PRD checks are implemented and passing (43/43 `parseltongue-graph-query-commands` tests, 64/64 producer itoa acceptance tests).** Workspace `cargo test` remains **NOT PASS** solely because of the pre-existing open sysroot defect (`test_lang_items_in_sysroot` skipped per `AGENTS.md`).

## Step Q1 — Freeze & producer prerequisite

1. Verify the frozen expected graph files under `docs/graph-producer/itoa-target-dataset/` are unmodified (`test_itoa_declarations_graph_equality` verifies their SHA-256 digests).
2. Build the release binaries:
   ```bash
   cargo build --release -p parseltongue-cli-dispatcher-binary \
     -p parseltongue-graph-dataset-loader \
     -p parseltongue-graph-query-commands
   ```
3. Run the production pipeline on pinned itoa (`map-workspace-full-run --sysroot-source-scope-kind declarations` → `export-published-stage-rows` → `parseltongue-graph-dataset-loader`). Confirm `full_graph_dataset_info.run_generation_digest_value` equals `fdbe5e29678cf49d67a28613bce3d8a37445f9e2276df595d40c097c33600eda` (173 nodes, 686 edge rows). A mismatch is **BLOCKED (producer)**, not a CLI FAIL.

## Step Q2 — Run all 29 PRD checks (V-01..V-29)

```bash
cargo test --release -p parseltongue-graph-query-commands --all-targets --all-features -- --test-threads=1
```

| Test suite | Tests | PRD checks covered |
| --- | --- | --- |
| Unit tests (`--lib`) | 14 | Argument parsing, ranking, gap rules, site locations, `execute_query_request` trait seam, `--help` |
| `itoa-search-journey-checks` | 12 | V-01, V-09..V-14, V-16, V-17, V-25 (search read-only) |
| `itoa-callees-journey-checks` | 5 | V-02, V-03, V-15, V-16 |
| `itoa-callers-journey-checks` | 6 | V-04..V-08, V-15, V-16 |
| `itoa-whole-graph-property-checks` | 3 | V-18, V-20..V-23, V-25..V-27 |
| `itoa-oracle-schema-acceptance-checks` | 2 | **V-19** (173/173 vs oracle 1), **V-24** (frozen `schema-v1-query-responses.json`) |
| `external-repo-pipeline-journey-checks` | 1 | End-to-end index + query on shallow-cloned `test-fixtures/test-repos/heck` (REQ-RUST-503.0) |

## Step Q3 — Measure wall time and peak RSS (V-28)

Measured on 2026-12-04 against `/home/ubuntu/phase8-work/accept2/e2e-out/full-graph-dataset.duckdb` (release binary, kill limit 2.00 s):

| Command | Wall time | Peak RSS |
| --- | --- | --- |
| `search --query fromat` | 0.09 s | 45,948 KiB |
| `search --query write` | 0.05 s | 46,532 KiB |
| `callees --entity 'itoa::src/lib.rs::Buffer::format'` | 0.05 s | 45,844 KiB |
| `callers --entity 'itoa::src/u128_ext.rs::mulhi' --hops 3` | 0.05 s | 46,812 KiB |
| `callers --entity '[T]::get_unchecked' --hops 2` | 0.05 s | 46,560 KiB |

## Step Q4 — Repository gates (V-29)

```bash
cargo fmt --all -- --check
cargo clippy --release -p parseltongue-graph-query-commands --all-targets --all-features -- -D warnings
cargo test --release -p parseltongue-graph-query-commands --all-targets --all-features -- --test-threads=1
cargo test --release -p parseltongue-cli-dispatcher-binary --test itoa-source-acceptance-tests -- --test-threads=1
```

Re-index `codebase-memory-mcp` after every code commit (`codebase-memory-mcp cli index_repository`).

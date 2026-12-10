# Parseltongue v2.0.1: one Rust workspace, two ways to read it

A reviewer asks: **"Would this version of `alert` page someone, or just write a log?"** Codebase Memory MCP (CBM) finds both routes in the source. Parseltongue can also ask which call Rust selected for a named build. In v2 these are no longer two tools the reviewer has to index by hand: `parseltongue index` starts both paths. They still produce **two independent datasets**, not a combined graph.

This analysis is pinned to Parseltongue `7bd36a192` (v2.0.1) and CBM source `809b60f7`. The commands below were exercised with a locally built Parseltongue, CBM CLI 0.12.1 and rustc 1.90.0. The older D03 walkthrough uses v1 commands; this page describes the v2 dispatcher, not a proposed design.

## 1. The system boundary: what talks to what?

```text
Entry: parseltongue index DIR [--features live]


                 Discover Cargo targets and load saved facts
                                    |
                  +-----------------+-----------------+
                  |                                   |
                  v                                   v
          Codebase Memory MCP                    Rust collectors
          Scan repository source                 Inspect each target
                  |                                   |
                  v                                   v
          CBM's SQLite graph                     Local DuckDB snapshot
                  |                                   |
                  v                                   v
          parseltongue cbm ...                   parseltongue sql ...
          Find code and follow links             Read build-specific facts
```

**Integration is at the command level.** After target discovery, the dispatcher runs CBM's `cli index_repository --mode full` in a separate process on a worker thread. Meanwhile it processes the discovered Rust targets, then joins the worker. `parseltongue cbm` forwards arguments and the exit status; it does not translate graph queries into SQL. `sql` and `schema` read `<DIR>/.parseltongue/graph.duckdb`, not CBM's SQLite file. If Cargo discovery itself fails, `index` can return before launching CBM; `cbm` remains a separate entry point. [Dispatcher and command routing][dispatch]

**One binary does not mean one engine.** The bundled build can extract CBM and rust-analyzer executables. The resolver tries an explicit override, embedded binary, vendor cache, local install, then `PATH`. My debug build reported both companions as external. Cargo and rustc are still needed for fresh compiler evidence; they were not needed to query an existing snapshot. [Companion resolver][vendor]

## 2. Where the facts come from

```text
A. Codebase Memory: resolve a source reference

   Source and manifests --> parse syntax --> collect definitions/imports
                                                |
                                                v
   Project graph        <-- emit links   <-- resolve names across files

B. Parseltongue: inspect one Rust build target

   Cargo metadata --> choose package, lib/bin and declared features
                                   |
                                   v
                              cargo rustc
                                 /    \
                                v      v
                   Typed calls (THIR)  Control flow (MIR)
                                \      /
                                 v    v
                       Rows with a build and source span
```

**CBM is not just text search.** Its parsers identify definitions and references, and its resolver can connect calls across files using imports and type information. Its Rust manifest reader maps workspace crates and dependencies without building them. The indexer collects graph data, stages a SQLite generation and publishes it. `trace_path` selects the project store and follows links in a requested direction and depth. That's the right result for "where are the possible implementations?" [Rust manifest reader][cargo-cbm] · [Extraction and resolution][cbm-extract] · [Publication][cbm-publish] · [Trace reader][cbm-trace]

**Parseltongue delegates Rust semantics to rustc.** The collector selects library and binary targets from Cargo metadata; binaries with unmet required features are reported as skipped. It runs `cargo rustc` with the package, target and applicable features. It parses two compiler dumps and caches the pair for that target within the run. THIR is Rust's typed expression representation; MIR describes control flow. Parseltongue extracts selected facts, not the whole compiler model: calls from THIR, and relations such as `implicit_try`, `implicit_drop` and `unwind_cleanup` from MIR. Parsing diagnostic-format dumps makes compiler-version compatibility a real boundary. [Collector][collector] · [Rust compiler guide: THIR][thir] and [MIR][mir]

The four Rust crates divide the work: the **dispatcher** owns orchestration and exit status; the **adapter** runs tools, parses output and implements DuckDB storage/readback; **table-store-traits** defines the interfaces; **core-row-types** supplies shared records and build identifiers. The last two are libraries, not running services. [Workspace manifest][workspace] · [Dispatcher imports][dispatch]

## 3. What survives a failed rebuild?

```text
One requested target

   Compiler extraction succeeds --> replace that build's rows
                                    rustc_thir / rustc_mir

   Compiler extraction fails
       |
       +--> Analyzer finds calls --> write separate ra-overlay:<build> rows
       |                            ra-hir; no current MIR for this target
       |
       +--> No usable overlay    --> keep matching prior facts, if present
                                    no new compiler evidence
```

The overlay uses rust-analyzer's LSIF reference data and diagnostics. It is a workspace-level extraction reused across failing targets, with package-based filtering; it is **not** a successful compilation of each target's features. On success it writes a separate overlay partition rather than replacing the older compiler partition. [Overlay producer][overlay] · [Target-level decision][routing]

Here is what happened when I inserted an unrelated type error above `alert`, shifting its source lines by two. Both broken tests started with copies of the same healthy database:

| Index attempt | Index receipt | What a subsequent SQL query actually saw |
|---|---|---|
| Healthy `live` | Exit 0; one target compiled; Level 2 complete | `live` compiler row: `page` at line 5. |
| Broken `live`, analyzer available | Exit 0; **zero** targets compiled; one overlay; Level 2 unavailable | Old `live` compiler row still at line 5. New `ra-overlay:live:...` rows: `page` at 7 **and** `log_only` at 9. |
| Same broken `live`, analyzer forced to fail | Exit 1; zero targets compiled; one prior partition preserved | DuckDB checksum unchanged. The old line-5 row still said `rustc_thir`, **not** `prior-build`. |

**Read the index receipt as well as the row.** `rustc_thir` tells you who produced the row, not whether this attempt rebuilt the target. The all-failed path can mark a partition as prior in memory and deliberately skip writing the existing file. Conversely, CBM failure alone need not stop the Rust path: forcing the CBM executable to fail on the `one-slot` fixture yielded `cbm_indexed: false`, one successful Rust target and `rustc_mir` cleanup rows for `MutexGuard` at `src/worker.rs:11`. Neither side's success proves the other worked. [Persistence gate and exit status][outcome]

## 4. Read one answer end to end

```text
Ask about the same function: alert

Where can it lead?        --> CBM trace       --> page and log_only

What did default select?  --> DuckDB, default --> log_only at line 7
What did live select?     --> DuckDB, live    --> page at line 5

Did anyone get a page?    --> Neither index   --> Not established
```

From the [v2 pager fixture][pager], using the v2.0.1 binary on `PATH`:

```sh
parseltongue index .
parseltongue cbm trace_path --project "$PWD" --function-name alert --direction outbound --depth 1 --format json
parseltongue index . --features live
parseltongue schema .
parseltongue sql "SELECT build_config, target_short, line_start, evidence_source FROM v2_edges WHERE owner_short = 'alert' ORDER BY build_config, line_start" .
```

Both index runs reported CBM success and one compiled target. The two builds coexisted in **one** DuckDB file. `schema` and the SQL query also worked in fresh processes with Cargo, rustc and CBM off `PATH`. The `v2_edges` table carries full and short names, relation, build, source span and evidence source. `v2_build_coverage` summarizes partitions. Short names are convenient filters, not unique identifiers: for an unfamiliar repo inspect the full `owner`, file and build before attributing a row. [Read-only connection][reader] · [Table definitions][store]

## 5. What to trust, and what to improve

- **For navigation:** use CBM first. It can tell you where to look even when no compiler snapshot answers the question. Check graph coverage before drawing conclusions from a missing link.
- **For a review decision:** use the build receipt, the exact configuration and the row together. `cbm_indexed`, `targets_succeeded`, skips/failures and `level2_status` answer different questions. An exit code of zero alone is insufficient. A compiler call site is not a runtime trace or proof of what was deployed.
- **First improvement I'd make:** persist a last-attempt receipt next to the snapshot so an offline reader can distinguish "compiled this edit" from "last successful build." The broken-pager result above shows exactly why.
- **Separate durability issue:** skipping a write preserved the old bytes in the all-failed control. A *successful-path rewrite* uses a different mechanism: the writer removes the old file before creating the new one. That is not crash-atomic publication. Writing a temporary database and renaming after success would address a different risk from fallback. [Snapshot writer][store]

### How the architecture was checked

I built the pinned Parseltongue source with `cargo build --locked --bin parseltongue`. I used CBM itself to index Parseltongue's `crates/` in full mode, searched for the qualified dispatcher functions, followed one-hop calls and read the relevant code. `run_index_command` led to `run_cbm_index_step`, all three compiler collectors, the overlay, prior marking and persistence; `run_sql_command` led to the read-only runner. The six queried dispatcher/adapter implementation files had `no_recorded_issue` coverage. That is not a global completeness claim.

For CBM itself I indexed `src/pipeline`, `src/mcp` and `internal/cbm/lsp` as separate full-mode projects, **not** as a whole-repository benchmark. The graph traced `cbm_pipeline_run` to staging/publication helpers and `rust_emit_resolved_call` back to four callers, including `rust_resolve_call_expression_inner`. CBM reported partial coverage for `pipeline.c` and `mcp.c`; their extraction, publication and readback paths above were checked directly in source. The pager and `one-slot` runs are fresh checks. The project's [20-repository audit][audit] is separate published evidence, not a benchmark repeated here.

[dispatch]: https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/7bd36a192a0ec58678d50d1a8e00e4eeeb9a5908/crates/parseltongue-cli-dispatcher-binary/src/main.rs
[routing]: https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/7bd36a192a0ec58678d50d1a8e00e4eeeb9a5908/crates/parseltongue-cli-dispatcher-binary/src/main.rs#L216-L335
[outcome]: https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/7bd36a192a0ec58678d50d1a8e00e4eeeb9a5908/crates/parseltongue-cli-dispatcher-binary/src/main.rs#L337-L400
[vendor]: https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/7bd36a192a0ec58678d50d1a8e00e4eeeb9a5908/crates/parseltongue-v2-rustc-adapter/src/vendor_binary_resolver.rs#L165-L187
[collector]: https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/7bd36a192a0ec58678d50d1a8e00e4eeeb9a5908/crates/parseltongue-v2-rustc-adapter/src/rustc_thir_mir_collector.rs#L91-L154
[overlay]: https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/7bd36a192a0ec58678d50d1a8e00e4eeeb9a5908/crates/parseltongue-v2-rustc-adapter/src/rust_analyzer_overlay.rs#L266-L331
[workspace]: https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/7bd36a192a0ec58678d50d1a8e00e4eeeb9a5908/Cargo.toml
[store]: https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/7bd36a192a0ec58678d50d1a8e00e4eeeb9a5908/crates/parseltongue-v2-rustc-adapter/src/indexed_adjacency_store.rs#L209-L294
[reader]: https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/7bd36a192a0ec58678d50d1a8e00e4eeeb9a5908/crates/parseltongue-v2-rustc-adapter/src/readonly_sql_runner.rs#L66-L79
[pager]: https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/7bd36a192a0ec58678d50d1a8e00e4eeeb9a5908/docs/fixtures/pager/src/main.rs
[audit]: https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/7bd36a192a0ec58678d50d1a8e00e4eeeb9a5908/docs/journal/2026-12-09-v2.0.1-20-repo-and-mutation-audit.md
[cargo-cbm]: https://github.com/DeusData/codebase-memory-mcp/blob/809b60f7d2a05dfe37e08e0aaaecc489ea7dfb3d/internal/cbm/lsp/rust_cargo.h#L1-L14
[cbm-extract]: https://github.com/DeusData/codebase-memory-mcp/blob/809b60f7d2a05dfe37e08e0aaaecc489ea7dfb3d/src/pipeline/pipeline.c#L3006-L3087
[cbm-publish]: https://github.com/DeusData/codebase-memory-mcp/blob/809b60f7d2a05dfe37e08e0aaaecc489ea7dfb3d/src/pipeline/pipeline.c#L5185-L5350
[cbm-trace]: https://github.com/DeusData/codebase-memory-mcp/blob/809b60f7d2a05dfe37e08e0aaaecc489ea7dfb3d/src/mcp/mcp.c#L10961-L11032
[thir]: https://rustc-dev-guide.rust-lang.org/thir.html
[mir]: https://rustc-dev-guide.rust-lang.org/mir/index.html

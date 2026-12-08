# Codebase Memory Index Limits

**The full index hit the indexer's memory budget. The Mac did not report running out of RAM.** On December 4, 2026, we used Codebase Memory MCP 0.12.1 to index its own [source at `809b60f`](https://github.com/DeusData/codebase-memory-mcp/tree/809b60f7d2a05dfe37e08e0aaaecc489ea7dfb3d). The depth-one clone contained the source tree at that commit; it was the indexing run, not Git, that stopped.

| Run | Settings | Observed result |
| --- | --- | --- |
| Full | Default settings; reported budget 2,843 MiB | The indexer returned `over_memory_budget` at a reported peak resident memory of 2,908 MiB. It published no partial graph. |
| Fast | Requested `CBM_WORKERS=2` and `CBM_MEM_BUDGET_MB=4265`; `--mode fast` | The published index reported `ready`, with 71,704 nodes and 366,548 edges. It excluded directories including `docs/`, `scripts/`, `tools/`, and `vendored/`. |

The two runs changed both indexing mode and resource settings. We did **not** retry full mode at 4,265 MiB. That figure was the tool's suggested retry budget, not a measurement of how much RAM a complete index needs. See the [pinned definitions of the worker and memory settings](https://github.com/DeusData/codebase-memory-mcp/blob/809b60f7d2a05dfe37e08e0aaaecc489ea7dfb3d/README.md#L1061-L1062).

## What we can use now

**Budget change, December 4:** Saved `CBM_MEM_BUDGET_MB=4265` through the local Config API. A fresh read of `/api/config` returned override `4265`, `pendingRestart: true`; no other saved override changed. The session-managed daemon refused a normal stop while two clients (Codex and Pi) were attached. Neither client was killed. Until they disconnect and a new daemon reads the override, this is a saved setting, not a full-mode result. After restart, verify the effective setting, run `codebase-memory-mcp cli index_repository --repo-path "$PWD" --mode full` from the comparator root, and check both the job result and the published generation's coverage mode. A `ready` graph alone can still be the previous fast index.

From the root of the indexed checkout, this read-only query exercises the Rust resolver graph:

```sh
codebase-memory-mcp cli trace_path --project "$PWD" \
  --function-name rust_emit_resolved_call --direction inbound --depth 1
```

It returned four callers, including `rust_resolve_call_expression_inner`. A coverage check on [`internal/cbm/lsp/rust_lsp.c`](https://github.com/DeusData/codebase-memory-mcp/blob/809b60f7d2a05dfe37e08e0aaaecc489ea7dfb3d/internal/cbm/lsp/rust_lsp.c) reported no recorded issue. That makes the index useful for finding code to inspect. An empty result in a skipped directory would not show that a dependency is absent.

## What this changes for Parseltongue

Record **what was indexed** separately from **whether a returned link is correct**. The memory stop is not evidence that Parseltongue uses less memory or resolves Rust more accurately: we did not run both tools on this checkout under matched settings.

For correctness, keep the [actual `scopeguard` comparison](rust-graph-implementation-comparison.md): MCP found the shared constructor from all three callers; Parseltongue preserved four call sites under the destructor where MCP's method trace returned none. The next meaningful test is smaller than either index: give `Wrapper<u8>` and `Wrapper<u16>` separate `new` functions, then ask which caller is affected by changing only the `u8` body. A local MCP probe merged the two declarations; changing that body broke only the `u8` caller's behavior test. Parseltongue has **not** yet demonstrated the correct reverse query. Require its published graph to return only that caller, using [Fixture 2's exact-site comparison method](../../../test-fixtures/fixture-2/README.md), before claiming an advantage.

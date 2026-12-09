# D04 Backlog

Active backlog for `docs/d04-phase-20261209/D04-MASTER-SPEC.md`. Items here are real, tracked work that should not be forgotten, ordered by user priority.

---

## BL-01 — Live Indexing Progress Reporting (`parseltongue index`)
- **Priority:** High (next UX polish after M1/M2).
- **Goal:** Show clear, real-time indexing progress on `stderr` (never polluting machine-readable `stdout` JSON) so users and agents watching a large workspace like `tokio` (~16–48 s) always know what stage is running and how far along it is.
- **Concrete stages to display:**
  - `[1/3] Codebase Memory MCP: indexing workspace... (done: 12,612 nodes, 64,396 edges in 6.9s)`
  - `[2/3] rustc THIR+MIR: target 3/7 (tokio:lib)...` (passing `--progress` to CBM where supported, and updating per Cargo target)
  - `[3/3] DuckDB snapshot: writing .parseltongue/graph.duckdb... (done: 2.6 MB)`
- **Acceptance check:** Stdout remains valid single-JSON-line output when piped (`parseltongue index | jq .`), while stderr shows per-stage progress (suppressed with `--quiet`).

---

## BL-02 — Reduce Double `cargo rustc` Latency (`BUG-04`)
- **Priority:** Medium.
- **Goal:** Measure whether `-Zunpretty=thir-flat` and `-Zunpretty=mir` can be combined or safely parallelized across independent targets without `CARGO_TARGET_DIR` lock contention, targeting faster warm re-index on `tokio --features full` (currently 17.9 s).

---

## BL-03 — macOS Gatekeeper Signing for Extracted Embedded Binaries
- **Priority:** Medium (required before public macOS single-binary release).
- **Goal:** Verify that extracting embedded `codebase-memory-mcp` and `rust-analyzer` into `~/.cache/parseltongue/bin/<ver>/` runs cleanly on Apple Silicon macOS without Gatekeeper quarantine blocks (ad-hoc sign or Developer-ID sign).

---

## BL-04 — Optional CBM Lens UI Passthrough
- **Priority:** Low.
- **Goal:** Forward `parseltongue ui` -> bundled `codebase-memory-mcp --ui=true` so users can open CBM's local graph UI from the same single binary.

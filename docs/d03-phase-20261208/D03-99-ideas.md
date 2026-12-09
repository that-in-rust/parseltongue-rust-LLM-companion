# D03-99: Ideas — Building on Codebase Memory MCP (Without Modifying It)

**Status:** Exploration / ideas only (not shipped). Captured on branch `devin/1796805756-experiment` (from `v1.9.1`, `bd3526357`).

---

## Core Pitch Shift

Instead of positioning Parseltongue as "better than Codebase Memory MCP," position it as **building on top of Codebase Memory MCP** without modifying Codebase Memory MCP:

- **Collaborative open-source story:** Respects Codebase Memory MCP as the fast multi-language source map and adds `rustc`-proven compiler truth for Rust.
- **Better insight for coding agents:** An agent uses both systems together (or through one unified CLI/MCP surface) and gets answers neither tool gives alone.
- **License verified:** `DeusData/codebase-memory-mcp` is under the standard permissive **MIT License** (`Copyright (c) 2025 DeusData`, verified from `https://github.com/DeusData/codebase-memory-mcp/blob/main/LICENSE`). Bundling or invoking its unmodified binary is legally clean as long as we retain its MIT copyright and license notice.

```text
Coding Agent
   |
   +--> 1. Codebase Memory MCP (broad source map, all languages, semantic search)
   |         returns: candidate symbols, call paths across all #[cfg] branches
   |
   +--> 2. Parseltongue (compiler proof for one Rust build: rustc THIR/MIR + RA fallback)
             returns: which calls actually compile + hidden MIR edges (?, Drop, unwind, vtable)
```

---

## Packaging Options: Shipping Codebase Memory MCP with Parseltongue

Measured release sizes:
- `codebase-memory-mcp` v0.12.1: ~46–48 MB compressed per platform (self-contained binary with bundled Nomic embeddings, SQLite, and Tree-sitter).
- `parseltongue` v1.9.1: ~44–53 MB per platform (self-contained binary with bundled DuckDB).

### Option A — Embedded Binary Inside `parseltongue` (True Single Binary)
Pack the target-matched `codebase-memory-mcp` binary inside `parseltongue` (~95 MB total). On first use, extract once to `~/.cache/parseltongue/bin/codebase-memory-mcp-<ver>` with SHA-256 verification and invoke it as a subprocess.
- **Pros:** Zero-setup single download; works completely offline for demos.
- **Watch-outs:**
  - Include DeusData's MIT notice (`LICENSE-THIRD-PARTY` and `parseltongue --licenses`).
  - On macOS, extracting an executable at runtime can trigger Gatekeeper quarantine unless properly signed.
  - Maintain a `--cbm-bin <PATH>` override so users can bring a newer CBM binary without waiting for a Parseltongue release.

### Option B — Sidecar Release Bundle (One Archive / `brew install`)
Ship `parseltongue` and the untouched `codebase-memory-mcp` binary side by side in one `.tar.gz` / `.zip` / Homebrew formula.
- **Pros:** Same one-step install UX; avoids macOS runtime-extraction Gatekeeper friction; keeps `parseltongue` itself at ~45 MB.
- **Watch-outs:** Two files in the archive instead of one.

### Option C — Lazy Download on First Run (Pinned SHA-256)
Check `PATH` for `codebase-memory-mcp`; if absent, download the exact pinned release archive from GitHub and verify its SHA-256 into `~/.cache/parseltongue/bin/`.
- **Pros:** Smallest initial download (~45 MB).
- **Watch-outs:** Requires internet on first run (fails in air-gapped environments unless pre-fetched).

---

## Three CLI Shapes (Lightest to Tightest Integration)

### Shape 1 — Shared-Vocabulary CLI (Zero Runtime Coupling)
Accept the exact identifiers Codebase Memory MCP already returns:
- Short unambiguous symbol names (e.g. `--entity alert`, listing candidates instead of guessing when ambiguous — already noted as an unshipped improvement in `a01-p3-objective.md`).
- `file:line` locations (e.g. `src/main.rs:7`).
- Auto-discovery of the local `.duckdb` snapshot (e.g. `.parseltongue/graph.duckdb`) instead of requiring `--dataset-file-path` on every query.

Removes the current two-step `search` -> copy `::` key -> `callees` dance so an agent can hand any CBM symbol straight to Parseltongue.

### Shape 2 — Unix-Pipe Enricher (`cbm ... | parseltongue enrich`)
Codebase Memory MCP already supports CLI JSON output (`codebase-memory-mcp cli trace_path ... --format json`). Add a Parseltongue subcommand that reads CBM's JSON on stdin, checks it against a saved `.duckdb` snapshot, and classifies every edge:
- `compiled`: proven in this build by `rustc` THIR.
- `compiled_out`: present in source, excluded by `--features` / `#[cfg]` in this build (e.g. `log_only` in the `live` pager build).
- `compiler_only`: hidden MIR edges CBM cannot see (`?` `From::from`, `Drop` / held guards, unwind cleanup, `dyn` vtable unsizing).

### Shape 3 — Unified Wrapper (`parseltongue ... --with-cbm`)
Parseltongue invokes the bundled (or `PATH`) `codebase-memory-mcp cli` directly, merges the source map with its own DuckDB compiler facts, and returns one combined JSON answer with explicit provenance (`codebase-memory-mcp` vs `rustc_thir` / `rustc_mir`). Falls back cleanly to standalone mode if CBM is unavailable.

---

## Six Product Ideas Unlocked by Running Both Together

### 1. `parseltongue mcp` — Drop-In MCP Super-Server
`parseltongue mcp` spawns the bundled `codebase-memory-mcp` as a child MCP server and proxies all 17 CBM tools verbatim, while:
- Transparently enriching Rust results (`trace_path`, `search_graph`, `detect_changes`) with compiler facts from Parseltongue's DuckDB snapshot.
- Exposing Parseltongue's Rust-only compiler tools (`implicit_try`, `live_guards`, `unwind_cleanup`, `vtable_unsize`).

**Story:** Swap one MCP entry. Keep 100% of Codebase Memory MCP for every language; automatically gain `rustc`-proven truth for Rust.

### 2. Truth-Diff (`parseltongue verify` / `diff-reality`)
Compare CBM's source-level call graph against Parseltongue's `rustc` THIR/MIR graph for a chosen `--features` build and output three explicit buckets:
- **Confirmed:** in source AND compiled into this build.
- **Compiled-out:** in source, eliminated by `#[cfg]` / features in this build.
- **Compiler-hidden:** invisible in source syntax, proven by `rustc` MIR (`?`, `Drop`, unwind, vtable).

**Demo fit:** On `docs/d03-phase-20261208/pager/`, turns CBM's `alert -> {page, log_only}` into one annotated answer: `page [compiled]`, `log_only [compiled_out]`.

### 3. 3-Tier Resilience Ladder (Never an Empty Dead-End)
Every query automatically uses the highest-confidence engine available and stamps explicit provenance on every row:

```text
Tier 1: rustc THIR/MIR       --> exact compiled truth (active build)
Tier 2: rust-analyzer        --> best-effort typed overlay when rustc fails
Tier 3: codebase-memory-mcp  --> instant source map even before Cargo ever builds
```

### 4. Polyglot Workspace in One Index (`parseltongue index`)
One `parseltongue index` command runs CBM across the whole polyglot repo (TypeScript, Python, Go, C, SQL, Rust source map) AND runs `rustc` THIR/MIR on every Rust Cargo target. Agents navigate cross-language boundaries with CBM and verify Rust internals with Parseltongue.

### 5. Feature-Matrix Audit (`parseltongue matrix`)
Use CBM to locate a symbol once, then compare Parseltongue snapshots across multiple `--features` builds (`default`, `live`, `--no-default-features`) to answer: "Which feature flags actually compile this call path?"

### 6. Git-Diff Compiler Blast Radius
Use CBM's `detect_changes` to map uncommitted `git diff` hunks to changed symbols, then run Parseltongue's `impact` + `live-guards` + `unwind-cleanup` + `implicit-try` on those Rust symbols to surface hidden compiler-only regressions before commit.

---

## Open Decisions Before Prototyping

1. **Packaging:** Start with Option A (embedded single binary) or Option B (sidecar bundle)?
2. **First prototype on `devin/1796805756-experiment`:** Shape 1 + Shape 2 (`pager` Truth-Diff pipe) or Idea 1 (`parseltongue mcp` proxy)?
3. **VM testing:** Install `codebase-memory-mcp` v0.12.1 on the dev VM to verify the live pipe/proxy end-to-end against `docs/d03-phase-20261208/pager/`?

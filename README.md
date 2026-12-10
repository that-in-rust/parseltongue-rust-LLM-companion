# Parseltongue v2.0.1

**Parseltongue is the Rust compiler-grounded sidekick to [Codebase Memory MCP](https://github.com/DeusData/codebase-memory-mcp).**

Codebase Memory MCP is an outstanding multi-language agentic code graph for repository mapping, search, architecture views, and change detection. Parseltongue bundles it with `rustc` THIR/MIR extraction, `rust-analyzer` broken-code fallback, and DuckDB into **one single binary** (macOS & Linux) so Rust systems programmers and coding agents get both broad repository navigation and compiler-proven Rust semantics.

- **Who it is for:** Rust systems programmers and coding agents (Claude Code, Codex, Devin, Cursor) working on real workspaces where `#[cfg]` gates, implicit `?` conversions, held lock guards, panic unwind drops, and `dyn Trait` dispatch matter.
- **Why one binary:** Zero companion install steps — `codebase-memory-mcp`, `rust-analyzer`, and DuckDB are embedded inside `parseltongue` and unpacked atomically on first run.
- **Proven at scale (`v2.0.1`):** **20 / 20** real Rust repositories (`114,597` edges, `0` failures, `0` external macro leaks, `0` NULL byte ranges) and **6 / 6** deliberate code-breakage/deletion mutations degraded gracefully without corrupting DuckDB.

---

## Architecture: How the Sidekick Works

```text
                    Rust Systems Programmer / Coding Agent
                                      |
                        +-------------+-------------+
                        |   parseltongue (1 binary) |
                        +-------------+-------------+
                                      |
              +-----------------------+-----------------------+
              |                                               |
              v                                               v
   +---------------------+                       +-------------------------+
   |  parseltongue cbm   |                       |   parseltongue index    |
   | (Embedded CBM MCP)  |                       |  (Concurrent w/ CBM)    |
   +----------+----------+                       +------------+------------+
              |                                               |
              v                                               v
   Broad multi-language                          +-------------------------+
   repo map, search,                             |   rustc THIR + MIR      |
   architecture, AST                             |  (per Cargo target ID)  |
   candidate call graph                          +-----+--------------+----+
                                                       |              |
                                                  compiles       compile error
                                                       |              |
                                                       v              v
                                              Exact L1 + L2     Embedded rust-analyzer
                                              (calls, ?, drop,  (ra-hir + exact byte
                                               guards, vtable)   ranges + diagnostics)
                                                       |              |
                                                       +------+-------+
                                                              |
                                                              v
                                               <DIR>/.parseltongue/graph.duckdb
                                                  (prior-build preserved on
                                                   corrupted Cargo.toml)
                                                              |
                                                              v
                                               parseltongue sql "<QUERY>" [DIR]
                                               parseltongue schema [DIR]
```

---

## Where Codebase Memory MCP reaches vs. where Parseltongue reaches

### 1. Feature-gated builds (`#[cfg(feature = "...")]`)

```rust
// docs/fixtures/pager/src/main.rs
fn alert() {
    #[cfg(feature = "live")]
    page();
    #[cfg(not(feature = "live"))]
    log_only();
}
```

```text
Codebase Memory MCP (AST)       Parseltongue (rustc THIR -> DuckDB)
-------------------------       -----------------------------------
alert ──> page                  default:pager:bin:pager  =>  alert ──> log_only
      └──> log_only             live:pager:bin:pager     =>  alert ──> page
(both candidate calls)          (exact compiled-in vs compiled-out truth)
```

### 2. Implicit `?`, held lock guards, and panic unwind drops

```rust
fn update(mu: &Mutex<State>) -> Result<(), AppError> {
    let mut guard = mu.lock()?; // hidden FromResidual::from_residual + MutexGuard
    remote_io(&mut guard)?;     // guard is STILL LIVE across remote_io; unwind drops it
    Ok(())
}
```

```text
Codebase Memory MCP (AST)       Parseltongue (rustc MIR -> DuckDB)
-------------------------       ----------------------------------
update ──> lock                 implicit_try            => ? -> FromResidual::from_residual
       └──> remote_io           live_guard_at_call      => MutexGuard held across remote_io
(explicit source calls)         unwind_cleanup / drop   => exact panic vs normal drop glue
                                vtable_unsize           => exact dyn Trait coercion site
```

### 3. Mid-edit broken code & deleted files

```rust
fn handle_request(key: String) {
    let moved = key.clone();
    drop(moved);
    let _bad = moved.len(); // E0382 use-after-move: rustc cannot compile
}
```

```text
Code state                 Parseltongue behavior (never panics, never corrupts DB)
------------------------   -------------------------------------------------------
1. Clean Rust workspace    rustc THIR + MIR -> full L1 + L2 edges + exact byte ranges
2. Syntax / E0382 / E0308  rustc fails -> embedded rust-analyzer (ra-hir + byte ranges)
   / deleted fn / del file   + compiler diagnostics + level2_status = "unavailable"
3. Corrupted Cargo.toml    Explicit exit 1 -> prior clean DuckDB snapshot preserved
```

---

## The Entire CLI (4 Verbs)

```sh
parseltongue index [DIR] [--features F1,F2]   # Concurrent CBM + rustc THIR/MIR (+ RA fallback) -> <DIR>/.parseltongue/graph.duckdb
parseltongue cbm <ARGS...>                    # Verbatim passthrough to embedded Codebase Memory MCP CLI
parseltongue schema [DIR]                     # Print DuckDB tables, columns, and distinct enum values
parseltongue sql "<QUERY>" [DIR]              # Run read-only SQL against <DIR>/.parseltongue/graph.duckdb
```

Meta flags: `--help`, `--version` (truthful provenance: `embedded`, `cache:<path>`, `external:<path>`, or `missing`), `--licenses`.

### 60-Second Quickstart

```sh
parseltongue index docs/fixtures/pager
parseltongue index docs/fixtures/pager --features live

parseltongue sql \
  "SELECT build_config, owner_short, target_short, relation FROM v2_edges WHERE owner_short = 'alert'" \
  docs/fixtures/pager
```

---

## Verified v2.0.1 Field Results (20 Repositories + 6 Breakage Mutations)

Tested with the standalone single binary (`codebase-memory-mcp v0.12.1` + `rust-analyzer 2026-12-07` + DuckDB embedded) in an isolated empty `HOME` with zero external companions installed:

| Suite | Scope | Result | Compiler Edges | External Leaks / NULL Bytes |
| --- | --- | --- | ---: | ---: |
| **20 real Rust repositories** | `tokio` (`--features full`), `regex`, `ripgrep`, `serde`, `serde_json`, `hashbrown`, `bstr`, `memchr`, `flate2`, `bytes`, `anyhow`, `thiserror`, `log`, `semver`, `walkdir`, `same-file`, `ryu`, `itoa`, `one-slot`, `pager` | **20 / 20** `exit 0` (`0` failed targets, `20 / 20` CBM) | **114,597** | **0** leaks / **0** NULL bytes |
| **6 breakage / deletion mutations** | Missing `;`, borrowck `E0382`, type `E0308`, deleted fn `E0425`, deleted `src/worker.rs`, corrupted `Cargo.toml` | **6 / 6** graceful (`M1`–`M5` `ra-hir` w/ 100% byte ranges; `M6` prior DB preserved) | `100%` readable | **0** DB corruptions |

Selected large-repo highlights (warm single binary):
- **`tokio`** (`feddb7f`, `--features full`): `7 / 7` targets in **`13.5 s`** -> `19,834` edges (`345` `implicit_try`, `3,701` MIR lifecycle)
- **`ripgrep`** (`3e85c6c`): `10 / 10` targets in **`9.5 s`** -> `13,867` edges (`507` `implicit_try`, `3,224` MIR lifecycle)
- **`serde`** (`0233d41`): `3 / 3` targets in **`8.5 s`** -> `32,440` edges (`53` `implicit_try`, `24,846` MIR lifecycle)
- **`regex`** (`fde4946`): `7 / 7` targets in **`27.6 s`** -> `31,990` edges (`1,652` `implicit_try`, `5,472` MIR lifecycle)

Full evidence: [`docs/journal/2026-12-09-v2.0.1-20-repo-and-mutation-audit.md`](docs/journal/2026-12-09-v2.0.1-20-repo-and-mutation-audit.md) · [`docs/d04-phase-20261209/QUERY-REFERENCE.md`](docs/d04-phase-20261209/QUERY-REFERENCE.md)

### One SWE-bench Rust repair: did Parseltongue help?

On `burntsushi__ripgrep-2209`, a multiline replacement printed `apple` **and the next line, `banana`**, instead of just `apple`. Two fresh sessions of the same model tried the issue once. The session offered Codebase Memory used it; the session also offered Parseltongue used neither graph. **Both patches passed the benchmark regression and printed only `apple`. No extra fix from Parseltongue on this issue.**

```sh
uv run --script docs/eval01/ripgrep-smoke/replay.py
```

This regrades the [saved patches](docs/eval01/ripgrep-smoke/) with Git, Cargo and `uv`; it makes no model calls. Expected: unchanged **fail**, README-only edit **fail**, reference **pass**, both agents **pass**. One native replay, not an official Docker score or evidence about overall fix rate.

---

## Build from Source

```sh
# Dev build (uses local/PATH companions)
cargo build --release --bin parseltongue

# Self-contained single binary (embeds pinned CBM + standalone rust-analyzer)
PARSELTongue_BUNDLE_CBM_PATH=/path/to/codebase-memory-mcp \
PARSELTongue_BUNDLE_RA_PATH=/path/to/rust-analyzer \
cargo build --release --features bundle-vendor-bins --bin parseltongue
```

[D04 Master Spec](docs/d04-phase-20261209/D04-MASTER-SPEC.md) · [v2.0.1 Hardening Spec](docs/d04-phase-20261209/D04-V201-HARDENING-SPEC.md) · [SQL Query Reference](docs/d04-phase-20261209/QUERY-REFERENCE.md) · [20-Repo Audit Journal](docs/journal/2026-12-09-v2.0.1-20-repo-and-mutation-audit.md) · [Backlog](docs/d04-phase-20261209/BACKLOG.md)

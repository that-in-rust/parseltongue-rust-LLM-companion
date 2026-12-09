# Parseltongue v2.0.0

**Parseltongue is the Rust compiler-grounded sidekick to [Codebase Memory MCP](https://github.com/DeusData/codebase-memory-mcp).**

Codebase Memory MCP is an outstanding multi-language agentic code graph for repository mapping, search, architecture views, and change detection. Parseltongue bundles it with `rustc` THIR/MIR extraction, `rust-analyzer` broken-code fallback, and DuckDB into **one single binary** so coding agents and Rust systems programmers get both broad repo navigation and compiler-proven Rust semantics.

- **Who it is for:** Rust systems programmers and coding agents (Claude Code, Codex, Devin, Cursor) working on real workspaces where `#[cfg]` gates, implicit `?` conversions, held lock guards, panic unwind drops, and `dyn Trait` dispatch matter.
- **How they divide the job:** use `parseltongue cbm ...` (Codebase Memory MCP) for fast multi-language search, architecture, and source call maps; use `parseltongue sql ...` (DuckDB) for `rustc`-proven facts that cannot be seen in source text alone.
- **Works even when your code is broken:** when `rustc` cannot compile mid-edit, Parseltongue automatically falls back to embedded `rust-analyzer` (`ra-hir`), explicitly marks Level-2 MIR unavailable instead of guessing, and preserves your last good snapshot (`prior-build`) if both fail.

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

- **Codebase Memory MCP reaches here:** indexes `main.rs`, finds `alert`, `page`, and `log_only`, and maps both candidate calls visible in source syntax.
- **Parseltongue reaches here:** asks `rustc` THIR what actually compiled under each feature set and stores both builds side-by-side in DuckDB:
  - `default:pager:bin:pager` -> `alert -> log_only` (`page` is compiled out)
  - `live:pager:bin:pager` -> `alert -> page` (`log_only` is compiled out)

### 2. Implicit `?`, held lock guards, and panic unwind drops

```rust
fn update(mu: &Mutex<State>) -> Result<(), AppError> {
    let mut guard = mu.lock()?; // hidden FromResidual::from_residual + MutexGuard created
    remote_io(&mut guard)?;     // guard is STILL LIVE across remote_io; panic drops guard via unwind
    Ok(())
}
```

- **Codebase Memory MCP reaches here:** maps `update`, `lock`, and `remote_io` from the AST so an agent immediately finds the function and its explicit callers/callees.
- **Parseltongue reaches here:** proves from `rustc` MIR every compiler-generated edge invisible in source syntax:
  - `implicit_try`: exact `?` -> `FromResidual::from_residual` conversion site (`target_short = 'from_residual'`)
  - `live_guard_at_call`: proves `MutexGuard` is still live when `remote_io` executes (and `negative_guard_released_before_call` when it was dropped first)
  - `unwind_cleanup` & `implicit_drop`: exact drop glue executed on normal exit vs. panic unwind
  - `vtable_unsize`: exact `dyn Trait` coercion sites

### 3. Mid-edit broken code (syntax, type, or borrow-checker errors)

```rust
fn handle_request(key: String) {
    let moved = key.clone();
    drop(moved);
    let _bad = moved.len(); // E0382 use-after-move: rustc fails here
}
```

- **Codebase Memory MCP reaches here:** continues indexing and serving repository-wide source structure while you edit.
- **Parseltongue reaches here:** detects the `rustc` failure per target, automatically runs embedded `rust-analyzer` (`evidence_source = 'ra-hir'`), records the compiler diagnostics, marks `level2_status = 'unavailable'` transparently, and preserves any previously indexed clean snapshot (`prior-build`) without corrupting `.parseltongue/graph.duckdb`.

---

## The entire CLI (4 verbs, zero clutter)

```sh
parseltongue index [DIR] [--features F1,F2]   # Concurrent CBM + rustc THIR/MIR (+ RA fallback) -> <DIR>/.parseltongue/graph.duckdb
parseltongue cbm <ARGS...>                    # Verbatim passthrough to embedded Codebase Memory MCP CLI
parseltongue schema [DIR]                     # Print DuckDB tables, columns, and distinct enum values
parseltongue sql "<QUERY>" [DIR]              # Run read-only SQL against <DIR>/.parseltongue/graph.duckdb
```

Meta flags: `--help`, `--version` (shows exact companion provenance: `embedded`, `cache:<path>`, `external:<path>`, or `missing`), `--licenses`.

### 60-second quickstart

```sh
parseltongue index docs/fixtures/pager
parseltongue index docs/fixtures/pager --features live

parseltongue sql \
  "SELECT build_config, owner_short, target_short, relation FROM v2_edges WHERE owner_short = 'alert'" \
  docs/fixtures/pager
```

---

## Measured field results (standalone single binary)

Tested with the self-contained single binary (`codebase-memory-mcp v0.12.1` + `rust-analyzer 2026-12-07` + DuckDB embedded) in an isolated empty `HOME` with zero external companions installed:

| Repository | Targets | Wall-Clock Time | Total Edges | L1 Calls | `implicit_try` | MIR Lifecycle |
| --- | --- | --- | --- | --- | --- | --- |
| [`tokio`](https://github.com/tokio-rs/tokio) (`feddb7f`, `--features full`) | 7 / 7 (0 failed) | 37.9 s cold / **12.8 s warm** | **21,038** | 16,992 | 345 | 3,701 |
| [`ripgrep`](https://github.com/BurntSushi/ripgrep) (`3e85c6c`) | 10 / 10 (0 failed) | 28.7 s cold | **15,190** | 11,459 | 507 | 3,224 |
| [`serde`](https://github.com/serde-rs/serde) (`0233d41`) | 3 / 3 (0 failed) | 12.6 s cold | **32,078** | 7,674 | 0 | 24,404 |

See [`docs/journal/2026-12-09-v2.0.0-field-validation.md`](docs/journal/2026-12-09-v2.0.0-field-validation.md) for full per-relation breakdowns and [`docs/d04-phase-20261209/QUERY-REFERENCE.md`](docs/d04-phase-20261209/QUERY-REFERENCE.md) for CI-tested DuckDB SQL queries (including cycle-safe `WITH RECURSIVE` multi-hop callers).

## Build from source

```sh
# Lightweight dev build (uses local/PATH companions)
cargo build --release --bin parseltongue

# Self-contained single binary (embeds pinned CBM + standalone rust-analyzer)
PARSELTongue_BUNDLE_CBM_PATH=/path/to/codebase-memory-mcp \
PARSELTongue_BUNDLE_RA_PATH=/path/to/rust-analyzer \
cargo build --release --features bundle-vendor-bins --bin parseltongue
```

[D04 Executable Specification](docs/d04-phase-20261209/D04-MASTER-SPEC.md) · [SQL Query Reference](docs/d04-phase-20261209/QUERY-REFERENCE.md) · [Field Validation Journal](docs/journal/2026-12-09-v2.0.0-field-validation.md) · [Backlog](docs/d04-phase-20261209/BACKLOG.md)

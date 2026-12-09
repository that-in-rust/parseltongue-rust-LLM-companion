# Parseltongue

Use Codebase Memory MCP to find the code. Use Parseltongue to see which calls Rust compiled for one build. The two tools work independently; Parseltongue saves compiler evidence in a DuckDB file that you can query offline.

## D03: Does this build page anyone?

[Watch the 63-second narrated demo](docs/d03-phase-20261208/pager-demo.mp4) · [Run it by hand](docs/d03-phase-20261208/a01-p3-objective.md#run-the-demo-by-hand) · [Read the Rust program](docs/d03-phase-20261208/pager/src/main.rs)

One file contains both alert routes. Codebase Memory finds `page` and `log_only`. Parseltongue shows which call was compiled: the default build takes `log_only` on line 7; the `live` build takes `page` on line 5. Run each build to check: one prints `LOG ONLY`, the other `PAGE`. Neither sends a real alert.

## Broken codebases

On `main`, when a crate fails `rustc` (syntax/typo, type error `E0308`, or borrowck `E0382`), `parseltongue index` falls back to external `rust-analyzer` for Level 1 calls (`evidence_source = ra-hir`) and marks Level 2 control flow `unavailable`. Clean sibling crates in the same workspace keep their `rustc` shards. If all targets fail and no overlay edges can be recovered, `parseltongue index` exits `1` and preserves the prior DuckDB snapshot tagged `prior-build` instead of overwriting it. ([Executable spec and verification results](docs/history/d02-phase-20261207/a03-d02-broken-overlay-executable-specs.md))

## Try it

Build from `main` with `cargo build --release --bin parseltongue` (recommended for broken-codebase fallback and non-destructive snapshots) or get the earlier [v1.9.0 binary](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/releases/tag/v1.9.0). The [walkthrough](docs/d03-phase-20261208/a01-p3-objective.md) includes the architecture diagrams, exact commands, and expected output for both tools.

Check `targets_succeeded`, `targets_ra_overlay`, and `level2_status` in the index output. An empty result is not proof that no call exists (and the older `v1.9.0` release binary can overwrite a snapshot on a failed build).

[Documentation](docs/README.md) · [Earlier demos, benchmarks, and phases](docs/history/README.md)

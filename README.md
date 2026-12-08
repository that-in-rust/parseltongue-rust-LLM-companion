# Parseltongue

Use Codebase Memory MCP to find the code. Use Parseltongue to see which calls Rust compiled for one build. The two tools work independently; Parseltongue saves compiler evidence in a DuckDB file that you can query offline.

## D03: Does this build page anyone?

[Watch the 63-second narrated demo](docs/d03-phase-20261208/pager-demo.mp4) · [Run it by hand](docs/d03-phase-20261208/a01-p3-objective.md#run-the-demo-by-hand) · [Read the Rust program](docs/d03-phase-20261208/pager/src/main.rs)

One file contains both alert routes. Codebase Memory finds `page` and `log_only`. Parseltongue shows which call was compiled: the default build takes `log_only` on line 7; the `live` build takes `page` on line 5. Run each build to check: one prints `LOG ONLY`, the other `PAGE`. Neither sends a real alert.

## Try it

Get the [v1.9.0 binary](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/releases/tag/v1.9.0) or build it with `cargo build --release --bin parseltongue`. The [walkthrough](docs/d03-phase-20261208/a01-p3-objective.md) includes the architecture diagrams, exact commands, and expected output for both tools.

Index to a fresh file and check which targets succeeded. A failed build in v1.9.0 can overwrite a good snapshot even when the command exits zero. An empty result is not proof that no call exists.

[Documentation](docs/README.md) · [Earlier demos, benchmarks, and phases](docs/history/README.md)

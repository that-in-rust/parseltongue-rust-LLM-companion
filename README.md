# Parseltongue

Most code-graph tools (like Codebase Memory MCP) read the text you typed. Parseltongue asks the Rust compiler what it actually built, and saves that answer to a local DuckDB file so coding agents can query it offline.

## 60-second example: does this build page anyone?

[Watch the 63-second video](docs/d03-phase-20261208/pager-demo.mp4) · [Run it yourself](docs/d03-phase-20261208/a01-p3-objective.md#run-the-demo-by-hand) · [See the code](docs/d03-phase-20261208/pager/src/main.rs)

One file has two alert paths: `log_only` and `page`. A text-based tool sees both. Parseltongue shows which one is actually compiled into your build: the default build only compiles `log_only`; the `live` build compiles `page`.

## What if the code doesn't compile yet?

- **Code compiles:** Parseltongue saves exact compiler-proven calls and hidden control flow.
- **Code has typos or compile errors:** Parseltongue falls back to `rust-analyzer` for best-effort call lookup and clearly labels that deeper checks are unavailable until the build passes.
- **Everything fails:** Parseltongue exits with an error and keeps your last good snapshot instead of wiping it.

## Try it

Download the [v1.9.1 binary](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/releases/tag/v1.9.1) or build it with `cargo build --release --bin parseltongue`.

[Documentation](docs/README.md) · [Demos, benchmarks, and history](docs/history/README.md)

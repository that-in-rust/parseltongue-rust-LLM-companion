# Who Resolves Rust Calls?

Codebase Memory MCP borrows **Tree-sitter** to read Rust. Parseltongue borrows **rust-analyzer's parser and syntax libraries** to do that job. Both then use **their own code** to decide which definition a call points to. Neither production path asks the full rust-analyzer language server or rustc's type checker for that answer. This is why we can use rust-analyzer code without getting the same answer as an editor's Go to Definition.[1][2][3] [Our parser manifest](../../crates/parseltongue-syntax-span-extractor/Cargo.toml#L8-L15) / [our call resolver](../../crates/parseltongue-syntax-span-extractor/src/original-call-resolution-records.rs#L82-L100).

## Read down each column

```text
Which part reads the code, and which part draws the arrow?

                 Codebase Memory MCP      Parseltongue
                 -------------------      ------------
Project          Reads Cargo.toml         Cargo + rustc settings
Parser           Tree-sitter Rust         rust-analyzer syntax
                       |                          |
                       v                          v

Resolver         MCP's C code             Our Rust code
Saved graph      SQLite                   Turso; DuckDB export
```

**Codebase Memory.** The vendored `tree-sitter-rust` grammar recognizes definitions and call expressions. MCP's own C code walks that tree, tracks imports, types and methods, looks up candidates in its registry, and emits call links with a strategy and confidence. Its term **Hybrid LSP** names that code inside its binary. It models selected rust-analyzer behavior; it does **not** launch rust-analyzer or ask rustc to compile the indexed project.[1][2] Its [Cargo.toml reader](https://github.com/DeusData/codebase-memory-mcp/blob/809b60f7d2a05dfe37e08e0aaaecc489ea7dfb3d/internal/cbm/lsp/rust_cargo.h#L1-L17) reads a subset of the manifest itself, rather than running Cargo for workspace discovery.

**Parseltongue.** We link `parser` and `syntax` from a [pinned, locally patched rust-analyzer checkout](../phase-20261111/parser-source-pin-manifest.json); we don't use Tree-sitter on this path. We also [adapted rust-analyzer code for declarative macros](../../crates/parseltongue-port-macro-expander/src/macro-expansion-rule-engine.rs#L1) and use token-tree helpers and a [Rust lexer library](../../crates/parseltongue-port-macro-expander/Cargo.toml#L8-L16). A lexer reads tokens, not types. We extract items, call sites, and byte ranges; DuckDB helps work out which names are in scope; our Rust rules match those facts against types and method declarations. The publisher writes the resulting nodes and edges to Turso; the query dataset is a separate DuckDB export. None of those databases supplies Rust's method-selection rules. [Producer stages and export](../graph-producer/ARCH-itoa-full-item-graph-pipeline.md#L91-L123).

## Exactly where rustc enters

```text
Asking about the toolchain is not asking what a call means.

During indexing    cargo metadata --offline  --> packages and dependencies
                   rustc --print cfg         --> target configuration
                   rustc --print sysroot     --> toolchain location

In Fixture 2       rustc type-checks itoa    --> independent test answers
```

The production [workspace loader](../../crates/parseltongue-crate-graph-loader/src/lib.rs#L137-L170) runs those metadata commands. They do not type-check the project's function bodies. In contrast, [Fixture 2](../../../test-fixtures/fixture-2/README.md#L14-L33) deliberately type-checks a pinned build and compares eight selected sites against saved graph facts. That makes rustc a **judge of those answers**, not their production author. Importing compiler-resolved definitions into the product is a [proposal](compiler-grounded-graph-direction.md#L58-L75), not the path above.

## Why the choice matters: one click in scopeguard

```text
Click the call inside guard(). Which definition should open?

Source             ScopeGuard::with_strategy(v, dropfn)
Expected           the shared with_strategy definition

MCP                ScopeGuard + method name --> with_strategy
Parseltongue       call site + byte range   --> MissingTarget
```

Both tools recognized the call. MCP indexed the method under the base name `ScopeGuard` and found it in the registry.[2] We recorded the expression and the declaration, but [our owner rule](../../crates/parseltongue-syntax-span-extractor/src/impl-header-source-records.rs#L326-L339) did not keep a usable type identity for `ScopeGuard<T, F, S>`; [our lookup](../../crates/parseltongue-syntax-span-extractor/src/original-call-resolution-records.rs#L1346-L1375) also skipped generic implementation blocks. Switching parsers would not fix that rule. Conversely, our graph kept four locations inside the cleanup method where MCP's method trace returned none. Those are [two measured answers](rust-graph-implementation-comparison.md#L9-L27), not a ranking of parsers.

## Inspection scope

Source inspected: Parseltongue `d3ada2c`, MCP `809b60f`; installed MCP CLI `0.12.1`. A read-only query of MCP's existing fast self-index found `rust_resolve_call_expression_inner` among the callers of `rust_emit_resolved_call`; the C source confirms the registry lookup and emission.[2] `pygount 3.2.0` classified 4,271 code lines in MCP's `internal/cbm/lsp/rust_lsp.c` and 16,828 across 48 Rust files in our `crates/parseltongue-syntax-span-extractor/src` (including in-tree tests). These are deliberately different scopes used to locate implementation code, not comparable resolver sizes or accuracy measurements. This inspection did not rebuild either graph; the `scopeguard` outputs above come from the linked case study.

## Sources

[1] https://raw.githubusercontent.com/DeusData/codebase-memory-mcp/809b60f7d2a05dfe37e08e0aaaecc489ea7dfb3d/README.md
[2] https://github.com/DeusData/codebase-memory-mcp/blob/809b60f7d2a05dfe37e08e0aaaecc489ea7dfb3d/internal/cbm/lsp/rust_lsp.c
[3] https://rust-analyzer.github.io/book/contributing/architecture.html

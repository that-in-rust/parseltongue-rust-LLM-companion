# Rust Book navigation probes

This standalone, dependency-free library supplies the source for [A02 items 13–17](../../a02-differentiation-points.md). It is not a Parseltongue implementation or an accuracy score. The baseline was rustc/rust-analyzer 1.90.0 on `aarch64-apple-darwin`, Rust 2021, and Codebase Memory MCP 0.12.1. The `changed` feature combines four body mutations, each in a separate method with disjoint assertions; it is not a performance benchmark.

From this directory:

```sh
cargo test --locked --offline
cargo test --locked --offline --features changed
cargo check --locked --offline --features new_variant       # expected E0004: strict lacks Flush
cargo check --locked --offline --features require_whole_send # expected E0277: whole Work contains Rc
cargo rustc --locked --offline --lib -- --emit=mir
```

Both positive configurations pass five tests. In the generated MIR, inspect each *caller body* rather than searching for a definition anywhere in the file:

| Body | Required result | Control |
|---|---|---|
| `page_checksum` | `<Page as Deref>::deref` before `checksum` | `raw_checksum` calls `checksum` without `Page::deref` |
| `read_slot`, `write_slot` | read selects `Index::index`, write selects `IndexMut::index_mut` | `write_array` has no `Slots` method call |
| `drain_ring` | `<Ring as IntoIterator>::into_iter` and `<Cursor as Iterator>::next` | `drain_bytes` does not call `Cursor::next` |
| `default_budget`, `fast_budget` | inherited vs overridden body | MCP already distinguished the two |
| `combine`, `combine_builtin` | wrapper calls `Count::add`, built-in does not | MCP already distinguished the two |

For `new_variant`, fixing just the `strict` arm in a scratch copy lets `fallback(Op::Flush)` run and return 0 without an edit: distinguish a build break from a silent fallback. For `require_whole_send`, do not infer that `field_job` fails because its enclosing struct contains `Rc`; the default build compiles its `Send` requirement.

To replay the graph comparison, index the fixture itself, not its parent checkout. Use the exact qualified name from the search; a simple-name match is not enough.

```sh
codebase-memory-mcp cli index_repository --repo-path "$PWD" --mode full
codebase-memory-mcp cli search_graph --project "$PWD" --name-pattern '^(index|index_mut|deref|into_iter|next|add|budget)$' --format json
# Replace QN with the exact method name returned above; repeat for each method.
codebase-memory-mcp cli trace_path --project "$PWD" --function-name "$QN" --direction inbound --depth 1 --format json
codebase-memory-mcp cli query_graph --project "$PWD" --query "MATCH (a)-[r]->(b) WHERE b.qualified_name = '$QN' RETURN a.qualified_name,type(r),b.qualified_name" --format json
codebase-memory-mcp cli check_index_coverage --project "$PWD" --paths '["src/lib.rs","Cargo.toml"]' --scopes '["src"]' --format json
```

Also run outbound from the candidate caller and check the two cases MCP resolved correctly. Coverage is best-effort. A function type-use edge is not a compiler-selected method edge. Compare exact owners and spans, not total graph counts, which may vary with the fixture's location and incidental files.

**Public-crate reproduction:** check out `tokio-rs/bytes` at `19d1427c971f6b619356966163459e43f797de2f`, build the default library with `cargo rustc --lib -- --emit=mir`, and index that checkout in full mode. Inspect the `BytesMut` clone body from `src/bytes_mut.rs:1345–1348` (contains a `Deref::deref` call) and its `AsRef<[u8]>` body from lines 1231–1235 (calls `BytesMut::as_slice` directly). Trace inbound from the exact `BytesMut.deref` node. The expected product answer must include the former without including the latter as a direct caller. This is not a claim that clone is the only user in the crate.

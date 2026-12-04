# Why Parseltongue missed `ScopeGuard::with_strategy`

**Parseltongue parsed the Rust correctly. Its resolver supports only non-generic inherent `impl` blocks on this lookup path.** The stored records contain the `ScopeGuard` type, the function `with_strategy`, and all three call expressions. The step that failed was connecting the function to its owning type.

## The code

```rust
impl<T, F, S> ScopeGuard<T, F, S>
where
    F: FnOnce(T),
    S: Strategy,
{
    pub fn with_strategy(v: T, dropfn: F) -> ScopeGuard<T, F, S> { /* … */ }
}

pub fn guard<T, F>(v: T, dropfn: F) -> ScopeGuard<T, F, Always>
where
    F: FnOnce(T),
{
    ScopeGuard::with_strategy(v, dropfn)
}
```

`guard_on_success` and `guard_on_unwind` make the same call. [Declaration](https://github.com/bluss/scopeguard/blob/bb988222848d39b0b9037b29da3a3a1eb05ebf4b/src/lib.rs#L315-L332) · [Constructors](https://github.com/bluss/scopeguard/blob/bb988222848d39b0b9037b29da3a3a1eb05ebf4b/src/lib.rs#L372-L392)

## What each resolver does

| Step | Codebase Memory MCP | Parseltongue |
|---|---|---|
| Index the impl | Under the base type name `ScopeGuard`. | As an impl record listing `with_strategy` as a member. Because `ScopeGuard<T, F, S>` has generic arguments, the self type is marked `trait_solver_needed` and its type identity is stored as null. |
| Resolve `ScopeGuard::with_strategy` | Looks up the type and member together and finds the declaration. | Requires the impl's type identity to equal the identity of `ScopeGuard` at the call site. The null identity fails that test. The lookup also skips generic impls explicitly. |
| Result | Edge to `with_strategy`, strategy `lsp_ufcs`, confidence 0.93. | `MissingTarget`, producer detail `member_lookup_unproven`. |

[Codebase Memory impl indexing](https://github.com/DeusData/codebase-memory-mcp/blob/809b60f7d2a05dfe37e08e0aaaecc489ea7dfb3d/internal/cbm/lsp/rust_lsp.c#L309-L325) · [Codebase Memory member lookup](https://github.com/DeusData/codebase-memory-mcp/blob/809b60f7d2a05dfe37e08e0aaaecc489ea7dfb3d/internal/cbm/lsp/rust_lsp.c#L4522-L4536) · [Parseltongue impl-header rule](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/cea98cedce51959e158eddab700fae5c3aaf8332/crates/parseltongue-syntax-span-extractor/src/impl-header-source-records.rs#L326-L339) · [Parseltongue member lookup](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/cea98cedce51959e158eddab700fae5c3aaf8332/crates/parseltongue-syntax-span-extractor/src/original-call-resolution-records.rs#L1346-L1377) · [Original spec](../graph-producer/SPEC-itoa-full-item-graph/part-2-first-call-default-new.md)

## The design error

**The resolver makes an all-or-nothing decision too early.** Two questions are involved.

1. Which declaration is named here? The answer is "the function `with_strategy` declared on the `ScopeGuard` type." The source establishes this before `T`, `F` and `S` are known.
2. Which concrete code will run for a particular caller? This can need the caller's types.

Parseltongue demanded the second answer before giving the first. Once the generic arguments made the second question hard, the candidate from the first question was dropped from the lookup.

Using rust-analyzer's `parser` and `syntax` crates supplies the syntax needed to keep both facts. Those crates do not include rust-analyzer's type inference or trait solver, so the reasoning has to come from Parseltongue's own resolver or from the compiler.

## The change

1. Store the base type's resolved identity alongside the generic arguments and bounds.
2. Use the base identity to collect candidate member declarations.
3. Check which candidate impl applies to the call.
4. Link when one candidate remains. Keep a typed unresolved reason when several remain.

Two acceptance cases belong together.

- `ScopeGuard::with_strategy` from all three constructors reaches the one declaration.
- `Wrapper<u8>::new` and `Wrapper<u16>::new` declared in separate impls. The resolver selects by type when the type is known and reports ambiguity when it is unknown.

## Query speed is a separate issue

Parseltongue's query reader loads and sorts every node and edge before answering a one-symbol query. Codebase Memory can reuse an in-memory index of incoming and outgoing edges with a SQL fallback. A faster reader would still return `MissingTarget` for these three calls until the producer rule changes. No head-to-head latency has been measured. [Parseltongue reader](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/cea98cedce51959e158eddab700fae5c3aaf8332/crates/parseltongue-graph-query-commands/src/duckdb-dataset-row-reader.rs#L56-L79)

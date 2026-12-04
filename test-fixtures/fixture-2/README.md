# Fixture 2 · Ask the compiler about the same itoa

Use Fixture 2 to reproduce the compiler's call inventory and spot-check the [Fixture 1 answer key](../fixture-1/README.md). Inside `Buffer::format`, which works with any supported integer, Rust identifies the declaration `private::Sealed::write`. Give Rust a caller that passes a `u64` and it generates the `u64` implementation. Give it an `i16` and it generates the `i16` implementation.

## What the two fixtures contain

| Fixture | Input | What a passing check establishes |
| --- | --- | --- |
| [1](../fixture-1/) | The original pinned [source](../fixture-1/itoa/) and [expected graph](../fixture-1/expected-graph/), accessible through relative links | Existing graph equality tests compare Parseltongue with the original answer key. Its declarations profile has 173 nodes and 686 relationship sites including 197 call sites. |
| 2 | The same two source files from itoa 1.0.18, independently type-checked by rustc | The saved inventory reproduces all 234 `Call` expressions in this build's Typed High-Level Intermediate Representation (THIR). A second check compares eight calls from four `Buffer` methods with Fixture 1 by owner, file, byte range and target. |

The first answer key was written and source-checked by its author. Its history also records a one-off compiler check on rustc 1.99.1. It grouped 133 calls into 11 method-name groups and compared counts. Swapping the targets of two sites could leave those counts identical. [Original compiler check](../../docs/graph-producer/itoa-target-dataset/itoa-expected-core-target-freeze.json)

## Reproduce it

Use Python 3.10+ and rustc 1.100.0, commit `0ef1bc386059596dada8fb65b50425aab2ea637a`, with the Linux x86-64 target. Run from the repo root. The checker verifies both source digests. Both experiments enable private rustc diagnostic flags for the child process. They use edition 2021, no features, and the library target, which has no enabled third-party dependencies.

```sh
python3 test-fixtures/fixture-2/check.py
bash test-fixtures/fixture-2/integer-instances.sh
```

The first command regenerates [the call inventory](compiler-calls.jsonl) from compiler output alone, compares it byte for byte, then reads Fixture 1 for the eight-site check. The first JSON line records the input hashes, build configuration and compiler identity. Each subsequent line records the enclosing compiler item, callee definition path, file, line and column span, expansion context number, and rustc's `from_hir_call` flag. Rows in the two pinned files also carry half-open byte ranges. The compiler's impl numbers and expansion context numbers belong to this build.

Of the 234 expressions, 203 have spans in the two itoa source files and 31 point into `core`. The graph and compiler use different counting rules. For example, the source loop on line 413 contains one explicit call to `rev()`. The compiler also records `IntoIterator::into_iter` and `Iterator::next` at those bytes, in a separate syntax context. Conversely the source graph represents tuple-struct construction as a call. Subtracting 197 from 234 would give a misleading count of missing edges. [Loop in pinned itoa](https://github.com/dtolnay/itoa/blob/af77385d0daf4d0e949e81f2588be2e44f69f086/src/lib.rs#L408-L415)

The eight-site check covers `Default::default`, `Clone::clone`, `Buffer::new` and `Buffer::format`. Seven distinct callee identities appear. The comparison uses an explicit translation between compiler definition paths and the graph's readable labels. The inventory is generated before that translation. Example at `src/lib.rs` bytes `[3322, 3355)`: Rust identifies `itoa::private::Sealed::write` for `i.write(unsafe { &mut *buf_ptr })` inside `Buffer::format`. [Pinned method](https://github.com/dtolnay/itoa/blob/af77385d0daf4d0e949e81f2588be2e44f69f086/src/lib.rs#L103-L113)

The second command compiles itoa once, then compiles two tiny callers separately. It checks that rustc emits the matching `Buffer::format` and `Sealed::write` instances in each build. The list of generated functions is build-level evidence. It does not itself contain a site-to-site call trace.

## What the compiler would have caught

On the separate pinned `scopeguard` 1.2.0 checkout, rustc 1.100.0 with its default `use_std` feature identified the *same declaration* of `with_strategy` in the bodies of `guard`, `guard_on_success`, and `guard_on_unwind` (lines 379, 392 and 429). That gives a test three specific expected answers where Parseltongue reported `MissingTarget`. Inside `drop` the compiler gave `Strategy::should_run` at line 474 and `FnOnce::call_once` at line 475. The particular strategy and closure depend on who created the guard. [Constructor declaration](https://github.com/bluss/scopeguard/blob/bb988222848d39b0b9037b29da3a3a1eb05ebf4b/src/lib.rs#L315-L332) · [Destructor](https://github.com/bluss/scopeguard/blob/bb988222848d39b0b9037b29da3a3a1eb05ebf4b/src/lib.rs#L465-L477)

## How to evolve the graph

1. **Freeze compiler evidence for one build at a time.** Record source, toolchain, target, features and dependencies. Use the compiler's resolved declaration for a typed call. Keep a concrete implementation as a separate fact tied to a caller and build when it can be established. An indirect call may still depend on runtime data.
2. **Extend the comparison one construct at a time.** Start with ordinary calls, then macro expansions and implicit calls. Join on enclosing item, source span, expansion provenance and declaration. Report disagreements and unmapped cases explicitly. A shared span alone can name three operations in one loop. Keep syntax relationships such as containment in the source graph.
3. **Add the missing construct as an independent test.** Use the three real `scopeguard` calls for the generic builder. Add a pair of type-specific builders with the same name and check that changing the caller's type changes the selected declaration. A compiler run on unchanged itoa can only see constructs present in that build.
4. **Publish the evidence once and query it many times.** On compilable projects, capture semantic facts in a build using a toolchain-pinned `rustc_driver` / `rustc_interface` adapter. Prefer typed compiler queries for production over parsing its unstable pretty-printer. Record per-site owners and source spans while type information is available. MIR helps with branches, calls and drops. Concrete instantiations require the relevant caller. On incomplete workspaces, syntax extraction or rust-analyzer can still give useful partial answers with their provenance. [Compiler driver](https://rustc-dev-guide.rust-lang.org/rustc-driver/intro.html) · [THIR](https://rustc-dev-guide.rust-lang.org/thir.html) · [MIR](https://rustc-dev-guide.rust-lang.org/mir/index.html) · [Monomorphization](https://rustc-dev-guide.rust-lang.org/backend/monomorph.html)

This is a fixture experiment. The measured result is eight site-level agreements with the original graph. Broader graph agreement, production ingestion and performance still need their own tests.

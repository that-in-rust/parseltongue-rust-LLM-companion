# Building the graph from what the Rust compiler knows

**`rustc` already had the answer Parseltongue missed.** Compiling the same `scopeguard` source, it named the declaration of `ScopeGuard::with_strategy` at all three calls where Parseltongue reported `MissingTarget`. Some resolution rules should be read from the compiler and should stop being design decisions.

## What the compiler reported

### `scopeguard` 1.2.0, rustc 1.100.0, default `use_std` feature

| Site | Compiler's answer | What stays open |
|---|---|---|
| `guard`, line 379 | `ScopeGuard::with_strategy` | Nothing. One declaration. |
| `guard_on_success`, line 392 | The same declaration | Nothing. |
| `guard_on_unwind`, line 429 | The same declaration | Nothing. |
| `drop`, line 474, `S::should_run()` | `Strategy::should_run` | The concrete strategy depends on who created the guard. |
| `drop`, line 475, `dropfn(value)` | `FnOnce::call_once` | The closure body depends on who created the guard. |

The compiler reports both where the evidence leads and where it ends.

### `itoa` 1.0.18, rustc commit `0ef1bc386059596dada8fb65b50425aab2ea637a`

- The typed representation (THIR) of the pinned build contains 234 call expressions. 203 have spans in the two `itoa` source files and 31 point into `core`.
- Eight calls in `Default::default`, `Clone::clone`, `Buffer::new` and `Buffer::format` match the original frozen graph on owner, target, file and exact byte range.
- Changing an owner, a target or a byte offset, or removing a site, makes the check fail.
- For one `for` loop the compiler records the explicit `rev()` call plus the `into_iter` and `next` calls Rust inserts. Whether the graph stores inserted calls is a product choice, and the two counts cannot be subtracted to find missing edges.

### Declaration and concrete instance are separate facts

| What the agent knows | What the compiler says |
|---|---|
| It is reading `Buffer::format`, which accepts several integer types. | The call goes to the `Sealed::write` trait declaration. |
| Its caller passes a `u64`. | This build generates `Buffer::format::<u64>` and the `u64` implementation of `write`. |
| Its caller passes an `i16`. | This build generates the `i16` instances. |

## The two fixtures

| Fixture | Contents | What a pass establishes |
|---|---|---|
| [Fixture 1](../../../test-fixtures/fixture-1/README.md) | The original pinned `itoa` source and the frozen expected graph, written and source-checked by its author. | Parseltongue's output equals the original answer key. |
| [Fixture 2](../../../test-fixtures/fixture-2/README.md) | The same source type-checked by `rustc`, a saved inventory of 234 calls, an eight-site comparison, and a script compiling `u64` and `i16` callers. | The compiler reproduces the inventory and agrees with Fixture 1 on the eight sites. |

Fixture 2 parses `-Zunpretty=thir-flat` output, a diagnostic format pinned for the experiment. More compiler runs on unchanged `itoa` cannot expose the generic constructor gap, because `itoa` has no constructor of that shape.

## What was a design mistake and what was a fixture mistake

- **Design.** Parseltongue treated "which function is named here?" and "which concrete code will run?" as one question and required the second answer before giving the first. See [why-the-generic-constructor-was-missed.md](why-the-generic-constructor-was-missed.md).
- **Fixture.** The expected graph was written by an LLM for one crate and checked by counts in its only compiler comparison. See [evaluation-lessons-from-the-itoa-dataset.md](evaluation-lessons-from-the-itoa-dataset.md).

## How the compiler is organized

`rustc` is one compiler built from many internal crates in one repository. It exposes a driver, `rustc_driver` and `rustc_interface`, that lets a tool inspect a program after type checking. These interfaces change between releases, so a tool using them pins its toolchain. rust-analyzer is a separate project built for interactive editing and can answer on code that does not yet compile. [Compiler driver](https://rustc-dev-guide.rust-lang.org/rustc-driver/intro.html)

| Compiler stage | Use in the graph |
|---|---|
| THIR, the typed tree | Source-level calls with resolved declarations and spans. [THIR](https://rustc-dev-guide.rust-lang.org/thir.html) |
| MIR, the control-flow form | Branches, drops, and operations the compiler inserts. [MIR](https://rustc-dev-guide.rust-lang.org/mir/index.html) |
| Monomorphization | The concrete instances generated for a specific caller and build. [Monomorphization](https://rustc-dev-guide.rust-lang.org/backend/monomorph.html) |

## Proposed direction

**Use `rustc` as the authority for what a compilable Rust program means. Make Parseltongue responsible for turning those answers into fast, source-backed navigation.**

1. Capture compiler facts during indexing through a toolchain-pinned `rustc_driver` or `rustc_interface` adapter.
2. Persist each fact with source revision, toolchain, target, features and dependency configuration.
3. Record per site the enclosing item, source span, resolved declaration, expansion provenance and any uncertainty.
4. Store a concrete implementation as a separate fact tied to a caller and build.
5. Keep syntax extraction or rust-analyzer for workspaces that do not compile, labelled with their provenance.
6. Answer agent queries from the stored graph so no query triggers a recompile.

## Next acceptance tests

1. The three `scopeguard` constructor sites. Generate expected targets with `rustc`, then require the published graph and CLI to return those targets at those source sites.
2. A pair of same-name builders on `Wrapper<u8>` and `Wrapper<u16>`, checking that the caller's type changes the selected declaration.
3. The same procedure on a crate that was not used to design the resolver.

Measured so far are eight site-level agreements on `itoa` and five compiler answers on `scopeguard`. Broader agreement, production ingestion and performance are untested.

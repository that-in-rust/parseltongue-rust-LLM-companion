# Parseltongue Versus Codebase Memory

**If you have four days, build the answer to one edit: change the `u8` constructor, then ask which caller is affected.** We already know the correct answer from the compiler and a behavior test. Codebase Memory MCP merged two definitions. We have not yet shown that Parseltongue keeps them apart. For a demo using only results we have today, show the `scopeguard` cleanup audit instead.

This is the comparison from the last 40 exchanges in this thread, not a ranking of the tools. MCP means Codebase Memory MCP 0.12.1. The `scopeguard` comparison used Parseltongue at `cea98cedc` on `scopeguard` 1.2.0; the `itoa` comparison used matching 1.0.18 sources and an already published Parseltongue dataset, not a fresh run of both mappers. [Implementation and pins](rust-graph-implementation-comparison.md).

## One library, two different winners

A guard is a cleanup reminder you cannot forget on an ordinary early return. Think of Python's `finally`, except that this object carries a value, an action, and a rule for when to run the action. The library has three ways to make the reminder, but only one function that writes it down.[1]

```text
Make a guard now: where should "go to definition" land?

guard             (always)          --+
guard_on_success  (not panicking)   --+--> ScopeGuard::with_strategy
guard_on_unwind   (panicking)       --+    one shared definition

What a click returned       Codebase Memory       Parseltongue
---------------------       ---------------       ------------
Owner used for lookup       ScopeGuard            unknown
Destination                 with_strategy         MissingTarget
```

MCP got all three right. Parseltongue recorded the three calls and the definition but joined none of them. `ScopeGuard<T, F, S>` means that three things vary: the value, the cleanup action, and the policy. Rust lets one definition serve that whole family.[1][2] Our resolver dropped the family's identity when it saw the blanks, then skipped generic implementation blocks during lookup. We needed to know *where the maker is written*, not *which action a future caller will supply*. This was a missing arrow in our map, not broken Rust. [Resolver rules and source](why-the-generic-constructor-was-missed.md).

Now reverse the maintainer's job. Before changing cleanup, ask what `drop`, the method Rust runs when the guard is destroyed, must preserve.[1]

```text
When the guard is dropped: what would this edit put at risk?

ScopeGuard::drop
  |
  +-- read the saved value         ptr::read, first site
  +-- read the saved action        ptr::read, second site
  +-- ask the policy               S::should_run()   line 474
  +-- if yes, run the action       dropfn(value)     line 475
```

Parseltongue returned all four source locations under `drop`. It left the last two targets unresolved rather than naming a particular policy or callback. MCP returned zero callees **from the method**. Its database had two relevant edges attached to the file instead: one picked `Always`; the other pointed at the field that stores the callback, not the local value being called. MCP source search could still find those lines. The win here is routing a reviewer to the right sites, not identifying every implementation. The compiler can name the declarations `Strategy::should_run` and `FnOnce::call_once`; naming the actual cleanup body needs a caller. [Four exact byte ranges and replay](parseltongue-vs-codebase-memory-demo.md) / [stored MCP edges](rust-graph-implementation-comparison.md).

## Where the tools tied, and where scope mattered

**Can I make `mulhi` private without changing its caller? No.** In `itoa`, both tools found the formatter calling `div_rem_1e16`, which calls `u128_ext::mulhi` from outside that module at [src/lib.rs:463](../../test-fixtures/fixture-1/itoa/src/lib.rs#L463). This is a good introduction to the product, not a competitive win.

```text
crate root                               module: u128_ext

u128 formatter --> div_rem_1e16  ------> mulhi
                                  ^
                         crosses this boundary
```

The standard-library question was different. Across four `Buffer` methods, MCP's project-only outbound traces returned three of eight selected caller/target pairs. All five absent targets belonged to Rust's `core` library. Parseltongue's declarations profile included those external targets. That tells us what sources were covered by these two runs; it is not a 3/8 Rust accuracy score. [Eight sites and the compiler comparison](../../../test-fixtures/fixture-2/README.md).

Clarity was a separate experiment, not another name for MCP. Moving `div_rem_1e16` inside the module and making `mulhi` private left Clarity's file-to-file diagram byte-identical; all 11 upstream integration tests passed before and after. The same two files still depended on each other, but a different function crossed the boundary. There was no after-edit Parseltongue remap in that experiment.

## Why the tests passed anyway

`itoa` had a constructor on a plain `Buffer`, and a formatting method with a type blank. It did **not** have a constructor on a type with blanks. Testing those ingredients separately missed the combination. The five external-repository journeys showed the pipeline could run. The [actual `callees` assertion](../../crates/parseltongue-graph-query-commands/tests/external-repo-pipeline-journey-checks.rs#L191-L206) checked the response version and the requested entity, not whether it returned `with_strategy`.

```text
Old check:  "Valid reply about guard?"       Yes
Real job:   "Where does its call go?"        No target

Stronger check:
  compiler:  caller + file + byte range + declaration
  graph:     caller + file + byte range + declaration
                       |
                       v
              compare the same call
```

Fixture 1 freezes a human-checked `itoa` graph: 173 nodes and 686 relationship sites, including 197 calls. Fixture 2 independently asks a pinned compiler for its typed calls; the compiler's representation includes operations implicit in source.[3] It records 234 calls and checks eight selected sites exactly against Fixture 1. Swapping two targets left the totals unchanged but failed that check. Neither the difference in totals nor eight agreements is a whole-graph error rate. On this Mac we checked the saved records; we did not regenerate the pinned Linux compiler run. [Fixture guide](../../../test-fixtures/fixture-2/README.md) / [exact comparison](../../../test-fixtures/fixture-2/check.py#L111-L124).

## The four-day bet: same name, different definition

Here `u8` and `u16` are two sizes of unsigned integer. The scratch library gives each kind of `Wrapper` its own function named `new`. Think of two different doors with the same sign: changing what is behind one must not send both callers to the other.

```text
Question: change only the u8 body. Which caller is affected?

Compiler and behavior              MCP's saved index
---------------------              -----------------
narrow() --> Wrapper<u8>::new      narrow() --+
                                             +--> Wrapper.new
wide()   --> Wrapper<u16>::new     wide()   --+    (u16 body)
```

The compiler distinguished the two definitions. MCP indexed the file with no recorded coverage issue, returned one `new` at lines 9-11 (the `u16` body), and traced both callers to it at confidence 0.93. Both behavior tests passed before the edit. Changing only `Wrapper(8)` to `Wrapper(9)` broke `narrow_contract`; `wide_contract` still passed. **Only `narrow` is affected.** That is a verified MCP miss, not yet a Parseltongue win: the production mapper on this Mac lacked its pinned sibling parser. [Companion experiment](codebase-memory-index-limits.md#what-this-changes-for-parseltongue); the separate benchmark journal preserves the full source and test procedure.

1. Day 1: freeze the five calls (three `scopeguard`, two `Wrapper`) against compiler declarations and exact source locations. Make a test fail on the *real exported graph through the CLI*. Never generate the product graph from the answer key.
2. Day 2: recover the three constructor links. Keep the owner identity, gather candidate definitions, then test which applies. Recovering `with_strategy` earns parity, not differentiation.
3. Day 3: keep the two `new` bodies distinct. From each caller, open the right body; from each body, return only its caller. Swap the implementation order and rename the type. Keep an unknown callback as a check against guessing.
4. Day 4: get both tools' predictions before making the one-body edit. Run both caller tests, remap, and query the new graph. If Parseltongue cannot pass both directions, show the verified destructor result instead. Do not present the compiler's answer as the product's output.

## Why this matters beyond the demo

An agent working on an OS needs to know which interface an edit crosses and which file to open next. It rarely needs the whole graph in its prompt. These are the layers we should keep distinct:

```text
Start from what the code does. Check what the edit changes.

Search for a name --> pick the exact item --> open its caller's site
                                                   |
                                                   v
                                     propose one boundary change
                                                   |
                                                   v
                                     edit, test, remap, compare
```

Today Parseltongue ships `search`, `callers`, and `callees` on a stored Rust item dependency graph. Joining endpoint names at query time does not re-parse Rust. Our CLI currently reads and sorts whole tables even for a single symbol; MCP can reuse a bounded traversal index with SQLite fallback. That gives us a reason to benchmark small repeated queries, not a measured latency winner. An exact-item `context` view showing enclosing module and callers across its boundary is a proposal, not a fourth shipped command. [Current architecture and scale limits](truthful-codebase-navigation-assessment.md) / [query implementation comparison](rust-graph-implementation-comparison.md).

```text
Both save a graph instead of parsing Rust on every click.

Parseltongue       Rust syntax + resolver --> Turso --> DuckDB export
                   one query              --> load rows and walk

Codebase Memory    Rust syntax + resolver --> local SQLite graph
                   one query              --> cached walk or SQLite
```

For compilable Rust, the proposed direction is to publish compiler-backed declarations once per build and keep the source site, the definition it names, and any caller-specific implementation separate. Record the revision, toolchain, target and features; label syntax-only fallback on incomplete builds. A source graph is not a runtime trace. [Compiler-grounded proposal](compiler-grounded-graph-direction.md).

The MCP self-index is an operations result, not a correctness contest. Full mode exceeded its original 2,843 MiB budget; a fast index was queryable. [Memory settings, runs and coverage](codebase-memory-index-limits.md). There is no matched memory or speed benchmark, no demonstrated kernel-scale graph, and no measured agent productivity win. The next fair test after the small demo is an unseen multi-crate edit: same agent, source, and time, using each graph and a plain search + rust-analyzer baseline. Score the verified decision, missed sites, confident errors, justified unknowns, and time to the first correct source line.

## Sources

[1] https://github.com/bluss/scopeguard/blob/bb988222848d39b0b9037b29da3a3a1eb05ebf4b/src/lib.rs
[2] https://doc.rust-lang.org/reference/items/implementations.html
[3] https://rustc-dev-guide.rust-lang.org/thir.html

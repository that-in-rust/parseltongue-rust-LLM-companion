# Parseltongue v2.0.8 backlog

**An unrelated change in the workspace must leave a scoped answer and its advice intact.** Resolve the requested subject once, attach each claim to evidence for that subject, then render the answer and the next commands together.

## P0 · [Apply scope before ranking and limits](./a01-inspect-response-executable-specs.md#req-rust-2521)

On the cached tracing graph, `inspect new --file tracing-log/src/log_tracer.rs` missed both functions. They ranked 54th and 101st across the workspace. Filter first so both definitions survive even after adding 100 popular `new` functions elsewhere.

## P0 · [Explain inactive regions accurately](./a01-inspect-response-executable-specs.md#req-rust-2491)

Keep each region’s location, reason and source once. Separate evidence about the definition from nearby branches and caller files. Recommend a feature only when the requested code has a proven disabled gate. The tracing diagnostic said `alloc` was enabled while the CLI recommended enabling it.

## P0 · [Derive follow-ups from the same evidence](./a01-inspect-response-executable-specs.md#req-rust-2511)

A lookup with zero matches and a null hint still recommended three workspace features. Require the SOP reminder and five or six distinct, runnable next steps. Verify what each command queries and exclude repeats of the original lookup.

## P1 · [Trim empty call fields](./a01-inspect-response-executable-specs.md#req-rust-2501)

Omit null labels and empty guard arrays. Restoring their defaults must reconstruct the original calls. This projection saved 296 bytes across eight calls on the 9,066-byte tracing card.

## Reusable regression check

Run the same query before and after adding unrelated rows. Compare scoped identities, activation advice and commands. Workspace totals can change. Then add a relevant row and verify the answer responds. [Paired checks and positive controls](./a01-inspect-response-executable-specs.md#req-rust-2521)

Hop depth, cap values, connectivity ranking and the benchmark runner stay in the [deferred work](../v207/backlog.md).

# Parseltongue v2.0.8 backlog

The [v2.0.7 changes](../v207/backlog.md) reduced the size of `inspect`. The next priority is helping an agent decide what to do after a lookup. [Executable requirements and checks](./a01-inspect-response-executable-specs.md)

| Priority | Work | Failure seen on v2.0.7 | Acceptance |
| --- | --- | --- | --- |
| P0 | [Explain inactive regions accurately](./a01-inspect-response-executable-specs.md#req-rust-2491) | The CLI suggested enabling `alloc` when rust-analyzer reported it enabled. A disabled `doc` condition produced five Cargo feature names. | Keep each region’s location, reason and source once. Give feature advice only for a demonstrated disabled feature on the requested code. |
| P0 | [Suggest useful follow-ups](./a01-inspect-response-executable-specs.md#req-rust-2511) | A function lookup suggested the same lookup again, an impl-type search for the function name and an alphabetical feature list. | Return the SOP reminder and five or six distinct, runnable commands appropriate to the query and evidence. Verify every example through the CLI. |
| P1 | [Trim empty call fields](./a01-inspect-response-executable-specs.md#req-rust-2501) | Eight calls repeated null labels and empty guard arrays. | Omit those two empty values. Preserve each call’s direction, relation, build, location, identity, provenance and populated details. |

## Evidence for review

The cached `tracing-1045` lookup returned 9,066 bytes. Omitting the two empty fields saved 296 bytes in a local projection of its call data. The largest correctness issue was the instruction to enable an already enabled feature. Measure the final response after implementation.

Hop depth, row limits, ranking and SWE-bench runner changes stay in the [deferred work](../v207/backlog.md).

# v2.1.8 query navigation

## STUB

REQ-RUST-283 through 287. Baseline a3426e05b. Reuse the CBM project link and compiler queries. First exercise the wrapped ownership transfer and qualified miss, strict mode, search and history against the existing dispatcher. Follow with real Rayon and workspace checks.

## RED

Four CLI tests failed against the original binary. A missing receiver returned two unrelated sites, --strict and both new entry points were rejected. Real rustc emitted Option::Some(move _7) followed by a move of the wrapper. The baseline incorrectly reported release at probes 23, 24 and 26. Next, carry the owned guard through those transfers and check the same probes.

## GREEN

All 12 rustc guard probes/tests and four CLI integration scenarios passed. The CLI scenarios cover a qualified miss, a cooldown edit and failed rebuild, a search with one, many or zero owners and four concurrent query writers. Rayon returned lines 466 and 481 with three rustc callers. Both follow-up argument lists executed successfully.

## REFACTOR

Check stale text results, ungrouped hits, mismatched line ranges, redaction and history limits. Keep the compiler handoff conditional on matching a single definition by file, line and symbol ID. Verify on an independently modified Rayon tree and run workspace gates.

## RED → GREEN · Missing snapshots and redaction

Strict queries without a database returned empty stdout. The new regression expects JSON with `snapshot_not_found`, an indexing question and exit 3. A JSON-shaped test search also exposed a gap in masking quoted credential fields. Both cases passed after changes to the CLI response and argument filtering. The installed-guide test rejected the current definition command as a legacy alias. It now rejects the retired `lookup` command and requires the four-word commands in the guide.

## VERIFY · REQ-RUST-283.1 through REQ-RUST-288.1

The [PRD](../docs/v218/PRD.md) maps the checks to each requirement. The replay passed on Rayon v1.11.0. The unmodified notification reported release at line 487. In a disposable checkout an extra guard in `Some` kept the mutex held at line 489, confirmed by `try_lock()` and all 23 broadcast tests. The history replay showed the miss, expression search, source read and guard query in order.

Formatting, Clippy with warnings denied and the 24 tests across v205 guide, v217 CLI, v218 navigation and v215 guard suites passed. The first workspace run found the guide assertion and a frozen mini-redis crate-ID mismatch. Comparing the latter after stripping rustc disambiguators yielded identical call records. The same parity test passed against the original fixture with the nested Cargo profile override removed. Use `cargo --config profile.dev.debug=0 test --workspace` to limit debug data in the outer build.

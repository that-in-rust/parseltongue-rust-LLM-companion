# v2.1.8 query navigation

- Task: Verify source navigation, compiler evidence and query history end to end
- Created: 2026-12-30T18:47:22Z
- Updated: 2026-12-30 19:06:06Z
- Current Phase: Refactor
- Status: Local verification complete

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

### Session: 2026-12-30 18:50:17Z

#### Current Phase: Refactor

#### Tests Written:
- test_skill_install_matches_embedded_sop: passing - The installed guide includes the four-word commands.
- test_match_fixture3_level1_calls: passing - The frozen set matches with the nested Cargo override removed.
- Rayon PRD replay: passing - Found two hits, three rustc_thir callers, both follow-ups and four history events.

#### Implementation Progress:
- Source navigation, guard ownership, qualified lookup, strict status and local history are implemented on main.

#### Current Focus:
Reconstructed checkpoint for 057867279. Verify README commands in a clean Rayon v1.11.0 checkout.

#### Next Steps:
- Exercise recovery from a miss and replay the README snippet from the fresh index.

#### Context Notes:
- The earlier free-form journal entries were invisible to snapshot. This entry reconstructs current state from the test logs and the new Rayon checkout.

#### Performance/Metrics:
- All four default Rayon targets indexed. The full workspace rerun is in progress.

### Session: 2026-12-30 18:50:59Z

#### Current Phase: Red

#### Tests Written:
- test_follow_empty_search_suggestion: pending - Decode the suggested graph search response and find wake.

#### Implementation Progress:
- The CBM fixture reproduces the tree output and accepts explicit JSON.

#### Current Focus:
REQ-RUST-288.1 STUB. Follow a text miss with the same JSON consumer.

#### Next Steps:
- Run the new CLI test against the existing dispatcher.

#### Context Notes:
- The fresh Rayon run returned a text tree. A direct attempt with --format json exited 2.

#### Performance/Metrics:
- One unparseable suggestion on the miss path.

### Session: 2026-12-30 18:51:21Z

#### Current Phase: Red

#### Tests Written:
- test_follow_empty_search_suggestion: failing - Error("expected value", line: 1, column: 1)

#### Implementation Progress:
- The search suggestion omits the CBM output format.

#### Current Focus:
REQ-RUST-288.1 RED. The miss recovery graph query returned tree text.

#### Next Steps:
- Forward JSON format for the suggested graph search.

#### Context Notes:
- Keep the existing default for direct graph users.

#### Performance/Metrics:
- One failure, five filtered.

### Session: 2026-12-30 18:52:59Z

#### Current Phase: Green

#### Tests Written:
- test_follow_empty_search_suggestion: passing - The suggested command returns JSON containing wake.

#### Implementation Progress:
- The graph parser forwards --format tree or json. The suggested command requests json.

#### Current Focus:
REQ-RUST-288.1 GREEN. Run the graph search after a miss.

#### Next Steps:
- Verify the documented path from graph rows to the exact Rayon method and its callers.

#### Context Notes:
- The suggested graph command ran as returned in a fresh Rayon checkout. Direct graph search still defaults to tree.

#### Performance/Metrics:
- 38 graph rows include two methods named inject_broadcast.

### Session: 2026-12-30 18:54:00Z

#### Current Phase: Refactor

#### Tests Written:
- Rayon PRD replay: passing - The six events include the actual graph and a qualified snippet before the expression search.

#### Implementation Progress:
- Shared first_follow_up_args in the integration tests. The guide now documents JSON graph output.

#### Current Focus:
Verify the extended replay and all gates.

#### Next Steps:
- Run formatting, Clippy, the entire workspace and the exact README steps.

#### Context Notes:
- The previous suite completed before the new regression was included. Both previously failing tests passed.

#### Performance/Metrics:
- 222 passed, 0 failed on the earlier run. The extended PRD replay found three rustc_thir callers.

### Session: 2026-12-30 19:06:06Z

#### Current Phase: Refactor

#### Tests Written:
- Workspace: passing - CXXFLAGS=-g0 cargo --config profile.dev.debug=0 test --workspace --no-fail-fast -j5 passed 222 tests, 0 failed and 0 ignored.
- test_follow_empty_search_suggestion: passing - All six v218 navigation tests and all twelve guard tests passed.
- Rayon v1.11.0: passing - The quickstart, four README command blocks and six-query PRD replay found both methods, the assertion, three rustc_thir callers, the lock release at line 487 and six ordered history events.
- Binary checks: passing - Linux x86-64 and macOS arm64 passed on 057867279 in [run 52816524514](https://github.com/that-in-rust/parseltongue-rust-LLM-companion/actions/runs/52816524514).

#### Implementation Progress:
- Added the verified README walkthrough, graph format help, synchronized guides and a replay that executes the miss suggestion.

#### Current Focus:
VERIFY for REQ-RUST-283.1 through 288.1. No failing tests.

#### Next Steps:
- Check both single-binary jobs on the push containing the graph format fix. Amul owns the release decision.

#### Context Notes:
- Correction to the prior checkpoint. The earlier run started before the new regression but ran the updated test binary. Both logs include the regression. The final run started after the Rust edits.
- cargo fmt --all -- --check, CXXFLAGS=-g0 cargo --config profile.dev.debug=0 clippy --workspace --all-targets -- -D warnings, the locked CLI build and git diff --check passed. The README diagram rendered and all 23 help entries were present.

#### Performance/Metrics:
- Expression search with callers took 6.508 s and 2.620 s on two local development runs. Engineering still needs to isolate CBM startup cost.

# A99 · Meta-Commentary: The 3-Level Model of Rust Code Navigation

*A strategy for testing where a saved Rust graph helps a systems programmer review a change.*

---

## The core insight

A physical-plan maintainer reviewing a memory-accounting change needs to know which execution paths share a reservation and which test exercises each path. Start with the invariant the maintainer owns and the edit they intend. Structure, control flow and data flow describe the evidence a particular answer needs.

**Parseltongue’s bet** is that a reviewer can make a better decision from a saved build: follow an affected path to an editable source line, exclude a plausible lookalike, and identify the remaining test obligation. Start with structure (Level 1) and one implicit operation (Level 2). General value slicing (Level 3) stays deferred.

---

## The 3 Levels

| Level | Plain-English question | Concrete Rust examples | Where existing tools stop | Best source engine |
|---|---|---|---|---|
| **Level 1 · Structure** | *"What is connected to what?"* | Which function does `guard()` call (`01`)? `Wrapper<u8>::new` vs. `Wrapper<u16>::new` (`02`)? Feature-gated API availability (`03`)? Macro-generated dispatchers (`05`) & proc-macro calls (`13`)? Project `impl Deref` chains (`14`)? | **Codebase Memory MCP** guesses this from syntax and breaks on generics, proc macros, and project `Deref`. **Human `rust-analyzer`** nails Level 1, but one cursor click at a time in RAM. | **`rust-analyzer`** (`ra_ap_hir` / `ra_ap_ide`) — works even on broken/mid-edit code. |
| **Level 2 · Control flow** | *"What actually runs, in what order — including invisible steps Rust inserts?"* | Which `From` converter runs behind `?` (`04`)? Which `Drop` cleanup runs at exit or panic unwind (`01`, `20`)? Is a `MutexGuard` still live across `.await` (`06`)? Which concrete types are boxed into `dyn Trait` in a shipped binary (`18`)? | **Both Codebase Memory MCP and plain `rust-analyzer` miss most of Level 2.** The symbol names often never appear in the source text because `rustc` inserts them during lowering / MIR. | **`rustc`** (`rustc_plugin` / MIR / monomorphization) for compiled builds; `rust-analyzer` `hir-ty` can cover a subset (`04`, basic `has_drop_glue`) on live edits. |
| **Level 3 · Data flow** | *"If I change this value or field, what other values or states change?"* | Which sites actually **write** `self.state` vs. merely read or borrow it (`12`)? Which values or callers' outputs change if a `DiskErr` policy or `const` changes (`04`, `19`)? Does changing a private field flip `Send`/`Sync` (`17`) or variance (`21`)? | **Flowistry** computes Level 3 via `rustc` MIR + Polonius borrowck facts, but only as a slow one-off compiler run for a single function — never as a persisted, cross-crate agent graph. | **`rustc`** (`rustc_plugin` + `rustc_utils` MIR/borrowck) for value/write flow; `rust-analyzer` `hir-ty` for type-level propagation (variance, basic `const` eval). |

---

## Why the 3-level lens clarifies the competitive map

- **Codebase Memory MCP 0.12.1** found all three `ScopeGuard::with_strategy` constructor links that Parseltongue missed. Inside the destructor, Parseltongue retained four call sites and MCP’s outbound method trace returned none. Both outcomes belong in the regression suite. [Measured comparison](../critique01/rust-graph-implementation-comparison.md)
- **Plain rust-analyzer 1.90.0** separated both `Wrapper::new` definitions in forward and reverse LSP queries on the explicit single-crate fixture, including a redirected call in an unsaved buffer. MCP merged the definitions. Exact callers here are an editor parity test. [Paired implementation fixture](a02-differentiation-points.md#02-find-the-callers-of-this-implementation-not-everything-with-its-name)
- **Flowistry / Aquascope / Paralegal** = *On-demand Level 2 & 3* (compiler-truth MIR + borrowck facts, but slow per-query and not a durable whole-repo navigation graph).
- **Parseltongue today** serves saved search, callers and callees. The production loader asks `rustc` for cfg and sysroot information. The pinned compiler checks in Fixture 2 supply expected answers independently. A compiler-backed producer and live RA overlay are proposed. [Production loader](../../crates/parseltongue-crate-graph-loader/src/lib.rs) · [Fixture 2](../../../test-fixtures/fixture-2/README.md)

---

## How this governs what we build (and in what order)

1. **Use existing Rust semantics.** Capture declarations from `rustc` for the indexed build. Use RA for live edits and editable macro origins. Measure both coverage and query latency through the published CLI.
2. **Differentiate decisively at Level 2.** Start with **`04` (implicit `?` error-policy reverse impact)** — the first verified case where *both* Codebase Memory MCP and plain `rust-analyzer` `find_references` fail — then expand selectively to MIR drops (`01`/`20`), `.await` live locals (`06`), and closed-world `dyn Trait` unsizing (`18`) via `rustc_plugin`.
3. **Add Level 3 surgically, one maintainer decision at a time.** Do not build a general-purpose whole-program dataflow engine upfront. Promote a Level 3 query (such as field writes `12`, `Send`/`Sync` breakage `17`, or variance `21`) only when it passes the [a02 delivery gates](a02-differentiation-points.md#delivery-and-promotion-gates) against both MCP and `rust-analyzer` + source search.
4. **Report what survives an unbuilt edit.** Record the producer (`rustc` or RA), input revision or buffer digest, and freshness separately. When RA can justify only the `FromResidual` step at `?`, show that step and mark the concrete converter unknown. An older compiler answer keeps its build identity.

---

## Level 2 on broken / uncompilable code (source-verified caveats)

Direct inspection of `rust-analyzer` (`crates/hir-def/src/expr_store/lower.rs` and `crates/hir-ty/src/mir/lower.rs`, commit `2a362a41a8eb`) shows that broken-code Level 2 is **partial, not exact** — do not claim a clean binary split:

| Level 2 capability | Broken-code status via `rust-analyzer` | Source-verified limit |
|---|---|---|
| **Normal-return `Drop` cleanup (`01`)** | **Partial / over-approximate** | [RA drop emission (`lower.rs:1918–1938`)](https://github.com/rust-lang/rust-analyzer/blob/2a362a41a8eb6e090f1a12d9b712df85af6f0c33/crates/hir-ty/src/mir/lower.rs#L1918-L1938) emits `TerminatorKind::Drop` for every non-`Copy` local in scope; without move/liveness tracking it cannot distinguish a guard dropped at exit from one already moved into the return value. Furthermore, even an `async fn` *without* `.await` lowers to a coroutine body ([`expr_store/lower.rs:1269–1287`](https://github.com/rust-lang/rust-analyzer/blob/2a362a41a8eb6e090f1a12d9b712df85af6f0c33/crates/hir-def/src/expr_store/lower.rs#L1269-L1287)), which `ra-mir` rejects ([`lower.rs:1178`](https://github.com/rust-lang/rust-analyzer/blob/2a362a41a8eb6e090f1a12d9b712df85af6f0c33/crates/hir-ty/src/mir/lower.rs#L1178)). |
| **Implicit `?` error-policy conversions (`04`)** | **Partial (requires extra `From` resolution)** | `hir-def` desugars `?` (`collect_try_operator`, `lines 2531–2594`) into `Try::branch` + `FromResidual`, which still leaves the concrete `From` impl to resolve via trait selection — missing types or broken macros can defeat selection even in an otherwise intact body. |
| **Lock guards live across `.await` (`06`)** | **Unavailable** | `hir-ty/src/mir/lower.rs:852` returns `not_supported!("await")`. Requires `rustc` MIR coroutine transform. |
| **Panic-unwind & partial-init drop order (`20`)** | **Unavailable** | `hir-ty/src/mir/lower.rs:1933` hardcodes `unwind: None`. Requires `rustc` `elaborate_drops` / `remove_uninit_drops`. |
| **Closed-world `dyn Trait` vtables / unsizing (`18`)** | **Unavailable** | Requires whole-binary monomorphization (`rustc_monomorphize`), not per-body analysis. |

**Design rule:** Tag every site with `current`, `prior-build`, or `unavailable` provenance. Selected Level 2 answers already depend on move and liveness facts from `rustc`, which we can consume without building Flowistry-scale slicing.

### Operating model: always assume the workspace is broken mid-edit

Support queries during a refactor even when the current workspace fails to compile. A diagnostic category alone cannot establish which compiler queries completed. Record coverage by crate, body and fact kind.

| Part of the broken workspace | What `rustc` CAN give you | What `rustc` CANNOT give you | How Parseltongue handles it |
|---|---|---|---|
| **Untouched crate** | Facts captured in its last indexed build | Freshness after a dependency changes | Reuse a fact when its build inputs still match. Invalidate downstream claims affected by a changed signature or impl. |
| **Borrow-check error** | Type or MIR facts collected before the failure | Guaranteed post-elaboration drops, coroutine layout or codegen | Publish only the stages the pinned compiler actually completed, with partial coverage. |
| **Type error in one body** | Independently recovered facts for other bodies, where available | Complete crate-wide reverse lookup | Use the live overlay for supported sites. Include missing bodies in the query’s coverage. |
| **Syntax, macro or import error** | Earlier indexed build and any independently completed units | Fresh facts requiring the missing input | Ask RA for recoverable live definitions. Label historical answers and report unresolved sites. |

### Engine responsibility: `rustc`-first base truth + `rust-analyzer` surgical overlay

If you are willing to invest in compiler integration, **make `rustc` the primary source of truth for BOTH Level 1 and Level 2 on every green build** — do not split clean builds across two different type checkers:

| Responsibility | Engine | Why |
|---|---|---|
| **Authoritative Level 1 + Level 2 base snapshot** | Pinned `rustc` callback on the actual crate invocation | Capture selected declarations from type checking, conditional cleanup from elaborated MIR, and suspension locals from coroutine analysis. Collect concrete instances and vtable evidence from a code-generating build. `cargo check` alone cannot establish which instances were generated, and a vtable site cannot establish the receiver of a particular request. [Drop elaboration](https://rustc-dev-guide.rust-lang.org/mir/drop-elaboration.html) · [Monomorphization](https://rustc-dev-guide.rust-lang.org/backend/monomorph.html) |
| **Dirty / broken-file live overlay** | `rust-analyzer` (`ra_ap_hir`, tagged `unbuilt`) | Resolve what the current buffers and their crate configuration support. Missing imports, generated inputs or macro expansion may leave a site unknown. |
| **Editable macro-origin token mapping** | **`rust-analyzer`** (`hir-expand` / `descend_into_macros`) | `rustc` spans inside heavy macros often collapse to call-site spans; `rust-analyzer` maps expanded tokens back to editable macro-argument bytes. |
| **Cold / uncompiled repos & foreign `#[cfg]` targets** (e.g., inspecting Windows/ARM branches on Linux without cross-compiling) | **`rust-analyzer`** | Lets an agent navigate Level 1 before a full build or cross-toolchain is available. |

**Two real heavy-lifting costs of `rustc`-first (plan for them upfront):**
1. **Toolchain coupling (`rustc_private`):** Keep the `rustc` extractor thin (~1–2K LOC) behind Parseltongue's version-neutral graph schema so toolchain upgrades only touch one adapter crate, never the store or query CLI.
2. **Cross-engine entity identity.** Compiler and RA IDs belong to their own snapshots. Match a declaration using its crate/build identity, owner, source digest, range and expansion origin. An edit can shift a byte range or add an impl in another file. If the correspondence is ambiguous, leave it unmatched.

---

## Real-world evidence log: 374 consecutive merged PRs across 10 Rust repos (2026-12-03 to 2026-12-06)

Sampled **374 consecutive merged PRs** across `apache/datafusion` (35), `astral-sh/ruff` (41), `bevyengine/bevy` (46), `bytecodealliance/wasmtime` (44), `pola-rs/polars` (43), `qdrant/qdrant` (44), `risingwavelabs/risingwave` (7), `rust-lang/rust-analyzer` (41), `tokio-rs/tokio` (35), and `zed-industries/zed` (38). Excluding 50 pure CI/docs/bump/chore PRs leaves **324 engineering PRs**:

- **Explicit Level 2 bugs:** **7–10 / 324 (~2–3%)** after manual false-positive filtering (three of them closely related Tokio panic-unwind fixes that a `ra_ap_hir`-only first release cannot analyze).
- **Explicit Level 1 refactor/API/trait/enum PRs:** **53 / 324 (16.4%)** by title classification.
- **Important methodological limit (from Ultra red-team review):** PR category counts do **not** measure missed dependencies, time lost, or decisions Parseltongue would have changed. Retire any earlier "helps ~50%" claim — on most ordinary API changes, `rg` + warm `rust-analyzer` references + targeted `cargo check` will tie or win.

### Verified PR & issue evidence

| Bucket / Level | Repository & PR | Merged | Size | What actually happened | Candidate mapping |
|---|---|---|---|---|---|
| **Level 2 · Control flow** | [tokio-rs/tokio#8867](https://github.com/tokio-rs/tokio/pull/8867) (fixes [#8862](https://github.com/tokio-rs/tokio/issues/8862)) | 2026-12-04 | 2 files (+160/-22) | If a `JoinHandle`'s waker panics on drop, `JoinHandle::drop` unwinds before releasing the task reference, leaking the task; fixed with drop guards so cleanup runs on unwind. | `20` (Panic-unwind & drop order) |
| **Level 2 · Control flow** | [tokio-rs/tokio#8868](https://github.com/tokio-rs/tokio/pull/8868) | 2026-12-04 | 3 files (+79/-9) | Keeps `JOIN_WAKER` consistent when replacing a waker panics during unwind. | `20` (Panic-unwind & drop order) |
| **Level 2 · Control flow** | [tokio-rs/tokio#8869](https://github.com/tokio-rs/tokio/pull/8869) (fixes [#8865](https://github.com/tokio-rs/tokio/issues/8865)) | 2026-12-03 | 1 file (+35/-8) | Task harness discarded caught panic payloads outside `catch_unwind`; if dropping the payload panicked, it unwound out of the harness and leaked the task. | `20` (Panic-unwind & drop order) |
| **Level 2 · Control flow** | [tokio-rs/tokio#8819](https://github.com/tokio-rs/tokio/pull/8819) | 2026-11-26 | — | Ensures `Waker::clone()` returns the same vtable as the original waker for `block_on` and `JoinSet`. | `18` (Vtable identity) |
| **Level 2 · Control flow** | [qdrant/qdrant#10953](https://github.com/qdrant/qdrant/pull/10953) | 2026-12-04 | 9 files (+48/-29) | `fix: don't hold telemetry collector lock while collecting telemetry`. | `06` (Lock guard live across `.await` / slow work) |
| **Level 2 · Control flow** | [zed-industries/zed#66886](https://github.com/zed-industries/zed/pull/66886) | 2026-12-04 | — | `scheduler: Fix lock order inversion deadlock in TestScheduler::block_until`. | `06` (Lock ordering / scope) |
| **Level 2 · Control flow** | [bytecodealliance/wasmtime#15579](https://github.com/bytecodealliance/wasmtime/pull/15579) (follow-up to [#13871](https://github.com/bytecodealliance/wasmtime/pull/13871)) | 2026-12-04 | 7 files (+286/-73) | Wrapper-inserted call hooks around libcalls introduced an invisible early-return / async cancellation point between `table.grow` succeeding and filling the table. | `04` / `05` (Invisible early-exit / wrapper-inserted control flow) |
| **Level 1 · Structure** | [apache/datafusion#27902](https://github.com/apache/datafusion/pull/27902) | 2026-12-05 | 12 files (+129/-52) | `Introduce Operator::Overlap` — cross-crate enum/substrait ripple across 12 files. | Level 1 cross-crate blast radius |
| **Level 1 · Structure** | [apache/datafusion#27450](https://github.com/apache/datafusion/pull/27450) | 2026-12-05 | 9 files (+141/-19) | `Push down sort order through FilterExec` — `ExecutionPlan` trait/method propagation across 9 files. | Level 1 trait/impl navigation |
| **Level 1 · Structure** | [pola-rs/polars#31380](https://github.com/pola-rs/polars/pull/31380) | 2026-12-04 | 15 files (+147/-103) | `fix: Store the resolved output dtype of anonymous functions on the IR node` — cross-crate IR ripple across 15 files. | Level 1 cross-crate blast radius |
| **Local control** | [astral-sh/ruff#31444](https://github.com/astral-sh/ruff/pull/31444), [bevyengine/bevy#26727](https://github.com/bevyengine/bevy/pull/26727), [zed-industries/zed#67870](https://github.com/zed-industries/zed/pull/67870), [risingwavelabs/risingwave#27860](https://github.com/risingwavelabs/risingwave/pull/27860) | 2026-12-05–06 | 1–4 files | Localized perf, logic, or UI fixes where `rg` + reading 1–2 files + `cargo test` is already fast. | Control (not a Parseltongue target) |

---

## Ultra red-team review & funding gate (2026-12-06)

Independent adversarial review ([Ultra review session](https://app.devin.ai/sessions/290a027606a24d3f83f3e680f712a18c)) tightened our conclusions to four binding rules:

1. **Fund one reverse-impact query, not a general Level 1 + 2 platform.** The sharpest product question is: *"Before I change this implementation, which source sites in the build we ship depend on it, and which similar-looking sites can I leave alone?"* A larger call graph alone has little value.
2. **Treat effort numbers as *spike* estimates, not shipping estimates.** 1–2 weeks can demonstrate one `ra_ap_hir` query; 2–4 more can demonstrate one pinned `rustc` MIR pass. Shipping adds `ra_ap_*` + `proc-macro-srv` alignment, build-script inputs, downstream invalidation, semantic RAM, toolchain parity for nightly `rustc_private`, and replacing the current DuckDB reader (`crates/parseltongue-graph-query-commands/src/duckdb-dataset-row-reader.rs:56-79`), which currently loads and sorts **all nodes and edges** per query.
3. **Treat the 10-case list as a regression suite, not proof of superiority.** Grade exact sites, false inclusions, misses, and abstentions against a **hidden key** while letting incumbents use source, warm indexes, and compiler checks. Report cold index time, edit-to-fresh latency, peak RSS, and bounded-query p95 separately (a Tokio run does not prove 10M-LOC capacity).
4. **Strict go/no-go trial before expanding scope:** Time-box **Candidate `04` (reverse impact of an error conversion)** through the published CLI on `error_policy.rs` (return implicit `?` and explicit `map_err`, exclude `bypass`, query offline), then run the held-out pinned Parquet case (answer withheld: all 3 I/O sites, exclude explicit EOF branch) against Codebase Memory MCP + source and `rust-analyzer` + search on the same build. Fund the next query **only if** Parseltongue recovers a missed site or reaches the verified answer faster after accounting for index cost.

---

## Testing the review decision

**Can the CLI answer one change-impact question?** Freeze Candidate 04’s expected sites before indexing. In the three-reader fixture, changing only the converter from `Retry` to `Corrupt` changes the implicit reader and the explicit callback. The third reader constructs its own error. MCP found a usage edge for the explicit callback. RA navigated from `?` to `Try::branch`. Neither tested lookup returned the implicit site from the concrete converter. The product test starts at that converter and requires both affected sites, their different explanations, and the correct exclusion from an offline query. [Fixture and acceptance criteria](a02-differentiation-points.md#first-implementation-ticket-a-reproducible-04-acceptance-fixture)

**Does the answer survive the patch?** Save the proposed edit, exact declaration, supporting sites, build and scope searched. “Only caller in these crates” can become false when another file adds a caller, even if every saved site is unchanged. On the next revision, re-query that scope. A comment that shifts the call should preserve the claim with an updated span. Adding a second caller should contradict it and show the new site. If a crate is missing, report incomplete coverage. This is a proposed regression for reverse lookup.

**Would a maintainer use it again?** Use DataFusion #27994 to rehearse the review. The new tests exercised hash partitioning with `Int64` and `Utf8View`. A reviewer asked about range partitioning, dictionary or nested columns, and the all-rows-to-one-partition shortcut. On one pinned pre-fix file, MCP already found the shared helper and traced it back to `partition_iter`. A useful answer must distinguish the paths that call the helper from one that returns the batch whole, cite each line, and identify which case still needs a test. A source trace alone cannot establish peak heap usage or that a test executed a branch. This retrospective has no matched Parseltongue timing. [Upstream review](https://github.com/apache/datafusion/pull/27994#discussion_r4795477048) · [Pre-fix hash and range paths](https://github.com/apache/datafusion/blob/914c122b03fde281811747acfb7abad07753cc6d/datafusion/physical-plan/src/repartition/mod.rs#L1250-L1315)

**Proposed adoption gate.** Recruit three subsystem maintainers with two previously unseen reviews each. Withhold the fix and test answer. Alternate tool order against their normal `rg` + RA workflow and MCP plus source. Record missed paths, false assurances, setup cost, time to a verified decision, and any change to the review or test. Expand the backlog only if at least two maintainers independently choose the tool again and name a case they would have missed or a test they changed. The fixture and retrospective train the evaluation and stay out of those six reviews.

---

## Release freeze, latency RCA & Fixture 3 decisions (2026-12-06)

1. **Cut `v1.8.2` (`last-sql-syntax-resolver` tag, commit `7e99a9a81`) as the final `v1.x` baseline:** Fixed 4 real self-indexing blockers discovered when running `v1.8.1` on Parseltongue itself — `build.rs`-gated `#[cfg_attr(..., path = ...)]` module closure in both `parseltongue-cli-dispatcher-binary` and `syntax-namespace-input-extraction.rs`, CRLF `BareCarriageReturn` in `normalize_cfg_source_tokens`, and a DuckDB v2.0.0 parallel row-group `ORDER BY` out-of-order bug with `preserve_insertion_order=false` on tables >122,880 rows (verified across 1.30M rows / 8 tables). Frozen and tagged so `v2.0` starts cleanly.
2. **Self-index latency root-cause analysis (`codebase-memory-mcp` + live stage timings):** Parsing all 3,836 files across 479 transitive crates takes only **21s**; the ~15–20 min runtime and 5.0 GB `stage.db` come from (a) indexing all 479 transitive deps instead of incremental per-crate builds, (b) 327s of per-file Turso MVCC transactions writing 1.81M JSON rows (`write_stage_table_unit`), (c) single-threaded re-parse + 1.30M-row rewrite in `persist_namespace_syntax_inputs`, and (d) 317s streaming 1.30M JSON rows out of Turso into DuckDB and re-reading them to blake3-verify (`copy_generation`).
3. **End-to-end `v2.0` architectural plan for `a01-objective.md` (Level 1 + Level 2):** Replace the 48.6K LOC SQL-syntax resolver with two thin crates (`parseltongue-rustc-collector` via `RUSTC_WRAPPER`/`rustc_driver` + `parseltongue-ra-overlay` via pinned `ra_ap_hir`/`hir-expand` for dirty files, editable macro spans, and foreign `#[cfg]`), replace the 36 JSON stage tables + DuckDB round-trip with one indexed graph store (typed columns + `(src, kind)` / `(dst, kind)` adjacency indexes), extend `core-row-types` with `build_config_key`/`evidence_source`/Level 2 edges, and ship in 3 frozen-dataset vertical slices.
4. **Fixture 3 locked to real open-source `tokio-rs/mini-redis` (`3d93b42bc`, 20 files / 3,635 LOC):** Rejected `itoa` as a Level 2 fixture (leaf `no_std` crate with zero `?` chains, `Drop`/unwind, `async`, lock guards, proc macros, or `dyn Trait`) and rejected synthetic dummy crates in favor of a small, popular, real Tokio crate. Vendored cleanly at `test-fixtures/fixture-3/mini-redis/` (`SOURCE.json` + `A04-Fixture-3-Verification-Dataset-Strategy.md`, commit `83b318d84`): covers 87 `?` sites + 6 `impl From`, `impl Drop for DbDropGuard` + explicit `drop(state)` negative tests, 7 `Mutex::lock()` sites, `dyn Stream`/`dyn Error`, `tokio::select!`/`#[derive(Parser)]`, default vs. `--features otel` diff, and 3 scripted broken-workspace fault overlays.
5. **Level 1 + Level 2 differentiation coverage audit (`a02` + `A02A`):** Level 1 + Level 2 delivers **34 of 41 candidates (~83%)**, including **100% of the PR-review wedge (`36`–`41`)** and **100% of the structural & invisible-control-flow wins over Codebase Memory MCP (`01`–`11`, `13`–`21`, `28`–`35`)**. Only 7 Flowistry dataflow items (`12`, `22`–`27`) are deferred to Level 3, and they plug into the same `rustc` MIR collector later.

---

## Positioning shift: Complementary Rust compiler addendum (2026-12-07)

Instead of positioning Parseltongue head-on as *"we beat Codebase Memory MCP,"* frame it as **an addendum: "we do what tree-sitter code graphs (like Codebase Memory MCP) structurally can't do."**

- **Zero rip-and-replace friction:** Teams already using `codebase-memory-mcp`, `gitnexus`, or `rg` for multi-language repo overview keep their existing workflow and add Parseltongue specifically when coding agents touch deep Rust.
- **Structurally undeniable credibility:** Avoids the *"but they support 64 languages without Cargo"* objection. Tree-sitter literally cannot compute `rustc` THIR/MIR facts (`?` → `FromResidual`, move-aware `Drop`, panic-unwind cleanup, live `MutexGuard` across calls/`.await`, proc-macro expansion, and `#[cfg]` build matrices).
- **Protects engineering focus:** Removes any pressure to build commodity polyglot overview features and keeps 100% of effort on the compiler-grounded Rust control-flow moat.
- **Category-first headlines:** Anchor top-level messaging on the category (*"the Rust compiler layer tree-sitter code graphs can't compute"*) and name `codebase-memory-mcp` as the concrete example so the positioning stays durable as individual MCP tools evolve.

---

## Learnings from `NebulaTris/archproof` (2026-12-08)

Inspected `NebulaTris/archproof` (a human-facing architecture diagram skill covering Python/JS/TS/Go, not Rust). Six agent-packaging and trust patterns to adopt for Parseltongue, and two non-goals to skip:

### Adopt

1. **Multi-agent Skill + Plugin packaging (`npx skills add`, `.claude-plugin/`, `.codex-plugin/`, `install.sh`):** Ship Parseltongue as a native Agent Skill + plugin (`skills/parseltongue/SKILL.md` + plugin manifests + `install.sh`) so Claude Code, Codex, Cursor, Windsurf, Copilot, etc. pick up our CLI loop in one command.
2. **Zero repo pollution (`~/.parseltongue/graphs/<workspace-hash>.duckdb`):** Store default graph state outside the user's repository (auto-resolved from `cwd`) rather than writing into the working tree, keeping `git status` and `.gitignore` 100% untouched.
3. **Stable-code bidirectional error/gap contract:** Follow `validate.py`'s rule — every ambiguity, broken crate, or missing index emits a stable error code, exact location, what is wrong, and the copy-pasteable fix/next command (`{ result, evidence, gaps, next_actions }`).
4. **Preflight `doctor` check:** Provide a lightweight `parseltongue doctor` (or `index --check`) verifying `rustc`, `cargo`, `rust-analyzer`, binary/glibc health, and writable graph cache with `✓/✗` fix hints so agents never fail silently.
5. **`docs/verification.md` claim-by-claim audit table:** Pair `README.md` with a verification ledger tying every benchmark and platform claim to the exact command and frozen fixture that checked it, explicitly marking anything unverified.
6. **Short `SKILL.md` with explicit `When to use / Not for` + `Compact path`:** Tell agents explicitly when to invoke Parseltongue (Rust callers, `?` propagation, lock guards, unwinds) and when *not* to (single-file edits, non-Rust files), reinforcing the complementary Rust-compiler addendum positioning.

### Explicitly do not copy

- **Interactive HTML viewers, 7 diagram types, Figma/brand themes:** `archproof` serves human onboarding; Parseltongue is a Rust LSP for coding agents.
- **Lightweight regex/AST Python scaffolding:** Our moat remains compiler-grounded `rustc` THIR/MIR + `rust-analyzer`.

---

## Broken-repository reality & architecture contrast (`v1.9.0`, 2026-12-08)

### How Parseltongue differs from Codebase Memory MCP

```text
CODEBASE MEMORY MCP (reads the text you typed)
==============================================================================
  Rust source (.rs) --> Tree-sitter + name matching --> SQLite graph
    - Fast polyglot overview (64 languages, no Cargo/rustc)
    - Guesses targets by name: db.get() -> BlockingClient.get (wrong)
    - Blind to compiler-inserted calls: for -> into_iter/next, ?, Drop,
      panic unwind, live MutexGuard across calls/.await, proc-macros, #[cfg]

PARSELTONGUE (saves what rustc actually compiles and runs)
==============================================================================
  Rust workspace (Cargo.toml + .rs)
        |
        +--> [Clean crates]  --> external `rustc` (THIR + MIR)
        |                        L1 exact calls + L2 (?, Drop, unwind,
        |                        live MutexGuard, dyn Trait unsizing)
        |
        +--> [Broken crates] --> external `rust-analyzer` overlay (D02-01)
        |                        L1 best-effort (`ra-hir`), L2 `unavailable`
        v
  DuckDB (`v2_edges` + `v2_build_coverage`, indexed) --> offline CLI (<1 ms)
```

### Honest status on broken repositories (typos, syntax, type, or borrowck errors)

- **Shipped `v1.9.0` CLI:** Does **not** yet fall back on broken crates. When a target fails `rustc`, `parseltongue index` records it in `targets_failed` and extracts no edges for that target. Clean sibling targets still index, **but** P0 bug **`D02-00b`** currently causes a total failure on an existing `--output` path to exit `0` and overwrite the prior good DB with an empty snapshot.
- **Already built (library-level, not yet wired into CLI):** `crates/parseltongue-v2-rustc-adapter/src/rust_analyzer_overlay.rs` is implemented and tested against syntax/typo (`B1`), type (`B2` / `E0308`), and borrowck (`B3` / `E0382`) faults.
- **Phase 2 target (`D02-00b` + `D02-01`):** Never overwrite a valid snapshot on build failure (preserve last good shard labeled `stale` / `prior-build`), fall back to external `rust-analyzer` for Level 1 (`evidence = ra-hir`) on the broken crate, and explicitly type Level 2 as `unavailable`.

## Related documents

- [a01-objective.md](a01-objective.md) — Target user (Rust infrastructure builders), engineering constraint, and success bar.
- [a02-differentiation-points.md](a02-differentiation-points.md) — Prioritized candidates `01`–`12`, build contract, and the `error_policy.rs` first ticket.
- [A02A-Differentiation-possibilities.md](A02A-Differentiation-possibilities.md) — Append-only research log of candidates `13`–`41` and ecosystem engine precedent.
- [A03-Architecture-Proposals.md](A03-Architecture-Proposals.md) — Shared `v1.8.1` baseline and Proposal 1 (`rustc`-first base + `rust-analyzer` surgical live overlay).
- [A04-Fixture-3-Verification-Dataset-Strategy.md](A04-Fixture-3-Verification-Dataset-Strategy.md) — Target-dataset-first strategy for Fixture 3 (`tokio-rs/mini-redis`).
- [A05-Risks-And-Broken-Code-Behavior.md](A05-Risks-And-Broken-Code-Behavior.md) — Broken-codebase behavior matrix (typos, syntax/type/borrowck errors) and `v2.0` risk register (`R1`–`R10`).

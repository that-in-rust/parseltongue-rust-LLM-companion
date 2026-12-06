# A99 · Meta-Commentary: The 3-Level Model of Rust Code Navigation

*A mental model for where Parseltongue beats Codebase Memory MCP, plain `rust-analyzer`, and one-off compiler tools like Flowistry.*

---

## The core insight

The question is not *"should we do control flow or data flow?"* Every question a Rust systems programmer (or coding agent) asks before editing a large codebase sits on one of **three levels**. Most tools stop at Level 1 or compute Levels 2–3 on demand and throw the result away.

**Parseltongue's bet:** persist **Level 1** (exact Rust structure) **plus the highest-value Level 2 and Level 3 facts** (invisible execution paths and value impact) into **one durable graph an agent can query in milliseconds without recompiling.**

---

## The 3 Levels

| Level | Plain-English question | Concrete Rust examples | Where existing tools stop | Best source engine |
|---|---|---|---|---|
| **Level 1 · Structure** | *"What is connected to what?"* | Which function does `guard()` call (`01`)? `Wrapper<u8>::new` vs. `Wrapper<u16>::new` (`02`)? Feature-gated API availability (`03`)? Macro-generated dispatchers (`05`) & proc-macro calls (`13`)? Project `impl Deref` chains (`14`)? | **Codebase Memory MCP** guesses this from syntax and breaks on generics, proc macros, and project `Deref`. **Human `rust-analyzer`** nails Level 1, but one cursor click at a time in RAM. | **`rust-analyzer`** (`ra_ap_hir` / `ra_ap_ide`) — works even on broken/mid-edit code. |
| **Level 2 · Control flow** | *"What actually runs, in what order — including invisible steps Rust inserts?"* | Which `From` converter runs behind `?` (`04`)? Which `Drop` cleanup runs at exit or panic unwind (`01`, `20`)? Is a `MutexGuard` still live across `.await` (`06`)? Which concrete types are boxed into `dyn Trait` in a shipped binary (`18`)? | **Both Codebase Memory MCP and plain `rust-analyzer` miss most of Level 2.** The symbol names often never appear in the source text because `rustc` inserts them during lowering / MIR. | **`rustc`** (`rustc_plugin` / MIR / monomorphization) for compiled builds; `rust-analyzer` `hir-ty` can cover a subset (`04`, basic `has_drop_glue`) on live edits. |
| **Level 3 · Data flow** | *"If I change this value or field, what other values or states change?"* | Which sites actually **write** `self.state` vs. merely read or borrow it (`12`)? Which values or callers' outputs change if a `DiskErr` policy or `const` changes (`04`, `19`)? Does changing a private field flip `Send`/`Sync` (`17`) or variance (`21`)? | **Flowistry** computes Level 3 via `rustc` MIR + Polonius borrowck facts, but only as a slow one-off compiler run for a single function — never as a persisted, cross-crate agent graph. | **`rustc`** (`rustc_plugin` + `rustc_utils` MIR/borrowck) for value/write flow; `rust-analyzer` `hir-ty` for type-level propagation (variance, basic `const` eval). |

---

## Why the 3-level lens clarifies the competitive map

- **Codebase Memory MCP** = *Guessed Level 1* (fast, polyglot, persistent, unreliable on deep Rust).
- **Plain `rust-analyzer` (human LSP)** = *Exact Level 1* (mature, works on broken code, but ephemeral, cursor-centric, and blind to most of Level 2 & 3).
- **Flowistry / Aquascope / Paralegal** = *On-demand Level 2 & 3* (compiler-truth MIR + borrowck facts, but slow per-query and not a durable whole-repo navigation graph).
- **Parseltongue (Agent LSP)** = *Persistent Level 1 + selective Level 2 & 3*, tagged by build configuration (`rev`, `target`, `features`), source span, and evidence source (`ra-hir` vs. `rustc`), with explicit typed uncertainty whenever a fact cannot be proven statically.

---

## How this governs what we build (and in what order)

1. **Never rebuild Level 1 by hand.** Use `rust-analyzer`'s semantic crates (`ra_ap_hir` / `ra_ap_ide`) to own Level 1 across clean and broken code, and persist the graph so multi-hop and cross-build queries (`01`, `02`, `03`, `05`, `07`, `13`–`16`) run in milliseconds.
2. **Differentiate decisively at Level 2.** Start with **`04` (implicit `?` error-policy reverse impact)** — the first verified case where *both* Codebase Memory MCP and plain `rust-analyzer` `find_references` fail — then expand selectively to MIR drops (`01`/`20`), `.await` live locals (`06`), and closed-world `dyn Trait` unsizing (`18`) via `rustc_plugin`.
3. **Add Level 3 surgically, one maintainer decision at a time.** Do not build a general-purpose whole-program dataflow engine upfront. Promote a Level 3 query (such as field writes `12`, `Send`/`Sync` breakage `17`, or variance `21`) only when it passes the [a02 delivery gates](a02-differentiation-points.md#delivery-and-promotion-gates) against both MCP and `rust-analyzer` + source search.
4. **Degrade honestly when code does not compile.** When a build is red mid-edit, Level 1 *plus* the `rust-analyzer`-backed subset of Level 2 (normal-return `Drop` cleanup and implicit `?` error conversions) stay live per valid function body. Compiler-only Level 2/3 facts (`.await` suspension locals, panic-unwind drop order, closed-world `dyn Trait` vtables, borrowck dataflow) either cite the last green build (labelled `prior-build`) or report `unavailable` until the crate compiles again — never silently pretending a syntax guess is compiler-verified.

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

Because real systems engineers and coding agents spend most of a refactor in a red-build state, assume the workspace as a whole does **not** compile at query time:

| Part of the broken workspace | What `rustc` CAN give you | What `rustc` CANNOT give you | How Parseltongue handles it |
|---|---|---|---|
| **Untouched crates (~95%+ of repo)** | **Full Level 1 + Level 2** from the last green build (`Drop`, `async fn`, `.await` guards, unwinds, `?` → `From`, `dyn Trait` vtables) | Nothing fresh if a dirty upstream crate changed a trait/signature | Serve the last green `rustc` snapshot; flag edges affected by a dirty signature/impl as `stale / invalidated`. |
| **Broken crate with only borrow-checker errors** | **Full Level 2 MIR** (`Drop`, `.await` live locals, `?` → `From`, `layout_of`) — borrowck runs *after* those | Monomorphization / `dyn Trait` vtables | Run `rustc` through MIR; mark vtable/codegen facts `prior-build` or `unavailable`. |
| **Broken crate with a type error in 1 function** | Typeck + MIR for every *other* valid function in that crate | Reliable MIR for that 1 broken function, plus downstream crates waiting on it | Use `rust-analyzer` live for **Level 1**; tag that function's Level 2 facts `prior-build` or `unavailable`. |
| **Broken crate with syntax / macro / import errors** | **Nothing** for that crate or crates downstream of it | Everything | **`rust-analyzer` carries live Level 1** across the broken files; Level 2 falls back honestly to `prior-build` / `unavailable` instead of faking it. |

### Engine responsibility: `rustc`-first base truth + `rust-analyzer` surgical overlay

If you are willing to invest in compiler integration, **make `rustc` the primary source of truth for BOTH Level 1 and Level 2 on every green build** — do not split clean builds across two different type checkers:

| Responsibility | Engine | Why |
|---|---|---|
| **Authoritative Level 1 + Level 2 base snapshot** (calls, generics, traits, proc macros, `#[cfg]`, `?` → `From`, move-aware `Drop` & unwinds, `async fn` `.await` guards, `layout_of`, `effective_visibilities`, closed-world `dyn Trait` vtables) | **`rustc`** (`rustc_plugin` / `RUSTC_WRAPPER` on green CI or local builds) | One ground-truth type/trait/MIR engine eliminates `rust-analyzer`-vs-`rustc` identity drift, aligns directly with `a01-objective.md`, and piggybacks on CI `cargo check` that teams already run. |
| **Dirty / broken-file live overlay** (when syntax, imports, or types fail before `rustc` MIR) | **`rust-analyzer`** (`ra_ap_hir`, tagged `unbuilt`) | `rustc` stops on broken syntax/imports; `rust-analyzer` keeps Level 1 navigation alive on the 1–5% of files actively being edited. |
| **Editable macro-origin token mapping** | **`rust-analyzer`** (`hir-expand` / `descend_into_macros`) | `rustc` spans inside heavy macros often collapse to call-site spans; `rust-analyzer` maps expanded tokens back to editable macro-argument bytes. |
| **Cold / uncompiled repos & foreign `#[cfg]` targets** (e.g., inspecting Windows/ARM branches on Linux without cross-compiling) | **`rust-analyzer`** | Lets an agent navigate Level 1 before a full build or cross-toolchain is available. |

**Two real heavy-lifting costs of `rustc`-first (plan for them upfront):**
1. **Toolchain coupling (`rustc_private`):** Keep the `rustc` extractor thin (~1–2K LOC) behind Parseltongue's version-neutral graph schema so toolchain upgrades only touch one adapter crate, never the store or query CLI.
2. **Cross-engine entity identity:** Key both `rustc` (`DefId`) and `rust-analyzer` (`hir` IDs) by `(crate_name, canonical_item_path, relative_file_path, byte_span)` so the live `rust-analyzer` overlay cleanly overrides or invalidates the `rustc` base snapshot.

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

## Related documents

- [a01-objective.md](a01-objective.md) — Target user (Rust infrastructure builders), engineering constraint, and success bar.
- [a02-differentiation-points.md](a02-differentiation-points.md) — Prioritized candidates `01`–`12`, build contract, and the `error_policy.rs` first ticket.
- [A02A-Differentiation-possibilities.md](A02A-Differentiation-possibilities.md) — Append-only research log of candidates `13`–`21` and ecosystem engine precedent.

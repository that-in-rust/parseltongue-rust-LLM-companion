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

## Level 2 on broken / uncompilable code (exact boundary)

Level 2 does **not** disappear completely when the build is red. Direct inspection of `rust-analyzer`'s own lowering and MIR (`crates/hir-def/src/expr_store/lower.rs` and `crates/hir-ty/src/mir/lower.rs`) shows an exact split between what stays alive on broken code and what still requires a compilable `rustc` build:

| Level 2 capability | Works on broken code via `rust-analyzer`? | Source-verified mechanism / boundary |
|---|---|---|
| **Normal-return `Drop` cleanup (`01`)** | **Yes** (per valid function body, even when other files fail to compile) | `hir-ty/src/mir/lower.rs` maintains a `DropScope` stack (`line 73, 1885–1930`) and emits `TerminatorKind::Drop` per body. |
| **Implicit `?` error-policy conversions (`04`)** | **Yes** | `hir-def/src/expr_store/lower.rs` desugars `?` (`collect_try_operator`, `line 2531–2594`) into `Try::branch` + `TryTraitFromResidual`; `hir-ty` resolves the concrete `Result`/`FromResidual`/`From` types per body on uncompiled code. |
| **Lock guards live across `.await` (`06`)** | **No** | `hir-ty/src/mir/lower.rs:852`: `Expr::Await { .. } => not_supported!("await")`. Requires `rustc` MIR coroutine transform. |
| **Panic-unwind & partial-init drop order (`20`)** | **No** | `hir-ty/src/mir/lower.rs:1933`: hardcodes `unwind: None`. Requires `rustc` `elaborate_drops` / `remove_uninit_drops`. |
| **Closed-world `dyn Trait` vtables / unsizing (`18`)** | **No** | Requires whole-binary monomorphization (`rustc_monomorphize`), not per-body analysis. |

**Product implication:** Parseltongue can ship **Level 1 + the two highest-value Level 2 features** (normal-return `Drop` cleanup and implicit `?` error impact) on **both clean and broken/mid-edit code** using `rust-analyzer` semantic crates alone, while reserving `rustc_plugin` for the compiler-only Level 2/3 facts above.

---

---

## Real-world evidence log: 10 major Rust repos (2026-12-03 to 2026-12-06)

To test whether the 3-level model matches real Rust infrastructure work (not synthetic theory), we sampled ~60 merged PRs from a 7-day window across 10 major Rust repositories: `apache/datafusion`, `tokio-rs/tokio`, `bytecodealliance/wasmtime`, `astral-sh/ruff`, `pola-rs/polars`, `rust-lang/rust-analyzer`, `zed-industries/zed`, `bevyengine/bevy`, `risingwavelabs/risingwave`, and `qdrant/qdrant`.

### Distribution across real PRs

- **~50% · Local algorithm, perf, UI, or test tweaks:** `rg` + reading 1–2 files + `cargo test` is already fast; a code graph adds little value here.
- **~30% · Cross-crate enum, IR, or API ripples (Level 1):** `cargo check` takes minutes per loop on large workspaces and misses `_ =>` wildcard arms and `#[cfg]`-disabled crates. A pre-indexed `rust-analyzer` Level 1 graph gives the agent the cross-crate blast radius in milliseconds.
- **~20% · Invisible Rust control-flow bugs (Level 2):** Unwind/drop bugs, lock guards held across slow/async work, and wrapper-inserted early returns/cancellation points. Neither Codebase Memory MCP nor plain `rust-analyzer` catches these.
- **Level 3 (general program slicing / IFC):** Rarely the primary bottleneck in this sample; keep as Phase 3 ammunition rather than Phase 1 scope.

### Verified PR & issue evidence (2026-12-03 to 2026-12-06)

| Bucket / Level | Repository & PR | Merged | Size | What actually happened | Candidate mapping |
|---|---|---|---|---|---|
| **Level 2 · Control flow** | [tokio-rs/tokio#8867](https://github.com/tokio-rs/tokio/pull/8867) (fixes [#8862](https://github.com/tokio-rs/tokio/issues/8862)) | 2026-12-04 | 2 files (+160/-22) | If a `JoinHandle`'s waker panics on drop, `JoinHandle::drop` unwinds before releasing the task reference, leaking the task; if waking panics, `JOIN_WAKER` stays stuck. Fixed with drop guards so cleanup runs on unwind. | `20` (Panic-unwind & drop order) |
| **Level 2 · Control flow** | [tokio-rs/tokio#8868](https://github.com/tokio-rs/tokio/pull/8868) | 2026-12-04 | 3 files (+79/-9) | Keeps `JOIN_WAKER` consistent when replacing a waker panics during unwind. | `20` (Panic-unwind & drop order) |
| **Level 2 · Control flow** | [tokio-rs/tokio#8869](https://github.com/tokio-rs/tokio/pull/8869) (fixes [#8865](https://github.com/tokio-rs/tokio/issues/8865)) | 2026-12-03 | 1 file (+35/-8) | Task harness discarded caught panic payloads outside `catch_unwind`; if dropping the payload panicked, it unwound out of the harness and leaked the task. | `20` (Panic-unwind & drop order) |
| **Level 2 · Control flow** | [qdrant/qdrant#10953](https://github.com/qdrant/qdrant/pull/10953) | 2026-12-04 | 9 files (+48/-29) | `fix: don't hold telemetry collector lock while collecting telemetry` — lock guard scope extended across collection work. | `06` (Lock guard live across `.await` / slow work) |
| **Level 2 · Control flow** | [bytecodealliance/wasmtime#15579](https://github.com/bytecodealliance/wasmtime/pull/15579) (follow-up to [#13871](https://github.com/bytecodealliance/wasmtime/pull/13871)) | 2026-12-04 | 7 files (+286/-73) | Wrapper-inserted call hooks around libcalls introduced an invisible early-return / async cancellation point between `table.grow` succeeding and filling the table, risking null elements in a non-nullable table. | `04` / `05` (Invisible early-exit / wrapper-inserted control flow) |
| **Level 1 · Structure** | [apache/datafusion#27902](https://github.com/apache/datafusion/pull/27902) | 2026-12-05 | 12 files (+129/-52) | `Introduce Operator::Overlap` — cross-crate enum/substrait ripple across 12 files. | Level 1 cross-crate blast radius |
| **Level 1 · Structure** | [apache/datafusion#27450](https://github.com/apache/datafusion/pull/27450) | 2026-12-05 | 9 files (+141/-19) | `Push down sort order through FilterExec` — `ExecutionPlan` trait/method propagation across 9 files. | Level 1 trait/impl navigation |
| **Level 1 · Structure** | [pola-rs/polars#31380](https://github.com/pola-rs/polars/pull/31380) | 2026-12-04 | 15 files (+147/-103) | `fix: Store the resolved output dtype of anonymous functions on the IR node` — cross-crate IR struct/variant ripple across 15 files. | Level 1 cross-crate blast radius |
| **Level 1 · Structure** | [rust-lang/rust-analyzer#23765](https://github.com/rust-lang/rust-analyzer/pull/23765) | 2026-12-03 | 2 files (+3/-4) | `minor: Remove some more uses of DbInterner::conjure` — call-site cleanup across internal APIs. | Level 1 exact reference resolution |
| **Local only (No graph edge needed)** | [astral-sh/ruff#31444](https://github.com/astral-sh/ruff/pull/31444) | 2026-12-06 | 4 files (+340/-46) | `[ty] Skip redundant comparisons when building unions of intersections` — localized algorithmic perf optimization. | Control (not a Parseltongue target) |
| **Local only (No graph edge needed)** | [bevyengine/bevy#26727](https://github.com/bevyengine/bevy/pull/26727) | 2026-12-05 | 1 file (+91/-3) | `fix(gizmos): make GizmoLineStyle Eq/Hash consistent for signed zero and NaN` — single-file logic fix. | Control (not a Parseltongue target) |
| **Local only (No graph edge needed)** | [zed-industries/zed#67870](https://github.com/zed-industries/zed/pull/67870) | 2026-12-06 | 1 file (+16/-10) | `quick_action_bar: Attach code actions menu to its button` — single-file UI tweak. | Control (not a Parseltongue target) |
| **Local only (No graph edge needed)** | [risingwavelabs/risingwave#27860](https://github.com/risingwavelabs/risingwave/pull/27860) | 2026-12-05 | 2 files (+26/-21) | `fix(batch): fix duplicate hash agg groups and spill writer memory growth` — localized 2-file logic fix. | Control (not a Parseltongue target) |

### Strategic takeaway from real PR evidence

1. **Direction validated:** The ~50% of PRs where Parseltongue helps (Level 1 cross-crate ripples + Level 2 unwind/drop, lock-across-`.await`, and hidden early-return/cancellation bugs) are the exact high-severity tasks where coding agents fail or burn long compile loops today.
2. **Keep collecting real-world evidence:** Continue logging weekly PRs/issues from Rust infrastructure repos into this section so every new differentiation candidate is tied to a real merged bug or refactor — not a hypothetical.
3. **Pair evidence collection with a thin running prototype:** Do not let evidence gathering delay testing `ra_ap_hir` and `rustc_plugin` on real fixtures (`error_policy.rs`, plus compact reproductions of `tokio#8867` / `qdrant#10953` / `wasmtime#15579`).

---

---

## Wider sweep: 374 consecutive merged PRs across the 10 repos

Expanded the 7-day spot check to **374 consecutive merged PRs** (`apache/datafusion` 35, `astral-sh/ruff` 41, `bevyengine/bevy` 46, `bytecodealliance/wasmtime` 44, `pola-rs/polars` 43, `qdrant/qdrant` 44, `risingwavelabs/risingwave` 7, `rust-lang/rust-analyzer` 41, `tokio-rs/tokio` 35, `zed-industries/zed` 38). Excluding 50 pure CI/docs/bump/chore PRs leaves **324 engineering PRs**:

| Category | Share of 324 engineering PRs | Verified examples | Parseltongue impact |
|---|---|---|---|
| **Explicit Level 2 bugs** *(unwind/drop, lock deadlocks, lock-across-`.await`, hidden cancellation, vtables)* | **~2–3%** *(~7–10 PRs after manual false-positive filtering)* | [tokio#8867](https://github.com/tokio-rs/tokio/pull/8867), [#8868](https://github.com/tokio-rs/tokio/pull/8868), [#8869](https://github.com/tokio-rs/tokio/pull/8869), [#8819](https://github.com/tokio-rs/tokio/pull/8819), [zed#66886](https://github.com/zed-industries/zed/pull/66886), [qdrant#10953](https://github.com/qdrant/qdrant/pull/10953), [wasmtime#15579](https://github.com/bytecodealliance/wasmtime/pull/15579) | **High-severity edge surfacing:** rare by count, catastrophic by severity. Surfaces invisible `Drop`/unwind, lock-scope, and early-exit edges that do not appear in source text. |
| **Level 1 cross-crate / API / trait / macro changes** | **~16–30%** *(53 explicit refactor/API/trait/enum PRs + cross-crate `fix:`/`perf:` PRs)* | [datafusion#27902](https://github.com/apache/datafusion/pull/27902) (12 files), [datafusion#27450](https://github.com/apache/datafusion/pull/27450) (9 files), [datafusion#27725](https://github.com/apache/datafusion/pull/27725), [polars#31380](https://github.com/pola-rs/polars/pull/31380) (15 files), [rust-analyzer#22586](https://github.com/rust-lang/rust-analyzer/pull/22586) | **High speed & recall win:** instant cross-crate blast radius (<50ms) without multi-minute `cargo check` loops, including `_ =>` wildcards and `#[cfg]`-disabled crates. |
| **Local single-crate logic / perf / UI** | **~65–75%** | Algorithm tweaks, test migrations, single-file fixes | **None needed:** `rg` + reading 1–2 files + `cargo test` is already fast. |

### Scope decision: focus on Levels 1 + 2, defer Level 3

- **Skip Level 3 for now:** Flowistry-style full dataflow + Polonius borrowck slicing is 3–5× harder to build and maintain (pinned nightly `rustc_private`, breaks on interior mutability `Arc<Mutex<T>>`, slow per large function) and rarely appeared as the bottleneck in the 374-PR sweep.
- **Build effort:** Level 1 + broken-code Level 2 (sync `Drop` + implicit `?`) via pinned `ra_ap_hir` / `ra_ap_hir_ty` is ~1–2 weeks on top of Parseltongue's existing store/CLI; full Level 2 (unwind drops, `.await` live lock guards, closed-world `dyn Trait` vtables) via a narrow `rustc_plugin` pass is ~2–4 weeks on top of that.

### How to quantify and showcase differentiation over Codebase Memory MCP

**One-sentence positioning:** *Codebase Memory MCP reads Rust as text (Tree-sitter + C heuristics); Parseltongue reads Rust as the compiler executes it — generics, traits, proc macros (Level 1) plus invisible `Drop`, `?`, `.await`, and unwind paths (Level 2) — persisted in one millisecond-queryable graph.*

**3-part showcase scorecard:**
1. **10-Case Rust Semantic Truth Benchmark:** `ScopeGuard::with_strategy`, `Wrapper<u8>` vs. `Wrapper<u16>`, `error_policy.rs` implicit `?`, proc-macro calls, project `impl Deref`, `#[cfg]` matrix, `tokio#8867` unwind drop, `qdrant#10953` lock across `.await`, `dyn Trait` vtables, `repr(C)` layout — scoring **Recall (X/10)** and **Confidently Wrong Edges (0 target)** across Codebase Memory MCP, plain `rust-analyzer`, and Parseltongue.
2. **Live Coding-Agent A/B Benchmark:** Same agent on 5 unseen cross-crate tasks from `datafusion`, `tokio`, and `qdrant` comparing `rg` only, Codebase Memory MCP, `rg + rust-analyzer`, and Parseltongue on first-try accuracy, tool calls, tokens burned, and minutes to green `cargo test`.
3. **Scale & Speed Card:** Cold index time, peak RAM, and p50/p95 query latency (<50ms without recompiling) on `tokio` or `datafusion`.

---

## Related documents

- [a01-objective.md](a01-objective.md) — Target user (Rust infrastructure builders), engineering constraint, and success bar.
- [a02-differentiation-points.md](a02-differentiation-points.md) — Prioritized candidates `01`–`12`, build contract, and the `error_policy.rs` first ticket.
- [A02A-Differentiation-possibilities.md](A02A-Differentiation-possibilities.md) — Append-only research log of candidates `13`–`21` and ecosystem engine precedent.

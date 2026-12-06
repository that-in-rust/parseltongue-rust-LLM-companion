# A05 · Risks & Broken-Codebase Behavior (`v2.0`)

Direct, honest accounting of **(1) what works and what degrades when a Rust codebase is broken, has typos, or fails to compile**, and **(2) all technical, operational, and product risks** in the `v2.0` `rustc`-first + `rust-analyzer` live-overlay architecture.

---

## 1. Will it work on broken codebases, typos, and compiler errors?

**Short answer:** **Yes for navigation and untouched crates; partially (and honestly) for the broken body itself.**

Parseltongue `v2.0` assumes the workspace is **normally broken** while an agent or human is editing it. It never wipes the graph when a build fails, and it never guesses compiler-only facts when `rustc` could not produce them. Instead, every query answer carries an explicit `evidence_source` (`rustc` | `ra-hir` | `prior-build` | `unavailable`).

### Exact behavior matrix by error type

Grounded in live Fixture 3 fault-injection tests (`test-fixtures/fixture-3/expected-dataset/broken-overlay-cases.json` on `tokio-rs/mini-redis`):

| What is broken in the repo | Untouched crates & clean modules | Broken file — Level 1 (calls, defs, types, macros) | Broken file — Level 2 (`?` → `From`, `Drop`, unwind, live lock guards) | What Parseltongue returns |
|---|---|---|---|---|
| **Typo / syntax error** *(e.g. missing `;`, stray `(` — Fixture 3 `B1`)* | **Full L1 + L2** from last clean `rustc` snapshot (`prior-build`) | **Works (best-effort)** via `rust-analyzer` error-recovering parser + HIR (`ra-hir`) | **Unavailable** inside the broken body (`rustc` stops before MIR) | Clean crates stay exact; broken body serves `ra-hir` L1 + explicit `l2_status=unavailable` |
| **Unresolved name / missing `use` / typo in identifier** | **Full L1 + L2** (`prior-build`) | **Partial** — valid siblings resolve via `ra-hir`; the typo itself is marked `unresolved_reason=name_not_found` | **Unavailable** for the failing body | Never guesses a fuzzy string match; reports typed unresolved reason |
| **Type error (`E0308`) in one function** *(Fixture 3 `B2`)* | **Full L1 + L2** (`prior-build`) | **Works** for surrounding items and valid statements via `ra-hir` | **Unavailable** for the type-failing body; sibling clean crates keep `rustc` L2 | Isolates the blast radius to the broken body/crate |
| **Borrow-check / move error (`E0382`)** *(Fixture 3 `B3`: `drop(state); state.shutdown`)* | **Full L1 + L2** (`prior-build`) | **Works** via `ra-hir` *(note: in Fixture 3 `B3`, `rust-analyzer` emitted **0** diagnostics while `rustc` caught `E0382`)* | **Partial or unavailable** — `rustc` rejects borrowck so move-aware `Drop` cannot be certified as valid | Flags `rustc` borrowck failure; refuses to certify `Drop`/guard liveness as clean |
| **Repo has NEVER compiled on this machine (cold broken clone)** | **No `prior-build` exists** | **Works (best-effort)** via `rust-analyzer` (`ra-hir`) where `Cargo.toml` is readable | **Unavailable** across the workspace until at least one crate builds with `rustc` | Honest L1 overlay + explicit `rustc_snapshot=missing` notice |
| **Broken `Cargo.toml` / missing path dep / offline missing crate** | Prior snapshot still queryable if one exists (tagged `stale`) | **Degraded** — `ra-hir` cannot build the crate graph for unresolvable deps | **Unavailable** | Reports `workspace_manifest_error` instead of returning empty "0 callers" |
| **Broken `build.rs` or panicking proc-macro** | Clean crates without that macro keep `prior-build` | Non-macro items work via `ra-hir`; macro-expanded items fail with `unresolved_reason=macro_expansion_failed` | **Unavailable** for affected items | Surfaces the exact macro/build-script failure; never silently omits generated callers |

### The one hard truth to keep front-of-mind
- **On green PR CI builds (the primary wedge):** `rustc` compiles every crate, so **100% of Level 1 and Level 2 is compiler-grounded**.
- **During messy local editing:** Level 1 stays alive through `rust-analyzer` + cached `rustc` snapshots, while **Level 2 inside the actively broken function is honestly marked `unavailable` or `stale`** until that function typechecks again. A tool that pretends to know move-aware `Drop` or `MutexGuard` liveness on code that doesn't typecheck is lying.

---

## 2. Full Risk Register (`R1`–`R10`)

| ID | Risk | Severity | Why it matters | Concrete mitigation |
|---|---|---|---|---|
| **R1** | **Broken-workspace / mid-edit degradation** | High | Agents constantly edit code into temporary syntax, type, or borrowck errors. If a single typo wipes the whole graph, agents lose navigation right when they need it most. | Per-crate incremental persistence + `ra-hir` live overlay + explicit `evidence_source` (`rustc` / `ra-hir` / `prior-build` / `unavailable`). Verified by Fixture 3 `B1`–`B3`. |
| **R2** | **Cold uncompiled repo ("never built")** | High | If a user points Parseltongue at a broken repo that has never passed `cargo check`, there is no `prior-build` `rustc` snapshot for Level 2. | Serve `ra-hir` Level 1 immediately with an explicit `no_rustc_snapshot` banner; upgrade crate-by-crate as soon as individual crates pass `cargo check`. |
| **R3** | **`rustc` CLI dump / `RUSTC_BOOTSTRAP=1` format churn** | Medium | **Eliminated nightly `rustc_private` ABI linking in Proposal 3** by driving the repo’s own external `rustc` binary via `RUSTC_WRAPPER` + `RUSTC_BOOTSTRAP=1`. Text-dump syntax can still drift across major `rustc` releases. | Keep the THIR/MIR parser fail-closed (assert exact call counts) and gated by Fixtures 2 & 3; plug in an optional helper binary only if a future requirement cannot cross the CLI boundary. |
| **R4** | **User toolchain vs. collector toolchain mismatch** | Low-Medium | **Mitigated by Proposal 3:** invoking the workspace’s own `rustc` binary honors `rust-toolchain.toml` automatically. | If a repo uses an ancient MSRV or fails to compile, fall back cleanly to external `rust-analyzer` (`evidence=ra-hir`) with typed `unsupported_toolchain` / `unavailable` provenance. |
| **R5** | **`rust-analyzer` overlay latency & RAM** | Low-Medium | **Eliminated in-process `ra_ap_*` + `proc-macro-srv` ABI drift in Proposal 3** by invoking the external `rust-analyzer` binary (`lsif`/`scip` + `diagnostics`). | Scope external `rust-analyzer` calls strictly to dirty/broken crates and inactive `#[cfg]` checks; process boundaries contain RSS spikes and crashes. |
| **R6** | **`build.rs` / `OUT_DIR` provenance gaps** | Medium | Cargo tracks rebuild triggers, not line-to-line mappings from a spec file (e.g. `.proto`, register SVD) to generated Rust items. | Distinguish compiled generated span vs. `include!` site vs. build script; only claim an editable input span when explicit source-map provenance exists. |
| **R7** | **`#[cfg]` & feature-matrix blind spots** | Medium-High | A caller may only exist under `--features otel` or `target_os = "windows"`. Saying "0 callers" from a default Linux build causes real breakages. | Key every snapshot by `build_config_key` (rev, target, features); report uncovered `#[cfg]` regions (verified via `rust-analyzer` `inactive_code` in Fixture 3). |
| **R8** | **Stale reverse-impact claims ("0 callers")** | High | Even if crate A is untouched, editing crate B can add a new caller into crate A. Serving cached reverse-callers without checking workspace coverage produces false assurances. | Every reverse-impact answer must report exact crate coverage; if any dependent crate is dirty or unindexed, return `coverage=partial` alongside known callers. |
| **R9** | **Storage & query latency at 1M–10M LOC** | Medium | `v1.8.2` took ~15–20 min / 5 GB on 479 crates due to JSON-over-Turso → DuckDB copies, and `duckdb-dataset-row-reader.rs` loads & sorts all rows per query. | **Proposal 3 (TursoDB + DuckDB only):** write atomic per-crate shards directly into typed DuckDB `v2_edges` + `v2_build_coverage` tables with indexes on `(owner, relation)` and `(target, relation)`; zero 5 GB JSON copy loop; `<10 ms` offline queries including single-call `impact`. |
| **R10** | **Product adoption / value-over-incumbent risk** | High | If `rg` + `rust-analyzer` + Codebase Memory MCP answer a maintainer's review question just as fast, Parseltongue won't be used again. | Enforce the `A99` go/no-go gate: prove Candidate `04` (`?` → `From`) and the 3-maintainer held-out PR-review pilot beat incumbents on missed paths or time-to-verified-decision before expanding scope. |

---

## 3. Related documents

- [a01-objective.md](a01-objective.md) — Level 1 + Level 2 product scope and always-broken workspace requirement.
- [A03-Architecture-Proposals.md](A03-Architecture-Proposals.md) — `rustc`-first base + `rust-analyzer` surgical live overlay design.
- [A04-Fixture-3-Verification-Dataset-Strategy.md](A04-Fixture-3-Verification-Dataset-Strategy.md) — Fixture 3 (`tokio-rs/mini-redis`) verification strategy.
- [journal/001-fixture-3-dataset-tdd.md](journal/001-fixture-3-dataset-tdd.md) — Empirical `B1`/`B2`/`B3` fault-injection results.

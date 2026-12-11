# Parseltongue v2.0.3 Backlog

Trace-backed follow-ups from the `v2.0.2` 3-arm × 3-task `glm-4.7` SWE-bench run (`docs/v202/journal/002-v202-swe-benchmark-tracking.md`).

## Product Principle — Deep Work Over Token Minimalism

- **Token efficiency is NOT a constraint for deep engineering work.** Do not shrink or strip technical depth, schema documentation, or SOP guidance to chase token savings.
- Optimize for **truthfulness, semantic depth, and completeness**: give coding agents full compiler + `rust-analyzer` ground truth (calls, types, traits, references, `#[cfg]` active builds, MIR `?`/`Drop`/unwind edges) and a **deep, thorough SOP** so they can solve hard Rust bugs accurately on the first pass.

## Prioritized Items

| ID | Priority | Item | Evidence & Rationale |
|---|---|---|---|
| **V203-01** | **P0** | **Always-on `rust-analyzer lsif` graph enrichment (`v2_ra_symbols` + `v2_ra_references`)** | On clean builds we previously threw away `rust-analyzer lsif`. On `bincode #217`, `rust-analyzer lsif` emits 1,305 resolved type/trait hovers and links `serde_core::ser::Serializer` directly to **both** `src/ser/mod.rs:34` (`Serializer`) and `src/ser/mod.rs:227` (`SizeChecker`) in < 3 s. Persist these into DuckDB on every index and surface them in `parseltongue lookup` and `sql`. |
| **V203-02** | **P0** | **Deep, comprehensive `SOP.md` covering all 5 DuckDB tables & `rust-analyzer` + `rustc` workflows** | The current SOP only covers call edges (`v2_edges`). Upgrade `docs/parseltongue-sop/SOP.md` (and embedded `parseltongue sop`) with full schemas and SQL recipes for `v2_ra_symbols`, `v2_ra_references`, `v2_edges` (L1 THIR + L2 `?`/MIR `Drop`/unwind), `v2_build_coverage`, and `v2_index_metadata`. |
| **V203-03** | **P1** | **Deeper `rust-analyzer` enrichment: `diagnostics`, `unresolved-references`, and macro/trait-default audits** | Persist `rust-analyzer diagnostics` and `unresolved-references` into DuckDB for both clean (warnings/unused) and broken workspaces; add explicit overridden-vs-inherited trait-method inspection. |
| **V203-04** | **P1** | **Evaluate on compiler-only Rust SWE-bench tasks from `user2f86/rustbench`** | Benchmark against real pinned `rustbench` instances where `grep`/tree-sitter miss compiler truth (see list below). |
| **V203-05** | **P2** | **Fix `d02_broken_overlay_checks` debug timing flake & release `v2.0.3`** | `test_query_overlay_edges_offline` measures ~67 ms in debug builds vs `< 50 ms` (`V210-08`); bump `Cargo.toml` and cut a clean release. |

## Real `user2f86/rustbench` SWE-bench Candidates (Compiler-Only Bug Classes)

Verified in pinned `user2f86/rustbench` (500 Rust SWE-bench instances, commit `25020a91`):

1. **`#[cfg(feature = ...)]` / target-gated compilation:** `bincode-org__bincode-261`, `starkware-libs__cairo-4909`, `rust-lang__cc-rs-1181`
2. **Trait-impl / default-method / blanket-impl completeness:** `bincode-org__bincode-217`, `bincode-org__bincode-434`, `bincode-org__bincode-470`, `aya-rs__aya-253`
3. **Macro / derive expansion:** `dtolnay__async-trait-100`, `dtolnay__async-trait-105`, `dtolnay__async-trait-233`, `mozilla__cbindgen-293`
4. **Drop / lock / panic / hidden control flow:** `tokio-rs__bytes-361`, `aya-rs__aya-253`, `tokio-rs__axum-529`

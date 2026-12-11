# Parseltongue v2.0.4 — Engineering & TDD Progress Journal

- **Workflow:** `STUB -> RED -> GREEN -> REFACTOR` (`tdd-workflow-for-rust-stub-red-green-refactor`)
- **Quality Gates:** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, zero production `unsafe`/`unwrap`/`expect`/`panic`.

```mermaid
flowchart LR
  A[Phase 0: Discovery & Red-Team] --> B[Checkpoint 1: Schema + Features + Reindex]
  B --> C[Checkpoint 2: card + flow + cfg + trait_impls + CBM]
  C --> D[Checkpoint 3: Fixtures 1-3 + 4-Task SWE-Bench]
```

---

## Checkpoint 0 — Discovery, Schema Critique, Fixture Audit & Query-Model Red-Team (`2026-12-11`)

- **Current TDD Phase:** `PLANNING / PRE-STUB`
- **Tests Written:** None yet (design & critique complete)
- **Artifacts Committed:**
  - `docs/v204/analysis-v203-postmortem-and-schema-critique.md` (`29d366d8e`) — 7 structural DuckDB schema flaws + v2.0.3 SWE-bench postmortem.
  - `docs/v204/ideal-fixture-graphs-1-2-3.md` (`b4ec63ea0`) — manual audit of broken Fixture 1/2 symlinks & missing Fixture 3 golden tables.
  - `docs/v204/backlog.md` (`de6e3c8df`) — complete in-scope `V204-01`–`V204-08` backlog + 6-point red-team critique.
  - `docs/v204/architecture-query-model-critique.md` (`6639a84e9`) — Z.ai (`glm-4.7`, `glm-5.4`) + self critique with 30-line working & broken codebase simulations.
- **Key Architectural Decisions & Rationale:**
  1. **Add `parseltongue card <SYMBOL>` + persisted `v2_rustc_diagnostics`:** Both `glm-4.7` and `glm-5.4` exposed that 6 overlapping verbs turn the LLM into a client-side join engine and that dropping `rustc` JSON diagnostics hides borrowck errors (`E0382`) on broken repos.
  2. **Unconditional DuckDB tables + typed `features_csv` + `v2_workspace_features`/`files` + `cbm_project_name`:** Eliminates `Catalog Error` on zero-warning crates and the `bincode-475` default-feature blind spot.
  3. **Clean end-to-end re-index + 3-minute cooldown (`--cooldown-secs 180`) + manual `parseltongue reindex`:** Never mixes stale feature shards across file stamps; bypasses cooldown on first index, new `--features`, `Cargo.toml`/`Cargo.lock` edits, and `--force`/`reindex`.
  4. **Merge `rustc_thir_impl` + `ra_lsif_source_scan` in `v2_trait_impls`:** Captures macro-expanded impls (Fixture 1 `itoa`'s 12 `Sealed` impls) truthfully with explicit `evidence_source`.
- **Next Steps:**
  1. Confirm whether `parseltongue card <SYMBOL>` + persisted `v2_rustc_diagnostics` join Checkpoint 1/2.
  2. Begin **Checkpoint 1 — Phase 1: STUB** (`V204-01`, `V204-02`, `V204-03`).
- **Blockers / Open Questions:** Awaiting user go-ahead on including `parseltongue card` + `v2_rustc_diagnostics` before starting Checkpoint 1 STUB.

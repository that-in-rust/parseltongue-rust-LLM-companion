# Multi-LLM Reviews of Parseltongue SOP.md (v2.0.4 Rethink)

Three independent frontier models reviewed `docs/parseltongue-sop/SOP.md` against live behind-the-scenes behavior (verified via `codebase-memory-mcp 0.12.1` + `main.rs`) and real v2.0.3 SWE-bench failure traces (`bincode-217`, `bincode-475`, `clap-2529`, `bytes-361`).

---

## Reviewer: `glm-5.4` — Systems Architect & Rust Compiler Engineer

# SOP Review — Defects & Required Additions

## A. Technical Accuracy Defects

**A1. "Three complementary engines" — wrong count.** Ground truth: **four** concurrent jobs. The intro merges LSIF and diagnostics into one rust-analyzer entry. Split into 4 explicitly; agents must know diagnostics come from a separate timed process.

**A2. "All 5 Tables" — there are 6.** `v2_ra_diagnostics` is buried in Recipe F but missing from the schema section header and the intro's persistence claim. Rename section to "Complete DuckDB Schema (All 6 Tables)" and add `v2_ra_diagnostics` as table #5 (or #6), not a recipe afterthought.

**A3. CBM description is vague and undersells/misdescribes it.** "Fast source-level structural search" ignores that CBM builds a **graph DB with 3131+ nodes and 23 edge types**, supports `trace_path` call/data-flow tracing, and lives in a **separate store** from `.parseltongge/graph.duckdb`. State this explicitly — agents currently assume CBM data is in DuckDB.

**A4. `--ra-timeout-secs` (default 60s) undocumented.** If diagnostics time out on large workspaces, `v2_ra_diagnostics` will be partial/empty and the agent will misread "no diagnostics" as "clean code." Document the flag and the failure mode.

## B. Compiler/Analyzer/CBM Boundary Clarity Defects

**B1. Feature-scope caveat exists but is not enforced at point of use.** Recipes A, B, F query RA tables without restating they're **default-feature scope**; Recipe C/E query compiler tables without requiring a `build_config` filter check. Add a boundary table:

| Store | Engine | Feature scope | Works on broken repos? |
|---|---|---|---|
| `v2_edges`, `v2_build_coverage`, `v2_index_metadata` | rustc | exact per `--features` | No (L1 fallback only) |
| `v2_ra_*` (all 3) | rust-analyzer | **workspace default only** | Yes |
| CBM graph | codebase-memory-mcp 0.12.1 | source-level, feature-agnostic | Yes |

**B2. CBM CLI section is entirely missing — the clap-2529 failure mode.** The quick reference mentions `parseltongue cbm ...` nowhere. Add the **exact** tool list and flag syntax with a "do not guess tool names" rule: `list_projects`, `get_architecture --project <P> --aspects all`, `search_graph --project <P> --name-pattern <REGEX> [--label ...]`, `search_code --project <P> --pattern <STR> [--file-pattern <GLOB>]`, `trace_path --project <P> --function-name <FN> --direction inbound|outbound|both --mode calls|data_flow`, `get_code_snippet --project <P> --qualified-name <QN>`. Explicitly ban: `--query`, `cli <tool>`, raw JSON (deprecated), invented names like `search_pattern`.

**B3. `lookup` and `impls` absent from the quick-start decision tree.** bincode-217 proved `impls` beats grep *and* CBM (32/33→33/33) in 0.04s. The SOP must say: **trait-impl questions → `parseltongue impls` first, before CBM or SQL.**

## C. Schema Completeness Defects

**C1.** `v2_build_coverage` and `v2_index_metadata` listed as column-name soups, not tables. `v2_build_coverage` needs its role stated: **use it to verify the feature shard you're querying actually exists** (the bincode-475 fix). Add columns/types like the other tables.

**C2.** No `v2_edges` uniqueness key or join guidance (`build_config` + `owner` + `target` + `relation`?). Cross-build queries (Recipe C) silently double-count without a `build_config` discriminator rule.

**C3.** `evidence_source='prior-build'` is mentioned but never actionable. Define: stale shard from a prior `--features` run preserved in the same DB; check `v2_index_metadata.keyed features_csv` freshness **per build_config**, not globally.

## D. Provenance Honesty Defects

**D1.** Recipe C ("index default and feature-enabled builds into the same snapshot") is dangerous without the mandatory follow-up: **verify both feature sets appear in `v2_index_metadata.features_csv` and `v2_build_coverage`**. Otherwise agents trust a single-shard DB. Add: *"Before any feature-sensitive conclusion, run `SELECT features_csv, freshness FROM v2_index_metadata` and confirm your target feature is present. If absent, re-index with `--features`."* This is the exact bincode-475 18-turn burn.

**D2.** The `match_quality` rule omits the escalation path for `not_found`: RA symbols → `impls` → CBM `search_graph` → L2 MIR query. Make it a numbered fallback ladder.

## E. Missing Edge Cases

**E1. Level 2 MIR escalation (bytes-361 failure).** No recipe tells the agent: *when `lookup` finds no `direct_fn_def`, query `relation IN ('implicit_drop','unwind_cleanup','implicit_try','live_guard_at_call')` before concluding "no edge."* Add as a mandatory step; the trace gave up with 0 edits.

**E2. Feature-gated modules.** No rule: "if a symbol's file is under a `#[cfg(feature)]` module and absent from `v2_edges`, suspect feature scope before suspecting deletion."

**E3. Macros.** Intro claims macro-expanded calls are captured but gives zero verification recipe. Add: `WHERE evidence_source IN ('rustc_thir','rustc_mir') AND detail_label LIKE '%macro%'` (or document the actual label).

**E4. Broken repos.** Good caveat, but add positive guidance: use `v2_ra_diagnostics` to *find why it's broken*, RA tables for navigation, CBM for structure — never `v2_edges` L2 rows.

**E5. Diagnostics timeout** (see A4): empty `v2_ra_diagnostics` ≠ clean; check `v2_index_metadata` / re-run with higher `--ra-timeout-secs`.

## F. Structure

Per the Deep-Work Principle, drop "Quick Command Reference" → full command reference with all flags (`--force`, `--ra-timeout-secs`, `--file`, `--line`, `--limit`), and prepend a **decision tree**: impl question → `impls`; symbol → `lookup`; hidden control flow → `v2_edges` L2 SQL; diagnostics → `v2_ra_diagnostics`; structure/path tracing → `cbm trace_path`. Never exploratory blind SQL.

---

## Reviewer: `glm-5.1` — Autonomous Coding-Agent & SWE-Bench Behavioral Critic

# SOP Review: Failure Autopsy & Required v3 Design

**Core defect: this is a reference manual, not an operating procedure.** Recipes A–F are passive knowledge; agents fail in the gaps between recipes — at index time, at escalation, at termination.

## Why each agent failed

- **bincode-475 (18 turns):** `--features` is documented as optional flavor, with no feature-discovery step and no post-index coverage gate. The agent indexed default-only, `src/features/serde/` vanished from `v2_edges`, then treated absence-from-index as absence-from-codebase for 18 turns. The "feature-scope caveat" states the fact but prescribes no action.
- **clap-2529:** The SOP says `parseltongue cbm ...` and stops — no tool names, no flags, no examples. Silence → hallucinated `search_code --query`, `search_pattern`. Then no stop condition: 6 more exploratory SQL turns *after* locating the file.
- **bytes-361 (0 edits):** The `match_quality` rule routes `not_found` → RA symbols/`impls` only — never to Level 2 MIR relations or feature re-index. The tool's differentiator (drop/unwind/guard facts) is buried in optional Recipe D, and "Never guess missing L2 facts" without a *mandatory query step* licenses surrender.
- **bincode-217 (the win):** `impls` solved it in 0.04s, beating grep and CBM — trait-coverage tasks must hit `impls` first, not Recipe E.

Also fix factual drift: "All 5 Tables" (there are 6 — `v2_ra_diagnostics` lives only in section F), "three engines" (four concurrent jobs), `--ra-timeout-secs` undocumented. A reference with known errors invites guessing.

## Required operational structure

- **P0 Triage (≤2 queries):** read failing test + Cargo.toml. Classify: (a) trait-method coverage, (b) drop/unwind/`?`/lock control flow, (c) cfg/feature-gated, (d) call-site discovery. Record required features.
- **P1 Index Gate (mandatory before any graph query):** `parseltongue index <DIR> --features <F1,F2>` (triage features + default). Verify via SQL: target files present in `v2_edges.file_path` / `v2_build_coverage`; `freshness='current'`. **On-disk file missing from index = scope bug → re-index; never query the partial graph.**
- **P2 Probe ladder** (below) → **P3 edit + failing-test verify** → **P4 full regression.**

## Decision tree

1. Trait/default-method bug → `parseltongue impls <Trait> [DIR]` **FIRST** → Recipe-A SQL for all impl/ref sites.
2. `lookup` = `exact_symbol_span` → trust edges; trace via `owner`/`target`.
3. `lookup` = `file_only`/`not_found` for a provably-existing symbol → fixed escalation, in order: (i) `v2_ra_symbols`+`v2_ra_references`; (ii) `impls`; (iii) **Level 2 SQL, mandatory for any drop/unwind/lock/`?` hypothesis:** `WHERE relation IN ('implicit_drop','unwind_cleanup','live_guard_at_call','implicit_try') AND file_path LIKE '%<file>'`; (iv) feature re-index (P1); (v) `cbm search_code`. **Never stop before (v) with 0 hypotheses.**
4. cfg/feature question → Recipe C + `v2_ra_diagnostics` `inactive_code` query.
5. Cross-crate flow → `cbm trace_path --project <P> --function-name <FN> --direction both --mode calls|data_flow`.

## Failure-recovery playbooks

- **PB1 CLI error:** one failed invocation → stop guessing. Run `cbm list_projects`; use only verified tools: `get_architecture --project P --aspects all`; `search_graph --project P --name-pattern <REGEX>`; `search_code --project P --pattern <STR>`; `trace_path ...`; `get_code_snippet --project P --qualified-name <QN>`. Flag syntax only (raw JSON deprecated).
- **PB2 symbol/file missing from index:** confirm on disk → P1 re-index; never re-query the same table next turn.
- **PB3 `freshness='stale'`:** re-index before trusting `v2_edges`; RA tables are default-feature scoped — misses on feature-gated code are expected, not evidence.
- **PB4 diagnostics timeout:** re-index with `--ra-timeout-secs 180`.

## Anti-churn guardrails

- Target file/span located → read source; **≤1 further exploratory query** (clap-2529 fix).
- 2 consecutive zero-new-information turns → must switch query family (lookup→SQL→cbm) or phase.
- **Zero-edit exit forbidden:** complete all 5 rungs, then report which failed and why (bytes-361 fix).
- Caps: P0 ≤2 turns, P1 ≤3, each rung ≤2; cite `evidence_source` in every conclusion.
- Deep-Work framing: tokens are not the constraint — dead ends are. Every guardrail above kills dead ends, not depth.

---

## Reviewer: `glm-4.7` — Adversarial Red-Team & Information Architect

# Red-Team Review: SOP.md

## Factual Contradictions & Stale Claims
1. **"Three engines in parallel" is wrong — it's FOUR jobs** (rustc THIR/MIR, RA LSIF, RA diagnostics, CBM index_repository). Header bullet 3 also undersells CBM as "source-level search" when it's a **separate graph DB (3131+ nodes, 23 edge types)**.
2. **"single DuckDB database" is false** — CBM persists to its own graph DB, not `.parseltongue/graph.duckdb`.
3. **"All 5 Tables" is stale — there are 6.** `v2_ra_diagnostics` is orphaned inside Recipe F instead of the schema section. Classic drift after a table was added without updating the count.

## Missing CLI Surface (directly caused trace failures)
4. **Entire `cbm` verb family absent** — this *is* the clap-2529 root cause (agent guessed `search_code --query`, `cli search_code`, `search_pattern`). Must document exact flags: `--project`, `--aspects`, `--name-pattern` vs `--pattern`, `--function-name`, `--direction inbound|outbound|both`, `--mode calls|data_flow`, `--qualified-name`, plus the raw-JSON deprecation warning.
5. **`--ra-timeout-secs` (default 60s) undocumented** → silent partial `v2_ra_diagnostics` on large workspaces; no truthfulness rule covers timeout truncation.
6. **`--force` exists only in a comment**, never as a literal command.

## Process Gaps (map 1:1 to trace failures)
7. **bytes-361**: no escalation rule "lookup `not_found`/`file_only` → query `relation IN ('implicit_try','implicit_drop','unwind_cleanup','live_guard_at_call')`". Recipe D exists but is disconnected from the decision flow.
8. **bincode-475**: no coverage preflight — "expected symbol missing → check `v2_build_coverage.edge_count` per `build_config` → re-index with correct `--features`". Recipe C shows comparison SQL but not the fix loop.
9. **bincode-217 inversion**: "start here" promotes `lookup`, but `impls` was the 0.04s winner. Ladder must be **lookup → impls → sql → cbm → L2 MIR**.

## Risky SQL & Philosophy Conflicts
10. Recipe F omits `severity IN ('error','warning')` — the `inactive_code` exclusion lets hint-level noise through. Recipe A's `symbol_short` join conflates trait + same-named struct.
11. `LIMIT 30/40` everywhere contradicts the **Deep-Work Principle** (depth first). Policy should be: deterministic `ORDER BY` mandatory, **no LIMIT when auditing exhaustively**.
12. No read-only guardrail (`ATTACH`/`INSERT` forbidden), no explanation of `cbm_indexed`, no cross-link Recipe C ↔ F (`inactive_code` diagnostics = `#[cfg]`-disabled code).

---

# Blueprint: Deep SOP v2 (depth-preserving)

| § | Section | Exact Contents |
|---|---|---|
| 0 | **TL;DR & Artifact Map** | 4-job concurrency diagram; DuckDB (6 tables) vs separate CBM DB; L1/L2/L3 fact-level legend. |
| 1 | **Indexing Decision Matrix** | `--features` (bincode-475 case inline), `--force`, `--ra-timeout-secs` (raise >60s for large ws; timeout ⇒ partial diagnostics), post-index verification: `schema` + `freshness` + `v2_build_coverage` query. |
| 2 | **Query Escalation Ladder (normative)** | Five rungs, each with: trigger condition → command → expected output shape → next-rung rule. Rung 1 `lookup` (`match_quality` semantics), Rung 2 `impls`, Rung 3 `sql` per-table, Rung 4 `cbm`, Rung 5 L2 MIR relations. |
| 3 | **CBM Reference** | Flag-syntax table for all 5 tools; direction×mode matrix for `trace_path`; deprecated raw-JSON warning; `cbm_indexed`/`list_projects` freshness check. |
| 4 | **Complete Schema (All 6 Tables)** | Full column docs; promote `v2_ra_diagnostics` here; evidence_source enumerations; feature-scope table (rustc=per-`--features` exact, RA=default-features). |
| 5 | **Failure Playbooks** | The four SWE-bench traces as named case studies: symptom → root cause → correct command sequence. This is where depth lives. |
| 6 | **SQL Cookbook** | All current recipes plus severity-filtered diagnostics, `ref_kind` variants, cfg cross-links; rules: `ORDER BY` mandatory, no LIMIT for audits, read-only verb allowlist. |
| 7 | **Truthfulness & Provenance** | Freshness tristate, feature-scope caveat, broken-workspace "L2 unavailable — never guess," timeout-truncation rule. |
| 8 | **Anti-Pattern Register** | Guessed flags, stopping at `lookup`, grep-first, trusting `v2_edges` for unindexed features. |
| 9 | **Worked Example** | Full bincode transcript, ladder start to finish. |

**Hierarchy principle**: decision-rules *before* reference tables; every recipe tagged with its Level (L1/L2/L3) and its playbook cross-reference.

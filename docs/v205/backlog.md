# Parseltongue v2.0.5 Backlog

Follow-up items surfaced from the v2.0.4 live Fixture 1–3 audit and the 3×3 SWE-bench comparison (`clap-2529`, `bincode-475`, `bytes-361`).

---

## 1. Fix Pure Re-Export Barrel Files in `inactive_code_files`
- **Observed (Fixture 3):** `src/lib.rs` and `src/clients/mod.rs` are falsely listed in `v2_index_metadata.inactive_code_files_json` because they contain only `mod ...;` / `pub use ...;` re-exports (zero function bodies -> zero compiler edges).
- **Fix:** Exclude files whose non-comment items are purely `mod` / `use` / `extern crate` / type-alias declarations (or that have symbols/references in `v2_ra_symbols` / `v2_ra_references`) from `inactive_code_files`.
- **Acceptance:** Fixture 3 (`mini-redis`) default index reports `inactive_code_files_json = []` while Fixture 2 default index still flags `codec-core/src/serde_bridge.rs`.

## 2. Capture Zero-Call Macro-Expanded Impls in `v2_trait_impls`
- **Observed (Fixture 2):** `#[derive(CodecTag)]` generates `const fn codec_tag() -> &'static str` with zero outgoing calls, so THIR emits zero call edges and no `{impl#N}` row appears in `v2_trait_impls` (whereas `#[derive(Debug, Eq, PartialEq)]` emits call edges and does appear).
- **Fix:** Emit `{impl#N}` trait/impl discovery directly from compiler HIR/THIR impl items (or `rustc` item list) even when the method body has zero outgoing calls.
- **Acceptance:** Fixture 2 `v2_trait_impls` includes both `#[derive(CodecTag)]` macro impls for `FastCodec` and `CompactCodec` alongside `#[derive(Debug, Eq, PartialEq)]`.

## 3. Normalize Schema Label Conventions & Sync Fixture Specs
- **Observed:**
  - `v2_diagnostics.evidence_source` currently emits `"ra_diagnostics"` while the v2.0.4 spec documents `"rust_analyzer"` (paired with `"rustc"`).
  - `v2_index_metadata.features_csv` stores `"default"` for default builds while the spec documents `""`.
  - Fixture 1 `expected-6-table-spec.md` expected 0 rows in `v2_diagnostics`, whereas RA legitimately reports 1 `inactive_code` diagnostic at `src/lib.rs:63` (`#[cfg(feature = "no-panic")]`).
- **Fix:** Standardize `"rust_analyzer"` vs. `"rustc"` (or codify `"ra_diagnostics"` + `"default"` explicitly in spec & SOP) and update Fixture 1–3 `expected-6-table-spec.md` snapshots so expected and actual match 100%.

## 4. Tighter `SOP.md` SQL Cap + Hybrid `grep_search` Guidance
- **Observed (`clap-2529-C`):** After `pt_inspect`, the agent ran 7 consecutive `pt_sql` calls (T3–T9) before editing, adding ~250k tokens vs. Arm A (`grep`).
- **Fix:**
  - Add an explicit guardrail in `docs/parseltongue-sop/SOP.md`: run **at most 2 `pt_sql` calls** after `pt_inspect`, then read the target source span and apply the edit.
  - Pair Parseltongue with fast literal `grep_search` in agent harnesses for simple string/doc lookups instead of forcing SQL over literal text.

## 5. Multi-Model SWE-Bench Evaluation for `tokio-rs__bytes-361`
- **Observed (`bytes-361` Arms B & C):** On Arm C, `pt_inspect('rebuild_vec')` and `pt_inspect('promotable_odd_drop')` located the exact drop path in 0.07s on Turn 2, then `glm-4.7` returned empty completions (`content=""`, `tool_calls=[]`) across all 3 retries on Turn 4 (same on Arm B at Turn 10).
- **Fix:** Re-run the 3×3 comparison on a second model (without `glm-4.7`'s empty-completion abort behavior) and keep the fair `bincode-475` grader (`uuid`/`chrono` test dev-deps) as the standard benchmark baseline.

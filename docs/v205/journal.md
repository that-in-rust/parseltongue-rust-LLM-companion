# Parseltongue v2.0.5 — Implementation & Verification Journal

## 1. Requirements Delivered (`REQ-RUST-240.1` – `REQ-RUST-246.1`)

| Requirement | Summary | Verification |
|---|---|---|
| `REQ-RUST-240.1` | `index`/`reindex`, `inspect`, and `sql` JSON responses emit `sop_reminder` + 5–6 contextual runnable `example_queries`; `--no-hints` omits both cleanly. | `test_build_guidance_example_queries`, `test_cli_responses_include_example_queries` (all emitted SQL executed live on Fixture 1) |
| `REQ-RUST-241.1` | `parseltongue sop --install [--repo [DIR] \| --global]` atomically installs `SKILL.md` with YAML frontmatter + full `docs/parseltongue-sop/SOP.md` body; repo `.agents/skills/parseltongue-rust-navigation/SKILL.md` synchronized. | `test_skill_install_matches_embedded_sop` |
| `REQ-RUST-242.1` | Significant `docs/parseltongue-sop/SOP.md` updated with hybrid `grep` + Parseltongue guidance, max-2-SQL exploration-to-edit guardrail, `--install` and `--no-hints` CLI flags, and CI execution of every fenced SQL block. | `test_fixture3_excludes_barrel_files_inactive` (executed all 4 fenced SQL blocks live on Fixture 3) |
| `REQ-RUST-243.1` | Pure re-export barrel files (`mod`, `pub use`, `extern crate`, `type`, scalar `const` only) excluded from `inactive_code_files_json`; executable feature-gated files like Fixture 2 `serde_bridge.rs` remain flagged. | `test_classify_barrel_reexport_files`, `test_fixture3_excludes_barrel_files_inactive` (`inactive_code_files = []` on Fixture 3) |
| `REQ-RUST-244.1` | Zero-call macro-expanded impls discovered directly from cached `-Zunpretty=thir-flat` headers (`DefId(...::{impl#N}::method)` + `span:`) with zero extra `rustc` invocations. | `test_parse_thir_impl_headers`, `test_fixture2_captures_zero_call_macro_impls` (captured both `#[derive(CodecTag)]` `{impl#8}` + `{impl#9}` `codec_tag` rows) |
| `REQ-RUST-245.1` | Canonical schema labels normalized across code and fixtures: `v2_diagnostics.evidence_source = "rust_analyzer"` (paired with `"rustc"`) and default `v2_index_metadata.features_csv = ""`. | `test_normalize_ra_diagnostic_source`, `test_cli_responses_include_example_queries` |
| `REQ-RUST-246.1` | Checked-in `benchmarks/swe-bench-rust/suite.json` (6 high-differentiation tasks: `tokio-7111`, `tracing-1045`, `tracing-1252`, `tokio-6345`, `serde-2709`, `boa-667`) + `run_bench.py` with pre-flight gold-patch verification, isolated worktrees, hybrid 3-arm matrix, and trace-bucket classification. | `python3 benchmarks/swe-bench-rust/run_bench.py --list` |

## 2. Quality Gates

- `cargo fmt --check` — **PASS**
- `cargo clippy --workspace --all-targets -- -D warnings` — **PASS (0 warnings)**
- `cargo test --workspace -- --test-threads=2` — **81 / 81 PASS (0 failed)**

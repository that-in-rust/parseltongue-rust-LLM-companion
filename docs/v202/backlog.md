# Parseltongue v2.0.2 Incremental Backlog (Top 3 for the 3 SWE-bench Tasks)

Focused patch release on top of `v2.0.1`. Scoped strictly to the **3 smallest, highest-leverage fixes** that produce a measurable difference on the 3 pinned `eval02` SWE-bench tasks (`dtolnay/async-trait #227`, `bincode-org/bincode #217`, `tokio-rs/tracing #1619`) — moving arm C from `2/3` with noisy lookups to `3/3` with fast, question-answering compiler evidence.

*(Broader roadmap items remain in [`../v210/backlog.md`](../v210/backlog.md).)*

## Top 3 Fixes

| # | ID | Fix | Which SWE-bench task it moves | Concrete change | Success criterion |
|---|---|---|---|---|---|
| **1** | **V202-01** | **Index `proc-macro` targets + explicit target-skip diagnostics** | **`async-trait #227`** (currently **FAIL**, `2/3` vs `3/3` for grep & CBM) | Add `"proc-macro"` to `is_lib` in `crates/parseltongue-v2-rustc-adapter/src/rustc_thir_mir_collector.rs` and print Cargo target kind + skip reason whenever a target is skipped. | `parseltongue index .` on `async-trait` exits `0`, discovers the `proc-macro` target, and emits source-located `rustc` rows — lifting arm C to **`3/3`**. |
| **2** | **V202-02** | **Rank compiler lookups by exact symbol + span (and label file-only / absent matches)** | **`tracing #1619`** & **`bincode #217`** (currently pass, but returned `clone` instead of `downcast_raw` and `serialize_bool` instead of `SizeChecker`) | Rank exact owner/callee symbol + source line/span matches first in lookup results; explicitly tag fallback hits as `match_quality: "file_only"` and report when a queried type or inherited trait-default method has no direct call edges. | On `tracing #1619` and `bincode #217`, the top returned row directly answers the asked symbol/span (or explicitly reports absence instead of returning unrelated functions). |
| **3** | **V202-03** | **Minimalist workspace stamp (`mtime + count + features + rustc_ver`) + compact SOP default** | **All 3 tasks** (prevents repeat-index stalls and the 71k–78k token SOP/query loops seen in `eval02`) | Store a ~15-line stdlib workspace stamp (`max_mtime`, `file_count` over `*.rs`/`Cargo.toml`/`Cargo.lock`/`.cargo/config.toml`, plus `features` and `rustc -V`) in `v2_build_coverage`: skip unchanged `rustc` runs in ~2 ms on `parseltongue index` and emit `freshness: "stale"` on `parseltongue sql` after edits. Default `agent_sop` to short reference (`PARSELTONGUE_SOP=full` opt-in). | Repeat `parseltongue index .` on an unchanged repo finishes in **< 50 ms** (`reused: true`), edits immediately flag `stale: true` on `sql`, and arm C token/turn overhead drops sharply across all 3 tasks. |

## Verification Plan (One-Change-at-a-Time)

1. Implement **V202-01**, **V202-02**, **V202-03** with TDD and full workspace quality gates (`cargo fmt`, `cargo clippy -D warnings`, `cargo test`).
2. Re-run the 3 pinned `eval02` SWE-bench tasks (`async-trait #227`, `bincode #217`, `tracing #1619`) with the traced runner and compare:
   - **Pass rate:** `2/3` → `3/3`
   - **Evidence usefulness:** % of compiler lookups that directly answer the asked symbol/span vs. `file_only`
   - **Cost:** total tokens, turns, and repeat `index` time per task

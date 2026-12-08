# A04 · Fixture 3 Verification Dataset Strategy (`tokio-rs/mini-redis`)

Target-dataset-first blueprint for freezing **Fixture 3** before writing the `v2.0` `rustc`-first + `rust-analyzer` live-overlay producer. Follows the same oracle-backwards discipline established in [Fixture 1](../../../test-fixtures/fixture-1/README.md) and [Fixture 2](../../../test-fixtures/fixture-2/README.md), extended to every Level 1, Level 2, and always-broken requirement in [`a01-objective.md`](./a01-objective.md).

---

## 1. Pinned Input & Provenance

| Field | Value |
|---|---|
| **Repository** | `https://github.com/tokio-rs/mini-redis` (MIT) |
| **Vendored path** | `test-fixtures/fixture-3/mini-redis/` |
| **Pinned commit** | `3d93b42bc363220f85af4fc9e1bebd35b588a4a3` (2026-04-15, crate `v0.4.1`) |
| **Scope** | 20 Rust files under `src/` (**3,635 LOC**): `lib` + 2 binaries (`mini-redis-cli`, `mini-redis-server`) |
| **Provenance manifest** | `test-fixtures/fixture-3/SOURCE.json` (`Cargo.toml` SHA-256 + sorted `src/*.rs` tree SHA-256) |
| **Build matrix** | (1) Default features (`--no-default-features`, Linux x86-64, pinned nightly `rustc`); (2) `--features otel` for cross-build `#[cfg]` diff |

**Why `mini-redis` (and not `itoa` alone):** `itoa` (Fixtures 1 & 2) is a 2-file `no_std` leaf crate with zero `?` error conversions, zero `Drop`/unwind cleanup, zero `async`/`.await`, zero lock guards, zero `dyn Trait`, and zero feature flags. We keep `itoa` as the Level 1 leaf-crate regression baseline and use `mini-redis` as the primary Level 1 + Level 2 + broken-workspace verification fixture.

---

## 2. Ground-Truth Inventory of Real Sites in `mini-redis`

Every target-dataset slice maps directly to verified sites already present in `test-fixtures/fixture-3/mini-redis/src/`:

| Capability (`a01-objective.md`) | Real sites in pinned `mini-redis` | What the frozen dataset asserts |
|---|---|---|
| **L1 · Exact calls, generics, traits & multi-target roots** | `src/lib.rs`, `src/bin/cli.rs`, `src/bin/server.rs`, `src/clients/{client,blocking_client,buffered_client}.rs`, `src/cmd/*.rs` | Exact resolved `DefId` / canonical path + byte span per call site, distinguishing `lib` vs `bin` roots and generic instantiations (`ToSocketAddrs`, `Into<Bytes>`, `Future`). |
| **L1 · Macros & proc-macros with editable origins** | `tokio::select!` (`src/db.rs:357`, `src/server.rs:160, 324`), `#[derive(Parser)]` (`clap`), `#[tracing::instrument]`, `async_stream::stream!` | Generated items/calls carry both compiler expansion provenance **and** editable call-site/argument byte spans (via RA `hir-expand` where `rustc` collapses spans). |
| **L1 · Feature & `#[cfg]` selection** | Optional `otel` feature (`Cargo.toml`: `opentelemetry`, `tracing-opentelemetry`) | Cross-build diff between default build and `--features otel` cleanly separates active vs. `cfg_inactive` items/edges without silently dropping either. |
| **L2 · Implicit `?` → `From` chains** | **87 `?` sites** across 15 files (`src/connection.rs`: 20, `src/frame.rs`: 17, `src/clients/client.rs`: 12) + 6 `impl From<...>` (`src/parse.rs:126, 132`; `src/frame.rs:278, 284, 290, 296`) | Every `?` emits `Try::branch`, `FromResidual::from_residual`, and concrete `From<E>::from` (or typed `unresolved_reason` when generic). |
| **L2 · Move-aware `Drop` & explicit-drop negative cases** | `impl Drop for DbDropGuard` (`src/db.rs:113`), explicit `drop(state)` (`src/db.rs:212, 282`), `drop(notify_shutdown)` / `drop(shutdown_complete_tx)` / `drop(permit)` (`src/server.rs:189, 191, 266`) | Proves **both positive and negative** drop truthfulness: scope-exit implicit `Drop` on unmoved values, **no** false scope-exit `Drop` after explicit `drop(state)` / move, plus panic-unwind cleanup edges. |
| **L2 · Lock guards across calls & `.await`** | 7 `std::sync::Mutex::lock()` sites (`src/db.rs:150, 159, 229, 257, 276, 291, 329`) | Records which synchronous calls execute while `MutexGuard` is live, and proves `state` is **not** live across `.await` at `src/db.rs:212, 282` because of `drop(state)`. |
| **L2 · Closed-world `dyn Trait` unsizing & vtables** | `Pin<Box<dyn Stream<Item = Bytes> + Send>>` (`src/cmd/subscribe.rs:33`), `Box<dyn std::error::Error + Send + Sync>` (`src/lib.rs:68`) | Captures every `Unsize` coercion site and concrete underlying type entering the trait object in this build. |
| **Always-broken workspace overlay** | Scripted fault-injection overlays applied to a copy of `mini-redis` (never mutating the clean snapshot) | (1) Type error in `src/cmd/get.rs` → `src/db.rs`, `src/frame.rs`, `src/connection.rs` keep `rustc` facts; broken body reports `evidence=ra-hir` / `unbuilt`. (2) Syntax error in `src/server.rs` → prior-build facts carry explicit `stale` coverage rather than disappearing. |

---

## 3. Dataset Artifacts to Freeze (`test-fixtures/fixture-3/expected-dataset/`)

We freeze **5 machine-verifiable JSONL/JSON files** (all keyed by `(build_config_key, owner_item, relative_file_path, byte_span, expansion_context)`):

1. **`manifest.json`** — `SOURCE.json` digests, pinned `rustc --version --verbose`, target triple, Cargo features, `Cargo.lock` SHA-256, and per-stage coverage summary.
2. **`l1-calls-and-items.jsonl`** — Compiler-grounded Level 1 declarations, exact calls, trait impl selections, and `#[cfg]` availability (generated from `rustc` THIR/MIR + typeck, matching Fixture 2's header+row convention).
3. **`l2-implicit-try.jsonl`** — All 87 `?` sites with exact `Try::branch` / `FromResidual` / concrete `From<E>::from` (or typed `unresolved_reason`).
4. **`l2-drop-guards-vtables.jsonl`** — Curated + compiler-verified expected rows for: `DbDropGuard::drop`, `MutexGuard` liveness across calls (and non-liveness across `.await` after `drop(state)`), unwind cleanup edges, and `dyn Stream` / `dyn Error` unsizing sites.
5. **`broken-overlay-cases.json`** — 3 deterministic fault patches (syntax error, type error, borrowck error) with exact expected `evidence_source` (`rustc` vs `ra-hir` vs `prior-build` vs `unavailable`) and non-erasure assertions.

---

## 4. Construction & Verification Workflow (Oracle-Backwards)

1. **Step 1 — Lock the build & toolchain:** Generate and commit `Cargo.lock` inside `test-fixtures/fixture-3/mini-redis/` (or record its exact hash) and pin the exact `rustc` nightly + target triple used to produce the oracle.
2. **Step 2 — Independent compiler oracle pass (Fixture 2 style):** Run a small standalone `rustc` MIR/THIR extractor script over `mini-redis` (`lib` + `bins`, default + `--features otel`) to emit raw compiler evidence (`l1-calls-and-items.jsonl`, `l2-implicit-try.jsonl`, `l2-drop-guards-vtables.jsonl`).
3. **Step 3 — Hand-audit high-signal anchor sites:** Manually verify ~25–30 anchor sites (at least 3 per category above, including **negative assertions** like moved-out `drop(state)` not emitting a second drop or an `.await`-held-guard false positive) against source lines and byte offsets.
4. **Step 4 — Freeze & gate with `check.py` / `oracle-edge-differ-run`:** Commit the frozen JSONL files and a single command (`check.py`) that verifies source digests, compares any producer's output site-by-site (never aggregate row counts alone), and reports exact misses, extras, and `unresolved_reason` mismatches.
5. **Step 5 — Build `v2.0` backwards from Fixture 3:** Implement `parseltongue-rustc-collector`, the indexed graph store, and `parseltongue-ra-overlay` until Fixture 1 (`itoa`), Fixture 2 (`itoa` compiler check), and Fixture 3 (`mini-redis` L1 + L2 + broken overlay) all pass green.

---

## 5. Non-Negotiable Truthfulness Rules for Fixture 3

- **Site-level equality, never count-only equality:** Every check joins on `(owner, relative_path, byte_span, edge_kind, target_or_unresolved_reason)`.
- **Negative assertions are mandatory:** Must explicitly assert that `drop(state)` at `src/db.rs:212, 282` does *not* produce a live-guard-across-`.await` false positive or duplicate scope-exit drop.
- **No silent drops on broken code:** Fault-injection tests fail if a broken file silently returns empty results without `evidence_source` / `stage_coverage` metadata, or wipes clean sibling modules.
- **Offline & repeatable:** Every check runs offline against the vendored `test-fixtures/fixture-3/mini-redis/` tree and frozen JSONL oracle.

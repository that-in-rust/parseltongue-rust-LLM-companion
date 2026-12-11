# Parseltongue v2.0.4 Test Fixtures (Strict 6-Table Schema)

All three fixtures are self-contained (zero symlinks) and map directly onto the strict 6-table + 2-view schema (`v2_edges`, `v2_ra_symbols`, `v2_ra_references`, `v2_trait_impls`, `v2_diagnostics`, `v2_index_metadata`; views `v2_call_edges`, `v2_mir_control_flow`).

| Fixture | Crate / Workspace | What It Verifies | Hand-Reasoned Contract |
|---|---|---|---|
| **Fixture 1** (`test-fixtures/fixture-1/itoa/`) | `itoa-fixture` (leaf crate) | Inherent + explicit + 4 `macro_rules!`-generated `rustc_thir_macro_impl` blocks, `no-panic` feature discovery, unconditional 0-row `v2_diagnostics` gate. | [`fixture-1/expected-6-table-spec.md`](./fixture-1/expected-6-table-spec.md) |
| **Fixture 2** (`test-fixtures/fixture-2/`) | `codec-macro` + `codec-core` (2-crate workspace) | `proc-macro = true` target discovery, `Codec` overrides vs. inherited defaults, inherent `FastCodec::new`, `MutexGuard` `LiveGuardAtCall` + `?` under `--features audit`, `serde_bridge.rs` inactive-file detection (excluding `tests/smoke.rs`), `--package`, 180s cooldown, clean fresh-store `reindex`. | [`fixture-2/expected-6-table-spec.md`](./fixture-2/expected-6-table-spec.md) |
| **Fixture 3** (`test-fixtures/fixture-3/mini-redis/`) | `mini-redis 0.4.1` (async Tokio server/client) | Full 3,384-row frozen L1+L2 parity, `otel` feature manifest, `impl Drop for DbDropGuard`, `inspect src/bin/server.rs`, and broken-repo `rustc` + RA diagnostics. | [`fixture-3/expected-6-table-spec.md`](./fixture-3/expected-6-table-spec.md) |

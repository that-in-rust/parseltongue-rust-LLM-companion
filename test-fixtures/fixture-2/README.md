# Fixture 2 — Multi-Feature + Trait/Inherent Impl + Proc-Macro + Lock-Guard Workspace

Self-contained 2-crate Rust workspace (`codec-macro` + `codec-core`) with zero external dependencies, covering the core `v2.0.4` requirements:
1. `proc-macro = true` target discovery (`codec-macro`, `#[derive(CodecTag)]`).
2. Workspace trait `Codec` with `FastCodec` (inheriting default `is_compact`) and `CompactCodec` (overriding `is_compact`), plus inherent `impl FastCodec { pub fn new() }` (`{impl#0}`) and `impl Default for FastCodec`.
3. Level 2 MIR `LiveGuardAtCall` (`MutexGuard` held across `audit_log` under `--features audit`) + `ImplicitTry` (`?`).
4. Feature-gated file `codec-core/src/serde_bridge.rs` (listed in `inactive_code_files` under default features; active under `--features serde_mode`) + `codec-core/tests/smoke.rs` (verifies `tests/*.rs` is NEVER falsely listed in `inactive_code_files`).
5. Package-scoped `--package codec-core`, 180s cooldown, and clean fresh-store `reindex`.

See [`expected-6-table-spec.md`](./expected-6-table-spec.md) for the hand-reasoned 6-table contract.

# Fixture 3 · `tokio-rs/mini-redis` (Level 1 + Level 2 Verification Fixture)

Pinned, vendored snapshot of [`tokio-rs/mini-redis`](https://github.com/tokio-rs/mini-redis) at commit `3d93b42bc363220f85af4fc9e1bebd35b588a4a3` (v0.4.1, MIT license, 20 Rust files / 3,635 LOC in `src/`).

- **Provenance:** [`SOURCE.json`](./SOURCE.json)
- **v2.0.4 Strict 6-Table Contract:** [`expected-6-table-spec.md`](./expected-6-table-spec.md)
- **Relation to Fixtures 1 & 2:** Fixture 1 (`itoa-fixture`) tests leaf-crate macro impls + zero-diagnostic 6-table schema; Fixture 2 (`codec-macro` + `codec-core`) tests proc-macro, trait/inherent impls, `--features`, lock guards, and clean `reindex`; Fixture 3 (`mini-redis`) is the real-world async Tokio L1+L2 parity & broken-repo fixture.

## Frozen Verification Datasets (`expected-dataset/`)

Generated directly from pinned `rustc 1.100.0 (0ef1bc386)` THIR + elaborated MIR and cross-checked with `rust-analyzer 1.100.0` LSIF/diagnostics (zero Parseltongue code imported):

| Artifact | Contents | SHA-256 |
|---|---|---|
| `expected-dataset/manifest.json` | Toolchain + source digests + RA LSIF (11,399 vertices / 14,604 edges) & 5 `otel` `inactive_code` regions | — |
| `expected-dataset/l1-calls-and-items.jsonl` | **2,902** resolved Level 1 call rows (`lib`, `cli`, `server`, `server --features otel`) | `18a7cc6653844c2f89388c72380103bb6af0444e1aa83efccc79819ee736fda5` |
| `expected-dataset/l2-implicit-try.jsonl` | **138** Level 2 `?` (`FromResidual::from_residual`) rows | `9110631a7814a6a1485263f009e6209ceb544ebb5011d379ac62032db97056e8` |
| `expected-dataset/l2-drop-guards-vtables.jsonl` | **344** Level 2 MIR rows (157 `unwind_cleanup`, 87 `implicit_drop`, 63 `vtable_unsize`, 33 `live_guard_at_call`, 4 `negative_guard_released_before_call`) | `4f0e9b51ed6ce21ec0ef1f6a206b9fc1544afae4f40545d6226640f104ddd6c2` |
| `expected-dataset/broken-overlay-cases.json` | **3** fault cases (`syntax_error`, `type_error`, `borrowck_error`) verified with `rustc` + `rust-analyzer` | `45d1534071e630f12340170c9588660a29e1c3ce2c00c0524b1ba191fa06f716` |

### Reproducing & Verifying

```bash
python3 test-fixtures/fixture-3/check.py
```

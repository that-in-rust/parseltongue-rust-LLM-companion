# Parseltongue v2.1.2 Backlog

Source: Z.ai GLM-4.7 candid review of v2.1.0 on `hex` (`6/10`, up from `4/10` in v2.0.7).

## Scope

| ID | Priority | Requirement | Summary |
|---|---|---|---|
| `REQ-RUST-258.1` | P0 | Diagnostic filter transparency | `diag` must disclose `hidden_inactive_count` and an actionable `--include-inactive` note whenever `inactive_code` rows are filtered out, instead of silently returning `total: 0`. |
| `REQ-RUST-259.1` | P0 | Cross-shard & target-path deduplication | `callers`, `callees`, and `hazards` must deduplicate identical source sites across `build_config` shards (e.g. `lib` + `lib-test`) and strip rustc crate disambiguators (`hex[fc23]::` vs `hex[77de]::`) unless `--full` is passed, returning `build_configs: [...]`. |
| `REQ-RUST-260.1` | P0 | Feature-gate metadata & workspace `cfg --feature <F>` | Attach `feature_gates` (from preceding `#[cfg(...)]` attributes) to `impls` and `def` rows, mark inactive files explicitly (`file_active: false`) in `cfg <FILE>`, and add `parseltongue cfg --feature <F>` to list all workspace gates for feature `F` in one call. |

## Executable Spec & TDD Journal

- Spec: `docs/v212/a01-diag-dedup-cfg-executable-specs.md`
- TDD Progress Journal: `journals/v212-diag-dedup-cfg.md`

# Spec: Persistent Seconds-Based Index Cooldown Configuration    packet revision: 1   state: implementation_ready

> Authored via `default:executable-specs` and user-confirmed defaults (`default_cooldown_secs = 300`, seconds unit).
>
> - **Current Revision Observed:** `aee20fb10` (`main`; v2.0.5 implementation)
> - **Next Authorized Action:** Implement via `rust-agent-mega-01` + `STUB -> RED -> GREEN -> REFACTOR -> VERIFY`.
> - **Out of Scope:** Adding new DuckDB tables/views (strict 6-table + 2-view schema remains untouched), file-system daemon / `parseltongue watch`, or global cross-repo config.

---

## 0. Outcome & Unchanged Baseline

### Outcome
Users and coding agents can configure how frequently `parseltongue index` re-runs on code changes in **seconds** (default **`300`** seconds = 5 minutes; e.g., `1` or `0` = reindex immediately on any code change), persisted per repository in `<REPO>/.parseltongue/config.json` via `parseltongue config`.

### Unchanged Baseline
- Unchanged workspaces (`file_stamp` identical) still reuse the existing snapshot in <0.2s regardless of `cooldown_secs`.
- `Cargo.toml` / `Cargo.lock` manifest edits, `parseltongue reindex`, and `parseltongue index --force` still bypass the cooldown immediately.
- Explicit `--cooldown-secs <N>` on a single `parseltongue index` call still overrides the persisted config for that invocation only.
- `.parseltongue/.gitignore` already ignores `*`, so `.parseltongue/config.json` never pollutes `git status`.

---

## 1. Executable Requirements (`REQ-RUST-247.1` – `REQ-RUST-248.1`)

### REQ-RUST-247.1 — Typed Persistent Index Config With 300s Default (`Claim: Accepted`)
- **WHEN** `parseltongue` loads repository index configuration from `<REPO>/.parseltongue/config.json` and the file does not exist,
- **THEN** it **SHALL** return `V2WorkspaceIndexConfig { cooldown_secs: 300 }` (default **300 seconds**, constant `DEFAULT_INDEX_COOLDOWN_SECS: u64 = 300`).
- **WHEN** `parseltongue config --cooldown-secs <N> [DIR]` is invoked with a valid non-negative integer `<N>` (in seconds),
- **THEN** it **SHALL** atomically write `<DIR>/.parseltongue/config.json` (`{"cooldown_secs": <N>}`), ensure `.parseltongue/.gitignore` contains `*`, and print JSON `{ "config_path": "...", "cooldown_secs": <N>, "source": "config_file" }` with exit code `0`.
- **WHEN** `parseltongue config [DIR]` is invoked with no `--cooldown-secs` flag,
- **THEN** it **SHALL** print the effective config JSON (`"source": "config_file"` if `.parseltongue/config.json` exists, else `"source": "default"`) with exit code `0`.
- **Failure / Negative cases:**
  - Non-integer or negative `--cooldown-secs` **SHALL** exit with code `2` and leave any existing `config.json` untouched.
  - Malformed JSON in `.parseltongue/config.json` **SHALL** return a typed error (never panic) when read by `config` and fall back safely or surface a clear error.

### REQ-RUST-248.1 — Resolution Precedence & Immediate-Reindex Semantics (`Claim: Accepted`)
- **WHEN** `parseltongue index [DIR]` evaluates the routine reindex cooldown gate on a modified workspace,
- **THEN** effective `cooldown_secs` **SHALL** resolve in strict precedence order:
  1. Explicit CLI flag `--cooldown-secs <N>` (if provided on this invocation),
  2. Persisted `<DIR>/.parseltongue/config.json` `cooldown_secs` (if present),
  3. Default `DEFAULT_INDEX_COOLDOWN_SECS` (`300` seconds).
- **AND** setting `cooldown_secs` to `0` (or `1` when `age_secs >= 1`) **SHALL** reindex immediately on the next code change; setting `cooldown_secs` to `300` **SHALL** skip routine reindex while `age_secs < 300` and report `next_reindex_in_secs = 300 - age_secs`.

---

## 2. Layered Rust Architecture (L1 -> L2 -> L3)

- **L1 (`parseltongue-core-row-types`):**
  - `pub const DEFAULT_INDEX_COOLDOWN_SECS: u64 = 300;`
  - `#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)] pub struct V2WorkspaceIndexConfig { pub cooldown_secs: u64 }` with `Default` returning `300`.
- **L2 (`parseltongue-v2-rustc-adapter`):**
  - `pub fn resolve_effective_cooldown_secs(cli_override: Option<u64>, persisted: Option<&V2WorkspaceIndexConfig>) -> u64` (pure function).
  - `pub fn read_workspace_index_config(workspace_root: &Path) -> Result<Option<V2WorkspaceIndexConfig>, String>`
  - `pub fn write_workspace_index_config(workspace_root: &Path, config: &V2WorkspaceIndexConfig) -> Result<PathBuf, String>` (atomic write via `.config.json.tmp` + rename).
- **L3 (`parseltongue-cli-dispatcher-binary`):**
  - `ParsedIndexArgs.cooldown_secs: Option<u64>` (distinguishing explicit `--cooldown-secs` from omitted).
  - `parseltongue config [--cooldown-secs <SECS>] [DIR]` subcommand + updated `usage_text()` and `docs/parseltongue-sop/SOP.md`.

---

## 3. Verification Matrix

| Req ID | Test Function (Four-Word Naming) | Gate |
|---|---|---|
| `REQ-RUST-247.1` | `test_persist_workspace_cooldown_config` | `cargo test -p parseltongue-v2-rustc-adapter --test v205_l1_l2_checks` |
| `REQ-RUST-248.1` | `test_resolve_cooldown_precedence_default` | `cargo test -p parseltongue-v2-rustc-adapter --test v205_l1_l2_checks` |
| `REQ-RUST-247.1` / `248.1` | `test_cli_config_sets_cooldown_seconds` | `cargo test -p parseltongue-cli-dispatcher-binary --test v205_cli_and_skill_e2e` |

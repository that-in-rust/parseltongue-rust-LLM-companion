# Parseltongue v2.0.7 Backlog

## High Priority — `parseltongue inspect` Payload Hygiene (No Workspace-Wide Bloat)
1. **Scope `cfg_status.inactive_code_files` to matched symbol/file only:**
   - Stop dumping all workspace inactive files (e.g. 98 unrelated files on `tokio`) on every `inspect` call.
   - Return only `inactive_code_files` matching the queried symbol/file's `related_files`, plus compact `"workspace_inactive_file_count": N`.
2. **Deduplicate `inactive_code` between `cfg_status.inactive_regions` and `diagnostics`:**
   - `inactive_code` lints were previously pushed into **both** `cfg_status.inactive_regions` AND `diagnostics`, doubling the payload (~7.2 KB on `tracing-1045`).
   - Keep `inactive_code` entries in `cfg_status.inactive_regions` only; keep `diagnostics` focused on non-`inactive_code` compiler/analyzer diagnostics (errors, warnings).
3. **Eliminate 3× repetition of `available_features`:**
   - `cfg_status.inactive_feature_hint` previously interpolated all 37–54 workspace features **twice** (`--features <all> (available: <all>)`), `inspect` dumped `available_features` a **third** time, and `example_queries` joined all features into one giant command.
   - Cap feature examples in `inactive_feature_hint` and `example_queries` to at most 3–5 features (with total count), and replace the full `available_features` array on `inspect` with `available_feature_count` (`available_features` remains on `index`/`reindex`).

## Deferred / Follow-Up (If Needed by Real Traces)
- Explicit `--hops <H>` (default `1`) and connectivity-sorted `--limit <N>` (`0` = all) on `inspect` — only if real benchmark traces hit high-fan-in symbols (`new`, `clone`, `Drop`).
- SWE-bench runner fixes from `docs/v206/backlog.md`: surgical `git checkout HEAD -- <test_patch_paths>` before `git apply`, `--max-turns 25 --max-wall-secs 420` + fair edit-early pacing across all 3 arms, and separate reporting for ambiguous-API tasks.

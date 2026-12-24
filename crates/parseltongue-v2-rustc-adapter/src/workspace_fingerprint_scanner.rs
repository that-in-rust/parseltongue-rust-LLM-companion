//! Pure-stdlib workspace source fingerprint scanner and snapshot freshness evaluator (L2).

use parseltongue_core_row_types::{
    SnapshotFreshnessState, V2CooldownEvaluationResult, V2IndexMetadataRecord, WorkspaceFileStamp,
};
use parseltongue_table_store_traits::{V2StoreQueryError, WorkspaceFingerprintProvider};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::UNIX_EPOCH;

#[derive(Clone, Copy, Debug, Default)]
pub struct StdlibWorkspaceFingerprintScanner;

impl WorkspaceFingerprintProvider for StdlibWorkspaceFingerprintScanner {
    fn compute_workspace_file_stamp(
        &self,
        workspace_root: &Path,
    ) -> Result<WorkspaceFileStamp, V2StoreQueryError> {
        compute_workspace_file_stamp(workspace_root)
    }
}

fn should_skip_directory(dir_name: &str) -> bool {
    matches!(
        dir_name,
        "target" | ".git" | ".parseltongue" | "node_modules" | ".ref"
    ) || (dir_name.starts_with('.') && dir_name != ".cargo")
}

fn is_tracked_workspace_file(path: &Path) -> bool {
    if path.extension().and_then(|e| e.to_str()) == Some("rs") {
        return true;
    }
    let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if matches!(file_name, "Cargo.toml" | "Cargo.lock") {
        return true;
    }
    if matches!(file_name, "config.toml" | "config")
        && path
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            == Some(".cargo")
    {
        return true;
    }
    false
}

/// Zero-subprocess pure-stdlib fingerprint over workspace Rust and Cargo build inputs.
pub fn compute_workspace_file_stamp(
    workspace_root: &Path,
) -> Result<WorkspaceFileStamp, V2StoreQueryError> {
    if !workspace_root.exists() {
        return Err(V2StoreQueryError::DatasetNotFound {
            detail: format!(
                "workspace directory not found: {}",
                workspace_root.display()
            ),
        });
    }
    let mut stack: Vec<PathBuf> = vec![workspace_root.to_path_buf()];
    let mut stamp = WorkspaceFileStamp::default();

    while let Some(dir) = stack.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(rd) => rd,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_symlink() {
                continue;
            }
            if file_type.is_dir() {
                if let Some(name) = path.file_name().and_then(|n| n.to_str())
                    && !should_skip_directory(name)
                {
                    stack.push(path);
                }
                continue;
            }
            if !file_type.is_file() || !is_tracked_workspace_file(&path) {
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            stamp.file_count = stamp.file_count.saturating_add(1);
            stamp.total_bytes = stamp.total_bytes.saturating_add(meta.len());
            if let Ok(modified) = meta.modified()
                && let Ok(dur) = modified.duration_since(UNIX_EPOCH)
            {
                let nanos = dur.as_nanos();
                if nanos > stamp.max_mtime_ns {
                    stamp.max_mtime_ns = nanos;
                }
            }
        }
    }
    Ok(stamp)
}

pub fn evaluate_snapshot_freshness_state(
    stored: Option<&V2IndexMetadataRecord>,
    live: &WorkspaceFileStamp,
) -> SnapshotFreshnessState {
    let Some(meta) = stored else {
        return SnapshotFreshnessState::Unavailable;
    };
    if meta.freshness == SnapshotFreshnessState::Unavailable {
        SnapshotFreshnessState::Unavailable
    } else if meta.freshness == SnapshotFreshnessState::Current && &meta.file_stamp == live {
        SnapshotFreshnessState::Current
    } else {
        SnapshotFreshnessState::Stale
    }
}

pub fn evaluate_workspace_metadata_freshness(
    records: &[V2IndexMetadataRecord],
    live: &WorkspaceFileStamp,
) -> SnapshotFreshnessState {
    // A query spans all retained configurations. A current build cannot vouch
    // for stale rows in another shard.
    let mut result = SnapshotFreshnessState::Unavailable;
    for record in records {
        match evaluate_snapshot_freshness_state(Some(record), live) {
            SnapshotFreshnessState::Stale => return SnapshotFreshnessState::Stale,
            SnapshotFreshnessState::Current => result = SnapshotFreshnessState::Current,
            SnapshotFreshnessState::Unavailable => {}
        }
    }
    result
}

pub fn read_current_rustc_version() -> String {
    Command::new("rustc")
        .arg("-V")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown".to_string())
}

pub fn read_optional_git_revision(workspace_root: &Path) -> Option<String> {
    if !workspace_root.join(".git").exists() {
        return None;
    }
    Command::new("git")
        .arg("-C")
        .arg(workspace_root)
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Collect relative paths of all on-disk `.rs` files in the workspace.
pub fn collect_workspace_rs_files(workspace_root: &Path) -> Result<Vec<String>, V2StoreQueryError> {
    if !workspace_root.exists() {
        return Err(V2StoreQueryError::DatasetNotFound {
            detail: format!(
                "workspace directory not found: {}",
                workspace_root.display()
            ),
        });
    }
    let mut stack: Vec<PathBuf> = vec![workspace_root.to_path_buf()];
    let mut files: Vec<String> = Vec::new();
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                if let Some(name) = path.file_name().and_then(|n| n.to_str())
                    && !should_skip_directory(name)
                {
                    stack.push(path);
                }
                continue;
            }
            if ft.is_file()
                && path.extension().and_then(|e| e.to_str()) == Some("rs")
                && let Ok(rel) = path.strip_prefix(workspace_root)
            {
                files.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    files.sort();
    Ok(files)
}

/// Compute max mtime across `Cargo.toml` and `Cargo.lock` manifests (0 if none).
pub fn compute_manifest_max_mtime_ns(workspace_root: &Path) -> u128 {
    let mut stack: Vec<PathBuf> = vec![workspace_root.to_path_buf()];
    let mut max_ns: u128 = 0;
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                if let Some(name) = path.file_name().and_then(|n| n.to_str())
                    && !should_skip_directory(name)
                {
                    stack.push(path);
                }
                continue;
            }
            if ft.is_file()
                && let Some(fname) = path.file_name().and_then(|n| n.to_str())
                && matches!(fname, "Cargo.toml" | "Cargo.lock")
                && let Ok(meta) = entry.metadata()
                && let Ok(modified) = meta.modified()
                && let Ok(dur) = modified.duration_since(UNIX_EPOCH)
            {
                max_ns = max_ns.max(dur.as_nanos());
            }
        }
    }
    max_ns
}

/// Evaluate the 3-minute re-index cooldown policy.
pub fn evaluate_reindex_cooldown_gate(
    existing_meta: Option<&V2IndexMetadataRecord>,
    live_stamp: &WorkspaceFileStamp,
    live_manifest_mtime_ns: u128,
    now_epoch_ms: u64,
    cooldown_secs: u64,
    force: bool,
    modified_files: Vec<String>,
) -> V2CooldownEvaluationResult {
    if force || cooldown_secs == 0 {
        return V2CooldownEvaluationResult::RunIndex;
    }
    let Some(meta) = existing_meta else {
        return V2CooldownEvaluationResult::RunIndex;
    };
    if meta.freshness != SnapshotFreshnessState::Current || &meta.file_stamp == live_stamp {
        return V2CooldownEvaluationResult::RunIndex;
    }
    if live_manifest_mtime_ns > 0 && live_manifest_mtime_ns > meta.manifest_mtime_ns {
        return V2CooldownEvaluationResult::RunIndex;
    }
    let age_secs = now_epoch_ms.saturating_sub(meta.indexed_at_epoch_ms) / 1000;
    if age_secs >= cooldown_secs {
        V2CooldownEvaluationResult::RunIndex
    } else {
        V2CooldownEvaluationResult::SkipCooldown {
            age_secs,
            next_reindex_in_secs: cooldown_secs.saturating_sub(age_secs),
            modified_files,
        }
    }
}

/// Pure precedence resolver for effective routine re-index cooldown in seconds (`REQ-RUST-248.1`):
/// explicit CLI flag > persisted `.parseltongue/config.json` > `DEFAULT_INDEX_COOLDOWN_SECS` (300s).
pub fn resolve_effective_cooldown_secs(
    cli_override: Option<u64>,
    persisted: Option<&parseltongue_core_row_types::V2WorkspaceIndexConfig>,
) -> u64 {
    cli_override
        .or_else(|| persisted.map(|cfg| cfg.cooldown_secs))
        .unwrap_or(parseltongue_core_row_types::DEFAULT_INDEX_COOLDOWN_SECS)
}

/// Read `<workspace_root>/.parseltongue/config.json` if present (`REQ-RUST-247.1`).
pub fn read_workspace_index_config(
    workspace_root: &Path,
) -> Result<Option<parseltongue_core_row_types::V2WorkspaceIndexConfig>, String> {
    let path = workspace_root.join(".parseltongue").join("config.json");
    if !path.exists() {
        return Ok(None);
    }
    let raw = std::fs::read_to_string(&path)
        .map_err(|err| format!("failed reading {}: {err}", path.display()))?;
    let val: serde_json::Value = serde_json::from_str(&raw)
        .map_err(|err| format!("malformed config JSON in {}: {err}", path.display()))?;
    let cooldown_secs = val
        .get("cooldown_secs")
        .and_then(serde_json::Value::as_u64)
        .ok_or_else(|| format!("missing or invalid `cooldown_secs` in {}", path.display()))?;
    Ok(Some(parseltongue_core_row_types::V2WorkspaceIndexConfig {
        cooldown_secs,
    }))
}

/// Atomically persist `<workspace_root>/.parseltongue/config.json` (`REQ-RUST-247.1`).
pub fn write_workspace_index_config(
    workspace_root: &Path,
    config: &parseltongue_core_row_types::V2WorkspaceIndexConfig,
) -> Result<std::path::PathBuf, String> {
    let dir = workspace_root.join(".parseltongue");
    std::fs::create_dir_all(&dir)
        .map_err(|err| format!("failed creating {}: {err}", dir.display()))?;
    let gitignore = dir.join(".gitignore");
    if !gitignore.exists() {
        std::fs::write(&gitignore, "*\n")
            .map_err(|err| format!("failed writing {}: {err}", gitignore.display()))?;
    }
    let path = dir.join("config.json");
    let tmp = dir.join(".config.json.tmp");
    let body = serde_json::to_string_pretty(&serde_json::json!({
        "cooldown_secs": config.cooldown_secs,
    }))
    .map_err(|err| format!("failed serializing config: {err}"))?;
    std::fs::write(&tmp, format!("{body}\n"))
        .map_err(|err| format!("failed writing {}: {err}", tmp.display()))?;
    if let Err(err) = std::fs::rename(&tmp, &path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("failed committing {}: {err}", path.display()));
    }
    Ok(path)
}

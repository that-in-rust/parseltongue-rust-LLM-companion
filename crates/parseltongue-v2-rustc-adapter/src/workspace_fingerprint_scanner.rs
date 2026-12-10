//! Pure-stdlib workspace source fingerprint scanner and snapshot freshness evaluator (L2).

use parseltongue_core_row_types::{
    SnapshotFreshnessState, V2IndexMetadataRecord, WorkspaceFileStamp,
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
    if meta.freshness == SnapshotFreshnessState::Current && &meta.file_stamp == live {
        SnapshotFreshnessState::Current
    } else {
        SnapshotFreshnessState::Stale
    }
}

pub fn evaluate_workspace_metadata_freshness(
    records: &[V2IndexMetadataRecord],
    live: &WorkspaceFileStamp,
) -> SnapshotFreshnessState {
    if records.is_empty() {
        return SnapshotFreshnessState::Unavailable;
    }
    if records.iter().any(|meta| {
        evaluate_snapshot_freshness_state(Some(meta), live) == SnapshotFreshnessState::Current
    }) {
        SnapshotFreshnessState::Current
    } else {
        SnapshotFreshnessState::Stale
    }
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

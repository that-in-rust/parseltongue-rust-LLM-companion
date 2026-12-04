#![allow(clippy::unwrap_used, dead_code, unused_variables)]

use std::path::{Path, PathBuf};

fn build_external_repo_dataset(repo_dir: &Path, work_dir: &Path) -> PathBuf {
    todo!("run map-workspace-full-run, export-published-stage-rows, and loader on external repo")
}

#[test]
fn test_index_query_external_repo() {
    let _ = build_external_repo_dataset(Path::new("."), Path::new("."));
}

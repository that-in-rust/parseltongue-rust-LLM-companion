#![allow(clippy::unwrap_used, dead_code, unused_variables)]

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

const EXTERNAL_HECK_REPO_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../test-fixtures/test-repos/heck"
);

fn build_external_repo_dataset(repo_dir: &Path, work_dir: &Path) -> PathBuf {
    todo!("run map-workspace-full-run, export-published-stage-rows, and loader on external repo")
}

/// REQ-RUST-503.0: end-to-end index and query on a shallow-cloned Rust repo in
/// gitignored test-fixtures/test-repos/heck.
#[test]
fn test_index_query_external_repo() {
    let repo_dir = Path::new(EXTERNAL_HECK_REPO_PATH);
    assert!(
        repo_dir.join("Cargo.toml").is_file(),
        "shallow-clone heck into test-fixtures/test-repos/heck per test-fixtures/README.md"
    );
    let work_dir =
        std::env::temp_dir().join(format!("parseltongue-ext-heck-{}", std::process::id()));
    let dataset_path = build_external_repo_dataset(repo_dir, &work_dir);

    let query_binary = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/release/parseltongue-graph-query-commands");
    let search_out = Command::new(&query_binary)
        .args([
            "search",
            "--dataset-file-path",
            dataset_path.to_str().unwrap(),
            "--query",
            "transform",
        ])
        .output()
        .unwrap();
    assert!(search_out.status.success());
    let search_doc: Value = serde_json::from_slice(&search_out.stdout).unwrap();
    let results = search_doc["results"].as_array().unwrap();
    assert!(
        !results.is_empty(),
        "expected heck::transform in search results"
    );
    assert!(
        results
            .iter()
            .all(|row| !row["key"].as_str().unwrap().starts_with("itoa::")),
        "external repo dataset must not contain itoa:: keys"
    );
    let transform_key = results[0]["key"].as_str().unwrap().to_owned();

    let callers_out = Command::new(&query_binary)
        .args([
            "callers",
            "--dataset-file-path",
            dataset_path.to_str().unwrap(),
            "--entity",
            &transform_key,
            "--hops",
            "2",
        ])
        .output()
        .unwrap();
    assert!(callers_out.status.success());
    let callers_doc: Value = serde_json::from_slice(&callers_out.stdout).unwrap();
    assert!(
        callers_doc["result_count"].as_u64().unwrap() > 0,
        "expected heck case-conversion functions to call transform"
    );

    let callees_out = Command::new(&query_binary)
        .args([
            "callees",
            "--dataset-file-path",
            dataset_path.to_str().unwrap(),
            "--entity",
            &transform_key,
        ])
        .output()
        .unwrap();
    assert!(callees_out.status.success());
}

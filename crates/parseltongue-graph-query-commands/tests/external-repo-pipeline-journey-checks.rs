#![allow(clippy::unwrap_used)]

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

const WORKSPACE_ROOT_DIRECTORY_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
const TEST_REPOS_DIRECTORY_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../test-fixtures/test-repos"
);

struct ExternalRepoFixtureSpec {
    repo_name: &'static str,
    search_query: &'static str,
    min_callers_count: u64,
}

struct TemporaryDirectoryGuard {
    directory_path: PathBuf,
}

impl Drop for TemporaryDirectoryGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory_path);
    }
}

fn require_command_success(step: &str, output: Output) -> Output {
    assert!(
        output.status.success(),
        "{step} failed with status {:?}: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

fn build_external_repo_dataset(repo_dir: &Path, work_dir: &Path) -> PathBuf {
    fs::create_dir_all(work_dir).unwrap();
    let store_path = work_dir.join("external-stage.db");
    let nodes_path = work_dir.join("external-nodes.json");
    let edges_path = work_dir.join("external-edges.json");
    let dataset_path = work_dir.join("external-graph.duckdb");

    let mapper_binary =
        Path::new(WORKSPACE_ROOT_DIRECTORY_PATH).join("target/release/parseltongue");
    let loader_binary = Path::new(WORKSPACE_ROOT_DIRECTORY_PATH)
        .join("target/release/parseltongue-graph-dataset-loader");

    require_command_success(
        "map-workspace-full-run",
        Command::new(&mapper_binary)
            .args([
                "map-workspace-full-run",
                "--workspace-root-path-value",
                repo_dir.to_str().unwrap(),
                "--workspace-store-file-path",
                store_path.to_str().unwrap(),
                "--worker-thread-count-value",
                "2",
                "--mapping-final-stage-kind",
                "full-item-dependency-graph",
                "--sysroot-source-scope-kind",
                "declarations",
            ])
            .output()
            .unwrap(),
    );

    for (table_name, output_path) in [
        ("item-effective-visibility-records", &nodes_path),
        ("edge-evidence-record-table", &edges_path),
    ] {
        let output = require_command_success(
            table_name,
            Command::new(&mapper_binary)
                .args([
                    "export-published-stage-rows",
                    "--workspace-store-file-path",
                    store_path.to_str().unwrap(),
                    "--stage-owned-table-name",
                    table_name,
                ])
                .output()
                .unwrap(),
        );
        fs::write(output_path, output.stdout).unwrap();
    }

    require_command_success(
        "parseltongue-graph-dataset-loader",
        Command::new(&loader_binary)
            .args([
                "--node-export-file-path",
                nodes_path.to_str().unwrap(),
                "--edge-export-file-path",
                edges_path.to_str().unwrap(),
                "--dataset-output-file-path",
                dataset_path.to_str().unwrap(),
            ])
            .output()
            .unwrap(),
    );

    dataset_path
}

fn verify_external_repo_pipeline(spec: &ExternalRepoFixtureSpec) {
    let repo_dir = Path::new(TEST_REPOS_DIRECTORY_PATH).join(spec.repo_name);
    assert!(
        repo_dir.join("Cargo.toml").is_file(),
        "shallow-clone {} into test-fixtures/test-repos/{} per test-fixtures/README.md",
        spec.repo_name,
        spec.repo_name
    );
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let guard = TemporaryDirectoryGuard {
        directory_path: std::env::temp_dir().join(format!(
            "parseltongue-ext-{}-{}-{timestamp}",
            spec.repo_name,
            std::process::id()
        )),
    };
    let dataset_path = build_external_repo_dataset(&repo_dir, &guard.directory_path);

    let query_binary = Path::new(WORKSPACE_ROOT_DIRECTORY_PATH)
        .join("target/release/parseltongue-graph-query-commands");
    let search_out = require_command_success(
        "search",
        Command::new(&query_binary)
            .args([
                "search",
                "--dataset-file-path",
                dataset_path.to_str().unwrap(),
                "--query",
                spec.search_query,
            ])
            .output()
            .unwrap(),
    );
    let search_doc: Value = serde_json::from_slice(&search_out.stdout).unwrap();
    assert_eq!(search_doc["schema_version"].as_u64(), Some(1));
    let results = search_doc["results"].as_array().unwrap();
    assert!(
        !results.is_empty(),
        "expected search results for '{}' in {}",
        spec.search_query,
        spec.repo_name
    );
    assert!(
        results
            .iter()
            .all(|row| !row["key"].as_str().unwrap().starts_with("itoa::")),
        "external repo dataset {} must not contain itoa:: keys",
        spec.repo_name
    );
    let top_key = results[0]["key"].as_str().unwrap().to_owned();

    let callers_out = require_command_success(
        "callers",
        Command::new(&query_binary)
            .args([
                "callers",
                "--dataset-file-path",
                dataset_path.to_str().unwrap(),
                "--entity",
                &top_key,
                "--hops",
                "2",
            ])
            .output()
            .unwrap(),
    );
    let callers_doc: Value = serde_json::from_slice(&callers_out.stdout).unwrap();
    assert_eq!(callers_doc["schema_version"].as_u64(), Some(1));
    assert_eq!(callers_doc["entity"].as_str(), Some(top_key.as_str()));
    assert!(
        callers_doc["result_count"].as_u64().unwrap() >= spec.min_callers_count,
        "expected at least {} callers for {} in {}",
        spec.min_callers_count,
        top_key,
        spec.repo_name
    );

    let callees_out = require_command_success(
        "callees",
        Command::new(&query_binary)
            .args([
                "callees",
                "--dataset-file-path",
                dataset_path.to_str().unwrap(),
                "--entity",
                &top_key,
            ])
            .output()
            .unwrap(),
    );
    let callees_doc: Value = serde_json::from_slice(&callees_out.stdout).unwrap();
    assert_eq!(callees_doc["schema_version"].as_u64(), Some(1));
    assert_eq!(callees_doc["entity"].as_str(), Some(top_key.as_str()));
}

/// REQ-RUST-503.0: end-to-end index and query on a shallow-cloned Rust repo in
/// gitignored test-fixtures/test-repos/heck.
#[test]
fn test_index_query_external_repo() {
    verify_external_repo_pipeline(&ExternalRepoFixtureSpec {
        repo_name: "heck",
        search_query: "transform",
        min_callers_count: 1,
    });
}

/// End-to-end index and query across the other four planned <5,000 LOC Rust
/// repositories in gitignored test-fixtures/test-repos/.
#[test]
fn test_index_query_four_fixtures() {
    let fixtures = [
        ExternalRepoFixtureSpec {
            repo_name: "cfg-if",
            search_query: "cfg_if",
            min_callers_count: 0,
        },
        ExternalRepoFixtureSpec {
            repo_name: "fnv",
            search_query: "FnvHasher",
            min_callers_count: 0,
        },
        ExternalRepoFixtureSpec {
            repo_name: "scopeguard",
            search_query: "guard",
            min_callers_count: 0,
        },
        ExternalRepoFixtureSpec {
            repo_name: "hex",
            search_query: "encode",
            min_callers_count: 0,
        },
    ];
    for spec in &fixtures {
        verify_external_repo_pipeline(spec);
    }
}

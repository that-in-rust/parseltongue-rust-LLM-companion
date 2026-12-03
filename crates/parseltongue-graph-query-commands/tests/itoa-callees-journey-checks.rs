#![allow(clippy::unwrap_used)]

use duckdb::{AccessMode, Config, Connection};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

const WORKSPACE_ROOT_DIRECTORY_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
const PINNED_ITOA_TREE_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../parseltongue-cli-dispatcher-binary/tests/pinned-itoa-source-tree"
);
const PINNED_ITOA_FILE_NAMES: [(&str, &str); 5] = [
    ("upstream-cargo-manifest-file.toml", "Cargo.toml"),
    ("qualification-cargo-lock-file.toml", "Cargo.lock"),
    ("src/lib.rs", "src/lib.rs"),
    ("src/u128_ext.rs", "src/u128_ext.rs"),
    ("benches/bench.rs", "benches/bench.rs"),
];
const EXPECTED_RUN_GENERATION_DIGEST_VALUE: &str =
    "fdbe5e29678cf49d67a28613bce3d8a37445f9e2276df595d40c097c33600eda";

struct TestTemporaryDirectoryGuard {
    directory_path: PathBuf,
}

impl Drop for TestTemporaryDirectoryGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory_path);
    }
}

struct PinnedItoaRealSourceFixture {
    _directory_guard: TestTemporaryDirectoryGuard,
    dataset_file_path: PathBuf,
}

static PINNED_ITOA_REAL_SOURCE_FIXTURE: OnceLock<PinnedItoaRealSourceFixture> = OnceLock::new();

fn create_test_temporary_directory() -> TestTemporaryDirectoryGuard {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory_path = std::env::temp_dir().join(format!(
        "parseltongue-callees-query-{}-{timestamp}",
        std::process::id()
    ));
    fs::create_dir(&directory_path).unwrap();
    TestTemporaryDirectoryGuard { directory_path }
}

fn require_successful_command_output(name: &str, output: Output) -> Output {
    assert!(
        output.status.success(),
        "{name} failed with status {:?}: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

fn read_mapper_executable_path() -> PathBuf {
    let mapper_path = std::env::var_os("PARSELTONGUE_FROZEN_EXECUTABLE_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(WORKSPACE_ROOT_DIRECTORY_PATH).join("target/release/parseltongue")
        });
    assert!(
        mapper_path.is_file(),
        "BLOCKED: mapper executable is missing at {}",
        mapper_path.display()
    );
    mapper_path
}

fn read_loader_executable_path() -> PathBuf {
    let loader_path = Path::new(WORKSPACE_ROOT_DIRECTORY_PATH)
        .join("target/release/parseltongue-graph-dataset-loader");
    assert!(
        loader_path.is_file(),
        "BLOCKED: release loader executable is missing at {}",
        loader_path.display()
    );
    loader_path
}

fn prepare_pinned_itoa_workspace(parent_directory: &Path) -> PathBuf {
    let workspace_path = parent_directory.join("itoa");
    ["src", "benches"].iter().for_each(|directory_name| {
        fs::create_dir_all(workspace_path.join(directory_name)).unwrap()
    });
    PINNED_ITOA_FILE_NAMES
        .iter()
        .for_each(|(source, destination)| {
            fs::copy(
                Path::new(PINNED_ITOA_TREE_PATH).join(source),
                workspace_path.join(destination),
            )
            .unwrap();
        });
    workspace_path
}

fn export_published_table_file(
    mapper_path: &Path,
    store_path: &Path,
    table_name: &str,
    file_path: &Path,
) {
    let output = require_successful_command_output(
        "export-published-stage-rows",
        Command::new(mapper_path)
            .args(["export-published-stage-rows", "--workspace-store-file-path"])
            .arg(store_path)
            .args(["--stage-owned-table-name", table_name])
            .output()
            .unwrap(),
    );
    fs::write(file_path, output.stdout).unwrap();
}

fn read_generated_dataset_digest(dataset_path: &Path) -> String {
    let configuration = Config::default().access_mode(AccessMode::ReadOnly).unwrap();
    let connection = Connection::open_with_flags(dataset_path, configuration).unwrap();
    connection
        .query_row(
            "SELECT run_generation_digest_value FROM full_graph_dataset_info",
            [],
            |row| row.get(0),
        )
        .unwrap()
}

fn pinned_itoa_dataset_path() -> &'static Path {
    &PINNED_ITOA_REAL_SOURCE_FIXTURE
        .get_or_init(|| {
            let directory_guard = create_test_temporary_directory();
            let directory_path = directory_guard.directory_path.clone();
            let workspace_path = prepare_pinned_itoa_workspace(&directory_path);
            let mapper_path = read_mapper_executable_path();
            let loader_path = read_loader_executable_path();
            let store_path = directory_path.join("workspace-store.db");
            let nodes_export_path = directory_path.join("full-graph-nodes.json");
            let edges_export_path = directory_path.join("full-graph-edges.json");
            let dataset_file_path = directory_path.join("full-graph-dataset.duckdb");

            require_successful_command_output(
                "map-workspace-full-run",
                Command::new(&mapper_path)
                    .args(["map-workspace-full-run", "--workspace-root-path-value"])
                    .arg(&workspace_path)
                    .arg("--workspace-store-file-path")
                    .arg(&store_path)
                    .args([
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
            export_published_table_file(
                &mapper_path,
                &store_path,
                "item-effective-visibility-records",
                &nodes_export_path,
            );
            export_published_table_file(
                &mapper_path,
                &store_path,
                "edge-evidence-record-table",
                &edges_export_path,
            );
            require_successful_command_output(
                "parseltongue-graph-dataset-loader",
                Command::new(loader_path)
                    .arg("--node-export-file-path")
                    .arg(&nodes_export_path)
                    .arg("--edge-export-file-path")
                    .arg(&edges_export_path)
                    .arg("--dataset-output-file-path")
                    .arg(&dataset_file_path)
                    .output()
                    .unwrap(),
            );
            let observed_digest = read_generated_dataset_digest(&dataset_file_path);
            assert_eq!(
                observed_digest, EXPECTED_RUN_GENERATION_DIGEST_VALUE,
                "BLOCKED: producer generation digest mismatch"
            );
            PinnedItoaRealSourceFixture {
                _directory_guard: directory_guard,
                dataset_file_path,
            }
        })
        .dataset_file_path
}

fn run_query_binary(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_parseltongue-graph-query-commands"))
        .args(arguments)
        .output()
        .unwrap()
}

/// REQ-RUST-201.0 (V-16): malformed callees request exits 2 with empty stdout and one stderr line.
#[test]
fn test_callees_command_malformed_exit_two() {
    let dataset_path = pinned_itoa_dataset_path().to_str().unwrap();
    let output = run_query_binary(&[
        "forward-callees-query-graph",
        "--dataset-file-path",
        dataset_path,
        "--entity",
        "",
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let stderr_text = String::from_utf8(output.stderr).unwrap();
    assert_eq!(stderr_text.lines().count(), 1);
    assert!(stderr_text.starts_with("malformed_request"));
}

/// REQ-RUST-202.0 (V-15): unknown entity key exits 3 with entity_not_found and search candidates.
#[test]
fn test_callees_unknown_entity_exit_three() {
    let dataset_path = pinned_itoa_dataset_path().to_str().unwrap();
    let output = run_query_binary(&[
        "callees",
        "--dataset-file-path",
        dataset_path,
        "--entity",
        "format",
    ]);
    assert_eq!(output.status.code(), Some(3));
    let stderr_text = String::from_utf8(output.stderr).unwrap();
    assert_eq!(stderr_text.lines().count(), 1);
    assert!(stderr_text.starts_with("entity_not_found"));
    let doc: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(doc["schema_version"], 1);
    assert_eq!(doc["command"], "forward-callees-query-graph");
    assert_eq!(doc["error"]["kind"], "entity_not_found");
    assert_eq!(doc["error"]["operand"], "format");
    assert_eq!(
        doc["candidates"][0]["key"],
        "itoa::src/lib.rs::Buffer::format"
    );
}

/// REQ-RUST-203.0, 205.0, 206.0, 207.0 (V-02): Buffer::format returns 5 callees in order with external metadata and target gap.
#[test]
fn test_callees_buffer_format_five_rows() {
    let dataset_path = pinned_itoa_dataset_path().to_str().unwrap();
    let output = run_query_binary(&[
        "forward-callees-query-graph",
        "--dataset-file-path",
        dataset_path,
        "--entity",
        "itoa::src/lib.rs::Buffer::format",
    ]);
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty());
    let doc: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(doc["schema_version"], 1);
    assert_eq!(doc["command"], "forward-callees-query-graph");
    assert_eq!(doc["entity"], "itoa::src/lib.rs::Buffer::format");
    assert_eq!(doc["result_count"], 5);

    let results = doc["results"].as_array().unwrap();
    let summary: Vec<(&str, i64)> = results
        .iter()
        .map(|row| {
            (
                row["target_key"].as_str().unwrap(),
                row["site"]["byte_start"].as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        vec![
            ("*mut T::cast", 3256),
            ("[T]::as_mut_ptr", 3256),
            ("itoa::src/lib.rs::private::Sealed::write", 3322),
            ("str::len", 3368),
            ("core::hint::unreachable_unchecked", 3421),
        ]
    );

    // Local trait method callee
    assert_eq!(results[2]["site"]["text_kind"], "source");
    assert_eq!(results[2]["site"]["origin"], Value::Null);
    assert_eq!(results[2]["target_out_count"], 0);
    assert_eq!(results[2]["target_out_unknown"], Value::Null);
    assert_eq!(results[2]["definition_path_claimed"], Value::Null);
    assert_eq!(
        results[2]["target_gaps"],
        serde_json::json!(["trait_method_impls_not_recorded"])
    );

    // The 4 core callees
    for index in [0, 1, 3, 4] {
        assert_eq!(results[index]["site"]["file"], "src/lib.rs");
        assert_eq!(results[index]["site"]["text_kind"], "source");
        assert_eq!(results[index]["target_out_count"], Value::Null);
        assert_eq!(
            results[index]["target_out_unknown"],
            "external_not_in_graph"
        );
        assert_eq!(results[index]["external_crate"], "core");
        assert_eq!(results[index]["definition_path_claimed"], false);
        assert!(results[index]["proof_kind"].is_string());
        assert!(results[index]["assumptions"].is_array());
        assert_eq!(results[index]["target_gaps"], serde_json::json!([]));
    }

    // Buffer::format itself has public_entry_point boundary
    let boundaries = doc["boundaries"].as_array().unwrap();
    assert_eq!(boundaries.len(), 1);
    assert_eq!(boundaries[0]["key"], "itoa::src/lib.rs::Buffer::format");
    assert_eq!(boundaries[0]["gaps"][0]["kind"], "public_entry_point");
}

/// REQ-RUST-206.0, 207.0 (V-03): private::Sealed::write has 0 callees and trait_method_impls_not_recorded boundary.
#[test]
fn test_callees_sealed_write_trait_boundary() {
    let dataset_path = pinned_itoa_dataset_path().to_str().unwrap();
    let output = run_query_binary(&[
        "forward-callees-query-graph",
        "--dataset-file-path",
        dataset_path,
        "--entity",
        "itoa::src/lib.rs::private::Sealed::write",
    ]);
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty());
    let doc: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(doc["result_count"], 0);
    assert_eq!(doc["results"].as_array().unwrap().len(), 0);

    let boundaries = doc["boundaries"].as_array().unwrap();
    assert_eq!(boundaries.len(), 1);
    assert_eq!(
        boundaries[0]["key"],
        "itoa::src/lib.rs::private::Sealed::write"
    );
    let gaps = boundaries[0]["gaps"].as_array().unwrap();
    assert_eq!(gaps.len(), 1);
    assert_eq!(gaps[0]["kind"], "trait_method_impls_not_recorded");
    assert_eq!(gaps[0]["implements_count"], 12);
    assert_eq!(gaps[0]["suggested_search"], "Sealed write");
    assert_eq!(
        gaps[0]["suggested_search_note"],
        "name search, not a graph fact"
    );
}

/// REQ-RUST-204.0: macro-expanded call sites report macro_expansion text_kind and src/lib.rs origin.
#[test]
fn test_callees_macro_expansion_site_origin() {
    let dataset_path = pinned_itoa_dataset_path().to_str().unwrap();
    let output = run_query_binary(&[
        "forward-callees-query-graph",
        "--dataset-file-path",
        dataset_path,
        "--entity",
        "itoa::src/lib.rs::<i8 as private::Sealed>::write",
    ]);
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty());
    let doc: Value = serde_json::from_slice(&output.stdout).unwrap();
    let results = doc["results"].as_array().unwrap();
    assert!(!results.is_empty());
    assert!(results.iter().all(|row| {
        let site = &row["site"];
        site["text_kind"] == "macro_expansion"
            && site["file"]
                .as_str()
                .is_some_and(|f| f.starts_with(".parseltongue/macro-source/"))
            && site["origin"]["first_token"]["file"] == "src/lib.rs"
            && site["origin"]["last_token"]["file"] == "src/lib.rs"
            && site["origin"]["first_token"]["byte_start"].is_i64()
            && site["origin"]["last_token"]["byte_end"].is_i64()
    }));
}

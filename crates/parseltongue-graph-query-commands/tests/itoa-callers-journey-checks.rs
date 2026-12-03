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
        "parseltongue-callers-query-{}-{timestamp}",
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

/// REQ-RUST-301.0 (V-16): --hops 0 and --hops 11 exit 2 with empty stdout and malformed_request stderr.
#[test]
fn test_callers_command_malformed_exit_two() {
    let dataset_path = pinned_itoa_dataset_path().to_str().unwrap();
    for bad_hops in ["0", "11"] {
        let output = run_query_binary(&[
            "reverse-callers-query-graph",
            "--dataset-file-path",
            dataset_path,
            "--entity",
            "itoa::src/u128_ext.rs::mulhi",
            "--hops",
            bad_hops,
        ]);
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        let stderr_text = String::from_utf8(output.stderr).unwrap();
        assert_eq!(stderr_text.lines().count(), 1);
        assert!(stderr_text.starts_with("malformed_request"));
    }
}

/// REQ-RUST-302.0 (V-15): suffix key Buffer::format exits 3 with entity_not_found and candidates.
#[test]
fn test_callers_unknown_entity_exit_three() {
    let dataset_path = pinned_itoa_dataset_path().to_str().unwrap();
    let output = run_query_binary(&[
        "callers",
        "--dataset-file-path",
        dataset_path,
        "--entity",
        "Buffer::format",
    ]);
    assert_eq!(output.status.code(), Some(3));
    let stderr_text = String::from_utf8(output.stderr).unwrap();
    assert_eq!(stderr_text.lines().count(), 1);
    assert!(stderr_text.starts_with("entity_not_found"));
    let doc: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(doc["schema_version"], 1);
    assert_eq!(doc["command"], "reverse-callers-query-graph");
    assert_eq!(doc["error"]["kind"], "entity_not_found");
    assert_eq!(doc["error"]["operand"], "Buffer::format");
    assert_eq!(
        doc["candidates"][0]["key"],
        "itoa::src/lib.rs::Buffer::format"
    );
}

/// REQ-RUST-303.0..306.0 (V-04, V-05): mulhi with hops 3, hops 2 (frontier 1), and hops 10 (stable).
#[test]
fn test_callers_mulhi_three_hops_and_limits() {
    let dataset_path = pinned_itoa_dataset_path().to_str().unwrap();
    let output_h3 = run_query_binary(&[
        "callers",
        "--dataset-file-path",
        dataset_path,
        "--entity",
        "itoa::src/u128_ext.rs::mulhi",
        "--hops",
        "3",
    ]);
    assert_eq!(output_h3.status.code(), Some(0));
    assert!(output_h3.stderr.is_empty());
    let doc_h3: Value = serde_json::from_slice(&output_h3.stdout).unwrap();
    assert_eq!(doc_h3["schema_version"], 1);
    assert_eq!(doc_h3["command"], "reverse-callers-query-graph");
    assert_eq!(doc_h3["hops"], 3);
    assert_eq!(doc_h3["result_count"], 3);

    let results = doc_h3["results"].as_array().unwrap();
    assert_eq!(results[0]["hop"], 1);
    assert_eq!(results[0]["key"], "itoa::src/lib.rs::div_rem_1e16");
    assert_eq!(results[1]["hop"], 2);
    assert_eq!(
        results[1]["key"],
        "itoa::src/lib.rs::<u128 as Unsigned>::fmt"
    );
    assert_eq!(results[1]["via"][0]["sites"].as_array().unwrap().len(), 2);
    assert_eq!(results[2]["hop"], 3);
    assert_eq!(
        results[2]["key"],
        "itoa::src/lib.rs::<u128 as private::Sealed>::write"
    );
    let hop3_site = &results[2]["via"][0]["sites"][0]["site"];
    assert_eq!(hop3_site["text_kind"], "macro_expansion");
    assert_eq!(hop3_site["origin"]["first_token"]["file"], "src/lib.rs");
    assert_eq!(hop3_site["origin"]["last_token"]["file"], "src/lib.rs");

    let boundaries = doc_h3["boundaries"].as_array().unwrap();
    assert_eq!(boundaries.len(), 2);
    assert_eq!(
        boundaries[0]["key"],
        "itoa::src/lib.rs::<u128 as Unsigned>::fmt"
    );
    assert_eq!(
        boundaries[0]["gaps"][0]["kind"],
        "trait_impl_member_dispatch_not_recorded"
    );
    assert_eq!(
        boundaries[1]["key"],
        "itoa::src/lib.rs::<u128 as private::Sealed>::write"
    );
    let hop3_gap_kinds: Vec<&str> = boundaries[1]["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|gap| gap["kind"].as_str().unwrap())
        .collect();
    assert_eq!(
        hop3_gap_kinds,
        vec![
            "not_reached_by_calls",
            "trait_impl_member_dispatch_not_recorded",
        ]
    );
    assert_eq!(doc_h3["hop_limit"]["reached"], false);
    assert_eq!(doc_h3["hop_limit"]["total"], 0);

    // V-05: hops 2
    let output_h2 = run_query_binary(&[
        "callers",
        "--dataset-file-path",
        dataset_path,
        "--entity",
        "itoa::src/u128_ext.rs::mulhi",
        "--hops",
        "2",
    ]);
    assert_eq!(output_h2.status.code(), Some(0));
    let doc_h2: Value = serde_json::from_slice(&output_h2.stdout).unwrap();
    assert_eq!(doc_h2["result_count"], 2);
    assert_eq!(doc_h2["hop_limit"]["reached"], true);
    assert_eq!(doc_h2["hop_limit"]["total"], 1);
    assert_eq!(
        doc_h2["hop_limit"]["frontier"][0]["key"],
        "itoa::src/lib.rs::<u128 as Unsigned>::fmt"
    );
    assert_eq!(
        doc_h2["hop_limit"]["frontier"][0]["unreported_caller_count"],
        1
    );

    // V-05: hops 10 equals hops 3 in results and boundaries
    let output_h10 = run_query_binary(&[
        "callers",
        "--dataset-file-path",
        dataset_path,
        "--entity",
        "itoa::src/u128_ext.rs::mulhi",
        "--hops",
        "10",
    ]);
    assert_eq!(output_h10.status.code(), Some(0));
    let doc_h10: Value = serde_json::from_slice(&output_h10.stdout).unwrap();
    assert_eq!(doc_h10["results"], doc_h3["results"]);
    assert_eq!(doc_h10["boundaries"], doc_h3["boundaries"]);
    assert_eq!(doc_h10["hop_limit"]["reached"], false);
}

/// REQ-RUST-304.0, 306.0 (V-06): Buffer::format has 0 callers and public_entry_point boundary only.
#[test]
fn test_callers_buffer_format_entry_point() {
    let dataset_path = pinned_itoa_dataset_path().to_str().unwrap();
    let output = run_query_binary(&[
        "callers",
        "--dataset-file-path",
        dataset_path,
        "--entity",
        "itoa::src/lib.rs::Buffer::format",
    ]);
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty());
    let doc: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(doc["result_count"], 0);
    let boundaries = doc["boundaries"].as_array().unwrap();
    assert_eq!(boundaries.len(), 1);
    assert_eq!(boundaries[0]["key"], "itoa::src/lib.rs::Buffer::format");
    let gaps = boundaries[0]["gaps"].as_array().unwrap();
    assert_eq!(gaps.len(), 1);
    assert_eq!(gaps[0]["kind"], "public_entry_point");
}

/// REQ-RUST-303.0, 305.0, 306.0 (V-07): [T]::get_unchecked --hops 2 returns 7 + 10 rows and frontier total 2.
#[test]
fn test_callers_get_unchecked_two_hops_frontier() {
    let dataset_path = pinned_itoa_dataset_path().to_str().unwrap();
    let output = run_query_binary(&[
        "callers",
        "--dataset-file-path",
        dataset_path,
        "--entity",
        "[T]::get_unchecked",
        "--hops",
        "2",
    ]);
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty());
    let doc: Value = serde_json::from_slice(&output.stdout).unwrap();
    let results = doc["results"].as_array().unwrap();
    let hop1_count = results.iter().filter(|row| row["hop"] == 1).count();
    let hop2_count = results.iter().filter(|row| row["hop"] == 2).count();
    assert_eq!(hop1_count, 7);
    assert_eq!(hop2_count, 10);

    let u128_write = results
        .iter()
        .find(|row| row["key"] == "itoa::src/lib.rs::<u128 as private::Sealed>::write")
        .unwrap();
    let via_keys: Vec<&str> = u128_write["via"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["key"].as_str().unwrap())
        .collect();
    assert_eq!(
        via_keys,
        vec![
            "itoa::src/lib.rs::<u128 as Unsigned>::fmt",
            "itoa::src/lib.rs::slice_buffer_to_str",
        ]
    );
    assert_eq!(doc["hop_limit"]["reached"], true);
    assert_eq!(doc["hop_limit"]["total"], 2);
}

/// REQ-RUST-304.0, 306.0 (V-08): DECIMAL_PAIRS has 0 callers and not_reached_by_calls with Reads 38.
#[test]
fn test_callers_decimal_pairs_reads_boundary() {
    let dataset_path = pinned_itoa_dataset_path().to_str().unwrap();
    let output = run_query_binary(&[
        "callers",
        "--dataset-file-path",
        dataset_path,
        "--entity",
        "itoa::src/lib.rs::DECIMAL_PAIRS",
    ]);
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty());
    let doc: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(doc["result_count"], 0);
    let boundaries = doc["boundaries"].as_array().unwrap();
    assert_eq!(boundaries.len(), 1);
    assert_eq!(boundaries[0]["key"], "itoa::src/lib.rs::DECIMAL_PAIRS");
    assert_eq!(boundaries[0]["gaps"][0]["kind"], "not_reached_by_calls");
    assert_eq!(
        boundaries[0]["gaps"][0]["other_inbound_counts"]["Reads"],
        38
    );
}

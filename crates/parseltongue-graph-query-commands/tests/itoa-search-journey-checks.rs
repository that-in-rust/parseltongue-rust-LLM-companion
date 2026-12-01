#![allow(clippy::unwrap_used)]

use duckdb::{AccessMode, Config, Connection};
use serde_json::Value;
use std::ffi::OsString;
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
    directory_path: PathBuf,
    dataset_file_path: PathBuf,
}

#[derive(Debug, Eq, PartialEq)]
struct DatasetFileSnapshotState {
    sha256_text: String,
    file_size_bytes: u64,
    modified_time: SystemTime,
    directory_entries: Vec<OsString>,
}

static PINNED_ITOA_REAL_SOURCE_FIXTURE: OnceLock<PinnedItoaRealSourceFixture> = OnceLock::new();

fn create_test_temporary_directory() -> TestTemporaryDirectoryGuard {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory_path = std::env::temp_dir().join(format!(
        "parseltongue-graph-query-{}-{timestamp}",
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
        "BLOCKED: mapper executable is missing at {}; build it with \
         `cargo build --release -p parseltongue-cli-dispatcher-binary` or set \
         PARSELTONGUE_FROZEN_EXECUTABLE_PATH",
        mapper_path.display()
    );
    mapper_path
}

fn read_loader_executable_path() -> PathBuf {
    let loader_path = Path::new(WORKSPACE_ROOT_DIRECTORY_PATH)
        .join("target/release/parseltongue-graph-dataset-loader");
    assert!(
        loader_path.is_file(),
        "BLOCKED: release loader executable is missing at {}; build it with \
         `cargo build --release -p parseltongue-graph-dataset-loader`",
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

fn build_pinned_itoa_real_source_fixture() -> PinnedItoaRealSourceFixture {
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

    let actual_generation_digest = read_generated_dataset_digest(&dataset_file_path);
    assert_eq!(
        actual_generation_digest, EXPECTED_RUN_GENERATION_DIGEST_VALUE,
        "BLOCKED: the real-source fixture digest differs from the frozen dataset; \
         this is a producer mismatch, not a query failure"
    );

    PinnedItoaRealSourceFixture {
        _directory_guard: directory_guard,
        directory_path,
        dataset_file_path,
    }
}

fn pinned_itoa_real_source_fixture() -> &'static PinnedItoaRealSourceFixture {
    PINNED_ITOA_REAL_SOURCE_FIXTURE.get_or_init(build_pinned_itoa_real_source_fixture)
}

fn run_query_binary_command(arguments: &[OsString]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_parseltongue-graph-query-commands"))
        .args(arguments)
        .output()
        .unwrap()
}

fn build_search_command_arguments(
    dataset_file_path: &Path,
    query_text: &str,
    limit_value: Option<usize>,
) -> Vec<OsString> {
    let mut arguments = vec![
        OsString::from("search"),
        OsString::from("--dataset-file-path"),
        dataset_file_path.as_os_str().to_owned(),
        OsString::from("--query"),
        OsString::from(query_text),
    ];
    if let Some(limit) = limit_value {
        arguments.push(OsString::from("--limit"));
        arguments.push(OsString::from(limit.to_string()));
    }
    arguments
}

fn run_search_binary_request(
    dataset_file_path: &Path,
    query_text: &str,
    limit_value: Option<usize>,
) -> Output {
    run_query_binary_command(&build_search_command_arguments(
        dataset_file_path,
        query_text,
        limit_value,
    ))
}

fn assert_query_error_outcome(output: &Output, exit_code: i32, error_prefix: &str) {
    assert_eq!(output.status.code(), Some(exit_code));
    assert!(output.stdout.is_empty());
    let stderr_text = String::from_utf8_lossy(&output.stderr);
    let stderr_lines = stderr_text.lines().collect::<Vec<_>>();
    assert_eq!(stderr_lines.len(), 1);
    assert!(stderr_lines[0].starts_with(error_prefix), "{stderr_text}");
}

fn read_success_search_document(output: &Output) -> Value {
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty());
    serde_json::from_slice(&output.stdout).unwrap()
}

fn read_dataset_file_sha256(path: &Path) -> String {
    let configuration = Config::default().access_mode(AccessMode::ReadOnly).unwrap();
    let connection = Connection::open_with_flags(path, configuration).unwrap();
    let path_text = path.to_str().unwrap();
    connection
        .query_row(
            "SELECT sha256(content) FROM read_blob(?)",
            [path_text],
            |row| row.get(0),
        )
        .unwrap()
}

fn capture_dataset_file_snapshot_state(path: &Path) -> DatasetFileSnapshotState {
    let metadata = fs::metadata(path).unwrap();
    let mut directory_entries = fs::read_dir(path.parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect::<Vec<_>>();
    directory_entries.sort();
    DatasetFileSnapshotState {
        sha256_text: read_dataset_file_sha256(path),
        file_size_bytes: metadata.len(),
        modified_time: metadata.modified().unwrap(),
        directory_entries,
    }
}

fn build_test_dataset_with_missing_column(path: &Path) {
    let connection = Connection::open(path).unwrap();
    connection
        .execute_batch(
            "CREATE TABLE full_graph_dataset_info (run_generation_digest_value VARCHAR NOT NULL, node_row_count_value BIGINT NOT NULL, edge_row_count_value BIGINT NOT NULL, node_file_digest_sha256 VARCHAR NOT NULL, edge_file_digest_sha256 VARCHAR NOT NULL); INSERT INTO full_graph_dataset_info VALUES ('digest', 0, 0, 'nodes', 'edges');
            CREATE TABLE full_graph_node_rows (node_identity_key_text VARCHAR, node_qualified_path_text VARCHAR, node_input_category VARCHAR, node_item_kind_value VARCHAR, node_owner_kind_value VARCHAR, node_source_relative_path VARCHAR, node_function_body_ancestry_flag BOOLEAN, node_effective_visibility_kind VARCHAR, node_reachable_outside_crate_flag BOOLEAN, node_signature_text VARCHAR, node_payload_json_text VARCHAR);
            CREATE TABLE full_graph_edge_rows (edge_identity_key_text VARCHAR, edge_relation_kind VARCHAR, source_node_identity_key VARCHAR, target_node_identity_key VARCHAR, edge_resolution_kind_value VARCHAR, edge_unresolved_reason_value VARCHAR, site_source_file_path VARCHAR, site_byte_start_value BIGINT, site_byte_end_value BIGINT, edge_dispatch_metadata_text VARCHAR, edge_payload_json_text VARCHAR); ALTER TABLE full_graph_node_rows DROP COLUMN node_signature_text;",
        )
        .unwrap();
}

/// REQ-RUST-101.0: a missing dataset exits four without creating the file.
#[test]
fn test_dataset_reader_rejects_missing_file() {
    let fixture = pinned_itoa_real_source_fixture();
    let missing_path = fixture.directory_path.join("missing-graph.duckdb");
    assert!(!missing_path.exists());

    let output = run_search_binary_request(&missing_path, "fromat", None);

    assert_query_error_outcome(&output, 4, "dataset_invalid");
    assert!(!missing_path.exists());
}

/// REQ-RUST-101.0: non-DuckDB files, missing tables and missing columns are rejected.
#[test]
fn test_dataset_reader_rejects_invalid_files() {
    let directory_guard = create_test_temporary_directory();
    let text_file_path = directory_guard.directory_path.join("not-a-dataset.txt");
    fs::write(&text_file_path, b"not a DuckDB file").unwrap();
    let empty_database_path = directory_guard.directory_path.join("empty-dataset.duckdb");
    drop(Connection::open(&empty_database_path).unwrap());
    let missing_column_path = directory_guard
        .directory_path
        .join("missing-column-dataset.duckdb");
    build_test_dataset_with_missing_column(&missing_column_path);

    [text_file_path, empty_database_path, missing_column_path]
        .iter()
        .for_each(|dataset_path| {
            let output = run_search_binary_request(dataset_path, "fromat", None);
            assert_query_error_outcome(&output, 4, "dataset_invalid");
        });
}

/// REQ-RUST-101.0: a real-source search leaves the dataset bytes and metadata unchanged.
#[test]
fn test_dataset_file_unchanged_after_search() {
    let fixture = pinned_itoa_real_source_fixture();
    let before = capture_dataset_file_snapshot_state(&fixture.dataset_file_path);
    let output = run_search_binary_request(&fixture.dataset_file_path, "fromat", None);
    let after = capture_dataset_file_snapshot_state(&fixture.dataset_file_path);

    assert_eq!(before, after);
    let document = read_success_search_document(&output);
    assert_eq!(document["query"], "fromat");
}

/// REQ-RUST-102.0: no arguments and non-UTF-8 arguments are malformed requests.
#[test]
fn test_search_command_malformed_exit_two() {
    let no_arguments_output = run_query_binary_command(&[]);
    assert_query_error_outcome(&no_arguments_output, 2, "malformed_request");

    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        let non_utf8_arguments = [OsString::from_vec(vec![0xff])];
        let non_utf8_output = run_query_binary_command(&non_utf8_arguments);
        assert_query_error_outcome(&non_utf8_output, 2, "malformed_request");
    }
}

/// REQ-RUST-101.0 through REQ-RUST-107.0: `fromat` returns the two frozen fuzzy matches.
#[test]
fn test_search_fromat_two_candidates() {
    let fixture = pinned_itoa_real_source_fixture();
    let output = run_search_binary_request(&fixture.dataset_file_path, "fromat", None);
    let document = read_success_search_document(&output);
    let results = document["results"].as_array().unwrap();

    assert_eq!(results.len(), 2);
    assert_eq!(results[0]["key"], "itoa::src/lib.rs::Buffer::format");
    assert_eq!(results[0]["match_class"], 5);
    assert_eq!(results[0]["token_matches"][0]["similarity"], 0.95);
    assert_eq!(results[1]["key"], "u128::from");
    assert_eq!(results[1]["match_class"], 5);
    assert_eq!(results[1]["token_matches"][0]["similarity"], 0.9333);
    assert_eq!(document["total_match_count"], 2);
}

/// REQ-RUST-105.0 and REQ-RUST-107.0: `write` returns fourteen matches and groups them.
#[test]
fn test_search_write_fourteen_grouped() {
    let fixture = pinned_itoa_real_source_fixture();
    let output = run_search_binary_request(&fixture.dataset_file_path, "write", None);
    let document = read_success_search_document(&output);
    let results = document["results"].as_array().unwrap();
    let keys = results
        .iter()
        .map(|candidate| candidate["key"].as_str().unwrap())
        .collect::<Vec<_>>();

    assert_eq!(
        keys,
        [
            "itoa::src/lib.rs::private::Sealed::write",
            "itoa::src/lib.rs::<i8 as private::Sealed>::write",
            "itoa::src/lib.rs::<u8 as private::Sealed>::write",
            "itoa::src/lib.rs::<i16 as private::Sealed>::write",
            "itoa::src/lib.rs::<i32 as private::Sealed>::write",
            "itoa::src/lib.rs::<i64 as private::Sealed>::write",
            "itoa::src/lib.rs::<u16 as private::Sealed>::write",
            "itoa::src/lib.rs::<u32 as private::Sealed>::write",
            "itoa::src/lib.rs::<u64 as private::Sealed>::write",
            "itoa::src/lib.rs::<i128 as private::Sealed>::write",
        ]
    );
    assert_eq!(document["total_match_count"], 14);
    assert_eq!(document["truncated"], true);
    let mut group_counts = document["name_groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|group| group["count"].as_u64().unwrap())
        .collect::<Vec<_>>();
    group_counts.sort();
    assert_eq!(group_counts, [1, 1, 12]);
}

/// REQ-RUST-105.0: both query tokens rank the exact `i8` implementation first.
#[test]
fn test_search_i8_write_first() {
    let fixture = pinned_itoa_real_source_fixture();
    let output = run_search_binary_request(&fixture.dataset_file_path, "i8 write", Some(3));
    let document = read_success_search_document(&output);
    let keys = document["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|candidate| candidate["key"].as_str().unwrap())
        .collect::<Vec<_>>();

    assert_eq!(
        keys,
        [
            "itoa::src/lib.rs::<i8 as private::Sealed>::write",
            "itoa::src/lib.rs::private::Sealed::write",
            "itoa::src/lib.rs::<u8 as private::Sealed>::write",
        ]
    );
    assert_eq!(document["total_match_count"], 24);
}

/// REQ-RUST-105.0: the sealed trait method precedes its implementation members.
#[test]
fn test_search_sealed_write_fourteen() {
    let fixture = pinned_itoa_real_source_fixture();
    let output = run_search_binary_request(&fixture.dataset_file_path, "Sealed write", Some(14));
    let document = read_success_search_document(&output);
    let keys = document["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|candidate| candidate["key"].as_str().unwrap())
        .collect::<Vec<_>>();

    assert_eq!(keys.len(), 14);
    assert_eq!(keys[0], "itoa::src/lib.rs::private::Sealed::write");
    assert!(keys[..13].iter().all(|key| key.ends_with("::write")));
    assert_eq!(keys[13], "itoa::src/lib.rs::private::Sealed");
    assert_eq!(document["total_match_count"], 29);
}

/// REQ-RUST-104.0: sealed, buffer and `mulhi` searches preserve their frozen classes.
#[test]
fn test_search_sealed_buffer_mulhi_classes() {
    let fixture = pinned_itoa_real_source_fixture();

    let sealed_output =
        run_search_binary_request(&fixture.dataset_file_path, "private::Sealed", Some(5));
    let sealed_document = read_success_search_document(&sealed_output);
    let sealed_results = sealed_document["results"].as_array().unwrap();
    assert_eq!(
        sealed_results[0]["key"],
        "itoa::src/lib.rs::private::Sealed"
    );
    assert_eq!(sealed_results[0]["match_class"], 1);
    assert!(
        sealed_results[1..]
            .iter()
            .all(|candidate| candidate["match_class"] == 2)
    );

    let buffer_output = run_search_binary_request(&fixture.dataset_file_path, "Buffer", Some(3));
    let buffer_document = read_success_search_document(&buffer_output);
    let buffer_keys = buffer_document["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|candidate| candidate["key"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        buffer_keys,
        [
            "itoa::src/lib.rs::Buffer",
            "itoa::src/lib.rs::private::Sealed::Buffer",
            "itoa::src/lib.rs::<i8 as private::Sealed>::Buffer",
        ]
    );
    assert_eq!(buffer_document["total_match_count"], 39);

    let mulhi_output = run_search_binary_request(&fixture.dataset_file_path, "mulhi", None);
    let mulhi_document = read_success_search_document(&mulhi_output);
    assert_eq!(mulhi_document["results"].as_array().unwrap().len(), 1);
    assert_eq!(
        mulhi_document["results"][0]["key"],
        "itoa::src/u128_ext.rs::mulhi"
    );
    assert_eq!(mulhi_document["results"][0]["match_class"], 1);
}

/// REQ-RUST-107.0: an unmatched search returns its unmatched tokens and entry points.
#[test]
fn test_search_digit_count_entry_points() {
    let fixture = pinned_itoa_real_source_fixture();
    let output = run_search_binary_request(&fixture.dataset_file_path, "digit count", None);
    let document = read_success_search_document(&output);

    assert!(document["results"].as_array().unwrap().is_empty());
    assert_eq!(
        document["unmatched_tokens"],
        serde_json::json!(["digit", "count"])
    );
    assert_eq!(document["entry_point_total"], 19);
    assert_eq!(
        document["entry_points"][0]["key"],
        "itoa::src/lib.rs::<Buffer as Clone>::clone"
    );
}

/// REQ-RUST-104.0: an exact qualified key receives match class zero.
#[test]
fn test_search_exact_key_class_zero() {
    let fixture = pinned_itoa_real_source_fixture();
    let output = run_search_binary_request(
        &fixture.dataset_file_path,
        "itoa::src/lib.rs::Buffer::format",
        None,
    );
    let document = read_success_search_document(&output);

    assert_eq!(
        document["results"][0]["key"],
        "itoa::src/lib.rs::Buffer::format"
    );
    assert_eq!(document["results"][0]["match_class"], 0);
}

/// REQ-RUST-106.0: node locations, call counts and macro provenance are exposed.
#[test]
fn test_search_candidate_fields_buffer_format() {
    let fixture = pinned_itoa_real_source_fixture();
    let buffer_output = run_search_binary_request(
        &fixture.dataset_file_path,
        "itoa::src/lib.rs::Buffer::format",
        None,
    );
    let buffer_document = read_success_search_document(&buffer_output);
    let buffer_candidate = buffer_document["results"]
        .as_array()
        .unwrap()
        .iter()
        .find(|candidate| candidate["key"] == "itoa::src/lib.rs::Buffer::format")
        .unwrap();
    assert_eq!(buffer_candidate["definition"]["file"], "src/lib.rs");
    assert_eq!(buffer_candidate["definition"]["byte_start"], 3012);
    assert_eq!(buffer_candidate["definition"]["byte_end"], 3484);
    assert_eq!(buffer_candidate["definition"]["text_kind"], "source");
    assert_eq!(buffer_candidate["edges_out"]["Calls"], 5);
    assert!(buffer_candidate["generated_by_macro_call"].is_null());

    let generated_output = run_search_binary_request(
        &fixture.dataset_file_path,
        "<u128 as private::Sealed>::write",
        None,
    );
    let generated_document = read_success_search_document(&generated_output);
    let generated_candidate = generated_document["results"]
        .as_array()
        .unwrap()
        .iter()
        .find(|candidate| candidate["key"] == "itoa::src/lib.rs::<u128 as private::Sealed>::write")
        .unwrap();
    assert_eq!(
        generated_candidate["definition"]["text_kind"],
        "macro_expansion"
    );
    assert!(generated_candidate["generated_by_macro_call"].is_string());
}

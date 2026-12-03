#![allow(clippy::unwrap_used)]

use duckdb::{AccessMode, Config, Connection};
use parseltongue_graph_query_commands::call_graph_walk_traversal::{
    ForwardCalleesOutcome, ReverseCallersOutcome, build_forward_callees_outcome,
    build_reverse_callers_outcome,
};
use parseltongue_graph_query_commands::duckdb_dataset_row_reader::DuckdbDatasetRowReader;
use parseltongue_graph_query_commands::entity_search_ranking_rules::{
    leaf_name_from_key, rank_entity_search_matches,
};
use parseltongue_graph_query_commands::query_request_argument_parser::{
    EntitySearchRequest, ForwardCalleesRequest, ReverseCallersRequest,
};
use parseltongue_table_store_traits::GraphQueryRowSourcePort;
use serde_json::Value;
use std::collections::HashSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;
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
        let _ = fs::set_permissions(&self.directory_path, fs::Permissions::from_mode(0o755));
        if let Ok(entries) = fs::read_dir(&self.directory_path) {
            for entry in entries.flatten() {
                let _ = fs::set_permissions(entry.path(), fs::Permissions::from_mode(0o755));
            }
        }
        let _ = fs::remove_dir_all(&self.directory_path);
    }
}

struct PinnedItoaRealSourceFixture {
    _directory_guard: TestTemporaryDirectoryGuard,
    dataset_file_path: PathBuf,
    workspace_path: PathBuf,
}

static PINNED_ITOA_REAL_SOURCE_FIXTURE: OnceLock<PinnedItoaRealSourceFixture> = OnceLock::new();

fn create_test_temporary_directory(tag: &str) -> TestTemporaryDirectoryGuard {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory_path = std::env::temp_dir().join(format!(
        "parseltongue-{tag}-{}-{timestamp}",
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

fn pinned_itoa_fixture() -> &'static PinnedItoaRealSourceFixture {
    PINNED_ITOA_REAL_SOURCE_FIXTURE.get_or_init(|| {
        let directory_guard = create_test_temporary_directory("whole-graph");
        let directory_path = directory_guard.directory_path.clone();
        let workspace_path = directory_path.join("itoa");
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
        let mapper_path = std::env::var_os("PARSELTONGUE_FROZEN_EXECUTABLE_PATH")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                Path::new(WORKSPACE_ROOT_DIRECTORY_PATH).join("target/release/parseltongue")
            });
        let loader_path = Path::new(WORKSPACE_ROOT_DIRECTORY_PATH)
            .join("target/release/parseltongue-graph-dataset-loader");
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
        for (table_name, file_path) in [
            ("item-effective-visibility-records", &nodes_export_path),
            ("edge-evidence-record-table", &edges_export_path),
        ] {
            let output = require_successful_command_output(
                "export-published-stage-rows",
                Command::new(&mapper_path)
                    .args(["export-published-stage-rows", "--workspace-store-file-path"])
                    .arg(&store_path)
                    .args(["--stage-owned-table-name", table_name])
                    .output()
                    .unwrap(),
            );
            fs::write(file_path, output.stdout).unwrap();
        }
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
        let config = Config::default().access_mode(AccessMode::ReadOnly).unwrap();
        let connection = Connection::open_with_flags(&dataset_file_path, config).unwrap();
        let digest: String = connection
            .query_row(
                "SELECT run_generation_digest_value FROM full_graph_dataset_info",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(digest, EXPECTED_RUN_GENERATION_DIGEST_VALUE);
        PinnedItoaRealSourceFixture {
            _directory_guard: directory_guard,
            dataset_file_path,
            workspace_path,
        }
    })
}

fn run_query_binary(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_parseltongue-graph-query-commands"))
        .args(arguments)
        .output()
        .unwrap()
}

fn create_synthetic_schema(connection: &Connection) {
    connection
        .execute_batch(
            "CREATE TABLE full_graph_dataset_info (
                run_generation_digest_value VARCHAR,
                node_row_count_value BIGINT,
                edge_row_count_value BIGINT,
                node_file_digest_sha256 VARCHAR,
                edge_file_digest_sha256 VARCHAR
            );
            CREATE TABLE full_graph_node_rows (
                node_identity_key_text VARCHAR,
                node_qualified_path_text VARCHAR,
                node_input_category VARCHAR,
                node_item_kind_value VARCHAR,
                node_owner_kind_value VARCHAR,
                node_source_relative_path VARCHAR,
                node_function_body_ancestry_flag BOOLEAN,
                node_effective_visibility_kind VARCHAR,
                node_reachable_outside_crate_flag BOOLEAN,
                node_signature_text VARCHAR,
                node_payload_json_text VARCHAR
            );
            CREATE TABLE full_graph_edge_rows (
                edge_identity_key_text VARCHAR,
                edge_relation_kind VARCHAR,
                source_node_identity_key VARCHAR,
                target_node_identity_key VARCHAR,
                edge_resolution_kind_value VARCHAR,
                edge_unresolved_reason_value VARCHAR,
                site_source_file_path VARCHAR,
                site_byte_start_value BIGINT,
                site_byte_end_value BIGINT,
                edge_dispatch_metadata_text VARCHAR,
                edge_payload_json_text VARCHAR
            );",
        )
        .unwrap();
}

/// REQ-RUST-402.0, 404.0 (V-23): synthetic DuckDB covers cycles, duplicate keys, unresolved edges, and dangling target FK.
#[test]
fn test_synthetic_cycle_ambiguous_unresolved_dangling() {
    let dir = create_test_temporary_directory("synthetic-v23");
    let valid_db = dir.directory_path.join("synthetic.duckdb");
    {
        let conn = Connection::open(&valid_db).unwrap();
        create_synthetic_schema(&conn);
        conn.execute_batch(
            "INSERT INTO full_graph_dataset_info VALUES ('syn', 5, 5, 'n', 'e');
             INSERT INTO full_graph_node_rows VALUES
               ('id-a', 'c::a', 'LocalItem', 'Function', 'CrateRoot', 'src/lib.rs', false, 'Public', false, NULL, '{}'),
               ('id-b', 'c::b', 'LocalItem', 'Function', 'CrateRoot', 'src/lib.rs', false, 'Public', false, NULL, '{}'),
               ('id-c', 'c::c', 'LocalItem', 'Function', 'CrateRoot', 'src/lib.rs', false, 'Public', false, NULL, '{}'),
               ('id-d1', 'c::dup', 'LocalItem', 'Function', 'CrateRoot', 'src/lib.rs', false, 'Public', false, NULL, '{}'),
               ('id-d2', 'c::dup', 'LocalItem', 'Function', 'CrateRoot', 'src/lib.rs', false, 'Public', false, NULL, '{}');
             INSERT INTO full_graph_edge_rows VALUES
               ('e1', 'Calls', 'id-a', 'id-a', 'Extracted', NULL, 'src/lib.rs', 1, 2, NULL, '{}'),
               ('e2', 'Calls', 'id-b', 'id-a', 'Extracted', NULL, 'src/lib.rs', 3, 4, NULL, '{}'),
               ('e3', 'Calls', 'id-c', 'id-b', 'Extracted', NULL, 'src/lib.rs', 5, 6, NULL, '{}'),
               ('e4', 'Calls', 'id-a', 'id-c', 'Extracted', NULL, 'src/lib.rs', 7, 8, NULL, '{}'),
               ('e5', 'Calls', 'id-b', NULL, 'Unresolved', 'dynamic_dispatch', 'src/lib.rs', 9, 10, NULL, '{}');",
        )
        .unwrap();
    }

    let valid_path = valid_db.to_str().unwrap();
    // Cycle terminates cleanly
    let cycle_out = run_query_binary(&[
        "callers",
        "--dataset-file-path",
        valid_path,
        "--entity",
        "c::a",
        "--hops",
        "10",
    ]);
    assert_eq!(cycle_out.status.code(), Some(0));
    let cycle_doc: Value = serde_json::from_slice(&cycle_out.stdout).unwrap();
    assert_eq!(cycle_doc["result_count"], 2);

    // Duplicate key exits 3 with entity_ambiguous
    let dup_out = run_query_binary(&[
        "callees",
        "--dataset-file-path",
        valid_path,
        "--entity",
        "c::dup",
    ]);
    assert_eq!(dup_out.status.code(), Some(3));
    let dup_doc: Value = serde_json::from_slice(&dup_out.stdout).unwrap();
    assert_eq!(dup_doc["error"]["kind"], "entity_ambiguous");

    // Unresolved edge preserved
    let unres_out = run_query_binary(&[
        "callees",
        "--dataset-file-path",
        valid_path,
        "--entity",
        "c::b",
    ]);
    assert_eq!(unres_out.status.code(), Some(0));
    let unres_doc: Value = serde_json::from_slice(&unres_out.stdout).unwrap();
    assert!(unres_doc["results"].as_array().unwrap().iter().any(|row| {
        row["target_key"].is_null() && row["unresolved_reason"] == "dynamic_dispatch"
    }));

    // Dangling non-null target_node_identity_key exits 1
    let dangling_db = dir.directory_path.join("dangling.duckdb");
    {
        let conn = Connection::open(&dangling_db).unwrap();
        create_synthetic_schema(&conn);
        conn.execute_batch(
            "INSERT INTO full_graph_dataset_info VALUES ('dang', 1, 1, 'n', 'e');
             INSERT INTO full_graph_node_rows VALUES
               ('id-a', 'c::a', 'LocalItem', 'Function', 'CrateRoot', 'src/lib.rs', false, 'Public', false, NULL, '{}');
             INSERT INTO full_graph_edge_rows VALUES
               ('e1', 'Calls', 'id-a', 'missing-target-id', 'Extracted', NULL, 'src/lib.rs', 1, 2, NULL, '{}');",
        )
        .unwrap();
    }
    let dangling_out = run_query_binary(&[
        "callees",
        "--dataset-file-path",
        dangling_db.to_str().unwrap(),
        "--entity",
        "c::a",
    ]);
    assert_eq!(dangling_out.status.code(), Some(1));
    assert!(dangling_out.stdout.is_empty());
}

/// REQ-RUST-403.0 (V-18, V-20, V-21, V-22): whole-graph invariants over all 173 itoa keys.
#[test]
fn test_whole_graph_all_173_keys_invariants() {
    let fixture = pinned_itoa_fixture();
    let tables = DuckdbDatasetRowReader::new(fixture.dataset_file_path.clone())
        .read_graph_query_rows()
        .unwrap();
    let all_keys: Vec<String> = tables
        .nodes
        .iter()
        .filter_map(|node| node.node_qualified_path_text.clone())
        .collect();
    assert_eq!(all_keys.len(), 173);
    let key_set: HashSet<&str> = all_keys.iter().map(String::as_str).collect();

    let mut total_callee_rows = 0usize;
    let mut total_hop1_caller_pairs = 0usize;
    let mut total_hop1_caller_sites = 0usize;

    for key in &all_keys {
        // V-18: exact-key search returns itself first with match_class 0
        let exact_doc = rank_entity_search_matches(
            &tables,
            &EntitySearchRequest {
                dataset_file_path: fixture.dataset_file_path.clone(),
                query_text: key.clone(),
                limit_value: 10,
            },
        );
        assert_eq!(exact_doc.results[0].key, *key);
        assert_eq!(exact_doc.results[0].match_class, 0);

        // V-18: leaf-name search with --limit 50 lists itself
        let leaf = leaf_name_from_key(key);
        let leaf_doc = rank_entity_search_matches(
            &tables,
            &EntitySearchRequest {
                dataset_file_path: fixture.dataset_file_path.clone(),
                query_text: leaf.to_owned(),
                limit_value: 50,
            },
        );
        assert!(
            leaf_doc.results.iter().any(|cand| cand.key == *key),
            "leaf search {leaf:?} did not list {key:?}"
        );

        // V-18, V-20, V-21, V-22: callees
        let ForwardCalleesOutcome::Found(callees_doc) = build_forward_callees_outcome(
            &tables,
            &ForwardCalleesRequest {
                dataset_file_path: fixture.dataset_file_path.clone(),
                entity_key: key.clone(),
            },
        ) else {
            panic!("callees lookup failed for {key}");
        };
        total_callee_rows += callees_doc.result_count;
        for row in &callees_doc.results {
            if let Some(target_key) = &row.target_key {
                assert!(key_set.contains(target_key.as_str()));
            } else {
                assert!(row.unresolved_reason.is_some());
            }
            if let Some(site) = &row.site {
                if site.text_kind == "source" {
                    let source_bytes = fs::read(fixture.workspace_path.join(&site.file)).unwrap();
                    let slice = &source_bytes[site.byte_start as usize..site.byte_end as usize];
                    if let Some(call_text) = &row.call_source_text {
                        assert_eq!(
                            std::str::from_utf8(slice).unwrap(),
                            call_text.as_str(),
                            "source range mismatch for {key} at {}:{}-{}",
                            site.file,
                            site.byte_start,
                            site.byte_end
                        );
                    }
                } else if let Some(origin) = &site.origin {
                    for token in [&origin.first_token, &origin.last_token] {
                        let len = fs::metadata(fixture.workspace_path.join(&token.file))
                            .unwrap()
                            .len() as i64;
                        assert!(token.byte_start >= 0 && token.byte_end <= len);
                    }
                }
            }
        }

        // V-18, V-20, V-22: hop-1 callers
        let ReverseCallersOutcome::Found(callers_doc) = build_reverse_callers_outcome(
            &tables,
            &ReverseCallersRequest {
                dataset_file_path: fixture.dataset_file_path.clone(),
                entity_key: key.clone(),
                hops_value: 1,
            },
        ) else {
            panic!("callers lookup failed for {key}");
        };
        total_hop1_caller_pairs += callers_doc.result_count;
        for row in &callers_doc.results {
            assert!(key_set.contains(row.key.as_str()));
            for via in &row.via {
                assert!(key_set.contains(via.key.as_str()));
                total_hop1_caller_sites += via.sites.len();
            }
        }
        for boundary in &callers_doc.boundaries {
            assert!(key_set.contains(boundary.key.as_str()));
        }
    }

    assert_eq!(total_callee_rows, 197);
    assert_eq!(total_hop1_caller_pairs, 103);
    assert_eq!(total_hop1_caller_sites, 197);
}

/// REQ-RUST-401.0, 405.0 (V-25, V-26, V-27): --help, 0444/0555 read-only, reversed-row determinism, and demo:: rename.
#[test]
fn test_readonly_determinism_reversed_and_renamed() {
    let fixture = pinned_itoa_fixture();

    // --help exits 0 with empty stderr and single-quote guidance
    let help_out = run_query_binary(&["--help"]);
    assert_eq!(help_out.status.code(), Some(0));
    assert!(help_out.stderr.is_empty());
    let help_text = String::from_utf8(help_out.stdout).unwrap();
    assert!(help_text.contains("code-entities-search-fuzzy"));
    assert!(help_text.contains("forward-callees-query-graph"));
    assert!(help_text.contains("reverse-callers-query-graph"));
    assert!(help_text.contains('\''));

    // V-25: 0444 file inside 0555 directory
    let ro_dir = create_test_temporary_directory("readonly-v25");
    let ro_db = ro_dir.directory_path.join("graph.duckdb");
    fs::copy(&fixture.dataset_file_path, &ro_db).unwrap();
    let bytes_before = fs::read(&ro_db).unwrap();
    fs::set_permissions(&ro_db, fs::Permissions::from_mode(0o444)).unwrap();
    fs::set_permissions(&ro_dir.directory_path, fs::Permissions::from_mode(0o555)).unwrap();

    let ro_path = ro_db.to_str().unwrap();
    let orig_path = fixture.dataset_file_path.to_str().unwrap();
    let requests: [Vec<&str>; 3] = [
        vec![
            "search",
            "--dataset-file-path",
            ro_path,
            "--query",
            "fromat",
        ],
        vec![
            "callees",
            "--dataset-file-path",
            ro_path,
            "--entity",
            "itoa::src/lib.rs::Buffer::format",
        ],
        vec![
            "callers",
            "--dataset-file-path",
            ro_path,
            "--entity",
            "itoa::src/u128_ext.rs::mulhi",
            "--hops",
            "3",
        ],
    ];
    let mut ro_outputs = Vec::new();
    for args in &requests {
        let out = run_query_binary(args);
        assert_eq!(out.status.code(), Some(0));
        assert!(out.stderr.is_empty());
        ro_outputs.push(out.stdout);
    }
    let bytes_after = fs::read(&ro_db).unwrap();
    assert_eq!(bytes_before, bytes_after);
    assert_eq!(fs::read_dir(&ro_dir.directory_path).unwrap().count(), 1);

    // V-26: reversed row insertion order produces byte-identical output
    let rev_dir = create_test_temporary_directory("reversed-v26");
    let rev_db = rev_dir.directory_path.join("reversed.duckdb");
    {
        let conn = Connection::open(&rev_db).unwrap();
        conn.execute_batch(&format!(
            "ATTACH '{}' AS src (READ_ONLY);
             CREATE TABLE full_graph_dataset_info AS SELECT * FROM src.full_graph_dataset_info;
             CREATE TABLE full_graph_node_rows AS
               SELECT * FROM (SELECT *, row_number() OVER () AS rn FROM src.full_graph_node_rows)
               ORDER BY rn DESC;
             ALTER TABLE full_graph_node_rows DROP COLUMN rn;
             CREATE TABLE full_graph_edge_rows AS
               SELECT * FROM (SELECT *, row_number() OVER () AS rn FROM src.full_graph_edge_rows)
               ORDER BY rn DESC;
             ALTER TABLE full_graph_edge_rows DROP COLUMN rn;",
            orig_path.replace('\'', "''")
        ))
        .unwrap();
    }
    let rev_path = rev_db.to_str().unwrap();
    let rev_requests: [Vec<&str>; 3] = [
        vec![
            "search",
            "--dataset-file-path",
            rev_path,
            "--query",
            "fromat",
        ],
        vec![
            "callees",
            "--dataset-file-path",
            rev_path,
            "--entity",
            "itoa::src/lib.rs::Buffer::format",
        ],
        vec![
            "callers",
            "--dataset-file-path",
            rev_path,
            "--entity",
            "itoa::src/u128_ext.rs::mulhi",
            "--hops",
            "3",
        ],
    ];
    for (index, args) in rev_requests.iter().enumerate() {
        let out = run_query_binary(args);
        assert_eq!(out.status.code(), Some(0));
        assert_eq!(out.stdout, ro_outputs[index]);
    }

    // V-27: renamed itoa:: -> demo:: prefix produces demo:: keys
    let ren_db = rev_dir.directory_path.join("renamed.duckdb");
    {
        let conn = Connection::open(&ren_db).unwrap();
        conn.execute_batch(&format!(
            "ATTACH '{}' AS src (READ_ONLY);
             CREATE TABLE full_graph_dataset_info AS SELECT * FROM src.full_graph_dataset_info;
             CREATE TABLE full_graph_node_rows AS
               SELECT node_identity_key_text,
                      replace(node_qualified_path_text, 'itoa::', 'demo::') AS node_qualified_path_text,
                      node_input_category, node_item_kind_value, node_owner_kind_value,
                      node_source_relative_path, node_function_body_ancestry_flag,
                      node_effective_visibility_kind, node_reachable_outside_crate_flag,
                      node_signature_text, node_payload_json_text
               FROM src.full_graph_node_rows;
             CREATE TABLE full_graph_edge_rows AS SELECT * FROM src.full_graph_edge_rows;",
            orig_path.replace('\'', "''")
        ))
        .unwrap();
    }
    let ren_out = run_query_binary(&[
        "callers",
        "--dataset-file-path",
        ren_db.to_str().unwrap(),
        "--entity",
        "demo::src/u128_ext.rs::mulhi",
        "--hops",
        "1",
    ]);
    assert_eq!(ren_out.status.code(), Some(0));
    let ren_doc: Value = serde_json::from_slice(&ren_out.stdout).unwrap();
    assert_eq!(
        ren_doc["results"][0]["key"],
        "demo::src/lib.rs::div_rem_1e16"
    );
}

#![allow(clippy::unwrap_used, dead_code, unused_variables)]

use parseltongue_graph_query_commands::call_graph_walk_traversal::{
    ForwardCalleesOutcome, ReverseCallersOutcome, build_forward_callees_outcome,
    build_reverse_callers_outcome,
};
use parseltongue_graph_query_commands::duckdb_dataset_row_reader::DuckdbDatasetRowReader;
use parseltongue_graph_query_commands::entity_search_ranking_rules::rank_entity_search_matches;
use parseltongue_graph_query_commands::query_request_argument_parser::{
    EntitySearchRequest, ForwardCalleesRequest, ReverseCallersRequest,
};
use parseltongue_table_store_traits::GraphQueryRowSourcePort;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

const WORKSPACE_ROOT_DIRECTORY_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
const ORACLE_EDGES_FILE_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../docs/graph-producer/itoa-target-dataset/itoa-expected-declarations-graph-edges.json"
);
const SCHEMA_V1_FILE_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../docs/query-cli/SPEC-itoa-graph-query-commands/schema-v1-query-responses.json"
);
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

type OracleCallEdgeRecord = (String, Vec<(i64, i64)>);

struct TestTemporaryDirectoryGuard {
    directory_path: PathBuf,
}

impl Drop for TestTemporaryDirectoryGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory_path);
    }
}

struct PinnedItoaDatasetFixture {
    _directory_guard: TestTemporaryDirectoryGuard,
    dataset_file_path: PathBuf,
}

static PINNED_ITOA_DATASET_FIXTURE: OnceLock<PinnedItoaDatasetFixture> = OnceLock::new();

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

fn pinned_itoa_dataset_path() -> &'static Path {
    &PINNED_ITOA_DATASET_FIXTURE
        .get_or_init(|| {
            let directory_guard = create_test_temporary_directory("oracle-schema");
            let directory_path = directory_guard.directory_path.clone();
            let workspace_path = directory_path.join("itoa");
            ["src", "benches"].iter().for_each(|directory_name| {
                fs::create_dir_all(workspace_path.join(directory_name)).unwrap()
            });
            PINNED_ITOA_FILE_NAMES
                .iter()
                .for_each(|(source_name, target_name)| {
                    fs::copy(
                        Path::new(PINNED_ITOA_TREE_PATH).join(source_name),
                        workspace_path.join(target_name),
                    )
                    .unwrap();
                });
            let store_path = directory_path.join("itoa-stage.db");
            let nodes_path = directory_path.join("itoa-nodes.json");
            let edges_path = directory_path.join("itoa-edges.json");
            let dataset_file_path = directory_path.join("itoa-graph.duckdb");
            let mapper_binary =
                Path::new(WORKSPACE_ROOT_DIRECTORY_PATH).join("target/release/parseltongue");
            let loader_binary = Path::new(WORKSPACE_ROOT_DIRECTORY_PATH)
                .join("target/release/parseltongue-graph-dataset-loader");
            require_successful_command_output(
                "map-workspace-full-run",
                Command::new(&mapper_binary)
                    .args([
                        "map-workspace-full-run",
                        "--workspace-root-path-value",
                        workspace_path.to_str().unwrap(),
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
                let output = require_successful_command_output(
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
            require_successful_command_output(
                "parseltongue-graph-dataset-loader",
                Command::new(&loader_binary)
                    .args([
                        "--node-export-file-path",
                        nodes_path.to_str().unwrap(),
                        "--edge-export-file-path",
                        edges_path.to_str().unwrap(),
                        "--dataset-output-file-path",
                        dataset_file_path.to_str().unwrap(),
                    ])
                    .output()
                    .unwrap(),
            );
            PinnedItoaDatasetFixture {
                _directory_guard: directory_guard,
                dataset_file_path,
            }
        })
        .dataset_file_path
}

fn load_oracle_calls_adjacency() -> BTreeMap<String, Vec<OracleCallEdgeRecord>> {
    let text = fs::read_to_string(ORACLE_EDGES_FILE_PATH).unwrap();
    let doc: Value = serde_json::from_str(&text).unwrap();
    doc["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["relation"].as_str() == Some("calls"))
        .fold(BTreeMap::new(), |mut adjacency, row| {
            let source = row["source"].as_str().unwrap().to_owned();
            let target = row["target"].as_str().unwrap().to_owned();
            let ranges: Vec<(i64, i64)> = row["site_exact_ranges"]
                .as_array()
                .unwrap()
                .iter()
                .map(|site| {
                    (
                        site["first_token_start"].as_i64().unwrap(),
                        site["last_token_end"].as_i64().unwrap(),
                    )
                })
                .collect();
            adjacency.entry(source).or_default().push((target, ranges));
            adjacency
        })
}

fn compute_oracle_reverse_closure(
    adjacency: &BTreeMap<String, Vec<OracleCallEdgeRecord>>,
    target_label: &str,
    max_hops: usize,
) -> BTreeMap<String, usize> {
    let incoming: BTreeMap<&str, BTreeSet<&str>> = adjacency.iter().fold(
        BTreeMap::new(),
        |mut reverse_map, (source_label, outgoing_edges)| {
            outgoing_edges.iter().for_each(|(callee_label, _)| {
                reverse_map
                    .entry(callee_label.as_str())
                    .or_default()
                    .insert(source_label.as_str());
            });
            reverse_map
        },
    );

    let mut visited: BTreeSet<String> = BTreeSet::from([target_label.to_owned()]);
    let mut results: BTreeMap<String, usize> = BTreeMap::new();
    let mut frontier: Vec<String> = vec![target_label.to_owned()];

    for hop in 1..=max_hops {
        let next_layer: BTreeSet<String> = frontier
            .iter()
            .flat_map(|node| {
                incoming
                    .get(node.as_str())
                    .into_iter()
                    .flat_map(|callers| callers.iter().copied())
            })
            .filter(|caller| !visited.contains(*caller))
            .map(str::to_owned)
            .collect();
        if next_layer.is_empty() {
            break;
        }
        next_layer.iter().for_each(|caller| {
            visited.insert(caller.clone());
            results.insert(caller.clone(), hop);
        });
        frontier = next_layer.into_iter().collect();
    }
    results
}

fn derive_oracle_label_for_key(
    key: &str,
    input_category: Option<&str>,
    item_kind: Option<&str>,
    source_relative_path: Option<&str>,
) -> String {
    match input_category {
        Some("FilePublicArea") => format!("area:{}", source_relative_path.unwrap_or_default()),
        Some("Builtin" | "ExternalDefinition") => key.to_owned(),
        _ => {
            let local = key
                .strip_prefix("itoa::src/u128_ext.rs::")
                .map(|rest| format!("u128_ext::{rest}"))
                .or_else(|| key.strip_prefix("itoa::src/lib.rs::").map(str::to_owned))
                .unwrap_or_else(|| key.to_owned());
            if local.starts_with("const _ #") {
                local.replace("!(", "(").replace(", ", ",")
            } else if item_kind == Some("MacroDefinition") {
                format!("macro_rules! {local}")
            } else {
                local
            }
        }
    }
}

fn resolve_schema_ref<'a>(schema_root: &'a Value, ref_path: &str) -> &'a Value {
    let def_name = ref_path
        .strip_prefix("#/$defs/")
        .unwrap_or_else(|| panic!("unsupported $ref: {ref_path}"));
    schema_root["$defs"]
        .get(def_name)
        .unwrap_or_else(|| panic!("missing $defs entry: {def_name}"))
}

fn matches_json_type(document: &Value, expected_type: &str) -> bool {
    match expected_type {
        "object" => document.is_object(),
        "array" => document.is_array(),
        "string" => document.is_string(),
        "boolean" => document.is_boolean(),
        "null" => document.is_null(),
        "integer" => document.is_i64() || document.is_u64(),
        "number" => document.is_number(),
        _ => false,
    }
}

fn validate_json_against_schema(
    document: &Value,
    schema_root: &Value,
    schema_node: &Value,
    pointer: &str,
) -> Result<(), Vec<String>> {
    if let Some(ref_path) = schema_node.get("$ref").and_then(Value::as_str) {
        let target = resolve_schema_ref(schema_root, ref_path);
        return validate_json_against_schema(document, schema_root, target, pointer);
    }

    let mut errors = Vec::new();

    if let Some(one_of) = schema_node.get("oneOf").and_then(Value::as_array) {
        let match_count = one_of
            .iter()
            .filter(|branch| {
                validate_json_against_schema(document, schema_root, branch, pointer).is_ok()
            })
            .count();
        if match_count != 1 {
            errors.push(format!(
                "{pointer}: expected exactly 1 oneOf branch to match, got {match_count}"
            ));
        }
    }

    if let Some(expected_const) = schema_node.get("const")
        && document != expected_const
    {
        errors.push(format!(
            "{pointer}: expected const {expected_const}, got {document}"
        ));
    }

    if let Some(enum_values) = schema_node.get("enum").and_then(Value::as_array)
        && !enum_values.contains(document)
    {
        errors.push(format!("{pointer}: value {document} not in enum"));
    }

    if let Some(type_spec) = schema_node.get("type") {
        let valid_type = match type_spec {
            Value::String(name) => matches_json_type(document, name),
            Value::Array(names) => names
                .iter()
                .filter_map(Value::as_str)
                .any(|name| matches_json_type(document, name)),
            _ => false,
        };
        if !valid_type {
            errors.push(format!(
                "{pointer}: type mismatch, expected {type_spec}, got {document}"
            ));
            return Err(errors);
        }
    }

    if let Some(number) = document.as_f64() {
        if let Some(minimum) = schema_node.get("minimum").and_then(Value::as_f64)
            && number < minimum
        {
            errors.push(format!("{pointer}: {number} < minimum {minimum}"));
        }
        if let Some(maximum) = schema_node.get("maximum").and_then(Value::as_f64)
            && number > maximum
        {
            errors.push(format!("{pointer}: {number} > maximum {maximum}"));
        }
    }

    if let Some(object) = document.as_object() {
        if let Some(required) = schema_node.get("required").and_then(Value::as_array) {
            for field in required.iter().filter_map(Value::as_str) {
                if !object.contains_key(field) {
                    errors.push(format!("{pointer}: missing required field '{field}'"));
                }
            }
        }
        let properties = schema_node.get("properties").and_then(Value::as_object);
        let additional = schema_node.get("additionalProperties");
        for (key, value) in object {
            let child_pointer = format!("{pointer}.{key}");
            if let Some(prop_schema) = properties.and_then(|map| map.get(key)) {
                if let Err(mut child_errors) =
                    validate_json_against_schema(value, schema_root, prop_schema, &child_pointer)
                {
                    errors.append(&mut child_errors);
                }
            } else if let Some(add_schema) = additional {
                if add_schema.as_bool() == Some(false) {
                    errors.push(format!("{child_pointer}: additional property not allowed"));
                } else if add_schema.is_object()
                    && let Err(mut child_errors) =
                        validate_json_against_schema(value, schema_root, add_schema, &child_pointer)
                {
                    errors.append(&mut child_errors);
                }
            }
        }
    }

    if let (Some(array), Some(item_schema)) = (document.as_array(), schema_node.get("items")) {
        for (index, element) in array.iter().enumerate() {
            let child_pointer = format!("{pointer}[{index}]");
            if let Err(mut child_errors) =
                validate_json_against_schema(element, schema_root, item_schema, &child_pointer)
            {
                errors.append(&mut child_errors);
            }
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// PRD V-19: for every one of the 173 itoa entities, callees, hop-1 callers,
/// and --hops 10 callers equal oracle 1 (itoa-expected-declarations-graph-edges.json).
#[test]
fn test_verify_oracle_calls_closure() {
    let oracle_adjacency = load_oracle_calls_adjacency();
    let dataset_path = pinned_itoa_dataset_path();
    let reader = DuckdbDatasetRowReader::new(dataset_path.to_path_buf());
    let row_tables = reader.read_graph_query_rows().unwrap();

    let key_to_label: BTreeMap<String, String> = row_tables
        .nodes
        .iter()
        .filter_map(|node| {
            let key = node.node_qualified_path_text.as_deref()?;
            Some((
                key.to_owned(),
                derive_oracle_label_for_key(
                    key,
                    node.node_input_category.as_deref(),
                    node.node_item_kind_value.as_deref(),
                    node.node_source_relative_path.as_deref(),
                ),
            ))
        })
        .collect();
    assert_eq!(key_to_label.len(), 173);

    for (entity_key, entity_label) in &key_to_label {
        let callees_request = ForwardCalleesRequest {
            dataset_file_path: dataset_path.to_path_buf(),
            entity_key: entity_key.clone(),
        };
        let ForwardCalleesOutcome::Found(callees_doc) =
            build_forward_callees_outcome(&row_tables, &callees_request)
        else {
            panic!("expected entity found for {entity_key}");
        };
        let mut actual_callees: BTreeMap<String, usize> = BTreeMap::new();
        for row in &callees_doc.results {
            let target_key = row.target_key.as_deref().unwrap();
            let target_label = key_to_label.get(target_key).unwrap().clone();
            *actual_callees.entry(target_label).or_insert(0) += 1;
        }
        let expected_callees: BTreeMap<String, usize> = oracle_adjacency
            .get(entity_label)
            .into_iter()
            .flatten()
            .map(|(target_label, ranges)| (target_label.clone(), ranges.len()))
            .collect();
        assert_eq!(
            actual_callees, expected_callees,
            "V-19 callees mismatch for {entity_key} ({entity_label})"
        );

        let callers_hop1_request = ReverseCallersRequest {
            dataset_file_path: dataset_path.to_path_buf(),
            entity_key: entity_key.clone(),
            hops_value: 1,
        };
        let ReverseCallersOutcome::Found(callers_hop1_doc) =
            build_reverse_callers_outcome(&row_tables, &callers_hop1_request)
        else {
            panic!("expected entity found for {entity_key}");
        };
        let actual_hop1: BTreeSet<String> = callers_hop1_doc
            .results
            .iter()
            .map(|row| key_to_label.get(&row.key).unwrap().clone())
            .collect();
        let expected_hop1: BTreeSet<String> =
            compute_oracle_reverse_closure(&oracle_adjacency, entity_label, 1)
                .into_keys()
                .collect();
        assert_eq!(
            actual_hop1, expected_hop1,
            "V-19 hop-1 callers mismatch for {entity_key} ({entity_label})"
        );

        let callers_hop10_request = ReverseCallersRequest {
            dataset_file_path: dataset_path.to_path_buf(),
            entity_key: entity_key.clone(),
            hops_value: 10,
        };
        let ReverseCallersOutcome::Found(callers_hop10_doc) =
            build_reverse_callers_outcome(&row_tables, &callers_hop10_request)
        else {
            panic!("expected entity found for {entity_key}");
        };
        let actual_hop10: BTreeMap<String, usize> = callers_hop10_doc
            .results
            .iter()
            .map(|row| (key_to_label.get(&row.key).unwrap().clone(), row.hop))
            .collect();
        let expected_hop10 = compute_oracle_reverse_closure(&oracle_adjacency, entity_label, 10);
        assert_eq!(
            actual_hop10, expected_hop10,
            "V-19 hop-10 closure mismatch for {entity_key} ({entity_label})"
        );
    }
}

/// PRD V-24: every response document (search, callees, callers, exit-3 error) validates
/// against the frozen schema-v1-query-responses.json, and mutated documents fail.
#[test]
fn test_validate_schema_responses_v1() {
    let schema_text = fs::read_to_string(SCHEMA_V1_FILE_PATH).unwrap();
    let schema_root: Value = serde_json::from_str(&schema_text).unwrap();
    let dataset_path = pinned_itoa_dataset_path();
    let reader = DuckdbDatasetRowReader::new(dataset_path.to_path_buf());
    let row_tables = reader.read_graph_query_rows().unwrap();

    let search_doc = serde_json::to_value(rank_entity_search_matches(
        &row_tables,
        &EntitySearchRequest {
            dataset_file_path: dataset_path.to_path_buf(),
            query_text: "write".to_owned(),
            limit_value: 10,
        },
    ))
    .unwrap();
    validate_json_against_schema(&search_doc, &schema_root, &schema_root, "$").unwrap();

    let callees_doc = match build_forward_callees_outcome(
        &row_tables,
        &ForwardCalleesRequest {
            dataset_file_path: dataset_path.to_path_buf(),
            entity_key: "itoa::src/lib.rs::Buffer::format".to_owned(),
        },
    ) {
        ForwardCalleesOutcome::Found(doc) => serde_json::to_value(doc).unwrap(),
        ForwardCalleesOutcome::LookupError(_) => panic!("expected Buffer::format found"),
    };
    validate_json_against_schema(&callees_doc, &schema_root, &schema_root, "$").unwrap();

    let callers_doc = match build_reverse_callers_outcome(
        &row_tables,
        &ReverseCallersRequest {
            dataset_file_path: dataset_path.to_path_buf(),
            entity_key: "itoa::src/u128_ext.rs::mulhi".to_owned(),
            hops_value: 3,
        },
    ) {
        ReverseCallersOutcome::Found(doc) => serde_json::to_value(doc).unwrap(),
        ReverseCallersOutcome::LookupError(_) => panic!("expected mulhi found"),
    };
    validate_json_against_schema(&callers_doc, &schema_root, &schema_root, "$").unwrap();

    let error_doc = match build_forward_callees_outcome(
        &row_tables,
        &ForwardCalleesRequest {
            dataset_file_path: dataset_path.to_path_buf(),
            entity_key: "format".to_owned(),
        },
    ) {
        ForwardCalleesOutcome::LookupError(doc) => serde_json::to_value(doc).unwrap(),
        ForwardCalleesOutcome::Found(_) => panic!("expected format lookup error"),
    };
    validate_json_against_schema(&error_doc, &schema_root, &schema_root, "$").unwrap();

    let mut mutated_doc = callees_doc.clone();
    mutated_doc
        .as_object_mut()
        .unwrap()
        .insert("unexpected_extra_field".to_owned(), Value::Bool(true));
    assert!(
        validate_json_against_schema(&mutated_doc, &schema_root, &schema_root, "$").is_err(),
        "mutated document with extra property must fail schema validation"
    );
}

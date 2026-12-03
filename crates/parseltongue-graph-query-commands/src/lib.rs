#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

use crate::call_graph_walk_traversal::{
    ForwardCalleesOutcome, ReverseCallersOutcome, build_forward_callees_outcome,
    build_reverse_callers_outcome,
};
use crate::duckdb_dataset_row_reader::DuckdbDatasetRowReader;
use crate::entity_search_ranking_rules::rank_entity_search_matches;
use crate::graph_query_command_error::GraphQueryCommandError;
use crate::query_request_argument_parser::{QueryCommandRequest, parse_query_command_arguments};
use parseltongue_table_store_traits::GraphQueryRowSourcePort;
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[path = "call-graph-walk-traversal.rs"]
pub mod call_graph_walk_traversal;
#[path = "duckdb-dataset-row-reader.rs"]
pub mod duckdb_dataset_row_reader;
#[path = "entity-search-ranking-rules.rs"]
pub mod entity_search_ranking_rules;
#[path = "graph-gap-reason-rules.rs"]
pub mod graph_gap_reason_rules;
#[path = "graph-query-command-error.rs"]
pub mod graph_query_command_error;
#[path = "query-request-argument-parser.rs"]
pub mod query_request_argument_parser;
#[path = "query-response-document-builder.rs"]
mod query_response_document_builder;
#[path = "site-location-record-builder.rs"]
pub mod site_location_record_builder;

pub fn run_query_command_line(
    arguments: &[OsString],
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> ExitCode {
    match build_query_response_bytes(arguments) {
        Ok((dataset_file_path, response_bytes)) => {
            write_query_response_bytes(dataset_file_path, &response_bytes, stdout, stderr)
        }
        Err(error) => write_query_error_outcome(error, stdout, stderr),
    }
}

pub fn execute_query_request(
    _request: &QueryCommandRequest,
    _row_source: &impl GraphQueryRowSourcePort,
) -> Result<Vec<u8>, GraphQueryCommandError> {
    todo!("implement REQ-RUST-402.0 execute_query_request trait seam")
}

fn build_query_response_bytes(
    arguments: &[OsString],
) -> Result<(PathBuf, Vec<u8>), GraphQueryCommandError> {
    let request = parse_query_command_arguments(arguments)?;
    let dataset_file_path = match &request {
        QueryCommandRequest::Help => {
            todo!("implement REQ-RUST-401.0 --help usage output")
        }
        QueryCommandRequest::EntitySearch(search_request) => {
            search_request.dataset_file_path.clone()
        }
        QueryCommandRequest::ForwardCallees(callees_request) => {
            callees_request.dataset_file_path.clone()
        }
        QueryCommandRequest::ReverseCallers(callers_request) => {
            callers_request.dataset_file_path.clone()
        }
    };
    let row_tables = DuckdbDatasetRowReader::new(dataset_file_path.clone())
        .read_graph_query_rows()
        .map_err(|source| GraphQueryCommandError::DatasetReadFailure {
            file_path: dataset_file_path.clone(),
            source,
        })?;
    match request {
        QueryCommandRequest::Help => unreachable!("Help exits before opening DuckDB"),
        QueryCommandRequest::EntitySearch(search_request) => {
            let response_document = rank_entity_search_matches(&row_tables, &search_request);
            let response_bytes =
                serialize_json_document_line(&dataset_file_path, &response_document)?;
            Ok((dataset_file_path, response_bytes))
        }
        QueryCommandRequest::ForwardCallees(callees_request) => {
            match build_forward_callees_outcome(&row_tables, &callees_request) {
                ForwardCalleesOutcome::Found(document) => {
                    serialize_found_document(dataset_file_path, &document)
                }
                ForwardCalleesOutcome::LookupError(error_document) => {
                    serialize_lookup_error_document(&dataset_file_path, error_document)
                }
            }
        }
        QueryCommandRequest::ReverseCallers(callers_request) => {
            match build_reverse_callers_outcome(&row_tables, &callers_request) {
                ReverseCallersOutcome::Found(document) => {
                    serialize_found_document(dataset_file_path, &document)
                }
                ReverseCallersOutcome::LookupError(error_document) => {
                    serialize_lookup_error_document(&dataset_file_path, error_document)
                }
            }
        }
    }
}

fn serialize_found_document(
    dataset_file_path: PathBuf,
    document: &impl serde::Serialize,
) -> Result<(PathBuf, Vec<u8>), GraphQueryCommandError> {
    let response_bytes = serialize_json_document_line(&dataset_file_path, document)?;
    Ok((dataset_file_path, response_bytes))
}

fn serialize_lookup_error_document(
    dataset_file_path: &Path,
    error_document: crate::query_response_document_builder::EntityLookupErrorDocument,
) -> Result<(PathBuf, Vec<u8>), GraphQueryCommandError> {
    let response_bytes = serialize_json_document_line(dataset_file_path, &error_document)?;
    Err(GraphQueryCommandError::EntityLookupFailure {
        error_kind: error_document.error.kind,
        operand: error_document.error.operand,
        response_bytes,
    })
}

fn serialize_json_document_line(
    dataset_file_path: &Path,
    document: &impl serde::Serialize,
) -> Result<Vec<u8>, GraphQueryCommandError> {
    let mut response_bytes =
        serde_json::to_vec(document).map_err(|error| GraphQueryCommandError::InternalFailure {
            file_path: dataset_file_path.to_path_buf(),
            detail: error.to_string(),
        })?;
    response_bytes.push(b'\n');
    Ok(response_bytes)
}

fn write_query_response_bytes(
    dataset_file_path: PathBuf,
    response_bytes: &[u8],
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> ExitCode {
    match stdout.write_all(response_bytes) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(error) => write_query_error_line(
            GraphQueryCommandError::InternalFailure {
                file_path: dataset_file_path,
                detail: error.to_string(),
            },
            stderr,
        ),
    }
}

fn write_query_error_outcome(
    error: GraphQueryCommandError,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> ExitCode {
    if let GraphQueryCommandError::EntityLookupFailure {
        ref response_bytes, ..
    } = error
    {
        let _ = stdout.write_all(response_bytes);
    }
    write_query_error_line(error, stderr)
}

fn write_query_error_line(error: GraphQueryCommandError, stderr: &mut impl Write) -> ExitCode {
    let exit_code = error.read_command_exit_code();
    let error_line = error.build_command_error_line();
    let _ = writeln!(stderr, "{error_line}");
    ExitCode::from(exit_code)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::{execute_query_request, run_query_command_line};
    use crate::query_request_argument_parser::{
        EntitySearchRequest, ForwardCalleesRequest, QueryCommandRequest, ReverseCallersRequest,
    };
    use parseltongue_core_row_types::{
        GraphQueryDatasetInfo, GraphQueryEdgeRecord, GraphQueryNodeRecord, GraphQueryRowTables,
    };
    use parseltongue_table_store_traits::{GraphQueryRowReadError, GraphQueryRowSourcePort};
    use serde_json::Value;
    use std::ffi::OsString;
    use std::path::PathBuf;
    use std::process::ExitCode;

    struct FakeRowSource {
        tables: GraphQueryRowTables,
    }

    impl GraphQueryRowSourcePort for FakeRowSource {
        fn read_graph_query_rows(&self) -> Result<GraphQueryRowTables, GraphQueryRowReadError> {
            Ok(self.tables.clone())
        }
    }

    /// REQ-RUST-402.0: execute_query_request runs search, callees, and callers via GraphQueryRowSourcePort.
    #[test]
    fn test_execute_query_request_fake_port() {
        let make_node = |id: &str, key: &str| GraphQueryNodeRecord {
            node_identity_key_text: id.to_owned(),
            node_qualified_path_text: Some(key.to_owned()),
            node_input_category: Some("LocalItem".to_owned()),
            node_item_kind_value: Some("Function".to_owned()),
            node_owner_kind_value: Some("CrateRoot".to_owned()),
            node_source_relative_path: Some("src/lib.rs".to_owned()),
            node_function_body_ancestry_flag: Some(false),
            node_effective_visibility_kind: Some("Public".to_owned()),
            node_reachable_outside_crate_flag: Some(true),
            node_signature_text: None,
            node_payload_json_text: "{}".to_owned(),
        };
        let source = FakeRowSource {
            tables: GraphQueryRowTables {
                info: GraphQueryDatasetInfo {
                    run_generation_digest_value: "fake".to_owned(),
                    node_row_count_value: 2,
                    edge_row_count_value: 1,
                    node_file_digest_sha256: "n".to_owned(),
                    edge_file_digest_sha256: "e".to_owned(),
                },
                nodes: vec![make_node("1", "c::alpha"), make_node("2", "c::beta")],
                edges: vec![GraphQueryEdgeRecord {
                    edge_relation_kind: "Calls".to_owned(),
                    source_key: "c::alpha".to_owned(),
                    target_key: Some("c::beta".to_owned()),
                    edge_resolution_kind_value: "Extracted".to_owned(),
                    edge_unresolved_reason_value: None,
                    site_source_file_path: Some("src/lib.rs".to_owned()),
                    site_byte_start_value: Some(10),
                    site_byte_end_value: Some(16),
                    edge_dispatch_metadata_text: None,
                }],
            },
        };

        let search_bytes = execute_query_request(
            &QueryCommandRequest::EntitySearch(EntitySearchRequest {
                dataset_file_path: PathBuf::from("fake.duckdb"),
                query_text: "alpha".to_owned(),
                limit_value: 10,
            }),
            &source,
        )
        .unwrap();
        let search_doc: Value = serde_json::from_slice(&search_bytes).unwrap();
        assert_eq!(search_doc["results"][0]["key"], "c::alpha");

        let callees_bytes = execute_query_request(
            &QueryCommandRequest::ForwardCallees(ForwardCalleesRequest {
                dataset_file_path: PathBuf::from("fake.duckdb"),
                entity_key: "c::alpha".to_owned(),
            }),
            &source,
        )
        .unwrap();
        let callees_doc: Value = serde_json::from_slice(&callees_bytes).unwrap();
        assert_eq!(callees_doc["results"][0]["target_key"], "c::beta");

        let callers_bytes = execute_query_request(
            &QueryCommandRequest::ReverseCallers(ReverseCallersRequest {
                dataset_file_path: PathBuf::from("fake.duckdb"),
                entity_key: "c::beta".to_owned(),
                hops_value: 1,
            }),
            &source,
        )
        .unwrap();
        let callers_doc: Value = serde_json::from_slice(&callers_bytes).unwrap();
        assert_eq!(callers_doc["results"][0]["key"], "c::alpha");

        // Also check --help via run_query_command_line
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let exit_code =
            run_query_command_line(&[OsString::from("--help")], &mut stdout, &mut stderr);
        assert_eq!(exit_code, ExitCode::SUCCESS);
        assert!(stderr.is_empty());
        let usage = String::from_utf8(stdout).unwrap();
        assert!(usage.contains("code-entities-search-fuzzy"));
        assert!(usage.contains("forward-callees-query-graph"));
        assert!(usage.contains("reverse-callers-query-graph"));
    }
}

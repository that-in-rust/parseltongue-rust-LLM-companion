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

fn build_query_response_bytes(
    arguments: &[OsString],
) -> Result<(PathBuf, Vec<u8>), GraphQueryCommandError> {
    let request = parse_query_command_arguments(arguments)?;
    let dataset_file_path = match &request {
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
        QueryCommandRequest::EntitySearch(search_request) => {
            let response_document = rank_entity_search_matches(&row_tables, &search_request);
            let response_bytes =
                serialize_json_document_line(&dataset_file_path, &response_document)?;
            Ok((dataset_file_path, response_bytes))
        }
        QueryCommandRequest::ForwardCallees(callees_request) => serialize_forward_callees_outcome(
            dataset_file_path,
            build_forward_callees_outcome(&row_tables, &callees_request),
        ),
        QueryCommandRequest::ReverseCallers(callers_request) => serialize_reverse_callers_outcome(
            dataset_file_path,
            build_reverse_callers_outcome(&row_tables, &callers_request),
        ),
    }
}

fn serialize_reverse_callers_outcome(
    dataset_file_path: PathBuf,
    outcome: ReverseCallersOutcome,
) -> Result<(PathBuf, Vec<u8>), GraphQueryCommandError> {
    match outcome {
        ReverseCallersOutcome::Found(response_document) => {
            let response_bytes =
                serialize_json_document_line(&dataset_file_path, &response_document)?;
            Ok((dataset_file_path, response_bytes))
        }
        ReverseCallersOutcome::LookupError(error_document) => {
            let response_bytes = serialize_json_document_line(&dataset_file_path, &error_document)?;
            Err(GraphQueryCommandError::EntityLookupFailure {
                error_kind: error_document.error.kind,
                operand: error_document.error.operand,
                response_bytes,
            })
        }
    }
}

fn serialize_forward_callees_outcome(
    dataset_file_path: PathBuf,
    outcome: ForwardCalleesOutcome,
) -> Result<(PathBuf, Vec<u8>), GraphQueryCommandError> {
    match outcome {
        ForwardCalleesOutcome::Found(response_document) => {
            let response_bytes =
                serialize_json_document_line(&dataset_file_path, &response_document)?;
            Ok((dataset_file_path, response_bytes))
        }
        ForwardCalleesOutcome::LookupError(error_document) => {
            let response_bytes = serialize_json_document_line(&dataset_file_path, &error_document)?;
            Err(GraphQueryCommandError::EntityLookupFailure {
                error_kind: error_document.error.kind,
                operand: error_document.error.operand,
                response_bytes,
            })
        }
    }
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

#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

use crate::duckdb_dataset_row_reader::DuckdbDatasetRowReader;
use crate::entity_search_ranking_rules::rank_entity_search_matches;
use crate::graph_query_command_error::GraphQueryCommandError;
use crate::query_request_argument_parser::{QueryCommandRequest, parse_query_command_arguments};
use parseltongue_table_store_traits::GraphQueryRowSourcePort;
use std::ffi::OsString;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

#[path = "duckdb-dataset-row-reader.rs"]
pub mod duckdb_dataset_row_reader;
#[path = "entity-search-ranking-rules.rs"]
pub mod entity_search_ranking_rules;
#[path = "graph-query-command-error.rs"]
pub mod graph_query_command_error;
#[path = "query-request-argument-parser.rs"]
pub mod query_request_argument_parser;
#[path = "query-response-document-builder.rs"]
mod query_response_document_builder;

pub fn run_query_command_line(
    arguments: &[OsString],
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> ExitCode {
    match build_query_response_bytes(arguments) {
        Ok((dataset_file_path, response_bytes)) => {
            write_query_response_bytes(dataset_file_path, &response_bytes, stdout, stderr)
        }
        Err(error) => write_query_error_line(error, stderr),
    }
}

fn build_query_response_bytes(
    arguments: &[OsString],
) -> Result<(PathBuf, Vec<u8>), GraphQueryCommandError> {
    let QueryCommandRequest::EntitySearch(request) = parse_query_command_arguments(arguments)?;
    let dataset_file_path = request.dataset_file_path.clone();
    let row_tables = DuckdbDatasetRowReader::new(dataset_file_path.clone())
        .read_graph_query_rows()
        .map_err(|source| GraphQueryCommandError::DatasetReadFailure {
            file_path: dataset_file_path.clone(),
            source,
        })?;
    let response_document = rank_entity_search_matches(&row_tables, &request);
    let mut response_bytes = serde_json::to_vec(&response_document).map_err(|error| {
        GraphQueryCommandError::InternalFailure {
            file_path: dataset_file_path.clone(),
            detail: error.to_string(),
        }
    })?;
    response_bytes.push(b'\n');
    Ok((dataset_file_path, response_bytes))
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

fn write_query_error_line(error: GraphQueryCommandError, stderr: &mut impl Write) -> ExitCode {
    let exit_code = error.read_command_exit_code();
    let error_line = error.build_command_error_line();
    let _ = writeln!(stderr, "{error_line}");
    ExitCode::from(exit_code)
}

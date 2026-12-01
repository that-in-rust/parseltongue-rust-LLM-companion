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
    let request = match parse_query_command_arguments(arguments) {
        Ok(QueryCommandRequest::EntitySearch(request)) => request,
        Err(error) => return write_query_error_line(error, stderr),
    };
    let row_tables = match DuckdbDatasetRowReader::new(request.dataset_file_path.clone())
        .read_graph_query_rows()
    {
        Ok(row_tables) => row_tables,
        Err(source) => {
            return write_query_error_line(
                GraphQueryCommandError::DatasetReadFailure {
                    file_path: request.dataset_file_path,
                    source,
                },
                stderr,
            );
        }
    };
    let response_document = rank_entity_search_matches(&row_tables, &request);
    let mut response_bytes = match serde_json::to_vec(&response_document) {
        Ok(response_bytes) => response_bytes,
        Err(error) => {
            return write_query_error_line(
                GraphQueryCommandError::InternalFailure {
                    file_path: request.dataset_file_path,
                    detail: error.to_string(),
                },
                stderr,
            );
        }
    };
    response_bytes.push(b'\n');
    match stdout.write_all(&response_bytes) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(error) => write_query_error_line(
            GraphQueryCommandError::InternalFailure {
                file_path: request.dataset_file_path,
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

use crate::graph_query_command_error::GraphQueryCommandError;
use std::ffi::OsString;
use std::path::PathBuf;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EntitySearchRequest {
    pub dataset_file_path: PathBuf,
    pub query_text: String,
    pub limit_value: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum QueryCommandRequest {
    EntitySearch(EntitySearchRequest),
}

pub fn parse_query_command_arguments(
    _arguments: &[OsString],
) -> Result<QueryCommandRequest, GraphQueryCommandError> {
    Err(GraphQueryCommandError::MalformedRequest {
        detail: "request parsing is not implemented".to_owned(),
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::{EntitySearchRequest, QueryCommandRequest, parse_query_command_arguments};
    use crate::graph_query_command_error::GraphQueryCommandError;
    use std::ffi::OsString;
    use std::path::PathBuf;

    fn build_request_arguments(words: &[&str]) -> Vec<OsString> {
        words.iter().map(OsString::from).collect()
    }

    /// REQ-RUST-102.0: malformed argv is rejected and the default limit is ten.
    #[test]
    fn test_search_request_rejects_malformed_argv() {
        let mut malformed_arguments = vec![
            vec![],
            build_request_arguments(&["unknown"]),
            build_request_arguments(&[
                "search",
                "--dataset-file-path",
                "graph.duckdb",
                "--query",
                "fromat",
                "--unknown",
                "value",
            ]),
            build_request_arguments(&[
                "search",
                "--dataset-file-path",
                "graph.duckdb",
                "--query",
                "fromat",
                "--query",
                "format",
            ]),
            build_request_arguments(&["search", "--dataset-file-path"]),
            build_request_arguments(&["search", "--query", "fromat"]),
            build_request_arguments(&["search", "--dataset-file-path", "graph.duckdb"]),
            build_request_arguments(&[
                "search",
                "--dataset-file-path",
                "graph.duckdb",
                "--query",
                "",
            ]),
            build_request_arguments(&[
                "search",
                "--dataset-file-path",
                "graph.duckdb",
                "--query",
                "::",
            ]),
            build_request_arguments(&[
                "search",
                "--dataset-file-path",
                "graph.duckdb",
                "--query",
                "   ",
            ]),
            build_request_arguments(&[
                "search",
                "--dataset-file-path",
                "graph.duckdb",
                "--query",
                "fromat",
                "--limit",
                "not-an-integer",
            ]),
            build_request_arguments(&[
                "search",
                "--dataset-file-path",
                "graph.duckdb",
                "--query",
                "fromat",
                "--limit",
                "0",
            ]),
            build_request_arguments(&[
                "search",
                "--dataset-file-path",
                "graph.duckdb",
                "--query",
                "fromat",
                "--limit",
                "51",
            ]),
        ];

        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStringExt;
            malformed_arguments.push(vec![OsString::from_vec(vec![0xff])]);
        }

        malformed_arguments.iter().for_each(|arguments| {
            assert!(matches!(
                parse_query_command_arguments(arguments),
                Err(GraphQueryCommandError::MalformedRequest { .. })
            ));
        });

        let valid_arguments = build_request_arguments(&[
            "search",
            "--query",
            "fromat",
            "--dataset-file-path",
            "graph.duckdb",
        ]);
        assert_eq!(
            parse_query_command_arguments(&valid_arguments),
            Ok(QueryCommandRequest::EntitySearch(EntitySearchRequest {
                dataset_file_path: PathBuf::from("graph.duckdb"),
                query_text: "fromat".to_owned(),
                limit_value: 10,
            }))
        );
    }
}

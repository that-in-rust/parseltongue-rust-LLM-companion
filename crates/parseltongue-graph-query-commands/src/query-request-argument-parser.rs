use crate::entity_search_ranking_rules::build_query_token_list;
use crate::graph_query_command_error::GraphQueryCommandError;
use std::collections::HashSet;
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
    arguments: &[OsString],
) -> Result<QueryCommandRequest, GraphQueryCommandError> {
    let command = arguments
        .first()
        .and_then(|argument| argument.to_str())
        .ok_or_else(|| build_malformed_request_error("a command is required"))?;
    if command != "search" && command != "code-entities-search-fuzzy" {
        return Err(build_malformed_request_error("unknown command"));
    }

    let mut seen_flags = HashSet::new();
    let mut dataset_file_path = None;
    let mut query_text = None;
    let mut limit_value = None;
    let mut argument_index = 1;

    while argument_index < arguments.len() {
        let flag = arguments[argument_index]
            .to_str()
            .ok_or_else(|| build_malformed_request_error("arguments must be UTF-8"))?;
        if !matches!(flag, "--dataset-file-path" | "--query" | "--limit") {
            return Err(build_malformed_request_error("unknown flag or operand"));
        }
        if !seen_flags.insert(flag) {
            return Err(build_malformed_request_error("repeated flag"));
        }

        argument_index += 1;
        let value = arguments
            .get(argument_index)
            .ok_or_else(|| build_malformed_request_error("a flag is missing its value"))?;
        let value_text = value
            .to_str()
            .ok_or_else(|| build_malformed_request_error("arguments must be UTF-8"))?;
        if value_text.starts_with("--") {
            return Err(build_malformed_request_error("a flag is missing its value"));
        }

        match flag {
            "--dataset-file-path" => {
                dataset_file_path = Some(PathBuf::from(value.as_os_str()));
            }
            "--query" => query_text = Some(value_text.to_owned()),
            "--limit" => {
                let parsed_limit = value_text
                    .parse::<usize>()
                    .map_err(|_| build_malformed_request_error("--limit must be an integer"))?;
                if !(1..=50).contains(&parsed_limit) {
                    return Err(build_malformed_request_error(
                        "--limit must be between 1 and 50",
                    ));
                }
                limit_value = Some(parsed_limit);
            }
            _ => return Err(build_malformed_request_error("unknown flag")),
        }
        argument_index += 1;
    }

    let dataset_file_path = dataset_file_path
        .ok_or_else(|| build_malformed_request_error("--dataset-file-path is required"))?;
    let query_text =
        query_text.ok_or_else(|| build_malformed_request_error("--query is required"))?;
    if build_query_token_list(&query_text).is_empty() {
        return Err(build_malformed_request_error(
            "--query must contain at least one token",
        ));
    }

    Ok(QueryCommandRequest::EntitySearch(EntitySearchRequest {
        dataset_file_path,
        query_text,
        limit_value: limit_value.unwrap_or(10),
    }))
}

fn build_malformed_request_error(detail: &str) -> GraphQueryCommandError {
    GraphQueryCommandError::MalformedRequest {
        detail: detail.to_owned(),
    }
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

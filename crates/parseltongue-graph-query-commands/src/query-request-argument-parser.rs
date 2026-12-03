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
pub struct ForwardCalleesRequest {
    pub dataset_file_path: PathBuf,
    pub entity_key: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReverseCallersRequest {
    pub dataset_file_path: PathBuf,
    pub entity_key: String,
    pub hops_value: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum QueryCommandRequest {
    Help,
    EntitySearch(EntitySearchRequest),
    ForwardCallees(ForwardCalleesRequest),
    ReverseCallers(ReverseCallersRequest),
}

#[derive(Default)]
struct SearchQueryArgumentValues {
    dataset_file_path: Option<PathBuf>,
    query_text: Option<String>,
    limit_value: Option<usize>,
}

enum SearchQueryArgumentValue {
    DatasetFilePath(PathBuf),
    QueryText(String),
    Limit(usize),
}

pub fn parse_query_command_arguments(
    arguments: &[OsString],
) -> Result<QueryCommandRequest, GraphQueryCommandError> {
    let command_text = arguments
        .first()
        .and_then(|argument| argument.to_str())
        .ok_or_else(|| build_malformed_request_error("a command is required"))?;
    if matches!(command_text, "--help" | "-h" | "help")
        || (arguments.len() == 2
            && matches!(
                command_text,
                "search"
                    | "code-entities-search-fuzzy"
                    | "callees"
                    | "forward-callees-query-graph"
                    | "callers"
                    | "reverse-callers-query-graph"
            )
            && arguments
                .get(1)
                .and_then(|arg| arg.to_str())
                .is_some_and(|text| matches!(text, "--help" | "-h")))
    {
        return Ok(QueryCommandRequest::Help);
    }
    match command_text {
        "search" | "code-entities-search-fuzzy" => {
            let argument_values = parse_query_argument_values(&arguments[1..])?;
            assemble_entity_search_request(argument_values)
        }
        "callees" | "forward-callees-query-graph" => {
            parse_forward_callees_arguments(&arguments[1..])
        }
        "callers" | "reverse-callers-query-graph" => {
            parse_reverse_callers_arguments(&arguments[1..])
        }
        _ => Err(build_malformed_request_error("unknown command")),
    }
}

fn parse_query_argument_values(
    arguments: &[OsString],
) -> Result<SearchQueryArgumentValues, GraphQueryCommandError> {
    let mut seen_flags = HashSet::new();
    let mut argument_values = SearchQueryArgumentValues::default();
    let mut argument_iterator = arguments.iter();

    while let Some(flag_argument) = argument_iterator.next() {
        let flag_text = read_query_argument_text(flag_argument)?;
        if !matches!(flag_text, "--dataset-file-path" | "--query" | "--limit") {
            return Err(build_malformed_request_error("unknown flag or operand"));
        }
        if !seen_flags.insert(flag_text) {
            return Err(build_malformed_request_error("repeated flag"));
        }

        let value_argument = argument_iterator
            .next()
            .ok_or_else(|| build_malformed_request_error("a flag is missing its value"))?;
        let value = parse_query_argument_value(flag_text, value_argument)?;
        match value {
            SearchQueryArgumentValue::DatasetFilePath(path) => {
                argument_values.dataset_file_path = Some(path);
            }
            SearchQueryArgumentValue::QueryText(query_text) => {
                argument_values.query_text = Some(query_text);
            }
            SearchQueryArgumentValue::Limit(limit_value) => {
                argument_values.limit_value = Some(limit_value);
            }
        }
    }

    Ok(argument_values)
}

fn read_query_argument_text(argument: &OsString) -> Result<&str, GraphQueryCommandError> {
    argument
        .to_str()
        .ok_or_else(|| build_malformed_request_error("arguments must be UTF-8"))
}

fn parse_query_argument_value(
    flag_text: &str,
    value_argument: &OsString,
) -> Result<SearchQueryArgumentValue, GraphQueryCommandError> {
    let value_text = read_query_argument_text(value_argument)?;
    if matches!(value_text, "--dataset-file-path" | "--query" | "--limit") {
        return Err(build_malformed_request_error("a flag is missing its value"));
    }

    match flag_text {
        "--dataset-file-path" => Ok(SearchQueryArgumentValue::DatasetFilePath(PathBuf::from(
            value_argument.as_os_str(),
        ))),
        "--query" => Ok(SearchQueryArgumentValue::QueryText(value_text.to_owned())),
        "--limit" => {
            let parsed_limit = value_text
                .parse::<usize>()
                .map_err(|_| build_malformed_request_error("--limit must be an integer"))?;
            if !(1..=50).contains(&parsed_limit) {
                return Err(build_malformed_request_error(
                    "--limit must be between 1 and 50",
                ));
            }
            Ok(SearchQueryArgumentValue::Limit(parsed_limit))
        }
        _ => Err(build_malformed_request_error("unknown flag")),
    }
}

fn assemble_entity_search_request(
    argument_values: SearchQueryArgumentValues,
) -> Result<QueryCommandRequest, GraphQueryCommandError> {
    let dataset_file_path = argument_values
        .dataset_file_path
        .ok_or_else(|| build_malformed_request_error("--dataset-file-path is required"))?;
    let query_text = argument_values
        .query_text
        .ok_or_else(|| build_malformed_request_error("--query is required"))?;
    if build_query_token_list(&query_text).is_empty() {
        return Err(build_malformed_request_error(
            "--query must contain at least one token",
        ));
    }

    Ok(QueryCommandRequest::EntitySearch(EntitySearchRequest {
        dataset_file_path,
        query_text,
        limit_value: argument_values.limit_value.unwrap_or(10),
    }))
}

fn parse_forward_callees_arguments(
    arguments: &[OsString],
) -> Result<QueryCommandRequest, GraphQueryCommandError> {
    let mut seen_flags = HashSet::new();
    let mut dataset_file_path = None;
    let mut entity_key = None;
    let mut argument_iterator = arguments.iter();

    while let Some(flag_argument) = argument_iterator.next() {
        let flag_text = read_query_argument_text(flag_argument)?;
        let value_argument = read_allowed_flag_value_argument(
            flag_text,
            &["--dataset-file-path", "--entity"],
            &mut seen_flags,
            &mut argument_iterator,
        )?;
        assign_forward_callees_flag(
            flag_text,
            value_argument,
            &mut dataset_file_path,
            &mut entity_key,
        )?;
    }

    assemble_forward_callees_request(dataset_file_path, entity_key)
}

fn assign_forward_callees_flag(
    flag_text: &str,
    value_argument: &OsString,
    dataset_file_path: &mut Option<PathBuf>,
    entity_key: &mut Option<String>,
) -> Result<(), GraphQueryCommandError> {
    match flag_text {
        "--dataset-file-path" => {
            *dataset_file_path = Some(PathBuf::from(value_argument.as_os_str()));
            Ok(())
        }
        "--entity" => {
            let value_text = read_query_argument_text(value_argument)?;
            *entity_key = Some(value_text.to_owned());
            Ok(())
        }
        _ => Err(build_malformed_request_error("unknown flag")),
    }
}

fn assemble_forward_callees_request(
    dataset_file_path: Option<PathBuf>,
    entity_key: Option<String>,
) -> Result<QueryCommandRequest, GraphQueryCommandError> {
    let dataset_file_path = dataset_file_path
        .ok_or_else(|| build_malformed_request_error("--dataset-file-path is required"))?;
    let entity_key =
        entity_key.ok_or_else(|| build_malformed_request_error("--entity is required"))?;
    if entity_key.is_empty() {
        return Err(build_malformed_request_error("--entity must not be empty"));
    }

    Ok(QueryCommandRequest::ForwardCallees(ForwardCalleesRequest {
        dataset_file_path,
        entity_key,
    }))
}

fn parse_reverse_callers_arguments(
    arguments: &[OsString],
) -> Result<QueryCommandRequest, GraphQueryCommandError> {
    let mut seen_flags = HashSet::new();
    let mut dataset_file_path = None;
    let mut entity_key = None;
    let mut hops_value = None;
    let mut argument_iterator = arguments.iter();

    while let Some(flag_argument) = argument_iterator.next() {
        let flag_text = read_query_argument_text(flag_argument)?;
        let value_argument = read_allowed_flag_value_argument(
            flag_text,
            &["--dataset-file-path", "--entity", "--hops"],
            &mut seen_flags,
            &mut argument_iterator,
        )?;
        assign_reverse_callers_flag(
            flag_text,
            value_argument,
            &mut dataset_file_path,
            &mut entity_key,
            &mut hops_value,
        )?;
    }

    assemble_reverse_callers_request(dataset_file_path, entity_key, hops_value)
}

fn read_allowed_flag_value_argument<'a>(
    flag_text: &'a str,
    allowed_flags: &[&str],
    seen_flags: &mut HashSet<&'a str>,
    argument_iterator: &mut std::slice::Iter<'a, OsString>,
) -> Result<&'a OsString, GraphQueryCommandError> {
    if !allowed_flags.contains(&flag_text) {
        return Err(build_malformed_request_error("unknown flag or operand"));
    }
    if !seen_flags.insert(flag_text) {
        return Err(build_malformed_request_error("repeated flag"));
    }
    let value_argument = argument_iterator
        .next()
        .ok_or_else(|| build_malformed_request_error("a flag is missing its value"))?;
    let value_text = read_query_argument_text(value_argument)?;
    if allowed_flags.contains(&value_text) {
        return Err(build_malformed_request_error("a flag is missing its value"));
    }
    Ok(value_argument)
}

fn assign_reverse_callers_flag(
    flag_text: &str,
    value_argument: &OsString,
    dataset_file_path: &mut Option<PathBuf>,
    entity_key: &mut Option<String>,
    hops_value: &mut Option<usize>,
) -> Result<(), GraphQueryCommandError> {
    match flag_text {
        "--dataset-file-path" => {
            *dataset_file_path = Some(PathBuf::from(value_argument.as_os_str()));
            Ok(())
        }
        "--entity" => {
            let value_text = read_query_argument_text(value_argument)?;
            *entity_key = Some(value_text.to_owned());
            Ok(())
        }
        "--hops" => {
            let value_text = read_query_argument_text(value_argument)?;
            let parsed_hops = value_text.parse::<usize>().map_err(|_| {
                build_malformed_request_error("--hops must be an integer from 1 to 10")
            })?;
            if !(1..=10).contains(&parsed_hops) {
                return Err(build_malformed_request_error(
                    "--hops must be an integer from 1 to 10",
                ));
            }
            *hops_value = Some(parsed_hops);
            Ok(())
        }
        _ => Err(build_malformed_request_error("unknown flag")),
    }
}

fn assemble_reverse_callers_request(
    dataset_file_path: Option<PathBuf>,
    entity_key: Option<String>,
    hops_value: Option<usize>,
) -> Result<QueryCommandRequest, GraphQueryCommandError> {
    let dataset_file_path = dataset_file_path
        .ok_or_else(|| build_malformed_request_error("--dataset-file-path is required"))?;
    let entity_key =
        entity_key.ok_or_else(|| build_malformed_request_error("--entity is required"))?;
    if entity_key.is_empty() {
        return Err(build_malformed_request_error("--entity must not be empty"));
    }

    Ok(QueryCommandRequest::ReverseCallers(ReverseCallersRequest {
        dataset_file_path,
        entity_key,
        hops_value: hops_value.unwrap_or(1),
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

    /// REQ-RUST-201.0: malformed callees argv is rejected and both verbs parse cleanly.
    #[test]
    fn test_callees_request_rejects_malformed_argv() {
        let mut malformed_arguments = vec![
            build_request_arguments(&["callees"]),
            build_request_arguments(&["callees", "--dataset-file-path", "graph.duckdb"]),
            build_request_arguments(&["callees", "--entity", "itoa::src/lib.rs::Buffer::format"]),
            build_request_arguments(&[
                "callees",
                "--dataset-file-path",
                "graph.duckdb",
                "--entity",
                "",
            ]),
            build_request_arguments(&[
                "callees",
                "--dataset-file-path",
                "graph.duckdb",
                "--entity",
                "a",
                "--entity",
                "b",
            ]),
            build_request_arguments(&[
                "callees",
                "--dataset-file-path",
                "graph.duckdb",
                "--entity",
                "a",
                "--unknown",
                "x",
            ]),
            build_request_arguments(&[
                "forward-callees-query-graph",
                "--dataset-file-path",
                "graph.duckdb",
                "--entity",
            ]),
        ];
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStringExt;
            malformed_arguments.push(vec![
                OsString::from("callees"),
                OsString::from("--dataset-file-path"),
                OsString::from("graph.duckdb"),
                OsString::from("--entity"),
                OsString::from_vec(vec![0xff]),
            ]);
        }

        malformed_arguments.iter().for_each(|arguments| {
            assert!(matches!(
                parse_query_command_arguments(arguments),
                Err(GraphQueryCommandError::MalformedRequest { .. })
            ));
        });

        let valid_short = build_request_arguments(&[
            "callees",
            "--entity",
            "itoa::src/lib.rs::Buffer::format",
            "--dataset-file-path",
            "graph.duckdb",
        ]);
        let valid_long = build_request_arguments(&[
            "forward-callees-query-graph",
            "--dataset-file-path",
            "graph.duckdb",
            "--entity",
            "itoa::src/lib.rs::Buffer::format",
        ]);
        let expected = Ok(QueryCommandRequest::ForwardCallees(
            super::ForwardCalleesRequest {
                dataset_file_path: PathBuf::from("graph.duckdb"),
                entity_key: "itoa::src/lib.rs::Buffer::format".to_owned(),
            },
        ));
        assert_eq!(parse_query_command_arguments(&valid_short), expected);
        assert_eq!(parse_query_command_arguments(&valid_long), expected);
    }

    /// REQ-RUST-301.0: callers parser enforces required flags, hops 1..=10, and UTF-8.
    #[test]
    fn test_callers_request_rejects_malformed_argv() {
        let mut malformed_arguments = vec![
            build_request_arguments(&["callers"]),
            build_request_arguments(&["callers", "--dataset-file-path", "graph.duckdb"]),
            build_request_arguments(&["callers", "--entity", "itoa::src/u128_ext.rs::mulhi"]),
            build_request_arguments(&[
                "callers",
                "--dataset-file-path",
                "graph.duckdb",
                "--entity",
                "",
            ]),
            build_request_arguments(&[
                "callers",
                "--dataset-file-path",
                "graph.duckdb",
                "--entity",
                "a",
                "--hops",
                "0",
            ]),
            build_request_arguments(&[
                "callers",
                "--dataset-file-path",
                "graph.duckdb",
                "--entity",
                "a",
                "--hops",
                "11",
            ]),
            build_request_arguments(&[
                "callers",
                "--dataset-file-path",
                "graph.duckdb",
                "--entity",
                "a",
                "--hops",
                "x",
            ]),
            build_request_arguments(&[
                "callers",
                "--dataset-file-path",
                "graph.duckdb",
                "--entity",
                "a",
                "--hops",
                "2",
                "--hops",
                "3",
            ]),
            build_request_arguments(&[
                "reverse-callers-query-graph",
                "--dataset-file-path",
                "graph.duckdb",
                "--entity",
                "a",
                "--unknown",
                "1",
            ]),
        ];
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStringExt;
            malformed_arguments.push(vec![
                OsString::from("callers"),
                OsString::from("--dataset-file-path"),
                OsString::from("graph.duckdb"),
                OsString::from("--entity"),
                OsString::from_vec(vec![0xff]),
            ]);
        }

        malformed_arguments.iter().for_each(|arguments| {
            assert!(matches!(
                parse_query_command_arguments(arguments),
                Err(GraphQueryCommandError::MalformedRequest { .. })
            ));
        });

        let valid_default = build_request_arguments(&[
            "callers",
            "--entity",
            "itoa::src/u128_ext.rs::mulhi",
            "--dataset-file-path",
            "graph.duckdb",
        ]);
        assert_eq!(
            parse_query_command_arguments(&valid_default),
            Ok(QueryCommandRequest::ReverseCallers(
                super::ReverseCallersRequest {
                    dataset_file_path: PathBuf::from("graph.duckdb"),
                    entity_key: "itoa::src/u128_ext.rs::mulhi".to_owned(),
                    hops_value: 1,
                }
            ))
        );

        let valid_hops = build_request_arguments(&[
            "reverse-callers-query-graph",
            "--hops",
            "3",
            "--dataset-file-path",
            "graph.duckdb",
            "--entity",
            "itoa::src/u128_ext.rs::mulhi",
        ]);
        assert_eq!(
            parse_query_command_arguments(&valid_hops),
            Ok(QueryCommandRequest::ReverseCallers(
                super::ReverseCallersRequest {
                    dataset_file_path: PathBuf::from("graph.duckdb"),
                    entity_key: "itoa::src/u128_ext.rs::mulhi".to_owned(),
                    hops_value: 3,
                }
            ))
        );
    }

    /// REQ-RUST-401.0: --help, -h, help, and <subcommand> --help parse to QueryCommandRequest::Help.
    #[test]
    fn test_help_flag_prints_usage_exit_zero() {
        for argv in [
            &["--help"][..],
            &["-h"][..],
            &["help"][..],
            &["search", "--help"][..],
            &["callees", "-h"][..],
            &["callers", "--help"][..],
        ] {
            let arguments = build_request_arguments(argv);
            assert_eq!(
                parse_query_command_arguments(&arguments),
                Ok(QueryCommandRequest::Help)
            );
        }
    }

    /// REQ-RUST-402.0: --query '--foo' parses cleanly; --query --limit 5 still fails as missing value.
    #[test]
    fn test_query_accepts_double_dash_value() {
        let valid = build_request_arguments(&[
            "search",
            "--dataset-file-path",
            "graph.duckdb",
            "--query",
            "--foo",
        ]);
        assert_eq!(
            parse_query_command_arguments(&valid),
            Ok(QueryCommandRequest::EntitySearch(
                super::EntitySearchRequest {
                    dataset_file_path: PathBuf::from("graph.duckdb"),
                    query_text: "--foo".to_owned(),
                    limit_value: 10,
                }
            ))
        );

        let missing_value = build_request_arguments(&[
            "search",
            "--dataset-file-path",
            "graph.duckdb",
            "--query",
            "--limit",
            "5",
        ]);
        assert!(matches!(
            parse_query_command_arguments(&missing_value),
            Err(GraphQueryCommandError::MalformedRequest { .. })
        ));
    }
}

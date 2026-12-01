#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

#[path = "entity-search-ranking-rules.rs"]
pub mod entity_search_ranking_rules;
#[path = "graph-query-command-error.rs"]
pub mod graph_query_command_error;
#[path = "query-request-argument-parser.rs"]
pub mod query_request_argument_parser;
#[path = "query-response-document-builder.rs"]
mod query_response_document_builder;

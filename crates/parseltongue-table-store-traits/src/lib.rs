#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

//! Indexed v2 adjacency query, write, and overlay trait ports (L2).

#[path = "v2-adjacency-query-port.rs"]
mod v2_adjacency_query_port;
pub use v2_adjacency_query_port::*;

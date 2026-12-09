#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

//! Zero-dependency v2 compiler-grounded graph record types (L1).

#[path = "v2-graph-row-records.rs"]
mod v2_graph_row_records;
pub use v2_graph_row_records::*;

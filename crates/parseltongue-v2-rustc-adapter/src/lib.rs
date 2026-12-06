#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

//! Proposal 2 (v1.9) compiler-grounded Level 1 + Level 2 adapter, indexed store,
//! external rust-analyzer overlay, and offline CLI query runner.

pub mod e2e_query_cli_runner;
pub mod indexed_adjacency_store;
pub mod rust_analyzer_overlay;
pub mod rustc_thir_mir_collector;

pub use e2e_query_cli_runner::*;
pub use indexed_adjacency_store::*;
pub use rust_analyzer_overlay::*;
pub use rustc_thir_mir_collector::*;

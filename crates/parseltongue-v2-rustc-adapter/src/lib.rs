#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

//! v2.0.0 compiler-grounded Level 1 + Level 2 adapter, DuckDB adjacency store,
//! read-only SQL runner, rust-analyzer overlay, and companion binary resolver.

pub mod indexed_adjacency_store;
pub mod readonly_sql_runner;
pub mod rust_analyzer_overlay;
pub mod rustc_thir_mir_collector;
pub mod vendor_binary_resolver;
pub mod workspace_fingerprint_scanner;

pub use indexed_adjacency_store::*;
pub use readonly_sql_runner::*;
pub use rust_analyzer_overlay::*;
pub use rustc_thir_mir_collector::*;
pub use vendor_binary_resolver::*;
pub use workspace_fingerprint_scanner::*;

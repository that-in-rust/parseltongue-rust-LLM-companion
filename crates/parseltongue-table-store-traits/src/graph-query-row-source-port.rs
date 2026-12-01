use parseltongue_core_row_types::GraphQueryRowTables;
use std::path::PathBuf;
use thiserror::Error;

#[derive(Clone, Debug, Error, Eq, PartialEq)]
pub enum GraphQueryRowReadError {
    #[error("dataset file is missing: {file_path}")]
    DatasetFileMissing { file_path: PathBuf },
    #[error("dataset could not be opened at {file_path}: {detail}")]
    DatasetOpenFailed { file_path: PathBuf, detail: String },
    #[error("dataset table is missing: {table_name}")]
    DatasetTableMissing { table_name: String },
    #[error("dataset column is missing: {table_name}.{column_name}")]
    DatasetColumnMissing {
        table_name: String,
        column_name: String,
    },
    #[error("dataset info table has {row_count} rows, expected one")]
    DatasetInfoRowCount { row_count: usize },
    #[error("dataset row shape is invalid: {detail}")]
    DatasetRowShapeInvalid { detail: String },
}

pub trait GraphQueryRowSourcePort {
    fn read_graph_query_rows(&self) -> Result<GraphQueryRowTables, GraphQueryRowReadError>;
}

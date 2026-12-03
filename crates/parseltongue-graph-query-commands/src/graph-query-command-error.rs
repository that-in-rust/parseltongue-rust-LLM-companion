use parseltongue_table_store_traits::GraphQueryRowReadError;
use std::path::PathBuf;
use thiserror::Error;

#[derive(Clone, Debug, Error, Eq, PartialEq)]
pub enum GraphQueryCommandError {
    #[error("malformed_request: {detail}")]
    MalformedRequest { detail: String },
    #[error("{error_kind}: {operand}")]
    EntityLookupFailure {
        error_kind: String,
        operand: String,
        response_bytes: Vec<u8>,
    },
    #[error("dataset read failed at {file_path:?}: {source}")]
    DatasetReadFailure {
        file_path: PathBuf,
        source: GraphQueryRowReadError,
    },
    #[error("internal failure at {file_path:?}: {detail}")]
    InternalFailure { file_path: PathBuf, detail: String },
}

impl GraphQueryCommandError {
    pub fn read_command_exit_code(&self) -> u8 {
        match self {
            Self::MalformedRequest { .. } => 2,
            Self::EntityLookupFailure { .. } => 3,
            Self::DatasetReadFailure { source, .. } => match source {
                GraphQueryRowReadError::DatasetFileMissing { .. }
                | GraphQueryRowReadError::DatasetOpenFailed { .. }
                | GraphQueryRowReadError::DatasetTableMissing { .. }
                | GraphQueryRowReadError::DatasetColumnMissing { .. }
                | GraphQueryRowReadError::DatasetInfoRowCount { .. } => 4,
                GraphQueryRowReadError::DatasetRowShapeInvalid { .. } => 1,
            },
            Self::InternalFailure { .. } => 1,
        }
    }

    pub fn build_command_error_line(&self) -> String {
        match self {
            Self::MalformedRequest { detail } => {
                format!(
                    "malformed_request: {}",
                    sanitize_command_error_detail(detail)
                )
            }
            Self::EntityLookupFailure {
                error_kind,
                operand,
                ..
            } => format!(
                "{}: {}",
                sanitize_command_error_detail(error_kind),
                sanitize_command_error_detail(operand)
            ),
            Self::DatasetReadFailure { file_path, source } => {
                let error_kind = if self.read_command_exit_code() == 4 {
                    "dataset_invalid"
                } else {
                    "internal_failure"
                };
                format!(
                    "{error_kind}: {file_path:?}: {}",
                    sanitize_command_error_detail(&source.to_string())
                )
            }
            Self::InternalFailure { file_path, detail } => format!(
                "internal_failure: {file_path:?}: {}",
                sanitize_command_error_detail(detail)
            ),
        }
    }
}

fn sanitize_command_error_detail(error_detail_text: &str) -> String {
    error_detail_text.replace(['\n', '\r'], " ")
}

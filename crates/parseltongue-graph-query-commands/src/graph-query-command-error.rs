use thiserror::Error;

#[derive(Clone, Debug, Error, Eq, PartialEq)]
pub enum GraphQueryCommandError {
    #[error("malformed_request: {detail}")]
    MalformedRequest { detail: String },
}

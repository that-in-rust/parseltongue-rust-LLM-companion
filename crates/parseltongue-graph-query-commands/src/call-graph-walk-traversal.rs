use crate::query_request_argument_parser::ForwardCalleesRequest;
use crate::query_response_document_builder::{EntityLookupErrorDocument, ForwardCalleesDocument};
use parseltongue_core_row_types::GraphQueryRowTables;

#[derive(Clone, Debug, PartialEq)]
pub enum ForwardCalleesOutcome {
    Found(ForwardCalleesDocument),
    LookupError(EntityLookupErrorDocument),
}

#[allow(unused_variables)]
pub fn build_forward_callees_outcome(
    row_tables: &GraphQueryRowTables,
    request: &ForwardCalleesRequest,
) -> ForwardCalleesOutcome {
    todo!("implement REQ-RUST-202.0 through REQ-RUST-207.0 forward callees traversal")
}

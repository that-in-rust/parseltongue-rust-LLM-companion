use parseltongue_core_row_types::GraphQueryEdgeRecord;
use serde::Serialize;
use serde_json::Value;

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
pub struct MacroTokenOriginSpan {
    pub file: String,
    pub byte_start: i64,
    pub byte_end: i64,
    pub kind: String,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
pub struct MacroTokenOriginPair {
    pub first_token: MacroTokenOriginSpan,
    pub last_token: MacroTokenOriginSpan,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
pub struct QuerySiteLocationRecord {
    pub file: String,
    pub byte_start: i64,
    pub byte_end: i64,
    pub text_kind: String,
    pub origin: Option<MacroTokenOriginPair>,
}

#[allow(unused_variables)]
pub(crate) fn build_edge_site_location(
    edge_row: &GraphQueryEdgeRecord,
    dispatch_metadata: Option<&Value>,
) -> Option<QuerySiteLocationRecord> {
    todo!("implement REQ-RUST-204.0 site location and macro origin builder")
}

use parseltongue_core_row_types::{GraphQueryNodeRecord, GraphQueryRowTables};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
pub struct GraphGapDetailRecord {
    pub kind: String,
    pub trait_method_key: Option<String>,
    pub implements_count: Option<usize>,
    pub other_inbound_counts: Option<BTreeMap<String, usize>>,
    pub suggested_search: Option<String>,
    pub suggested_search_note: Option<String>,
    pub derived_from_key: Option<bool>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
pub struct GraphNodeBoundaryRecord {
    pub key: String,
    pub gaps: Vec<GraphGapDetailRecord>,
}

#[allow(unused_variables)]
pub(crate) fn collect_target_gap_kinds(target_node: &GraphQueryNodeRecord) -> Vec<String> {
    todo!("implement REQ-RUST-206.0 target gap rules")
}

#[allow(unused_variables)]
pub(crate) fn collect_node_boundary_record(
    row_tables: &GraphQueryRowTables,
    node_row: &GraphQueryNodeRecord,
) -> Option<GraphNodeBoundaryRecord> {
    todo!("implement REQ-RUST-206.0 node boundary gap rules")
}

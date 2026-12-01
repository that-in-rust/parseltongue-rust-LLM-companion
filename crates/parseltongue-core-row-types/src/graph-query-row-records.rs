#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GraphQueryDatasetInfo {
    pub run_generation_digest_value: String,
    pub node_row_count_value: i64,
    pub edge_row_count_value: i64,
    pub node_file_digest_sha256: String,
    pub edge_file_digest_sha256: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GraphQueryNodeRecord {
    pub node_identity_key_text: String,
    pub node_qualified_path_text: Option<String>,
    pub node_input_category: Option<String>,
    pub node_item_kind_value: Option<String>,
    pub node_owner_kind_value: Option<String>,
    pub node_source_relative_path: Option<String>,
    pub node_function_body_ancestry_flag: Option<bool>,
    pub node_effective_visibility_kind: Option<String>,
    pub node_reachable_outside_crate_flag: Option<bool>,
    pub node_signature_text: Option<String>,
    pub node_payload_json_text: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GraphQueryEdgeRecord {
    pub edge_relation_kind: String,
    pub source_key: String,
    pub target_key: Option<String>,
    pub edge_resolution_kind_value: String,
    pub edge_unresolved_reason_value: Option<String>,
    pub site_source_file_path: Option<String>,
    pub site_byte_start_value: Option<i64>,
    pub site_byte_end_value: Option<i64>,
    pub edge_dispatch_metadata_text: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GraphQueryRowTables {
    pub info: GraphQueryDatasetInfo,
    pub nodes: Vec<GraphQueryNodeRecord>,
    pub edges: Vec<GraphQueryEdgeRecord>,
}

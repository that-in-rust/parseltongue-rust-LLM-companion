use crate::graph_gap_reason_rules::GraphNodeBoundaryRecord;
use crate::query_request_argument_parser::EntitySearchRequest;
use crate::site_location_record_builder::QuerySiteLocationRecord;
use parseltongue_core_row_types::{GraphQueryNodeRecord, GraphQueryRowTables};
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct EntitySearchCandidate {
    pub key: String,
    pub match_class: u8,
    pub token_matches: Vec<SearchTokenMatchRecord>,
    pub input_category: Option<String>,
    pub item_kind: Option<String>,
    pub owner_kind: Option<String>,
    pub visibility: Option<String>,
    pub reachable_outside_crate: Option<bool>,
    pub signature: Option<String>,
    pub definition: Option<SearchDefinitionSourceLocation>,
    pub generated_by_macro_call: Option<String>,
    pub edges_in: BTreeMap<String, usize>,
    pub edges_out: BTreeMap<String, usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct EntitySearchDocument {
    pub schema_version: u8,
    pub command: String,
    pub dataset: SearchDatasetSummaryRecord,
    pub query: String,
    pub tokens: Vec<String>,
    pub limit: usize,
    pub results: Vec<EntitySearchCandidate>,
    pub total_match_count: usize,
    pub truncated: bool,
    pub unmatched_tokens: Vec<String>,
    pub name_groups: Vec<SearchNameGroupRecord>,
    pub searched_fields: Vec<String>,
    pub entry_points: Vec<SearchEntryPointRecord>,
    pub entry_point_total: usize,
    pub ranking_note: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct SearchTokenMatchRecord {
    pub token: String,
    pub class: u8,
    pub similarity: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct SearchNameGroupRecord {
    pub leaf_name: String,
    pub input_category: Option<String>,
    pub item_kind: Option<String>,
    pub owner_kind: Option<String>,
    pub count: usize,
    pub first_keys: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct SearchEntryPointRecord {
    pub key: String,
    pub item_kind: String,
    pub signature: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct SearchDefinitionSourceLocation {
    pub file: String,
    pub byte_start: i64,
    pub byte_end: i64,
    pub text_kind: String,
    pub origin: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct SearchDatasetSummaryRecord {
    pub run_generation_digest_value: String,
    pub node_row_count_value: i64,
    pub edge_row_count_value: i64,
    pub node_file_digest_sha256: String,
    pub edge_file_digest_sha256: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct ForwardCalleeRow {
    pub resolution_kind: String,
    pub target_key: Option<String>,
    pub unresolved_reason: Option<String>,
    pub target_input_category: Option<String>,
    pub target_item_kind: Option<String>,
    pub site: Option<QuerySiteLocationRecord>,
    pub call_source_text: Option<String>,
    pub dispatch_kind: Option<String>,
    pub target_out_count: Option<usize>,
    pub target_out_unknown: Option<String>,
    pub external_crate: Option<String>,
    pub proof_kind: Option<String>,
    pub assumptions: Option<Vec<String>>,
    pub definition_path_claimed: Option<bool>,
    pub target_gaps: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct ForwardCalleesDocument {
    pub schema_version: u8,
    pub command: String,
    pub dataset: SearchDatasetSummaryRecord,
    pub entity: String,
    pub results: Vec<ForwardCalleeRow>,
    pub result_count: usize,
    pub boundaries: Vec<GraphNodeBoundaryRecord>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct EntityLookupErrorDetail {
    pub kind: String,
    pub operand: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct EntityLookupErrorDocument {
    pub schema_version: u8,
    pub command: String,
    pub dataset: SearchDatasetSummaryRecord,
    pub error: EntityLookupErrorDetail,
    pub candidates: Vec<EntitySearchCandidate>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct ReverseCallSiteRecord {
    pub resolution_kind: String,
    pub site: Option<QuerySiteLocationRecord>,
    pub call_source_text: Option<String>,
    pub dispatch_kind: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct ReverseCallerViaRecord {
    pub key: String,
    pub sites: Vec<ReverseCallSiteRecord>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct ReverseCallerRow {
    pub hop: usize,
    pub key: String,
    pub input_category: Option<String>,
    pub item_kind: Option<String>,
    pub file: Option<String>,
    pub via: Vec<ReverseCallerViaRecord>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
pub struct ReverseFrontierNodeRecord {
    pub key: String,
    pub unreported_caller_count: usize,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
pub struct ReverseCallersHopLimit {
    pub reached: bool,
    pub frontier: Vec<ReverseFrontierNodeRecord>,
    pub total: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct ReverseCallersDocument {
    pub schema_version: u8,
    pub command: String,
    pub dataset: SearchDatasetSummaryRecord,
    pub entity: String,
    pub hops: usize,
    pub results: Vec<ReverseCallerRow>,
    pub result_count: usize,
    pub boundaries: Vec<GraphNodeBoundaryRecord>,
    pub hop_limit: ReverseCallersHopLimit,
}

pub(crate) fn build_dataset_summary_record(
    row_tables: &GraphQueryRowTables,
) -> SearchDatasetSummaryRecord {
    SearchDatasetSummaryRecord {
        run_generation_digest_value: row_tables.info.run_generation_digest_value.clone(),
        node_row_count_value: row_tables.info.node_row_count_value,
        edge_row_count_value: row_tables.info.edge_row_count_value,
        node_file_digest_sha256: row_tables.info.node_file_digest_sha256.clone(),
        edge_file_digest_sha256: row_tables.info.edge_file_digest_sha256.clone(),
    }
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(crate) struct SearchNameGroupKey {
    pub leaf_name: String,
    pub input_category: Option<String>,
    pub item_kind: Option<String>,
    pub owner_kind: Option<String>,
}

pub(crate) struct SearchResponseBuildInput<'a> {
    pub row_tables: &'a GraphQueryRowTables,
    pub request: &'a EntitySearchRequest,
    pub tokens: Vec<String>,
    pub results: Vec<EntitySearchCandidate>,
    pub total_match_count: usize,
    pub truncated: bool,
    pub unmatched_tokens: Vec<String>,
    pub name_groups: Vec<SearchNameGroupRecord>,
    pub entry_points: Vec<SearchEntryPointRecord>,
    pub entry_point_total: usize,
}

pub(crate) fn build_search_response_document(
    input: SearchResponseBuildInput<'_>,
) -> EntitySearchDocument {
    EntitySearchDocument {
        schema_version: 1,
        command: "code-entities-search-fuzzy".to_owned(),
        dataset: SearchDatasetSummaryRecord {
            run_generation_digest_value: input.row_tables.info.run_generation_digest_value.clone(),
            node_row_count_value: input.row_tables.info.node_row_count_value,
            edge_row_count_value: input.row_tables.info.edge_row_count_value,
            node_file_digest_sha256: input.row_tables.info.node_file_digest_sha256.clone(),
            edge_file_digest_sha256: input.row_tables.info.edge_file_digest_sha256.clone(),
        },
        query: input.request.query_text.clone(),
        tokens: input.tokens,
        limit: input.request.limit_value,
        results: input.results,
        total_match_count: input.total_match_count,
        truncated: input.truncated,
        unmatched_tokens: input.unmatched_tokens,
        name_groups: input.name_groups,
        searched_fields: ["leaf_name", "key_words", "key", "signature"]
            .into_iter()
            .map(str::to_owned)
            .collect(),
        entry_points: input.entry_points,
        entry_point_total: input.entry_point_total,
        ranking_note: "the order is a selection aid, not a fact about the code".to_owned(),
    }
}

pub(crate) fn build_search_candidate_record(
    row_tables: &GraphQueryRowTables,
    node_row: &GraphQueryNodeRecord,
    key_text: &str,
    match_class: u8,
    token_matches: Vec<SearchTokenMatchRecord>,
    macro_call_key_lookup: &HashMap<String, String>,
) -> EntitySearchCandidate {
    let payload =
        serde_json::from_str::<Value>(&node_row.node_payload_json_text).unwrap_or(Value::Null);
    let generated_by_macro_call = payload
        .get("node_generating_call_identity")
        .filter(|identity| !identity.is_null())
        .and_then(|identity| serde_json::to_string(identity).ok())
        .and_then(|identity_text| macro_call_key_lookup.get(&identity_text).cloned());

    EntitySearchCandidate {
        key: key_text.to_owned(),
        match_class,
        token_matches,
        input_category: node_row.node_input_category.clone(),
        item_kind: node_row.node_item_kind_value.clone(),
        owner_kind: node_row.node_owner_kind_value.clone(),
        visibility: node_row.node_effective_visibility_kind.clone(),
        reachable_outside_crate: node_row.node_reachable_outside_crate_flag,
        signature: node_row.node_signature_text.clone(),
        definition: build_search_definition_location(&payload),
        generated_by_macro_call,
        edges_in: build_edge_relation_counts(row_tables, key_text, false),
        edges_out: build_edge_relation_counts(row_tables, key_text, true),
    }
}

pub(crate) fn build_macro_key_lookup(row_tables: &GraphQueryRowTables) -> HashMap<String, String> {
    row_tables
        .nodes
        .iter()
        .filter_map(|node_row| {
            let key_text = node_row.node_qualified_path_text.as_ref()?;
            let payload = serde_json::from_str::<Value>(&node_row.node_payload_json_text).ok()?;
            let target_identity = payload.get("node_target_identity")?;
            if target_identity.is_null() {
                return None;
            }
            let identity_text = serde_json::to_string(target_identity).ok()?;
            Some((identity_text, key_text.clone()))
        })
        .collect()
}

fn build_search_definition_location(payload: &Value) -> Option<SearchDefinitionSourceLocation> {
    let target_identity = payload.get("node_target_identity")?;
    (target_identity.get("kind")?.as_str()? == "Definition").then_some(())?;
    let occurrence_identity = target_identity.get("occurrence_identity")?;
    let file = occurrence_identity
        .get("source_file_path")?
        .as_str()?
        .to_owned();
    let byte_range = occurrence_identity.get("byte_range")?.as_array()?;
    let byte_start = byte_range.first()?.as_i64()?;
    let byte_end = byte_range.get(1)?.as_i64()?;
    let text_kind = if file.starts_with(".parseltongue/macro-source/") {
        "macro_expansion"
    } else {
        "source"
    };

    Some(SearchDefinitionSourceLocation {
        file,
        byte_start,
        byte_end,
        text_kind: text_kind.to_owned(),
        origin: None,
    })
}

fn build_edge_relation_counts(
    row_tables: &GraphQueryRowTables,
    key_text: &str,
    outgoing: bool,
) -> BTreeMap<String, usize> {
    row_tables
        .edges
        .iter()
        .filter(|edge_row| {
            if outgoing {
                edge_row.source_key == key_text
            } else {
                edge_row.target_key.as_deref() == Some(key_text)
            }
        })
        .fold(BTreeMap::new(), |mut edge_counts, edge_row| {
            *edge_counts
                .entry(edge_row.edge_relation_kind.clone())
                .or_insert(0) += 1;
            edge_counts
        })
}

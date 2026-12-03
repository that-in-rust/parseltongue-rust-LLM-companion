use crate::entity_search_ranking_rules::{build_query_token_list, rank_entity_search_matches};
use crate::graph_gap_reason_rules::{collect_node_boundary_record, collect_target_gap_kinds};
use crate::query_request_argument_parser::{
    EntitySearchRequest, ForwardCalleesRequest, ReverseCallersRequest,
};
use crate::query_response_document_builder::{
    EntityLookupErrorDetail, EntityLookupErrorDocument, ForwardCalleeRow, ForwardCalleesDocument,
    ReverseCallSiteRecord, ReverseCallerRow, ReverseCallerViaRecord, ReverseCallersDocument,
    ReverseCallersHopLimit, ReverseFrontierNodeRecord, build_dataset_summary_record,
};
use crate::site_location_record_builder::build_edge_site_location;
use parseltongue_core_row_types::{
    GraphQueryEdgeRecord, GraphQueryNodeRecord, GraphQueryRowTables,
};
use serde_json::Value;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap};

const FORWARD_CALLEES_COMMAND_NAME: &str = "forward-callees-query-graph";
const REVERSE_CALLERS_COMMAND_NAME: &str = "reverse-callers-query-graph";

#[derive(Clone, Debug, PartialEq)]
pub enum ForwardCalleesOutcome {
    Found(ForwardCalleesDocument),
    LookupError(EntityLookupErrorDocument),
}

#[derive(Clone, Debug, PartialEq)]
pub enum ReverseCallersOutcome {
    Found(ReverseCallersDocument),
    LookupError(EntityLookupErrorDocument),
}

pub fn build_reverse_callers_outcome(
    row_tables: &GraphQueryRowTables,
    request: &ReverseCallersRequest,
) -> ReverseCallersOutcome {
    let matching_nodes = row_tables
        .nodes
        .iter()
        .filter(|node_row| {
            node_row.node_qualified_path_text.as_deref() == Some(request.entity_key.as_str())
        })
        .collect::<Vec<_>>();

    match matching_nodes.as_slice() {
        [] => ReverseCallersOutcome::LookupError(build_lookup_error_document_for_command(
            row_tables,
            &request.dataset_file_path,
            &request.entity_key,
            REVERSE_CALLERS_COMMAND_NAME,
            "entity_not_found",
        )),
        [entity_node] => ReverseCallersOutcome::Found(build_reverse_callers_document(
            row_tables,
            request,
            entity_node,
        )),
        _ => ReverseCallersOutcome::LookupError(build_lookup_error_document_for_command(
            row_tables,
            &request.dataset_file_path,
            &request.entity_key,
            REVERSE_CALLERS_COMMAND_NAME,
            "entity_ambiguous",
        )),
    }
}

fn build_lookup_error_document_for_command(
    row_tables: &GraphQueryRowTables,
    dataset_file_path: &std::path::Path,
    entity_key: &str,
    command_name: &str,
    error_kind: &str,
) -> EntityLookupErrorDocument {
    let candidates = if build_query_token_list(entity_key).is_empty() {
        Vec::new()
    } else {
        let search_request = EntitySearchRequest {
            dataset_file_path: dataset_file_path.to_path_buf(),
            query_text: entity_key.to_owned(),
            limit_value: 10,
        };
        rank_entity_search_matches(row_tables, &search_request).results
    };
    EntityLookupErrorDocument {
        schema_version: 1,
        command: command_name.to_owned(),
        dataset: build_dataset_summary_record(row_tables),
        error: EntityLookupErrorDetail {
            kind: error_kind.to_owned(),
            operand: entity_key.to_owned(),
        },
        candidates,
    }
}

fn build_reverse_callers_document(
    row_tables: &GraphQueryRowTables,
    request: &ReverseCallersRequest,
    entity_node: &GraphQueryNodeRecord,
) -> ReverseCallersDocument {
    let node_by_key = index_nodes_by_qualified_path(row_tables);
    let incoming_calls_by_target = index_incoming_calls_by_target(row_tables);

    let mut visited_hops = HashMap::<&str, usize>::from([(request.entity_key.as_str(), 0)]);
    let mut current_layer = vec![request.entity_key.as_str()];
    let mut results = Vec::new();

    for hop in 1..=request.hops_value {
        let next_layer_edges =
            collect_next_reverse_layer(&current_layer, &visited_hops, &incoming_calls_by_target);
        if next_layer_edges.is_empty() {
            break;
        }
        let mut next_keys = Vec::with_capacity(next_layer_edges.len());
        for (caller_key, via_map) in next_layer_edges {
            visited_hops.insert(caller_key, hop);
            next_keys.push(caller_key);
            results.push(build_reverse_caller_row(
                hop,
                caller_key,
                via_map,
                &node_by_key,
            ));
        }
        current_layer = next_keys;
    }

    let boundaries = collect_walk_boundaries(row_tables, entity_node, &results, &node_by_key);
    let hop_limit =
        build_reverse_hop_limit(request.hops_value, &visited_hops, &incoming_calls_by_target);
    let result_count = results.len();

    ReverseCallersDocument {
        schema_version: 1,
        command: REVERSE_CALLERS_COMMAND_NAME.to_owned(),
        dataset: build_dataset_summary_record(row_tables),
        entity: request.entity_key.clone(),
        hops: request.hops_value,
        results,
        result_count,
        boundaries,
        hop_limit,
    }
}

fn index_nodes_by_qualified_path(
    row_tables: &GraphQueryRowTables,
) -> HashMap<&str, &GraphQueryNodeRecord> {
    row_tables
        .nodes
        .iter()
        .filter_map(|node_row| {
            let key = node_row.node_qualified_path_text.as_deref()?;
            Some((key, node_row))
        })
        .collect()
}

fn index_incoming_calls_by_target(
    row_tables: &GraphQueryRowTables,
) -> HashMap<&str, Vec<&GraphQueryEdgeRecord>> {
    row_tables
        .edges
        .iter()
        .filter(|edge| edge.edge_relation_kind == "Calls")
        .fold(HashMap::new(), |mut index, edge| {
            if let Some(target_key) = edge.target_key.as_deref() {
                index.entry(target_key).or_default().push(edge);
            }
            index
        })
}

fn collect_next_reverse_layer<'a>(
    current_layer: &[&'a str],
    visited_hops: &HashMap<&'a str, usize>,
    incoming_calls_by_target: &HashMap<&'a str, Vec<&'a GraphQueryEdgeRecord>>,
) -> BTreeMap<&'a str, BTreeMap<&'a str, Vec<&'a GraphQueryEdgeRecord>>> {
    let mut next_layer =
        BTreeMap::<&'a str, BTreeMap<&'a str, Vec<&'a GraphQueryEdgeRecord>>>::new();
    for &target_key in current_layer {
        if let Some(edges) = incoming_calls_by_target.get(target_key) {
            for &edge in edges {
                let caller_key = edge.source_key.as_str();
                if !visited_hops.contains_key(caller_key) {
                    next_layer
                        .entry(caller_key)
                        .or_default()
                        .entry(target_key)
                        .or_default()
                        .push(edge);
                }
            }
        }
    }
    next_layer
}

fn build_reverse_caller_row(
    hop: usize,
    caller_key: &str,
    via_map: BTreeMap<&str, Vec<&GraphQueryEdgeRecord>>,
    node_by_key: &HashMap<&str, &GraphQueryNodeRecord>,
) -> ReverseCallerRow {
    let caller_node = node_by_key.get(caller_key).copied();
    let via = via_map
        .into_iter()
        .map(|(via_key, edges)| {
            let mut sites = edges
                .into_iter()
                .map(build_reverse_call_site_record)
                .collect::<Vec<_>>();
            sites.sort_by(compare_reverse_call_site_records);
            ReverseCallerViaRecord {
                key: via_key.to_owned(),
                sites,
            }
        })
        .collect();

    ReverseCallerRow {
        hop,
        key: caller_key.to_owned(),
        input_category: caller_node.and_then(|node| node.node_input_category.clone()),
        item_kind: caller_node.and_then(|node| node.node_item_kind_value.clone()),
        file: caller_node.and_then(|node| node.node_source_relative_path.clone()),
        via,
    }
}

fn build_reverse_call_site_record(edge_row: &GraphQueryEdgeRecord) -> ReverseCallSiteRecord {
    let dispatch_metadata = edge_row
        .edge_dispatch_metadata_text
        .as_deref()
        .and_then(|text| serde_json::from_str::<Value>(text).ok());
    ReverseCallSiteRecord {
        resolution_kind: edge_row.edge_resolution_kind_value.clone(),
        site: build_edge_site_location(edge_row, dispatch_metadata.as_ref()),
        call_source_text: dispatch_metadata
            .as_ref()
            .and_then(|value| value.get("call_source_text"))
            .and_then(Value::as_str)
            .map(str::to_owned),
        dispatch_kind: dispatch_metadata
            .as_ref()
            .and_then(|value| value.get("dispatch_kind"))
            .and_then(Value::as_str)
            .map(str::to_owned),
    }
}

fn compare_reverse_call_site_records(
    left: &ReverseCallSiteRecord,
    right: &ReverseCallSiteRecord,
) -> Ordering {
    compare_option_some_first(
        left.site.as_ref().map(|site| site.file.as_str()),
        right.site.as_ref().map(|site| site.file.as_str()),
    )
    .then_with(|| {
        compare_option_some_first(
            left.site.as_ref().map(|site| site.byte_start),
            right.site.as_ref().map(|site| site.byte_start),
        )
    })
    .then_with(|| {
        compare_option_some_first(
            left.site.as_ref().map(|site| site.byte_end),
            right.site.as_ref().map(|site| site.byte_end),
        )
    })
    .then_with(|| left.resolution_kind.cmp(&right.resolution_kind))
    .then_with(|| {
        compare_option_some_first(
            left.call_source_text.as_deref(),
            right.call_source_text.as_deref(),
        )
    })
}

fn collect_walk_boundaries(
    row_tables: &GraphQueryRowTables,
    entity_node: &GraphQueryNodeRecord,
    results: &[ReverseCallerRow],
    node_by_key: &HashMap<&str, &GraphQueryNodeRecord>,
) -> Vec<crate::graph_gap_reason_rules::GraphNodeBoundaryRecord> {
    std::iter::once(entity_node)
        .chain(
            results
                .iter()
                .filter_map(|row| node_by_key.get(row.key.as_str()).copied()),
        )
        .filter_map(|node| collect_node_boundary_record(row_tables, node))
        .collect()
}

fn build_reverse_hop_limit(
    max_hops: usize,
    visited_hops: &HashMap<&str, usize>,
    incoming_calls_by_target: &HashMap<&str, Vec<&GraphQueryEdgeRecord>>,
) -> ReverseCallersHopLimit {
    let mut frontier = visited_hops
        .iter()
        .filter(|&(_, &hop)| hop == max_hops)
        .filter_map(|(&node_key, _)| {
            let unreported_callers = incoming_calls_by_target
                .get(node_key)?
                .iter()
                .map(|edge| edge.source_key.as_str())
                .filter(|caller_key| !visited_hops.contains_key(caller_key))
                .collect::<BTreeSet<_>>();
            (!unreported_callers.is_empty()).then(|| ReverseFrontierNodeRecord {
                key: node_key.to_owned(),
                unreported_caller_count: unreported_callers.len(),
            })
        })
        .collect::<Vec<_>>();
    frontier.sort_by(|left, right| left.key.cmp(&right.key));
    let total = frontier
        .iter()
        .map(|entry| entry.unreported_caller_count)
        .sum();
    ReverseCallersHopLimit {
        reached: !frontier.is_empty(),
        frontier,
        total,
    }
}

pub fn build_forward_callees_outcome(
    row_tables: &GraphQueryRowTables,
    request: &ForwardCalleesRequest,
) -> ForwardCalleesOutcome {
    let matching_nodes = row_tables
        .nodes
        .iter()
        .filter(|node_row| {
            node_row.node_qualified_path_text.as_deref() == Some(request.entity_key.as_str())
        })
        .collect::<Vec<_>>();

    match matching_nodes.as_slice() {
        [] => ForwardCalleesOutcome::LookupError(build_entity_lookup_error_document(
            row_tables,
            request,
            "entity_not_found",
        )),
        [entity_node] => ForwardCalleesOutcome::Found(build_forward_callees_document(
            row_tables,
            request,
            entity_node,
        )),
        _ => ForwardCalleesOutcome::LookupError(build_entity_lookup_error_document(
            row_tables,
            request,
            "entity_ambiguous",
        )),
    }
}

fn build_entity_lookup_error_document(
    row_tables: &GraphQueryRowTables,
    request: &ForwardCalleesRequest,
    error_kind: &str,
) -> EntityLookupErrorDocument {
    let candidates = if build_query_token_list(&request.entity_key).is_empty() {
        Vec::new()
    } else {
        let search_request = EntitySearchRequest {
            dataset_file_path: request.dataset_file_path.clone(),
            query_text: request.entity_key.clone(),
            limit_value: 10,
        };
        rank_entity_search_matches(row_tables, &search_request).results
    };
    EntityLookupErrorDocument {
        schema_version: 1,
        command: FORWARD_CALLEES_COMMAND_NAME.to_owned(),
        dataset: build_dataset_summary_record(row_tables),
        error: EntityLookupErrorDetail {
            kind: error_kind.to_owned(),
            operand: request.entity_key.clone(),
        },
        candidates,
    }
}

fn build_forward_callees_document(
    row_tables: &GraphQueryRowTables,
    request: &ForwardCalleesRequest,
    entity_node: &GraphQueryNodeRecord,
) -> ForwardCalleesDocument {
    let node_by_key = row_tables
        .nodes
        .iter()
        .filter_map(|node_row| {
            let key = node_row.node_qualified_path_text.as_deref()?;
            Some((key, node_row))
        })
        .collect::<HashMap<_, _>>();
    let outgoing_calls_by_key = row_tables
        .edges
        .iter()
        .filter(|edge| edge.edge_relation_kind == "Calls")
        .fold(HashMap::<&str, usize>::new(), |mut counts, edge| {
            *counts.entry(edge.source_key.as_str()).or_insert(0) += 1;
            counts
        });

    let mut results = row_tables
        .edges
        .iter()
        .filter(|edge| edge.edge_relation_kind == "Calls" && edge.source_key == request.entity_key)
        .map(|edge| build_forward_callee_row(edge, &node_by_key, &outgoing_calls_by_key))
        .collect::<Vec<_>>();
    results.sort_by(compare_forward_callee_rows);

    let result_count = results.len();
    let boundaries = collect_node_boundary_record(row_tables, entity_node)
        .into_iter()
        .collect();

    ForwardCalleesDocument {
        schema_version: 1,
        command: FORWARD_CALLEES_COMMAND_NAME.to_owned(),
        dataset: build_dataset_summary_record(row_tables),
        entity: request.entity_key.clone(),
        results,
        result_count,
        boundaries,
    }
}

fn build_forward_callee_row(
    edge_row: &GraphQueryEdgeRecord,
    node_by_key: &HashMap<&str, &GraphQueryNodeRecord>,
    outgoing_calls_by_key: &HashMap<&str, usize>,
) -> ForwardCalleeRow {
    let dispatch_metadata = edge_row
        .edge_dispatch_metadata_text
        .as_deref()
        .and_then(|text| serde_json::from_str::<Value>(text).ok());
    let target_node = edge_row
        .target_key
        .as_deref()
        .and_then(|key| node_by_key.get(key).copied());
    let target_input_category = target_node.and_then(|node| node.node_input_category.clone());
    let target_item_kind = target_node.and_then(|node| node.node_item_kind_value.clone());
    let is_local_item = target_input_category.as_deref() == Some("LocalItem");
    let is_external_target = matches!(
        target_input_category.as_deref(),
        Some("ExternalDefinition" | "Builtin")
    );

    let (target_out_count, target_out_unknown) = match (&edge_row.target_key, is_local_item) {
        (Some(target_key), true) => (
            Some(
                outgoing_calls_by_key
                    .get(target_key.as_str())
                    .copied()
                    .unwrap_or(0),
            ),
            None,
        ),
        (Some(_), false) => (None, Some("external_not_in_graph".to_owned())),
        (None, _) => (None, None),
    };

    let (external_crate, proof_kind, assumptions, definition_path_claimed) = if is_external_target {
        extract_external_target_metadata(target_node, dispatch_metadata.as_ref())
    } else {
        (None, None, None, None)
    };

    ForwardCalleeRow {
        resolution_kind: edge_row.edge_resolution_kind_value.clone(),
        target_key: edge_row.target_key.clone(),
        unresolved_reason: edge_row.edge_unresolved_reason_value.clone(),
        target_input_category,
        target_item_kind,
        site: build_edge_site_location(edge_row, dispatch_metadata.as_ref()),
        call_source_text: dispatch_metadata
            .as_ref()
            .and_then(|value| value.get("call_source_text"))
            .and_then(Value::as_str)
            .map(str::to_owned),
        dispatch_kind: dispatch_metadata
            .as_ref()
            .and_then(|value| value.get("dispatch_kind"))
            .and_then(Value::as_str)
            .map(str::to_owned),
        target_out_count,
        target_out_unknown,
        external_crate,
        proof_kind,
        assumptions,
        definition_path_claimed,
        target_gaps: target_node
            .map(collect_target_gap_kinds)
            .unwrap_or_default(),
    }
}

fn extract_external_target_metadata(
    target_node: Option<&GraphQueryNodeRecord>,
    dispatch_metadata: Option<&Value>,
) -> (
    Option<String>,
    Option<String>,
    Option<Vec<String>>,
    Option<bool>,
) {
    let external_crate = target_node
        .and_then(|node| serde_json::from_str::<Value>(&node.node_payload_json_text).ok())
        .and_then(|payload| {
            payload
                .get("node_target_identity")
                .and_then(|identity| identity.get("external_crate_name"))
                .and_then(Value::as_str)
                .map(str::to_owned)
        });
    let proof_record =
        dispatch_metadata.and_then(|value| value.get("external_target_proof_record"));
    let proof_kind = proof_record
        .and_then(|record| record.get("external_site_proof_kind"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    let definition_path_claimed = proof_record
        .and_then(|record| record.get("external_definition_path_claimed_flag"))
        .and_then(Value::as_bool);
    let assumptions = dispatch_metadata
        .and_then(|value| value.get("core_member_lookup_evidence"))
        .and_then(|evidence| evidence.get("lookup_assumption_values"))
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    (
        external_crate,
        proof_kind,
        Some(assumptions),
        definition_path_claimed,
    )
}

fn compare_forward_callee_rows(left: &ForwardCalleeRow, right: &ForwardCalleeRow) -> Ordering {
    compare_option_some_first(
        left.site.as_ref().map(|site| site.file.as_str()),
        right.site.as_ref().map(|site| site.file.as_str()),
    )
    .then_with(|| {
        compare_option_some_first(
            left.site.as_ref().map(|site| site.byte_start),
            right.site.as_ref().map(|site| site.byte_start),
        )
    })
    .then_with(|| {
        compare_option_some_first(left.target_key.as_deref(), right.target_key.as_deref())
    })
    .then_with(|| {
        compare_option_some_first(
            left.site.as_ref().map(|site| site.byte_end),
            right.site.as_ref().map(|site| site.byte_end),
        )
    })
    .then_with(|| left.resolution_kind.cmp(&right.resolution_kind))
    .then_with(|| {
        compare_option_some_first(
            left.unresolved_reason.as_deref(),
            right.unresolved_reason.as_deref(),
        )
    })
    .then_with(|| {
        compare_option_some_first(
            left.call_source_text.as_deref(),
            right.call_source_text.as_deref(),
        )
    })
}

fn compare_option_some_first<T: Ord>(left: Option<T>, right: Option<T>) -> Ordering {
    match (left, right) {
        (Some(left_value), Some(right_value)) => left_value.cmp(&right_value),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::{ForwardCalleesOutcome, build_forward_callees_outcome};
    use crate::query_request_argument_parser::ForwardCalleesRequest;
    use parseltongue_core_row_types::{
        GraphQueryDatasetInfo, GraphQueryEdgeRecord, GraphQueryNodeRecord, GraphQueryRowTables,
    };
    use std::path::PathBuf;

    fn make_node(identity: &str, key: &str) -> GraphQueryNodeRecord {
        GraphQueryNodeRecord {
            node_identity_key_text: identity.to_owned(),
            node_qualified_path_text: Some(key.to_owned()),
            node_input_category: Some("LocalItem".to_owned()),
            node_item_kind_value: Some("Function".to_owned()),
            node_owner_kind_value: Some("CrateRoot".to_owned()),
            node_source_relative_path: Some("src/lib.rs".to_owned()),
            node_function_body_ancestry_flag: Some(false),
            node_effective_visibility_kind: Some("Public".to_owned()),
            node_reachable_outside_crate_flag: Some(false),
            node_signature_text: None,
            node_payload_json_text: "{}".to_owned(),
        }
    }

    fn make_tables(
        nodes: Vec<GraphQueryNodeRecord>,
        edges: Vec<GraphQueryEdgeRecord>,
    ) -> GraphQueryRowTables {
        GraphQueryRowTables {
            info: GraphQueryDatasetInfo {
                run_generation_digest_value: "d".to_owned(),
                node_row_count_value: nodes.len() as i64,
                edge_row_count_value: edges.len() as i64,
                node_file_digest_sha256: "n".to_owned(),
                edge_file_digest_sha256: "e".to_owned(),
            },
            nodes,
            edges,
        }
    }

    /// REQ-RUST-202.0: duplicate qualified path produces exit-3 entity_ambiguous with candidates.
    #[test]
    fn test_callees_ambiguous_entity_exit_three() {
        let tables = make_tables(
            vec![make_node("id-1", "c::dup"), make_node("id-2", "c::dup")],
            vec![],
        );
        let request = ForwardCalleesRequest {
            dataset_file_path: PathBuf::from("unused.duckdb"),
            entity_key: "c::dup".to_owned(),
        };
        match build_forward_callees_outcome(&tables, &request) {
            ForwardCalleesOutcome::LookupError(error_doc) => {
                assert_eq!(error_doc.error.kind, "entity_ambiguous");
                assert_eq!(error_doc.error.operand, "c::dup");
                assert_eq!(error_doc.candidates.len(), 2);
            }
            other => panic!("expected LookupError, got {other:?}"),
        }
    }

    /// REQ-RUST-203.0: edge without target emits a row with target_key null and unresolved_reason.
    #[test]
    fn test_callees_unresolved_edge_preserved() {
        let tables = make_tables(
            vec![make_node("id-1", "c::caller")],
            vec![GraphQueryEdgeRecord {
                edge_relation_kind: "Calls".to_owned(),
                source_key: "c::caller".to_owned(),
                target_key: None,
                edge_resolution_kind_value: "Unresolved".to_owned(),
                edge_unresolved_reason_value: Some("dynamic_dispatch".to_owned()),
                site_source_file_path: Some("src/lib.rs".to_owned()),
                site_byte_start_value: Some(10),
                site_byte_end_value: Some(20),
                edge_dispatch_metadata_text: None,
            }],
        );
        let request = ForwardCalleesRequest {
            dataset_file_path: PathBuf::from("unused.duckdb"),
            entity_key: "c::caller".to_owned(),
        };
        match build_forward_callees_outcome(&tables, &request) {
            ForwardCalleesOutcome::Found(doc) => {
                assert_eq!(doc.result_count, 1);
                assert_eq!(doc.results[0].target_key, None);
                assert_eq!(
                    doc.results[0].unresolved_reason.as_deref(),
                    Some("dynamic_dispatch")
                );
                assert_eq!(doc.results[0].target_out_count, None);
                assert_eq!(doc.results[0].target_out_unknown, None);
            }
            other => panic!("expected Found, got {other:?}"),
        }
    }

    /// REQ-RUST-303.0 (V-23): call cycles and self-loops terminate and report each caller once at lowest hop.
    #[test]
    fn test_callers_cycle_terminates_lowest_hop() {
        use super::{ReverseCallersOutcome, build_reverse_callers_outcome};
        use crate::query_request_argument_parser::ReverseCallersRequest;

        let make_call = |src: &str, tgt: &str, start: i64| GraphQueryEdgeRecord {
            edge_relation_kind: "Calls".to_owned(),
            source_key: src.to_owned(),
            target_key: Some(tgt.to_owned()),
            edge_resolution_kind_value: "Extracted".to_owned(),
            edge_unresolved_reason_value: None,
            site_source_file_path: Some("src/lib.rs".to_owned()),
            site_byte_start_value: Some(start),
            site_byte_end_value: Some(start + 5),
            edge_dispatch_metadata_text: None,
        };
        // Cycle: a -> b -> c -> a, plus self-loop a -> a
        let tables = make_tables(
            vec![
                make_node("id-a", "c::a"),
                make_node("id-b", "c::b"),
                make_node("id-c", "c::c"),
            ],
            vec![
                make_call("c::a", "c::a", 1),
                make_call("c::b", "c::a", 10),
                make_call("c::c", "c::b", 20),
                make_call("c::a", "c::c", 30),
            ],
        );
        let request = ReverseCallersRequest {
            dataset_file_path: PathBuf::from("unused.duckdb"),
            entity_key: "c::a".to_owned(),
            hops_value: 5,
        };
        match build_reverse_callers_outcome(&tables, &request) {
            ReverseCallersOutcome::Found(doc) => {
                assert_eq!(doc.result_count, 2);
                assert_eq!(doc.results[0].hop, 1);
                assert_eq!(doc.results[0].key, "c::b");
                assert_eq!(doc.results[1].hop, 2);
                assert_eq!(doc.results[1].key, "c::c");
                assert!(!doc.hop_limit.reached);
                assert_eq!(doc.hop_limit.total, 0);
            }
            other => panic!("expected Found, got {other:?}"),
        }
    }
}

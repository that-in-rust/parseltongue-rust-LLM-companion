use crate::entity_search_ranking_rules::leaf_name_from_key;
use parseltongue_core_row_types::{GraphQueryNodeRecord, GraphQueryRowTables};
use serde::Serialize;
use std::collections::BTreeMap;

const SUGGESTED_SEARCH_NOTE_TEXT: &str = "name search, not a graph fact";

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

pub(crate) fn collect_target_gap_kinds(target_node: &GraphQueryNodeRecord) -> Vec<String> {
    if is_trait_associated_function(target_node) {
        vec!["trait_method_impls_not_recorded".to_owned()]
    } else {
        Vec::new()
    }
}

pub(crate) fn collect_node_boundary_record(
    row_tables: &GraphQueryRowTables,
    node_row: &GraphQueryNodeRecord,
) -> Option<GraphNodeBoundaryRecord> {
    let key = node_row.node_qualified_path_text.as_deref()?;
    let (inbound_calls_count, other_inbound_counts) = collect_inbound_edge_summary(row_tables, key);

    let mut gaps = [
        build_public_entry_point_gap(node_row),
        build_trait_impl_member_gap(row_tables, node_row, key),
        build_trait_method_impls_gap(row_tables, node_row, key),
        build_not_reached_by_calls_gap(inbound_calls_count, &other_inbound_counts),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>();

    if inbound_calls_count == 0 && other_inbound_counts.is_empty() && gaps.is_empty() {
        gaps.push(GraphGapDetailRecord {
            kind: "no_recorded_callers".to_owned(),
            ..GraphGapDetailRecord::default()
        });
    }

    if gaps.is_empty() {
        return None;
    }
    gaps.sort_by(|left, right| left.kind.cmp(&right.kind));
    Some(GraphNodeBoundaryRecord {
        key: key.to_owned(),
        gaps,
    })
}

fn build_public_entry_point_gap(node_row: &GraphQueryNodeRecord) -> Option<GraphGapDetailRecord> {
    (node_row.node_reachable_outside_crate_flag == Some(true)).then(|| GraphGapDetailRecord {
        kind: "public_entry_point".to_owned(),
        ..GraphGapDetailRecord::default()
    })
}

fn build_trait_impl_member_gap(
    row_tables: &GraphQueryRowTables,
    node_row: &GraphQueryNodeRecord,
    key: &str,
) -> Option<GraphGapDetailRecord> {
    if node_row.node_item_kind_value.as_deref() != Some("AssociatedFunction") {
        return None;
    }
    let (prefix, trait_path, method_name) = parse_trait_impl_member_key(key)?;
    let candidate_trait_method_key = format!("{prefix}{trait_path}::{method_name}");
    let trait_method_key = row_tables
        .nodes
        .iter()
        .filter_map(|node| node.node_qualified_path_text.as_deref())
        .find(|node_key| *node_key == candidate_trait_method_key)
        .map(str::to_owned);
    let trait_leaf = leaf_name_from_key(trait_path);
    Some(GraphGapDetailRecord {
        kind: "trait_impl_member_dispatch_not_recorded".to_owned(),
        trait_method_key,
        suggested_search: Some(format!("{trait_leaf} {method_name}")),
        suggested_search_note: Some(SUGGESTED_SEARCH_NOTE_TEXT.to_owned()),
        derived_from_key: Some(true),
        ..GraphGapDetailRecord::default()
    })
}

fn build_trait_method_impls_gap(
    row_tables: &GraphQueryRowTables,
    node_row: &GraphQueryNodeRecord,
    key: &str,
) -> Option<GraphGapDetailRecord> {
    if !is_trait_associated_function(node_row) {
        return None;
    }
    let trait_key = parent_key_before_last_separator(key);
    let implements_count = trait_key
        .map(|parent_key| {
            row_tables
                .edges
                .iter()
                .filter(|edge| {
                    edge.edge_relation_kind == "Implements"
                        && edge.target_key.as_deref() == Some(parent_key)
                })
                .count()
        })
        .unwrap_or(0);
    let trait_leaf = trait_key.map(leaf_name_from_key).unwrap_or_default();
    let method_leaf = leaf_name_from_key(key);
    Some(GraphGapDetailRecord {
        kind: "trait_method_impls_not_recorded".to_owned(),
        implements_count: Some(implements_count),
        suggested_search: Some(format!("{trait_leaf} {method_leaf}").trim().to_owned()),
        suggested_search_note: Some(SUGGESTED_SEARCH_NOTE_TEXT.to_owned()),
        ..GraphGapDetailRecord::default()
    })
}

fn build_not_reached_by_calls_gap(
    inbound_calls_count: usize,
    other_inbound_counts: &BTreeMap<String, usize>,
) -> Option<GraphGapDetailRecord> {
    (inbound_calls_count == 0 && !other_inbound_counts.is_empty()).then(|| GraphGapDetailRecord {
        kind: "not_reached_by_calls".to_owned(),
        other_inbound_counts: Some(other_inbound_counts.clone()),
        ..GraphGapDetailRecord::default()
    })
}

fn is_trait_associated_function(node_row: &GraphQueryNodeRecord) -> bool {
    node_row.node_item_kind_value.as_deref() == Some("AssociatedFunction")
        && node_row.node_owner_kind_value.as_deref() == Some("Trait")
}

fn collect_inbound_edge_summary(
    row_tables: &GraphQueryRowTables,
    key: &str,
) -> (usize, BTreeMap<String, usize>) {
    row_tables
        .edges
        .iter()
        .filter(|edge| edge.target_key.as_deref() == Some(key))
        .fold(
            (0_usize, BTreeMap::new()),
            |(calls_count, mut other_counts), edge| match edge.edge_relation_kind.as_str() {
                "Calls" => (calls_count + 1, other_counts),
                "Contains" => (calls_count, other_counts),
                other_kind => {
                    *other_counts.entry(other_kind.to_owned()).or_insert(0) += 1;
                    (calls_count, other_counts)
                }
            },
        )
}

fn parent_key_before_last_separator(key_text: &str) -> Option<&str> {
    let key_bytes = key_text.as_bytes();
    let mut bracket_depth = 0_usize;
    let mut last_separator_start = None;
    let mut byte_index = 0;

    while byte_index < key_bytes.len() {
        match key_bytes[byte_index] {
            b'<' | b'(' | b'[' | b'{' => bracket_depth += 1,
            b'>' if byte_index > 0 && key_bytes[byte_index - 1] == b'-' => {}
            b'>' | b')' | b']' | b'}' => bracket_depth = bracket_depth.saturating_sub(1),
            b':' if key_bytes.get(byte_index + 1) == Some(&b':') && bracket_depth == 0 => {
                last_separator_start = Some(byte_index);
                byte_index += 1;
            }
            _ => {}
        }
        byte_index += 1;
    }
    last_separator_start.map(|index| &key_text[..index])
}

fn parse_trait_impl_member_key(key_text: &str) -> Option<(&str, &str, &str)> {
    let parent_text = parent_key_before_last_separator(key_text)?;
    let method_name = &key_text[parent_text.len() + 2..];
    let angle_end = parent_text
        .ends_with('>')
        .then_some(parent_text.len() - 1)?;
    let angle_start = parent_text[..angle_end].rfind('<')?;
    let inside = &parent_text[angle_start + 1..angle_end];
    let (_, trait_path) = inside.split_once(" as ")?;
    let prefix = &parent_text[..angle_start];
    Some((prefix, trait_path.trim(), method_name))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::{collect_node_boundary_record, collect_target_gap_kinds};
    use parseltongue_core_row_types::{
        GraphQueryDatasetInfo, GraphQueryEdgeRecord, GraphQueryNodeRecord, GraphQueryRowTables,
    };

    fn make_node(
        key: &str,
        item_kind: &str,
        owner_kind: &str,
        reachable: Option<bool>,
    ) -> GraphQueryNodeRecord {
        GraphQueryNodeRecord {
            node_identity_key_text: key.to_owned(),
            node_qualified_path_text: Some(key.to_owned()),
            node_input_category: Some("LocalItem".to_owned()),
            node_item_kind_value: Some(item_kind.to_owned()),
            node_owner_kind_value: Some(owner_kind.to_owned()),
            node_source_relative_path: Some("src/lib.rs".to_owned()),
            node_function_body_ancestry_flag: Some(false),
            node_effective_visibility_kind: Some("Public".to_owned()),
            node_reachable_outside_crate_flag: reachable,
            node_signature_text: None,
            node_payload_json_text: "{}".to_owned(),
        }
    }

    fn make_edge(kind: &str, source: &str, target: &str) -> GraphQueryEdgeRecord {
        GraphQueryEdgeRecord {
            edge_relation_kind: kind.to_owned(),
            source_key: source.to_owned(),
            target_key: Some(target.to_owned()),
            edge_resolution_kind_value: "Extracted".to_owned(),
            edge_unresolved_reason_value: None,
            site_source_file_path: Some("src/lib.rs".to_owned()),
            site_byte_start_value: Some(1),
            site_byte_end_value: Some(2),
            edge_dispatch_metadata_text: None,
        }
    }

    /// REQ-RUST-206.0: pins all five gap rules and sorted gap order on in-memory rows.
    #[test]
    fn test_graph_gap_rules_all_five_cases() {
        let trait_node = make_node("c::src/lib.rs::Sealed", "Trait", "Module", Some(false));
        let trait_method = make_node(
            "c::src/lib.rs::Sealed::write",
            "AssociatedFunction",
            "Trait",
            Some(false),
        );
        let impl_method = make_node(
            "c::src/lib.rs::<i8 as Sealed>::write",
            "AssociatedFunction",
            "Impl",
            Some(false),
        );
        let pub_fn = make_node(
            "c::src/lib.rs::Buffer::format",
            "AssociatedFunction",
            "Impl",
            Some(true),
        );
        let static_item = make_node("c::src/lib.rs::TABLE", "Static", "CrateRoot", Some(false));
        let dead_fn = make_node(
            "c::src/lib.rs::unused",
            "Function",
            "CrateRoot",
            Some(false),
        );

        let tables = GraphQueryRowTables {
            info: GraphQueryDatasetInfo {
                run_generation_digest_value: "d".to_owned(),
                node_row_count_value: 6,
                edge_row_count_value: 4,
                node_file_digest_sha256: "n".to_owned(),
                edge_file_digest_sha256: "e".to_owned(),
            },
            nodes: vec![
                trait_node,
                trait_method.clone(),
                impl_method.clone(),
                pub_fn.clone(),
                static_item.clone(),
                dead_fn.clone(),
            ],
            edges: vec![
                make_edge("Implements", "i8", "c::src/lib.rs::Sealed"),
                make_edge("Implements", "u8", "c::src/lib.rs::Sealed"),
                make_edge(
                    "Calls",
                    "c::src/lib.rs::Buffer::format",
                    "c::src/lib.rs::Sealed::write",
                ),
                make_edge(
                    "Reads",
                    "c::src/lib.rs::Buffer::format",
                    "c::src/lib.rs::TABLE",
                ),
                make_edge("Contains", "c::src/lib.rs", "c::src/lib.rs::unused"),
            ],
        };

        assert_eq!(
            collect_target_gap_kinds(&trait_method),
            vec!["trait_method_impls_not_recorded".to_owned()]
        );
        assert!(collect_target_gap_kinds(&pub_fn).is_empty());

        let trait_boundary = collect_node_boundary_record(&tables, &trait_method).unwrap();
        assert_eq!(trait_boundary.gaps.len(), 1);
        assert_eq!(
            trait_boundary.gaps[0].kind,
            "trait_method_impls_not_recorded"
        );
        assert_eq!(trait_boundary.gaps[0].implements_count, Some(2));
        assert_eq!(
            trait_boundary.gaps[0].suggested_search.as_deref(),
            Some("Sealed write")
        );

        let impl_boundary = collect_node_boundary_record(&tables, &impl_method).unwrap();
        assert_eq!(
            impl_boundary
                .gaps
                .iter()
                .map(|g| g.kind.as_str())
                .collect::<Vec<_>>(),
            vec!["trait_impl_member_dispatch_not_recorded"]
        );
        assert_eq!(
            impl_boundary.gaps[0].trait_method_key.as_deref(),
            Some("c::src/lib.rs::Sealed::write")
        );

        let pub_boundary = collect_node_boundary_record(&tables, &pub_fn).unwrap();
        assert_eq!(
            pub_boundary
                .gaps
                .iter()
                .map(|g| g.kind.as_str())
                .collect::<Vec<_>>(),
            vec!["public_entry_point"]
        );

        let static_boundary = collect_node_boundary_record(&tables, &static_item).unwrap();
        assert_eq!(
            static_boundary
                .gaps
                .iter()
                .map(|g| g.kind.as_str())
                .collect::<Vec<_>>(),
            vec!["not_reached_by_calls"]
        );
        assert_eq!(
            static_boundary.gaps[0]
                .other_inbound_counts
                .as_ref()
                .unwrap()
                .get("Reads"),
            Some(&1)
        );

        let dead_boundary = collect_node_boundary_record(&tables, &dead_fn).unwrap();
        assert_eq!(
            dead_boundary
                .gaps
                .iter()
                .map(|g| g.kind.as_str())
                .collect::<Vec<_>>(),
            vec!["no_recorded_callers"]
        );
    }
}

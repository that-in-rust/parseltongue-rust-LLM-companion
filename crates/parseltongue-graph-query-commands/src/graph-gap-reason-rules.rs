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

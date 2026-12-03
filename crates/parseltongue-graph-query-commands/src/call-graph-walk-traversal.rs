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
}

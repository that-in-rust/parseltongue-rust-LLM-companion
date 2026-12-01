use crate::query_request_argument_parser::EntitySearchRequest;
use parseltongue_core_row_types::GraphQueryRowTables;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct EntitySearchCandidate {
    pub key: String,
    pub match_class: u8,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct EntitySearchDocument {
    pub results: Vec<EntitySearchCandidate>,
    pub total_match_count: usize,
}

pub fn leaf_name_from_key(_key: &str) -> String {
    String::new()
}

pub fn rounded_jaro_winkler_similarity(_left: &str, _right: &str) -> f64 {
    0.0
}

pub fn rank_entity_search_matches(
    _row_tables: &GraphQueryRowTables,
    _request: &EntitySearchRequest,
) -> EntitySearchDocument {
    EntitySearchDocument::default()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::{
        EntitySearchCandidate, EntitySearchDocument, leaf_name_from_key,
        rank_entity_search_matches, rounded_jaro_winkler_similarity,
    };
    use crate::query_request_argument_parser::EntitySearchRequest;
    use parseltongue_core_row_types::{
        GraphQueryDatasetInfo, GraphQueryEdgeRecord, GraphQueryNodeRecord, GraphQueryRowTables,
    };
    use parseltongue_table_store_traits::GraphQueryRowSourcePort;
    use std::path::PathBuf;

    struct FakeGraphQueryRowSourcePort {
        row_tables: GraphQueryRowTables,
    }

    impl GraphQueryRowSourcePort for FakeGraphQueryRowSourcePort {
        fn read_graph_query_rows(
            &self,
        ) -> Result<GraphQueryRowTables, parseltongue_table_store_traits::GraphQueryRowReadError>
        {
            Ok(self.row_tables.clone())
        }
    }

    fn build_graph_query_node_record(
        key: &str,
        input_category: &str,
        reachable_outside_crate: Option<bool>,
        signature: Option<&str>,
    ) -> GraphQueryNodeRecord {
        GraphQueryNodeRecord {
            node_identity_key_text: key.to_owned(),
            node_qualified_path_text: Some(key.to_owned()),
            node_input_category: Some(input_category.to_owned()),
            node_item_kind_value: Some("Function".to_owned()),
            node_owner_kind_value: Some("CrateRoot".to_owned()),
            node_source_relative_path: Some("src/lib.rs".to_owned()),
            node_function_body_ancestry_flag: Some(false),
            node_effective_visibility_kind: Some("public".to_owned()),
            node_reachable_outside_crate_flag: reachable_outside_crate,
            node_signature_text: signature.map(str::to_owned),
            node_payload_json_text: "{}".to_owned(),
        }
    }

    fn build_graph_query_row_tables(nodes: Vec<GraphQueryNodeRecord>) -> GraphQueryRowTables {
        GraphQueryRowTables {
            info: GraphQueryDatasetInfo {
                run_generation_digest_value: "test-digest".to_owned(),
                node_row_count_value: nodes.len() as i64,
                edge_row_count_value: 0,
                node_file_digest_sha256: "node-digest".to_owned(),
                edge_file_digest_sha256: "edge-digest".to_owned(),
            },
            nodes,
            edges: Vec::<GraphQueryEdgeRecord>::new(),
        }
    }

    fn build_entity_search_request(query_text: &str) -> EntitySearchRequest {
        EntitySearchRequest {
            dataset_file_path: PathBuf::from("unused-test-dataset.duckdb"),
            query_text: query_text.to_owned(),
            limit_value: 50,
        }
    }

    fn read_fake_graph_query_row_tables(row_tables: GraphQueryRowTables) -> GraphQueryRowTables {
        FakeGraphQueryRowSourcePort { row_tables }
            .read_graph_query_rows()
            .unwrap()
    }

    fn read_ranked_candidate_keys(document: &EntitySearchDocument) -> Vec<&str> {
        document
            .results
            .iter()
            .map(|candidate| candidate.key.as_str())
            .collect()
    }

    /// REQ-RUST-103.0: bracket depth and the arrow token preserve a qualified leaf.
    #[test]
    fn test_leaf_name_respects_bracket_depth() {
        assert_eq!(
            leaf_name_from_key("<u128 as private::Sealed>::write"),
            "write"
        );
        assert_eq!(
            leaf_name_from_key("itoa::src/lib.rs::impl_Integer!(i8, u8)"),
            "impl_Integer!(i8, u8)"
        );
        assert_eq!(
            leaf_name_from_key("module::<fn() -> other::T as Trait>::call"),
            "call"
        );
    }

    /// REQ-RUST-104.0: the pinned Jaro-Winkler values retain four-decimal rounding.
    #[test]
    fn test_jaro_winkler_reference_values_frozen() {
        assert_eq!(rounded_jaro_winkler_similarity("fromat", "format"), 0.95);
        assert_eq!(rounded_jaro_winkler_similarity("fromat", "from"), 0.9333);
        assert_eq!(rounded_jaro_winkler_similarity("format", "from"), 0.825);
    }

    /// REQ-RUST-104.0 and REQ-RUST-105.0: classes and every ranking tie-break are ordered.
    #[test]
    fn test_search_ranking_rules_on_rows() {
        let nodes = vec![
            build_graph_query_node_record("f::writf", "LocalItem", Some(true), None),
            build_graph_query_node_record("e::function", "LocalItem", Some(true), Some("write")),
            build_graph_query_node_record("c::prewritepost", "LocalItem", Some(true), None),
            build_graph_query_node_record("d::write()", "LocalItem", Some(true), None),
            build_graph_query_node_record("write", "LocalItem", Some(false), None),
            build_graph_query_node_record("z::write", "LocalItem", None, None),
            build_graph_query_node_record("c::write", "LocalItem", Some(false), None),
            build_graph_query_node_record("longprefix::write", "LocalItem", Some(true), None),
            build_graph_query_node_record("b::write", "LocalItem", Some(true), None),
            build_graph_query_node_record("a::write", "LocalItem", Some(true), None),
            build_graph_query_node_record(
                "external::write",
                "ExternalDefinition",
                Some(true),
                None,
            ),
        ];
        let row_tables = read_fake_graph_query_row_tables(build_graph_query_row_tables(nodes));
        let document =
            rank_entity_search_matches(&row_tables, &build_entity_search_request("write"));

        assert_eq!(document.total_match_count, 11);
        assert_eq!(
            read_ranked_candidate_keys(&document),
            [
                "write",
                "a::write",
                "b::write",
                "longprefix::write",
                "c::write",
                "z::write",
                "external::write",
                "d::write()",
                "c::prewritepost",
                "e::function",
                "f::writf",
            ]
        );
        assert_eq!(
            document
                .results
                .iter()
                .map(|candidate: &EntitySearchCandidate| candidate.match_class)
                .collect::<Vec<_>>(),
            [0, 1, 1, 1, 1, 1, 1, 2, 3, 4, 5]
        );

        let more_tokens = build_graph_query_row_tables(vec![
            build_graph_query_node_record("a::write", "LocalItem", Some(true), Some("fromat")),
            build_graph_query_node_record("b::write", "LocalItem", Some(true), None),
        ]);
        let more_tokens =
            rank_entity_search_matches(&more_tokens, &build_entity_search_request("write fromat"));
        assert_eq!(
            read_ranked_candidate_keys(&more_tokens),
            ["a::write", "b::write"]
        );

        let best_class = build_graph_query_row_tables(vec![
            build_graph_query_node_record("a::format", "LocalItem", Some(true), None),
            build_graph_query_node_record("b::format::fromat::fn", "LocalItem", Some(true), None),
        ]);
        let best_class =
            rank_entity_search_matches(&best_class, &build_entity_search_request("format fromat"));
        assert_eq!(
            read_ranked_candidate_keys(&best_class),
            ["a::format", "b::format::fromat::fn"]
        );

        let class_sum = build_graph_query_row_tables(vec![
            build_graph_query_node_record("a::write", "LocalItem", Some(true), Some("fromat")),
            build_graph_query_node_record("fromat::write", "LocalItem", Some(true), None),
        ]);
        let class_sum =
            rank_entity_search_matches(&class_sum, &build_entity_search_request("write fromat"));
        assert_eq!(
            read_ranked_candidate_keys(&class_sum),
            ["fromat::write", "a::write"]
        );

        let best_similarity = build_graph_query_row_tables(vec![
            build_graph_query_node_record("a::from", "LocalItem", Some(true), None),
            build_graph_query_node_record("b::format", "LocalItem", Some(true), None),
        ]);
        let best_similarity =
            rank_entity_search_matches(&best_similarity, &build_entity_search_request("fromat"));
        assert_eq!(
            read_ranked_candidate_keys(&best_similarity),
            ["b::format", "a::from"]
        );

        let similarity_before_none = build_graph_query_row_tables(vec![
            build_graph_query_node_record(
                "xxomegaYY::format",
                "LocalItem",
                Some(true),
                Some("fromat"),
            ),
            build_graph_query_node_record("omega::format", "LocalItem", Some(true), None),
        ]);
        let similarity_before_none = rank_entity_search_matches(
            &similarity_before_none,
            &build_entity_search_request("format fromat omega"),
        );
        assert_eq!(
            read_ranked_candidate_keys(&similarity_before_none),
            ["omega::format", "xxomegaYY::format"]
        );
    }
}

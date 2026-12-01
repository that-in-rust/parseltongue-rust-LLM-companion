use crate::query_request_argument_parser::EntitySearchRequest;
pub use crate::query_response_document_builder::{EntitySearchCandidate, EntitySearchDocument};
use crate::query_response_document_builder::{
    SearchEntryPointRecord, SearchNameGroupKey, SearchNameGroupRecord, SearchResponseBuildInput,
    SearchTokenMatchRecord, build_macro_key_lookup, build_search_candidate_record,
    build_search_response_document,
};
use parseltongue_core_row_types::{GraphQueryNodeRecord, GraphQueryRowTables};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

struct PreparedSearchNodeRecord<'a> {
    node_row: &'a GraphQueryNodeRecord,
    key_text: &'a str,
    key_lowercase_text: String,
    leaf_name_text: String,
    leaf_name_lowercase_text: String,
    identifier_words: Vec<String>,
    signature_lowercase_text: Option<String>,
}

struct RankedSearchCandidateRecord {
    candidate: EntitySearchCandidate,
    leaf_name_text: String,
    identity_key_text: String,
    matched_token_count: usize,
    best_class: u8,
    class_sum: usize,
    best_similarity: Option<f64>,
    input_category_rank: u8,
    reachability_rank: u8,
    key_byte_length: usize,
}

pub(crate) fn build_query_token_list(query_text: &str) -> Vec<String> {
    let mut seen_tokens = HashSet::new();
    query_text
        .split_whitespace()
        .flat_map(|query_part| query_part.split("::"))
        .filter(|token| !token.is_empty())
        .map(str::to_lowercase)
        .filter(|token| seen_tokens.insert(token.clone()))
        .collect()
}

pub fn leaf_name_from_key(key_text: &str) -> String {
    let key_bytes = key_text.as_bytes();
    let mut bracket_depth = 0_usize;
    let mut leaf_name_start = 0;
    let mut byte_index = 0;

    while byte_index < key_bytes.len() {
        match key_bytes[byte_index] {
            b'<' | b'(' | b'[' | b'{' => bracket_depth += 1,
            b'>' if byte_index > 0 && key_bytes[byte_index - 1] == b'-' => {}
            b'>' | b')' | b']' | b'}' => bracket_depth = bracket_depth.saturating_sub(1),
            b':' if key_bytes.get(byte_index + 1) == Some(&b':') && bracket_depth == 0 => {
                leaf_name_start = byte_index + 2;
                byte_index += 1;
            }
            _ => {}
        }
        byte_index += 1;
    }
    key_text[leaf_name_start..].to_owned()
}

pub fn rounded_jaro_winkler_similarity(left_text: &str, right_text: &str) -> f64 {
    (strsim::jaro_winkler(left_text, right_text) * 10_000.0).round() / 10_000.0
}

pub fn rank_entity_search_matches(
    row_tables: &GraphQueryRowTables,
    request: &EntitySearchRequest,
) -> EntitySearchDocument {
    let tokens = build_query_token_list(&request.query_text);
    let whole_query_lowercase_text = request.query_text.trim().to_lowercase();
    let macro_call_key_lookup = build_macro_key_lookup(row_tables);
    let mut ranked_candidates = row_tables
        .nodes
        .iter()
        .filter_map(|node_row| {
            prepare_search_node_record(node_row).and_then(|prepared_node| {
                score_prepared_search_node(
                    row_tables,
                    request,
                    &tokens,
                    &whole_query_lowercase_text,
                    &macro_call_key_lookup,
                    prepared_node,
                )
            })
        })
        .collect::<Vec<_>>();
    ranked_candidates.sort_by(compare_search_candidate_scores);

    let total_match_count = ranked_candidates.len();
    let truncated = total_match_count > request.limit_value;
    let unmatched_tokens = tokens
        .iter()
        .filter(|token| {
            !ranked_candidates.iter().any(|candidate| {
                candidate
                    .candidate
                    .token_matches
                    .iter()
                    .any(|token_match| token_match.token.as_str() == token.as_str())
            })
        })
        .cloned()
        .collect();
    let name_groups = if truncated {
        build_search_name_groups(&ranked_candidates)
    } else {
        Vec::new()
    };
    let (entry_points, entry_point_total) = if total_match_count == 0 {
        build_search_entry_points(row_tables)
    } else {
        (Vec::new(), 0)
    };
    let results = ranked_candidates
        .iter()
        .take(request.limit_value)
        .map(|candidate| candidate.candidate.clone())
        .collect();

    build_search_response_document(SearchResponseBuildInput {
        row_tables,
        request,
        tokens,
        results,
        total_match_count,
        truncated,
        unmatched_tokens,
        name_groups,
        entry_points,
        entry_point_total,
    })
}

fn prepare_search_node_record(
    node_row: &GraphQueryNodeRecord,
) -> Option<PreparedSearchNodeRecord<'_>> {
    let key_text = node_row.node_qualified_path_text.as_deref()?;
    let leaf_name_text = leaf_name_from_key(key_text);
    let identifier_words = key_text
        .split(|character: char| !character.is_ascii_alphanumeric() && character != '_')
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    Some(PreparedSearchNodeRecord {
        node_row,
        key_text,
        key_lowercase_text: key_text.to_lowercase(),
        leaf_name_lowercase_text: leaf_name_text.to_lowercase(),
        leaf_name_text,
        identifier_words,
        signature_lowercase_text: node_row
            .node_signature_text
            .as_deref()
            .map(str::to_lowercase),
    })
}

fn score_prepared_search_node(
    row_tables: &GraphQueryRowTables,
    request: &EntitySearchRequest,
    tokens: &[String],
    whole_query_lowercase_text: &str,
    macro_call_key_lookup: &HashMap<String, String>,
    prepared_node: PreparedSearchNodeRecord<'_>,
) -> Option<RankedSearchCandidateRecord> {
    let token_matches = tokens
        .iter()
        .filter_map(|token| {
            classify_search_query_token(token, whole_query_lowercase_text, &prepared_node)
        })
        .collect::<Vec<_>>();
    let exact_key_match = request.query_text.trim() == prepared_node.key_text;
    if token_matches.is_empty() && !exact_key_match {
        return None;
    }

    let best_class = token_matches
        .iter()
        .map(|token_match| token_match.class)
        .min()
        .unwrap_or(6);
    let match_class = if exact_key_match { 0 } else { best_class };
    let class_sum = token_matches
        .iter()
        .map(|token_match| usize::from(token_match.class))
        .sum();
    let best_similarity = token_matches
        .iter()
        .filter_map(|token_match| token_match.similarity)
        .max_by(f64::total_cmp);
    let matched_token_count = token_matches.len();
    let ranked_candidate = RankedSearchCandidateRecord {
        candidate: build_search_candidate_record(
            row_tables,
            prepared_node.node_row,
            prepared_node.key_text,
            match_class,
            token_matches,
            macro_call_key_lookup,
        ),
        leaf_name_text: prepared_node.leaf_name_text,
        identity_key_text: prepared_node.node_row.node_identity_key_text.clone(),
        matched_token_count,
        best_class,
        class_sum,
        best_similarity,
        input_category_rank: rank_input_category_kind(
            prepared_node.node_row.node_input_category.as_deref(),
        ),
        reachability_rank: rank_node_reachability_flag(
            prepared_node.node_row.node_reachable_outside_crate_flag,
        ),
        key_byte_length: prepared_node.key_text.len(),
    };
    Some(ranked_candidate)
}

fn classify_search_query_token(
    token_text: &str,
    whole_query_lowercase_text: &str,
    prepared_node: &PreparedSearchNodeRecord<'_>,
) -> Option<SearchTokenMatchRecord> {
    let (class, similarity) = if token_text == prepared_node.leaf_name_lowercase_text.as_str()
        || whole_query_lowercase_text == prepared_node.leaf_name_lowercase_text.as_str()
    {
        (1, None)
    } else if prepared_node
        .identifier_words
        .iter()
        .any(|identifier_word| identifier_word == token_text)
    {
        (2, None)
    } else if token_text.len() >= 3 && prepared_node.key_lowercase_text.contains(token_text) {
        (3, None)
    } else if token_text.len() >= 3
        && prepared_node
            .signature_lowercase_text
            .as_deref()
            .is_some_and(|signature| signature.contains(token_text))
    {
        (4, None)
    } else if token_text.len() >= 3 {
        let similarity =
            rounded_jaro_winkler_similarity(token_text, &prepared_node.leaf_name_lowercase_text);
        (
            if similarity >= 0.85 { 5 } else { return None },
            Some(similarity),
        )
    } else {
        return None;
    };

    Some(SearchTokenMatchRecord {
        token: token_text.to_owned(),
        class,
        similarity,
    })
}

fn compare_search_candidate_scores(
    left: &RankedSearchCandidateRecord,
    right: &RankedSearchCandidateRecord,
) -> Ordering {
    (left.candidate.match_class != 0)
        .cmp(&(right.candidate.match_class != 0))
        .then_with(|| right.matched_token_count.cmp(&left.matched_token_count))
        .then_with(|| left.best_class.cmp(&right.best_class))
        .then_with(|| left.class_sum.cmp(&right.class_sum))
        .then_with(|| {
            compare_best_similarity_descending(left.best_similarity, right.best_similarity)
        })
        .then_with(|| left.input_category_rank.cmp(&right.input_category_rank))
        .then_with(|| left.reachability_rank.cmp(&right.reachability_rank))
        .then_with(|| left.key_byte_length.cmp(&right.key_byte_length))
        .then_with(|| left.candidate.key.cmp(&right.candidate.key))
        .then_with(|| left.identity_key_text.cmp(&right.identity_key_text))
}

fn compare_best_similarity_descending(
    left_similarity: Option<f64>,
    right_similarity: Option<f64>,
) -> Ordering {
    match (left_similarity, right_similarity) {
        (Some(left), Some(right)) => right.total_cmp(&left),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

fn rank_input_category_kind(input_category: Option<&str>) -> u8 {
    match input_category {
        Some("LocalItem" | "CrateRoot" | "FilePublicArea") => 0,
        Some("ExternalDefinition") => 1,
        Some("Builtin") => 2,
        _ => 3,
    }
}

fn rank_node_reachability_flag(reachable_outside_crate: Option<bool>) -> u8 {
    match reachable_outside_crate {
        Some(true) => 0,
        Some(false) => 1,
        None => 2,
    }
}

fn build_search_name_groups(
    ranked_candidates: &[RankedSearchCandidateRecord],
) -> Vec<SearchNameGroupRecord> {
    let mut group_positions = HashMap::<SearchNameGroupKey, usize>::new();
    let mut name_groups = Vec::<SearchNameGroupRecord>::new();
    ranked_candidates.iter().for_each(|candidate| {
        let group_key = SearchNameGroupKey {
            leaf_name: candidate.leaf_name_text.clone(),
            input_category: candidate.candidate.input_category.clone(),
            item_kind: candidate.candidate.item_kind.clone(),
            owner_kind: candidate.candidate.owner_kind.clone(),
        };
        if let Some(group_position) = group_positions.get(&group_key).copied() {
            let name_group = &mut name_groups[group_position];
            name_group.count += 1;
            if name_group.first_keys.len() < 3 {
                name_group.first_keys.push(candidate.candidate.key.clone());
            }
        } else {
            let group_position = name_groups.len();
            group_positions.insert(group_key, group_position);
            name_groups.push(SearchNameGroupRecord {
                leaf_name: candidate.leaf_name_text.clone(),
                input_category: candidate.candidate.input_category.clone(),
                item_kind: candidate.candidate.item_kind.clone(),
                owner_kind: candidate.candidate.owner_kind.clone(),
                count: 1,
                first_keys: vec![candidate.candidate.key.clone()],
            });
        }
    });
    name_groups
}

fn build_search_entry_points(
    row_tables: &GraphQueryRowTables,
) -> (Vec<SearchEntryPointRecord>, usize) {
    let mut entry_points = row_tables
        .nodes
        .iter()
        .filter(|node_row| node_row.node_reachable_outside_crate_flag == Some(true))
        .filter_map(|node_row| {
            Some(SearchEntryPointRecord {
                key: node_row.node_qualified_path_text.clone()?,
                item_kind: node_row.node_item_kind_value.clone()?,
                signature: node_row.node_signature_text.clone(),
            })
        })
        .collect::<Vec<_>>();
    entry_points.sort_by(|left, right| {
        rank_entry_item_kind(&left.item_kind)
            .cmp(&rank_entry_item_kind(&right.item_kind))
            .then_with(|| left.key.cmp(&right.key))
    });
    let entry_point_total = entry_points.len();
    entry_points.truncate(20);
    (entry_points, entry_point_total)
}

fn rank_entry_item_kind(item_kind: &str) -> u8 {
    match item_kind {
        "Function" | "AssociatedFunction" => 0,
        "Struct" => 1,
        "Enum" => 2,
        "Union" => 3,
        "Trait" => 4,
        "TypeAlias" => 5,
        "AssociatedType" => 6,
        _ => 7,
    }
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

        let match_count_before_class = build_graph_query_row_tables(vec![
            build_graph_query_node_record("a::private", "LocalItem", Some(true), None),
            build_graph_query_node_record(
                "a::private::Sealed::write",
                "LocalItem",
                Some(true),
                None,
            ),
            build_graph_query_node_record("private::Sealed", "LocalItem", Some(true), None),
        ]);
        let match_count_before_class = rank_entity_search_matches(
            &match_count_before_class,
            &build_entity_search_request("private::Sealed"),
        );
        assert_eq!(
            read_ranked_candidate_keys(&match_count_before_class),
            ["private::Sealed", "a::private::Sealed::write", "a::private",]
        );
        assert_eq!(
            match_count_before_class
                .results
                .iter()
                .map(|candidate| candidate.match_class)
                .collect::<Vec<_>>(),
            [0, 2, 1]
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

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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::{
        MacroTokenOriginPair, MacroTokenOriginSpan, QuerySiteLocationRecord,
        build_edge_site_location,
    };
    use parseltongue_core_row_types::GraphQueryEdgeRecord;
    use serde_json::json;

    /// REQ-RUST-204.0: source sites have null origin; macro_expansion sites parse first/last token origins.
    #[test]
    fn test_site_location_source_and_macro_origin() {
        let source_edge = GraphQueryEdgeRecord {
            edge_relation_kind: "Calls".to_owned(),
            source_key: "a::f".to_owned(),
            target_key: Some("a::g".to_owned()),
            edge_resolution_kind_value: "Extracted".to_owned(),
            edge_unresolved_reason_value: None,
            site_source_file_path: Some("src/lib.rs".to_owned()),
            site_byte_start_value: Some(100),
            site_byte_end_value: Some(120),
            edge_dispatch_metadata_text: None,
        };
        assert_eq!(
            build_edge_site_location(&source_edge, None),
            Some(QuerySiteLocationRecord {
                file: "src/lib.rs".to_owned(),
                byte_start: 100,
                byte_end: 120,
                text_kind: "source".to_owned(),
                origin: None,
            })
        );

        let macro_edge = GraphQueryEdgeRecord {
            site_source_file_path: Some(".parseltongue/macro-source/abc/expanded.rs".to_owned()),
            site_byte_start_value: Some(50),
            site_byte_end_value: Some(80),
            ..source_edge
        };
        let dispatch = json!({
            "expansion_source_origin": {
                "site_first_token_origin": {
                    "token_source_relative_path": "src/lib.rs",
                    "token_source_byte_range": [10834, 10837],
                    "token_source_origin_kind": "definition"
                },
                "site_last_token_origin": {
                    "token_source_relative_path": "src/lib.rs",
                    "token_source_byte_range": [10938, 10939],
                    "token_source_origin_kind": "invocation"
                }
            }
        });
        assert_eq!(
            build_edge_site_location(&macro_edge, Some(&dispatch)),
            Some(QuerySiteLocationRecord {
                file: ".parseltongue/macro-source/abc/expanded.rs".to_owned(),
                byte_start: 50,
                byte_end: 80,
                text_kind: "macro_expansion".to_owned(),
                origin: Some(MacroTokenOriginPair {
                    first_token: MacroTokenOriginSpan {
                        file: "src/lib.rs".to_owned(),
                        byte_start: 10834,
                        byte_end: 10837,
                        kind: "definition".to_owned(),
                    },
                    last_token: MacroTokenOriginSpan {
                        file: "src/lib.rs".to_owned(),
                        byte_start: 10938,
                        byte_end: 10939,
                        kind: "invocation".to_owned(),
                    },
                }),
            })
        );
    }
}

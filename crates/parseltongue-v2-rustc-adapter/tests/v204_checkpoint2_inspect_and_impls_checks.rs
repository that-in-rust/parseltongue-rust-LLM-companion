#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use parseltongue_core_row_types::{
    BuildConfigIdentityKey, EvidenceProvenanceKind, SemanticRelationKind, SnapshotFreshnessState,
    V2DefaultMethodsStatus, V2IndexMetadataRecord, V2RaDiagnosticRecord, V2RaDiagnosticSeverity,
    V2SemanticEdgeRecord, V2SourceSpanRange, V2TraitImplRecord, V2WorkspaceFileRecord,
    WorkspaceFileStamp,
};
use parseltongue_table_store_traits::V2AdjacencyWritePort;
use parseltongue_v2_rustc_adapter::{
    V2IndexedAdjacencyStore, execute_unified_symbol_inspect, extract_thir_trait_impls,
    validate_cbm_tool_name,
};
use std::fs;
use std::path::PathBuf;

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pt-v204-cp2-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn test_extract_thir_macro_impls() {
    let edges = vec![
        V2SemanticEdgeRecord {
            build_config: BuildConfigIdentityKey("default:itoa:lib".into()),
            relation: SemanticRelationKind::DirectFnDefCall,
            owner: "itoa[4ac2]::private::<impl Sealed for u64>::write".to_string(),
            target: "core::ptr::copy_nonoverlapping".to_string(),
            span: V2SourceSpanRange {
                relative_file_path: "src/lib.rs".into(),
                line_columns: [120, 5, 120, 30],
                byte_range: None,
            },
            evidence_source: EvidenceProvenanceKind::RustcThir,
            from_hir_call: Some(true),
            syntax_context: Some(0),
            detail_label: None,
            secondary_type: None,
            basic_block: None,
            local_slot: None,
            guard_types: Vec::new(),
        },
        V2SemanticEdgeRecord {
            build_config: BuildConfigIdentityKey("default:mini_redis:lib".into()),
            relation: SemanticRelationKind::DirectFnDefCall,
            owner: "mini_redis::db::<impl std::ops::Drop for DbDropGuard>::drop".to_string(),
            target: "mini_redis::db::Db::shutdown_purge_task".to_string(),
            span: V2SourceSpanRange {
                relative_file_path: "src/db.rs".into(),
                line_columns: [116, 9, 116, 40],
                byte_range: None,
            },
            evidence_source: EvidenceProvenanceKind::RustcThir,
            from_hir_call: Some(true),
            syntax_context: Some(0),
            detail_label: None,
            secondary_type: None,
            basic_block: None,
            local_slot: None,
            guard_types: Vec::new(),
        },
    ];
    let impls = extract_thir_trait_impls(&edges);
    assert_eq!(impls.len(), 2);
    assert!(impls.iter().any(|i| i.trait_name == "Sealed"
        && i.impl_type == "u64"
        && i.overridden_methods == vec!["write"]
        && i.evidence_source == "rustc_thir_impl"));
    assert!(impls.iter().any(|i| i.trait_name == "std::ops::Drop"
        && i.impl_type == "DbDropGuard"
        && i.overridden_methods == vec!["drop"]));
}

#[test]
fn test_inspect_symbol_returns_hazards() {
    let dir = temp_dir("inspect-sym");
    let db = dir.join("graph.duckdb");
    let mut store = V2IndexedAdjacencyStore::new();
    store
        .replace_build_config_edges(
            &BuildConfigIdentityKey("audit:codec:lib".into()),
            "codec",
            vec![
                V2SemanticEdgeRecord {
                    build_config: BuildConfigIdentityKey("audit:codec:lib".into()),
                    relation: SemanticRelationKind::DirectFnDefCall,
                    owner: "codec::<impl Codec for FastCodec>::encode".into(),
                    target: "codec::audit_log".into(),
                    span: V2SourceSpanRange {
                        relative_file_path: "src/lib.rs".into(),
                        line_columns: [16, 9, 16, 22],
                        byte_range: None,
                    },
                    evidence_source: EvidenceProvenanceKind::RustcThir,
                    from_hir_call: Some(true),
                    syntax_context: Some(0),
                    detail_label: None,
                    secondary_type: None,
                    basic_block: None,
                    local_slot: None,
                    guard_types: Vec::new(),
                },
                V2SemanticEdgeRecord {
                    build_config: BuildConfigIdentityKey("audit:codec:lib".into()),
                    relation: SemanticRelationKind::LiveGuardAtCall,
                    owner: "codec::<impl Codec for FastCodec>::encode".into(),
                    target: "codec::audit_log".into(),
                    span: V2SourceSpanRange {
                        relative_file_path: "src/lib.rs".into(),
                        line_columns: [16, 9, 16, 22],
                        byte_range: None,
                    },
                    evidence_source: EvidenceProvenanceKind::RustcMir,
                    from_hir_call: None,
                    syntax_context: None,
                    detail_label: None,
                    secondary_type: None,
                    basic_block: Some("bb4".into()),
                    local_slot: None,
                    guard_types: vec!["std::sync::MutexGuard<Vec<u8>>".into()],
                },
            ],
        )
        .expect("edges");
    store.set_trait_impls(vec![V2TraitImplRecord {
        trait_name: "Codec".into(),
        impl_type: "FastCodec".into(),
        impl_header: "impl Codec for FastCodec".into(),
        file_path: "src/lib.rs".into(),
        line_start: 10,
        overridden_methods: vec!["encode".into()],
        inherited_default_methods: vec!["is_compact".into()],
        default_methods_status: V2DefaultMethodsStatus::Enumerated,
        evidence_source: "rustc_thir_impl".into(),
    }]);
    store.set_ra_diagnostics(vec![V2RaDiagnosticRecord {
        crate_name: "codec".into(),
        file_path: "src/lib.rs".into(),
        line_start: 14,
        line_end: 14,
        col_start: 9,
        severity: V2RaDiagnosticSeverity::Error,
        code: "E0382".into(),
        message: "use of moved value".into(),
        evidence_source: "rustc".into(),
    }]);
    store
        .persist_indexed_dataset_snapshot(&db)
        .expect("persist");

    let card = execute_unified_symbol_inspect(&db, &dir, "FastCodec").expect("inspect");
    assert_eq!(card["query_kind"], "symbol");
    assert!(!card["calls"]["outgoing"].as_array().unwrap().is_empty());
    assert!(
        !card["mir_hazards"]["lock_guards_held"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(
        !card["trait_impls"]["verified_impls"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(
        card["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["code"] == "E0382" && d["evidence_source"] == "rustc")
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_inspect_file_returns_cfg_hint() {
    let dir = temp_dir("inspect-file");
    let db = dir.join("graph.duckdb");
    let mut store = V2IndexedAdjacencyStore::new();
    store.upsert_index_metadata_record(V2IndexMetadataRecord {
        features_csv: String::new(),
        file_stamp: WorkspaceFileStamp {
            file_count: 1,
            max_mtime_ns: 10,
            total_bytes: 100,
        },
        rustc_version: "rustc 1.100.0".into(),
        git_rev: None,
        index_attempt_id: "a1".into(),
        indexed_at_epoch_ms: 1000,
        cbm_indexed: true,
        freshness: SnapshotFreshnessState::Current,
        available_features_json: "[\"otel\"]".into(),
        indexed_packages_csv: String::new(),
        cbm_project_name: Some("mini-redis".into()),
        ra_lsif_status: "ok".into(),
        ra_diagnostics_status: "ok".into(),
        manifest_mtime_ns: 0,
    });
    store.set_workspace_files(vec![V2WorkspaceFileRecord {
        file_path: "src/bin/server.rs".into(),
        package_name: "mini-redis".into(),
        indexed_in_features_csv: String::new(),
        edge_count: 0,
        inactive_diag_count: 5,
    }]);
    store.set_ra_diagnostics(vec![V2RaDiagnosticRecord {
        crate_name: "mini_redis".into(),
        file_path: "src/bin/server.rs".into(),
        line_start: 59,
        line_end: 94,
        col_start: 1,
        severity: V2RaDiagnosticSeverity::WeakWarning,
        code: "inactive_code".into(),
        message: "code is inactive due to #[cfg] directives".into(),
        evidence_source: "rust_analyzer".into(),
    }]);
    store
        .persist_indexed_dataset_snapshot(&db)
        .expect("persist");

    let card = execute_unified_symbol_inspect(&db, &dir, "src/bin/server.rs").expect("inspect");
    assert_eq!(card["query_kind"], "file");
    assert!(
        card["cfg_status"]["inactive_feature_hint"]
            .as_str()
            .unwrap()
            .contains("otel")
    );
    assert_eq!(
        card["cfg_status"]["inactive_regions"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_validate_cbm_tool_guardrails() {
    assert!(validate_cbm_tool_name("search_graph").is_ok());
    assert!(validate_cbm_tool_name("get_architecture").is_ok());
    assert!(validate_cbm_tool_name("--help").is_ok());
    let err = validate_cbm_tool_name("search_pattern").unwrap_err();
    assert!(err.contains("search_graph"));
    assert!(err.contains("search_code"));
}

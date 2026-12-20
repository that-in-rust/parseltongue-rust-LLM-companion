#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use parseltongue_core_row_types::{
    BuildConfigIdentityKey, EvidenceProvenanceKind, SemanticRelationKind, SnapshotFreshnessState,
    V2DefaultMethodsStatus, V2ImplKind, V2IndexMetadataRecord, V2RaDiagnosticRecord,
    V2RaDiagnosticSeverity, V2RaSymbolRecord, V2SemanticEdgeRecord, V2SourceSpanRange,
    V2TraitImplRecord, WorkspaceFileStamp,
};
use parseltongue_table_store_traits::V2AdjacencyWritePort;
use parseltongue_v2_rustc_adapter::{
    V2IndexedAdjacencyStore, execute_unified_symbol_inspect, extract_thir_trait_impls,
    materialize_workspace_trait_impls, validate_cbm_tool_name,
};
use std::fs;
use std::path::PathBuf;

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pt-v204-cp2-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[allow(clippy::too_many_arguments)]
fn make_edge(
    cfg: &str,
    rel: SemanticRelationKind,
    owner: &str,
    target: &str,
    file: &str,
    line: u32,
    ev: EvidenceProvenanceKind,
    guards: Vec<String>,
) -> V2SemanticEdgeRecord {
    V2SemanticEdgeRecord {
        build_config: BuildConfigIdentityKey(cfg.to_string()),
        relation: rel,
        owner: owner.to_string(),
        target: target.to_string(),
        span: V2SourceSpanRange {
            relative_file_path: file.to_string(),
            line_columns: [line, 5, line, 30],
            byte_range: None,
        },
        evidence_source: ev,
        from_hir_call: Some(true),
        syntax_context: Some(0),
        detail_label: None,
        secondary_type: None,
        basic_block: Some("bb2".to_string()),
        local_slot: None,
        guard_types: guards,
    }
}

#[test]
fn test_extract_thir_macro_impls() {
    let edges = vec![
        make_edge(
            "default:itoa:lib",
            SemanticRelationKind::DirectFnDefCall,
            "itoa[4ac2]::private::<impl Sealed for u64>::write",
            "core::ptr::copy_nonoverlapping",
            "src/lib.rs",
            120,
            EvidenceProvenanceKind::RustcThir,
            Vec::new(),
        ),
        make_edge(
            "default:mini_redis:lib",
            SemanticRelationKind::DirectFnDefCall,
            "mini_redis::db::<impl std::ops::Drop for DbDropGuard>::drop",
            "mini_redis::db::Db::shutdown_purge_task",
            "src/db.rs",
            116,
            EvidenceProvenanceKind::RustcThir,
            Vec::new(),
        ),
    ];
    let impls = extract_thir_trait_impls(&edges);
    assert_eq!(impls.len(), 2);
    assert!(impls.iter().any(|i| i.trait_name == "Sealed"
        && i.impl_type == "u64"
        && i.impl_kind == V2ImplKind::Trait
        && i.overridden_methods == vec!["write"]
        && i.evidence_source == "rustc_thir_verified"));
    assert!(impls.iter().any(|i| i.trait_name == "std::ops::Drop"
        && i.impl_type == "DbDropGuard"
        && i.overridden_methods == vec!["drop"]));
}

#[test]
fn test_materialize_trait_inherent_macro_impls() {
    let dir = temp_dir("mat-impls");
    fs::create_dir_all(dir.join("src")).expect("mkdir src");
    let src = "\
pub trait Codec {
    fn encode(&self);
    fn is_compact(&self) -> bool { false }
}

pub struct FastCodec;

impl FastCodec {
    pub fn new() -> Self {
        Self
    }
}

impl Codec for FastCodec {
    fn encode(&self) {
        let _ = 1;
    }
}

impl Codec for UnusedCodec {
    fn encode(&self) {}
}

macro_rules! gen_impls { () => {}; }
gen_impls!();
";
    fs::write(dir.join("src/lib.rs"), src).expect("write lib.rs");

    let ra_symbols = vec![V2RaSymbolRecord {
        symbol_id: "demo::Codec".into(),
        symbol_short: "Codec".into(),
        module_path: "demo".into(),
        symbol_kind: "trait".into(),
        signature: "pub trait Codec".into(),
        def_file: Some("src/lib.rs".into()),
        def_line: Some(1),
        ref_count: 2,
        evidence_source: "rust_analyzer_lsif".into(),
        origin: "workspace".into(),
    }];

    // Edges: line 10 inside inherent impl FastCodec (8..12), line 16 inside impl Codec for FastCodec (14..18),
    // and 4 distinct macro {impl#N} edges all sharing line 25!
    let edges = vec![
        make_edge(
            "default:demo:lib",
            SemanticRelationKind::DirectFnDefCall,
            "demo[01]::{{impl#0}}::new",
            "demo::helper",
            "src/lib.rs",
            10,
            EvidenceProvenanceKind::RustcThir,
            Vec::new(),
        ),
        make_edge(
            "default:demo:lib",
            SemanticRelationKind::DirectFnDefCall,
            "demo[01]::{impl#1}::encode",
            "demo::audit_log",
            "src/lib.rs",
            16,
            EvidenceProvenanceKind::RustcThir,
            Vec::new(),
        ),
        make_edge(
            "default:demo:lib",
            SemanticRelationKind::DirectFnDefCall,
            "demo[01]::{impl#3}::write",
            "demo::write_u",
            "src/lib.rs",
            25,
            EvidenceProvenanceKind::RustcThir,
            Vec::new(),
        ),
        make_edge(
            "default:demo:lib",
            SemanticRelationKind::DirectFnDefCall,
            "demo[01]::{impl#5}::write",
            "demo::write_u",
            "src/lib.rs",
            25,
            EvidenceProvenanceKind::RustcThir,
            Vec::new(),
        ),
        make_edge(
            "default:demo:lib",
            SemanticRelationKind::DirectFnDefCall,
            "demo[01]::{impl#7}::write",
            "demo::write_u",
            "src/lib.rs",
            25,
            EvidenceProvenanceKind::RustcThir,
            Vec::new(),
        ),
        make_edge(
            "default:demo:lib",
            SemanticRelationKind::DirectFnDefCall,
            "demo[01]::{impl#9}::write",
            "demo::write_u",
            "src/lib.rs",
            25,
            EvidenceProvenanceKind::RustcThir,
            Vec::new(),
        ),
    ];

    let impls = materialize_workspace_trait_impls(&dir, &edges, &ra_symbols, &[]);

    // Inherent impl FastCodec: verified via span, NotApplicable default methods
    let inherent = impls
        .iter()
        .find(|i| i.impl_kind == V2ImplKind::Inherent && i.impl_type == "FastCodec")
        .expect("inherent FastCodec");
    assert_eq!(inherent.evidence_source, "rustc_thir_verified");
    assert_eq!(
        inherent.default_methods_status,
        V2DefaultMethodsStatus::NotApplicable
    );
    assert_eq!(inherent.line_start, 8);
    assert_eq!(inherent.line_end, 12);

    // Trait impl Codec for FastCodec: verified via span, inherited is_compact enumerated
    let trait_fast = impls
        .iter()
        .find(|i| i.impl_kind == V2ImplKind::Trait && i.impl_type == "FastCodec")
        .expect("trait Codec for FastCodec");
    assert_eq!(trait_fast.evidence_source, "rustc_thir_verified");
    assert_eq!(trait_fast.inherited_default_methods, vec!["is_compact"]);
    assert_eq!(
        trait_fast.default_methods_status,
        V2DefaultMethodsStatus::Enumerated
    );

    // Trait impl Codec for UnusedCodec: no compiler edge -> stays ra_lsif_source_scan
    let unused = impls
        .iter()
        .find(|i| i.impl_kind == V2ImplKind::Trait && i.impl_type == "UnusedCodec")
        .expect("unused impl");
    assert_eq!(unused.evidence_source, "ra_lsif_source_scan");

    // 4 distinct macro_expanded {impl#N} rows on same line 25, all NotApplicable
    let macros: Vec<&V2TraitImplRecord> = impls
        .iter()
        .filter(|i| i.impl_kind == V2ImplKind::MacroExpanded)
        .collect();
    assert_eq!(macros.len(), 4);
    assert!(
        macros
            .iter()
            .all(|m| m.evidence_source == "rustc_thir_macro_impl"
                && m.default_methods_status == V2DefaultMethodsStatus::NotApplicable
                && m.line_start == 25)
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_inspect_span_join_and_exact_ranking() {
    let dir = temp_dir("inspect-sym");
    let db = dir.join("graph.duckdb");
    let mut store = V2IndexedAdjacencyStore::new();
    // Real rustc owner format has NO FastCodec string — only {impl#3} and <impl at ...>!
    store
        .replace_build_config_edges(
            &BuildConfigIdentityKey("audit:codec:lib".into()),
            "codec",
            vec![
                make_edge(
                    "audit:codec:lib",
                    SemanticRelationKind::DirectFnDefCall,
                    "codec[0629]::{impl#0}::new",
                    "std::sync::Mutex::new",
                    "src/lib.rs",
                    12,
                    EvidenceProvenanceKind::RustcThir,
                    Vec::new(),
                ),
                make_edge(
                    "audit:codec:lib",
                    SemanticRelationKind::DirectFnDefCall,
                    "codec[0629]::{impl#3}::encode",
                    "codec::audit_log",
                    "src/lib.rs",
                    24,
                    EvidenceProvenanceKind::RustcThir,
                    Vec::new(),
                ),
                make_edge(
                    "audit:codec:lib",
                    SemanticRelationKind::LiveGuardAtCall,
                    "<impl at src/lib.rs:20:1: 20:25>::encode",
                    "codec::audit_log",
                    "src/lib.rs",
                    24,
                    EvidenceProvenanceKind::RustcMir,
                    vec!["std::sync::MutexGuard<usize>".into()],
                ),
                // Feature-gated function absent from v2_ra_symbols
                make_edge(
                    "serde_mode:codec:lib",
                    SemanticRelationKind::ImplicitTry,
                    "codec::serde_bridge::encode_framed_json",
                    "codec::Codec::encode",
                    "src/serde_bridge.rs",
                    4,
                    EvidenceProvenanceKind::RustcMir,
                    Vec::new(),
                ),
            ],
        )
        .expect("edges");
    store.set_trait_impls(vec![
        V2TraitImplRecord {
            trait_name: String::new(),
            impl_type: "FastCodec".into(),
            impl_kind: V2ImplKind::Inherent,
            impl_header: "impl FastCodec".into(),
            file_path: "src/lib.rs".into(),
            line_start: 10,
            line_end: 15,
            overridden_methods: vec!["new".into()],
            inherited_default_methods: Vec::new(),
            default_methods_status: V2DefaultMethodsStatus::NotApplicable,
            evidence_source: "rustc_thir_verified".into(),
            impl_def_path: None,
            impl_generics: String::new(),
            where_clause: String::new(),
            is_blanket: false,
        },
        V2TraitImplRecord {
            trait_name: "Codec".into(),
            impl_type: "FastCodec".into(),
            impl_kind: V2ImplKind::Trait,
            impl_header: "impl Codec for FastCodec".into(),
            file_path: "src/lib.rs".into(),
            line_start: 20,
            line_end: 30,
            overridden_methods: vec!["encode".into()],
            inherited_default_methods: vec!["is_compact".into()],
            default_methods_status: V2DefaultMethodsStatus::Enumerated,
            evidence_source: "rustc_thir_verified".into(),
            impl_def_path: None,
            impl_generics: String::new(),
            where_clause: String::new(),
            is_blanket: false,
        },
    ]);
    store.set_ra_diagnostics(vec![V2RaDiagnosticRecord {
        crate_name: "codec".into(),
        file_path: "src/lib.rs".into(),
        line_start: 14,
        line_end: 14,
        col_start: 9,
        severity: V2RaDiagnosticSeverity::Error,
        code: "E0382".into(),
        code_source: "rustc_error".into(),
        severity_rank: 1,
        message: "use of moved value".into(),
        evidence_source: "rustc".into(),
    }]);
    store
        .persist_indexed_dataset_snapshot(&db)
        .expect("persist");

    let card = execute_unified_symbol_inspect(&db, &dir, "FastCodec", None).expect("inspect");
    assert_eq!(card["query_kind"], "symbol");
    let outgoing = card["calls"]["outgoing"].as_array().unwrap();
    assert!(outgoing.iter().any(|c| c["target"] == "codec::audit_log"));
    assert!(
        outgoing
            .iter()
            .any(|c| c["target"] == "std::sync::Mutex::new")
    );
    assert!(
        !card["mir_hazards"]["lock_guards_held"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        card["trait_impls"]["verified_impls"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        card["mir_hazards"]["l2_status"],
        "unavailable_or_partial_rustc_failed"
    );

    // Feature-gated symbol with 0 rows in v2_ra_symbols still resolves via v2_edges fallback!
    let feat_card =
        execute_unified_symbol_inspect(&db, &dir, "encode_framed_json", Some("serde_bridge.rs"))
            .expect("inspect feature-gated");
    assert!(feat_card["definitions"].as_array().unwrap().is_empty());
    assert_eq!(
        feat_card["mir_hazards"]["implicit_try"]
            .as_array()
            .unwrap()
            .len(),
        1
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
        inactive_code_files_json: "[\"src/bin/server.rs\"]".into(),
        target_coverage_json: "[]".into(),
        effective_features_json: "[]".into(),
        include_tests: false,
    });
    store.set_ra_diagnostics(vec![V2RaDiagnosticRecord {
        crate_name: "mini_redis".into(),
        file_path: "src/bin/server.rs".into(),
        line_start: 59,
        line_end: 94,
        col_start: 1,
        severity: V2RaDiagnosticSeverity::WeakWarning,
        code: "inactive_code".into(),
        code_source: "ra_lint".into(),
        severity_rank: 3,
        message: "code is inactive due to #[cfg] directives".into(),
        evidence_source: "rust_analyzer".into(),
    }]);
    store
        .persist_indexed_dataset_snapshot(&db)
        .expect("persist");

    let card =
        execute_unified_symbol_inspect(&db, &dir, "src/bin/server.rs", None).expect("inspect");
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

#[test]
fn test_inspect_scopes_cfg_and_features() {
    let dir = temp_dir("inspect-scope-v207");
    let db = dir.join("graph.duckdb");
    let mut store = V2IndexedAdjacencyStore::new();
    let many_features: Vec<String> = (1..=12).map(|i| format!("feat_{i}")).collect();
    store.upsert_index_metadata_record(V2IndexMetadataRecord {
        features_csv: String::new(),
        file_stamp: WorkspaceFileStamp {
            file_count: 10,
            max_mtime_ns: 10,
            total_bytes: 100,
        },
        rustc_version: "rustc 1.100.0".into(),
        git_rev: None,
        index_attempt_id: "a1".into(),
        indexed_at_epoch_ms: 1000,
        cbm_indexed: true,
        freshness: SnapshotFreshnessState::Current,
        available_features_json: serde_json::to_string(&many_features).unwrap(),
        indexed_packages_csv: "demo".into(),
        cbm_project_name: None,
        ra_lsif_status: "ok".into(),
        ra_diagnostics_status: "ok".into(),
        manifest_mtime_ns: 0,
        inactive_code_files_json:
            "[\"src/target.rs\",\"src/unrelated_a.rs\",\"src/unrelated_b.rs\"]".into(),
        target_coverage_json: "[]".into(),
        effective_features_json: "[]".into(),
        include_tests: false,
    });
    store.set_ra_diagnostics(vec![
        V2RaDiagnosticRecord {
            crate_name: "demo".into(),
            file_path: "src/target.rs".into(),
            line_start: 10,
            line_end: 20,
            col_start: 1,
            severity: V2RaDiagnosticSeverity::WeakWarning,
            code: "inactive_code".into(),
            code_source: "ra_lint".into(),
            severity_rank: 3,
            message: "code is inactive due to #[cfg] directives".into(),
            evidence_source: "rust_analyzer".into(),
        },
        V2RaDiagnosticRecord {
            crate_name: "demo".into(),
            file_path: "src/target.rs".into(),
            line_start: 30,
            line_end: 30,
            col_start: 1,
            severity: V2RaDiagnosticSeverity::Warning,
            code: "dead_code".into(),
            code_source: "rustc_lint".into(),
            severity_rank: 2,
            message: "unused function".into(),
            evidence_source: "rustc".into(),
        },
    ]);
    store
        .persist_indexed_dataset_snapshot(&db)
        .expect("persist");

    let card = execute_unified_symbol_inspect(&db, &dir, "src/target.rs", None).expect("inspect");
    assert_eq!(card["available_feature_count"], 12);
    assert!(card.get("available_features").is_none());
    assert_eq!(card["cfg_status"]["workspace_inactive_file_count"], 3);
    assert_eq!(
        card["cfg_status"]["inactive_code_files"],
        serde_json::json!(["src/target.rs"])
    );
    assert_eq!(
        card["cfg_status"]["inactive_regions"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    // `inactive_code` must not be duplicated into `diagnostics`
    let diags = card["diagnostics"].as_array().unwrap();
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0]["code"], "dead_code");
    let hint = card["cfg_status"]["inactive_feature_hint"]
        .as_str()
        .unwrap();
    assert!(hint.contains("feat_1,feat_2,feat_3,feat_4,feat_5"));
    assert!(!hint.contains("feat_6"));
    assert!(hint.contains("12 workspace features total"));
    let _ = fs::remove_dir_all(&dir);
}

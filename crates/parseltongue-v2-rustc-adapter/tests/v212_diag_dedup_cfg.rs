#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! v2.1.2 executable specs (`REQ-RUST-258.1`, `REQ-RUST-259.1`, `REQ-RUST-260.1`):
//! diagnostic filter transparency, cross-shard & disambiguator dedup, and feature-gate queries.

use parseltongue_core_row_types::{
    BuildConfigIdentityKey, EvidenceProvenanceKind, SemanticRelationKind, SnapshotFreshnessState,
    V2DefaultMethodsStatus, V2ImplKind, V2IndexMetadataRecord, V2RaDiagnosticRecord,
    V2RaDiagnosticSeverity, V2RaSymbolRecord, V2SemanticEdgeRecord, V2SourceSpanRange,
    V2TraitImplRecord,
};
use parseltongue_table_store_traits::V2AdjacencyWritePort;
use parseltongue_v2_rustc_adapter::{
    V2IndexedAdjacencyStore, V2QueryOptions, compute_workspace_file_stamp,
    execute_cfg_status_query, execute_diagnostics_query, execute_symbol_callees,
    execute_symbol_callers, execute_symbol_defs, execute_symbol_hazards, execute_symbol_impls,
};
use std::fs;
use std::path::{Path, PathBuf};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pt-v212-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn diag(
    file: &str,
    line: u32,
    severity: V2RaDiagnosticSeverity,
    code: &str,
    message: &str,
) -> V2RaDiagnosticRecord {
    V2RaDiagnosticRecord {
        crate_name: "demo".to_string(),
        file_path: file.to_string(),
        line_start: line,
        line_end: line,
        col_start: 1,
        severity,
        code: code.to_string(),
        code_source: if code == "inactive_code" {
            "ra_lint".to_string()
        } else {
            "rustc_lint".to_string()
        },
        severity_rank: severity.severity_rank(),
        message: message.to_string(),
        evidence_source: "rust_analyzer".to_string(),
    }
}

fn write_snapshot(
    ws: &Path,
    shards: &[(&str, Vec<V2SemanticEdgeRecord>)],
    symbols: Vec<V2RaSymbolRecord>,
    impls: Vec<V2TraitImplRecord>,
    diags: Vec<V2RaDiagnosticRecord>,
    inactive_files: &[&str],
) -> PathBuf {
    let db_path = ws.join(".parseltongue").join("graph.duckdb");
    fs::create_dir_all(db_path.parent().unwrap()).unwrap();
    let _ = fs::remove_file(&db_path);
    let mut store = V2IndexedAdjacencyStore::new();
    for (build_config, edges) in shards {
        store
            .replace_build_config_edges(
                &BuildConfigIdentityKey((*build_config).to_string()),
                "demo",
                edges.clone(),
            )
            .expect("write edges");
    }
    store.set_ra_semantic_enrichment(symbols, Vec::new());
    store.set_trait_impls(impls);
    store.set_ra_diagnostics(diags);
    let meta = V2IndexMetadataRecord {
        features_csv: "default".to_string(),
        file_stamp: compute_workspace_file_stamp(ws).expect("stamp"),
        rustc_version: "rustc 1.100.0".into(),
        git_rev: None,
        index_attempt_id: "a1".into(),
        indexed_at_epoch_ms: 1000,
        cbm_indexed: true,
        freshness: SnapshotFreshnessState::Current,
        available_features_json: r#"["alloc","serde","std"]"#.to_string(),
        indexed_packages_csv: "demo".into(),
        cbm_project_name: None,
        ra_lsif_status: "ok".into(),
        ra_diagnostics_status: "ok".into(),
        manifest_mtime_ns: 0,
        inactive_code_files_json: serde_json::to_string(inactive_files).unwrap(),
        target_coverage_json: r#"[{"kind":"lib","name":"demo","status":"indexed"},{"kind":"lib-test","name":"demo","status":"indexed"}]"#.to_string(),
        effective_features_json: r#"["alloc","std"]"#.to_string(),
        include_tests: true,
    };
    store.upsert_index_metadata_record(meta);
    store
        .persist_indexed_dataset_snapshot(&db_path)
        .expect("persist snapshot");
    db_path
}

#[test]
fn test_diag_discloses_hidden_inactive_count_and_note() {
    let ws = temp_dir("diag-hidden");
    fs::create_dir_all(ws.join("src")).unwrap();
    fs::write(ws.join("src/lib.rs"), "pub fn f() {}\n").unwrap();
    let diags = vec![
        diag(
            "src/lib.rs",
            50,
            V2RaDiagnosticSeverity::WeakWarning,
            "inactive_code",
            "code is inactive due to #[cfg] directives: feature = \"serde\" is disabled",
        ),
        diag(
            "src/lib.rs",
            385,
            V2RaDiagnosticSeverity::WeakWarning,
            "inactive_code",
            "code is inactive due to #[cfg] directives: test is disabled",
        ),
    ];
    let db = write_snapshot(&ws, &[], Vec::new(), Vec::new(), diags, &["src/serde.rs"]);

    // Default: include_inactive == false -> must disclose hidden_inactive_count == 2 and note
    let res = execute_diagnostics_query(&db, &ws, None, &V2QueryOptions::default()).unwrap();
    assert_eq!(res["total"].as_u64(), Some(0));
    assert_eq!(res["include_inactive"].as_bool(), Some(false));
    assert_eq!(res["hidden_inactive_count"].as_u64(), Some(2));
    let note = res["note"]
        .as_str()
        .expect("note must explain hidden inactive_code diagnostics");
    assert!(
        note.contains("--include-inactive") && note.contains('2'),
        "unexpected note: {note}"
    );

    // With include_inactive == true -> hidden_inactive_count == 0, note omitted, 2 rows returned
    let opts = V2QueryOptions {
        include_inactive: true,
        ..V2QueryOptions::default()
    };
    let res_all = execute_diagnostics_query(&db, &ws, None, &opts).unwrap();
    assert_eq!(res_all["total"].as_u64(), Some(2));
    assert_eq!(res_all["include_inactive"].as_bool(), Some(true));
    assert_eq!(res_all["hidden_inactive_count"].as_u64(), Some(0));
    assert!(
        res_all.get("note").is_none(),
        "note should be omitted when include_inactive is true"
    );

    // Keep unused imports exercised for upcoming cycles
    let _ = (
        V2DefaultMethodsStatus::Enumerated,
        V2ImplKind::Trait,
        execute_cfg_status_query,
        execute_symbol_defs,
        execute_symbol_impls,
    );
}

fn make_edge(
    build_config: &str,
    rel: SemanticRelationKind,
    owner: &str,
    target: &str,
    file: &str,
    line: u32,
) -> V2SemanticEdgeRecord {
    let is_call = matches!(
        rel,
        SemanticRelationKind::DirectFnDefCall
            | SemanticRelationKind::IndirectFnPtrCall
            | SemanticRelationKind::OtherCallableCall
    );
    V2SemanticEdgeRecord {
        build_config: BuildConfigIdentityKey(build_config.to_string()),
        relation: rel,
        owner: owner.to_string(),
        target: target.to_string(),
        span: V2SourceSpanRange {
            relative_file_path: file.to_string(),
            line_columns: [line, 5, line, 30],
            byte_range: None,
        },
        evidence_source: if is_call {
            EvidenceProvenanceKind::RustcThir
        } else {
            EvidenceProvenanceKind::RustcMir
        },
        from_hir_call: Some(true),
        syntax_context: Some(0),
        detail_label: None,
        secondary_type: None,
        basic_block: Some("bb0".to_string()),
        local_slot: Some("_1".to_string()),
        guard_types: Vec::new(),
    }
}

#[test]
fn test_strip_crate_disambiguator_preserves_arrays_and_impls() {
    use parseltongue_core_row_types::{
        normalize_mir_target_for_grouping, strip_crate_disambiguator,
    };

    assert_eq!(
        strip_crate_disambiguator("hex[fc23]::decode"),
        "hex::decode"
    );
    assert_eq!(
        strip_crate_disambiguator("core[62e9]::result::Result<[u8; 32], hex[77de]::FromHexError>"),
        "core::result::Result<[u8; 32], hex::FromHexError>"
    );
    assert_eq!(
        strip_crate_disambiguator("hex[fc23]::{impl#107}::from_hex"),
        "hex::{impl#107}::from_hex"
    );
    assert_eq!(
        normalize_mir_target_for_grouping(
            "core[62e9]::result::Result<[u8; 32], hex[fc23]::FromHexError>"
        ),
        "core::result::Result<[u8; N], hex::FromHexError>"
    );
}

#[test]
fn test_callers_and_callees_dedup_across_build_shards() {
    let ws = temp_dir("shard-dedup-calls");
    fs::create_dir_all(ws.join("src")).unwrap();
    fs::write(
        ws.join("src/lib.rs"),
        "pub fn encode_to_slice() {}\npub fn caller() {}\n",
    )
    .unwrap();

    let lib_edges = vec![
        make_edge(
            "default:demo:lib",
            SemanticRelationKind::DirectFnDefCall,
            "demo[77de]::caller",
            "demo[77de]::encode_to_slice",
            "src/lib.rs",
            20,
        ),
        make_edge(
            "default:demo:lib",
            SemanticRelationKind::DirectFnDefCall,
            "demo[77de]::encode_to_slice",
            "demo[77de]::byte2hex",
            "src/lib.rs",
            10,
        ),
    ];
    let test_edges = vec![
        make_edge(
            "default:demo:lib-test",
            SemanticRelationKind::DirectFnDefCall,
            "demo[fc23]::caller",
            "demo[fc23]::encode_to_slice",
            "src/lib.rs",
            20,
        ),
        make_edge(
            "default:demo:lib-test",
            SemanticRelationKind::DirectFnDefCall,
            "demo[fc23]::encode_to_slice",
            "demo[fc23]::byte2hex",
            "src/lib.rs",
            10,
        ),
    ];
    let db = write_snapshot(
        &ws,
        &[
            ("default:demo:lib", lib_edges),
            ("default:demo:lib-test", test_edges),
        ],
        Vec::new(),
        Vec::new(),
        Vec::new(),
        &[],
    );

    // Default (full == false): deduplicated to 1 caller with build_configs listing both shards
    let callers =
        execute_symbol_callers(&db, &ws, "encode_to_slice", &V2QueryOptions::default()).unwrap();
    assert_eq!(callers["total"].as_u64(), Some(1), "callers: {callers}");
    let bc = callers["incoming"][0]["build_configs"]
        .as_array()
        .expect("merged caller must include build_configs");
    assert_eq!(bc.len(), 2);

    // Default callees: deduplicated to 1 callee with build_configs listing both shards
    let callees =
        execute_symbol_callees(&db, &ws, "encode_to_slice", &V2QueryOptions::default()).unwrap();
    assert_eq!(callees["total"].as_u64(), Some(1), "callees: {callees}");
    assert_eq!(
        callees["outgoing"][0]["build_configs"]
            .as_array()
            .map(Vec::len),
        Some(2)
    );

    // With full == true: raw per-shard rows preserved (2)
    let full_opts = V2QueryOptions {
        full: true,
        ..V2QueryOptions::default()
    };
    let callers_full = execute_symbol_callers(&db, &ws, "encode_to_slice", &full_opts).unwrap();
    assert_eq!(callers_full["total"].as_u64(), Some(2));
}

#[test]
fn test_hazards_dedup_across_shards_and_disambiguators() {
    let ws = temp_dir("shard-dedup-hazards");
    fs::create_dir_all(ws.join("src")).unwrap();
    fs::write(ws.join("src/lib.rs"), "pub fn decode() {}\n").unwrap();

    let lib_edges = vec![make_edge(
        "default:demo:lib",
        SemanticRelationKind::ImplicitTry,
        "demo[77de]::{impl#10}::from_hex",
        "core[62e9]::result::Result<[u8; 4], demo[77de]::FromHexError>",
        "src/lib.rs",
        213,
    )];
    let test_edges = vec![make_edge(
        "default:demo:lib-test",
        SemanticRelationKind::ImplicitTry,
        "demo[fc23]::{impl#10}::from_hex",
        "core[62e9]::result::Result<[u8; 4], demo[fc23]::FromHexError>",
        "src/lib.rs",
        213,
    )];
    let db = write_snapshot(
        &ws,
        &[
            ("default:demo:lib", lib_edges),
            ("default:demo:lib-test", test_edges),
        ],
        Vec::new(),
        Vec::new(),
        Vec::new(),
        &[],
    );

    let hazards =
        execute_symbol_hazards(&db, &ws, "src/lib.rs", &V2QueryOptions::default()).unwrap();
    assert_eq!(
        hazards["totals"]["rows"].as_u64(),
        Some(1),
        "hazards: {hazards}"
    );
    let try_groups = hazards["mir_hazards"]["implicit_try"].as_array().unwrap();
    assert_eq!(try_groups.len(), 1);
    assert_eq!(try_groups[0]["count"].as_u64(), Some(1));
}

#[test]
fn test_extract_cfg_feature_gates_handles_attrs_and_not() {
    use parseltongue_core_row_types::{extract_cfg_feature_gates, scan_source_for_feature_cfgs};

    let src = r#"
#[cfg(feature = "alloc")]
/// Doc comment between cfg and impl
#[inline]
impl FromHex for Vec<u8> {}

#[cfg(all(feature = "serde", not(feature = "std")))]
pub fn no_std_serde() {}

pub fn ungated() {}
"#;
    assert_eq!(extract_cfg_feature_gates(src, 5), vec!["alloc"]);
    assert_eq!(extract_cfg_feature_gates(src, 8), vec!["serde"]);
    assert!(extract_cfg_feature_gates(src, 10).is_empty());

    let alloc_sites = scan_source_for_feature_cfgs(src, "alloc");
    assert_eq!(alloc_sites.len(), 1);
    assert_eq!(alloc_sites[0].line_start, 2);
    assert_eq!(alloc_sites[0].polarity, "requires_enabled");
    assert!(
        alloc_sites[0]
            .item_preview
            .contains("impl FromHex for Vec<u8>")
    );

    let std_sites = scan_source_for_feature_cfgs(src, "std");
    assert_eq!(std_sites.len(), 1);
    assert_eq!(std_sites[0].polarity, "disabled_when_enabled");
}

#[test]
fn test_impls_and_defs_attach_feature_gates_from_source() {
    let ws = temp_dir("cfg-feature-gates-meta");
    fs::create_dir_all(ws.join("src")).unwrap();
    fs::write(
        ws.join("src/lib.rs"),
        "#[cfg(feature = \"alloc\")]\npub fn encode() {}\n\n#[cfg(feature = \"alloc\")]\nimpl FromHex for Vec<u8> {}\n",
    )
    .unwrap();

    let symbols = vec![V2RaSymbolRecord {
        symbol_id: "demo::encode".to_string(),
        symbol_short: "encode".to_string(),
        module_path: "demo".to_string(),
        symbol_kind: "function".to_string(),
        signature: "pub fn encode()".to_string(),
        def_file: Some("src/lib.rs".to_string()),
        def_line: Some(2),
        ref_count: 1,
        evidence_source: "rust_analyzer_lsif".to_string(),
        origin: "workspace".to_string(),
    }];
    let impls = vec![V2TraitImplRecord {
        trait_name: "FromHex".to_string(),
        impl_type: "Vec<u8>".to_string(),
        impl_kind: V2ImplKind::Trait,
        impl_header: "impl FromHex for Vec<u8>".to_string(),
        file_path: "src/lib.rs".to_string(),
        line_start: 5,
        line_end: 5,
        overridden_methods: vec!["from_hex".to_string()],
        inherited_default_methods: Vec::new(),
        default_methods_status: V2DefaultMethodsStatus::Enumerated,
        evidence_source: "rustc_thir_verified".to_string(),
        impl_def_path: None,
        impl_generics: String::new(),
        where_clause: String::new(),
        is_blanket: false,
    }];
    let db = write_snapshot(&ws, &[], symbols, impls, Vec::new(), &[]);

    let defs = execute_symbol_defs(&db, &ws, "encode", &V2QueryOptions::default()).unwrap();
    assert_eq!(
        defs["definitions"][0]["feature_gates"],
        serde_json::json!(["alloc"])
    );

    let impl_res = execute_symbol_impls(&db, &ws, "FromHex", &V2QueryOptions::default()).unwrap();
    assert_eq!(
        impl_res["trait_impls"][0]["feature_gates"],
        serde_json::json!(["alloc"])
    );
}

#[test]
fn test_cfg_inactive_file_reports_file_active_false() {
    let ws = temp_dir("cfg-inactive-file");
    fs::create_dir_all(ws.join("src")).unwrap();
    fs::write(
        ws.join("src/lib.rs"),
        "#[cfg(feature = \"serde\")]\npub mod serde;\n",
    )
    .unwrap();
    fs::write(ws.join("src/serde.rs"), "pub fn ser() {}\n").unwrap();

    let diags = vec![diag(
        "src/lib.rs",
        1,
        V2RaDiagnosticSeverity::WeakWarning,
        "inactive_code",
        "code is inactive due to #[cfg] directives: feature = \"serde\" is disabled",
    )];
    let db = write_snapshot(&ws, &[], Vec::new(), Vec::new(), diags, &["src/serde.rs"]);

    let res =
        execute_cfg_status_query(&db, &ws, "src/serde.rs", &V2QueryOptions::default()).unwrap();
    assert_eq!(
        res["cfg_status"]["file_active"].as_bool(),
        Some(false),
        "res: {res}"
    );
    assert!(
        res["cfg_status"]["file_inactive_reason"]
            .as_str()
            .is_some_and(|s| !s.is_empty()),
        "expected file_inactive_reason in {res}"
    );
}

#[test]
fn test_cfg_feature_filter_lists_workspace_gates() {
    let ws = temp_dir("cfg-feature-scan");
    fs::create_dir_all(ws.join("src")).unwrap();
    fs::write(
        ws.join("src/lib.rs"),
        "#[cfg(feature = \"alloc\")]\npub fn encode() {}\n#[cfg(feature = \"serde\")]\npub mod serde;\n",
    )
    .unwrap();
    fs::write(
        ws.join("src/serde.rs"),
        "#[cfg(feature = \"alloc\")]\npub fn serialize() {}\n",
    )
    .unwrap();

    let db = write_snapshot(
        &ws,
        &[],
        Vec::new(),
        Vec::new(),
        Vec::new(),
        &["src/serde.rs"],
    );
    let opts = V2QueryOptions {
        feature_filter: Some("alloc".to_string()),
        limit: 0,
        ..V2QueryOptions::default()
    };
    let res = execute_cfg_status_query(&db, &ws, "", &opts).unwrap();
    assert_eq!(res["feature"].as_str(), Some("alloc"), "res: {res}");
    assert_eq!(res["feature_enabled_in_snapshot"].as_bool(), Some(true));
    assert_eq!(res["total"].as_u64(), Some(2));
    let sites = res["feature_sites"].as_array().unwrap();
    assert_eq!(sites.len(), 2);
}

#[test]
fn test_hazards_preserve_distinct_macro_array_counts_while_deduping_shards() {
    let ws = temp_dir("shard-dedup-macro-count");
    fs::create_dir_all(ws.join("src")).unwrap();
    fs::write(ws.join("src/lib.rs"), "pub fn decode() {}\n").unwrap();

    // 3 distinct macro array impls ([u8; 1], [u8; 2], [u8; 3]) duplicated across lib (FromHexError)
    // and lib-test (error::FromHexError) with the exact same macro owner string.
    let mut lib_edges = Vec::new();
    let mut test_edges = Vec::new();
    for n in [1, 2, 3] {
        lib_edges.push(make_edge(
            "default:demo:lib",
            SemanticRelationKind::ImplicitTry,
            "<impl at src/lib.rs:208:9: 208:36>::from_hex",
            &format!("<Result<[u8; {n}], FromHexError> as FromResidual<Result<!, FromHexError>>>::from_residual(copy _8)"),
            "src/lib.rs",
            213,
        ));
        test_edges.push(make_edge(
            "default:demo:lib-test",
            SemanticRelationKind::ImplicitTry,
            "<impl at src/lib.rs:208:9: 208:36>::from_hex",
            &format!("<Result<[u8; {n}], error::FromHexError> as FromResidual<Result<!, error::FromHexError>>>::from_residual(copy _8)"),
            "src/lib.rs",
            213,
        ));
    }
    let db = write_snapshot(
        &ws,
        &[
            ("default:demo:lib", lib_edges),
            ("default:demo:lib-test", test_edges),
        ],
        Vec::new(),
        Vec::new(),
        Vec::new(),
        &[],
    );

    let hazards =
        execute_symbol_hazards(&db, &ws, "src/lib.rs", &V2QueryOptions::default()).unwrap();
    let try_groups = hazards["mir_hazards"]["implicit_try"].as_array().unwrap();
    assert_eq!(
        try_groups.len(),
        1,
        "must collapse error::FromHexError & FromHexError into 1 group: {hazards}"
    );
    assert_eq!(
        try_groups[0]["count"].as_u64(),
        Some(3),
        "must preserve 3 distinct array sizes, not 1 or 6: {hazards}"
    );
    assert_eq!(hazards["totals"]["rows"].as_u64(), Some(3));
}

#[test]
fn test_cfg_feature_resolves_cargo_toml_default_transitive_features() {
    let ws = temp_dir("cfg-cargo-transitive");
    fs::create_dir_all(ws.join("src")).unwrap();
    fs::write(
        ws.join("Cargo.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n\n[features]\ndefault = [\"std\"]\nstd = [\"alloc\"]\nalloc = []\nserde = []\n",
    )
    .unwrap();
    fs::write(
        ws.join("src/lib.rs"),
        "#[cfg(feature = \"alloc\")]\npub fn encode() {}\n#[cfg(feature = \"serde\")]\npub mod serde;\n",
    )
    .unwrap();

    // Simulate snapshot indexed with default features and empty effective_features_json (like `hex`)
    let db_path = ws.join(".parseltongue").join("graph.duckdb");
    fs::create_dir_all(db_path.parent().unwrap()).unwrap();
    let mut store = V2IndexedAdjacencyStore::new();
    store.upsert_index_metadata_record(V2IndexMetadataRecord {
        features_csv: "default".into(),
        file_stamp: compute_workspace_file_stamp(&ws).unwrap(),
        rustc_version: "rustc 1.100.0".into(),
        git_rev: None,
        index_attempt_id: "a1".into(),
        indexed_at_epoch_ms: 1000,
        cbm_indexed: true,
        freshness: SnapshotFreshnessState::Current,
        available_features_json: r#"["alloc","serde","std"]"#.into(),
        indexed_packages_csv: "demo".into(),
        cbm_project_name: None,
        ra_lsif_status: "ok".into(),
        ra_diagnostics_status: "ok".into(),
        manifest_mtime_ns: 0,
        inactive_code_files_json: "[]".into(),
        target_coverage_json: r#"[{"kind":"lib","name":"demo","status":"indexed"}]"#.into(),
        effective_features_json: "[]".into(),
        include_tests: true,
    });
    store.persist_indexed_dataset_snapshot(&db_path).unwrap();

    let alloc_res = execute_cfg_status_query(
        &db_path,
        &ws,
        "",
        &V2QueryOptions {
            feature_filter: Some("alloc".into()),
            ..V2QueryOptions::default()
        },
    )
    .unwrap();
    assert_eq!(
        alloc_res["feature_enabled_in_snapshot"].as_bool(),
        Some(true),
        "default -> std -> alloc must be enabled: {alloc_res}"
    );
    assert_eq!(
        alloc_res["feature_sites"][0]["active_in_snapshot"].as_bool(),
        Some(true)
    );

    let serde_res = execute_cfg_status_query(
        &db_path,
        &ws,
        "",
        &V2QueryOptions {
            feature_filter: Some("serde".into()),
            ..V2QueryOptions::default()
        },
    )
    .unwrap();
    assert_eq!(
        serde_res["feature_enabled_in_snapshot"].as_bool(),
        Some(false)
    );
    assert_eq!(
        serde_res["feature_sites"][0]["active_in_snapshot"].as_bool(),
        Some(false)
    );
}

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use duckdb::Connection;
use parseltongue_core_row_types::{
    BuildConfigIdentityKey, EvidenceProvenanceKind, SemanticRelationKind, SnapshotFreshnessState,
    V2CooldownEvaluationResult, V2IndexMetadataRecord, V2RaDiagnosticRecord,
    V2RaDiagnosticSeverity, V2SemanticEdgeRecord, V2SourceSpanRange, WorkspaceFileStamp,
};
use parseltongue_table_store_traits::{V2AdjacencyQueryPort, V2AdjacencyWritePort};
use parseltongue_v2_rustc_adapter::{
    RustcThirMirCollector, V2IndexedAdjacencyStore, collect_workspace_rs_files,
    evaluate_reindex_cooldown_gate,
};
use std::fs;
use std::path::PathBuf;

fn temp_test_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pt-v204-cp1-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn sample_edge(build_cfg: &str, file: &str, line: u32) -> V2SemanticEdgeRecord {
    V2SemanticEdgeRecord {
        build_config: BuildConfigIdentityKey(build_cfg.to_string()),
        relation: SemanticRelationKind::DirectFnDefCall,
        owner: "demo::caller".to_string(),
        target: "demo::callee".to_string(),
        span: V2SourceSpanRange {
            relative_file_path: file.to_string(),
            line_columns: [line, 1, line, 10],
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
    }
}

fn sample_meta(
    features: &str,
    stamp: WorkspaceFileStamp,
    ts_ms: u64,
    manifest_ns: u128,
) -> V2IndexMetadataRecord {
    V2IndexMetadataRecord {
        features_csv: features.to_string(),
        file_stamp: stamp,
        rustc_version: "rustc 1.100.0".to_string(),
        git_rev: None,
        index_attempt_id: "att-1".to_string(),
        indexed_at_epoch_ms: ts_ms,
        cbm_indexed: true,
        freshness: SnapshotFreshnessState::Current,
        available_features_json: "[\"otel\"]".to_string(),
        indexed_packages_csv: String::new(),
        cbm_project_name: Some("demo-proj".to_string()),
        ra_lsif_status: "ok".to_string(),
        ra_diagnostics_status: "ok".to_string(),
        manifest_mtime_ns: manifest_ns,
        inactive_code_files_json: "[]".to_string(),
        target_coverage_json: "[]".to_string(),
        effective_features_json: "[]".to_string(),
        include_tests: false,
    }
}

#[test]
fn test_create_unconditional_empty_tables() {
    let dir = temp_test_dir("empty-tables");
    let db = dir.join("graph.duckdb");
    let store = V2IndexedAdjacencyStore::new();
    store
        .persist_indexed_dataset_snapshot(&db)
        .expect("persist");
    let conn = Connection::open(&db).expect("open");
    for table in [
        "v2_edges",
        "v2_index_metadata",
        "v2_ra_symbols",
        "v2_ra_references",
        "v2_diagnostics",
        "v2_trait_impls",
        "v2_call_edges",
        "v2_mir_control_flow",
    ] {
        let count: i64 = conn
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
            .unwrap_or_else(|e| panic!("table/view {table} must exist unconditionally: {e}"));
        assert_eq!(count, 0);
    }
    for removed in [
        "v2_build_coverage",
        "v2_workspace_files",
        "v2_ra_diagnostics",
    ] {
        assert!(
            conn.prepare(&format!("SELECT 1 FROM {removed}")).is_err(),
            "legacy table/view {removed} must NOT exist in strict 6-table schema"
        );
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_persist_unified_diagnostics_sources() {
    let dir = temp_test_dir("unified-diags");
    let db = dir.join("graph.duckdb");
    let mut store = V2IndexedAdjacencyStore::new();
    store.set_ra_diagnostics(vec![V2RaDiagnosticRecord {
        crate_name: "demo".to_string(),
        file_path: "src/lib.rs".to_string(),
        line_start: 10,
        line_end: 10,
        col_start: 1,
        severity: V2RaDiagnosticSeverity::WeakWarning,
        code: "inactive_code".to_string(),
        code_source: "ra_lint".to_string(),
        severity_rank: 3,
        message: "code is inactive".to_string(),
        evidence_source: "rust_analyzer".to_string(),
    }]);
    store.append_diagnostic_records(vec![V2RaDiagnosticRecord {
        crate_name: "demo".to_string(),
        file_path: "src/lib.rs".to_string(),
        line_start: 22,
        line_end: 22,
        col_start: 5,
        severity: V2RaDiagnosticSeverity::Error,
        code: "E0382".to_string(),
        code_source: "rustc_error".to_string(),
        severity_rank: 1,
        message: "use of moved value".to_string(),
        evidence_source: "rustc".to_string(),
    }]);
    store
        .persist_indexed_dataset_snapshot(&db)
        .expect("persist");
    let conn = Connection::open(&db).expect("open");
    let total: i64 = conn
        .query_row("SELECT COUNT(*) FROM v2_diagnostics", [], |r| r.get(0))
        .expect("v2_diagnostics");
    let ra_only: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM v2_diagnostics WHERE evidence_source = 'rust_analyzer'",
            [],
            |r| r.get(0),
        )
        .expect("v2_diagnostics ra_only");
    assert_eq!(total, 2);
    assert_eq!(ra_only, 1);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_drop_stale_feature_shards() {
    let mut store = V2IndexedAdjacencyStore::new();
    let stamp_a = WorkspaceFileStamp {
        file_count: 2,
        max_mtime_ns: 100,
        total_bytes: 500,
    };
    let stamp_b = WorkspaceFileStamp {
        file_count: 2,
        max_mtime_ns: 200,
        total_bytes: 510,
    };
    store
        .replace_build_config_edges(
            &BuildConfigIdentityKey("default:demo:lib".into()),
            "demo",
            vec![sample_edge("default:demo:lib", "src/lib.rs", 5)],
        )
        .expect("def");
    store
        .replace_build_config_edges(
            &BuildConfigIdentityKey("otel:demo:lib".into()),
            "demo",
            vec![sample_edge("otel:demo:lib", "src/lib.rs", 9)],
        )
        .expect("otel");
    store.upsert_index_metadata_record(sample_meta("default", stamp_a.clone(), 1000, 10));
    store.upsert_index_metadata_record(sample_meta("otel", stamp_a, 1000, 10));

    let dropped = store.drop_stale_feature_shards(&stamp_b, "default");
    assert_eq!(dropped, vec!["otel".to_string()]);
    assert_eq!(store.query_build_coverage_summary().expect("cov").len(), 1);
}

#[test]
fn test_enforce_cooldown_gate_policy() {
    let stamp_a = WorkspaceFileStamp {
        file_count: 2,
        max_mtime_ns: 100,
        total_bytes: 500,
    };
    let stamp_b = WorkspaceFileStamp {
        file_count: 2,
        max_mtime_ns: 200,
        total_bytes: 510,
    };
    let meta = sample_meta("default", stamp_a, 1_000_000, 50);

    // Inside 180s cooldown with .rs edit -> SkipCooldown
    let res = evaluate_reindex_cooldown_gate(
        Some(&meta),
        &stamp_b,
        50,
        1_060_000,
        180,
        false,
        vec!["src/lib.rs".into()],
    );
    assert!(matches!(
        res,
        V2CooldownEvaluationResult::SkipCooldown {
            age_secs: 60,
            next_reindex_in_secs: 120,
            ..
        }
    ));

    // After 180s elapsed -> RunIndex
    let res_ok = evaluate_reindex_cooldown_gate(
        Some(&meta),
        &stamp_b,
        50,
        1_181_000,
        180,
        false,
        vec!["src/lib.rs".into()],
    );
    assert_eq!(res_ok, V2CooldownEvaluationResult::RunIndex);

    // Cargo.toml/Cargo.lock mtime changed -> bypasses cooldown immediately
    let res_manifest = evaluate_reindex_cooldown_gate(
        Some(&meta),
        &stamp_b,
        99,
        1_010_000,
        180,
        false,
        vec!["Cargo.toml".into()],
    );
    assert_eq!(res_manifest, V2CooldownEvaluationResult::RunIndex);

    // --force -> bypasses cooldown immediately
    let res_force = evaluate_reindex_cooldown_gate(
        Some(&meta),
        &stamp_b,
        50,
        1_010_000,
        180,
        true,
        vec!["src/lib.rs".into()],
    );
    assert_eq!(res_force, V2CooldownEvaluationResult::RunIndex);
}

#[test]
fn test_parse_rustc_json_diagnostics() {
    let sample_json = r#"{"reason":"compiler-message","package_id":"demo 0.1.0","target":{"name":"demo"},"message":{"rendered":"error[E0382]: borrow of moved value","code":{"code":"E0382"},"level":"error","message":"borrow of moved value: `buf`","spans":[{"file_name":"src/lib.rs","line_start":14,"line_end":14,"column_start":9,"is_primary":true}]}}"#;
    let diags = RustcThirMirCollector::parse_rustc_json_diagnostics(sample_json);
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, "E0382");
    assert_eq!(diags[0].file_path, "src/lib.rs");
    assert_eq!(diags[0].line_start, 14);
    assert_eq!(diags[0].evidence_source, "rustc");
}

#[test]
fn test_extract_features_and_files() {
    let mini =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../test-fixtures/fixture-3/mini-redis");
    let collector = RustcThirMirCollector::new(&mini, std::env::temp_dir().join("pt-v204-meta"));
    let feats = collector.discover_workspace_features().expect("features");
    assert!(feats.iter().any(|f| f == "otel"));
    let rs_files = collect_workspace_rs_files(&mini).expect("rs files");
    assert!(rs_files.iter().any(|p| p == "src/bin/server.rs"));

    let dir = temp_test_dir("ws-files");
    let db = dir.join("graph.duckdb");
    let mut store = V2IndexedAdjacencyStore::new();
    let mut meta = sample_meta(
        "",
        WorkspaceFileStamp {
            file_count: 1,
            max_mtime_ns: 10,
            total_bytes: 100,
        },
        1000,
        0,
    );
    meta.inactive_code_files_json = "[\"src/serde_bridge.rs\"]".to_string();
    store.upsert_index_metadata_record(meta);
    store
        .persist_indexed_dataset_snapshot(&db)
        .expect("persist");
    let reloaded = V2IndexedAdjacencyStore::load_indexed_dataset_snapshot(&db).expect("reload");
    assert_eq!(reloaded.index_metadata_records().len(), 1);
    assert_eq!(
        reloaded.index_metadata_records()[0].inactive_code_files_json,
        "[\"src/serde_bridge.rs\"]"
    );
    let _ = fs::remove_dir_all(&dir);
}

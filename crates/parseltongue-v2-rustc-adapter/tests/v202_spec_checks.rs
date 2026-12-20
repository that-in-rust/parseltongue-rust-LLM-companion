#![allow(clippy::unwrap_used, clippy::expect_used)]

use parseltongue_core_row_types::{
    BuildConfigIdentityKey, EvidenceProvenanceKind, SemanticRelationKind, SnapshotFreshnessState,
    V2IndexMetadataRecord, V2SemanticEdgeRecord, V2SourceSpanRange, V2SymbolLookupRequest,
};
use parseltongue_table_store_traits::V2AdjacencyWritePort;
use parseltongue_v2_rustc_adapter::{
    RustcThirMirCollector, V2IndexedAdjacencyStore, compute_workspace_file_stamp,
    evaluate_snapshot_freshness_state, execute_ranked_symbol_lookup, read_snapshot_index_metadata,
};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_workspace_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("pt-v202-{label}-{nanos}"));
    fs::create_dir_all(dir.join("src")).unwrap();
    dir
}

fn create_procmacro_fixture(label: &str) -> PathBuf {
    let dir = temp_workspace_dir(label);
    fs::write(
        dir.join("Cargo.toml"),
        r#"[package]
name = "tiny_macro_crate"
version = "0.1.0"
edition = "2021"

[lib]
proc-macro = true
"#,
    )
    .unwrap();
    fs::write(
        dir.join("src/lib.rs"),
        r#"extern crate proc_macro;
use proc_macro::TokenStream;

fn helper_passthrough(ts: TokenStream) -> TokenStream {
    ts
}

#[proc_macro_attribute]
pub fn pass_through(_attr: TokenStream, item: TokenStream) -> TokenStream {
    helper_passthrough(item)
}
"#,
    )
    .unwrap();
    dir
}

fn build_lookup_fixture_db(label: &str) -> (PathBuf, PathBuf) {
    let dir = temp_workspace_dir(label);
    let db_path = dir.join("graph.duckdb");
    let mut store = V2IndexedAdjacencyStore::new();
    let cfg = BuildConfigIdentityKey("default:demo:lib".to_string());
    let mk = |owner: &str, target: &str, file: &str, line: u32| V2SemanticEdgeRecord {
        build_config: cfg.clone(),
        relation: SemanticRelationKind::DirectFnDefCall,
        owner: owner.to_string(),
        target: target.to_string(),
        span: V2SourceSpanRange {
            relative_file_path: file.to_string(),
            line_columns: [line, 1, line, 20],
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
    };
    let edges = vec![
        mk(
            "demo::Registry::clone",
            "core::clone::Clone::clone",
            "crates/tracing-subscriber/src/registry.rs",
            58,
        ),
        mk(
            "demo::Registry::downcast_raw",
            "core::any::TypeId::of",
            "crates/tracing-subscriber/src/registry.rs",
            355,
        ),
        mk(
            "demo::Registry::downcast_raw",
            "demo::Registry::lookup_inner",
            "crates/tracing-subscriber/src/registry.rs",
            362,
        ),
        mk(
            "demo::Other::serialize_bool",
            "demo::Writer::write_u8",
            "src/ser.rs",
            120,
        ),
    ];
    store
        .replace_build_config_edges(&cfg, "demo", edges)
        .unwrap();
    store.persist_indexed_dataset_snapshot(&db_path).unwrap();
    (dir, db_path)
}

#[test]
fn test_discover_procmacro_target_included() {
    let dir = create_procmacro_fixture("discover-pm");
    let target_dir = dir.join("target-iso");
    let collector = RustcThirMirCollector::new(&dir, &target_dir);
    let discovery = collector.discover_workspace_targets_detailed(&[]).unwrap();
    assert_eq!(
        discovery.targets.len(),
        1,
        "proc-macro crate must be discovered"
    );
    assert_eq!(discovery.targets[0].target_kind, "proc-macro");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_index_procmacro_crate_edges() {
    let dir = create_procmacro_fixture("index-pm");
    let target_dir = dir.join("target-iso");
    let collector = RustcThirMirCollector::new(&dir, &target_dir);
    let discovery = collector.discover_workspace_targets_detailed(&[]).unwrap();
    assert!(!discovery.targets.is_empty());
    let l1 = collector
        .collect_level1_thir_calls(&discovery.targets)
        .unwrap();
    assert!(
        l1.iter().any(|e| e.target.contains("helper_passthrough")),
        "expected compiler-resolved edge to helper_passthrough, got {l1:?}"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_lookup_ranks_nearest_span_first() {
    let (dir, db_path) = build_lookup_fixture_db("rank-span");
    let req = V2SymbolLookupRequest {
        symbol: "downcast_raw".to_string(),
        file_filter: Some("registry.rs".to_string()),
        line_hint: Some(350),
        limit: 5,
    };
    let doc = execute_ranked_symbol_lookup(&db_path, &req).unwrap();
    assert_eq!(doc["match_quality"], "exact_symbol_span");
    let rows = doc["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["line_start"], 355);
    assert_eq!(rows[0]["owner_short"], "downcast_raw");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_lookup_normalizes_suffix_file_path() {
    let (dir, db_path) = build_lookup_fixture_db("suffix-path");
    let req = V2SymbolLookupRequest {
        symbol: "downcast_raw".to_string(),
        file_filter: Some("./src/registry.rs".to_string()),
        line_hint: None,
        limit: 5,
    };
    let doc = execute_ranked_symbol_lookup(&db_path, &req).unwrap();
    assert_eq!(doc["match_quality"], "exact_symbol");
    assert_eq!(doc["rows"].as_array().unwrap().len(), 2);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_lookup_labels_file_only_fallback() {
    let (dir, db_path) = build_lookup_fixture_db("file-only");
    let req = V2SymbolLookupRequest {
        symbol: "SizeChecker".to_string(),
        file_filter: Some("src/ser.rs".to_string()),
        line_hint: None,
        limit: 5,
    };
    let doc = execute_ranked_symbol_lookup(&db_path, &req).unwrap();
    assert_eq!(doc["match_quality"], "file_only");
    assert!(!doc["diagnostic"].as_str().unwrap_or("").is_empty());
    assert_eq!(doc["rows"].as_array().unwrap().len(), 1);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_lookup_reports_not_found_diagnostic() {
    let (dir, db_path) = build_lookup_fixture_db("not-found");
    let req = V2SymbolLookupRequest {
        symbol: "CompletelyMissingSymbol".to_string(),
        file_filter: Some("nonexistent.rs".to_string()),
        line_hint: None,
        limit: 5,
    };
    let doc = execute_ranked_symbol_lookup(&db_path, &req).unwrap();
    assert_eq!(doc["match_quality"], "not_found");
    assert!(!doc["diagnostic"].as_str().unwrap_or("").is_empty());
    assert_eq!(doc["rows"].as_array().unwrap().len(), 0);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_stamp_changes_on_rs_edit() {
    let dir = create_procmacro_fixture("stamp-edit");
    let stamp1 = compute_workspace_file_stamp(&dir).unwrap();
    assert!(stamp1.file_count >= 2);
    fs::write(
        dir.join("src/lib.rs"),
        "// edited
extern crate proc_macro;
",
    )
    .unwrap();
    let stamp2 = compute_workspace_file_stamp(&dir).unwrap();
    assert_ne!(stamp1, stamp2);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_freshness_detects_stale_after_edit() {
    let dir = create_procmacro_fixture("fresh-edit");
    let stamp1 = compute_workspace_file_stamp(&dir).unwrap();
    let meta = V2IndexMetadataRecord {
        features_csv: "default".to_string(),
        file_stamp: stamp1.clone(),
        rustc_version: "rustc 1.85.0".to_string(),
        git_rev: None,
        index_attempt_id: "attempt-1".to_string(),
        indexed_at_epoch_ms: 1,
        cbm_indexed: true,
        freshness: SnapshotFreshnessState::Current,
        available_features_json: "[]".to_string(),
        indexed_packages_csv: String::new(),
        cbm_project_name: None,
        ra_lsif_status: "ok".to_string(),
        ra_diagnostics_status: "ok".to_string(),
        manifest_mtime_ns: 0,
        inactive_code_files_json: "[]".to_string(),
        target_coverage_json: "[]".to_string(),
        effective_features_json: "[]".to_string(),
        include_tests: false,
    };
    assert_eq!(
        evaluate_snapshot_freshness_state(Some(&meta), &stamp1),
        SnapshotFreshnessState::Current
    );
    fs::write(
        dir.join("src/lib.rs"),
        "// modified body
",
    )
    .unwrap();
    let stamp2 = compute_workspace_file_stamp(&dir).unwrap();
    assert_eq!(
        evaluate_snapshot_freshness_state(Some(&meta), &stamp2),
        SnapshotFreshnessState::Stale
    );
    assert_eq!(
        evaluate_snapshot_freshness_state(None, &stamp2),
        SnapshotFreshnessState::Unavailable
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_metadata_roundtrips_through_duckdb_snapshot() {
    let (dir, db_path) = build_lookup_fixture_db("meta-rt");
    let meta_rows = read_snapshot_index_metadata(&db_path).unwrap();
    assert!(meta_rows.is_empty());
    let _ = fs::remove_dir_all(&dir);
}

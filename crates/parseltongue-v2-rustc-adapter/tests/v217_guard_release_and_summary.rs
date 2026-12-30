//! REQ-RUST-280.1: surface negative_guard_released_before_call and readable hazard_summary.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use parseltongue_core_row_types::{
    BuildConfigIdentityKey, EvidenceProvenanceKind, SemanticRelationKind, SnapshotFreshnessState,
    V2IndexMetadataRecord, V2SemanticEdgeRecord, V2SourceSpanRange,
};
use parseltongue_table_store_traits::V2AdjacencyWritePort;
use parseltongue_v2_rustc_adapter::{
    V2IndexedAdjacencyStore, V2QueryOptions, compute_workspace_file_stamp, execute_symbol_hazards,
    execute_unified_symbol_inspect_with_options,
};
use std::path::Path;

fn edge(
    relation: SemanticRelationKind,
    line: u32,
    target: &str,
    guards: Vec<String>,
) -> V2SemanticEdgeRecord {
    V2SemanticEdgeRecord {
        build_config: BuildConfigIdentityKey("default:demo:lib".to_string()),
        relation,
        owner: "demo::Db::set".to_string(),
        target: target.to_string(),
        span: V2SourceSpanRange {
            relative_file_path: "src/db.rs".to_string(),
            line_columns: [line, 5, line, 25],
            byte_range: Some([0, 20]),
        },
        evidence_source: EvidenceProvenanceKind::RustcMir,
        from_hir_call: None,
        syntax_context: None,
        detail_label: (relation == SemanticRelationKind::UnwindCleanup)
            .then(|| "guard".to_string()),
        secondary_type: None,
        basic_block: Some("bb1".to_string()),
        local_slot: None,
        guard_types: guards,
    }
}

fn seed_snapshot(dir: &Path) -> std::path::PathBuf {
    let db = dir.join(".parseltongue").join("graph.duckdb");
    std::fs::create_dir_all(db.parent().unwrap()).unwrap();
    let mut store = V2IndexedAdjacencyStore::new();
    let bc = BuildConfigIdentityKey("default:demo:lib".to_string());
    store
        .replace_build_config_edges(
            &bc,
            "demo",
            vec![
                edge(
                    SemanticRelationKind::PanicAbort,
                    159,
                    "core::result::Result::unwrap",
                    vec![],
                ),
                edge(
                    SemanticRelationKind::LiveGuardAtCall,
                    184,
                    "std::collections::HashMap::insert",
                    vec!["std::sync::MutexGuard<'_, State>".to_string()],
                ),
                edge(
                    SemanticRelationKind::NegativeGuardReleasedBeforeCall,
                    217,
                    "tokio::sync::Notify::notify_one",
                    vec![],
                ),
                edge(
                    SemanticRelationKind::UnwindCleanup,
                    219,
                    "std::sync::MutexGuard<'_, State>",
                    vec![],
                ),
            ],
        )
        .unwrap();
    let file_stamp = compute_workspace_file_stamp(dir).unwrap();
    store.upsert_index_metadata_record(V2IndexMetadataRecord {
        features_csv: String::new(),
        file_stamp,
        rustc_version: "rustc 1.100.0".to_string(),
        git_rev: Some("HEAD".to_string()),
        index_attempt_id: "test-v217".to_string(),
        indexed_at_epoch_ms: 1,
        cbm_indexed: true,
        freshness: SnapshotFreshnessState::Current,
        available_features_json: "[]".to_string(),
        indexed_packages_csv: "demo".to_string(),
        cbm_project_name: Some("demo-project".to_string()),
        ra_lsif_status: "ok".to_string(),
        ra_diagnostics_status: "ok".to_string(),
        manifest_mtime_ns: 1,
        inactive_code_files_json: "[]".to_string(),
        target_coverage_json: "[]".to_string(),
        effective_features_json: "{}".to_string(),
        include_tests: false,
    });
    store.persist_indexed_dataset_snapshot(&db).unwrap();
    db
}

#[test]
fn req_rust_280_1_surfaces_released_guards_and_readable_summary() {
    let tmp = tempfile::tempdir().unwrap();
    let db = seed_snapshot(tmp.path());

    let res = execute_symbol_hazards(&db, tmp.path(), "Db::set", &V2QueryOptions::default())
        .expect("hazards query should succeed");

    let released = res["mir_hazards"]["lock_guards_released"]
        .as_array()
        .expect("lock_guards_released bucket must be present");
    assert_eq!(released.len(), 1);
    assert_eq!(
        released[0]["relation"],
        "negative_guard_released_before_call"
    );
    assert_eq!(released[0]["line_start"], 217);
    assert!(
        released[0]["target"]
            .as_str()
            .unwrap()
            .contains("notify_one")
    );

    let summary = res["hazard_summary"]
        .as_array()
        .expect("hazard_summary must be present");
    assert!(
        summary
            .iter()
            .filter_map(|v| v.as_str())
            .any(|line| line.contains("released")
                && line.contains("217")
                && line.contains("notify_one")),
        "expected readable summary line for guard release, got: {summary:?}"
    );

    let guard_only = execute_symbol_hazards(
        &db,
        tmp.path(),
        "Db::set",
        &V2QueryOptions {
            kind_filter: Some("guard".to_string()),
            ..V2QueryOptions::default()
        },
    )
    .expect("--kind guard should succeed");
    assert_eq!(
        guard_only["mir_hazards"]["lock_guards_held"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        guard_only["mir_hazards"]["lock_guards_released"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    let card = execute_unified_symbol_inspect_with_options(
        &db,
        tmp.path(),
        "Db::set",
        &V2QueryOptions::default(),
    )
    .expect("inspect should succeed");
    assert_eq!(
        card["mir_hazards"]["lock_guards_released"]
            .as_array()
            .expect("inspect must include lock_guards_released")
            .len(),
        1
    );
    assert!(
        card["mir_hazards"]["hazard_summary"]
            .as_array()
            .is_some_and(|s| !s.is_empty()),
        "inspect must include mir_hazards.hazard_summary"
    );
}

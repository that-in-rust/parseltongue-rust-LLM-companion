#![allow(clippy::unwrap_used, clippy::expect_used)]

use parseltongue_core_row_types::{
    BuildConfigIdentityKey, EvidenceProvenanceKind, SemanticRelationKind, V2SemanticEdgeRecord,
    V2SourceSpanRange,
};
use parseltongue_table_store_traits::{
    V2AdjacencyQueryPort, V2AdjacencyWritePort, V2OverlayDiagnosticPort,
};
use parseltongue_v2_rustc_adapter::{
    RustAnalyzerExternalOverlay, V2IndexedAdjacencyStore, V2QueryExitCode, execute_v2_offline_query,
};
use std::path::{Path, PathBuf};
use std::time::Instant;

fn fixture3_mini_redis_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../test-fixtures/fixture-3/mini-redis")
}

fn copy_dir_skip_target(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    for entry in std::fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        if name == "target" || name == ".git" {
            continue;
        }
        let from = entry.path();
        let to = dst.join(name);
        if from.is_dir() {
            copy_dir_skip_target(&from, &to);
        } else {
            std::fs::copy(&from, &to).unwrap();
        }
    }
}

fn make_broken_mini_redis(needle: &str, replacement: &str) -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    copy_dir_skip_target(&fixture3_mini_redis_root(), tmp.path());
    let db_rs = tmp.path().join("src/db.rs");
    let orig = std::fs::read_to_string(&db_rs).unwrap();
    assert!(orig.contains(needle), "needle not found in src/db.rs");
    std::fs::write(&db_rs, orig.replacen(needle, replacement, 1)).unwrap();
    tmp
}

#[test]
fn test_extract_overlay_edges_syntax() {
    let broken = make_broken_mini_redis(
        "let mut state = self.shared.state.lock().unwrap();",
        "let mut state = self.shared.state.lock().unwrap() // D02 B1 syntax fault",
    );
    let overlay = RustAnalyzerExternalOverlay::new();
    let cfg = BuildConfigIdentityKey("default:mini-redis:lib".to_string());
    let res = overlay
        .collect_broken_workspace_overlay_edges(broken.path(), &cfg)
        .expect("rust-analyzer overlay must succeed on syntax-broken crate");

    assert!(
        !res.edges.is_empty(),
        "expected >0 ra-hir edges on B1 syntax fault"
    );
    assert!(
        res.edges
            .iter()
            .all(|e| e.evidence_source == EvidenceProvenanceKind::RustAnalyzerHir),
        "all overlay edges must carry evidence_source = ra-hir"
    );
    assert!(
        res.edges
            .iter()
            .all(|e| e.relation == SemanticRelationKind::DirectFnDefCall),
        "overlay must not invent L2 MIR relations"
    );
    assert!(
        res.edges.iter().all(|e| e
            .detail_label
            .as_deref()
            .unwrap_or("")
            .contains("level2=unavailable")),
        "overlay edges must explicitly mark level2=unavailable"
    );
}

#[test]
fn test_extract_overlay_edges_typecheck() {
    let broken_b2 = make_broken_mini_redis(
        "let mut state = self.shared.state.lock().unwrap();",
        r#"let wrong_type: u64 = "not_a_number";
        let mut state = self.shared.state.lock().unwrap();"#,
    );
    let broken_b3 = make_broken_mini_redis(
        "let mut state = self.shared.state.lock().unwrap();",
        r#"let moved_key = key.clone();
        drop(moved_key);
        let _use_after_move = moved_key.len();
        let mut state = self.shared.state.lock().unwrap();"#,
    );
    let overlay = RustAnalyzerExternalOverlay::new();
    let cfg = BuildConfigIdentityKey("default:mini-redis:lib".to_string());

    let res_b2 = overlay
        .collect_broken_workspace_overlay_edges(broken_b2.path(), &cfg)
        .expect("rust-analyzer overlay must succeed on B2 E0308 type fault");
    let res_b3 = overlay
        .collect_broken_workspace_overlay_edges(broken_b3.path(), &cfg)
        .expect("rust-analyzer overlay must succeed on B3 E0382 borrowck fault");

    assert!(
        !res_b2.edges.is_empty(),
        "expected >0 ra-hir edges on B2 type fault"
    );
    assert!(
        !res_b3.edges.is_empty(),
        "expected >0 ra-hir edges on B3 borrowck fault"
    );
}

#[test]
fn test_preserve_clean_shards_mixed() {
    let mut store = V2IndexedAdjacencyStore::new();
    let clean_cfg = BuildConfigIdentityKey("default:clean-crate:lib".to_string());
    let broken_cfg = BuildConfigIdentityKey("default:broken-crate:lib".to_string());

    let clean_edge = V2SemanticEdgeRecord {
        build_config: clean_cfg.clone(),
        relation: SemanticRelationKind::DirectFnDefCall,
        owner: "clean_crate::run".to_string(),
        target: "clean_crate::helper".to_string(),
        span: V2SourceSpanRange {
            relative_file_path: "crates/clean/src/lib.rs".to_string(),
            line_columns: [10, 4, 10, 12],
            byte_range: None,
        },
        evidence_source: EvidenceProvenanceKind::RustcThir,
        from_hir_call: Some(true),
        syntax_context: None,
        detail_label: None,
        secondary_type: None,
        basic_block: None,
        local_slot: None,
        guard_types: Vec::new(),
    };
    let broken_edge = V2SemanticEdgeRecord {
        build_config: broken_cfg.clone(),
        relation: SemanticRelationKind::DirectFnDefCall,
        owner: "broken_crate::main".to_string(),
        target: "clean_crate::run".to_string(),
        span: V2SourceSpanRange {
            relative_file_path: "crates/broken/src/main.rs".to_string(),
            line_columns: [4, 4, 4, 10],
            byte_range: None,
        },
        evidence_source: EvidenceProvenanceKind::RustAnalyzerHir,
        from_hir_call: None,
        syntax_context: None,
        detail_label: Some("ra_lsif_broken_overlay;level2=unavailable".to_string()),
        secondary_type: None,
        basic_block: None,
        local_slot: None,
        guard_types: Vec::new(),
    };

    store
        .replace_build_config_edges(&clean_cfg, "clean-crate", vec![clean_edge])
        .unwrap();
    store
        .replace_build_config_edges(&broken_cfg, "broken-crate", vec![broken_edge])
        .unwrap();

    // Mark clean shard as prior-build and verify provenance transition
    assert!(store.mark_shard_as_prior_build(&clean_cfg, "clean-crate"));
    let coverage = store.query_build_coverage_summary().unwrap();
    assert_eq!(coverage.len(), 2);
    assert!(coverage.iter().any(|c| c.crate_name == "clean-crate"
        && c.evidence_source == EvidenceProvenanceKind::PriorBuildSnapshot));
    assert!(coverage.iter().any(|c| c.crate_name == "broken-crate"
        && c.evidence_source == EvidenceProvenanceKind::RustAnalyzerHir));
}

#[test]
fn test_preserve_snapshot_failure_nondestructive() {
    let tmp = tempfile::tempdir().unwrap();
    let db_path = tmp.path().join("existing.duckdb");
    let cfg = BuildConfigIdentityKey("default:mini-redis:lib".to_string());

    let mut initial = V2IndexedAdjacencyStore::new();
    initial
        .replace_build_config_edges(
            &cfg,
            "mini-redis",
            vec![V2SemanticEdgeRecord {
                build_config: cfg.clone(),
                relation: SemanticRelationKind::DirectFnDefCall,
                owner: "mini_redis::db::Db::get".to_string(),
                target: "std::collections::HashMap::get".to_string(),
                span: V2SourceSpanRange {
                    relative_file_path: "src/db.rs".to_string(),
                    line_columns: [150, 8, 150, 20],
                    byte_range: None,
                },
                evidence_source: EvidenceProvenanceKind::RustcThir,
                from_hir_call: Some(true),
                syntax_context: None,
                detail_label: None,
                secondary_type: None,
                basic_block: None,
                local_slot: None,
                guard_types: Vec::new(),
            }],
        )
        .unwrap();
    initial.persist_indexed_dataset_snapshot(&db_path).unwrap();

    // Reload and mark shard as prior-build (simulating failed rustc + 0 RA recovery)
    let mut reloaded = V2IndexedAdjacencyStore::load_indexed_dataset_snapshot(&db_path).unwrap();
    assert!(reloaded.mark_shard_as_prior_build(&cfg, "mini-redis"));
    reloaded.persist_indexed_dataset_snapshot(&db_path).unwrap();

    let verified = V2IndexedAdjacencyStore::load_indexed_dataset_snapshot(&db_path).unwrap();
    assert_eq!(verified.total_edge_count(), 1);
    let cov = verified.query_build_coverage_summary().unwrap();
    assert_eq!(
        cov[0].evidence_source,
        EvidenceProvenanceKind::PriorBuildSnapshot
    );
}

#[test]
fn test_query_overlay_edges_offline() {
    let broken = make_broken_mini_redis(
        "let mut state = self.shared.state.lock().unwrap();",
        "let mut state = self.shared.state.lock().unwrap() // broken",
    );
    let overlay = RustAnalyzerExternalOverlay::new();
    let cfg = BuildConfigIdentityKey("default:mini-redis:lib".to_string());
    let res = overlay
        .collect_broken_workspace_overlay_edges(broken.path(), &cfg)
        .unwrap();
    assert!(!res.edges.is_empty());

    let tmp = tempfile::tempdir().unwrap();
    let db_path = tmp.path().join("broken-overlay.duckdb");
    let mut store = V2IndexedAdjacencyStore::new();
    store
        .replace_build_config_edges(&cfg, "mini-redis", res.edges)
        .unwrap();
    store.persist_indexed_dataset_snapshot(&db_path).unwrap();

    let reloaded = V2IndexedAdjacencyStore::load_indexed_dataset_snapshot(&db_path).unwrap();
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let t0 = Instant::now();
    let code = execute_v2_offline_query(
        &[
            "search".to_string(),
            "--query".to_string(),
            "unwrap".to_string(),
            "--limit".to_string(),
            "5".to_string(),
        ],
        &reloaded,
        &mut stdout,
        &mut stderr,
    );
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(code, V2QueryExitCode::Success);
    assert!(
        elapsed_ms < 10.0,
        "offline query took {elapsed_ms}ms (>= 10ms)"
    );

    let parsed: serde_json::Value = serde_json::from_slice(&stdout).unwrap();
    let first_match = parsed["matches"][0]
        .as_str()
        .expect("expected search match");

    stdout.clear();
    let code2 = execute_v2_offline_query(
        &[
            "impact".to_string(),
            "--entity".to_string(),
            first_match.to_string(),
        ],
        &reloaded,
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(code2, V2QueryExitCode::Success);
    let impact_doc: serde_json::Value = serde_json::from_slice(&stdout).unwrap();
    assert_eq!(impact_doc["build_coverage"][0]["evidence_source"], "ra-hir");
}

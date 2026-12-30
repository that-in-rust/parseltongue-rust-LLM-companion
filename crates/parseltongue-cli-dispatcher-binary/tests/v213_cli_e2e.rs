#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! v2.1.3 CLI E2E tests (`REQ-RUST-262.1 C`, `REQ-RUST-263.1 A`):
//! quiet `outline` on inactive files and `callees --internal-only`.

use parseltongue_core_row_types::{
    BuildConfigIdentityKey, EvidenceProvenanceKind, SemanticRelationKind, SnapshotFreshnessState,
    V2IndexMetadataRecord, V2RaDiagnosticRecord, V2RaDiagnosticSeverity, V2RaSymbolRecord,
    V2SemanticEdgeRecord, V2SourceSpanRange,
};
use parseltongue_table_store_traits::V2AdjacencyWritePort;
use parseltongue_v2_rustc_adapter::{V2IndexedAdjacencyStore, compute_workspace_file_stamp};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn pt_bin() -> &'static str {
    env!("CARGO_BIN_EXE_parseltongue")
}

fn temp_ws(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pt-v213-cli-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("src")).unwrap();
    dir
}

fn seed_snapshot(
    ws: &Path,
    edges: Vec<V2SemanticEdgeRecord>,
    symbols: Vec<V2RaSymbolRecord>,
    diags: Vec<V2RaDiagnosticRecord>,
    inactive_files: &[&str],
) {
    let db_path = ws.join(".parseltongue").join("graph.duckdb");
    fs::create_dir_all(db_path.parent().unwrap()).unwrap();
    let mut store = V2IndexedAdjacencyStore::new();
    if !edges.is_empty() {
        store
            .replace_build_config_edges(
                &BuildConfigIdentityKey("default:demo:lib".into()),
                "demo",
                edges,
            )
            .unwrap();
    }
    store.set_ra_semantic_enrichment(symbols, Vec::new());
    store.set_ra_diagnostics(diags);
    store.upsert_index_metadata_record(V2IndexMetadataRecord {
        features_csv: "default".into(),
        file_stamp: compute_workspace_file_stamp(ws).unwrap(),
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
        inactive_code_files_json: serde_json::to_string(inactive_files).unwrap(),
        target_coverage_json: r#"[{"kind":"lib","name":"demo","status":"indexed"}]"#.into(),
        effective_features_json: r#"["alloc","std"]"#.into(),
        include_tests: true,
    });
    store.persist_indexed_dataset_snapshot(&db_path).unwrap();
}

#[test]
fn test_cli_outline_inactive_file_stays_quiet() {
    let ws = temp_ws("outline-quiet");
    fs::write(ws.join("src/serde.rs"), "pub fn ser() {}\n").unwrap();
    seed_snapshot(
        &ws,
        vec![],
        vec![],
        vec![V2RaDiagnosticRecord {
            crate_name: "demo".into(),
            file_path: "src/serde.rs".into(),
            line_start: 1,
            line_end: 1,
            col_start: 1,
            severity: V2RaDiagnosticSeverity::WeakWarning,
            code: "inactive_code".into(),
            code_source: "ra_lint".into(),
            severity_rank: V2RaDiagnosticSeverity::WeakWarning.severity_rank(),
            message: "code is inactive due to #[cfg] directives: feature = \"serde\" is disabled"
                .into(),
            evidence_source: "rust_analyzer".into(),
        }],
        &["src/serde.rs"],
    );

    let out = Command::new(pt_bin())
        .args([
            "list_file_symbol_outline",
            "src/serde.rs",
            ws.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let json: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["file_active"], false);
    assert_eq!(json["counts"]["hidden_inactive_diagnostics"], 1);
    assert!(
        json.get("example_queries").is_none(),
        "inactive file outline must not emit example_queries boilerplate without --hints: {json}"
    );
}

#[test]
fn test_cli_callees_internal_only_flag() {
    let ws = temp_ws("callees-internal");
    fs::write(ws.join("src/lib.rs"), "pub fn encode() {}\n").unwrap();
    let mk_edge = |target: &str, line: u32| V2SemanticEdgeRecord {
        build_config: BuildConfigIdentityKey("default:demo:lib".into()),
        relation: SemanticRelationKind::DirectFnDefCall,
        owner: "demo::encode".into(),
        target: target.into(),
        span: V2SourceSpanRange {
            relative_file_path: "src/lib.rs".into(),
            line_columns: [line, 5, line, 20],
            byte_range: None,
        },
        evidence_source: EvidenceProvenanceKind::RustcThir,
        from_hir_call: Some(true),
        syntax_context: Some(0),
        detail_label: None,
        secondary_type: None,
        basic_block: Some("bb0".into()),
        local_slot: None,
        guard_types: Vec::new(),
    };
    seed_snapshot(
        &ws,
        vec![
            mk_edge("demo::helper", 10),
            mk_edge("core[62e9]::slice::iter", 11),
        ],
        vec![V2RaSymbolRecord {
            symbol_id: "demo::encode".into(),
            symbol_short: "encode".into(),
            symbol_kind: "Function".into(),
            module_path: "demo".into(),
            signature: "pub fn encode()".into(),
            def_file: Some("src/lib.rs".into()),
            def_line: Some(1),
            ref_count: 1,
            evidence_source: "rust_analyzer".into(),
            origin: "workspace".into(),
        }],
        vec![],
        &[],
    );

    let out = Command::new(pt_bin())
        .args([
            "list_symbol_outgoing_callees",
            "encode",
            "--internal-only",
            ws.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let json: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["internal_only"], true);
    assert_eq!(json["total"], 1);
    assert_eq!(json["filtered_external_count"], 1);
}

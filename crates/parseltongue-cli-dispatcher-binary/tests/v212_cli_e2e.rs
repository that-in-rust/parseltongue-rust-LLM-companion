#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! v2.1.2 CLI E2E tests (`REQ-RUST-258.1 C`, `REQ-RUST-260.1 D`):
//! quiet `diag` when hidden inactive rows exist and `cfg --feature <F>` workspace scan.

use parseltongue_core_row_types::{
    SnapshotFreshnessState, V2IndexMetadataRecord, V2RaDiagnosticRecord, V2RaDiagnosticSeverity,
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
    let dir = std::env::temp_dir().join(format!("pt-v212-cli-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("src")).unwrap();
    dir
}

fn seed_snapshot(ws: &Path, diags: Vec<V2RaDiagnosticRecord>, inactive_files: &[&str]) {
    let db_path = ws.join(".parseltongue").join("graph.duckdb");
    fs::create_dir_all(db_path.parent().unwrap()).unwrap();
    let mut store = V2IndexedAdjacencyStore::new();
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
fn test_cli_diag_hidden_inactive_stays_quiet_without_hints() {
    let ws = temp_ws("diag-quiet");
    fs::write(ws.join("src/lib.rs"), "pub fn f() {}\n").unwrap();
    seed_snapshot(
        &ws,
        vec![V2RaDiagnosticRecord {
            crate_name: "demo".into(),
            file_path: "src/lib.rs".into(),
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
        .args(["list_workspace_compiler_diagnostics", ws.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let json: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["total"].as_u64(), Some(0));
    assert_eq!(json["hidden_inactive_count"].as_u64(), Some(1));
    assert!(
        json["note"]
            .as_str()
            .unwrap()
            .contains("--include-inactive")
    );
    assert!(
        json.get("sop_reminder").is_none(),
        "quiet diag with hidden_inactive_count > 0 must omit sop_reminder: {json}"
    );
}

#[test]
fn test_cli_cfg_feature_flag_lists_workspace_gates() {
    let ws = temp_ws("cfg-feature");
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
    seed_snapshot(&ws, Vec::new(), &["src/serde.rs"]);

    let out = Command::new(pt_bin())
        .args([
            "check_feature_cfg_gates",
            "--feature",
            "alloc",
            "--limit",
            "0",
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
    assert_eq!(json["feature"].as_str(), Some("alloc"));
    assert_eq!(json["total"].as_u64(), Some(2));
    assert_eq!(json["feature_sites"].as_array().map(Vec::len), Some(2));
    assert!(json.get("sop_reminder").is_none());
}

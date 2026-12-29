#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Executable specification tests for v2.1.4:
//! - `REQ-RUST-264.1`: Enclosing inactive `#[cfg]` propagation in `cfg_gates`
//! - `REQ-RUST-265.1`: Workspace-first callee ranking, same-line dedup, generic `T` drop demotion
//! - `REQ-RUST-266.1`: Panic/abort hazard bucket (`--kind panic`) & SOP/schema sync

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use parseltongue_core_row_types::{
    BuildConfigIdentityKey, EvidenceProvenanceKind, SemanticRelationKind, SnapshotFreshnessState,
    V2IndexMetadataRecord, V2RaDiagnosticRecord, V2RaDiagnosticSeverity, V2RaSymbolRecord,
    V2SemanticEdgeRecord, V2SourceSpanRange, classify_drop_significance, is_panic_or_abort_target,
    resolve_cfg_gate_with_enclosing, scan_source_for_all_cfgs,
};
use parseltongue_table_store_traits::V2AdjacencyWritePort;
use parseltongue_v2_rustc_adapter::{
    V2IndexedAdjacencyStore, V2QueryOptions, compute_workspace_file_stamp,
    execute_cfg_status_query, execute_symbol_callees, execute_symbol_hazards,
    execute_unified_symbol_inspect_with_options,
};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pt-v214-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn edge(
    relation: SemanticRelationKind,
    owner: &str,
    target: &str,
    file: &str,
    line: u32,
    col: u32,
    bb: &str,
) -> V2SemanticEdgeRecord {
    let is_call = matches!(relation, SemanticRelationKind::DirectFnDefCall);
    V2SemanticEdgeRecord {
        build_config: BuildConfigIdentityKey("default:demo:lib".to_string()),
        relation,
        owner: owner.to_string(),
        target: target.to_string(),
        span: V2SourceSpanRange {
            relative_file_path: file.to_string(),
            line_columns: [line, col, line, col + 1],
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
        basic_block: Some(bb.to_string()),
        local_slot: Some("_1".to_string()),
        guard_types: Vec::new(),
    }
}

fn sym(id: &str, short: &str, kind: &str, file: &str, line: u32) -> V2RaSymbolRecord {
    V2RaSymbolRecord {
        symbol_id: id.to_string(),
        symbol_short: short.to_string(),
        symbol_kind: kind.to_string(),
        module_path: "demo".to_string(),
        signature: format!("pub fn {short}()"),
        def_file: Some(file.to_string()),
        def_line: Some(line),
        ref_count: 1,
        evidence_source: "rust_analyzer".to_string(),
        origin: "workspace".to_string(),
    }
}

fn inactive_diag(
    file: &str,
    line_start: u32,
    line_end: u32,
    message: &str,
) -> V2RaDiagnosticRecord {
    let severity = V2RaDiagnosticSeverity::WeakWarning;
    V2RaDiagnosticRecord {
        crate_name: "demo".to_string(),
        file_path: file.to_string(),
        line_start,
        line_end,
        col_start: 1,
        severity,
        code: "inactive_code".to_string(),
        code_source: "ra_lint".to_string(),
        severity_rank: severity.severity_rank(),
        message: message.to_string(),
        evidence_source: "rust_analyzer".to_string(),
    }
}

fn write_snapshot(
    ws: &Path,
    edges: Vec<V2SemanticEdgeRecord>,
    symbols: Vec<V2RaSymbolRecord>,
    diags: Vec<V2RaDiagnosticRecord>,
    inactive_files: Vec<String>,
) -> PathBuf {
    let db_path = ws.join(".parseltongue").join("graph.duckdb");
    fs::create_dir_all(db_path.parent().unwrap()).unwrap();
    let _ = fs::remove_file(&db_path);
    let mut store = V2IndexedAdjacencyStore::new();
    store
        .replace_build_config_edges(
            &BuildConfigIdentityKey("default:demo:lib".to_string()),
            "demo",
            edges,
        )
        .expect("write edges");
    store.set_ra_semantic_enrichment(symbols, Vec::new());
    store.set_ra_diagnostics(diags);
    store.upsert_index_metadata_record(V2IndexMetadataRecord {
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
        inactive_code_files_json: serde_json::to_string(&inactive_files).unwrap(),
        target_coverage_json:
            r#"[{"kind":"lib","name":"demo","status":"indexed"},{"kind":"lib-test","name":"demo","status":"indexed"}]"#
                .to_string(),
        effective_features_json: r#"[]"#.to_string(),
        include_tests: true,
    });
    store
        .persist_indexed_dataset_snapshot(&db_path)
        .expect("persist snapshot");
    db_path
}

#[test]
fn test_v214_cfg_gates_propagate_enclosing_inactive_regions() {
    // Clause A: pure L1 helper
    let src = r#"#[cfg(feature = "alloc")]
pub fn active_top() {}

#[cfg(test)]
mod tests {
    #[cfg(feature = "alloc")]
    fn nested_test_fn() {}
}
"#;
    let sites = scan_source_for_all_cfgs(src);
    let enabled: BTreeSet<String> = ["std", "alloc"].into_iter().map(str::to_string).collect();
    let (active_without, label_without) =
        resolve_cfg_gate_with_enclosing(&sites[2], &enabled, None);
    assert_eq!(active_without, Some(true));
    assert_eq!(label_without, None);
    let (active_with, label_with) =
        resolve_cfg_gate_with_enclosing(&sites[2], &enabled, Some((4, 8)));
    assert_eq!(active_with, Some(false));
    assert_eq!(label_with.as_deref(), Some("4-8"));

    // Clause B: adapter propagation on file with inactive test module
    let ws = temp_dir("cfg-enclosing");
    fs::create_dir_all(ws.join("src")).unwrap();
    fs::write(
        ws.join("Cargo.toml"),
        "[package]\nname=\"demo\"\nversion=\"0.1.0\"\n[features]\ndefault = [\"std\"]\nstd = [\"alloc\"]\nalloc = []\n",
    )
    .unwrap();
    fs::write(ws.join("src/lib.rs"), src).unwrap();

    let db = write_snapshot(
        &ws,
        Vec::new(),
        Vec::new(),
        vec![inactive_diag(
            "src/lib.rs",
            4,
            8,
            "code is inactive due to #[cfg] directives: test is disabled",
        )],
        Vec::new(),
    );

    let out = execute_cfg_status_query(&db, &ws, "src/lib.rs", &V2QueryOptions::default()).unwrap();
    let gates = out["cfg_status"]["cfg_gates"].as_array().unwrap();
    assert_eq!(gates.len(), 3);
    // Line 1 top-level alloc gate stays active
    assert_eq!(gates[0]["line_start"], 1);
    assert_eq!(gates[0]["active_in_snapshot"], true);
    assert!(gates[0].get("inactive_enclosing_region").is_none());
    // Line 6 nested alloc gate inside inactive lines 4-8 MUST be false with enclosing span
    assert_eq!(gates[2]["line_start"], 6);
    assert_eq!(gates[2]["active_in_snapshot"], false);
    assert_eq!(gates[2]["inactive_enclosing_region"], "4-8");
}

#[test]
fn test_v214_generic_drop_demotion_and_workspace_first_callees() {
    // Clause A: generic type parameters classified as "plain", real resources stay "resource"
    assert_eq!(classify_drop_significance("T"), "plain");
    assert_eq!(classify_drop_significance("U"), "plain");
    assert_eq!(classify_drop_significance("T0"), "plain");
    assert_eq!(classify_drop_significance("Self"), "plain");
    assert_eq!(classify_drop_significance("T::Item"), "plain");
    assert_eq!(classify_drop_significance("&mut T"), "plain");
    assert_eq!(classify_drop_significance("std::fs::File"), "resource");
    assert_eq!(classify_drop_significance("demo::DbHandle"), "resource");
    assert_eq!(
        classify_drop_significance("std::sync::MutexGuard<'_, u32>"),
        "guard"
    );

    // Clause B: same-line call dedup + workspace-first ranking in callees & bounded inspect
    let ws = temp_dir("callees-rank");
    fs::create_dir_all(ws.join("src")).unwrap();
    fs::write(
        ws.join("Cargo.toml"),
        "[package]\nname=\"demo\"\nversion=\"0.1.0\"\n",
    )
    .unwrap();
    fs::write(ws.join("src/lib.rs"), "pub fn encode() {}\n").unwrap();

    let db = write_snapshot(
        &ws,
        vec![
            // Duplicate stdlib call on same line (different cols) should collapse to 1
            edge(
                SemanticRelationKind::DirectFnDefCall,
                "demo::encode",
                "core::slice::len",
                "src/lib.rs",
                10,
                5,
                "bb0",
            ),
            edge(
                SemanticRelationKind::DirectFnDefCall,
                "demo::encode",
                "core::slice::len",
                "src/lib.rs",
                10,
                22,
                "bb1",
            ),
            edge(
                SemanticRelationKind::DirectFnDefCall,
                "demo::encode",
                "core::convert::AsRef::as_ref",
                "src/lib.rs",
                11,
                5,
                "bb2",
            ),
            // Workspace-internal call at later line must rank BEFORE stdlib calls
            edge(
                SemanticRelationKind::DirectFnDefCall,
                "demo::encode",
                "demo::byte2hex",
                "src/lib.rs",
                15,
                5,
                "bb3",
            ),
            // Generic T drop should be summarized as plain, not listed as resource
            edge(
                SemanticRelationKind::ImplicitDrop,
                "demo::encode",
                "T",
                "src/lib.rs",
                16,
                1,
                "bb4",
            ),
        ],
        vec![sym("demo::encode", "encode", "fn", "src/lib.rs", 1)],
        Vec::new(),
        Vec::new(),
    );

    let out = execute_symbol_callees(&db, &ws, "encode", &V2QueryOptions::default()).unwrap();
    let outgoing = out["outgoing"].as_array().unwrap();
    assert_eq!(
        outgoing.len(),
        3,
        "duplicate same-line slice::len must collapse"
    );
    assert_eq!(
        outgoing[0]["target"], "demo::byte2hex",
        "workspace-internal callee must rank first"
    );

    // Bounded inspect with limit=1 must still keep demo::byte2hex instead of stdlib noise
    let inspect_opts = V2QueryOptions {
        limit: 1,
        ..V2QueryOptions::default()
    };
    let card =
        execute_unified_symbol_inspect_with_options(&db, &ws, "encode", &inspect_opts).unwrap();
    assert_eq!(card["calls"]["outgoing"][0]["target"], "demo::byte2hex");

    // Generic T drop must be summarized in plain_drops_summary, not listed as a resource drop
    let haz = execute_symbol_hazards(&db, &ws, "encode", &V2QueryOptions::default()).unwrap();
    assert!(
        haz["mir_hazards"]["drops_and_unwind"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(haz["mir_hazards"]["plain_drops_summary"]["count"], 1);
}

#[test]
fn test_v214_panic_abort_hazards_and_kind_filter() {
    // Clause A: pure L1 panic/abort detector
    assert!(is_panic_or_abort_target("core::panicking::panic"));
    assert!(is_panic_or_abort_target(
        "core::panicking::panic_bounds_check"
    ));
    assert!(is_panic_or_abort_target("std::panicking::begin_panic"));
    assert!(is_panic_or_abort_target(
        "core::option::Option::<u8>::unwrap"
    ));
    assert!(is_panic_or_abort_target(
        "core::result::Result::<u8, E>::expect"
    ));
    assert!(is_panic_or_abort_target(
        "core::slice::index::slice_index_fail"
    ));
    assert!(is_panic_or_abort_target("core::intrinsics::abort"));
    assert!(!is_panic_or_abort_target("demo::byte2hex"));
    assert!(!is_panic_or_abort_target("core::slice::len"));

    // Clause B: adapter panic_abort bucket and --kind panic
    let ws = temp_dir("panic-hazards");
    fs::create_dir_all(ws.join("src")).unwrap();
    fs::write(
        ws.join("Cargo.toml"),
        "[package]\nname=\"demo\"\nversion=\"0.1.0\"\n",
    )
    .unwrap();
    fs::write(ws.join("src/lib.rs"), "pub fn risky() {}\n").unwrap();

    let db = write_snapshot(
        &ws,
        vec![
            edge(
                SemanticRelationKind::DirectFnDefCall,
                "demo::risky",
                "core::option::Option::<u8>::unwrap",
                "src/lib.rs",
                12,
                9,
                "bb0",
            ),
            edge(
                SemanticRelationKind::DirectFnDefCall,
                "demo::risky",
                "core::panicking::panic_bounds_check",
                "src/lib.rs",
                14,
                5,
                "bb1",
            ),
            edge(
                SemanticRelationKind::DirectFnDefCall,
                "demo::risky",
                "demo::helper",
                "src/lib.rs",
                15,
                5,
                "bb2",
            ),
        ],
        vec![sym("demo::risky", "risky", "fn", "src/lib.rs", 1)],
        Vec::new(),
        Vec::new(),
    );

    let all_haz = execute_symbol_hazards(&db, &ws, "risky", &V2QueryOptions::default()).unwrap();
    let panics = all_haz["mir_hazards"]["panic_abort"].as_array().unwrap();
    assert_eq!(panics.len(), 2);
    assert_eq!(panics[0]["relation"], "panic_abort");
    assert_eq!(panics[0]["line_start"], 12);

    let panic_only_opts = V2QueryOptions {
        kind_filter: Some("panic".to_string()),
        ..V2QueryOptions::default()
    };
    let panic_only = execute_symbol_hazards(&db, &ws, "risky", &panic_only_opts).unwrap();
    assert!(panic_only["mir_hazards"].get("panic_abort").is_some());
    assert!(panic_only["mir_hazards"].get("implicit_try").is_none());
    assert_eq!(
        panic_only["mir_hazards"]["panic_abort"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Executable specification & torture-matrix tests for v2.1.3:
//! - `REQ-RUST-261.1`: 1-hop wrapper-to-trait hazard delegation & honest `l2_status`
//! - `REQ-RUST-262.1`: per-file active+inactive `cfg_gates` map & `outline` honesty
//! - `REQ-RUST-263.1`: `callees --internal-only` & renaming `pub use as` / `pub type` alias resolution

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use parseltongue_core_row_types::{
    BuildConfigIdentityKey, EvidenceProvenanceKind, SemanticRelationKind, SnapshotFreshnessState,
    V2DefaultMethodsStatus, V2ImplKind, V2IndexMetadataRecord, V2RaDiagnosticRecord,
    V2RaDiagnosticSeverity, V2RaSymbolRecord, V2SemanticEdgeRecord, V2SourceSpanRange,
    V2TraitImplRecord, evaluate_cfg_gate_active, extract_source_reexport_aliases,
    extract_trait_from_callee_target, is_external_or_stdlib_target, scan_source_for_all_cfgs,
};
use parseltongue_table_store_traits::V2AdjacencyWritePort;
use parseltongue_v2_rustc_adapter::{
    V2IndexedAdjacencyStore, V2QueryOptions, compute_workspace_file_stamp,
    execute_cfg_status_query, execute_file_outline, execute_symbol_callees, execute_symbol_defs,
    execute_symbol_hazards, execute_unified_symbol_inspect_with_options,
};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pt-v213-{tag}-{}", std::process::id()));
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

fn diag(file: &str, line: u32, code: &str, message: &str) -> V2RaDiagnosticRecord {
    let severity = V2RaDiagnosticSeverity::WeakWarning;
    V2RaDiagnosticRecord {
        crate_name: "demo".to_string(),
        file_path: file.to_string(),
        line_start: line,
        line_end: line,
        col_start: 1,
        severity,
        code: code.to_string(),
        code_source: "ra_lint".to_string(),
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
        target_coverage_json:
            r#"[{"kind":"lib","name":"demo","status":"indexed"},{"kind":"lib-test","name":"demo","status":"indexed"}]"#
                .to_string(),
        effective_features_json: r#"[]"#.to_string(),
        include_tests: true,
    };
    store.upsert_index_metadata_record(meta);
    store
        .persist_indexed_dataset_snapshot(&db_path)
        .expect("persist snapshot");
    db_path
}

#[test]
fn test_l1_pure_functional_helpers_for_v213() {
    // REQ-RUST-261.1 A
    assert_eq!(
        extract_trait_from_callee_target("<T as hex[fc23]::FromHex>::from_hex"),
        Some("FromHex".to_string())
    );
    assert_eq!(
        extract_trait_from_callee_target("hex[77de]::FromHex::from_hex"),
        Some("FromHex".to_string())
    );
    assert_eq!(extract_trait_from_callee_target("hex::val"), None);
    assert_eq!(
        extract_trait_from_callee_target("core::result::Result::unwrap"),
        None
    );

    // REQ-RUST-262.1 A
    let src = r#"#[cfg(feature = "std")]
impl std::error::Error for Err {}

#[cfg(target_pointer_width = "64")]
const MAX: usize = 64;

#[cfg(test)]
mod tests {}
"#;
    let gates = scan_source_for_all_cfgs(src);
    assert_eq!(gates.len(), 3);
    assert_eq!(gates[0].gate_kind, "feature");
    assert_eq!(gates[0].positive_features, vec!["std".to_string()]);
    assert_eq!(gates[1].gate_kind, "target");
    assert_eq!(gates[2].gate_kind, "test");

    let enabled: BTreeSet<String> = ["std".to_string(), "alloc".to_string()]
        .into_iter()
        .collect();
    assert_eq!(evaluate_cfg_gate_active(&gates[0], &enabled), Some(true));
    assert_eq!(evaluate_cfg_gate_active(&gates[1], &enabled), None);
    assert_eq!(evaluate_cfg_gate_active(&gates[2], &enabled), None);

    // REQ-RUST-263.1 A
    let ws_crates: BTreeSet<String> = ["demo".to_string()].into_iter().collect();
    assert!(is_external_or_stdlib_target(
        "core[62e9]::slice::from_raw_parts",
        &ws_crates
    ));
    assert!(is_external_or_stdlib_target(
        "alloc::vec::Vec::push",
        &ws_crates
    ));
    assert!(is_external_or_stdlib_target(
        "serde::ser::Serialize::serialize",
        &ws_crates
    ));
    assert!(!is_external_or_stdlib_target(
        "demo[fc23]::byte2hex",
        &ws_crates
    ));
    assert!(!is_external_or_stdlib_target(
        "<T as demo::FromHex>::from_hex",
        &ws_crates
    ));

    // REQ-RUST-263.1 B
    let alias_src = r#"pub use crate::error::FromHexError as HexErr;
pub use crate::inner::{Alpha as Beta, Gamma};
pub type ByteBuf<T> = crate::core_buf::RawBuffer<T>;
"#;
    let aliases = extract_source_reexport_aliases(alias_src);
    assert_eq!(aliases.len(), 3);
    assert_eq!(aliases[0].alias, "HexErr");
    assert_eq!(aliases[0].target_short, "FromHexError");
    assert_eq!(aliases[1].alias, "Beta");
    assert_eq!(aliases[1].target_short, "Alpha");
    assert_eq!(aliases[2].alias, "ByteBuf");
    assert_eq!(aliases[2].target_short, "RawBuffer");
}

#[test]
fn test_hazards_delegates_1hop_wrapper_to_trait_and_honest_l2_status() {
    let ws = temp_dir("hazards-delegate");
    fs::create_dir_all(ws.join("src")).unwrap();
    fs::write(
        ws.join("Cargo.toml"),
        "[package]\nname=\"demo\"\nversion=\"0.1.0\"\n",
    )
    .unwrap();
    fs::write(ws.join("src/lib.rs"), "pub fn decode() {}\n").unwrap();

    let db = write_snapshot(
        &ws,
        &[(
            "default:demo:lib",
            vec![
                edge(
                    SemanticRelationKind::DirectFnDefCall,
                    "demo::decode",
                    "<T as demo::FromHex>::from_hex",
                    "src/lib.rs",
                    297,
                    5,
                    "bb0",
                ),
                edge(
                    SemanticRelationKind::ImplicitTry,
                    "<impl at src/lib.rs:188:1: 188:25>::from_hex",
                    "FromResidual::from_residual",
                    "src/lib.rs",
                    199,
                    12,
                    "bb3",
                ),
                // Unrelated function hazard (metamorphic: must NOT leak into `decode`)
                edge(
                    SemanticRelationKind::ImplicitTry,
                    "demo::unrelated",
                    "FromResidual::from_residual",
                    "src/lib.rs",
                    400,
                    5,
                    "bb1",
                ),
            ],
        )],
        vec![
            sym("demo::decode", "decode", "Function", "src/lib.rs", 295),
            sym("demo::FromHex", "FromHex", "Trait", "src/lib.rs", 150),
            sym(
                "demo::pure_helper",
                "pure_helper",
                "Function",
                "src/lib.rs",
                10,
            ),
        ],
        vec![V2TraitImplRecord {
            trait_name: "FromHex".to_string(),
            impl_type: "Vec<u8>".to_string(),
            impl_kind: V2ImplKind::Trait,
            impl_header: "impl FromHex for Vec<u8>".to_string(),
            file_path: "src/lib.rs".to_string(),
            line_start: 188,
            line_end: 205,
            overridden_methods: vec!["from_hex".to_string()],
            inherited_default_methods: Vec::new(),
            default_methods_status: V2DefaultMethodsStatus::Enumerated,
            evidence_source: "rustc_thir_verified".to_string(),
            impl_def_path: None,
            impl_generics: String::new(),
            where_clause: String::new(),
            is_blanket: false,
        }],
        vec![],
        &[],
    );

    let opts = V2QueryOptions::default();
    let res = execute_symbol_hazards(&db, &ws, "decode", &opts).expect("hazards decode");
    assert_eq!(res["hazard_scope"], "delegated_1hop");
    assert_eq!(
        res["totals"]["rows"], 1,
        "must surface FromHex::from_hex ? site without unrelated fn"
    );
    let delegated = res["delegated_from_callees"]
        .as_array()
        .expect("delegated_from_callees array");
    assert!(!delegated.is_empty());

    // Pure hazard-free function: must report `hazard_scope: "none"` and honest `l2_status`
    let pure_res = execute_symbol_hazards(&db, &ws, "pure_helper", &opts).expect("hazards pure");
    assert_eq!(pure_res["hazard_scope"], "none");
    assert_eq!(pure_res["totals"]["rows"], 0);

    let inspect_pure = execute_unified_symbol_inspect_with_options(&db, &ws, "pure_helper", &opts)
        .expect("inspect pure");
    assert_eq!(
        inspect_pure["mir_hazards"]["l2_status"], "no_mir_edges",
        "must not claim l2_status=available when symbol has 0 direct and 0 delegated MIR edges"
    );
}

#[test]
fn test_cfg_file_lists_active_and_inactive_gates() {
    let ws = temp_dir("cfg-gates");
    fs::create_dir_all(ws.join("src")).unwrap();
    fs::write(
        ws.join("Cargo.toml"),
        "[package]\nname=\"demo\"\nversion=\"0.1.0\"\n\n[features]\ndefault=[\"std\"]\nstd=[\"alloc\"]\nalloc=[]\nserde=[]\n",
    )
    .unwrap();
    fs::write(
        ws.join("src/error.rs"),
        r#"#[cfg(feature = "std")]
impl std::error::Error for Err {}

#[cfg(feature = "serde")]
impl Serialize for Err {}

#[cfg(target_pointer_width = "64")]
const W: usize = 64;
"#,
    )
    .unwrap();
    // Unrelated file with a cfg gate (metamorphic: must NOT leak into src/error.rs)
    fs::write(
        ws.join("src/other.rs"),
        "#[cfg(feature = \"alloc\")]\npub fn other() {}\n",
    )
    .unwrap();

    let db = write_snapshot(&ws, &[], vec![], vec![], vec![], &[]);
    let res = execute_cfg_status_query(&db, &ws, "src/error.rs", &V2QueryOptions::default())
        .expect("cfg src/error.rs");
    let gates = res["cfg_status"]["cfg_gates"]
        .as_array()
        .expect("cfg_gates array on cfg <FILE>");
    assert_eq!(
        gates.len(),
        3,
        "must report std (active), serde (inactive), and target_pointer_width"
    );
    assert_eq!(gates[0]["active_in_snapshot"], true);
    assert_eq!(gates[1]["active_in_snapshot"], false);
    assert!(gates[2]["active_in_snapshot"].is_null());
}

#[test]
fn test_outline_exposes_inactive_file_status_and_hidden_diag_count() {
    let ws = temp_dir("outline-inactive");
    fs::create_dir_all(ws.join("src")).unwrap();
    fs::write(
        ws.join("Cargo.toml"),
        "[package]\nname=\"demo\"\nversion=\"0.1.0\"\n",
    )
    .unwrap();
    fs::write(ws.join("src/serde.rs"), "pub fn ser() {}\n").unwrap();

    let db = write_snapshot(
        &ws,
        &[],
        vec![],
        vec![],
        vec![
            diag(
                "src/lib.rs",
                50,
                "inactive_code",
                "code is inactive due to #[cfg] directives: feature = \"serde\" is disabled",
            ),
            diag(
                "src/serde.rs",
                1,
                "inactive_code",
                "code is inactive due to #[cfg] directives: feature = \"serde\" is disabled",
            ),
        ],
        &["src/serde.rs"],
    );

    let res = execute_file_outline(&db, &ws, "src/serde.rs", &V2QueryOptions::default())
        .expect("outline src/serde.rs");
    assert_eq!(res["file_active"], false);
    assert!(
        res["file_inactive_reason"]
            .as_str()
            .unwrap_or_default()
            .contains("serde")
    );
    assert_eq!(res["counts"]["hidden_inactive_diagnostics"], 1);
}

#[test]
fn test_callees_internal_only_filters_stdlib_and_discloses_count() {
    let ws = temp_dir("callees-internal");
    fs::create_dir_all(ws.join("src")).unwrap();
    fs::write(
        ws.join("Cargo.toml"),
        "[package]\nname=\"demo\"\nversion=\"0.1.0\"\n",
    )
    .unwrap();
    fs::write(ws.join("src/lib.rs"), "pub fn encode() {}\n").unwrap();

    let db = write_snapshot(
        &ws,
        &[(
            "default:demo:lib",
            vec![
                edge(
                    SemanticRelationKind::DirectFnDefCall,
                    "demo::encode",
                    "demo::byte2hex",
                    "src/lib.rs",
                    20,
                    5,
                    "bb0",
                ),
                edge(
                    SemanticRelationKind::DirectFnDefCall,
                    "demo::encode",
                    "core[62e9]::slice::iter",
                    "src/lib.rs",
                    21,
                    5,
                    "bb1",
                ),
                edge(
                    SemanticRelationKind::DirectFnDefCall,
                    "demo::encode",
                    "alloc::vec::Vec::push",
                    "src/lib.rs",
                    22,
                    5,
                    "bb2",
                ),
            ],
        )],
        vec![sym("demo::encode", "encode", "Function", "src/lib.rs", 18)],
        vec![],
        vec![],
        &[],
    );

    let all = execute_symbol_callees(&db, &ws, "encode", &V2QueryOptions::default())
        .expect("all callees");
    assert_eq!(all["total"], 3);

    let internal_opts = V2QueryOptions {
        internal_only: true,
        ..V2QueryOptions::default()
    };
    let internal =
        execute_symbol_callees(&db, &ws, "encode", &internal_opts).expect("internal callees");
    assert_eq!(internal["internal_only"], true);
    assert_eq!(internal["total"], 1);
    assert_eq!(internal["filtered_external_count"], 2);
}

#[test]
fn test_defs_resolves_renaming_pub_use_and_type_aliases() {
    let ws = temp_dir("defs-aliases");
    fs::create_dir_all(ws.join("src")).unwrap();
    fs::write(
        ws.join("Cargo.toml"),
        "[package]\nname=\"demo\"\nversion=\"0.1.0\"\n",
    )
    .unwrap();
    fs::write(
        ws.join("src/lib.rs"),
        "pub use crate::error::FromHexError as HexErr;\npub type ErrorAlias = FromHexError;\n",
    )
    .unwrap();

    let db = write_snapshot(
        &ws,
        &[],
        vec![sym(
            "demo::error::FromHexError",
            "FromHexError",
            "Enum",
            "src/error.rs",
            5,
        )],
        vec![],
        vec![],
        &[],
    );

    let res =
        execute_symbol_defs(&db, &ws, "HexErr", &V2QueryOptions::default()).expect("defs HexErr");
    assert_eq!(res["aliases"].as_array().map(Vec::len), Some(1));
    assert_eq!(res["aliases"][0]["target_short"], "FromHexError");
    assert_eq!(
        res["total"], 1,
        "must resolve underlying FromHexError definition"
    );
}

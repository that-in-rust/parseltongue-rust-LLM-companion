#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! v2.1.0 Track 3 executable specs: focused query functions, bounded `inspect`,
//! trait-method callers, two-step `--file`, macro impl identity, blanket bounds,
//! MIR hazard aggregation, and evidence-backed cfg hints
//! (`REQ-RUST-253.1` .. `REQ-RUST-257.1`).

use parseltongue_core_row_types::{
    BuildConfigIdentityKey, EvidenceProvenanceKind, SemanticRelationKind, SnapshotFreshnessState,
    V2DefaultMethodsStatus, V2ImplKind, V2IndexMetadataRecord, V2RaDiagnosticRecord,
    V2RaDiagnosticSeverity, V2RaReferenceRecord, V2RaSymbolRecord, V2SemanticEdgeRecord,
    V2SourceSpanRange, V2ThirImplItem, V2TraitImplRecord,
};
use parseltongue_table_store_traits::V2AdjacencyWritePort;
use parseltongue_v2_rustc_adapter::{
    V2IndexedAdjacencyStore, V2QueryOptions, compute_workspace_file_stamp,
    execute_cfg_status_query, execute_diagnostics_query, execute_file_outline,
    execute_readonly_sql_json_bounded, execute_symbol_callees, execute_symbol_callers,
    execute_symbol_defs, execute_symbol_hazards, execute_symbol_impls, execute_symbol_refs,
    execute_unified_symbol_inspect, execute_unified_symbol_inspect_with_options,
    inspect_database_schema_json, materialize_workspace_trait_impls, merge_zero_call_macro_impls,
    read_snapshot_index_metadata,
};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pt-v210-t3-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn edge(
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
        build_config: BuildConfigIdentityKey("default:demo:lib".to_string()),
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
        basic_block: None,
        local_slot: None,
        guard_types: Vec::new(),
    }
}

fn call(owner: &str, target: &str, file: &str, line: u32) -> V2SemanticEdgeRecord {
    edge(
        SemanticRelationKind::DirectFnDefCall,
        owner,
        target,
        file,
        line,
    )
}

#[allow(clippy::too_many_arguments)]
fn sym(
    id: &str,
    short: &str,
    module: &str,
    kind: &str,
    file: Option<&str>,
    line: Option<u32>,
    ref_count: u32,
    origin: &str,
) -> V2RaSymbolRecord {
    V2RaSymbolRecord {
        symbol_id: id.to_string(),
        symbol_short: short.to_string(),
        module_path: module.to_string(),
        symbol_kind: kind.to_string(),
        signature: format!("{kind} {short}"),
        def_file: file.map(str::to_string),
        def_line: line,
        ref_count,
        evidence_source: "rust_analyzer_lsif".to_string(),
        origin: origin.to_string(),
    }
}

fn diag(
    file: &str,
    ls: u32,
    le: u32,
    severity: V2RaDiagnosticSeverity,
    code: &str,
    message: &str,
) -> V2RaDiagnosticRecord {
    V2RaDiagnosticRecord {
        crate_name: "demo".to_string(),
        file_path: file.to_string(),
        line_start: ls,
        line_end: le,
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

fn inactive(file: &str, ls: u32, le: u32, reason: &str) -> V2RaDiagnosticRecord {
    diag(
        file,
        ls,
        le,
        V2RaDiagnosticSeverity::WeakWarning,
        "inactive_code",
        &format!("code is inactive due to #[cfg] directives: {reason}"),
    )
}

/// Metadata whose file stamp matches the live temp dir, so the snapshot is `current`.
fn current_meta(
    dir: &Path,
    features_csv: &str,
    available: &[&str],
    effective: &[&str],
    coverage_json: &str,
    include_tests: bool,
) -> V2IndexMetadataRecord {
    V2IndexMetadataRecord {
        features_csv: features_csv.to_string(),
        file_stamp: compute_workspace_file_stamp(dir).expect("stamp"),
        rustc_version: "rustc 1.100.0".into(),
        git_rev: None,
        index_attempt_id: "a1".into(),
        indexed_at_epoch_ms: 1000,
        cbm_indexed: true,
        freshness: SnapshotFreshnessState::Current,
        available_features_json: serde_json::to_string(available).unwrap(),
        indexed_packages_csv: "demo".into(),
        cbm_project_name: None,
        ra_lsif_status: "ok".into(),
        ra_diagnostics_status: "ok".into(),
        manifest_mtime_ns: 0,
        inactive_code_files_json: "[]".into(),
        target_coverage_json: coverage_json.to_string(),
        effective_features_json: serde_json::to_string(effective).unwrap(),
        include_tests,
    }
}

fn macro_impl(n: usize) -> V2TraitImplRecord {
    V2TraitImplRecord {
        trait_name: "FromHex".into(),
        impl_type: "[u8; $len]".into(),
        impl_kind: V2ImplKind::MacroExpanded,
        impl_header: "impl FromHex for [u8; $len]".into(),
        file_path: "src/lib.rs".into(),
        line_start: 208,
        line_end: 220,
        overridden_methods: vec!["from_hex".into()],
        inherited_default_methods: Vec::new(),
        default_methods_status: V2DefaultMethodsStatus::NotApplicable,
        evidence_source: "rustc_thir_macro_impl".into(),
        impl_def_path: Some(format!("{{impl#{n}}}")),
        impl_generics: String::new(),
        where_clause: String::new(),
        is_blanket: false,
    }
}

fn persist(
    dir: &Path,
    edges: Vec<V2SemanticEdgeRecord>,
    build: impl FnOnce(&mut V2IndexedAdjacencyStore),
) -> PathBuf {
    let db = dir.join("graph.duckdb");
    let _ = fs::remove_file(&db);
    let mut store = V2IndexedAdjacencyStore::new();
    store
        .replace_build_config_edges(
            &BuildConfigIdentityKey("default:demo:lib".into()),
            "demo",
            edges,
        )
        .expect("edges");
    build(&mut store);
    store
        .persist_indexed_dataset_snapshot(&db)
        .expect("persist");
    db
}

fn opts_file(file: &str) -> V2QueryOptions {
    V2QueryOptions {
        file_filter: Some(file.to_string()),
        ..V2QueryOptions::default()
    }
}

fn arr<'a>(v: &'a Value, key: &str) -> &'a Vec<Value> {
    v[key]
        .as_array()
        .unwrap_or_else(|| panic!("expected array at `{key}` in {v}"))
}

// ---------------------------------------------------------------------------------------------
// REQ-RUST-254.1 D — `--file` scopes definitions BEFORE ranking/limit (2 -> 2 -> 3)
// ---------------------------------------------------------------------------------------------

#[test]
fn test_scope_before_limits_def_file_metamorphic_2_2_3() {
    let dir = temp_dir("def-223");
    let scoped = "tracing-log/src/log_tracer.rs";
    let mut symbols = vec![
        sym(
            "tracing_log::log_tracer::LogTracer::new",
            "new",
            "tracing_log::log_tracer::LogTracer",
            "function",
            Some(scoped),
            Some(98),
            1,
            "workspace",
        ),
        sym(
            "tracing_log::log_tracer::Builder::new",
            "new",
            "tracing_log::log_tracer::Builder",
            "function",
            Some(scoped),
            Some(201),
            1,
            "workspace",
        ),
    ];

    // Step 1: baseline = 2 scoped definitions
    let db = persist(&dir, Vec::new(), |s| {
        s.set_ra_semantic_enrichment(symbols.clone(), Vec::new());
    });
    let r1 = execute_symbol_defs(&db, &dir, "new", &opts_file(scoped)).expect("defs");
    assert_eq!(r1["total"], 2, "{r1}");
    assert_eq!(arr(&r1, "definitions").len(), 2);

    // Step 2: 100 higher-ranked `new` definitions elsewhere must NOT crowd out the scoped pair
    for i in 0..100 {
        symbols.push(sym(
            &format!("tracing_core::m{i:03}::T::new"),
            "new",
            &format!("tracing_core::m{i:03}::T"),
            "function",
            Some(&format!("a-core/src/m{i:03}.rs")),
            Some(10),
            1000,
            "workspace",
        ));
    }
    let db = persist(&dir, Vec::new(), |s| {
        s.set_ra_semantic_enrichment(symbols.clone(), Vec::new());
    });
    let r2 = execute_symbol_defs(&db, &dir, "new", &opts_file(scoped)).expect("defs");
    assert_eq!(r2["total"], 2, "{r2}");
    assert_eq!(r2["returned"], 2);
    assert_eq!(r2["truncated"], false);
    let lines: Vec<i64> = arr(&r2, "definitions")
        .iter()
        .map(|d| d["def_line"].as_i64().unwrap())
        .collect();
    assert_eq!(lines, vec![98, 201]);
    assert_eq!(r2["file_scope"]["mode"], "definition");
    // Suffix scoping also works with a path-component suffix
    let r2b = execute_symbol_defs(&db, &dir, "new", &opts_file("log_tracer.rs")).expect("defs");
    assert_eq!(r2b["total"], 2);
    // Unscoped query reports the honest total and truncation
    let unscoped = execute_symbol_defs(&db, &dir, "new", &V2QueryOptions::default()).expect("defs");
    assert_eq!(unscoped["total"], 102);
    assert_eq!(unscoped["returned"], 5);
    assert_eq!(unscoped["truncated"], true);

    // Step 3: a new in-file definition is picked up (2 -> 3)
    symbols.push(sym(
        "tracing_log::log_tracer::Extra::new",
        "new",
        "tracing_log::log_tracer::Extra",
        "function",
        Some(scoped),
        Some(250),
        1,
        "workspace",
    ));
    let db = persist(&dir, Vec::new(), |s| {
        s.set_ra_semantic_enrichment(symbols.clone(), Vec::new());
    });
    let r3 = execute_symbol_defs(&db, &dir, "new", &opts_file(scoped)).expect("defs");
    assert_eq!(r3["total"], 3, "{r3}");
    assert_eq!(arr(&r3, "definitions").len(), 3);
    let _ = fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------------------------
// REQ-RUST-254.1 D — two-step `--file` keeps cross-file callers (1 -> 1 -> 1 -> 2)
// ---------------------------------------------------------------------------------------------

#[test]
fn test_two_step_file_preserves_cross_file_callers_1_1_1_2() {
    let dir = temp_dir("callers-1112");
    let def_file = "tracing-log/src/lib.rs";
    let mut symbols = vec![sym(
        "tracing_log::format_trace",
        "format_trace",
        "tracing_log",
        "function",
        Some(def_file),
        Some(310),
        1,
        "workspace",
    )];
    let mut edges = vec![call(
        "tracing_log::log_tracer::{impl#1}::log",
        "tracing_log::format_trace",
        "tracing-log/src/log_tracer.rs",
        188,
    )];

    // (1) unscoped: 1 cross-file caller
    let db = persist(&dir, edges.clone(), |s| {
        s.set_ra_semantic_enrichment(symbols.clone(), Vec::new());
    });
    let a = execute_symbol_callers(&db, &dir, "format_trace", &V2QueryOptions::default())
        .expect("callers");
    assert_eq!(a["total"], 1, "{a}");

    // (2) narrowing to the DEFINITION file keeps the cross-file caller
    let b =
        execute_symbol_callers(&db, &dir, "format_trace", &opts_file(def_file)).expect("callers");
    assert_eq!(b["total"], 1, "{b}");
    assert_eq!(b["file_scope"]["mode"], "definition");
    let inc = arr(&b, "incoming");
    assert_eq!(inc[0]["file_path"], "tracing-log/src/log_tracer.rs");
    assert_eq!(inc[0]["line_start"], 188);
    assert_eq!(inc[0]["owner"], "tracing_log::log_tracer::{impl#1}::log");

    // (3) a same-named function elsewhere (with its own caller) must not leak in
    symbols.push(sym(
        "other_crate::fmt::format_trace",
        "format_trace",
        "other_crate::fmt",
        "function",
        Some("other/src/fmt.rs"),
        Some(4),
        50,
        "workspace",
    ));
    edges.push(call(
        "other_crate::run",
        "other_crate::fmt::format_trace",
        "other/src/main.rs",
        7,
    ));
    let db = persist(&dir, edges.clone(), |s| {
        s.set_ra_semantic_enrichment(symbols.clone(), Vec::new());
    });
    let c =
        execute_symbol_callers(&db, &dir, "format_trace", &opts_file(def_file)).expect("callers");
    assert_eq!(c["total"], 1, "{c}");
    assert_eq!(arr(&c, "incoming")[0]["line_start"], 188);
    let c_unscoped = execute_symbol_callers(&db, &dir, "format_trace", &V2QueryOptions::default())
        .expect("callers");
    assert_eq!(c_unscoped["total"], 2);

    // (4) a new cross-file call of the scoped definition shows up (1 -> 2)
    edges.push(call(
        "tracing_log::dispatch",
        "tracing_log::format_trace",
        "tracing-log/src/dispatch.rs",
        40,
    ));
    let db = persist(&dir, edges.clone(), |s| {
        s.set_ra_semantic_enrichment(symbols.clone(), Vec::new());
    });
    let d =
        execute_symbol_callers(&db, &dir, "format_trace", &opts_file(def_file)).expect("callers");
    assert_eq!(d["total"], 2, "{d}");
    assert_eq!(d["returned"], 2);
    assert_eq!(d["truncated"], false);
    // Deterministic ORDER BY file_path, line_start
    let files: Vec<&str> = arr(&d, "incoming")
        .iter()
        .map(|e| e["file_path"].as_str().unwrap())
        .collect();
    assert_eq!(
        files,
        vec![
            "tracing-log/src/dispatch.rs",
            "tracing-log/src/log_tracer.rs"
        ]
    );

    // No definition in the passed file -> fall back to edge-location filtering
    let e = execute_symbol_callers(
        &db,
        &dir,
        "format_trace",
        &opts_file("tracing-log/src/log_tracer.rs"),
    )
    .expect("callers");
    assert_eq!(e["file_scope"]["mode"], "edge_location");
    assert_eq!(e["total"], 1, "{e}");
    assert_eq!(arr(&e, "incoming")[0]["line_start"], 188);

    // The same two-step rule holds inside the `inspect` card
    let card = execute_unified_symbol_inspect_with_options(
        &db,
        &dir,
        "format_trace",
        &opts_file(def_file),
    )
    .expect("inspect");
    assert_eq!(card["calls"]["incoming"].as_array().unwrap().len(), 2);
    let _ = fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------------------------
// REQ-RUST-254.1 C — trait/type query resolves member-method callers, per-bucket queries
// ---------------------------------------------------------------------------------------------

fn hex_shaped_edges() -> Vec<V2SemanticEdgeRecord> {
    let mut edges = Vec::new();
    // 163 `implicit_try` rows mentioning FromHexError: these used to exhaust the shared LIMIT 120
    for n in 0..163 {
        edges.push(edge(
            SemanticRelationKind::ImplicitTry,
            &format!("hex::{{impl#{n}}}::from_hex"),
            &format!("core::result::Result<[u8; {}], hex::FromHexError>", n + 1),
            "src/lib.rs",
            213,
        ));
    }
    edges.push(call(
        "hex::decode",
        "hex::FromHex::from_hex",
        "src/lib.rs",
        260,
    ));
    edges.push(call(
        "hex::decode_array",
        "<[u8; 4] as hex::FromHex>::from_hex",
        "src/lib.rs",
        275,
    ));
    // Unrelated type that merely shares a prefix must never match
    edges.push(call(
        "hex::fail",
        "hex::FromHexError::describe",
        "src/error.rs",
        12,
    ));
    // Dev-dependency trait with the same short name
    edges.push(call(
        "hex_bench::run",
        "rustc_hex::FromHex::from_hex",
        "benches/hex.rs",
        9,
    ));
    edges
}

fn hex_shaped_symbols() -> Vec<V2RaSymbolRecord> {
    vec![
        sym(
            "hex::FromHex",
            "FromHex",
            "hex",
            "trait",
            Some("src/lib.rs"),
            Some(180),
            12,
            "workspace",
        ),
        sym(
            "rustc_hex::FromHex",
            "FromHex",
            "rustc_hex",
            "trait",
            None,
            None,
            40,
            "dependency",
        ),
        sym(
            "hex::decode",
            "decode",
            "hex",
            "function",
            Some("src/lib.rs"),
            Some(258),
            3,
            "workspace",
        ),
    ]
}

#[test]
fn test_resolve_trait_method_callers_and_incoming_coverage() {
    let dir = temp_dir("trait-callers");
    let coverage = r#"[{"package":"hex","kind":"lib","name":"hex","status":"indexed","build_config":"default:hex:lib"},{"package":"hex","kind":"test","name":"smoke","status":"skipped_not_requested","build_config":"default:hex:test:smoke"}]"#;
    let mut edges = hex_shaped_edges();
    // Populated metadata must survive, null/empty metadata must be omitted
    let mut labelled = call(
        "hex::decode_labelled",
        "hex::FromHex::from_hex",
        "src/lib.rs",
        290,
    );
    labelled.detail_label = Some("ufcs".into());
    labelled.guard_types = vec!["std::sync::MutexGuard<u8>".into()];
    edges.push(labelled);

    let db = persist(&dir, edges, |s| {
        s.set_ra_semantic_enrichment(hex_shaped_symbols(), Vec::new());
        s.upsert_index_metadata_record(current_meta(&dir, "", &[], &[], coverage, false));
    });

    let r =
        execute_symbol_callers(&db, &dir, "FromHex", &V2QueryOptions::default()).expect("callers");
    let incoming = arr(&r, "incoming");
    assert_eq!(r["total"], 3, "{r}");
    let decode = incoming
        .iter()
        .find(|e| e["owner"] == "hex::decode")
        .unwrap_or_else(|| panic!("decode -> FromHex::from_hex missing: {r}"));
    assert_eq!(decode["target"], "hex::FromHex::from_hex");
    assert_eq!(decode["line_start"], 260);
    assert!(
        decode.get("detail_label").is_none(),
        "null detail_label must be omitted: {decode}"
    );
    assert!(
        decode.get("guard_types").is_none(),
        "empty guard_types must be omitted: {decode}"
    );
    assert!(
        incoming.iter().any(|e| e["owner"] == "hex::decode_array"
            && e["target"] == "<[u8; 4] as hex::FromHex>::from_hex"),
        "qualified-self trait call missing: {r}"
    );
    let labelled = incoming
        .iter()
        .find(|e| e["owner"] == "hex::decode_labelled")
        .expect("labelled edge");
    assert_eq!(labelled["detail_label"], "ufcs");
    assert_eq!(labelled["guard_types"][0], "std::sync::MutexGuard<u8>");
    // Direction comes from the bucket query: no hazard rows, no FromHexError, no dependency trait
    assert!(incoming.iter().all(|e| e["relation"] == "direct_fn_def"));
    assert!(
        !incoming
            .iter()
            .any(|e| e["target"].as_str().unwrap().contains("FromHexError"))
    );
    assert!(
        !incoming
            .iter()
            .any(|e| e["target"].as_str().unwrap().contains("rustc_hex"))
    );
    assert_eq!(
        r["resolved_member_methods"],
        serde_json::json!(["from_hex"])
    );

    // incoming_coverage tells the agent test targets were NOT indexed
    let cov = &r["incoming_coverage"];
    assert_eq!(cov["indexed_target_kinds"], serde_json::json!(["lib"]));
    assert_eq!(cov["test_targets_indexed"], false);
    assert_eq!(cov["include_tests"], false);

    // --include-deps widens the resolved identities to the dependency trait
    let with_deps = execute_symbol_callers(
        &db,
        &dir,
        "FromHex",
        &V2QueryOptions {
            include_deps: true,
            ..V2QueryOptions::default()
        },
    )
    .expect("callers");
    assert_eq!(with_deps["total"], 4, "{with_deps}");

    // Plain function query: direct incoming only
    let dec =
        execute_symbol_callers(&db, &dir, "from_hex", &V2QueryOptions::default()).expect("callers");
    assert_eq!(dec["total"], 4, "{dec}");
    assert_eq!(dec["returned"], 4);

    // Callees: separate outgoing query, deterministic, compact
    let out =
        execute_symbol_callees(&db, &dir, "decode", &V2QueryOptions::default()).expect("callees");
    assert_eq!(out["total"], 1, "{out}");
    assert_eq!(out["returned"], 1);
    assert_eq!(out["truncated"], false);
    let o = &arr(&out, "outgoing")[0];
    assert_eq!(o["target"], "hex::FromHex::from_hex");
    assert!(o.get("detail_label").is_none());
    assert!(o.get("guard_types").is_none());

    // inspect card: incoming is no longer crowded out by 163 implicit_try rows
    let card = execute_unified_symbol_inspect_with_options(
        &db,
        &dir,
        "FromHex",
        &V2QueryOptions::default(),
    )
    .expect("inspect");
    assert!(
        card["calls"]["incoming"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["owner"] == "hex::decode"),
        "{card}"
    );
    let _ = fs::remove_dir_all(&dir);

    // A snapshot that indexed test targets reports it
    let dir2 = temp_dir("trait-callers-tests");
    let coverage2 = r#"[{"package":"hex","kind":"lib","name":"hex","status":"indexed","build_config":"default:hex:lib"},{"package":"hex","kind":"lib-test","name":"hex","status":"indexed","build_config":"default:hex:lib-test"}]"#;
    let db2 = persist(&dir2, hex_shaped_edges(), |s| {
        s.set_ra_semantic_enrichment(hex_shaped_symbols(), Vec::new());
        s.upsert_index_metadata_record(current_meta(&dir2, "", &[], &[], coverage2, true));
    });
    let r2 = execute_symbol_callers(&db2, &dir2, "FromHex", &V2QueryOptions::default())
        .expect("callers");
    assert_eq!(r2["incoming_coverage"]["test_targets_indexed"], true);
    assert_eq!(r2["incoming_coverage"]["include_tests"], true);
    assert_eq!(
        r2["incoming_coverage"]["indexed_target_kinds"],
        serde_json::json!(["lib", "lib-test"])
    );
    let _ = fs::remove_dir_all(&dir2);
}

// ---------------------------------------------------------------------------------------------
// REQ-RUST-255.1 D — workspace-only default excludes dependency collisions
// ---------------------------------------------------------------------------------------------

#[test]
fn test_workspace_only_defs_exclude_dependency_collisions() {
    let dir = temp_dir("ws-only");
    let db = persist(&dir, Vec::new(), |s| {
        s.set_ra_semantic_enrichment(hex_shaped_symbols(), Vec::new());
    });
    let r = execute_symbol_defs(&db, &dir, "FromHex", &V2QueryOptions::default()).expect("defs");
    let defs = arr(&r, "definitions");
    assert_eq!(defs.len(), 1, "{r}");
    assert_eq!(defs[0]["symbol_id"], "hex::FromHex");
    assert_eq!(defs[0]["origin"], "workspace");
    assert_eq!(r["dependency_collisions"], 1);
    assert_eq!(r["total"], 1);
    assert_eq!(r["returned"], 1);
    assert_eq!(r["truncated"], false);

    let with_deps = execute_symbol_defs(
        &db,
        &dir,
        "FromHex",
        &V2QueryOptions {
            include_deps: true,
            ..V2QueryOptions::default()
        },
    )
    .expect("defs");
    assert_eq!(with_deps["total"], 2, "{with_deps}");
    assert_eq!(with_deps["dependency_collisions"], 0);
    // Workspace definitions rank first
    assert_eq!(arr(&with_deps, "definitions")[0]["origin"], "workspace");

    // inspect card obeys the same default
    let card = execute_unified_symbol_inspect_with_options(
        &db,
        &dir,
        "FromHex",
        &V2QueryOptions::default(),
    )
    .expect("inspect");
    assert_eq!(card["definitions"].as_array().unwrap().len(), 1);
    assert_eq!(card["dependency_collisions"], 1);
    let _ = fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------------------------
// REQ-RUST-253.1 B-C — hard byte budget + file outline mode
// ---------------------------------------------------------------------------------------------

fn big_graph(dir: &Path) -> PathBuf {
    let mut edges = Vec::new();
    for i in 0..500u32 {
        edges.push(call(
            "big::hub",
            &format!("big::callees::some_reasonably_long_module_name::callee_number_{i:04}"),
            "src/lib.rs",
            1000 + i,
        ));
        edges.push(call(
            &format!("big::callers::some_reasonably_long_module_name::caller_number_{i:04}"),
            "big::hub",
            "src/callers.rs",
            10 + i,
        ));
    }
    for i in 0..200u32 {
        let mut drop_edge = edge(
            SemanticRelationKind::ImplicitDrop,
            "big::hub",
            &format!("big::resources::ResourceHandleNumber{i:04}"),
            "src/lib.rs",
            2000 + i,
        );
        drop_edge.detail_label = Some("resource".into());
        edges.push(drop_edge);
    }
    let mut symbols = vec![sym(
        "big::hub",
        "hub",
        "big",
        "function",
        Some("src/lib.rs"),
        Some(900),
        500,
        "workspace",
    )];
    for i in 0..60u32 {
        symbols.push(sym(
            &format!("big::item_{i:02}"),
            &format!("item_{i:02}"),
            "big",
            "function",
            Some("src/lib.rs"),
            Some(10 + i * 3),
            1,
            "workspace",
        ));
    }
    let diags: Vec<V2RaDiagnosticRecord> = (0..50u32)
        .map(|i| {
            diag(
                "src/lib.rs",
                1000 + i,
                1000 + i,
                V2RaDiagnosticSeverity::Warning,
                "unused_variables",
                &format!("unused variable: `value_{i}` — if this is intentional, prefix it with an underscore"),
            )
        })
        .collect();
    persist(dir, edges, |s| {
        s.set_ra_semantic_enrichment(symbols, Vec::new());
        s.set_ra_diagnostics(diags);
    })
}

fn assert_within_budget(card: &Value, max_bytes: usize) -> usize {
    let text = serde_json::to_string(card).expect("serialize");
    assert!(
        text.len() <= max_bytes,
        "card is {} bytes, budget {max_bytes}",
        text.len()
    );
    let reparsed: Value = serde_json::from_str(&text).expect("card must be valid JSON");
    assert_eq!(&reparsed, card);
    text.len()
}

#[test]
fn test_inspect_hard_byte_budget_and_file_outline() {
    let dir = temp_dir("budget");
    let db = big_graph(&dir);

    // Default card: 5 per section, <= 8192 bytes, honest totals
    let card =
        execute_unified_symbol_inspect_with_options(&db, &dir, "hub", &V2QueryOptions::default())
            .expect("inspect");
    assert_within_budget(&card, 8192);
    assert_eq!(card["query_kind"], "symbol");
    assert_eq!(card["calls"]["outgoing"].as_array().unwrap().len(), 5);
    assert_eq!(card["calls"]["incoming"].as_array().unwrap().len(), 5);
    let totals = &card["section_totals"];
    assert_eq!(totals["calls.outgoing"]["total"], 500, "{totals}");
    assert_eq!(totals["calls.outgoing"]["returned"], 5);
    assert_eq!(totals["calls.outgoing"]["truncated"], true);
    assert_eq!(totals["calls.incoming"]["total"], 500);
    assert_eq!(totals["mir_hazards.drops_and_unwind"]["total"], 200);
    assert_eq!(totals["mir_hazards.drops_and_unwind"]["returned"], 5);
    assert_eq!(totals["definitions"]["total"], 1);
    assert_eq!(totals["definitions"]["truncated"], false);

    // A huge --limit can never blow the byte budget: sections are trimmed, JSON stays valid
    let greedy = V2QueryOptions {
        limit: 500,
        ..V2QueryOptions::default()
    };
    let big =
        execute_unified_symbol_inspect_with_options(&db, &dir, "hub", &greedy).expect("inspect");
    let used = assert_within_budget(&big, 8192);
    assert!(used > 4096, "budget should be used, not wasted: {used}");
    assert_eq!(big["byte_budget"]["trimmed"], true);
    assert_eq!(big["byte_budget"]["max_bytes"], 8192);
    let big_totals = &big["section_totals"];
    assert_eq!(big_totals["calls.outgoing"]["total"], 500);
    assert_eq!(big_totals["calls.outgoing"]["truncated"], true);
    assert_eq!(
        big_totals["calls.outgoing"]["returned"].as_u64().unwrap() as usize,
        big["calls"]["outgoing"].as_array().unwrap().len()
    );
    // The definition (highest priority) survives trimming
    assert_eq!(big["definitions"].as_array().unwrap().len(), 1);

    // --full with a huge limit is still bounded
    let full = V2QueryOptions {
        limit: 500,
        full: true,
        ..V2QueryOptions::default()
    };
    let full_card =
        execute_unified_symbol_inspect_with_options(&db, &dir, "hub", &full).expect("inspect");
    assert_within_budget(&full_card, 8192);

    // Smaller budgets are honoured too, and trimming is deterministic
    for budget in [4096usize, 2048, 1024] {
        let o = V2QueryOptions {
            limit: 500,
            max_bytes: budget,
            ..V2QueryOptions::default()
        };
        let c1 =
            execute_unified_symbol_inspect_with_options(&db, &dir, "hub", &o).expect("inspect");
        let c2 =
            execute_unified_symbol_inspect_with_options(&db, &dir, "hub", &o).expect("inspect");
        assert_within_budget(&c1, budget);
        assert_eq!(c1, c2, "trimming must be deterministic");
    }

    // max_bytes = 0 disables the budget
    let unbounded = V2QueryOptions {
        limit: 500,
        max_bytes: 0,
        ..V2QueryOptions::default()
    };
    let all =
        execute_unified_symbol_inspect_with_options(&db, &dir, "hub", &unbounded).expect("inspect");
    assert_eq!(all["calls"]["outgoing"].as_array().unwrap().len(), 500);
    assert_eq!(all["byte_budget"]["trimmed"], false);

    // --sections restricts the card
    let only_defs = V2QueryOptions {
        sections: Some(vec!["defs".into()]),
        ..V2QueryOptions::default()
    };
    let d =
        execute_unified_symbol_inspect_with_options(&db, &dir, "hub", &only_defs).expect("inspect");
    assert!(d.get("definitions").is_some());
    assert!(d.get("calls").is_none(), "{d}");
    assert!(d.get("mir_hazards").is_none());
    assert!(d.get("diagnostics").is_none());

    // File query: outline + counts by default, zero call edges
    let file_card = execute_unified_symbol_inspect_with_options(
        &db,
        &dir,
        "src/lib.rs",
        &V2QueryOptions::default(),
    )
    .expect("inspect file");
    assert_within_budget(&file_card, 8192);
    assert_eq!(file_card["query_kind"], "file");
    assert!(
        file_card.get("calls").is_none(),
        "file inspect must not dump call edges by default: {file_card}"
    );
    let outline = file_card["outline"]["symbols"].as_array().unwrap();
    assert_eq!(outline.len(), 5);
    assert_eq!(outline[0]["symbol_short"], "item_00");
    assert_eq!(outline[0]["def_line"], 10);
    assert_eq!(file_card["section_totals"]["outline.symbols"]["total"], 61);
    assert_eq!(file_card["counts"]["symbols"], 61);
    assert_eq!(file_card["counts"]["call_edges"], 500);
    assert_eq!(file_card["counts"]["hazards"], 200);
    assert_eq!(file_card["counts"]["diagnostics"], 50);
    assert_eq!(file_card["diagnostics"].as_array().unwrap().len(), 5);

    // ... unless `--sections calls` is passed explicitly
    let file_calls = V2QueryOptions {
        sections: Some(vec!["calls".into()]),
        ..V2QueryOptions::default()
    };
    let fc = execute_unified_symbol_inspect_with_options(&db, &dir, "src/lib.rs", &file_calls)
        .expect("inspect file calls");
    assert_eq!(fc["calls"]["outgoing"].as_array().unwrap().len(), 5);
    assert_eq!(fc["section_totals"]["calls.outgoing"]["total"], 500);

    // Standalone outline verb
    let outline_verb = execute_file_outline(
        &db,
        &dir,
        "src/lib.rs",
        &V2QueryOptions {
            limit: 0,
            ..V2QueryOptions::default()
        },
    )
    .expect("outline");
    assert_eq!(outline_verb["total"], 61);
    assert_eq!(outline_verb["returned"], 61);
    assert_eq!(outline_verb["truncated"], false);
    let lines: Vec<i64> = arr(&outline_verb, "symbols")
        .iter()
        .map(|s| s["def_line"].as_i64().unwrap())
        .collect();
    let mut sorted = lines.clone();
    sorted.sort_unstable();
    assert_eq!(lines, sorted, "outline must be ordered by def_line");
    assert_eq!(outline_verb["counts"]["hazards"], 200);
    assert_eq!(outline_verb["counts"]["impls"], 0);
    assert_eq!(outline_verb["counts"]["diagnostics"], 50);

    // Legacy 4-arg entry point delegates to the same engine
    let legacy = execute_unified_symbol_inspect(&db, &dir, "hub", None).expect("legacy inspect");
    assert!(legacy.get("section_totals").is_some());
    assert_eq!(legacy["section_totals"]["calls.outgoing"]["total"], 500);
    let _ = fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------------------------
// REQ-RUST-255.1 A — grouped macro impls in default output
// ---------------------------------------------------------------------------------------------

#[test]
fn test_group_repeated_macro_impls_by_default() {
    let dir = temp_dir("macro-group");
    let mut impls: Vec<V2TraitImplRecord> = (3..162).map(macro_impl).collect();
    assert_eq!(impls.len(), 159);
    impls.push(V2TraitImplRecord {
        trait_name: "FromHex".into(),
        impl_type: "Vec<u8>".into(),
        impl_kind: V2ImplKind::Trait,
        impl_header: "impl FromHex for Vec<u8>".into(),
        file_path: "src/lib.rs".into(),
        line_start: 190,
        line_end: 200,
        overridden_methods: vec!["from_hex".into()],
        inherited_default_methods: Vec::new(),
        default_methods_status: V2DefaultMethodsStatus::Enumerated,
        evidence_source: "rustc_thir_verified".into(),
        impl_def_path: None,
        impl_generics: String::new(),
        where_clause: String::new(),
        is_blanket: false,
    });
    let db = persist(&dir, Vec::new(), |s| s.set_trait_impls(impls));

    let r = execute_symbol_impls(
        &db,
        &dir,
        "FromHex",
        &V2QueryOptions {
            limit: 50,
            ..V2QueryOptions::default()
        },
    )
    .expect("impls");
    let list = arr(&r, "trait_impls");
    assert_eq!(list.len(), 2, "{r}");
    assert_eq!(r["total"], 2);
    assert_eq!(r["total_rows"], 160);
    assert_eq!(r["truncated"], false);
    let grouped = list
        .iter()
        .find(|i| i["impl_kind"] == "macro_expanded")
        .expect("grouped macro entry");
    assert_eq!(grouped["count"], 159);
    assert_eq!(grouped["trait_name"], "FromHex");
    assert_eq!(grouped["line_start"], 208);
    assert_eq!(grouped["impl_type"], "[u8; $len]");
    let samples = grouped["sample_impl_types"].as_array().unwrap();
    assert!(!samples.is_empty() && samples.len() <= 3, "{grouped}");

    // --full returns every individual expansion
    let full = execute_symbol_impls(
        &db,
        &dir,
        "FromHex",
        &V2QueryOptions {
            limit: 0,
            full: true,
            ..V2QueryOptions::default()
        },
    )
    .expect("impls full");
    let full_list = arr(&full, "trait_impls");
    assert_eq!(full_list.len(), 160);
    assert_eq!(
        full_list
            .iter()
            .filter(|i| i["impl_kind"] == "macro_expanded")
            .count(),
        159
    );
    assert!(full_list.iter().all(|i| i.get("count").is_none()));

    // inspect card groups as well
    let card = execute_unified_symbol_inspect_with_options(
        &db,
        &dir,
        "FromHex",
        &V2QueryOptions::default(),
    )
    .expect("inspect");
    let verified = card["trait_impls"]["verified_impls"].as_array().unwrap();
    assert_eq!(verified.len(), 2, "{card}");
    assert!(verified.iter().any(|i| i["count"] == 159));
    let _ = fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------------------------
// REQ-RUST-255.1 A-B — macro impl identity recovery + blanket bounds
// ---------------------------------------------------------------------------------------------

const HEX_LIKE_SRC: &str = "\
#[derive(Clone)]
pub struct Buffer {
    bytes: [u8; 4],
}

pub trait ToHex {
    fn encode_hex(&self) -> String;
}

pub trait FromHex: Sized {
    fn from_hex(s: &str) -> Option<Self>;
}

impl<T: AsRef<[u8]>> ToHex for T {
    fn encode_hex(&self) -> String {
        helper(self.as_ref())
    }
}

impl<T> Describe for T
where
    T: core::fmt::Debug,
{
    fn describe(&self) -> String {
        helper(&[])
    }
}

macro_rules! from_hex_array_impl {
    ($($len:expr)+) => {$(
        impl FromHex for [u8; $len] {
            fn from_hex(s: &str) -> Option<Self> {
                let mut out = [0u8; $len];
                decode_to_slice(s, &mut out)?;
                Some(out)
            }
        }
    )+}
}

from_hex_array_impl! { 1 2 3 }

macro_rules! never_expanded {
    ($t:ty) => {
        impl Marker for $t {
            fn mark(&self) {}
        }
    };
}
";

#[test]
fn test_recover_macro_impls_and_blanket_bounds() {
    let dir = temp_dir("macro-identity");
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("src/lib.rs"), HEX_LIKE_SRC).unwrap();
    let header_line = (HEX_LIKE_SRC
        .lines()
        .position(|l| l.contains("impl FromHex for [u8; $len]"))
        .unwrap()
        + 1) as u32;
    let body_line = header_line + 3; // `decode_to_slice(s, &mut out)?;`
    let block_end = header_line + 6;

    let mut edges = vec![
        call("hex::{impl#1}::encode_hex", "hex::helper", "src/lib.rs", 16),
        // derive(Clone): THIR {impl#0}::clone at the derive line + MIR `<impl at ..>` span
        call(
            "hex::{impl#0}::clone",
            "core::clone::Clone::clone",
            "src/lib.rs",
            1,
        ),
        edge(
            SemanticRelationKind::ImplicitDrop,
            "<impl at src/lib.rs:1:10: 1:15>::clone",
            "[u8; 4]",
            "src/lib.rs",
            1,
        ),
    ];
    for n in 3..6 {
        edges.push(call(
            &format!("hex::{{impl#{n}}}::from_hex"),
            "hex::decode_to_slice",
            "src/lib.rs",
            body_line,
        ));
        edges.push(edge(
            SemanticRelationKind::ImplicitTry,
            &format!("<impl at src/lib.rs:{header_line}:9: {header_line}:35>::from_hex"),
            "core::option::Option<()>",
            "src/lib.rs",
            body_line,
        ));
    }

    let mut impls = materialize_workspace_trait_impls(&dir, &edges, &[], &[]);

    // Blanket impl keeps its generics + bound
    let blanket = impls
        .iter()
        .find(|i| i.trait_name == "ToHex")
        .expect("ToHex blanket impl");
    assert_eq!(blanket.impl_type, "T");
    assert_eq!(blanket.impl_generics, "<T: AsRef<[u8]>>");
    assert!(blanket.is_blanket);
    assert_eq!(blanket.impl_kind, V2ImplKind::Trait);
    assert_eq!(blanket.evidence_source, "rustc_thir_verified");

    // where-clause blanket impl
    let describe = impls
        .iter()
        .find(|i| i.trait_name == "Describe")
        .expect("Describe blanket impl");
    assert_eq!(describe.impl_type, "T");
    assert_eq!(describe.impl_generics, "<T>");
    assert_eq!(describe.where_clause, "T: core::fmt::Debug");
    assert!(describe.is_blanket);

    // Macro expansions recover trait name, header line, and self-type template
    let macro_rows: Vec<&V2TraitImplRecord> = impls
        .iter()
        .filter(|i| i.impl_kind == V2ImplKind::MacroExpanded && i.trait_name == "FromHex")
        .collect();
    assert_eq!(macro_rows.len(), 3, "{impls:#?}");
    for row in &macro_rows {
        assert_eq!(row.impl_type, "[u8; $len]");
        assert_eq!(row.line_start, header_line, "header line, not body line");
        assert_eq!(row.line_end, block_end);
        assert_eq!(row.impl_header, "impl FromHex for [u8; $len]");
        assert_eq!(row.evidence_source, "rustc_thir_macro_impl");
        assert_eq!(row.overridden_methods, vec!["from_hex"]);
        assert!(!row.is_blanket);
    }
    let def_paths: Vec<&str> = macro_rows
        .iter()
        .map(|r| r.impl_def_path.as_deref().unwrap())
        .collect();
    assert_eq!(def_paths, vec!["{impl#3}", "{impl#4}", "{impl#5}"]);
    // No anonymous `{impl#N}` identities remain
    assert!(
        !impls
            .iter()
            .any(|i| i.trait_name.is_empty() && i.impl_type.starts_with("{impl#")),
        "{impls:#?}"
    );

    // derive(Clone) recovered from the MIR `<impl at FILE:L:C: L:C>` span
    let derived = impls
        .iter()
        .find(|i| i.impl_def_path.as_deref() == Some("{impl#0}"))
        .expect("derive impl");
    assert_eq!(derived.trait_name, "Clone");
    assert_eq!(derived.impl_type, "Buffer");
    assert_eq!(derived.line_start, 1);

    // A never-expanded `$` impl header is no longer skipped: it stays as a template row
    let marker = impls
        .iter()
        .find(|i| i.trait_name == "Marker")
        .expect("macro template row");
    assert_eq!(marker.impl_type, "$t");
    assert_eq!(marker.impl_kind, V2ImplKind::MacroExpanded);
    assert_eq!(marker.evidence_source, "source_macro_template");
    let marker_line = marker.line_start;

    // Zero-call expansions merged later inherit the same identity (and replace the template row)
    let items = vec![
        V2ThirImplItem {
            owner: "hex::{impl#6}::from_hex".into(),
            file_path: "src/lib.rs".into(),
            line_start: header_line + 1,
            line_end: block_end - 1,
        },
        V2ThirImplItem {
            owner: "hex::{impl#7}::mark".into(),
            file_path: "src/lib.rs".into(),
            line_start: marker_line + 1,
            line_end: marker_line + 1,
        },
    ];
    merge_zero_call_macro_impls(&mut impls, &items);
    merge_zero_call_macro_impls(&mut impls, &items); // idempotent
    let merged = impls
        .iter()
        .find(|i| i.impl_def_path.as_deref() == Some("{impl#6}"))
        .expect("merged zero-call impl");
    assert_eq!(merged.trait_name, "FromHex");
    assert_eq!(merged.impl_type, "[u8; $len]");
    assert_eq!(merged.line_start, header_line);
    assert_eq!(
        impls
            .iter()
            .filter(|i| i.trait_name == "FromHex" && i.impl_kind == V2ImplKind::MacroExpanded)
            .count(),
        4
    );
    let markers: Vec<&V2TraitImplRecord> =
        impls.iter().filter(|i| i.trait_name == "Marker").collect();
    assert_eq!(markers.len(), 1, "template row replaced by its expansion");
    assert_eq!(markers[0].impl_def_path.as_deref(), Some("{impl#7}"));
    assert_eq!(markers[0].evidence_source, "rustc_thir_macro_impl");
    assert_eq!(markers[0].line_start, marker_line);

    // Persisted + queried: bounds survive into `impls` and `inspect`
    let db = persist(&dir, edges, |s| s.set_trait_impls(impls.clone()));
    let r = execute_symbol_impls(&db, &dir, "ToHex", &V2QueryOptions::default()).expect("impls");
    let entry = &arr(&r, "trait_impls")[0];
    assert_eq!(entry["impl_generics"], "<T: AsRef<[u8]>>");
    assert_eq!(entry["is_blanket"], true);
    assert_eq!(entry["where_clause"], "");
    assert_eq!(entry["impl_type_bounds"], "T: AsRef<[u8]>");
    let d = execute_symbol_impls(&db, &dir, "Describe", &V2QueryOptions::default()).expect("impls");
    assert_eq!(
        arr(&d, "trait_impls")[0]["impl_type_bounds"],
        "T: core::fmt::Debug"
    );
    let grouped =
        execute_symbol_impls(&db, &dir, "FromHex", &V2QueryOptions::default()).expect("impls");
    let g = &arr(&grouped, "trait_impls")[0];
    assert_eq!(g["count"], 4);
    assert_eq!(g["line_start"], header_line);
    let card =
        execute_unified_symbol_inspect_with_options(&db, &dir, "ToHex", &V2QueryOptions::default())
            .expect("inspect");
    let v = &card["trait_impls"]["verified_impls"][0];
    assert_eq!(v["is_blanket"], true);
    assert_eq!(v["impl_generics"], "<T: AsRef<[u8]>>");
    let _ = fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------------------------
// REQ-RUST-256.1 C — server-side MIR hazard aggregation
// ---------------------------------------------------------------------------------------------

#[test]
fn test_aggregate_mir_hazards_server_side() {
    let dir = temp_dir("hazards");
    let mut edges = Vec::new();
    for n in 3..162 {
        edges.push(edge(
            SemanticRelationKind::ImplicitTry,
            &format!("hex::{{impl#{n}}}::from_hex"),
            &format!("core::result::Result<[u8; {}], hex::FromHexError>", n - 2),
            "src/lib.rs",
            213,
        ));
        edges.push(edge(
            SemanticRelationKind::SliceUnsize,
            &format!("hex::{{impl#{n}}}::from_hex"),
            &format!("[u8; {}]", n - 2),
            "src/lib.rs",
            213,
        ));
    }
    // 2 guard drops shown individually
    for line in [300u32, 310] {
        let mut g = edge(
            SemanticRelationKind::ImplicitDrop,
            "hex::cache::from_hex",
            "std::sync::MutexGuard<'_, Cache>",
            "src/cache.rs",
            line,
        );
        g.detail_label = Some("guard".into());
        edges.push(g);
    }
    // 40 plain drops (detail_label unset -> classified from the target type)
    for i in 0..40u32 {
        edges.push(edge(
            SemanticRelationKind::ImplicitDrop,
            "hex::cache::from_hex",
            "alloc::vec::Vec<u8>",
            "src/cache.rs",
            400 + i,
        ));
    }
    let mut live = edge(
        SemanticRelationKind::LiveGuardAtCall,
        "hex::cache::from_hex",
        "hex::cache::slow_io",
        "src/cache.rs",
        305,
    );
    live.guard_types = vec!["std::sync::MutexGuard<'_, Cache>".into()];
    edges.push(live);
    edges.push(edge(
        SemanticRelationKind::VtableUnsize,
        "hex::cache::from_hex",
        "alloc::boxed::Box<dyn core::error::Error>",
        "src/cache.rs",
        320,
    ));
    let impls: Vec<V2TraitImplRecord> = (3..162).map(macro_impl).collect();
    let db = persist(&dir, edges, |s| s.set_trait_impls(impls));

    let opts = V2QueryOptions {
        limit: 20,
        ..V2QueryOptions::default()
    };
    let r = execute_symbol_hazards(&db, &dir, "from_hex", &opts).expect("hazards");
    let haz = &r["mir_hazards"];
    let tries = haz["implicit_try"].as_array().unwrap();
    assert_eq!(tries.len(), 1, "159 rows must collapse into 1 group: {r}");
    let t = &tries[0];
    assert_eq!(t["count"], 159);
    assert_eq!(t["owner_count"], 159);
    assert_eq!(t["relation"], "implicit_try");
    assert_eq!(t["file_path"], "src/lib.rs");
    assert_eq!(t["line_start"], 213);
    assert_eq!(
        t["target"],
        "core::result::Result<[u8; N], hex::FromHexError>"
    );
    let owners = t["sample_owners"].as_array().unwrap();
    assert_eq!(owners.len(), 3);
    assert!(t.get("drop_class").is_some());

    // Guard drops individually; plain drops summarized
    let drops = haz["drops_and_unwind"].as_array().unwrap();
    assert_eq!(drops.len(), 2, "{r}");
    assert!(drops.iter().all(|d| d["drop_class"] == "guard"));
    assert_eq!(haz["plain_drops_summary"]["count"], 40);
    assert_eq!(haz["lock_guards_held"].as_array().unwrap().len(), 1);
    assert_eq!(
        haz["lock_guards_held"][0]["guard_types"][0],
        "std::sync::MutexGuard<'_, Cache>"
    );
    assert_eq!(haz["vtables"].as_array().unwrap().len(), 1);
    // slice_unsize is hidden by default
    assert!(
        haz.get("slice_unsize").is_none(),
        "slice_unsize must not appear by default: {haz}"
    );
    // totals: 159 try + 42 drops + 1 guard + 1 vtable rows; 5 visible groups
    assert_eq!(r["totals"]["rows"], 203);
    assert_eq!(r["total"], 5);
    assert_eq!(r["returned"], 5);
    assert_eq!(r["truncated"], false);

    // --kind filters
    let only_try = execute_symbol_hazards(
        &db,
        &dir,
        "from_hex",
        &V2QueryOptions {
            kind_filter: Some("try".into()),
            ..opts.clone()
        },
    )
    .expect("hazards try");
    assert_eq!(only_try["total"], 1);
    assert!(only_try["mir_hazards"].get("drops_and_unwind").is_none());
    let slices = execute_symbol_hazards(
        &db,
        &dir,
        "from_hex",
        &V2QueryOptions {
            kind_filter: Some("slice".into()),
            ..opts.clone()
        },
    )
    .expect("hazards slice");
    let s = slices["mir_hazards"]["slice_unsize"].as_array().unwrap();
    assert_eq!(s.len(), 1);
    assert_eq!(s[0]["count"], 159);
    assert_eq!(s[0]["target"], "[u8; N]");
    let only_drop = execute_symbol_hazards(
        &db,
        &dir,
        "from_hex",
        &V2QueryOptions {
            kind_filter: Some("drop".into()),
            ..opts.clone()
        },
    )
    .expect("hazards drop");
    assert_eq!(only_drop["total"], 2);
    assert!(only_drop["mir_hazards"].get("implicit_try").is_none());
    let only_guard = execute_symbol_hazards(
        &db,
        &dir,
        "from_hex",
        &V2QueryOptions {
            kind_filter: Some("guard".into()),
            ..opts.clone()
        },
    )
    .expect("hazards guard");
    assert_eq!(only_guard["total"], 1);
    let only_vtable = execute_symbol_hazards(
        &db,
        &dir,
        "from_hex",
        &V2QueryOptions {
            kind_filter: Some("vtable".into()),
            ..opts.clone()
        },
    )
    .expect("hazards vtable");
    assert_eq!(only_vtable["total"], 1);

    // --full shows plain drops individually (40 distinct lines -> 40 groups)
    let full = execute_symbol_hazards(
        &db,
        &dir,
        "from_hex",
        &V2QueryOptions {
            limit: 0,
            full: true,
            kind_filter: Some("drop".into()),
            ..V2QueryOptions::default()
        },
    )
    .expect("hazards full");
    assert_eq!(
        full["mir_hazards"]["drops_and_unwind"]
            .as_array()
            .unwrap()
            .len(),
        42
    );
    assert!(full["mir_hazards"].get("plain_drops_summary").is_none());

    // Trait query reaches the same aggregated rows through the macro impl span join
    let by_trait = execute_symbol_hazards(&db, &dir, "FromHex", &opts).expect("hazards trait");
    let tt = by_trait["mir_hazards"]["implicit_try"].as_array().unwrap();
    assert_eq!(tt.len(), 1, "{by_trait}");
    assert_eq!(tt[0]["count"], 159);

    // --file scopes by edge location
    let scoped = execute_symbol_hazards(
        &db,
        &dir,
        "from_hex",
        &V2QueryOptions {
            file_filter: Some("src/cache.rs".into()),
            ..opts.clone()
        },
    )
    .expect("hazards scoped");
    assert!(
        scoped["mir_hazards"]["implicit_try"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(scoped["total"], 4);

    // inspect card is aggregated too and stays tiny
    let card = execute_unified_symbol_inspect_with_options(
        &db,
        &dir,
        "from_hex",
        &V2QueryOptions::default(),
    )
    .expect("inspect");
    assert_eq!(card["mir_hazards"]["implicit_try"][0]["count"], 159);
    assert!(serde_json::to_string(&card).unwrap().len() <= 8192);
    let _ = fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------------------------
// REQ-RUST-257.1 B-C — evidence-backed cfg hints
// ---------------------------------------------------------------------------------------------

#[test]
fn test_cfg_hint_requires_span_verified_feature_evidence() {
    let dir = temp_dir("cfg");
    let symbols = vec![
        sym(
            "hex::FromHex",
            "FromHex",
            "hex",
            "trait",
            Some("src/lib.rs"),
            Some(180),
            12,
            "workspace",
        ),
        sym(
            "hex::to_json",
            "to_json",
            "hex",
            "function",
            Some("src/gated.rs"),
            Some(15),
            1,
            "workspace",
        ),
        sym(
            "hex::always_on",
            "always_on",
            "hex",
            "function",
            Some("src/gated.rs"),
            Some(50),
            1,
            "workspace",
        ),
    ];
    let diags = vec![
        inactive(
            "src/serde_impl.rs",
            1,
            80,
            "feature = \"serde\" is disabled",
        ),
        inactive("src/lib.rs", 300, 320, "feature = \"alloc\" is enabled"),
        inactive("src/lib.rs", 400, 450, "test is disabled"),
        inactive("src/gated.rs", 10, 30, "feature = \"serde\" is disabled"),
        inactive(
            "src/alloc_gate.rs",
            1,
            10,
            "feature = \"alloc\" is disabled",
        ),
        inactive("src/ghost.rs", 1, 10, "feature = \"ghost\" is disabled"),
        inactive("src/docs.rs", 1, 10, "doc is disabled"),
        diag(
            "src/lib.rs",
            181,
            181,
            V2RaDiagnosticSeverity::Warning,
            "dead_code",
            "unused",
        ),
    ];
    let db = persist(&dir, Vec::new(), |s| {
        s.set_ra_semantic_enrichment(symbols, Vec::new());
        s.set_ra_diagnostics(diags);
        s.upsert_index_metadata_record(current_meta(
            &dir,
            "alloc",
            &["alloc", "serde", "std"],
            &["alloc"],
            "[]",
            false,
        ));
    });
    let o = V2QueryOptions::default();
    let cfg = |q: &str| -> Value {
        execute_cfg_status_query(&db, &dir, q, &o).expect("cfg")["cfg_status"].clone()
    };

    // Active symbol whose file merely contains unrelated inactive regions -> null
    let from_hex = cfg("FromHex");
    assert!(from_hex["inactive_feature_hint"].is_null(), "{from_hex}");

    // `is enabled` polarity and `test` atoms never suggest enabling a feature
    let lib = cfg("src/lib.rs");
    assert!(lib["inactive_feature_hint"].is_null(), "{lib}");
    let regions = lib["inactive_regions"].as_array().unwrap();
    assert_eq!(regions.len(), 2);
    assert_eq!(regions[0]["file_path"], "src/lib.rs");
    assert_eq!(regions[0]["lines"], serde_json::json!([300, 320]));
    assert!(
        regions[0]["message"]
            .as_str()
            .unwrap()
            .contains("feature = \"alloc\" is enabled")
    );
    assert_eq!(regions[0]["cfg_atom_kind"], "feature");
    assert_eq!(regions[0]["cfg_feature"], "alloc");
    assert_eq!(regions[0]["cfg_polarity"], "needs_disabled");
    assert_eq!(regions[1]["cfg_atom_kind"], "test");
    // compact: none of the verbose diagnostic columns
    assert!(regions[0].get("crate_name").is_none());
    assert!(regions[0].get("severity").is_none());

    // doc atom -> null
    assert!(cfg("src/docs.rs")["inactive_feature_hint"].is_null());

    // Disabled feature gate covering the queried file -> concrete hint
    let serde_file = cfg("src/serde_impl.rs");
    let hint = serde_file["inactive_feature_hint"]
        .as_str()
        .unwrap_or_else(|| panic!("expected hint: {serde_file}"));
    assert!(
        hint.contains("parseltongue index_workspace_code_graph --features serde"),
        "{hint}"
    );
    assert!(!hint.contains("alloc"), "{hint}");
    assert!(!hint.contains("std"), "{hint}");

    // Disabled feature gate covering the matched definition span -> concrete hint
    let gated = cfg("to_json");
    let ghint = gated["inactive_feature_hint"]
        .as_str()
        .unwrap_or_else(|| panic!("expected hint: {gated}"));
    assert!(ghint.contains("--features serde"), "{ghint}");
    assert!(ghint.contains("src/gated.rs"), "{ghint}");

    // Same file, but the definition sits OUTSIDE the inactive region -> null
    let outside = cfg("always_on");
    assert!(outside["inactive_feature_hint"].is_null(), "{outside}");
    assert_eq!(outside["inactive_regions"].as_array().unwrap().len(), 1);

    // Gate names a feature that is already enabled in the indexed build -> null (stale evidence)
    assert!(cfg("src/alloc_gate.rs")["inactive_feature_hint"].is_null());
    // Gate names a feature that is not an available workspace feature -> null
    assert!(cfg("src/ghost.rs")["inactive_feature_hint"].is_null());
    // Unknown symbol / unrelated file -> null and no regions
    let none = cfg("src/other.rs");
    assert!(none["inactive_feature_hint"].is_null());
    assert!(none["inactive_regions"].as_array().unwrap().is_empty());

    // inspect card: same evidence model; inactive_code never duplicated into diagnostics
    let card =
        execute_unified_symbol_inspect_with_options(&db, &dir, "FromHex", &o).expect("inspect");
    assert!(
        card["cfg_status"]["inactive_feature_hint"].is_null(),
        "{card}"
    );
    let card_diags = card["diagnostics"].as_array().unwrap();
    assert_eq!(card_diags.len(), 1);
    assert_eq!(card_diags[0]["code"], "dead_code");
    let gated_card =
        execute_unified_symbol_inspect_with_options(&db, &dir, "to_json", &o).expect("inspect");
    assert!(
        gated_card["cfg_status"]["inactive_feature_hint"]
            .as_str()
            .unwrap()
            .contains("--features serde")
    );

    // A stale snapshot never emits a hint
    fs::write(dir.join("touched.rs"), "fn changed() {}\n").unwrap();
    let stale = cfg("src/serde_impl.rs");
    assert!(stale["inactive_feature_hint"].is_null(), "{stale}");
    let _ = fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------------------------
// REQ-RUST-253.1 / 257.1 — diag, refs, bounded sql, schema --json, metadata reader
// ---------------------------------------------------------------------------------------------

#[test]
fn test_diag_refs_bounded_sql_and_schema_json() {
    let dir = temp_dir("misc");
    let symbols = hex_shaped_symbols();
    let reference = |id: &str, file: &str, line: u32, kind: &str| V2RaReferenceRecord {
        symbol_id: id.to_string(),
        symbol_short: "FromHex".to_string(),
        symbol_kind: "trait".to_string(),
        ref_kind: kind.to_string(),
        file_path: file.to_string(),
        line_start: line,
        col_start: 5,
        evidence_source: "rust_analyzer_lsif".to_string(),
    };
    let refs = vec![
        reference("hex::FromHex", "tests/roundtrip.rs", 4, "reference"),
        reference("hex::FromHex", "src/lib.rs", 180, "definition"),
        reference("hex::FromHex", "src/lib.rs", 208, "reference"),
        reference("rustc_hex::FromHex", "benches/hex.rs", 3, "reference"),
    ];
    let diags = vec![
        diag(
            "src/z.rs",
            9,
            9,
            V2RaDiagnosticSeverity::Hint,
            "needless",
            "hint z",
        ),
        diag(
            "src/b.rs",
            20,
            20,
            V2RaDiagnosticSeverity::Warning,
            "dead_code",
            "warn b20",
        ),
        diag(
            "src/b.rs",
            3,
            3,
            V2RaDiagnosticSeverity::Warning,
            "dead_code",
            "warn b3",
        ),
        diag(
            "src/a.rs",
            7,
            7,
            V2RaDiagnosticSeverity::Warning,
            "unused_imports",
            "warn a",
        ),
        diag(
            "src/m.rs",
            1,
            1,
            V2RaDiagnosticSeverity::Error,
            "E0308",
            "mismatched types",
        ),
        inactive("src/a.rs", 1, 5, "feature = \"serde\" is disabled"),
    ];
    let db = persist(&dir, hex_shaped_edges(), |s| {
        s.set_ra_semantic_enrichment(symbols, refs);
        s.set_ra_diagnostics(diags);
    });
    let o = V2QueryOptions {
        limit: 50,
        ..V2QueryOptions::default()
    };

    // diag: ordered by (severity_rank, file_path, line_start, col_start), inactive_code hidden
    let d = execute_diagnostics_query(&db, &dir, None, &o).expect("diag");
    let msgs: Vec<&str> = arr(&d, "diagnostics")
        .iter()
        .map(|x| x["message"].as_str().unwrap())
        .collect();
    assert_eq!(
        msgs,
        vec![
            "mismatched types",
            "warn a",
            "warn b3",
            "warn b20",
            "hint z"
        ]
    );
    assert_eq!(d["total"], 5);
    assert_eq!(d["returned"], 5);
    assert_eq!(d["truncated"], false);
    let with_inactive = execute_diagnostics_query(
        &db,
        &dir,
        None,
        &V2QueryOptions {
            include_inactive: true,
            ..o.clone()
        },
    )
    .expect("diag inactive");
    assert_eq!(with_inactive["total"], 6);
    let warnings = execute_diagnostics_query(
        &db,
        &dir,
        None,
        &V2QueryOptions {
            severity_filter: Some("warning".into()),
            limit: 2,
            ..V2QueryOptions::default()
        },
    )
    .expect("diag warnings");
    assert_eq!(warnings["total"], 3);
    assert_eq!(warnings["returned"], 2);
    assert_eq!(warnings["truncated"], true);
    let by_file = execute_diagnostics_query(&db, &dir, Some("src/b.rs"), &o).expect("diag file");
    assert_eq!(by_file["total"], 2);
    assert_eq!(arr(&by_file, "diagnostics")[0]["line_start"], 3);

    // refs: workspace-only by default
    let r = execute_symbol_refs(&db, &dir, "FromHex", &o).expect("refs");
    assert_eq!(r["total"], 3, "{r}");
    assert_eq!(r["returned"], 3);
    assert_eq!(r["truncated"], false);
    let ref_files: Vec<&str> = arr(&r, "references")
        .iter()
        .map(|x| x["file_path"].as_str().unwrap())
        .collect();
    assert_eq!(
        ref_files,
        vec!["src/lib.rs", "src/lib.rs", "tests/roundtrip.rs"]
    );
    let r_deps = execute_symbol_refs(
        &db,
        &dir,
        "FromHex",
        &V2QueryOptions {
            include_deps: true,
            ..o.clone()
        },
    )
    .expect("refs deps");
    assert_eq!(r_deps["total"], 4);
    let r_capped = execute_symbol_refs(
        &db,
        &dir,
        "FromHex",
        &V2QueryOptions {
            limit: 1,
            ..V2QueryOptions::default()
        },
    )
    .expect("refs capped");
    assert_eq!(r_capped["returned"], 1);
    assert_eq!(r_capped["truncated"], true);

    // callers surfaces reference sites that have no call edge
    let callers = execute_symbol_callers(&db, &dir, "FromHex", &o).expect("callers");
    let unresolved = arr(&callers, "unresolved_reference_sites");
    assert!(
        unresolved
            .iter()
            .any(|u| u["file_path"] == "tests/roundtrip.rs" && u["line_start"] == 4),
        "{callers}"
    );
    assert!(!unresolved.iter().any(|u| u["line_start"] == 180));

    // sql: default cap 50, explicit cap, 0 = unbounded
    let sql = "SELECT owner, line_start FROM v2_edges ORDER BY owner";
    let capped = execute_readonly_sql_json_bounded(&db, sql, None).expect("sql");
    assert_eq!(capped["rows"].as_array().unwrap().len(), 50);
    assert_eq!(capped["returned_rows"], 50);
    assert_eq!(capped["total_rows"], 167);
    assert_eq!(capped["truncated"], true);
    assert_eq!(
        capped["columns"],
        serde_json::json!(["owner", "line_start"])
    );
    let three = execute_readonly_sql_json_bounded(&db, sql, Some(3)).expect("sql");
    assert_eq!(three["returned_rows"], 3);
    assert_eq!(three["truncated"], true);
    let all = execute_readonly_sql_json_bounded(&db, sql, Some(0)).expect("sql");
    assert_eq!(all["returned_rows"], 167);
    assert_eq!(all["total_rows"], 167);
    assert_eq!(all["truncated"], false);
    assert!(execute_readonly_sql_json_bounded(&db, "SELEC nope", None).is_err());

    // schema --json: tables + views with columns and row counts
    let schema = inspect_database_schema_json(&db).expect("schema");
    let tables = arr(&schema, "tables");
    let edges_table = tables
        .iter()
        .find(|t| t["name"] == "v2_edges")
        .expect("v2_edges table");
    assert_eq!(edges_table["row_count"], 167);
    let cols: Vec<&str> = edges_table["columns"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert!(cols.contains(&"relation") && cols.contains(&"guard_types_json"));
    assert!(edges_table["columns"][0]["type"].as_str().is_some());
    for name in [
        "v2_ra_symbols",
        "v2_ra_references",
        "v2_trait_impls",
        "v2_diagnostics",
        "v2_index_metadata",
    ] {
        assert!(tables.iter().any(|t| t["name"] == name), "missing {name}");
    }
    let views = arr(&schema, "views");
    let mir_view = views
        .iter()
        .find(|v| v["name"] == "v2_mir_control_flow")
        .expect("v2_mir_control_flow view");
    assert_eq!(mir_view["row_count"], 163);
    assert!(views.iter().any(|v| v["name"] == "v2_call_edges"));
    assert!(
        schema["enums"]["v2_edges.relation"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == "implicit_try")
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_read_snapshot_metadata_v210_columns_and_legacy_fallback() {
    let dir = temp_dir("meta");
    let coverage = r#"[{"package":"demo","kind":"lib","name":"demo","status":"indexed","build_config":"default:demo:lib"}]"#;
    let db = persist(&dir, Vec::new(), |s| {
        s.upsert_index_metadata_record(current_meta(
            &dir,
            "serde",
            &["serde", "std"],
            &["serde", "std"],
            coverage,
            true,
        ));
    });
    let rows = read_snapshot_index_metadata(&db).expect("meta");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].target_coverage_json, coverage);
    assert_eq!(rows[0].effective_features_json, "[\"serde\",\"std\"]");
    assert!(rows[0].include_tests);

    // Legacy (pre-v2.1.0) 17-column table still reads, with neutral defaults
    let legacy_db = dir.join("legacy.duckdb");
    {
        let conn = duckdb::Connection::open(&legacy_db).expect("open legacy");
        conn.execute_batch(
            "CREATE TABLE v2_index_metadata (
                features_csv VARCHAR NOT NULL, file_count BIGINT NOT NULL,
                max_mtime_ns VARCHAR NOT NULL, total_bytes BIGINT NOT NULL,
                rustc_version VARCHAR NOT NULL, git_rev VARCHAR,
                index_attempt_id VARCHAR NOT NULL, indexed_at_epoch_ms BIGINT NOT NULL,
                cbm_indexed BOOLEAN NOT NULL, freshness VARCHAR NOT NULL,
                available_features_json VARCHAR NOT NULL, indexed_packages_csv VARCHAR NOT NULL,
                cbm_project_name VARCHAR, ra_lsif_status VARCHAR NOT NULL,
                ra_diagnostics_status VARCHAR NOT NULL, manifest_mtime_ns VARCHAR NOT NULL,
                inactive_code_files_json VARCHAR NOT NULL
            );
            INSERT INTO v2_index_metadata VALUES
                ('audit', 3, '77', 900, 'rustc 1.99.0', NULL, 'old', 5, true, 'current',
                 '[\"audit\"]', 'demo', NULL, 'ok', 'ok', '0', '[]');",
        )
        .expect("legacy schema");
    }
    let legacy = read_snapshot_index_metadata(&legacy_db).expect("legacy meta");
    assert_eq!(legacy.len(), 1);
    assert_eq!(legacy[0].features_csv, "audit");
    assert_eq!(legacy[0].file_stamp.file_count, 3);
    assert_eq!(legacy[0].target_coverage_json, "[]");
    assert_eq!(legacy[0].effective_features_json, "[]");
    assert!(!legacy[0].include_tests);
    let _ = fs::remove_dir_all(&dir);
}

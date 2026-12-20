#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::path::Path;
use std::time::Duration;

use parseltongue_core_row_types::{
    BuildConfigIdentityKey, EvidenceProvenanceKind, SemanticRelationKind, V2RaDiagnosticRecord,
    V2RaDiagnosticSeverity, V2RaReferenceRecord, V2RaSymbolRecord, V2SemanticEdgeRecord,
    V2SourceSpanRange,
};
use parseltongue_table_store_traits::V2AdjacencyWritePort;
use parseltongue_v2_rustc_adapter::{
    V2IndexedAdjacencyStore, execute_trait_impl_audit, extract_workspace_ra_diagnostics,
    parse_ra_diagnostics_output,
};

#[test]
fn test_parse_ra_diagnostics_multiline() {
    let ws = Path::new("/tmp/fake-bincode");
    let sample = [
        r#"at crate bincode, file /tmp/fake-bincode/src/de/mod.rs: Error RustcHardError("E0282") from LineCol { line: 221, col: 31 } to LineCol { line: 221, col: 35 }: type annotations needed"#,
        "full type: `Result<{unknown}, {unknown}>`",
        "",
        r#"at crate test, file /tmp/fake-bincode/tests/test.rs: WeakWarning RaLint("inactive_code", WeakWarning) from LineCol { line: 155, col: 2 } to LineCol { line: 176, col: 1 }: code is inactive due to #[cfg] directives: test is disabled"#,
    ]
    .join("\n");

    let diags = parse_ra_diagnostics_output(&sample, ws);
    assert_eq!(diags.len(), 2, "expected 2 parsed diagnostics");
    assert_eq!(diags[0].crate_name, "bincode");
    assert_eq!(diags[0].file_path, "src/de/mod.rs");
    assert_eq!(diags[0].line_start, 222);
    assert_eq!(diags[0].line_end, 222);
    assert_eq!(diags[0].col_start, 32);
    assert_eq!(diags[0].severity, V2RaDiagnosticSeverity::Error);
    assert!(diags[0].message.contains("full type:"));
    assert_eq!(diags[0].evidence_source, "rust_analyzer");

    assert_eq!(diags[1].crate_name, "test");
    assert_eq!(diags[1].file_path, "tests/test.rs");
    assert_eq!(diags[1].line_start, 156);
    assert_eq!(diags[1].line_end, 177);
    assert_eq!(diags[1].severity, V2RaDiagnosticSeverity::WeakWarning);
}

#[test]
fn test_store_roundtrips_ra_diagnostics() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db = dir.path().join("graph.duckdb");
    let mut store = V2IndexedAdjacencyStore::new();
    store
        .replace_build_config_edges(
            &BuildConfigIdentityKey("default:demo:lib".to_string()),
            "demo",
            vec![V2SemanticEdgeRecord {
                build_config: BuildConfigIdentityKey("default:demo:lib".to_string()),
                relation: SemanticRelationKind::DirectFnDefCall,
                owner: "demo::a".to_string(),
                target: "demo::b".to_string(),
                span: V2SourceSpanRange {
                    relative_file_path: "src/lib.rs".to_string(),
                    line_columns: [1, 1, 1, 5],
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
        .expect("edges");
    store.set_ra_diagnostics(vec![V2RaDiagnosticRecord {
        crate_name: "demo".to_string(),
        file_path: "src/lib.rs".to_string(),
        line_start: 10,
        line_end: 10,
        col_start: 5,
        severity: V2RaDiagnosticSeverity::Warning,
        code: r#"RaLint("unused_variables", Warning)"#.to_string(),
        code_source: "ra_lint".to_string(),
        severity_rank: 2,
        message: "unused variable: x".to_string(),
        evidence_source: "ra_diagnostics".to_string(),
    }]);
    store
        .persist_indexed_dataset_snapshot(&db)
        .expect("persist");
    let reloaded = V2IndexedAdjacencyStore::load_indexed_dataset_snapshot(&db).expect("reload");
    assert_eq!(reloaded.ra_diagnostic_records().len(), 1);
    assert_eq!(reloaded.ra_diagnostic_records()[0].file_path, "src/lib.rs");
    assert_eq!(reloaded.ra_diagnostic_records()[0].line_start, 10);
}

#[test]
fn test_legacy_snapshot_loads_cleanly() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db = dir.path().join("legacy.duckdb");
    let mut store = V2IndexedAdjacencyStore::new();
    store
        .replace_build_config_edges(
            &BuildConfigIdentityKey("default:demo:lib".to_string()),
            "demo",
            Vec::new(),
        )
        .expect("edges");
    store
        .persist_indexed_dataset_snapshot(&db)
        .expect("persist");
    let reloaded = V2IndexedAdjacencyStore::load_indexed_dataset_snapshot(&db).expect("reload");
    assert!(reloaded.ra_diagnostic_records().is_empty());
}

#[test]
fn test_extract_live_ra_diagnostics() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"mini_ra_diag\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .expect("cargo toml");
    std::fs::create_dir_all(dir.path().join("src")).expect("src");
    std::fs::write(
        dir.path().join("src/lib.rs"),
        "pub fn broken() -> u32 { let x: u32 = \"oops\"; x }\n",
    )
    .expect("lib.rs");

    let extracted = extract_workspace_ra_diagnostics(dir.path(), Duration::from_secs(45))
        .expect("extract diagnostics");
    assert!(!extracted.timed_out);
    assert!(
        !extracted.diagnostics.is_empty(),
        "expected >= 1 live rust-analyzer diagnostic for type mismatch"
    );
    assert!(
        extracted
            .diagnostics
            .iter()
            .any(|d| d.file_path == "src/lib.rs" && d.severity == V2RaDiagnosticSeverity::Error),
        "expected Error diagnostic in src/lib.rs, got: {:?}",
        extracted.diagnostics
    );
}

#[test]
fn test_impls_filters_use_and_bounds() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir_all(dir.path().join("src")).expect("src");
    std::fs::write(
        dir.path().join("src/lib.rs"),
        [
            "pub trait Greeter {",
            "    fn hi(&self) -> u32;",
            "    fn bye(&self) -> u32 { 0 }",
            "}",
            "pub struct Alpha;",
            "pub struct Beta;",
            "impl Greeter for Alpha {",
            "    fn hi(&self) -> u32 { 1 }",
            "}",
            "impl Greeter for Beta {",
            "    fn hi(&self) -> u32 { 2 }",
            "    fn bye(&self) -> u32 { 3 }",
            "}",
            "use crate::Greeter as G;",
            "pub fn run<T: Greeter>(x: &T) -> u32 { x.hi() }",
        ]
        .join("\n"),
    )
    .expect("lib.rs");

    let db = dir.path().join("graph.duckdb");
    let mut store = V2IndexedAdjacencyStore::new();
    store
        .replace_build_config_edges(
            &BuildConfigIdentityKey("default:demo:lib".to_string()),
            "demo",
            Vec::new(),
        )
        .expect("edges");
    store.set_ra_semantic_enrichment(
        vec![V2RaSymbolRecord {
            symbol_id: "demo::Greeter".to_string(),
            symbol_short: "Greeter".to_string(),
            module_path: "demo".to_string(),
            symbol_kind: "trait".to_string(),
            signature: "pub trait Greeter".to_string(),
            def_file: Some("src/lib.rs".to_string()),
            def_line: Some(1),
            ref_count: 4,
            evidence_source: "ra_lsif".to_string(),
            origin: "workspace".to_string(),
        }],
        vec![
            V2RaReferenceRecord {
                symbol_id: "demo::Greeter".to_string(),
                symbol_short: "Greeter".to_string(),
                symbol_kind: "trait".to_string(),
                ref_kind: "reference".to_string(),
                file_path: "src/lib.rs".to_string(),
                line_start: 7,
                col_start: 6,
                evidence_source: "ra_lsif".to_string(),
            },
            V2RaReferenceRecord {
                symbol_id: "demo::Greeter".to_string(),
                symbol_short: "Greeter".to_string(),
                symbol_kind: "trait".to_string(),
                ref_kind: "reference".to_string(),
                file_path: "src/lib.rs".to_string(),
                line_start: 10,
                col_start: 6,
                evidence_source: "ra_lsif".to_string(),
            },
            V2RaReferenceRecord {
                symbol_id: "demo::Greeter".to_string(),
                symbol_short: "Greeter".to_string(),
                symbol_kind: "trait".to_string(),
                ref_kind: "reference".to_string(),
                file_path: "src/lib.rs".to_string(),
                line_start: 14,
                col_start: 12,
                evidence_source: "ra_lsif".to_string(),
            },
            V2RaReferenceRecord {
                symbol_id: "demo::Greeter".to_string(),
                symbol_short: "Greeter".to_string(),
                symbol_kind: "trait".to_string(),
                ref_kind: "reference".to_string(),
                file_path: "src/lib.rs".to_string(),
                line_start: 15,
                col_start: 15,
                evidence_source: "ra_lsif".to_string(),
            },
        ],
    );
    store
        .persist_indexed_dataset_snapshot(&db)
        .expect("persist");

    let out = execute_trait_impl_audit(&db, dir.path(), "Greeter", None).expect("audit");
    let impls = out["implementations"].as_array().expect("impls array");
    let others = out["other_references"]
        .as_array()
        .expect("other_references");
    assert_eq!(impls.len(), 2, "expected only the 2 impl blocks: {out}");
    assert_eq!(
        others.len(),
        2,
        "expected use + bound in other_references: {out}"
    );
    assert_eq!(out["default_methods_status"], "enumerated");
    assert_eq!(impls[0]["overridden_methods"], serde_json::json!(["hi"]));
    assert_eq!(
        impls[0]["inherited_default_methods"],
        serde_json::json!(["bye"])
    );
    assert_eq!(
        impls[1]["overridden_methods"],
        serde_json::json!(["hi", "bye"])
    );
    assert_eq!(impls[1]["inherited_default_methods"], serde_json::json!([]));
}

#[test]
fn test_impls_marks_external_trait_status() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir_all(dir.path().join("src/ser")).expect("src/ser");
    std::fs::write(
        dir.path().join("src/ser/mod.rs"),
        [
            "pub struct Serializer;",
            "pub struct SizeChecker;",
            "impl serde::Serializer for &mut Serializer {",
            "    fn serialize_bool(self, _v: bool) {}",
            "}",
            "impl serde::Serializer for &mut SizeChecker {",
            "    fn serialize_bool(self, _v: bool) {}",
            "}",
        ]
        .join("\n"),
    )
    .expect("mod.rs");

    let db = dir.path().join("graph.duckdb");
    let mut store = V2IndexedAdjacencyStore::new();
    store
        .replace_build_config_edges(
            &BuildConfigIdentityKey("default:bincode:lib".to_string()),
            "bincode",
            Vec::new(),
        )
        .expect("edges");
    store.set_ra_semantic_enrichment(
        vec![V2RaSymbolRecord {
            symbol_id: "serde_core::ser::Serializer".to_string(),
            symbol_short: "Serializer".to_string(),
            module_path: "serde_core::ser".to_string(),
            symbol_kind: "trait".to_string(),
            signature: "pub trait Serializer".to_string(),
            def_file: None,
            def_line: None,
            ref_count: 2,
            evidence_source: "ra_lsif".to_string(),
            origin: "dependency".to_string(),
        }],
        vec![
            V2RaReferenceRecord {
                symbol_id: "serde_core::ser::Serializer".to_string(),
                symbol_short: "Serializer".to_string(),
                symbol_kind: "trait".to_string(),
                ref_kind: "reference".to_string(),
                file_path: "src/ser/mod.rs".to_string(),
                line_start: 3,
                col_start: 13,
                evidence_source: "ra_lsif".to_string(),
            },
            V2RaReferenceRecord {
                symbol_id: "serde_core::ser::Serializer".to_string(),
                symbol_short: "Serializer".to_string(),
                symbol_kind: "trait".to_string(),
                ref_kind: "reference".to_string(),
                file_path: "src/ser/mod.rs".to_string(),
                line_start: 6,
                col_start: 13,
                evidence_source: "ra_lsif".to_string(),
            },
        ],
    );
    store
        .persist_indexed_dataset_snapshot(&db)
        .expect("persist");

    let out = execute_trait_impl_audit(&db, dir.path(), "serde::Serializer", None).expect("audit");
    let impls = out["implementations"].as_array().expect("impls array");
    assert_eq!(impls.len(), 2);
    assert_eq!(
        out["default_methods_status"],
        "external_trait_defaults_not_enumerated"
    );
    assert!(
        impls[1]["impl_header"]
            .as_str()
            .unwrap_or("")
            .contains("SizeChecker")
    );
}

#[test]
fn test_sop_documents_six_tables() {
    let sop = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/parseltongue-sop/SOP.md"),
    )
    .expect("read SOP.md");
    for required in [
        "v2_edges",
        "v2_ra_symbols",
        "v2_ra_references",
        "v2_trait_impls",
        "v2_diagnostics",
        "v2_index_metadata",
        "parseltongue inspect",
        "default features",
    ] {
        assert!(sop.contains(required), "SOP.md must document `{required}`");
    }
}

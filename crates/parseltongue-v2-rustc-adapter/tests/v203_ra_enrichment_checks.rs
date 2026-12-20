#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::path::Path;

use parseltongue_core_row_types::{
    BuildConfigIdentityKey, EvidenceProvenanceKind, SemanticRelationKind, V2RaReferenceRecord,
    V2RaSymbolRecord, V2SemanticEdgeRecord, V2SourceSpanRange, V2SymbolLookupRequest,
};
use parseltongue_table_store_traits::V2AdjacencyWritePort;
use parseltongue_v2_rustc_adapter::{
    V2IndexedAdjacencyStore, execute_ranked_symbol_lookup, extract_workspace_semantic_enrichment,
    parse_lsif_semantic_enrichment,
};

#[test]
fn test_parse_lsif_extracts_trait_refs() {
    let ws = Path::new("/tmp/fake-bincode");
    let lsif = [
        r#"{"id":1,"type":"vertex","label":"document","uri":"file:///tmp/fake-bincode/src/ser/mod.rs"}"#,
        r#"{"id":2,"type":"vertex","label":"range","start":{"line":33,"character":40},"end":{"line":33,"character":50}}"#,
        r#"{"id":3,"type":"vertex","label":"range","start":{"line":226,"character":32},"end":{"line":226,"character":42}}"#,
        r#"{"id":4,"type":"edge","label":"contains","outV":1,"inVs":[2,3]}"#,
        r#"{"id":10,"type":"vertex","label":"resultSet"}"#,
        r#"{"id":11,"type":"edge","label":"next","outV":2,"inV":10}"#,
        r#"{"id":12,"type":"edge","label":"next","outV":3,"inV":10}"#,
        r#"{"id":20,"type":"vertex","label":"hoverResult","result":{"contents":{"kind":"markdown","value":"\n```rust\nserde_core::ser\n```\n\n```rust\npub trait Serializer: Sized\n```"}}}"#,
        r#"{"id":21,"type":"edge","label":"textDocument/hover","outV":10,"inV":20}"#,
        r#"{"id":30,"type":"vertex","label":"referenceResult"}"#,
        r#"{"id":31,"type":"edge","label":"textDocument/references","outV":10,"inV":30}"#,
        r#"{"id":32,"type":"edge","label":"item","outV":30,"inVs":[2,3],"document":1,"property":"references"}"#,
        r#"{"id":40,"type":"vertex","label":"moniker","scheme":"rust-analyzer","identifier":"serde_core::ser::Serializer"}"#,
        r#"{"id":41,"type":"edge","label":"moniker","outV":10,"inV":40}"#,
    ]
    .join("\n");

    let (symbols, refs) = parse_lsif_semantic_enrichment(&lsif, ws).expect("parse ok");
    assert_eq!(symbols.len(), 1, "expected 1 trait symbol");
    assert_eq!(symbols[0].symbol_short, "Serializer");
    assert_eq!(symbols[0].symbol_kind, "trait");
    assert_eq!(symbols[0].module_path, "serde_core::ser");
    assert!(symbols[0].signature.contains("pub trait Serializer"));
    assert_eq!(refs.len(), 2, "expected both impl reference sites");
    let lines: Vec<u32> = refs.iter().map(|r| r.line_start).collect();
    assert_eq!(lines, vec![34, 227]);
}

#[test]
fn test_store_roundtrips_ra_semantic_tables() {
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
                    line_columns: [5, 1, 5, 10],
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
    store.set_ra_semantic_enrichment(
        vec![V2RaSymbolRecord {
            symbol_id: "serde::Serializer".to_string(),
            symbol_short: "Serializer".to_string(),
            module_path: "serde::ser".to_string(),
            symbol_kind: "trait".to_string(),
            signature: "pub trait Serializer: Sized".to_string(),
            def_file: None,
            def_line: None,
            ref_count: 2,
            evidence_source: "ra_lsif".to_string(),
            origin: "dependency".to_string(),
        }],
        vec![
            V2RaReferenceRecord {
                symbol_id: "serde::Serializer".to_string(),
                symbol_short: "Serializer".to_string(),
                symbol_kind: "trait".to_string(),
                ref_kind: "reference".to_string(),
                file_path: "src/ser/mod.rs".to_string(),
                line_start: 34,
                col_start: 41,
                evidence_source: "ra_lsif".to_string(),
            },
            V2RaReferenceRecord {
                symbol_id: "serde::Serializer".to_string(),
                symbol_short: "Serializer".to_string(),
                symbol_kind: "trait".to_string(),
                ref_kind: "reference".to_string(),
                file_path: "src/ser/mod.rs".to_string(),
                line_start: 227,
                col_start: 33,
                evidence_source: "ra_lsif".to_string(),
            },
        ],
    );
    store
        .persist_indexed_dataset_snapshot(&db)
        .expect("persist");
    let reloaded = V2IndexedAdjacencyStore::load_indexed_dataset_snapshot(&db).expect("reload");
    assert_eq!(reloaded.ra_symbol_records().len(), 1);
    assert_eq!(reloaded.ra_reference_records().len(), 2);
}

#[test]
fn test_lookup_returns_ra_trait_references() {
    let dir = tempfile::tempdir().expect("tempdir");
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
            symbol_id: "serde::Serializer".to_string(),
            symbol_short: "Serializer".to_string(),
            module_path: "serde::ser".to_string(),
            symbol_kind: "trait".to_string(),
            signature: "pub trait Serializer: Sized".to_string(),
            def_file: None,
            def_line: None,
            ref_count: 2,
            evidence_source: "ra_lsif".to_string(),
            origin: "dependency".to_string(),
        }],
        vec![
            V2RaReferenceRecord {
                symbol_id: "serde::Serializer".to_string(),
                symbol_short: "Serializer".to_string(),
                symbol_kind: "trait".to_string(),
                ref_kind: "reference".to_string(),
                file_path: "src/ser/mod.rs".to_string(),
                line_start: 34,
                col_start: 41,
                evidence_source: "ra_lsif".to_string(),
            },
            V2RaReferenceRecord {
                symbol_id: "serde::Serializer".to_string(),
                symbol_short: "Serializer".to_string(),
                symbol_kind: "trait".to_string(),
                ref_kind: "reference".to_string(),
                file_path: "src/ser/mod.rs".to_string(),
                line_start: 227,
                col_start: 33,
                evidence_source: "ra_lsif".to_string(),
            },
        ],
    );
    store
        .persist_indexed_dataset_snapshot(&db)
        .expect("persist");

    let out = execute_ranked_symbol_lookup(
        &db,
        &V2SymbolLookupRequest {
            symbol: "serde::Serializer".to_string(),
            file_filter: Some("src/ser/mod.rs".to_string()),
            line_hint: None,
            limit: 5,
        },
    )
    .expect("lookup");

    let sem_syms = out["semantic_symbols"]
        .as_array()
        .expect("semantic_symbols array");
    let sem_refs = out["semantic_references"]
        .as_array()
        .expect("semantic_references array");
    assert_eq!(sem_syms.len(), 1);
    assert_eq!(sem_refs.len(), 2);
}

#[test]
fn test_index_enriches_clean_crate_symbols() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"mini_ra_enrich\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .expect("cargo toml");
    std::fs::create_dir_all(dir.path().join("src")).expect("src");
    std::fs::write(
        dir.path().join("src/lib.rs"),
        "pub trait Greeter { fn hi(&self) -> u32; }\npub struct Alpha;\npub struct Beta;\nimpl Greeter for Alpha { fn hi(&self) -> u32 { 1 } }\nimpl Greeter for Beta { fn hi(&self) -> u32 { 2 } }\n",
    )
    .expect("lib.rs");

    let enriched = extract_workspace_semantic_enrichment(dir.path()).expect("ra enrich");
    assert!(
        enriched
            .symbols
            .iter()
            .any(|s| s.symbol_short == "Greeter" && s.symbol_kind == "trait"),
        "expected Greeter trait symbol, got: {:?}",
        enriched.symbols
    );
    let greeter_refs: Vec<u32> = enriched
        .references
        .iter()
        .filter(|r| r.symbol_short == "Greeter")
        .map(|r| r.line_start)
        .collect();
    assert!(
        greeter_refs.contains(&4) && greeter_refs.contains(&5),
        "expected Greeter referenced on impl lines 4 and 5, got: {:?}",
        greeter_refs
    );
}

#[test]
fn test_sop_documents_all_six_tables() {
    let sop = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/parseltongue-sop/SOP.md"),
    )
    .expect("read SOP.md");
    for table in [
        "v2_edges",
        "v2_ra_symbols",
        "v2_ra_references",
        "v2_trait_impls",
        "v2_diagnostics",
        "v2_index_metadata",
    ] {
        assert!(sop.contains(table), "SOP.md must document table {table}");
    }
}

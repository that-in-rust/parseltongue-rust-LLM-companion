#![forbid(unsafe_code)]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::path::Path;

use parseltongue_core_row_types::{
    EVIDENCE_SOURCE_RUST_ANALYZER, V2DefaultMethodsStatus, V2ImplKind, V2TraitImplRecord,
};
use parseltongue_v2_rustc_adapter::{
    build_cli_guidance_payload, is_pure_reexport_barrel_file, merge_zero_call_macro_impls,
    parse_ra_diagnostics_output, parse_thir_impl_items,
};

#[test]
fn test_classify_barrel_reexport_files() {
    let barrel = r#"
//! Crate root documentation.
#![allow(dead_code)]

pub mod clients;
mod db;
pub use db::Db;
pub use crate::clients::{Client, BufferedClient};
extern crate alloc;
pub type Error = Box<dyn std::error::Error + Send + Sync>;
pub type Result<T> = std::result::Result<T, Error>;
"#;
    assert!(
        is_pure_reexport_barrel_file(barrel),
        "pure mod/use/type barrel file must be classified as barrel"
    );

    let with_fn = r#"
use crate::Codec;

pub fn encode_framed_json<C: Codec>(codec: &C, input: &[u8]) -> Result<String, ()> {
    let _ = (codec, input);
    Ok(String::new())
}
"#;
    assert!(
        !is_pure_reexport_barrel_file(with_fn),
        "file with fn item must NOT be classified as barrel"
    );

    let with_impl = r#"
pub struct Foo;
impl Foo {
    pub fn bar(&self) {}
}
"#;
    assert!(
        !is_pure_reexport_barrel_file(with_impl),
        "file with impl block must NOT be classified as barrel"
    );
}

#[test]
fn test_parse_thir_impl_headers() {
    let sample_thir = r#"
DefId(0:33 ~ codec_core[3259]::{impl#8}::codec_tag):
Thir {
    body_type: Fn(
        fn() -> &'{erased} str,
    ),
    attributes: {},
    arms: [],
    blocks: [
        Block {
            targeted_by_break: false,
            region_scope: Node(1),
            span: codec-core/src/lib.rs:21:10: 21:18 (#8),
            stmts: [],
            expr: Some(
                e1,
            ),
            safety_mode: Safe,
        },
    ],
}
DefId(0:34 ~ codec_core[3259]::{impl#9}::codec_tag):
Thir {
    body_type: Fn(
        fn() -> &'{erased} str,
    ),
    blocks: [
        Block {
            span: codec-core/src/lib.rs:55:10: 55:18 (#9),
        },
    ],
}
"#;
    let items = parse_thir_impl_items(sample_thir);
    assert_eq!(items.len(), 2, "expected 2 zero-call THIR impl items");
    assert_eq!(items[0].owner, "codec_core[3259]::{impl#8}::codec_tag");
    assert_eq!(items[0].file_path, "codec-core/src/lib.rs");
    assert_eq!(items[0].line_start, 21);

    let mut records = vec![V2TraitImplRecord {
        trait_name: "Codec".into(),
        impl_type: "FastCodec".into(),
        impl_kind: V2ImplKind::Trait,
        impl_header: "impl Codec for FastCodec".into(),
        file_path: "codec-core/src/lib.rs".into(),
        line_start: 40,
        line_end: 53,
        overridden_methods: vec!["encode".into()],
        inherited_default_methods: vec!["is_compact".into()],
        default_methods_status: V2DefaultMethodsStatus::Enumerated,
        evidence_source: "rustc_thir_verified".into(),
        impl_def_path: None,
        impl_generics: String::new(),
        where_clause: String::new(),
        is_blanket: false,
    }];

    merge_zero_call_macro_impls(&mut records, &items);
    let macro_rows: Vec<&V2TraitImplRecord> = records
        .iter()
        .filter(|r| r.impl_kind == V2ImplKind::MacroExpanded)
        .collect();
    assert_eq!(macro_rows.len(), 2);
    assert_eq!(macro_rows[0].impl_type, "{impl#8}");
    assert_eq!(macro_rows[0].overridden_methods, vec!["codec_tag"]);
    assert_eq!(
        macro_rows[0].default_methods_status,
        V2DefaultMethodsStatus::NotApplicable
    );
    assert_eq!(macro_rows[0].evidence_source, "rustc_thir_macro_impl");

    // Merging a second time must not duplicate existing macro rows
    merge_zero_call_macro_impls(&mut records, &items);
    assert_eq!(
        records
            .iter()
            .filter(|r| r.impl_kind == V2ImplKind::MacroExpanded)
            .count(),
        2
    );
}

#[test]
fn test_build_guidance_example_queries() {
    let payload = build_cli_guidance_payload(
        &["serde".to_string(), "audit".to_string()],
        &["src/serde_bridge.rs".to_string()],
        Some("FastCodec"),
        Some("src/lib.rs"),
    );
    assert!(
        payload
            .sop_reminder
            .contains("parseltongue show_agent_operating_guide")
    );
    assert!(
        payload
            .sop_reminder
            .contains("parseltongue-rust-navigation")
    );
    assert!(
        (5..=6).contains(&payload.example_queries.len()),
        "expected 5-6 example queries, got {}",
        payload.example_queries.len()
    );
    let joined = payload.example_queries.join("\n");
    assert!(joined.contains("--features serde"));
    assert!(joined.contains("parseltongue inspect_symbol_full_context FastCodec"));
    assert!(joined.contains("v2_trait_impls"));
    assert!(joined.contains("v2_mir_control_flow"));
    assert!(joined.contains("v2_diagnostics"));
    assert!(joined.contains("parseltongue run_readonly_sql_query"));
    assert!(!joined.contains("parseltongue sql "));
    assert!(joined.contains("v2_call_edges"));
}

#[test]
fn test_normalize_ra_diagnostic_source() {
    let sample = "at crate demo, file /ws/src/lib.rs: WeakWarning RaLint(\"inactive_code\", WeakWarning) from LineCol { line: 3, col: 0 } to LineCol { line: 3, col: 20 }: code is inactive\n";
    let diags = parse_ra_diagnostics_output(sample, Path::new("/ws"));
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].evidence_source, EVIDENCE_SOURCE_RUST_ANALYZER);
}

#[test]
fn test_resolve_cooldown_precedence_default() {
    use parseltongue_core_row_types::{DEFAULT_INDEX_COOLDOWN_SECS, V2WorkspaceIndexConfig};
    use parseltongue_v2_rustc_adapter::resolve_effective_cooldown_secs;

    assert_eq!(DEFAULT_INDEX_COOLDOWN_SECS, 300);
    assert_eq!(V2WorkspaceIndexConfig::default().cooldown_secs, 300);
    assert_eq!(resolve_effective_cooldown_secs(None, None), 300);
    let persisted = V2WorkspaceIndexConfig { cooldown_secs: 1 };
    assert_eq!(resolve_effective_cooldown_secs(None, Some(&persisted)), 1);
    assert_eq!(
        resolve_effective_cooldown_secs(Some(45), Some(&persisted)),
        45
    );
}

#[test]
fn test_persist_workspace_cooldown_config() {
    use parseltongue_core_row_types::V2WorkspaceIndexConfig;
    use parseltongue_v2_rustc_adapter::{
        read_workspace_index_config, write_workspace_index_config,
    };

    let tmp = std::env::temp_dir().join("pt-v206-config-roundtrip");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).expect("mkdir");

    assert_eq!(read_workspace_index_config(&tmp).expect("read empty"), None);
    let saved_path =
        write_workspace_index_config(&tmp, &V2WorkspaceIndexConfig { cooldown_secs: 1 })
            .expect("write config");
    assert!(saved_path.ends_with(".parseltongue/config.json"));
    assert_eq!(
        read_workspace_index_config(&tmp).expect("read persisted"),
        Some(V2WorkspaceIndexConfig { cooldown_secs: 1 })
    );

    std::fs::write(&saved_path, "{broken json").expect("corrupt");
    assert!(read_workspace_index_config(&tmp).is_err());

    let _ = std::fs::remove_dir_all(&tmp);
}

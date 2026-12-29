#![allow(clippy::unwrap_used, clippy::expect_used)]

use parseltongue_core_row_types::SemanticRelationKind;
use parseltongue_v2_rustc_adapter::RustcThirMirCollector;
use std::fs;
use tempfile::TempDir;

fn write_fixture_file(path: &std::path::Path, content: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent dirs");
    }
    fs::write(path, content).expect("write fixture file");
}

#[test]
fn test_collect_nonstandard_workspace_level2() {
    let tmp = TempDir::new().expect("tempdir");
    let root = tmp.path();

    write_fixture_file(
        &root.join("Cargo.toml"),
        "[workspace]\nmembers = [\"alpha\"]\nresolver = \"2\"\n",
    );
    write_fixture_file(
        &root.join("alpha/Cargo.toml"),
        "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    );
    write_fixture_file(
        &root.join("alpha/src/lib.rs"),
        r#"use std::sync::Mutex;

pub struct MyErr;
impl From<std::num::ParseIntError> for MyErr {
    fn from(_: std::num::ParseIntError) -> Self {
        Self
    }
}

pub fn parse_it(s: &str) -> Result<u32, MyErr> {
    let n = s.parse::<u32>()?;
    Ok(n)
}

pub struct Cleanup;
impl Drop for Cleanup {
    fn drop(&mut self) {}
}

fn external_work() {}

pub fn hold_lock_and_drop(m: &Mutex<u32>) {
    let _c = Cleanup;
    let mut g = m.lock().unwrap();
    *g += 1;
    external_work();
}

pub trait Greeter {
    fn hi(&self) -> u32;
}
pub struct Bot;
impl Greeter for Bot {
    fn hi(&self) -> u32 {
        1
    }
}
fn use_greeter(g: &dyn Greeter) -> u32 {
    g.hi()
}
pub fn call_dyn() -> u32 {
    use_greeter(&Bot)
}
"#,
    );

    let target_dir = root.join("target");
    let collector = RustcThirMirCollector::new(root, &target_dir);
    let targets = collector
        .discover_workspace_targets(&[])
        .expect("discover targets");
    assert_eq!(targets.len(), 1);

    let l1 = collector
        .collect_level1_thir_calls(&targets)
        .expect("collect l1");
    let alpha_l1: Vec<_> = l1
        .iter()
        .filter(|e| e.span.relative_file_path == "alpha/src/lib.rs")
        .collect();
    assert!(
        !alpha_l1.is_empty(),
        "expected L1 edges in alpha/src/lib.rs"
    );
    assert!(
        alpha_l1.iter().all(|e| e.span.byte_range.is_some()),
        "REQ-RUST-200.1: workspace edges must have non-null byte_range"
    );

    let l2_try = collector
        .collect_level2_implicit_try(&targets)
        .expect("collect l2 try");
    assert!(
        !l2_try.is_empty(),
        "REQ-RUST-200.1: expected non-empty implicit-try edges in alpha/src/lib.rs"
    );

    let l2_mir = collector
        .collect_level2_mir_lifecycle(&targets)
        .expect("collect l2 mir");
    assert!(
        l2_mir
            .iter()
            .any(|e| e.relation == SemanticRelationKind::LiveGuardAtCall),
        "REQ-RUST-200.1: expected live-guard edge in alpha/src/lib.rs"
    );
    assert!(
        l2_mir
            .iter()
            .any(|e| e.relation == SemanticRelationKind::UnwindCleanup),
        "REQ-RUST-200.1: expected unwind-cleanup edge in alpha/src/lib.rs"
    );
    assert!(
        l2_mir
            .iter()
            .any(|e| e.relation == SemanticRelationKind::VtableUnsize),
        "REQ-RUST-200.1: expected vtable-unsize edge in alpha/src/lib.rs"
    );
}

#[test]
fn test_discover_filtered_features_targets() {
    let tmp = TempDir::new().expect("tempdir");
    let root = tmp.path();

    write_fixture_file(
        &root.join("Cargo.toml"),
        "[workspace]\nmembers = [\"alpha\", \"beta\"]\nresolver = \"2\"\n",
    );
    write_fixture_file(
        &root.join("alpha/Cargo.toml"),
        "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[features]\nfull = []\n",
    );
    write_fixture_file(
        &root.join("alpha/src/lib.rs"),
        "pub fn alpha_fn() -> u32 { 1 }\n",
    );
    write_fixture_file(
        &root.join("beta/Cargo.toml"),
        "[package]\nname = \"beta\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[features]\nsecret = []\n\n[[bin]]\nname = \"gated\"\npath = \"src/bin/gated.rs\"\nrequired-features = [\"secret\"]\n",
    );
    write_fixture_file(
        &root.join("beta/src/lib.rs"),
        "pub fn beta_fn() -> u32 { 2 }\n",
    );
    write_fixture_file(&root.join("beta/src/bin/gated.rs"), "fn main() {}\n");

    let target_dir = root.join("target");
    let collector = RustcThirMirCollector::new(root, &target_dir);
    let discovery = collector
        .discover_workspace_targets_detailed(&["full".to_string()])
        .expect("discover targets");

    assert!(
        !discovery
            .targets
            .iter()
            .any(|t| t.target_name.as_deref() == Some("gated")),
        "REQ-RUST-201.1: bin target with unmet required-features must be skipped"
    );
    assert!(
        discovery.skipped.iter().any(|s| s.contains("gated")),
        "REQ-RUST-201.1: skipped target must be recorded in targets_skipped"
    );

    let alpha = discovery
        .targets
        .iter()
        .find(|t| t.package_name.as_deref() == Some("alpha"))
        .expect("alpha target");
    assert_eq!(alpha.features, vec!["full".to_string()]);

    let beta = discovery
        .targets
        .iter()
        .find(|t| t.package_name.as_deref() == Some("beta"))
        .expect("beta target");
    assert!(
        beta.features.is_empty(),
        "REQ-RUST-201.1: beta does not declare `full`, so its features must be empty"
    );

    let _l1 = collector
        .collect_level1_thir_calls(&discovery.targets)
        .expect("REQ-RUST-201.1: all discovered targets must compile cleanly");
    let _l2 = collector
        .collect_level2_implicit_try(&discovery.targets)
        .expect("collect l2 try");
    let _l2m = collector
        .collect_level2_mir_lifecycle(&discovery.targets)
        .expect("collect l2 mir");
    assert_eq!(
        collector.metadata_invocations(),
        1,
        "REQ-RUST-213.1: cargo metadata must be cached and invoked only once"
    );
}

#[test]
fn test_strip_call_arguments_short_name() {
    use parseltongue_v2_rustc_adapter::extract_short_symbol_name;

    assert_eq!(
        extract_short_symbol_name("FromResidual::from_residual(copy _72)"),
        "from_residual"
    );
    assert_eq!(
        extract_short_symbol_name(
            "<core::result::Result<T, E> as core::ops::FromResidual>::from_residual(move _3)"
        ),
        "from_residual"
    );
    assert_eq!(
        extract_short_symbol_name("unbalanced::fn_name(arg"),
        "fn_name(arg"
    );
}

#[test]
fn test_extract_short_symbol_names() {
    use parseltongue_v2_rustc_adapter::extract_short_symbol_name;

    assert_eq!(extract_short_symbol_name("pager::alert"), "alert");
    assert_eq!(
        extract_short_symbol_name("core::option::Option::<Foo::Bar>::unwrap"),
        "unwrap"
    );
    assert_eq!(extract_short_symbol_name("foo::bar::<a::b>"), "bar");
    assert_eq!(extract_short_symbol_name("std::vec::Vec<u8>"), "Vec");
    assert_eq!(extract_short_symbol_name("alert"), "alert");
    assert_eq!(extract_short_symbol_name(""), "");
}

#[test]
fn test_execute_reference_markdown_queries() {
    use parseltongue_core_row_types::{
        BuildConfigIdentityKey, EvidenceProvenanceKind, V2SemanticEdgeRecord, V2SourceSpanRange,
    };
    use parseltongue_table_store_traits::V2AdjacencyWritePort;
    use parseltongue_v2_rustc_adapter::{V2IndexedAdjacencyStore, execute_readonly_sql_json};

    let tmp = TempDir::new().expect("tempdir");
    let db_path = tmp.path().join("ref.duckdb");
    let mut store = V2IndexedAdjacencyStore::new();
    let cfg = BuildConfigIdentityKey("default:demo:lib".to_string());
    let span = V2SourceSpanRange {
        relative_file_path: "src/lib.rs".to_string(),
        line_columns: [1, 1, 1, 10],
        byte_range: Some([0, 10]),
    };

    let mk = |rel: SemanticRelationKind, owner: &str, target: &str| V2SemanticEdgeRecord {
        build_config: cfg.clone(),
        relation: rel,
        owner: owner.to_string(),
        target: target.to_string(),
        span: span.clone(),
        evidence_source: EvidenceProvenanceKind::RustcThir,
        from_hir_call: Some(true),
        syntax_context: Some(0),
        detail_label: Some("MyErr".to_string()),
        secondary_type: Some("ParseIntError".to_string()),
        basic_block: Some("bb1".to_string()),
        local_slot: Some("_1".to_string()),
        guard_types: vec!["MutexGuard<u32>".to_string()],
    };

    // Include a cycle (demo::alert -> demo::page -> demo::alert) to prove WITH RECURSIVE terminates.
    let edges = vec![
        mk(
            SemanticRelationKind::DirectFnDefCall,
            "demo::main",
            "demo::alert",
        ),
        mk(
            SemanticRelationKind::DirectFnDefCall,
            "demo::alert",
            "demo::page",
        ),
        mk(
            SemanticRelationKind::DirectFnDefCall,
            "demo::page",
            "demo::alert",
        ),
        mk(
            SemanticRelationKind::ImplicitTry,
            "demo::alert",
            "FromResidual::from_residual",
        ),
        mk(
            SemanticRelationKind::LiveGuardAtCall,
            "demo::alert",
            "demo::page",
        ),
        mk(
            SemanticRelationKind::UnwindCleanup,
            "demo::alert",
            "Cleanup",
        ),
        mk(
            SemanticRelationKind::VtableUnsize,
            "demo::alert",
            "&dyn Greeter",
        ),
    ];
    store
        .replace_build_config_edges(&cfg, "demo", edges)
        .expect("store edges");
    store
        .persist_indexed_dataset_snapshot(&db_path)
        .expect("persist db");

    let doc_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/d04-phase-20261209/QUERY-REFERENCE.md");
    let markdown = fs::read_to_string(&doc_path).expect("read QUERY-REFERENCE.md");

    let mut sql_blocks = Vec::new();
    let mut in_sql = false;
    let mut current = String::new();
    for line in markdown.lines() {
        if line.trim() == "```sql" {
            in_sql = true;
            current.clear();
        } else if in_sql && line.trim() == "```" {
            in_sql = false;
            sql_blocks.push(current.clone());
        } else if in_sql {
            current.push_str(line);
            current.push('\n');
        }
    }

    assert!(
        sql_blocks.len() >= 8,
        "REQ-RUST-207.1: expected at least 8 SQL blocks in QUERY-REFERENCE.md, found {}",
        sql_blocks.len()
    );
    for (idx, sql) in sql_blocks.iter().enumerate() {
        let res = execute_readonly_sql_json(&db_path, sql)
            .unwrap_or_else(|e| panic!("REQ-RUST-207.1: SQL block #{idx} failed: {e}\n{sql}"));
        let row_count = res["row_count"].as_u64().unwrap_or(0);
        assert!(
            row_count > 0,
            "REQ-RUST-207.1: SQL block #{idx} returned 0 rows:\n{sql}"
        );
    }
}

#[test]
fn test_exclude_sysroot_macro_paths() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let ws = tmp.path().join("macro_ws");
    fs::create_dir_all(ws.join("src")).expect("mkdir");
    fs::write(
        ws.join("Cargo.toml"),
        "[package]\nname = \"macro_ws\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .expect("cargo toml");
    fs::write(
        ws.join("src/main.rs"),
        "fn helper() { println!(\"hi {}\", 42); }\nfn main() { helper(); }\n",
    )
    .expect("main.rs");

    let target_dir = tmp.path().join("target");
    let collector = RustcThirMirCollector::new(&ws, &target_dir);
    let targets = collector.discover_workspace_targets(&[]).expect("discover");
    let l1 = collector.collect_level1_thir_calls(&targets).expect("l1");
    let filtered = parseltongue_v2_rustc_adapter::filter_workspace_only_edges(l1);

    assert!(
        filtered
            .iter()
            .any(|e| e.span.relative_file_path == "src/main.rs"),
        "expected workspace call in src/main.rs"
    );
    let leaked: Vec<_> = filtered
        .iter()
        .filter(|e| {
            e.span.relative_file_path.starts_with("library/")
                || e.span.relative_file_path.starts_with("/rustc/")
        })
        .map(|e| e.span.relative_file_path.clone())
        .collect();
    assert!(
        leaked.is_empty(),
        "REQ-RUST-220.1: sysroot macro paths must not leak into v2_edges, found: {leaked:?}"
    );
}

#[test]
fn test_populate_non_src_target_bytes() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let ws = tmp.path().join("custom_root_ws");
    fs::create_dir_all(ws.join("custom_bin")).expect("mkdir");
    fs::write(
        ws.join("Cargo.toml"),
        r#"[package]
name = "custom_root_ws"
version = "0.1.0"
edition = "2021"

[[bin]]
name = "custom_app"
path = "custom_bin/app.rs"
"#,
    )
    .expect("cargo toml");
    fs::write(
        ws.join("custom_bin/app.rs"),
        "fn ping() -> usize { 7 }\nfn main() { let _ = ping(); }\n",
    )
    .expect("app.rs");

    let target_dir = tmp.path().join("target");
    let collector = RustcThirMirCollector::new(&ws, &target_dir);
    let targets = collector.discover_workspace_targets(&[]).expect("discover");
    let l1 = collector.collect_level1_thir_calls(&targets).expect("l1");
    let app_edges: Vec<_> = l1
        .iter()
        .filter(|e| e.span.relative_file_path == "custom_bin/app.rs")
        .collect();
    assert!(
        !app_edges.is_empty(),
        "REQ-RUST-221.1: expected edges in custom_bin/app.rs"
    );
    assert!(
        app_edges.iter().all(|e| e.span.byte_range.is_some()),
        "REQ-RUST-221.1: all edges in custom_bin/app.rs must have populated byte_range, got: {app_edges:#?}"
    );
}

#[test]
fn test_populate_overlay_byte_ranges() {
    use parseltongue_core_row_types::BuildConfigIdentityKey;
    use parseltongue_table_store_traits::V2OverlayDiagnosticPort;
    use parseltongue_v2_rustc_adapter::RustAnalyzerExternalOverlay;

    let tmp = tempfile::tempdir().expect("tempdir");
    let ws = tmp.path().join("broken_ra_ws");
    fs::create_dir_all(ws.join("src")).expect("mkdir");
    fs::write(
        ws.join("Cargo.toml"),
        "[package]\nname = \"broken_ra_ws\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .expect("cargo toml");
    fs::write(
        ws.join("src/lib.rs"),
        "pub fn leaf(x: usize) -> usize { x + 1 }\npub fn caller(s: String) -> usize { drop(s); let _ = leaf(1); s.len() }\n",
    )
    .expect("lib.rs");

    let overlay = RustAnalyzerExternalOverlay::new();
    let res = overlay
        .collect_broken_workspace_overlay_edges(
            &ws,
            &BuildConfigIdentityKey("ra-overlay".to_string()),
        )
        .expect("ra overlay");
    assert!(!res.edges.is_empty(), "expected ra-hir edges");
    assert!(
        res.edges.iter().any(|e| e.span.byte_range.is_some()),
        "REQ-RUST-222.1: ra-hir overlay edges must populate byte_range, got: {:#?}",
        res.edges
    );
}

#[test]
fn test_exclude_registry_std_detect_paths() {
    use parseltongue_v2_rustc_adapter::is_sysroot_macro_path;

    assert!(is_sysroot_macro_path("library/std/src/macros.rs"));
    assert!(is_sysroot_macro_path(
        "/home/ubuntu/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/lib/rustlib/src/rust/library/std_detect/src/detect/macros.rs"
    ));
    assert!(is_sysroot_macro_path("registry/log-0.4.35/src/macros.rs"));
    assert!(!is_sysroot_macro_path("src/lib.rs"));
    assert!(!is_sysroot_macro_path("crates/core/src/main.rs"));
}

#[test]
fn test_disambiguate_cargo_package_spec() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let ws = tmp.path().join("pkg_spec_ws");
    fs::create_dir_all(ws.join("src")).expect("mkdir");
    fs::write(
        ws.join("Cargo.toml"),
        "[package]\nname = \"pkg_spec_ws\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .expect("cargo toml");
    fs::write(ws.join("src/lib.rs"), "pub fn f() -> usize { 1 }\n").expect("lib.rs");

    let target_dir = tmp.path().join("target");
    let collector = RustcThirMirCollector::new(&ws, &target_dir);
    let targets = collector.discover_workspace_targets(&[]).expect("discover");
    assert_eq!(targets.len(), 1);
    let pkg_spec = collector.resolve_cargo_package_spec("pkg_spec_ws");
    assert!(
        pkg_spec.contains("path+file://") || pkg_spec.contains('#') || pkg_spec.contains('@'),
        "REQ-RUST-224.1: discovered package spec must be unambiguous Cargo PackageId, got: {pkg_spec}"
    );
}

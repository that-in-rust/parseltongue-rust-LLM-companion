//! REQ-RUST-270.1, 273.1, 274.1 — exercise real THIR, LSIF, DuckDB and final stdout.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use serde_json::Value;
use std::{fs, path::Path, process::Command};

fn cli(ws: &Path, args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_parseltongue"))
        .current_dir(ws)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn query(ws: &Path, args: &[&str]) -> Value {
    serde_json::from_str(&cli(ws, args)).unwrap()
}

fn fixture() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let ws = tmp.path();
    fs::create_dir(ws.join("src")).unwrap();
    fs::write(
        ws.join("Cargo.toml"),
        "[package]\nname='audit-scope'\nversion='0.1.0'\nedition='2021'\n[features]\nunused=[]\n",
    )
    .unwrap();
    fs::write(ws.join("src/pick.rs"), "pub struct Alpha;\nimpl Alpha {\n pub fn new() -> Self { Self }\n}\npub fn format_trace() {}\npub struct Original;\n").unwrap();
    fs::write(ws.join("src/lib.rs"), "pub mod pick;\npub use pick::{\n Original as Renamed,\n Alpha as A,\n};\npub fn caller() {\n pick::Alpha::new();\n pick::format_trace();\n}\n").unwrap();
    cli(ws, &["index_workspace_code_graph"]);
    tmp
}

#[test]
fn test_preserve_scoped_callers_compiler() {
    let tmp = fixture();
    let ws = tmp.path();
    let scoped = |name: &str| {
        query(
            ws,
            &[
                "list_symbol_incoming_callers",
                name,
                "--file",
                "src/pick.rs",
            ],
        )
    };
    for name in ["new", "format_trace"] {
        assert_eq!(
            query(ws, &["list_symbol_incoming_callers", name])["total"],
            1
        );
        assert_eq!(scoped(name)["total"], 1);
    }
    let root = ws.join("src/lib.rs");
    let baseline = fs::read_to_string(&root).unwrap();
    fs::write(ws.join("src/noise.rs"), "pub struct Beta;\nimpl Beta {\n pub fn new() -> Self { Self }\n}\npub fn format_trace() {}\n").unwrap();
    let noisy = format!(
        "{baseline}pub mod noise;\npub fn noise_call() {{\n noise::Beta::new();\n noise::format_trace();\n Vec::<u8>::new();\n}}\n"
    );
    fs::write(&root, &noisy).unwrap();
    cli(ws, &["index_workspace_code_graph", "--force"]);
    for name in ["new", "format_trace", "Alpha::new"] {
        let r = scoped(name);
        assert_eq!(r["total"], 1, "{r}");
        assert_eq!(r["incoming"][0]["owner"], "audit_scope::caller");
    }
    fs::write(
        &root,
        format!("{noisy}pub fn second() {{\n pick::Alpha::new();\n pick::format_trace();\n}}\n"),
    )
    .unwrap();
    cli(ws, &["index_workspace_code_graph", "--force"]);
    for name in ["new", "format_trace", "Alpha::new"] {
        assert_eq!(scoped(name)["total"], 2, "{name}");
    }
}

#[test]
fn test_scope_outgoing_method_calls() {
    let tmp = fixture();
    let ws = tmp.path();
    fs::write(
        ws.join("src/pick.rs"),
        r#"pub struct Alpha;
impl Alpha {
    pub fn new() -> Self { first(); Self }
}
pub struct Beta;
impl Beta {
    pub fn new() -> Self { second(); Self }
}
fn first() {}
fn second() {}
pub fn format_trace() {}
pub struct Original;
"#,
    )
    .unwrap();
    cli(ws, &["rebuild_workspace_code_graph"]);
    for (method, called) in [("Alpha::new", "first"), ("Beta::new", "second")] {
        let edges = query(ws, &["list_symbol_outgoing_callees", method]);
        assert_eq!(edges["total"], 1, "{edges}");
        assert_eq!(
            edges["outgoing"][0]["target"],
            format!("audit_scope::pick::{called}")
        );
        let card = query(
            ws,
            &["inspect_symbol_full_context", method, "--sections", "calls"],
        );
        assert_eq!(card["calls"]["outgoing"], edges["outgoing"]);
    }
}

#[test]
fn test_resolve_qualified_alias_shadowing() {
    let tmp = fixture();
    let ws = tmp.path();
    let root = ws.join("src/lib.rs");
    let source = fs::read_to_string(&root).unwrap();
    fs::write(
        &root,
        format!("{source}pub mod noise {{\n pub struct Original;\n pub use crate::pick::Original as Nested;\n}}\n"),
    )
    .unwrap();
    cli(ws, &["index_workspace_code_graph", "--force"]);
    for verb in [
        "find_symbol_exact_definition",
        "inspect_symbol_full_context",
    ] {
        let r = query(ws, &[verb, "Renamed"]);
        let defs = r["definitions"].as_array().unwrap();
        assert_eq!(defs.len(), 1, "{r}");
        assert_eq!(defs[0]["def_file"], "src/pick.rs");
        for name in [
            "audit_scope::Renamed",
            "noise::Nested",
            "crate::noise::Nested",
        ] {
            assert_eq!(
                query(ws, &[verb, name])["definitions"],
                r["definitions"],
                "{name}"
            );
        }
        for name in ["noise::Renamed", "wrong::Nested"] {
            assert_eq!(
                query(ws, &[verb, name])["definitions"],
                serde_json::json!([]),
                "{name}"
            );
        }
    }
    assert_eq!(
        query(ws, &["list_symbol_reference_sites", "Renamed"])["references"],
        query(ws, &["list_symbol_reference_sites", "pick::Original"])["references"]
    );
}

#[test]
fn test_filter_external_calls_default() {
    let tmp = fixture();
    let ws = tmp.path();
    fs::create_dir_all(ws.join("other/src")).unwrap();
    fs::write(
        ws.join("other/Cargo.toml"),
        "[package]\nname='outside'\nversion='0.1.0'\n",
    )
    .unwrap();
    fs::write(ws.join("other/src/lib.rs"), "pub fn external() {}").unwrap();
    fs::write(
        ws.join("Cargo.toml"),
        "[package]\nname='audit-scope'\nversion='0.1.0'\nedition='2021'\n[dependencies]\noutside={path='other'}\n[lib]\nname='custom_lib'\n[[bin]]\nname='driver'\npath='src/main.rs'\n",
    )
    .unwrap();
    fs::write(
        ws.join("src/main.rs"),
        "fn dispatch() {}\nfn main() { dispatch(); outside::external(); }\n",
    )
    .unwrap();
    fs::write(
        ws.join("src/lib.rs"),
        "pub fn helper() {}\npub fn caller() {\n outside::external();\n helper();\n}\n",
    )
    .unwrap();
    cli(ws, &["rebuild_workspace_code_graph"]);
    let r = query(
        ws,
        &["list_symbol_outgoing_callees", "caller", "--internal-only"],
    );
    assert_eq!(r["filtered_external_count"], 1, "{r}");
    assert_eq!(r["outgoing"][0]["target"], "custom_lib::helper");
    let binary = query(
        ws,
        &["list_symbol_outgoing_callees", "main", "--internal-only"],
    );
    assert_eq!(binary["total"], 1, "{binary}");
    assert_eq!(binary["outgoing"][0]["target"], "driver::dispatch");
}

#[test]
fn test_enforce_final_inspect_bytes() {
    let tmp = fixture();
    let ws = tmp.path();
    for cap in [3, 4, 32, 48, 64] {
        let raw = cli(
            ws,
            &[
                "inspect_symbol_full_context",
                "λunknown",
                "--hints",
                "--max-bytes",
                &cap.to_string(),
            ],
        );
        assert!(raw.len() <= cap, "{} > {cap}", raw.len());
        assert!(serde_json::from_str::<Value>(&raw).unwrap().is_object());
    }
    for cap in [128, 512, 4096, 8192] {
        for symbol in ["caller", &"δ".repeat(3000)] {
            let raw = cli(
                ws,
                &[
                    "inspect_symbol_full_context",
                    symbol,
                    "--max-bytes",
                    &cap.to_string(),
                    "--hints",
                ],
            );
            let r: Value = serde_json::from_str(&raw).unwrap();
            assert!(raw.len() <= cap, "{} > {cap}", raw.len());
            assert_eq!(r["byte_budget"]["max_bytes"], cap);
        }
    }
    assert!(
        !cli(ws, &["inspect_symbol_full_context", "no_such_symbol"])
            .contains("index --features unused")
    );
}

#[test]
fn test_validate_absolute_file_filters() {
    let tmp = fixture();
    let ws = tmp.path();
    let path = ws.join("src/pick.rs");
    for verb in [
        "find_symbol_exact_definition",
        "list_symbol_incoming_callers",
        "inspect_symbol_full_context",
    ] {
        let run = |file: &str| query(ws, &[verb, "new", "--file", file]);
        let key = if verb == "inspect_symbol_full_context" {
            "definitions"
        } else {
            "total"
        };
        assert_eq!(
            run(path.to_str().unwrap())[key],
            run("src/pick.rs")[key],
            "{verb}"
        );
    }
    let invalid = Command::new(env!("CARGO_BIN_EXE_parseltongue"))
        .current_dir(ws)
        .args(["find_symbol_exact_definition", "new", "--file", "--hints"])
        .output()
        .unwrap();
    assert_eq!(invalid.status.code(), Some(2));
    assert!(invalid.stdout.is_empty());
}

#[test]
fn test_lift_implicit_limit_full() {
    let tmp = fixture();
    let ws = tmp.path();
    let source: String = (0..7)
        .map(|i| format!("pub mod m{i} {{\n pub fn same() {{}}\n}}\n"))
        .collect();
    fs::write(ws.join("src/lib.rs"), source).unwrap();
    cli(ws, &["rebuild_workspace_code_graph"]);
    for (limit, count) in [(None, 7), (Some("2"), 2)] {
        let mut args = vec![
            "inspect_symbol_full_context",
            "same",
            "--sections",
            "defs",
            "--full",
        ];
        if let Some(n) = limit {
            args.extend(["--limit", n]);
        }
        let r = query(ws, &args);
        assert_eq!(r["section_totals"]["definitions"]["returned"], count, "{r}");
    }
}

#[test]
fn test_render_untyped_null_columns() {
    let tmp = fixture();
    let ws = tmp.path();
    let sql = "SELECT 1 AS a, NULL AS missing, 'ok' AS b";
    let r = query(ws, &["run_readonly_sql_query", sql]);
    assert_eq!(
        r["rows"][0],
        serde_json::json!({"a":1,"missing":null,"b":"ok"})
    );
    assert_eq!(
        cli(ws, &["run_readonly_sql_query", sql, "--format", "tsv"]),
        "a\tmissing\tb\n1\t\tok\n"
    );
}

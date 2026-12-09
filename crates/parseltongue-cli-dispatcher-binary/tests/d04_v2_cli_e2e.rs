#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::Value;
use std::fs;
use std::path::Path;
use std::process::Command;
use tempfile::TempDir;

fn parseltongue_bin() -> &'static str {
    env!("CARGO_BIN_EXE_parseltongue")
}

fn create_minimal_crate(root: &Path) {
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"sample\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    fs::write(
        root.join("src/lib.rs"),
        "pub fn alert() -> i32 { page() }\nfn page() -> i32 { 42 }\n",
    )
    .unwrap();
}

#[test]
fn test_dispatch_v2_minimal_cli() {
    let ver = Command::new(parseltongue_bin())
        .arg("--version")
        .output()
        .unwrap();
    assert!(ver.status.success());
    let ver_str = String::from_utf8_lossy(&ver.stdout);
    assert!(
        ver_str.contains(env!("CARGO_PKG_VERSION")),
        "REQ-RUST-205.1: --version must report CARGO_PKG_VERSION, got: {ver_str}"
    );

    let help = Command::new(parseltongue_bin())
        .arg("--help")
        .output()
        .unwrap();
    assert!(help.status.success());
    let help_str = String::from_utf8_lossy(&help.stdout);
    for verb in ["index", "cbm", "schema", "sql"] {
        assert!(help_str.contains(verb), "missing verb {verb} in --help");
    }

    for legacy in [
        "search",
        "callees",
        "callers",
        "impact",
        "implicit-try",
        "live-guards",
        "unwind-cleanup",
        "vtable-unsize",
    ] {
        let out = Command::new(parseltongue_bin())
            .arg(legacy)
            .output()
            .unwrap();
        assert_eq!(
            out.status.code(),
            Some(2),
            "REQ-RUST-205.1: removed legacy verb `{legacy}` must exit 2"
        );
    }
}

#[test]
fn test_report_honest_companion_provenance() {
    let out = Command::new(parseltongue_bin())
        .arg("--version")
        .env("PARSELTongue_CBM_BIN", "")
        .env("PARSELTongue_RA_BIN", "")
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains(env!("CARGO_PKG_VERSION")),
        "REQ-RUST-211.1: must print CARGO_PKG_VERSION, got: {text}"
    );
    assert!(
        !text.contains("bundled companions"),
        "REQ-RUST-211.1: must not claim bundled when companions are missing/external, got: {text}"
    );
    assert!(
        text.contains("codebase-memory-mcp: missing"),
        "REQ-RUST-211.1: must report missing CBM when overridden empty, got: {text}"
    );
    assert!(
        text.contains("rust-analyzer: missing"),
        "REQ-RUST-211.1: must report missing RA when overridden empty, got: {text}"
    );
}

#[test]
fn test_print_vendored_thirdparty_licenses() {
    let out = Command::new(parseltongue_bin())
        .arg("--licenses")
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("DeusData"), "must credit DeusData");
    assert!(text.contains("MIT"), "must include MIT license notice");
    assert!(text.contains("rust-analyzer"), "must credit rust-analyzer");
}

#[test]
fn test_persist_default_snapshot_gitignore_and_readonly_sql() {
    let tmp = TempDir::new().unwrap();
    let ws = tmp.path().join("sample_ws");
    create_minimal_crate(&ws);

    let idx = Command::new(parseltongue_bin())
        .args(["index", ws.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        idx.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&idx.stderr)
    );
    let idx_stderr = String::from_utf8_lossy(&idx.stderr);
    assert!(
        idx_stderr.contains("[cbm]") && idx_stderr.contains("[1/"),
        "REQ-RUST-214.1: expected stderr progress lines, got: {idx_stderr}"
    );
    let _idx_json: Value = serde_json::from_slice(&idx.stdout)
        .expect("REQ-RUST-214.1: stdout must remain strict JSON");
    assert!(ws.join(".parseltongue/graph.duckdb").is_file());
    assert_eq!(
        fs::read_to_string(ws.join(".parseltongue/.gitignore")).unwrap(),
        "*\n"
    );

    // REQ-RUST-204.1: schema command
    let schema = Command::new(parseltongue_bin())
        .args(["schema", ws.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(schema.status.success());
    let schema_str = String::from_utf8_lossy(&schema.stdout);
    assert!(schema_str.contains("owner_short"));
    assert!(schema_str.contains("target_short"));
    assert!(schema_str.contains("v2_build_coverage"));

    // REQ-RUST-204.1: read-only SQL query using owner_short / target_short
    let sql = Command::new(parseltongue_bin())
        .args([
            "sql",
            "SELECT owner_short, target_short FROM v2_edges WHERE owner_short = 'alert'",
            ws.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        sql.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&sql.stderr)
    );
    let doc: Value = serde_json::from_slice(&sql.stdout).unwrap();
    assert!(doc["row_count"].as_u64().unwrap_or(0) >= 1);
    assert_eq!(doc["rows"][0]["target_short"], "page");

    // REQ-RUST-204.1: reject mutating SQL
    let drop_out = Command::new(parseltongue_bin())
        .args(["sql", "DROP TABLE v2_edges", ws.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        !drop_out.status.success(),
        "REQ-RUST-204.1: mutating SQL must be rejected"
    );
}

#[test]
fn test_report_missing_analyzer_error() {
    let tmp = TempDir::new().unwrap();
    let ws = tmp.path().join("broken_ws");
    create_minimal_crate(&ws);

    // First build a clean snapshot.
    let ok = Command::new(parseltongue_bin())
        .args(["index", ws.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(ok.status.success());

    // Now break the crate and point PARSELTongue_RA_BIN to a nonexistent binary + empty PATH for RA.
    fs::write(
        ws.join("src/lib.rs"),
        "pub fn alert() -> i32 { let bad: u64 = \"oops\"; page() }\nfn page() -> i32 { 42 }\n",
    )
    .unwrap();

    let broken = Command::new(parseltongue_bin())
        .args(["index", ws.to_str().unwrap()])
        .env("PARSELTongue_RA_BIN", "/nonexistent/rust-analyzer-missing")
        .output()
        .unwrap();
    assert_eq!(
        broken.status.code(),
        Some(1),
        "REQ-RUST-202.1: zero succeeded targets must exit 1"
    );
    let doc: Value = serde_json::from_slice(&broken.stdout).unwrap();
    assert!(
        doc["ra_fallback_error"].is_string(),
        "REQ-RUST-202.1: ra_fallback_error must be non-null when RA fails, got: {doc}"
    );
    assert_eq!(doc["targets_prior_preserved"], 1);
    let stderr_str = String::from_utf8_lossy(&broken.stderr);
    assert!(stderr_str.contains("rust-analyzer fallback failed"));
}

#[test]
fn test_forward_cbm_arguments_verbatim() {
    if parseltongue_v2_rustc_adapter::resolve_vendor_binary(
        parseltongue_v2_rustc_adapter::VendorTool::CodebaseMemoryMcp,
    )
    .is_none()
    {
        return;
    }
    let out = Command::new(parseltongue_bin())
        .args(["cbm", "list_projects"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "REQ-RUST-206.1: parseltongue cbm list_projects failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!out.stdout.is_empty());
}

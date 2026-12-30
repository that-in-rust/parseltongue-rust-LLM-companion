#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::Value;
use std::fs;
use std::path::Path;
use std::process::{Command, Output};
use tempfile::TempDir;

fn parseltongue_bin() -> &'static str {
    env!("CARGO_BIN_EXE_parseltongue")
}

const SOP_COMMAND: &str = "parseltongue show_agent_operating_guide";
const SOP: &str = include_str!("../../../docs/parseltongue-sop/SOP.md");

fn assert_sop_hint(output: &Output) {
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(SOP_COMMAND),
        "missing SOP reference in stderr: {stderr}"
    );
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
    assert_sop_hint(&ver);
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
    assert_sop_hint(&help);
    let help_str = String::from_utf8_lossy(&help.stdout);
    for verb in [
        "index_workspace_code_graph",
        "run_codebase_memory_tool",
        "show_duckdb_graph_schema",
        "run_readonly_sql_query",
        "show_agent_operating_guide",
    ] {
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
        assert_sop_hint(&out);
        assert_eq!(
            out.status.code(),
            Some(2),
            "REQ-RUST-205.1: removed legacy verb `{legacy}` must exit 2"
        );
    }
}

#[test]
fn test_sop_available_offline_and_full_mode_preserves_stdout() {
    let empty = TempDir::new().unwrap();
    let run = |arg: &str, full: bool| {
        let mut command = Command::new(parseltongue_bin());
        command
            .current_dir(empty.path())
            .env("PATH", "")
            .env_remove("PARSELTONGUE_SOP");
        if full {
            command.env("PARSELTONGUE_SOP", "full");
        }
        let output = command.arg(arg).output().unwrap();
        assert!(output.status.success());
        assert_sop_hint(&output);
        output
    };
    for full in [false, true] {
        let guide = run("show_agent_operating_guide", full);
        assert_eq!(guide.stdout, SOP.as_bytes());
        assert!(!String::from_utf8_lossy(&guide.stderr).contains(SOP));
    }
    let compact = run("--help", false);
    let full = run("--help", true);
    assert_eq!(compact.stdout, full.stdout);
    assert!(!String::from_utf8_lossy(&compact.stderr).contains(SOP));
    assert!(String::from_utf8_lossy(&full.stderr).contains(SOP));
}

#[test]
fn test_missing_command_and_invalid_sop_arguments() {
    for args in [vec![], vec!["sop", "unexpected"]] {
        let out = Command::new(parseltongue_bin())
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2));
        assert!(out.stdout.is_empty());
        assert_sop_hint(&out);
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
    assert_sop_hint(&out);
    assert!(text.contains("MIT"), "must include MIT license notice");
    assert!(text.contains("rust-analyzer"), "must credit rust-analyzer");
}

#[test]
fn test_persist_default_snapshot_gitignore_and_readonly_sql() {
    let tmp = TempDir::new().unwrap();
    let ws = tmp.path().join("sample_ws");
    create_minimal_crate(&ws);

    let idx = Command::new(parseltongue_bin())
        .args(["index_workspace_code_graph", ws.to_str().unwrap()])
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
    assert_sop_hint(&idx);
    let idx_json: Value = serde_json::from_slice(&idx.stdout)
        .expect("REQ-RUST-214.1: stdout must remain strict JSON");
    assert_eq!(idx_json["agent_sop"], SOP_COMMAND);
    assert!(ws.join(".parseltongue/graph.duckdb").is_file());
    assert_eq!(
        fs::read_to_string(ws.join(".parseltongue/.gitignore")).unwrap(),
        "*\n"
    );

    // REQ-RUST-204.1: schema command
    let schema = Command::new(parseltongue_bin())
        .args(["show_duckdb_graph_schema", ws.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(schema.status.success());
    assert_sop_hint(&schema);
    let schema_str = String::from_utf8_lossy(&schema.stdout);
    assert!(schema_str.contains("owner_short"));
    assert!(schema_str.contains("target_short"));
    assert!(schema_str.contains("v2_trait_impls"));
    assert!(schema_str.contains("v2_diagnostics"));

    // REQ-RUST-204.1: read-only SQL query using owner_short / target_short
    let sql = Command::new(parseltongue_bin())
        .args([
            "run_readonly_sql_query",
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
    assert_sop_hint(&sql);
    assert!(doc["row_count"].as_u64().unwrap_or(0) >= 1);
    assert_eq!(doc["rows"][0]["target_short"], "page");

    // REQ-RUST-204.1: reject mutating SQL
    let drop_out = Command::new(parseltongue_bin())
        .args([
            "run_readonly_sql_query",
            "DROP TABLE v2_edges",
            ws.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_sop_hint(&drop_out);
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
        .args(["index_workspace_code_graph", ws.to_str().unwrap()])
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
        .args([
            "index_workspace_code_graph",
            "--force",
            ws.to_str().unwrap(),
        ])
        .env("PARSELTongue_RA_BIN", "/nonexistent/rust-analyzer-missing")
        .output()
        .unwrap();
    assert_eq!(
        broken.status.code(),
        Some(1),
        "REQ-RUST-202.1: zero succeeded targets must exit 1"
    );
    let doc: Value = serde_json::from_slice(&broken.stdout).unwrap();
    assert_eq!(doc["agent_sop"], SOP_COMMAND);
    assert_sop_hint(&broken);
    assert!(
        doc["ra_fallback_error"].is_string(),
        "REQ-RUST-202.1: ra_fallback_error must be non-null when RA fails, got: {doc}"
    );
    assert!(
        doc["targets_prior_preserved"].as_u64().unwrap_or(0) >= 1,
        "expected >= 1 preserved target shard (lib + lib-test), got: {doc}"
    );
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
        .args(["run_codebase_memory_tool", "list_projects"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "REQ-RUST-206.1: parseltongue run_codebase_memory_tool list_projects failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!out.stdout.is_empty());
    assert_sop_hint(&out);
}

#[cfg(unix)]
#[test]
fn test_sop_preserves_cbm_stdout_and_exit_code() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = TempDir::new().unwrap();
    let companion = tmp.path().join("cbm");
    fs::write(&companion, "#!/bin/sh\nprintf '%s\\n' \"$@\"\nexit 19\n").unwrap();
    fs::set_permissions(&companion, fs::Permissions::from_mode(0o700)).unwrap();
    let out = Command::new(parseltongue_bin())
        .env("PARSELTongue_CBM_BIN", &companion)
        .env("PARSELTONGUE_SOP", "full")
        .args(["run_codebase_memory_tool", "two words", "--example"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(19));
    assert_eq!(out.stdout, b"cli\ntwo words\n--example\n");
    assert_sop_hint(&out);
    assert!(String::from_utf8_lossy(&out.stderr).contains(SOP));
}

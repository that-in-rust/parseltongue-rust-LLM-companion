#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::Value;
use std::path::Path;
use std::process::Command;

fn parseltongue_bin() -> &'static str {
    env!("CARGO_BIN_EXE_parseltongue")
}

#[test]
fn test_cli_index_broken_mixed_workspace() {
    let tmp = tempfile::tempdir().unwrap();
    let ws = tmp.path().join("mixed_ws");
    std::fs::create_dir_all(ws.join("crate_clean/src")).unwrap();
    std::fs::create_dir_all(ws.join("crate_broken/src")).unwrap();
    std::fs::write(
        ws.join("Cargo.toml"),
        "[workspace]\nmembers = [\"crate_clean\", \"crate_broken\"]\nresolver = \"2\"\n",
    )
    .unwrap();
    std::fs::write(
        ws.join("crate_clean/Cargo.toml"),
        "[package]\nname = \"crate_clean\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    std::fs::write(
        ws.join("crate_clean/src/lib.rs"),
        "pub fn compute(x: i32) -> i32 { helper(x) + 1 }\nfn helper(v: i32) -> i32 { v * 2 }\n",
    )
    .unwrap();
    std::fs::write(
        ws.join("crate_broken/Cargo.toml"),
        "[package]\nname = \"crate_broken\"\nversion = \"0.1.0\"\nedition = \"2021\"\n[dependencies]\ncrate_clean = { path = \"../crate_clean\" }\n",
    )
    .unwrap();
    std::fs::write(
        ws.join("crate_broken/src/lib.rs"),
        "pub fn broken_entry() -> i32 {\n    let bad: u64 = \"not_a_number\";\n    crate_clean::compute(10)\n}\n",
    )
    .unwrap();

    let out = Command::new(parseltongue_bin())
        .args(["index_workspace_code_graph", ws.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(doc["targets_succeeded"], 1);
    assert_eq!(doc["level2_status"], "partial_unavailable");

    let sql = Command::new(parseltongue_bin())
        .args([
            "run_readonly_sql_query",
            "SELECT DISTINCT crate_name, evidence_source FROM v2_edges",
            ws.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(sql.status.success());
    let s_doc: Value = serde_json::from_slice(&sql.stdout).unwrap();
    let rows = s_doc["rows"].as_array().unwrap();
    assert!(
        rows.iter()
            .any(|r| r["crate_name"] == "crate_clean" && r["evidence_source"] == "rustc_thir")
    );
}

#[test]
fn test_cli_preserve_snapshot_without_analyzer() {
    let tmp = tempfile::tempdir().unwrap();
    let ws = tmp.path().join("single_crate");
    std::fs::create_dir_all(ws.join("src")).unwrap();
    std::fs::write(
        ws.join("Cargo.toml"),
        "[package]\nname = \"single_crate\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    std::fs::write(
        ws.join("src/lib.rs"),
        "pub fn alpha() -> i32 { beta() }\nfn beta() -> i32 { 42 }\n",
    )
    .unwrap();

    let ok = Command::new(parseltongue_bin())
        .args(["index_workspace_code_graph", ws.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(ok.status.success());
    assert!(Path::new(&ws.join(".parseltongue/graph.duckdb")).exists());

    std::fs::write(
        ws.join("src/lib.rs"),
        "pub fn alpha() -> i32 { let bad: u64 = \"broken\"; beta() }\nfn beta() -> i32 { 42 }\n",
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
    assert_eq!(broken.status.code(), Some(1));
    let doc: Value = serde_json::from_slice(&broken.stdout).unwrap();
    assert!(
        doc["targets_prior_preserved"].as_u64().unwrap_or(0) >= 1,
        "expected >= 1 preserved target shard (lib + lib-test), got: {doc}"
    );
}

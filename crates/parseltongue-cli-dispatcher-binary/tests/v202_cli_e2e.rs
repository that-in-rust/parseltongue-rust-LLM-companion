#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

fn pt_bin() -> &'static str {
    env!("CARGO_BIN_EXE_parseltongue")
}

fn create_tiny_multifeature_workspace(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("pt-v202-cli-{label}-{nanos}"));
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(
        dir.join("Cargo.toml"),
        r#"[package]
name = "tiny_v202_app"
version = "0.1.0"
edition = "2021"

[features]
live = []
"#,
    )
    .unwrap();
    fs::write(
        dir.join("src/main.rs"),
        r#"fn log_only() {}

#[cfg(feature = "live")]
fn page_oncall() {}

fn alert() {
    #[cfg(feature = "live")]
    page_oncall();
    #[cfg(not(feature = "live"))]
    log_only();
}

fn main() {
    alert();
}
"#,
    )
    .unwrap();
    dir
}

fn run_pt(args: &[&str], workdir: &Path) -> (i32, Value, String) {
    let out = Command::new(pt_bin())
        .args(args)
        .current_dir(workdir)
        .output()
        .unwrap();
    let code = out.status.code().unwrap_or(-1);
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    let json = serde_json::from_str::<Value>(stdout.trim()).unwrap_or(Value::Null);
    (code, json, stderr)
}

#[test]
fn test_cli_index_reuses_unchanged_fast() {
    let dir = create_tiny_multifeature_workspace("reuse");
    let (c1, j1, e1) = run_pt(&["index_workspace_code_graph", "."], &dir);
    assert_eq!(c1, 0, "first index failed: {e1}");
    assert_eq!(j1["reused"], false);
    assert_eq!(j1["freshness"], "current");

    let start = Instant::now();
    let (c2, j2, e2) = run_pt(&["index_workspace_code_graph", "."], &dir);
    let elapsed_ms = start.elapsed().as_millis();
    assert_eq!(c2, 0, "second index failed: {e2}");
    assert_eq!(j2["reused"], true);
    assert_eq!(j2["freshness"], "current");
    assert!(
        elapsed_ms < 500,
        "reused index should be fast (got {elapsed_ms} ms; internal elapsed_ms={})",
        j2["elapsed_ms"]
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_cli_index_reuses_multifeature_independently() {
    let dir = create_tiny_multifeature_workspace("multifeat");
    let (c1, j1, _) = run_pt(&["index_workspace_code_graph", "."], &dir);
    assert_eq!(c1, 0);
    assert_eq!(j1["reused"], false);

    let (c2, j2, _) = run_pt(
        &["index_workspace_code_graph", ".", "--features", "live"],
        &dir,
    );
    assert_eq!(c2, 0);
    assert_eq!(j2["reused"], false);

    let (c3, j3, _) = run_pt(&["index_workspace_code_graph", "."], &dir);
    assert_eq!(c3, 0);
    assert_eq!(
        j3["reused"], true,
        "default build must still be reusable after --features live"
    );

    let (c4, j4, _) = run_pt(
        &["index_workspace_code_graph", ".", "--features", "live"],
        &dir,
    );
    assert_eq!(c4, 0);
    assert_eq!(j4["reused"], true, "live build must be reusable");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_cli_index_force_rebuilds_unchanged() {
    let dir = create_tiny_multifeature_workspace("force");
    let (c1, _, _) = run_pt(&["index_workspace_code_graph", "."], &dir);
    assert_eq!(c1, 0);
    let (c2, j2, _) = run_pt(&["index_workspace_code_graph", ".", "--force"], &dir);
    assert_eq!(c2, 0);
    assert_eq!(j2["reused"], false);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_cli_sql_reports_current_stale() {
    let dir = create_tiny_multifeature_workspace("freshness");
    let (c1, _, _) = run_pt(&["index_workspace_code_graph", "."], &dir);
    assert_eq!(c1, 0);

    let (cs1, js1, _) = run_pt(
        &[
            "run_readonly_sql_query",
            "SELECT COUNT(*) FROM v2_edges",
            ".",
        ],
        &dir,
    );
    assert_eq!(cs1, 0);
    assert_eq!(js1["freshness"], "current");

    fs::write(
        dir.join("src/main.rs"),
        "fn log_only() {}
fn alert() { log_only(); }
fn main() { alert(); }
// changed
",
    )
    .unwrap();

    let (cs2, js2, _) = run_pt(
        &[
            "run_readonly_sql_query",
            "SELECT COUNT(*) FROM v2_edges",
            ".",
        ],
        &dir,
    );
    assert_eq!(cs2, 0);
    assert_eq!(js2["freshness"], "stale");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_cli_lookup_ranks_exact_symbol() {
    let dir = create_tiny_multifeature_workspace("lookup");
    let (c1, _, _) = run_pt(&["index_workspace_code_graph", "."], &dir);
    assert_eq!(c1, 0);

    let (cl, jl, el) = run_pt(
        &[
            "find_symbol_exact_definition",
            "alert",
            "--file",
            "main.rs",
            ".",
        ],
        &dir,
    );
    assert_eq!(cl, 0, "find_symbol_exact_definition failed: {el}");
    assert_eq!(jl["freshness"], "current");
    assert!(!jl["definitions"].as_array().unwrap().is_empty());
    let _ = fs::remove_dir_all(&dir);
}

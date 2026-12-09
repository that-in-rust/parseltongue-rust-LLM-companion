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
        r#"[workspace]
members = ["crate_clean", "crate_broken"]
resolver = "2"
"#,
    )
    .unwrap();
    std::fs::write(
        ws.join("crate_clean/Cargo.toml"),
        r#"[package]
name = "crate_clean"
version = "0.1.0"
edition = "2021"
"#,
    )
    .unwrap();
    std::fs::write(
        ws.join("crate_clean/src/lib.rs"),
        "pub fn compute(x: i32) -> i32 { helper(x) + 1 }\nfn helper(v: i32) -> i32 { v * 2 }\n",
    )
    .unwrap();
    std::fs::write(
        ws.join("crate_broken/Cargo.toml"),
        r#"[package]
name = "crate_broken"
version = "0.1.0"
edition = "2021"
[dependencies]
crate_clean = { path = "../crate_clean" }
"#,
    )
    .unwrap();
    std::fs::write(
        ws.join("crate_broken/src/lib.rs"),
        r#"pub fn broken_entry() -> i32 {
    let bad: u64 = "not_a_number";
    crate_clean::compute(10)
}
"#,
    )
    .unwrap();

    let db = tmp.path().join("mixed.duckdb");
    let target_dir = tmp.path().join("target_mixed");
    let out = Command::new(parseltongue_bin())
        .args([
            "index",
            "--workspace",
            ws.to_str().unwrap(),
            "--output",
            db.to_str().unwrap(),
            "--target-dir",
            target_dir.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(doc["targets_succeeded"], 1);
    assert_eq!(doc["targets_ra_overlay"], 1);
    assert_eq!(doc["level2_status"], "partial_unavailable");

    let search = Command::new(parseltongue_bin())
        .args([
            "search",
            "--dataset-file-path",
            db.to_str().unwrap(),
            "--query",
            "compute",
        ])
        .output()
        .unwrap();
    assert!(search.status.success());
    let s_doc: Value = serde_json::from_slice(&search.stdout).unwrap();
    let entity = s_doc["matches"][0].as_str().unwrap();

    let impact = Command::new(parseltongue_bin())
        .args([
            "impact",
            "--dataset-file-path",
            db.to_str().unwrap(),
            "--entity",
            entity,
        ])
        .output()
        .unwrap();
    assert!(impact.status.success());
    let i_doc: Value = serde_json::from_slice(&impact.stdout).unwrap();
    let cov = i_doc["build_coverage"].as_array().unwrap();
    assert!(
        cov.iter()
            .any(|c| c["crate_name"] == "crate_clean" && c["evidence_source"] == "rustc_thir")
    );
    assert!(
        cov.iter()
            .any(|c| c["crate_name"] == "crate_broken" && c["evidence_source"] == "ra-hir")
    );
}

#[test]
fn test_cli_preserve_snapshot_without_analyzer() {
    let tmp = tempfile::tempdir().unwrap();
    let ws = tmp.path().join("single_crate");
    std::fs::create_dir_all(ws.join("src")).unwrap();
    std::fs::write(
        ws.join("Cargo.toml"),
        r#"[package]
name = "single_crate"
version = "0.1.0"
edition = "2021"
"#,
    )
    .unwrap();
    std::fs::write(
        ws.join("src/lib.rs"),
        "pub fn alpha() -> i32 { beta() }\nfn beta() -> i32 { 42 }\n",
    )
    .unwrap();

    let db = tmp.path().join("single.duckdb");
    let target_dir = tmp.path().join("target_single");
    let ok = Command::new(parseltongue_bin())
        .args([
            "index",
            "--workspace",
            ws.to_str().unwrap(),
            "--output",
            db.to_str().unwrap(),
            "--target-dir",
            target_dir.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(ok.status.success());
    let ok_doc: Value = serde_json::from_slice(&ok.stdout).unwrap();
    assert!(ok_doc["total_edges_indexed"].as_u64().unwrap() >= 1);

    std::fs::write(ws.join("src/lib.rs"), "pub fn alpha() -> i32 { beta( }\n").unwrap();
    let no_ra_bin = tmp.path().join("no_ra_bin");
    std::fs::create_dir_all(&no_ra_bin).unwrap();
    for tool in ["cargo", "rustc"] {
        if let Ok(which_out) = Command::new("which").arg(tool).output()
            && which_out.status.success()
        {
            let src = String::from_utf8_lossy(&which_out.stdout)
                .trim()
                .to_string();
            let dst = no_ra_bin.join(tool);
            if Path::new(&src).exists() && !dst.exists() {
                #[cfg(unix)]
                let _ = std::os::unix::fs::symlink(&src, &dst);
            }
        }
    }
    let restricted_path = format!("{}:/usr/bin:/bin", no_ra_bin.display());
    let fail = Command::new(parseltongue_bin())
        .args([
            "index",
            "--workspace",
            ws.to_str().unwrap(),
            "--output",
            db.to_str().unwrap(),
            "--target-dir",
            target_dir.to_str().unwrap(),
        ])
        .env("PATH", restricted_path)
        .output()
        .unwrap();
    assert!(
        !fail.status.success(),
        "unrecovered broken build must exit non-zero"
    );
    let fail_doc: Value = serde_json::from_slice(&fail.stdout).unwrap();
    assert_eq!(fail_doc["targets_prior_preserved"], 1);
    assert!(fail_doc["total_edges_indexed"].as_u64().unwrap() >= 1);
}

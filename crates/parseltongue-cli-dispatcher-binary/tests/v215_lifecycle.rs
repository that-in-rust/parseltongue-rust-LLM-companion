#![allow(clippy::unwrap_used, clippy::expect_used)]

// REQ-RUST-272.1: exercise real snapshots through the same CLI entry points as an agent.
use serde_json::Value;
use std::{fs, path::Path, process::Command};
use tempfile::TempDir;

fn create_lifecycle_test_workspace(source: &str) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname='lifecycle'\nversion='0.1.0'\nedition='2021'\n",
    )
    .unwrap();
    fs::write(dir.path().join("src/lib.rs"), source).unwrap();
    dir
}

fn run_lifecycle_cli_query(dir: &Path, args: &[&str]) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_parseltongue"))
        .args(args)
        .current_dir(dir)
        .env_remove("CARGO_TARGET_DIR")
        .env("PARSELTongue_CBM_BIN", dir.join("missing-cbm"))
        .output()
        .unwrap();
    let doc: Value = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|err| panic!("{args:?}: {err}: {}", String::from_utf8_lossy(&out.stderr)));
    let expected = if args[0] == "index_workspace_code_graph"
        && doc["rustc_status"] == "failed"
        && doc["targets_ra_overlay"] == 0
    {
        1
    } else {
        0
    };
    assert_eq!(
        out.status.code(),
        Some(expected),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    doc
}

#[test]
fn test_target_switch_replaces_coverage() {
    let ws = create_lifecycle_test_workspace(
        "pub fn marker() {}\npub fn base() { marker(); }\n#[test] fn unit() { marker(); }",
    );
    let dir = ws.path();
    for (path, body) in [
        ("src/main.rs", "fn main(){ lifecycle::marker(); }"),
        ("tests/case.rs", "#[test] fn it(){ lifecycle::marker(); }"),
        ("examples/demo.rs", "fn main(){ lifecycle::marker(); }"),
        (
            "benches/bench.rs",
            "#[test] fn bench(){ lifecycle::marker(); }",
        ),
    ] {
        fs::create_dir_all(dir.join(path).parent().unwrap()).unwrap();
        fs::write(dir.join(path), body).unwrap();
    }
    for (mode, count, force) in [
        ("--no-tests", 2, false),
        ("--tests", 4, false),
        ("--all-targets", 6, false),
        ("--no-tests", 2, true),
    ] {
        let mut args = vec!["index_workspace_code_graph", mode];
        if force {
            args.push("--force");
        }
        let index = run_lifecycle_cli_query(dir, &args);
        let calls = run_lifecycle_cli_query(dir, &["list_symbol_incoming_callers", "marker"]);
        assert_eq!(calls["total"], count, "{args:?} {calls}");
        assert_eq!(index["build_coverage"].as_array().unwrap().len(), count);
        assert_eq!(calls["incoming_coverage"]["include_tests"], count > 2);
    }
    let reused = run_lifecycle_cli_query(dir, &["index_workspace_code_graph", "--no-tests"]);
    assert_eq!(reused["reused"], true);
    assert_eq!(reused["include_tests"], false);
    assert_eq!(reused["all_targets"], false);
    assert_eq!(reused["rustc_status"], "ok");
}

#[test]
fn test_failed_overlay_obeys_target_switches() {
    let valid = r#"pub fn marker() {}
pub fn ok() { marker(); }
#[test] #[ignore] fn unit() { marker(); }
pub fn after() { marker(); }
#[cfg(test)]
mod nested {
    pub fn helper() { super::marker(); }
}
#[cfg(test)] mod checks;
mod gated;"#;
    let broken = format!("{valid}\npub fn broken() -> i32 {{ \"oops\" }}");
    let ws = create_lifecycle_test_workspace(&broken);
    let dir = ws.path();
    fs::write(
        dir.join("src/checks.rs"),
        "pub fn helper() { crate::marker(); }",
    )
    .unwrap();
    fs::write(
        dir.join("src/gated.rs"),
        "#![cfg(test)]\npub fn first() { crate::marker(); }\npub fn second() { crate::marker(); }",
    )
    .unwrap();
    for (flag, expected) in [("--no-tests", 2), ("--tests", 7), ("--no-tests", 2)] {
        let index = run_lifecycle_cli_query(dir, &["index_workspace_code_graph", "--force", flag]);
        assert_eq!(index["rustc_status"], "failed");
        if index["ra_lsif_status"] == "ok" {
            let calls = run_lifecycle_cli_query(dir, &["list_symbol_incoming_callers", "marker"]);
            assert_eq!(calls["total"], expected, "{flag}: {calls}");
            assert_eq!(index["level1_ra_overlay_edges"], expected);
            assert_eq!(calls["incoming"][0]["evidence_source"], "ra-hir");
            for owner in ["::ok", "::after"] {
                assert!(
                    calls["incoming"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|row| row["owner"].as_str().unwrap().ends_with(owner)),
                    "{flag}: {calls}"
                );
            }
        }
    }
    fs::write(dir.join("src/lib.rs"), valid).unwrap();
    let fixed = run_lifecycle_cli_query(
        dir,
        &["index_workspace_code_graph", "--force", "--no-tests"],
    );
    assert_eq!(fixed["rustc_status"], "ok");
    assert_eq!(fixed["level1_ra_overlay_edges"], 0);
    let calls = run_lifecycle_cli_query(dir, &["list_symbol_incoming_callers", "marker"]);
    assert_eq!(calls["total"], 2);
    assert_eq!(calls["incoming"][0]["evidence_source"], "rustc_thir");
}

#[test]
fn test_filter_same_line_tests() {
    let ws = create_lifecycle_test_workspace(
        r#"pub fn marker() {}
pub fn live() { marker(); }
pub fn other() {} #[test] fn ut() { marker(); }
#[test] fn ut2() { marker(); } pub fn after() { marker(); }
pub fn before() { marker(); } #[cfg(test)] mod tests { pub fn hidden() { super::marker(); } }
pub fn broken() -> i32 { "oops" }"#,
    );
    let dir = ws.path();
    let index = run_lifecycle_cli_query(
        dir,
        &["index_workspace_code_graph", "--force", "--no-tests"],
    );
    assert_eq!(index["rustc_status"], "failed");
    if index["ra_lsif_status"] == "ok" {
        let calls = run_lifecycle_cli_query(dir, &["list_symbol_incoming_callers", "marker"]);
        let owners: Vec<_> = calls["incoming"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["owner"].as_str().unwrap().rsplit("::").next().unwrap())
            .collect();
        assert_eq!(owners, ["live", "after", "before"]);
        assert_eq!(index["level1_ra_overlay_edges"], 3);
    }
}

#[test]
fn test_failed_overlay_preserves_both_sources_at_one_site() {
    let valid = "pub fn marker() {}\npub fn ok() { marker(); }";
    let ws = create_lifecycle_test_workspace(valid);
    let dir = ws.path();
    run_lifecycle_cli_query(dir, &["index_workspace_code_graph", "--tests"]);
    fs::write(
        dir.join("src/lib.rs"),
        format!("{valid}\npub fn broken() -> i32 {{ \"oops\" }}"),
    )
    .unwrap();
    let index = run_lifecycle_cli_query(
        dir,
        &["index_workspace_code_graph", "--force", "--no-tests"],
    );
    assert_eq!(index["targets_prior_preserved"], 1);
    let calls = run_lifecycle_cli_query(dir, &["list_symbol_incoming_callers", "marker"]);
    assert_eq!(calls["total"], 1, "{calls}");
    if index["ra_lsif_status"] == "ok" {
        let site = &calls["incoming"][0];
        assert_eq!(site["evidence_source"], "ra-hir");
        assert_eq!(
            site["evidence_sources"],
            serde_json::json!(["prior-build", "ra-hir"])
        );
        assert_eq!(site["build_configs"].as_array().unwrap().len(), 2);
        let raw = run_lifecycle_cli_query(
            dir,
            &[
                "run_readonly_sql_query",
                "SELECT evidence_source FROM v2_call_edges WHERE target_short='marker'",
            ],
        );
        assert_eq!(raw["row_count"], 2);
    }
}

#[test]
fn test_failed_build_preserves_provenance() {
    let ws = create_lifecycle_test_workspace("pub fn old(){}\npub fn caller(){ old(); }");
    let dir = ws.path();
    run_lifecycle_cli_query(dir, &["index_workspace_code_graph"]);
    fs::write(
        dir.join("src/lib.rs"),
        "pub fn new_fn(){}\npub fn caller(){ new_fn(); }\npub fn broken()->i32 { \"oops\" }",
    )
    .unwrap();
    assert_eq!(
        run_lifecycle_cli_query(dir, &["list_symbol_incoming_callers", "old"])["freshness"],
        "stale"
    );
    let failed = run_lifecycle_cli_query(dir, &["index_workspace_code_graph", "--force"]);
    assert_eq!(failed["freshness"], "stale");
    assert_eq!(failed["rustc_status"], "failed");
    assert_eq!(failed["targets_failed"].as_array().unwrap().len(), 2);
    assert_eq!(failed["targets_prior_preserved"], 2);
    if failed["ra_lsif_status"] == "ok" {
        assert_eq!(failed["targets_ra_overlay"], 1);
        assert_eq!(failed["level1_ra_overlay_edges"], 1);
        let new_call = run_lifecycle_cli_query(dir, &["list_symbol_incoming_callers", "new_fn"]);
        assert_eq!(new_call["incoming"][0]["evidence_source"], "ra-hir");
    }
    assert_eq!(
        failed["ra_diagnostics_count"],
        failed["ra_diagnostics_indexed"]
    );
    let old = run_lifecycle_cli_query(dir, &["list_symbol_incoming_callers", "old"]);
    assert_eq!(old["freshness"], "stale");
    assert_eq!(old["incoming"][0]["evidence_source"], "prior-build");
    assert_eq!(old["incoming_coverage"]["test_targets_indexed"], false);
    assert_eq!(
        old["incoming_coverage"]["failed_target_kinds"],
        serde_json::json!(["lib", "lib-test"])
    );
    let diag = run_lifecycle_cli_query(dir, &["list_workspace_compiler_diagnostics"]);
    assert_eq!(diag["freshness"], "stale");
    assert!(
        diag["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["code"] == "E0308" && row["evidence_source"] == "rustc")
    );
    assert!(!diag.to_string().contains("Stack backtrace:"));
}

#[test]
fn test_repair_retires_overlay_edges() {
    let valid = "pub fn leaf(){}\npub fn caller(){ leaf(); }";
    let ws =
        create_lifecycle_test_workspace(&format!("{valid}\npub fn broken()->i32 {{ \"oops\" }}"));
    let dir = ws.path();
    let broken = run_lifecycle_cli_query(dir, &["index_workspace_code_graph", "--force"]);
    fs::write(dir.join("src/lib.rs"), valid).unwrap();
    let fixed = run_lifecycle_cli_query(dir, &["index_workspace_code_graph", "--force"]);
    assert_eq!(fixed["targets_succeeded"], 2);
    let calls = run_lifecycle_cli_query(dir, &["list_symbol_incoming_callers", "leaf"]);
    assert_eq!(calls["total"], 1, "{calls}");
    assert_eq!(calls["incoming"][0]["evidence_source"], "rustc_thir");
    assert_eq!(calls["freshness"], "current");
    assert_eq!(
        run_lifecycle_cli_query(dir, &["list_workspace_compiler_diagnostics"])["total"],
        0
    );
    assert_eq!(broken["rustc_status"], "failed");
    assert_eq!(broken["targets_failed"].as_array().unwrap().len(), 2);
}

#[test]
fn test_diagnostic_timeout_remains_visible() {
    let ws = create_lifecycle_test_workspace("pub fn leaf(){}");
    let dir = ws.path();
    let indexed = run_lifecycle_cli_query(
        dir,
        &["index_workspace_code_graph", "--ra-timeout-secs", "0"],
    );
    assert_eq!(indexed["ra_diagnostics_timed_out"], true);
    let diag = run_lifecycle_cli_query(dir, &["list_workspace_compiler_diagnostics"]);
    assert_eq!(diag["ra_diagnostics_status"], "timed_out");
    assert_eq!(diag["ra_diagnostics_timed_out"], true);
}

#[test]
fn test_unavailable_snapshot_stays_unavailable() {
    let ws = create_lifecycle_test_workspace("pub fn broken()->i32 { \"oops\" }");
    let dir = ws.path();
    let failed = run_lifecycle_cli_query(dir, &["index_workspace_code_graph", "--force"]);
    assert_eq!(failed["freshness"], "unavailable");
    assert_eq!(
        run_lifecycle_cli_query(dir, &["list_workspace_compiler_diagnostics"])["freshness"],
        "unavailable"
    );
}

#[test]
fn test_overlay_excludes_successful_packages() {
    let ws = tempfile::tempdir().unwrap();
    let dir = ws.path();
    fs::write(
        dir.join("Cargo.toml"),
        "[workspace]\nmembers=['healthy','broken']\nresolver='2'\n",
    )
    .unwrap();
    for (pkg, source) in [
        ("healthy", "pub fn leaf() {}\npub fn call() { leaf(); }"),
        ("broken", "pub fn broken() -> u32 { \"oops\" }"),
    ] {
        fs::create_dir_all(dir.join(pkg).join("src")).unwrap();
        fs::write(
            dir.join(pkg).join("Cargo.toml"),
            format!("[package]\nname='{pkg}'\nversion='0.1.0'\nedition='2021'\n"),
        )
        .unwrap();
        fs::write(dir.join(pkg).join("src/lib.rs"), source).unwrap();
    }
    let indexed = run_lifecycle_cli_query(dir, &["index_workspace_code_graph"]);
    assert_eq!(indexed["rustc_status"], "partial");
    assert_eq!(indexed["targets_ra_overlay"], 0);
    assert_eq!(indexed["level1_ra_overlay_edges"], 0);
    let calls = run_lifecycle_cli_query(dir, &["list_symbol_incoming_callers", "leaf"]);
    assert_eq!(calls["total"], 1);
    assert_eq!(calls["freshness"], "stale");
}

#[test]
fn test_failed_feature_retains_prior_provenance() {
    let ws = create_lifecycle_test_workspace("pub fn old() {}\npub fn caller() {old();}");
    let dir = ws.path();
    fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname='lifecycle'\nversion='0.1.0'\nedition='2021'\n[features]\nextra=[]\n",
    )
    .unwrap();
    run_lifecycle_cli_query(
        dir,
        &[
            "index_workspace_code_graph",
            "--no-tests",
            "--features",
            "extra",
        ],
    );
    fs::write(
        dir.join("src/lib.rs"),
        "pub fn broken() -> i32 { \"oops\" }",
    )
    .unwrap();
    let failed = run_lifecycle_cli_query(
        dir,
        &[
            "index_workspace_code_graph",
            "--force",
            "--no-tests",
            "--ra-timeout-secs",
            "0",
        ],
    );
    let calls = run_lifecycle_cli_query(dir, &["list_symbol_incoming_callers", "old"]);
    assert_eq!(calls["incoming"][0]["evidence_source"], "prior-build");
    assert_eq!(calls["freshness"], "stale");
    assert_eq!(failed["freshness"], calls["freshness"]);
    assert_eq!(failed["targets_prior_preserved"], 1);
    let diag = run_lifecycle_cli_query(dir, &["list_workspace_compiler_diagnostics"]);
    assert_eq!(diag["ra_diagnostics_timed_out"], true);
    assert!(
        diag["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["code"] == "E0308")
    );
}

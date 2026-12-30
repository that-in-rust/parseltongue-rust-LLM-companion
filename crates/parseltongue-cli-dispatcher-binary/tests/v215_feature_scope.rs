#![allow(clippy::unwrap_used)]

//! REQ-RUST-269.1 — check both projections of the same Cargo feature graph.
use serde_json::Value;
use std::{fs, path::Path, process::Command};

fn cli(root: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_parseltongue"))
        .args(args)
        .current_dir(root)
        .env("PARSELTONGUE_HINTS", "0")
        .output()
        .unwrap()
}

fn query(root: &Path, args: &[&str]) -> Value {
    let result = cli(root, args);
    assert!(
        result.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    serde_json::from_slice(&result.stdout).unwrap()
}

fn fixture_two() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test-fixtures/fixture-2");
    for file in [
        "Cargo.toml",
        "codec-core/Cargo.toml",
        "codec-core/src/lib.rs",
        "codec-core/src/serde_bridge.rs",
        "codec-core/tests/smoke.rs",
        "codec-macro/Cargo.toml",
        "codec-macro/src/lib.rs",
    ] {
        let dest = dir.path().join(file);
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        fs::copy(fixture.join(file), dest).unwrap();
    }
    dir
}

// REQ-RUST-269.1 / 272.1: compiler shards are reusable, diagnostics are shared.
#[test]
fn cached_diagnostics_follow_the_requested_feature_build() {
    let dir = fixture_two();
    let root = dir.path();
    let mut initial = Vec::new();
    for (step, selected) in [false, true, false, true].into_iter().enumerate() {
        let args: &[&str] = if selected {
            &["index_workspace_code_graph", ".", "--features", "audit"]
        } else {
            &["index_workspace_code_graph", "."]
        };
        let index = query(root, args);
        assert_eq!(index["reused"], step >= 2, "step {step}: {index}");
        let diag = query(
            root,
            &[
                "list_workspace_compiler_diagnostics",
                "--include-inactive",
                ".",
            ],
        );
        if step > 0 {
            assert_eq!(diag["diagnostic_features_csv"], index["features"]);
        }
        assert_eq!(
            diag["ra_diagnostics_status"], index["ra_diagnostics_status"],
            "step {step}"
        );
        assert_eq!(diag["ra_diagnostics_timed_out"], false);
        if step < 2 {
            assert_eq!(diag["total"], if selected { 0 } else { 4 });
            initial.push(diag["diagnostics"].clone());
        } else {
            assert_eq!(diag["diagnostics"], initial[step - 2], "step {step}");
        }
        let hidden = query(root, &["list_workspace_compiler_diagnostics", "."]);
        assert_eq!(hidden["hidden_inactive_count"], diag["total"]);
        let def = query(root, &["find_symbol_exact_definition", "audit_log"]);
        if step == 0 {
            assert!(def.get("ra_lsif_status").is_none());
        } else {
            assert_eq!(def["ra_lsif_status"], "default_features_only");
        }
    }

    // A cooldown skip must disclose the actual diagnostic build and leave it
    // intact, since extracting live rows would mix two source revisions.
    let lib = root.join("codec-core/src/lib.rs");
    fs::write(
        &lib,
        format!("{}\n// changed\n", fs::read_to_string(&lib).unwrap()),
    )
    .unwrap();
    let skipped = query(root, &["index_workspace_code_graph", "."]);
    assert_eq!(skipped["cooldown_skipped"], true);
    assert_eq!(skipped["ra_diagnostics_refreshed"], false);
    let diag = query(
        root,
        &[
            "list_workspace_compiler_diagnostics",
            "--include-inactive",
            ".",
        ],
    );
    assert_eq!(skipped["diagnostic_features_csv"], "audit");
    assert_eq!(
        diag["diagnostic_features_csv"],
        skipped["diagnostic_features_csv"]
    );
    assert_eq!(
        diag["ra_diagnostics_status"],
        skipped["ra_diagnostics_status"]
    );
    assert_eq!(diag["diagnostics"], initial[1]);
}

#[test]
fn test_count_active_file_gates() {
    let dir = fixture_two();
    let root = dir.path();
    query(
        root,
        &[
            "index_workspace_code_graph",
            ".",
            "--features",
            "audit,serde_mode",
        ],
    );
    let file = "codec-core/src/lib.rs";
    let all = query(root, &["check_feature_cfg_gates", file]);
    assert_eq!(all["total"], 3, "{all}");
    assert_eq!(all["returned"], 3);
    assert_eq!(all["truncated"], false);
    let limited = query(root, &["check_feature_cfg_gates", file, "--limit", "1"]);
    assert_eq!(limited["total"], 3);
    assert_eq!(limited["returned"], 1);
    assert_eq!(limited["truncated"], true);
    assert_eq!(
        limited["cfg_status"]["cfg_gates"].as_array().unwrap().len(),
        1
    );
    assert_eq!(limited["cfg_status"]["inactive_region_count"], 0);
}

#[test]
fn selected_feature_symbol_queries_disclose_default_only_coverage() {
    let dir = fixture_two();
    let root = dir.path();
    let selected = ["index_workspace_code_graph", ".", "--features", "audit"];
    query(root, &selected);
    for verb in [
        "find_symbol_exact_definition",
        "list_symbol_reference_sites",
        "inspect_symbol_full_context",
    ] {
        let answer = query(root, &[verb, "audit_log", "--no-hints", "."]);
        assert_eq!(
            answer["ra_lsif_status"], "default_features_only",
            "{verb}: {answer}"
        );
    }
    query(root, &["index_workspace_code_graph", "."]);
    let cached = query(root, &selected);
    assert_eq!(cached["reused"], true);
    let diag = query(
        root,
        &[
            "list_workspace_compiler_diagnostics",
            "--include-inactive",
            ".",
        ],
    );
    assert_eq!(diag["ra_diagnostics_status"], "default_features_only");
    assert_eq!(diag["total"], 0);
    let repeated = query(root, &selected);
    assert_eq!(repeated["reused"], true);
    assert_eq!(repeated["ra_diagnostics_refreshed"], false);
}

fn workspace() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("Cargo.toml"),
        r#"[workspace]
members = ["left", "right"]
exclude = ["excluded"]
resolver = "2"
"#,
    )
    .unwrap();
    for name in ["left", "right", "excluded"] {
        let pkg = root.join(name);
        fs::create_dir_all(pkg.join("src")).unwrap();
        fs::write(
            pkg.join("Cargo.toml"),
            format!(
                r#"[package]
name="{name}"
version="0.1.0"
edition="2024"
[features]
default=["base"]
base=["leaf"]
leaf=[]
a=[]
b=[]
c=[]
"#
            ),
        )
        .unwrap();
        fs::write(
            pkg.join("src/lib.rs"),
            r#"pub fn plain() {}
#[cfg(all(feature = "a", not(feature = "b")))]
pub fn first() { plain() }
#[cfg(any(feature = "a", feature = "c"))]
pub fn second() { plain() }
#[cfg(feature = "leaf")]
pub struct DefaultEnabled;
#[cfg(all(feature = "a", any(feature = "b", feature = "c")))]
pub mod child;
"#,
        )
        .unwrap();
        fs::write(pkg.join("src/child.rs"), "pub struct ZeroCalls;\n").unwrap();
    }
    dir
}

#[test]
fn all_eight_feature_combinations() {
    let dir = workspace();
    let root = dir.path();
    for features in ["a", "b", "c", "a,b", "a,c", "b,c", "a,b,c", ""] {
        let mut args = vec!["rebuild_workspace_code_graph", "."];
        if !features.is_empty() {
            args.extend(["--features", features]);
        }
        query(root, &args);
        let a = features.contains('a');
        let b = features.contains('b');
        let c = features.contains('c');
        let file = "left/src/lib.rs";
        let result = query(root, &["check_feature_cfg_gates", file]);
        let gates = &result["cfg_status"]["cfg_gates"];
        let expected = [a && !b, a || c, true, a && (b || c)];
        for (idx, active) in expected.into_iter().enumerate() {
            assert_eq!(
                gates[idx]["active_in_snapshot"], active,
                "{features}: {result}"
            );
        }
        assert_eq!(result["cfg_status"]["file_active"], true);
        let feature = query(root, &["check_feature_cfg_gates", file, "--feature", "a"]);
        assert_eq!(feature["total"], 3);
        for (idx, gate) in [0, 1, 3].into_iter().enumerate() {
            assert_eq!(
                feature["feature_sites"][idx]["active_in_snapshot"],
                expected[gate]
            );
        }
        assert_eq!(
            query(root, &["list_file_symbol_outline", "left/src/child.rs"])["file_active"],
            expected[3]
        );
    }
}

#[test]
fn reject_invalid_feature_requests() {
    let dir = workspace();
    for feature in ["typo", "left/nope", "excluded/a"] {
        let result = cli(
            dir.path(),
            &["index_workspace_code_graph", ".", "--features", feature],
        );
        assert_eq!(result.status.code(), Some(2), "{feature}");
        assert!(String::from_utf8_lossy(&result.stderr).contains(feature));
    }
}

#[test]
fn qualified_features_and_shards() {
    let dir = workspace();
    let root = dir.path();
    let index = query(
        root,
        &["index_workspace_code_graph", ".", "--features", "left/a"],
    );
    assert!(
        index["build_coverage"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b["build_config"] == "a:left:lib"),
        "{index}"
    );
    let cfg = query(root, &["check_feature_cfg_gates", "--feature", "a"]);
    assert_eq!(cfg["total"], 6, "{cfg}");
    assert!(cfg["feature_enabled_in_snapshot"].is_null());
    for site in cfg["feature_sites"].as_array().unwrap() {
        let left = site["file_path"] == "left/src/lib.rs";
        assert_eq!(site["active_in_snapshot"], left && site["line_start"] != 8);
    }
    assert!(
        query(root, &["list_file_symbol_outline", "left/src/missing.rs"])["file_active"].is_null()
    );
    let filtered = query(root, &["check_feature_cfg_gates", "--feature", "left/a"]);
    assert_eq!(filtered["total"], 3);
    assert_eq!(filtered["feature_enabled_in_snapshot"], true);
    query(root, &["index_workspace_code_graph", "."]);
    let mixed = query(root, &["check_feature_cfg_gates", "left/src/lib.rs"]);
    assert!(
        mixed["cfg_status"]["cfg_gates"][0]["active_in_snapshot"].is_null(),
        "{mixed}"
    );
    assert!(mixed["cfg_status"]["inactive_feature_hint"].is_null());
}

#[test]
fn cargo_forwards_workspace_dependency_features() {
    let dir = workspace();
    let root = dir.path();
    let manifest = root.join("left/Cargo.toml");
    let mut toml = fs::read_to_string(&manifest).unwrap();
    toml.push_str("forward = [\"right/a\"]\n[dependencies]\nright = { path = \"../right\" }\n");
    fs::write(manifest, toml).unwrap();
    fs::write(
        root.join("right/src/lib.rs"),
        r#"#[cfg(feature = "a")] pub fn forwarded() {}
#[cfg(feature = "b")]
mod off {
    #[cfg(feature = "a")]
    pub fn nested() {}
}
"#,
    )
    .unwrap();
    query(
        root,
        &[
            "index_workspace_code_graph",
            ".",
            "--features",
            "left/forward",
        ],
    );
    let cfg = query(root, &["check_feature_cfg_gates", "--feature", "right/a"]);
    assert_eq!(cfg["feature_enabled_in_snapshot"], true, "{cfg}");
    assert_eq!(cfg["feature_sites"][0]["active_in_snapshot"], true);
    assert_eq!(cfg["feature_sites"][1]["active_in_snapshot"], false);
}

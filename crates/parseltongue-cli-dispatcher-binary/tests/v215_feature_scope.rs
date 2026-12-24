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
        let mut args = vec!["reindex", "."];
        if !features.is_empty() {
            args.extend(["--features", features]);
        }
        query(root, &args);
        let a = features.contains('a');
        let b = features.contains('b');
        let c = features.contains('c');
        let file = "left/src/lib.rs";
        let result = query(root, &["cfg", file]);
        let gates = &result["cfg_status"]["cfg_gates"];
        let expected = [a && !b, a || c, true, a && (b || c)];
        for (idx, active) in expected.into_iter().enumerate() {
            assert_eq!(
                gates[idx]["active_in_snapshot"], active,
                "{features}: {result}"
            );
        }
        assert_eq!(result["cfg_status"]["file_active"], true);
        let feature = query(root, &["cfg", file, "--feature", "a"]);
        assert_eq!(feature["total"], 3);
        for (idx, gate) in [0, 1, 3].into_iter().enumerate() {
            assert_eq!(
                feature["feature_sites"][idx]["active_in_snapshot"],
                expected[gate]
            );
        }
        assert_eq!(
            query(root, &["outline", "left/src/child.rs"])["file_active"],
            expected[3]
        );
    }
}

#[test]
fn reject_invalid_feature_requests() {
    let dir = workspace();
    for feature in ["typo", "left/nope", "excluded/a"] {
        let result = cli(dir.path(), &["index", ".", "--features", feature]);
        assert_eq!(result.status.code(), Some(2), "{feature}");
        assert!(String::from_utf8_lossy(&result.stderr).contains(feature));
    }
}

#[test]
fn qualified_features_and_shards() {
    let dir = workspace();
    let root = dir.path();
    let index = query(root, &["index", ".", "--features", "left/a"]);
    assert!(
        index["build_coverage"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b["build_config"] == "a:left:lib"),
        "{index}"
    );
    let cfg = query(root, &["cfg", "--feature", "a"]);
    assert_eq!(cfg["total"], 6, "{cfg}");
    assert!(cfg["feature_enabled_in_snapshot"].is_null());
    for site in cfg["feature_sites"].as_array().unwrap() {
        let left = site["file_path"] == "left/src/lib.rs";
        assert_eq!(site["active_in_snapshot"], left && site["line_start"] != 8);
    }
    assert!(query(root, &["outline", "left/src/missing.rs"])["file_active"].is_null());
    let filtered = query(root, &["cfg", "--feature", "left/a"]);
    assert_eq!(filtered["total"], 3);
    assert_eq!(filtered["feature_enabled_in_snapshot"], true);
    query(root, &["index", "."]);
    let mixed = query(root, &["cfg", "left/src/lib.rs"]);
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
    query(root, &["index", ".", "--features", "left/forward"]);
    let cfg = query(root, &["cfg", "--feature", "right/a"]);
    assert_eq!(cfg["feature_enabled_in_snapshot"], true, "{cfg}");
    assert_eq!(cfg["feature_sites"][0]["active_in_snapshot"], true);
    assert_eq!(cfg["feature_sites"][1]["active_in_snapshot"], false);
}

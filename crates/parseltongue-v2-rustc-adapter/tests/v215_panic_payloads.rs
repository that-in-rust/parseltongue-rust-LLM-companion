//! REQ-RUST-267.1: generic panic targets and macro spans in Rust 2018 MIR.
#![allow(clippy::unwrap_used)]

use parseltongue_core_row_types::{SemanticRelationKind, strip_crate_disambiguator};
use parseltongue_v2_rustc_adapter::{RustcBuildTargetSpec, RustcThirMirCollector};
use std::fs;

fn assert_edition_2018_panics(source: &str, expected: &[(u32, u32, &str)]) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(
        root.join("Cargo.toml"),
        "[package]\nname='payloads'\nversion='0.1.0'\nedition='2018'\n",
    )
    .unwrap();
    fs::write(root.join("src/lib.rs"), source).unwrap();
    let collector = RustcThirMirCollector::new(root, root.join("target"));
    let rows = collector
        .collect_level2_mir_lifecycle(&[RustcBuildTargetSpec {
            package_name: None,
            features: vec![],
            target_kind: "lib".into(),
            target_name: None,
            build_config_label: "default:lib".into(),
        }])
        .unwrap();
    let mut sites: Vec<_> = rows
        .iter()
        .filter(|row| row.relation == SemanticRelationKind::PanicAbort)
        .map(|row| {
            let [line, col, ..] = row.span.line_columns;
            (line, col, strip_crate_disambiguator(&row.target))
        })
        .collect();
    sites.sort_unstable();
    assert_eq!(sites.len(), expected.len(), "{sites:?}");
    for ((line, col, target), site) in sites.iter().zip(expected) {
        assert_eq!((*line, *col, target.as_str()), *site);
    }
}

#[test]
fn collect_edition_2018_panics() {
    assert_edition_2018_panics(
        r#"#![allow(non_fmt_panics)]
pub fn choose(x: bool) {
    if x { panic!("first") } else { panic!("second") }
}
pub fn typed() { panic!(42u32) }
pub fn empty() { panic!() }
pub fn tuple() { std::panic::panic_any((true, 3u8)) }
pub fn safe() {
    fn begin_panic<T>(_: T) {}
    fn panic_any<T>(_: T) {}
    begin_panic(1);
    panic_any(2);
}
pub fn value(x: u8) { panic!("{}", x) }
"#,
        &[
            (3, 12, "std::rt::begin_panic"),
            (3, 37, "std::rt::begin_panic"),
            (5, 18, "std::rt::begin_panic"),
            (6, 18, "std::rt::begin_panic"),
            (7, 18, "std::panic::panic_any"),
            (14, 23, "std::rt::panic_display"),
        ],
    );
}

#[test]
fn resolve_imported_panic_any() {
    assert_edition_2018_panics(
        r#"use std::panic::panic_any;
pub fn pointer(f: fn() -> u32) { panic_any(f) }
"#,
        &[(2, 34, "std::panic::panic_any")],
    );
}

#[test]
fn resolve_core_panic_macros() {
    assert_edition_2018_panics(
        r#"#![no_std]
pub fn text() { panic!("text") }
pub fn value(x: u8) { panic!("{}", x) }
pub fn mixed(x: u8) { panic!("x: {}", x) }
pub fn panic<T>(_: T) {}
pub fn safe() { panic(3) }
"#,
        &[
            (2, 17, "core::panicking::panic"),
            (3, 23, "core::panicking::panic_display"),
            (4, 23, "core::panicking::panic_fmt"),
        ],
    );
}

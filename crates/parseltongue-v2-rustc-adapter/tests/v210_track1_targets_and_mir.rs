#![allow(clippy::expect_used, clippy::unwrap_used)]

//! v2.1.0 Track 1 executable specs:
//! - `REQ-RUST-254.1 A-B`: every Cargo target kind is discovered, test/bench
//!   targets get their own build-config shards, and coverage is reported honestly.
//! - `REQ-RUST-256.1 A-B`: `slice_unsize` vs `vtable_unsize`, argument and
//!   nested-scope drop locals resolve, and drops carry a significance label.

use parseltongue_core_row_types::{RustcTargetKind, SemanticRelationKind, V2SemanticEdgeRecord};
use parseltongue_v2_rustc_adapter::{
    RustcBuildTargetSpec, RustcDiscoveredTarget, RustcThirMirCollector, TARGET_STATUS_FAILED,
    TARGET_STATUS_INDEXED, TARGET_STATUS_SKIPPED_NOT_REQUESTED,
    TARGET_STATUS_SKIPPED_REQUIRED_FEATURES, V2TargetCoverageEntry, mark_target_coverage_failed,
    parse_mir_lifecycle_facts, select_targets_for_index, target_coverage_entries_from_json,
    target_coverage_entries_to_json,
};
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use tempfile::TempDir;

// ---------------------------------------------------------------------------
// REQ-RUST-256.1: MIR accuracy on verbatim `-Zunpretty=mir -Zmir-include-spans` text
// ---------------------------------------------------------------------------

/// Verbatim rustc 1.100 MIR for `slice_it` / `dyn_it` (trimmed to the coercions).
const MIR_UNSIZE: &str = r#"// WARNING: This output format is intended for human consumers only

fn slice_it() -> usize {
    let mut _0: usize;                   // return place in scope 0 at src/lib.rs:11:22: 11:27
    let _1: [u8; 4];                     // in scope 0 at src/lib.rs:12:9: 12:12
    let _3: &[u8; 4];                    // in scope 0 at src/lib.rs:13:20: 13:24
    scope 1 {
        debug arr => _1;                 // in scope 1 at src/lib.rs:12:9: 12:12
        let _2: &[u8];                   // in scope 1 at src/lib.rs:13:9: 13:10
        scope 2 {
            debug s => _2;               // in scope 2 at src/lib.rs:13:9: 13:10
        }
    }

    bb0: {
        _1 = [const 1_u8, const 2_u8, const 3_u8, const 4_u8]; // scope 0 at src/lib.rs:12:15: 12:29
        _3 = &_1;                        // scope 1 at src/lib.rs:13:20: 13:24
        _2 = copy _3 as &[u8] (PointerCoercion(Unsize, Implicit)); // scope 1 at src/lib.rs:13:20: 13:24
        _0 = PtrMetadata(copy _2);       // scope 2 at src/lib.rs:14:5: 14:12
        return;                          // scope 0 at src/lib.rs:15:2: 15:2
    }
}

fn dyn_it(_1: &u32) -> String {
    debug v => _1;                       // in scope 0 at src/lib.rs:17:15: 17:16
    let mut _0: std::string::String;     // return place in scope 0 at src/lib.rs:17:27: 17:33
    let _2: &dyn std::fmt::Debug;        // in scope 0 at src/lib.rs:18:9: 18:10

    bb0: {
        _2 = copy _1 as &dyn std::fmt::Debug (PointerCoercion(Unsize, Implicit)); // scope 0 at src/lib.rs:18:25: 18:26
        return;                          // scope 0 at src/lib.rs:20:2: 20:2
    }
}

fn boxed(_1: Box<Concrete>) -> Box<dyn Trait + Send> {
    let mut _0: std::boxed::Box<dyn Trait + std::marker::Send>; // return place in scope 0 at src/lib.rs:30:1: 30:2

    bb0: {
        _0 = move _1 as std::boxed::Box<dyn Trait + std::marker::Send> (PointerCoercion(Unsize, Implicit)); // scope 0 at src/lib.rs:31:5: 31:6
        return;                          // scope 0 at src/lib.rs:32:2: 32:2
    }
}

fn str_like(_1: &MyStr<[u8; 3]>) -> () {
    let _2: &MyStr<[u8]>;                // in scope 0 at src/lib.rs:40:9: 40:10
    let _3: &Guardyn<[u8]>;              // in scope 0 at src/lib.rs:41:9: 41:10

    bb0: {
        _2 = copy _1 as &MyStr<[u8]> (PointerCoercion(Unsize, Implicit)); // scope 0 at src/lib.rs:40:20: 40:21
        _3 = copy _1 as &Guardyn <[u8]> (PointerCoercion(Unsize, Implicit)); // scope 0 at src/lib.rs:41:20: 41:21
        return;                          // scope 0 at src/lib.rs:42:2: 42:2
    }
}
"#;

/// Verbatim rustc 1.100 MIR shapes for an argument guard and nested-scope locals.
const MIR_DROPS: &str = r#"fn take_guard(_1: std::sync::MutexGuard<'_, u32>) -> u32 {
    debug g => _1;                       // in scope 0 at src/lib.rs:22:19: 22:20
    let mut _0: u32;                     // return place in scope 0 at src/lib.rs:22:46: 22:49
    let mut _2: &u32;                    // in scope 0 at src/lib.rs:23:5: 23:7
    let mut _3: &std::sync::MutexGuard<'_, u32>; // in scope 0 at src/lib.rs:23:6: 23:7

    bb0: {
        _3 = &_1;                        // scope 0 at src/lib.rs:23:6: 23:7
        _2 = <std::sync::MutexGuard<'_, u32> as Deref>::deref(move _3) -> [return: bb1, unwind: bb3]; // scope 0 at src/lib.rs:23:5: 23:7
    }

    bb1: {
        _0 = copy (*_2);                 // scope 0 at src/lib.rs:23:5: 23:7
        drop(_1) -> [return: bb2, unwind continue]; // scope 0 at src/lib.rs:24:1: 24:2
    }

    bb2: {
        return;                          // scope 0 at src/lib.rs:24:2: 24:2
    }

    bb3 (cleanup): {
        drop(_1) -> [return: bb4, unwind terminate(cleanup)]; // scope 0 at src/lib.rs:24:1: 24:2
    }

    bb4 (cleanup): {
        resume;                          // scope 0 at src/lib.rs:22:1: 24:2
    }
}

fn nested(_1: &std::sync::Mutex<u32>, _2: fn(u8, u8) -> std::collections::HashMap<u8, u8>, _3: std::sync::RwLockReadGuard<'_, (u8, u8)>) -> u32 {
    debug m => _1;                       // in scope 0 at src/lib.rs:26:15: 26:16
    let mut _0: u32;                     // return place in scope 0 at src/lib.rs:26:46: 26:49
    let _5: [std::string::String; 2];    // in scope 0 at src/lib.rs:27:17: 27:34
    scope 1 {
        debug f => _7;                   // in scope 1 at src/lib.rs:29:13: 29:14
        let _7: std::fs::File;           // in scope 1 at src/lib.rs:29:13: 29:14
        scope 2 {
            debug v => _9;               // in scope 2 at src/lib.rs:30:13: 30:14
            let mut _9: std::vec::Vec<u8>; // in scope 2 at src/lib.rs:30:13: 30:14
        }
    }

    bb0: {
        drop(_9) -> [return: bb1, unwind: bb5]; // scope 2 at src/lib.rs:32:5: 32:6
    }

    bb1: {
        drop(_7) -> [return: bb2, unwind continue]; // scope 1 at src/lib.rs:32:5: 32:6
    }

    bb2: {
        drop(_5) -> [return: bb3, unwind continue]; // scope 0 at src/lib.rs:33:1: 33:2
    }

    bb3: {
        drop(_3) -> [return: bb4, unwind continue]; // scope 0 at src/lib.rs:33:1: 33:2
    }

    bb4: {
        drop(_42) -> [return: bb6, unwind continue]; // scope 0 at src/lib.rs:34:1: 34:2
    }

    bb5 (cleanup): {
        drop(_7) -> [return: bb6, unwind terminate(cleanup)]; // scope 1 at src/lib.rs:32:5: 32:6
    }

    bb6: {
        return;                          // scope 0 at src/lib.rs:34:2: 34:2
    }
}
"#;

fn lifecycle(mir: &str) -> Vec<V2SemanticEdgeRecord> {
    parse_mir_lifecycle_facts(mir, "default:probe:lib", &HashMap::new())
}

fn unsize_rows(rows: &[V2SemanticEdgeRecord]) -> Vec<(&str, &str, &str)> {
    rows.iter()
        .filter(|r| {
            matches!(
                r.relation,
                SemanticRelationKind::VtableUnsize | SemanticRelationKind::SliceUnsize
            )
        })
        .map(|r| (r.owner.as_str(), r.relation.as_str(), r.target.as_str()))
        .collect()
}

fn drop_row<'a>(
    rows: &'a [V2SemanticEdgeRecord],
    owner: &str,
    relation: SemanticRelationKind,
    local: &str,
) -> &'a V2SemanticEdgeRecord {
    let hits: Vec<_> = rows
        .iter()
        .filter(|r| {
            r.owner == owner && r.relation == relation && r.local_slot.as_deref() == Some(local)
        })
        .collect();
    assert_eq!(hits.len(), 1, "{owner} {relation:?} {local}: {hits:#?}");
    hits[0]
}

#[test]
fn test_classify_array_to_slice_as_slice_unsize_and_dyn_as_vtable_unsize() {
    let rows = lifecycle(MIR_UNSIZE);
    assert_eq!(
        unsize_rows(&rows),
        vec![
            ("slice_it", "slice_unsize", "&[u8]"),
            ("dyn_it", "vtable_unsize", "&dyn std::fmt::Debug"),
            (
                "boxed",
                "vtable_unsize",
                "std::boxed::Box<dyn Trait + std::marker::Send>"
            ),
            ("str_like", "slice_unsize", "&MyStr<[u8]>"),
            // An identifier merely ending in `dyn` is not a trait object.
            ("str_like", "slice_unsize", "&Guardyn <[u8]>"),
        ],
        "REQ-RUST-256.1 A: only `dyn` targets are vtable coercions"
    );
    let slice = rows
        .iter()
        .find(|r| r.relation == SemanticRelationKind::SliceUnsize)
        .unwrap();
    assert_eq!(slice.span.relative_file_path, "src/lib.rs");
    assert_eq!(slice.span.line_columns, [13, 20, 13, 24]);
    assert_eq!(slice.basic_block.as_deref(), Some("bb0"));
}

#[test]
fn test_resolve_argument_and_nested_scope_drop_locals_with_significance() {
    let rows = lifecycle(MIR_DROPS);

    // (a) Function-argument local typed only by the signature line.
    let arg = drop_row(
        &rows,
        "take_guard",
        SemanticRelationKind::ImplicitDrop,
        "_1",
    );
    assert_eq!(arg.target, "std::sync::MutexGuard<'_, u32>");
    assert_eq!(arg.detail_label.as_deref(), Some("guard"));
    assert_eq!(arg.basic_block.as_deref(), Some("bb1"));
    assert_eq!(arg.span.line_columns, [24, 1, 24, 2]);
    let arg_cleanup = drop_row(
        &rows,
        "take_guard",
        SemanticRelationKind::UnwindCleanup,
        "_1",
    );
    assert_eq!(arg_cleanup.target, "std::sync::MutexGuard<'_, u32>");

    // Arguments after a `fn(..) -> ..` pointer type and with nested tuples/generics.
    let third = drop_row(&rows, "nested", SemanticRelationKind::ImplicitDrop, "_3");
    assert_eq!(third.target, "std::sync::RwLockReadGuard<'_, (u8, u8)>");
    assert_eq!(third.detail_label.as_deref(), Some("guard"));

    // (b) Nested-scope `let _N: T;` / `let mut _N: T;` declarations.
    let file = drop_row(&rows, "nested", SemanticRelationKind::ImplicitDrop, "_7");
    assert_eq!(file.target, "std::fs::File");
    assert_eq!(file.detail_label.as_deref(), Some("resource"));
    let file_cleanup = drop_row(&rows, "nested", SemanticRelationKind::UnwindCleanup, "_7");
    assert_eq!(file_cleanup.target, "std::fs::File");

    let vec = drop_row(&rows, "nested", SemanticRelationKind::ImplicitDrop, "_9");
    assert_eq!(vec.target, "std::vec::Vec<u8>");
    assert_eq!(vec.detail_label.as_deref(), Some("plain"));

    // Types containing `;` are not truncated at the array length separator.
    let arr = drop_row(&rows, "nested", SemanticRelationKind::ImplicitDrop, "_5");
    assert_eq!(arr.target, "[std::string::String; 2]");

    // Unresolvable local is labeled honestly, never "unknown".
    let missing = drop_row(&rows, "nested", SemanticRelationKind::ImplicitDrop, "_42");
    assert_eq!(missing.target, "unresolved_local");

    for row in &rows {
        assert_ne!(row.target, "unknown", "{row:#?}");
        if row.relation == SemanticRelationKind::ImplicitDrop {
            assert!(
                matches!(
                    row.detail_label.as_deref(),
                    Some("guard" | "resource" | "plain")
                ),
                "{row:#?}"
            );
        }
    }
}

#[test]
fn test_broaden_guard_types_beyond_mutex_guard() {
    let mir = r#"fn read_then_call(_1: &std::sync::RwLock<u32>) -> () {
    let _2: std::sync::RwLockReadGuard<'_, u32>; // in scope 0 at src/lib.rs:3:9: 3:10

    bb0: {
        _2 = acquire(copy _1) -> [return: bb1, unwind continue]; // scope 0 at src/lib.rs:3:13: 3:30
    }

    bb1: {
        _3 = helper() -> [return: bb2, unwind continue]; // scope 1 at src/lib.rs:4:5: 4:13
    }

    bb2: {
        return;                          // scope 0 at src/lib.rs:5:2: 5:2
    }
}
"#;
    let rows = lifecycle(mir);
    let live: Vec<_> = rows
        .iter()
        .filter(|r| r.relation == SemanticRelationKind::LiveGuardAtCall)
        .collect();
    assert_eq!(live.len(), 1, "{rows:#?}");
    assert_eq!(live[0].target, "helper");
    assert_eq!(
        live[0].guard_types,
        vec!["std::sync::RwLockReadGuard<'_, u32>".to_string()]
    );
}

// ---------------------------------------------------------------------------
// REQ-RUST-254.1: target discovery, selection, coverage, and live test shards
// ---------------------------------------------------------------------------

const PROBE_LIB: &str = r#"use std::fmt::Debug;
use std::fs::File;
use std::sync::{Mutex, MutexGuard};

pub fn encode_to_slice(input: &[u8], out: &mut [u8]) -> usize {
    let n = input.len().min(out.len());
    out[..n].copy_from_slice(&input[..n]);
    n
}

pub fn slice_it() -> usize {
    let arr = [1u8, 2, 3, 4];
    let s: &[u8] = &arr;
    s.len()
}

pub fn dyn_it(v: &u32) -> String {
    let d: &dyn Debug = v;
    format!("{d:?}")
}

pub fn take_guard(g: MutexGuard<'_, u32>) -> u32 {
    *g
}

pub fn nested(m: &Mutex<u32>, path: &str) -> u32 {
    let base = *m.lock().unwrap();
    {
        let f = File::open(path).unwrap();
        let v: Vec<u8> = Vec::new();
        let _ = (&f, &v);
    }
    base
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_test_calls_encode() {
        let mut out = [0u8; 4];
        assert_eq!(encode_to_slice(&[1, 2], &mut out), 2);
    }
}
"#;

fn write(root: &Path, rel: &str, content: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

/// lib + `#[cfg(test)]` + integration test + bench + bin + example, with a
/// feature-gated example and a bench that does not compile.
fn write_probe_crate(root: &Path) {
    write(
        root,
        "Cargo.toml",
        r#"[package]
name = "t1probe"
version = "0.1.0"
edition = "2021"

[features]
extra = []

[[bench]]
name = "speed"
harness = false

[[bench]]
name = "broken"
harness = false

[[example]]
name = "gated"
required-features = ["extra"]

[workspace]
"#,
    );
    write(root, "src/lib.rs", PROBE_LIB);
    write(
        root,
        "src/main.rs",
        "fn main() {\n    let _ = t1probe::slice_it();\n}\n",
    );
    write(
        root,
        "tests/integration.rs",
        "#[test]\nfn integration_calls_encode() {\n    let mut out = [0u8; 2];\n    assert_eq!(t1probe::encode_to_slice(&[9], &mut out), 1);\n}\n",
    );
    write(
        root,
        "benches/speed.rs",
        "fn main() {\n    let mut out = [0u8; 2];\n    let _ = t1probe::encode_to_slice(&[9], &mut out);\n}\n",
    );
    write(
        root,
        "benches/broken.rs",
        "fn main() {\n    let _: u32 = \"not a u32\";\n}\n",
    );
    write(
        root,
        "examples/demo.rs",
        "fn main() {\n    let _ = t1probe::slice_it();\n}\n",
    );
    write(
        root,
        "examples/gated.rs",
        "fn main() {\n    let _ = t1probe::dyn_it(&1);\n}\n",
    );
}

fn summarize(targets: &[RustcDiscoveredTarget]) -> BTreeSet<(RustcTargetKind, String, String)> {
    targets
        .iter()
        .map(|t| {
            (
                t.kind,
                t.spec.target_name.clone().unwrap_or_default(),
                t.spec.build_config_label.clone(),
            )
        })
        .collect()
}

fn status_of<'a>(coverage: &'a [V2TargetCoverageEntry], build_config: &str) -> &'a str {
    let hits: Vec<_> = coverage
        .iter()
        .filter(|c| c.build_config_key == build_config)
        .collect();
    assert_eq!(hits.len(), 1, "{build_config}: {coverage:#?}");
    hits[0].status.as_str()
}

fn labels(specs: &[RustcBuildTargetSpec]) -> Vec<&str> {
    specs
        .iter()
        .map(|s| s.build_config_label.as_str())
        .collect()
}

#[test]
fn test_discover_every_target_kind_and_report_selection_coverage() {
    let tmp = TempDir::new().unwrap();
    write_probe_crate(tmp.path());
    let collector = RustcThirMirCollector::new(tmp.path(), tmp.path().join("target"));

    let all = collector.discover_all_workspace_targets(&[], &[]).unwrap();
    let s = |v: &str| v.to_string();
    let expected: BTreeSet<_> = [
        (RustcTargetKind::Lib, s(""), s("default:t1probe:lib")),
        (
            RustcTargetKind::LibTest,
            s(""),
            s("default:t1probe:lib-test"),
        ),
        (
            RustcTargetKind::Bin,
            s("t1probe"),
            s("default:t1probe:bin:t1probe"),
        ),
        (
            RustcTargetKind::Test,
            s("integration"),
            s("default:t1probe:test:integration"),
        ),
        (
            RustcTargetKind::Bench,
            s("speed"),
            s("default:t1probe:bench:speed"),
        ),
        (
            RustcTargetKind::Bench,
            s("broken"),
            s("default:t1probe:bench:broken"),
        ),
        (
            RustcTargetKind::Example,
            s("demo"),
            s("default:t1probe:example:demo"),
        ),
        (
            RustcTargetKind::Example,
            s("gated"),
            s("default:t1probe:example:gated"),
        ),
    ]
    .into_iter()
    .collect();
    assert_eq!(summarize(&all), expected, "REQ-RUST-254.1 A");
    assert_eq!(all.len(), expected.len(), "no duplicate targets");
    for t in &all {
        assert_eq!(t.spec.target_kind, t.kind.as_str());
        assert_eq!(t.spec.kind(), Some(t.kind));
        assert_eq!(t.is_lib_test, t.kind == RustcTargetKind::LibTest);
        assert_eq!(t.spec.is_lib_test(), t.is_lib_test);
    }
    let gated = all
        .iter()
        .find(|t| t.spec.target_name.as_deref() == Some("gated"))
        .unwrap();
    assert_eq!(gated.required_features, vec![s("extra")]);

    // Legacy discovery is unchanged: lib + bin only.
    let legacy = collector.discover_workspace_targets_detailed(&[]).unwrap();
    assert_eq!(
        labels(&legacy.targets),
        vec!["default:t1probe:lib", "default:t1probe:bin:t1probe"]
    );

    // Package filter: unknown package yields nothing, named package yields all.
    assert!(
        collector
            .discover_all_workspace_targets(&[], &[s("nope")])
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        collector
            .discover_all_workspace_targets(&[], &[s("t1probe")])
            .unwrap(),
        all
    );
    assert_eq!(collector.workspace_package_count().unwrap(), 1);

    // Default multi-package behavior: no tests, no benches, no examples.
    let (selected, coverage) = select_targets_for_index(&all, false, false, &[], false);
    assert_eq!(
        labels(&selected),
        vec!["default:t1probe:lib", "default:t1probe:bin:t1probe"]
    );
    assert_eq!(coverage.len(), all.len(), "every target is reported");
    assert_eq!(
        status_of(&coverage, "default:t1probe:lib"),
        TARGET_STATUS_INDEXED
    );
    for skipped in [
        "default:t1probe:lib-test",
        "default:t1probe:test:integration",
        "default:t1probe:bench:speed",
        "default:t1probe:example:demo",
        "default:t1probe:example:gated",
    ] {
        assert_eq!(
            status_of(&coverage, skipped),
            TARGET_STATUS_SKIPPED_NOT_REQUESTED,
            "{skipped}"
        );
    }

    // `--tests` and the single-package default select the same shards.
    let (with_tests, cov_tests) = select_targets_for_index(&all, true, false, &[], false);
    let (single_pkg, cov_single) = select_targets_for_index(&all, false, false, &[], true);
    assert_eq!(with_tests, single_pkg);
    assert_eq!(cov_tests, cov_single);
    assert_eq!(
        labels(&with_tests),
        vec![
            "default:t1probe:lib",
            "default:t1probe:lib-test",
            "default:t1probe:bin:t1probe",
            "default:t1probe:test:integration",
        ]
    );
    assert_eq!(
        status_of(&cov_tests, "default:t1probe:lib-test"),
        TARGET_STATUS_INDEXED
    );
    assert_eq!(
        status_of(&cov_tests, "default:t1probe:bench:speed"),
        TARGET_STATUS_SKIPPED_NOT_REQUESTED
    );

    // `--all-targets` adds benches and examples; the gated example is explicit.
    let (everything, cov_all) = select_targets_for_index(&all, false, true, &[], false);
    assert_eq!(everything.len(), all.len() - 1);
    assert_eq!(
        status_of(&cov_all, "default:t1probe:bench:speed"),
        TARGET_STATUS_INDEXED
    );
    assert_eq!(
        status_of(&cov_all, "default:t1probe:example:gated"),
        TARGET_STATUS_SKIPPED_REQUIRED_FEATURES
    );
    let gated_cov = cov_all.iter().find(|c| c.name == "gated").unwrap();
    assert_eq!(gated_cov.kind, "example");
    assert_eq!(gated_cov.package, "t1probe");
    assert_eq!(gated_cov.required_features, vec![s("extra")]);
    assert_eq!(
        gated_cov.error_summary.as_deref(),
        Some("requires features: extra")
    );

    // Enabling the feature satisfies `required-features`.
    let (with_feature, cov_feature) =
        select_targets_for_index(&all, false, true, &[s("extra")], false);
    assert_eq!(with_feature.len(), all.len());
    assert!(
        cov_feature
            .iter()
            .all(|c| c.status == TARGET_STATUS_INDEXED)
    );
    let featured = collector
        .discover_all_workspace_targets(&[s("extra")], &[])
        .unwrap();
    let (featured_sel, _) = select_targets_for_index(&featured, false, true, &[], false);
    assert!(
        labels(&featured_sel).contains(&"extra:t1probe:example:gated"),
        "{featured_sel:#?}"
    );

    // Coverage JSON round-trips and exposes the spec's `build_config` key.
    let mut failed_cov = cov_all.clone();
    assert!(mark_target_coverage_failed(
        &mut failed_cov,
        "default:t1probe:bench:broken",
        "mismatched types"
    ));
    assert!(!mark_target_coverage_failed(&mut failed_cov, "nope", "x"));
    assert_eq!(
        status_of(&failed_cov, "default:t1probe:bench:broken"),
        TARGET_STATUS_FAILED
    );
    assert_eq!(
        status_of(&failed_cov, "default:t1probe:lib"),
        TARGET_STATUS_INDEXED
    );
    let json = target_coverage_entries_to_json(&failed_cov);
    assert_eq!(target_coverage_entries_from_json(&json), failed_cov);
    let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
    let broken = parsed
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == "broken")
        .unwrap();
    assert_eq!(broken["build_config"], "default:t1probe:bench:broken");
    assert_eq!(broken["status"], "failed");
    assert_eq!(broken["error_summary"], "mismatched types");
    assert_eq!(broken["kind"], "bench");
    assert!(target_coverage_entries_from_json("not json").is_empty());
}

/// THIR owners look like `t1probe[93e2]::tests::unit_test_calls_encode#1`;
/// drop the crate disambiguator and the `#N` test-harness suffix.
fn plain_owner(owner: &str) -> String {
    let no_hash = match (owner.find('['), owner.find("]::")) {
        (Some(open), Some(close)) if open < close => &owner[close + 3..],
        _ => owner,
    };
    no_hash
        .rsplit_once('#')
        .filter(|(_, n)| n.chars().all(|c| c.is_ascii_digit()))
        .map_or(no_hash, |(head, _)| head)
        .to_string()
}

fn calls_to<'a>(
    rows: &'a [V2SemanticEdgeRecord],
    callee_fragment: &str,
) -> Vec<(&'a str, String, &'a str)> {
    let mut out: Vec<_> = rows
        .iter()
        .filter(|r| r.target.contains(callee_fragment))
        .map(|r| {
            (
                r.build_config.as_str(),
                plain_owner(&r.owner),
                r.span.relative_file_path.as_str(),
            )
        })
        .collect();
    out.sort_unstable();
    out
}

#[test]
fn test_index_test_and_bench_shards_live_without_breaking_lib_shard() {
    let tmp = TempDir::new().unwrap();
    write_probe_crate(tmp.path());
    let collector = RustcThirMirCollector::new(tmp.path(), tmp.path().join("target"));
    let all = collector.discover_all_workspace_targets(&[], &[]).unwrap();
    let (selected, mut coverage) = select_targets_for_index(&all, true, true, &[], false);

    // Index shard by shard, as the CLI does, so one failure stays local.
    let mut l1 = Vec::new();
    let mut l2 = Vec::new();
    for spec in &selected {
        let one = std::slice::from_ref(spec);
        match collector.collect_level1_thir_calls(one) {
            Ok(rows) => {
                assert!(
                    rows.iter()
                        .all(|r| r.build_config.as_str() == spec.build_config_label),
                    "rows stay in their own shard"
                );
                l1.extend(rows);
                l2.extend(collector.collect_level2_mir_lifecycle(one).unwrap());
            }
            Err(err) => {
                assert!(mark_target_coverage_failed(
                    &mut coverage,
                    &spec.build_config_label,
                    &err.to_string()
                ));
            }
        }
    }

    // Only the deliberately broken bench failed; every other shard indexed.
    let failed: Vec<_> = coverage
        .iter()
        .filter(|c| c.status == TARGET_STATUS_FAILED)
        .map(|c| c.build_config_key.as_str())
        .collect();
    assert_eq!(
        failed,
        vec!["default:t1probe:bench:broken"],
        "{coverage:#?}"
    );
    let broken = coverage.iter().find(|c| c.name == "broken").unwrap();
    assert!(
        broken
            .error_summary
            .as_deref()
            .is_some_and(|e| e.contains("mismatched types")),
        "{broken:#?}"
    );

    // REQ-RUST-254.1 B: `#[cfg(test)]`, integration-test and bench callers of
    // `encode_to_slice` are captured in their own shards.
    let encode_calls = calls_to(&l1, "encode_to_slice");
    assert_eq!(
        encode_calls,
        vec![
            (
                "default:t1probe:bench:speed",
                "main".to_string(),
                "benches/speed.rs"
            ),
            (
                "default:t1probe:lib-test",
                "tests::unit_test_calls_encode".to_string(),
                "src/lib.rs"
            ),
            (
                "default:t1probe:test:integration",
                "integration_calls_encode".to_string(),
                "tests/integration.rs"
            ),
        ]
    );

    // The plain lib shard is intact and does not contain the cfg(test) caller.
    let lib_owners: BTreeSet<String> = l1
        .iter()
        .filter(|r| r.build_config.as_str() == "default:t1probe:lib")
        .map(|r| plain_owner(&r.owner))
        .collect();
    assert!(lib_owners.contains("encode_to_slice"), "{lib_owners:?}");
    assert!(lib_owners.contains("nested"), "{lib_owners:?}");
    assert!(
        !lib_owners
            .iter()
            .any(|o| o.contains("unit_test_calls_encode")),
        "{lib_owners:?}"
    );
    // The lib-test shard still sees the library's own bodies.
    assert!(
        l1.iter()
            .any(|r| r.build_config.as_str() == "default:t1probe:lib-test"
                && plain_owner(&r.owner) == "nested")
    );
    // Example and bin shards were indexed too.
    for shard in [
        "default:t1probe:example:demo",
        "default:t1probe:bin:t1probe",
    ] {
        assert_eq!(
            calls_to(&l1, "slice_it")
                .iter()
                .filter(|(bc, _, _)| *bc == shard)
                .count(),
            1,
            "{shard}"
        );
    }

    // REQ-RUST-256.1 on live rustc output, lib shard.
    let lib_l2: Vec<_> = l2
        .iter()
        .filter(|r| r.build_config.as_str() == "default:t1probe:lib")
        .cloned()
        .collect();
    assert_eq!(
        unsize_rows(&lib_l2)
            .into_iter()
            .filter(|(owner, _, _)| matches!(*owner, "slice_it" | "dyn_it"))
            .collect::<Vec<_>>(),
        vec![
            ("slice_it", "slice_unsize", "&[u8]"),
            ("dyn_it", "vtable_unsize", "&dyn std::fmt::Debug"),
        ]
    );
    let guard = drop_row(
        &lib_l2,
        "take_guard",
        SemanticRelationKind::ImplicitDrop,
        "_1",
    );
    assert_eq!(guard.target, "std::sync::MutexGuard<'_, u32>");
    assert_eq!(guard.detail_label.as_deref(), Some("guard"));
    let significance: BTreeSet<(&str, &str)> = lib_l2
        .iter()
        .filter(|r| r.owner == "nested" && r.relation == SemanticRelationKind::ImplicitDrop)
        .map(|r| (r.target.as_str(), r.detail_label.as_deref().unwrap()))
        .collect();
    assert_eq!(
        significance,
        [
            ("std::fs::File", "resource"),
            ("std::sync::MutexGuard<'_, u32>", "guard"),
            ("std::vec::Vec<u8>", "plain"),
        ]
        .into_iter()
        .collect()
    );
    for row in &l2 {
        if matches!(
            row.relation,
            SemanticRelationKind::ImplicitDrop | SemanticRelationKind::UnwindCleanup
        ) {
            assert_ne!(row.target, "unknown", "{row:#?}");
            assert_ne!(row.target, "unresolved_local", "{row:#?}");
        }
    }
}

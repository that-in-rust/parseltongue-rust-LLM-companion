//! REQ-RUST-271.1: compare guard ownership and unsizing with real compiler MIR.
#![allow(clippy::unwrap_used)]

use parseltongue_core_row_types::{SemanticRelationKind as Kind, V2SemanticEdgeRecord};
use parseltongue_v2_rustc_adapter::parse_mir_lifecycle_facts;
use std::{collections::HashMap, process::Command, sync::OnceLock};

const SOURCE: &str = r#"
use std::sync::{Mutex, MutexGuard, RwLock};
pub fn probe(_: u8) {}
pub fn take(_: MutexGuard<'_, u8>) {}
pub fn arg(g: MutexGuard<'_, u8>) {
    probe(1);
    let moved = g;
    probe(2);
    take(moved);
    probe(3);
}
pub fn nested(m: &Mutex<u8>, r: &RwLock<u8>) {
    let a = m.lock().unwrap();
    let b = r.read().unwrap();
    probe(4);
    drop(b);
    probe(5);
    drop(a);
    probe(6);
}
pub fn branches(m: &Mutex<u8>, flag: bool) {
    if flag {
        let _guard = m.lock().unwrap();
        probe(7);
    } else {
        probe(8);
    }
    probe(9);
    let guard = m.lock().unwrap();
    if flag {
        drop(guard);
        probe(10);
    } else {
        probe(11);
    }
}
pub async fn suspended(m: &Mutex<u8>) {
    let g = m.lock().unwrap();
    probe(12);
    std::future::ready(()).await;
    probe(13);
    drop(g);
    probe(14);
}
pub struct DbDropGuard;
impl Drop for DbDropGuard { fn drop(&mut self) {} }
pub fn shutdown() {
    let _hook = std::hint::black_box(DbDropGuard);
    probe(15);
}
pub async fn captured(g: MutexGuard<'_, u8>) {
    probe(16);
    drop(g);
    std::future::ready(()).await;
    probe(17);
}
pub fn same_type(m: &Mutex<u8>, n: &Mutex<u8>) {
    let a = m.lock().unwrap();
    let b = n.lock().unwrap();
    drop(a);
    probe(18);
    drop(b);
    probe(19);
}
pub fn conditional_scope(m: &Mutex<u8>, flag: bool) {
    {
        let g = m.lock().unwrap();
        if flag { drop(g); }
    }
    probe(20);
}
pub fn immediate_drop(m: &Mutex<u8>) {
    let g = m.lock().unwrap();
    drop(g);
    probe(21);
}
pub fn immediate_transfer(m: &Mutex<u8>) {
    let g = m.lock().unwrap();
    take(g);
    probe(22);
}
pub fn reacquire(m: &Mutex<u8>, flag: bool) {
    drop(m.lock().unwrap());
    let wrapped = Some(m.lock().unwrap());
    probe(23);
    let moved = wrapped;
    probe(24);
    drop(moved);
    probe(25);
    let maybe = if flag { Some(m.lock().unwrap()) } else { None };
    probe(26);
    drop(maybe);
}
pub fn tuples(m: &Mutex<u8>, value: Result<(), ()>) -> Result<(), ()> {
    let _guard = m.lock().unwrap();
    value?;
    Ok(())
}
pub trait Task {}
impl Task for u8 {}
pub fn array<'a>(xs: &'a [&'static dyn Task; 2]) -> &'a [&'static dyn Task] { xs }
pub fn boxed() -> Box<dyn Task> { Box::new(1u8) }
pub fn bytes(xs: &[u8; 32]) -> &[u8] { xs }
"#;

fn rows() -> &'static [V2SemanticEdgeRecord] {
    static ROWS: OnceLock<Vec<V2SemanticEdgeRecord>> = OnceLock::new();
    ROWS.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("src")).unwrap();
        std::fs::write(dir.path().join("src/lib.rs"), SOURCE).unwrap();
        let output = Command::new("rustc")
            .current_dir(dir.path())
            .env("RUSTC_BOOTSTRAP", "1")
            .args([
                "--edition=2021",
                "--crate-type=lib",
                "-Zunpretty=mir",
                "-Zmir-include-spans=yes",
                "src/lib.rs",
            ])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        parse_mir_lifecycle_facts(
            &String::from_utf8(output.stdout).unwrap(),
            "default:probe:lib",
            &HashMap::new(),
        )
    })
}

fn check_probes(cases: &[(usize, &[&str])]) {
    for (id, expected) in cases {
        let line = SOURCE
            .lines()
            .position(|line| line.trim() == format!("probe({id});"))
            .unwrap()
            + 1;
        let guards: Vec<_> = rows()
            .iter()
            .filter(|row| {
                row.target == "probe"
                    && row.span.line_columns[0] as usize == line
                    && row.relation == Kind::LiveGuardAtCall
            })
            .flat_map(|row| &row.guard_types)
            .map(|ty| ty.split('<').next().unwrap().rsplit("::").next().unwrap())
            .collect();
        assert_eq!(guards, *expected, "probe({id})");
    }
}

#[test]
fn test_preserve_wrapped_guard_ownership() {
    check_probes(&[
        (23, &["MutexGuard"]),
        (24, &["MutexGuard"]),
        (25, &[]),
        (26, &["MutexGuard"]),
    ]);
    let released: Vec<_> = rows()
        .iter()
        .filter(|row| {
            row.owner == "reacquire"
                && row.target == "probe"
                && row.relation == Kind::NegativeGuardReleasedBeforeCall
        })
        .map(|row| {
            SOURCE
                .lines()
                .nth(row.span.line_columns[0] as usize - 1)
                .unwrap()
                .trim()
        })
        .collect();
    assert_eq!(released, ["probe(25);"]);
}

#[test]
fn test_track_moved_guard_argument() {
    check_probes(&[(1, &["MutexGuard"]), (2, &["MutexGuard"]), (3, &[])]);
}

#[test]
fn test_release_nested_guards_independently() {
    check_probes(&[
        (4, &["MutexGuard", "RwLockReadGuard"]),
        (5, &["MutexGuard"]),
        (6, &[]),
    ]);
    assert!(
        rows()
            .iter()
            .any(|row| row.target.ends_with("::read") && row.relation == Kind::LiveGuardAtCall)
    );
}

#[test]
fn test_isolate_sibling_branch_releases() {
    check_probes(&[
        (8, &[]),
        (9, &[]),
        (10, &[]),
        (11, &["MutexGuard"]),
        (7, &["MutexGuard"]),
    ]);
}

#[test]
fn test_track_projected_coroutine_guard() {
    check_probes(&[(12, &["MutexGuard"]), (13, &["MutexGuard"]), (14, &[])]);
    assert!(rows().iter().any(|row| row.owner.starts_with("suspended")
        && row.relation == Kind::UnwindCleanup
        && row.target.contains("MutexGuard")));
}

#[test]
fn test_exclude_shutdown_hook_guards() {
    check_probes(&[(15, &[])]);
    assert!(
        rows().iter().all(|row| !row.target.contains("DbDropGuard")
            || row.detail_label.as_deref() != Some("guard"))
    );
}

#[test]
fn test_consume_direct_guard_operands() {
    check_probes(&[(21, &[]), (22, &[])]);
    assert!(rows().iter().any(|row| row.owner == "immediate_drop"
        && row.target == "probe"
        && row.relation == Kind::NegativeGuardReleasedBeforeCall));
}

#[test]
fn test_release_before_async_resume() {
    check_probes(&[(16, &["MutexGuard"]), (17, &[])]);
}

#[test]
fn test_keep_same_type_sibling() {
    check_probes(&[(18, &["MutexGuard"]), (19, &[])]);
}

#[test]
fn test_follow_conditional_drop_flag() {
    check_probes(&[(20, &[])]);
}

#[test]
fn test_preserve_tuple_callee_identity() {
    for suffix in ["::branch", "::from_residual"] {
        assert!(rows().iter().any(|row| row.owner == "tuples"
            && row.relation == Kind::LiveGuardAtCall
            && row.target.ends_with(suffix)));
    }
}

#[test]
fn test_distinguish_slice_dyn_elements() {
    for (owner, kind) in [
        ("array", Kind::SliceUnsize),
        ("bytes", Kind::SliceUnsize),
        ("boxed", Kind::VtableUnsize),
    ] {
        let coercions: Vec<_> = rows().iter().filter(|row| row.owner == owner).collect();
        assert!(
            !coercions.is_empty() && coercions.iter().all(|row| row.relation == kind),
            "{coercions:?}"
        );
    }
}

#![allow(clippy::unwrap_used, clippy::expect_used)]
//! REQ-RUST-267/268: exercise real rustc output through the public CLI.
use serde_json::Value;
use std::{fs, path::Path, process::Command};

const SOURCE: &str = r#"#![allow(dead_code)]
pub fn paths(o: Option<i32>, r: Result<i32,i32>, s: &[i32], i: usize) {
    o.unwrap();
    o.expect("missing");
    r.unwrap();
    r.expect("missing");
    r.unwrap_err();
    r.expect_err("failed");
    let _x = s[i];
}
pub fn abort() { std::process::abort() }
pub fn loud() {
    panic!("oops");
}
pub fn formatted(x: i32) {
    panic!("oops {x}");
}
struct Custom;
impl Custom {
    fn unwrap(self) {}
    fn expect(self) {}
}
pub fn safe(o: Option<i32>, r: Result<i32, i32>) {
    Custom.unwrap();
    Custom.expect();
    o.unwrap_or(0);
    r.unwrap_or_default();
}
pub trait Read {
    fn read() -> Option<i32>;
    fn other() -> Option<i32>;
}
impl Read for Vec<u8> {
    fn read() -> Option<i32> { Some(Some(1)?) }
    fn other() -> Option<i32> { Some(Some(2)?) }
}
impl Read for u8 {
    fn read() -> Option<i32> { Some(3) }
    fn other() -> Option<i32> { Some(Some(4)?) }
}
pub fn wrapper() -> Option<i32> { <Vec<u8> as Read>::read() }
pub fn safe_wrapper() -> Option<i32> { u8::read() }
pub fn generic<T: Read>() -> Option<i32> { T::read() }
pub mod inner {
    pub fn fallible() -> Option<i32> { Some(Some(1)?) }
}
pub mod sibling {
    pub fn fallible() -> Option<i32> { Some(Some(2)?) }
}
pub fn indirect() -> Option<i32> { inner::fallible() }
pub fn more(o: Option<u8>, r: Result<u8, ()>, a: [u8; 2], i: usize) {
    Option::unwrap(o);
    Option::expect(o, "x");
    Result::unwrap(r);
    Result::expect(r, "x");
    Result::unwrap_err(r);
    Result::expect_err(r, "x");
    let _ = a[i];
    let _ = a[i + 1];
    Some(i).unwrap();
    Some(i).expect("ok");
    Ok::<_, ()>(i).unwrap();
    Ok::<_, ()>(i).expect("ok");
    Err::<(), _>(i).unwrap_err();
    Err::<(), _>(i).expect_err("ok");
}
pub fn empty() {
    panic!();
}
pub fn diverge() -> ! { panic!("fail") }
pub mod custom {
    pub struct Option<T>(T);
    impl<T> Option<T> { pub fn unwrap(&self) {} }
    pub fn shadow(o: Option<i32>) { o.unwrap(); }
}
pub mod unique {
    pub fn only(o: Option<i32>) -> Option<i32> { Some(o?) }
}
pub fn twice() -> Option<i32> {
    let a = <Vec<u8> as Read>::read();
    a.or(<Vec<u8> as Read>::read())
}
#[cfg(test)]
pub fn pair(o: Option<i32>) -> i32 { o.unwrap() + o.unwrap() }
#[test]
fn test_body() { Some(1).unwrap(); }
#[test]
fn test_delegate() { abort(); }
pub mod wire {
    pub struct Connection;
    impl Connection {
        pub async fn read_frame(o: Option<i32>) -> Option<i32> {
            let n = o?;
            Some(Some(n)?)
        }
    }
}
pub mod other {
    pub struct Connection;
    impl Connection {
        pub async fn read_frame(o: Option<i32>) -> Option<i32> {
            Some(o?)
        }
    }
}
pub trait Decode { fn decode(&self) -> Option<i32>; }
impl Decode for u32 {
    fn decode(&self) -> Option<i32> { Some(Some(6)?) }
}
pub fn thin_dyn(d: &dyn Decode) -> Option<i32> { d.decode() }
pub fn own_then_delegate(_owned: String) -> Option<i32> { inner::fallible() }
pub trait Parse { fn parse() -> Option<i32>; }
impl Parse for u16 {
    fn parse() -> Option<i32> { (|| Some(Some(7)?))() }
}
pub fn via_closure() -> Option<i32> { u16::parse() }
"#;

fn query(ws: &Path, args: &[&str]) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_parseltongue"))
        .current_dir(ws)
        .args(args)
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

fn fixture(include_tests: bool) -> tempfile::TempDir {
    let ws = tempfile::tempdir().unwrap();
    fs::create_dir(ws.path().join("src")).unwrap();
    fs::write(
        ws.path().join("Cargo.toml"),
        "[package]\nname='probe'\nversion='0.1.0'\nedition='2021'\n",
    )
    .unwrap();
    fs::write(ws.path().join("src/lib.rs"), SOURCE).unwrap();
    let index = if include_tests {
        query(ws.path(), &["index_workspace_code_graph", "."])
    } else {
        query(
            ws.path(),
            &["index_workspace_code_graph", ".", "--no-tests"],
        )
    };
    assert_eq!(
        index["targets_succeeded"],
        if include_tests { 2 } else { 1 },
        "{index}"
    );
    ws
}

#[test]
fn panic_sites_match_sql() {
    let ws = fixture(false);
    let ws = ws.path();
    let mut expected = vec![3, 4, 5, 6, 7, 8, 9, 11, 13, 16];
    expected.extend(52..=65);
    expected.extend([68, 70]);
    let output = query(
        ws,
        &[
            "check_function_mir_hazards",
            "src/lib.rs",
            "--kind",
            "panic",
            "--full",
        ],
    );
    let lines = |rows: &Value| {
        rows.as_array()
            .unwrap()
            .iter()
            .map(|r| r["line_start"].as_u64().unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        lines(&output["mir_hazards"]["panic_abort"]),
        expected,
        "{output}"
    );
    assert_eq!(output["totals"]["rows"], expected.len());
    let capped = query(
        ws,
        &[
            "check_function_mir_hazards",
            "src/lib.rs",
            "--kind",
            "panic",
            "--limit",
            "2",
            "--full",
        ],
    );
    assert_eq!(capped["returned"], 2);
    let stored = query(
        ws,
        &[
            "run_readonly_sql_query",
            "SELECT line_start FROM v2_mir_control_flow WHERE relation='panic_abort' AND file_path='src/lib.rs' ORDER BY line_start",
        ],
    );
    assert_eq!(lines(&stored["rows"]), expected);
    let inspect = query(
        ws,
        &[
            "inspect_symbol_full_context",
            "probe::paths",
            "--sections",
            "hazards",
            "--full",
            "--limit",
            "10",
        ],
    );
    assert_eq!(lines(&inspect["mir_hazards"]["panic_abort"]), expected[..7]);
    assert_eq!(
        query(
            ws,
            &["check_function_mir_hazards", "safe", "--kind", "panic"]
        )["total"],
        0
    );
}

#[test]
fn test_delegate_nested_closure_hazards() {
    let ws = fixture(true);
    for symbol in ["via_closure", "probe::via_closure", "Parse::parse"] {
        let result = query(
            ws.path(),
            &[
                "check_function_mir_hazards",
                symbol,
                "--kind",
                "try",
                "--full",
            ],
        );
        assert_eq!(result["totals"]["rows"], 2, "{result}");
    }
}

#[test]
fn test_disclose_dynamic_method_candidates() {
    let ws = fixture(false);
    let output = query(
        ws.path(),
        &["check_function_mir_hazards", "thin_dyn", "--kind", "try"],
    );
    assert_eq!(output["delegation_ambiguous"], true, "{output}");
    assert_eq!(output["total"], 1, "{output}");
}

#[test]
fn test_follow_wrapper_plain_drops() {
    let ws = fixture(false);
    let output = query(
        ws.path(),
        &[
            "check_function_mir_hazards",
            "own_then_delegate",
            "--kind",
            "try",
        ],
    );
    assert_eq!(output["total"], 1, "{output}");
    assert_eq!(output["mir_hazards"]["implicit_try"][0]["line_start"], 45);
    let drops = query(
        ws.path(),
        &[
            "check_function_mir_hazards",
            "own_then_delegate",
            "--kind",
            "drop",
            "--full",
        ],
    );
    assert_eq!(drops["hazard_scope"], "direct", "{drops}");
}

#[test]
fn delegation_selects_receiver_method() {
    let ws = fixture(false);
    let ws = ws.path();
    for symbol in ["wrapper", "probe::wrapper", "twice"] {
        let output = query(ws, &["check_function_mir_hazards", symbol, "--full"]);
        assert_eq!(output["hazard_scope"], "delegated_1hop", "{output}");
        assert_eq!(output["totals"]["rows"], 1, "{output}");
        assert_eq!(output["mir_hazards"]["implicit_try"][0]["line_start"], 34);
    }
    let safe = query(ws, &["check_function_mir_hazards", "safe_wrapper"]);
    assert_eq!(safe["total"], 0, "{safe}");
    let generic = query(
        ws,
        &[
            "inspect_symbol_full_context",
            "generic",
            "--sections",
            "hazards",
        ],
    );
    assert_eq!(
        generic["mir_hazards"]["delegation_ambiguous"], true,
        "{generic}"
    );
    assert_eq!(
        generic["mir_hazards"]["implicit_try"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    for symbol in ["indirect", "probe::inner::fallible", "inner::fallible"] {
        let output = query(ws, &["check_function_mir_hazards", symbol, "--full"]);
        assert_eq!(output["totals"]["rows"], 1, "{output}");
        assert_eq!(output["mir_hazards"]["implicit_try"][0]["line_start"], 45);
    }
    let qualified = query(ws, &["check_function_mir_hazards", "probe::unique::only"]);
    assert_eq!(qualified["totals"]["rows"], 1, "{qualified}");
    assert_eq!(
        query(ws, &["check_function_mir_hazards", "probe::sibling::only"])["total"],
        0
    );
}

#[test]
fn distinct_columns_and_builds_survive_deduplication() {
    let ws = fixture(true);
    let ws = ws.path();
    let stored = query(
        ws,
        &[
            "run_readonly_sql_query",
            "SELECT build_config FROM v2_mir_control_flow WHERE relation='implicit_try' AND line_start=34",
        ],
    );
    assert_eq!(stored["row_count"], 2);
    assert_eq!(
        query(ws, &["check_function_mir_hazards", "twice", "--full"])["totals"]["rows"],
        stored["row_count"]
    );
    assert_eq!(
        query(ws, &["check_function_mir_hazards", "twice"])["totals"]["rows"],
        1
    );
    let pair = query(
        ws,
        &["check_function_mir_hazards", "pair", "--kind", "panic"],
    );
    let sites = pair["mir_hazards"]["panic_abort"].as_array().unwrap();
    assert_eq!(sites.len(), 2, "{pair}");
    assert_ne!(sites[0]["col_start"], sites[1]["col_start"]);
}

#[test]
fn workspace_panics_survive_dependency_collisions() {
    let ws = fixture(false);
    let inspect = query(
        ws.path(),
        &[
            "inspect_symbol_full_context",
            "abort",
            "--sections",
            "hazards",
        ],
    );
    assert_eq!(inspect["dependency_collisions"], 1, "{inspect}");
    assert_eq!(
        inspect["mir_hazards"]["panic_abort"][0]["line_start"], 11,
        "{inspect}"
    );
    for name in ["abort", "probe::abort"] {
        let result = query(
            ws.path(),
            &[
                "check_function_mir_hazards",
                name,
                "--kind",
                "panic",
                "--file",
                "src/lib.rs",
            ],
        );
        assert_eq!(result["total"], 1, "{result}");
    }
}

#[test]
fn qualified_impl_hazards_respect_namespace() {
    let ws = fixture(false);
    for name in ["Read::read", "probe::Read::read"] {
        let result = query(
            ws.path(),
            &["check_function_mir_hazards", name, "--kind", "try"],
        );
        assert_eq!(result["total"], 1, "{result}");
    }
    for name in [
        "wrong::Read::read",
        "probe::other::Read::read",
        "wrong::Read",
    ] {
        let result = query(ws.path(), &["check_function_mir_hazards", name, "--full"]);
        assert_eq!(result["totals"]["rows"], 0, "{result}");
    }
}

#[test]
fn test_body_owns_panics() {
    let ws = fixture(true);
    for name in ["test_body", "test_body#1", "probe::test_body#1"] {
        let result = query(
            ws.path(),
            &["check_function_mir_hazards", name, "--kind", "panic"],
        );
        assert_eq!(result["hazard_scope"], "direct", "{result}");
        assert_eq!(result["total"], 1, "{result}");
    }
    for name in ["wrong::test_body#1", "test_body#2", "probe::abort#1"] {
        assert_eq!(
            query(ws.path(), &["check_function_mir_hazards", name])["total"],
            0,
            "{name}"
        );
    }
    for name in ["test_delegate", "probe::test_delegate#1"] {
        let result = query(
            ws.path(),
            &["check_function_mir_hazards", name, "--kind", "panic"],
        );
        assert_eq!(result["hazard_scope"], "delegated_1hop", "{result}");
        assert_eq!(result["mir_hazards"]["panic_abort"][0]["line_start"], 11);
    }
}

#[test]
fn qualified_async_methods_retain_tries() {
    let ws = fixture(false);
    for (name, count) in [
        ("read_frame", 3),
        ("Connection::read_frame", 3),
        ("probe::wire::Connection::read_frame", 2),
        ("other::Connection::read_frame", 1),
        ("wrong::Connection::read_frame", 0),
    ] {
        let result = query(
            ws.path(),
            &["check_function_mir_hazards", name, "--kind", "try"],
        );
        assert_eq!(result["total"], count, "{result}");
    }
}

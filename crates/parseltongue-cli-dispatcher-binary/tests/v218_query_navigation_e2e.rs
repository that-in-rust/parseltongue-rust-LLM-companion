//! Real workspace, deterministic CBM 0.12.1 wire responses (REQ-RUST-284..288).
#![allow(clippy::unwrap_used)]

use serde_json::Value;
use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};

fn workspace() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(
        root.join("Cargo.toml"),
        "[package]\nname='demo'\nversion='0.1.0'\nedition='2021'\n",
    )
    .unwrap();
    fs::write(root.join("src/lib.rs"), "pub struct Store;\nimpl Store {\n    pub fn wake() { assert!(true); }\n}\npub fn caller() { Store::wake(); }\n").unwrap();
    fs::write(root.join("cbm"), r#"#!/bin/sh
case "$2" in
index_repository) echo '{"project":"demo","nodes":10,"edges":4,"status":"indexed"}' ;;
search_graph)
    case "$*" in *"--name-pattern wake"*) ;; *) exit 1 ;; esac
    case "$*" in
    *"--format json"*) echo '{"total":1,"returned":1,"groups":[{"file":"src/lib.rs","rows":[["wake","Method"]]}]}' ;;
    *) echo 'results: 1' ;;
    esac ;;
search_code)
    case "$*" in *"demo"*) ;; *) exit 1 ;; esac
    case "$*" in
    *absent*) echo '{"cols":[],"rows":[],"total_results":0,"total_grep_matches":0}' ;;
    *wrongline*) echo '{"cols":["qn","label","file","lines","matches"],"rows":[["demo.src.lib.Store.wake","Method","src/lib.rs","5-5",[5]]],"total_results":1}' ;;
    *rawonly*) echo '{"cols":[],"rows":[],"total_results":0,"raw_matches":{"cols":["file","line","content"],"rows":[["notes.txt",1,"rawonly"]]},"raw_match_count":1}' ;;
    *many*) echo '{"cols":["qn","label","file","lines","matches"],"rows":[["demo.src.lib.Store.wake","Method","src/lib.rs","3-3",[3]]],"total_results":2,"total_grep_matches":2,"truncated":true}' ;;
    *) echo '{"cols":["qn","label","file","lines","matches"],"rows":[["demo.src.lib.Store.wake","Method","src/lib.rs","3-3",[3]]],"total_results":1,"total_grep_matches":1,"truncated":false}' ;;
    esac ;;
get_code_snippet)
    case "$*" in *"demo.src.lib.Store.wake"*) echo '{"qualified_name":"demo.src.lib.Store.wake","source":"pub fn wake() { assert!(true); }"}' ;; *) exit 1 ;; esac ;;
*) exit 1 ;;
esac
"#).unwrap();
    fs::set_permissions(root.join("cbm"), fs::Permissions::from_mode(0o755)).unwrap();
    run(root, &["index_workspace_code_graph", "--no-tests"], 0);
    tmp
}

fn command(root: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_parseltongue"));
    cmd.current_dir(root)
        .env("PARSELTongue_CBM_BIN", root.join("cbm"))
        .env("PARSELTONGUE_SESSION", "review")
        .env_remove("PARSELTONGUE_LOG");
    cmd
}

fn run(root: &Path, args: &[&str], code: i32) -> Value {
    let out = command(root).args(args).output().unwrap();
    assert_eq!(
        out.status.code(),
        Some(code),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn first_follow_up_args(response: &Value) -> Vec<&str> {
    response["next_questions"][0]["argv"]
        .as_array()
        .unwrap()
        .iter()
        .map(|arg| arg.as_str().unwrap())
        .collect()
}

#[test]
fn test_reject_unrelated_method_references() {
    let tmp = workspace();
    let root = tmp.path();
    let valid = run(root, &["list_symbol_reference_sites", "Store::wake"], 0);
    assert!(valid["total"].as_u64().unwrap() > 0);
    for verb in [
        "list_symbol_reference_sites",
        "list_symbol_incoming_callers",
        "check_function_mir_hazards",
    ] {
        let miss = run(root, &[verb, "Imaginary::wake"], 0);
        assert_eq!(miss["total"], 0, "{miss}");
        assert_eq!(miss["empty_reason"], "symbol_not_found", "{miss}");
        if verb == "list_symbol_incoming_callers" {
            assert_eq!(miss["unresolved_reference_total"], 0);
        }
    }
}

#[test]
fn test_explain_missing_strict_snapshot() {
    let tmp = tempfile::tempdir().unwrap();
    for verb in [
        "list_symbol_incoming_callers",
        "inspect_symbol_full_context",
        "search_workspace_source_text",
        "show_symbol_source_snippet",
    ] {
        let result = run(tmp.path(), &[verb, "wake", "--strict"], 3);
        assert_eq!(result["freshness"], "unavailable");
        assert_eq!(result["empty_reason"], "snapshot_not_found");
        assert_eq!(
            result["next_questions"][0]["argv"][0],
            "index_workspace_code_graph"
        );
    }
}

#[test]
fn test_strict_build_status_checks() {
    let tmp = workspace();
    let root = tmp.path();
    let args = ["index_workspace_code_graph", "--no-tests", "--strict"];
    assert_eq!(run(root, &args, 0)["freshness"], "current");
    fs::write(root.join("src/lib.rs"), "pub fn broken() -> u8 { false }\n").unwrap();
    assert_eq!(run(root, &args, 1)["freshness"], "stale");
    let stale = run(
        root,
        &[
            "search_workspace_source_text",
            "wake",
            "--callers",
            "--strict",
        ],
        1,
    );
    assert_eq!(stale["caller_status"], "requires_current_build");
    assert!(stale.get("callers").is_none());
    assert_eq!(
        run(
            root,
            &["list_symbol_incoming_callers", "Store::wake", "--strict"],
            1
        )["freshness"],
        "stale"
    );
    assert_eq!(
        run(
            root,
            &["rebuild_workspace_code_graph", "--no-tests", "--strict"],
            1
        )["rustc_status"],
        "failed"
    );
}

#[test]
fn test_follow_empty_search_suggestion() {
    let tmp = workspace();
    let miss = run(
        tmp.path(),
        &["search_workspace_source_text", "wake_absent"],
        0,
    );
    assert_eq!(miss["empty_reason"], "no_text_matches");
    let graph = run(tmp.path(), &first_follow_up_args(&miss), 0);
    assert_eq!(graph["groups"][0]["rows"][0][0], "wake");
}

#[test]
fn test_search_then_inspect_callers() {
    let tmp = workspace();
    let root = tmp.path();
    let hit = run(
        root,
        &["search_workspace_source_text", "assert!(true)", "--callers"],
        0,
    );
    assert_eq!(hit["callers"]["total"], 1, "{hit}");
    assert_eq!(
        hit["matches"][0]["qualified_name"],
        "demo.src.lib.Store.wake"
    );
    let args = first_follow_up_args(&hit);
    assert_eq!(args[0], "show_symbol_source_snippet");
    assert!(
        run(root, &args, 0)["source"]
            .as_str()
            .unwrap()
            .contains("assert!(true)")
    );
    let ambiguous = run(
        root,
        &["search_workspace_source_text", "many", "--callers"],
        0,
    );
    assert_eq!(ambiguous["caller_status"], "ambiguous");
    assert!(ambiguous.get("callers").is_none());
    let empty = run(root, &["search_workspace_source_text", "absent"], 0);
    assert_eq!(empty["empty_reason"], "no_text_matches");
    assert!(empty["next_questions"][0]["argv"].is_array());
    let raw = run(
        root,
        &[
            "search_workspace_source_text",
            "rawonly",
            "--callers",
            "--no-hints",
        ],
        0,
    );
    assert_eq!(raw["raw_matches"][0]["content"], "rawonly");
    assert_eq!(raw["caller_status"], "no_callable_symbol");
    assert!(raw.get("next_questions").is_none());
    let wrong = run(
        root,
        &["search_workspace_source_text", "wrongline", "--callers"],
        0,
    );
    assert_eq!(wrong["caller_status"], "unresolved_definition");
    assert!(wrong.get("callers").is_none());
}

#[test]
fn test_log_concurrent_query_history() {
    let tmp = workspace();
    let root = tmp.path();
    let mut children: Vec<_> = (0..4)
        .map(|_| {
            command(root)
                .args(["list_symbol_incoming_callers", "Store::wake"])
                .stdout(std::process::Stdio::null())
                .spawn()
                .unwrap()
        })
        .collect();
    for child in &mut children {
        assert!(child.wait().unwrap().success());
    }
    let args = ["show_session_query_history", "--session", "review"];
    let history = run(root, &args, 0);
    let queries: Vec<_> = history["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["command"] == "list_symbol_incoming_callers")
        .collect();
    assert_eq!(queries.len(), 4);
    for row in queries {
        assert_eq!(row["args"][0], "Store::wake");
        assert_eq!(row["result_count"], 1);
        assert_eq!(row["freshness"], "current");
        assert_eq!(row["exit_code"], 0);
    }
    let logs = root.join(".parseltongue/logs");
    for file in fs::read_dir(&logs).unwrap() {
        let name = file.unwrap().file_name().into_string().unwrap();
        let stamp = name
            .strip_prefix("parseltongue-log")
            .unwrap()
            .strip_suffix(".log")
            .unwrap();
        assert_eq!(stamp.len(), 12);
        assert!(stamp.bytes().all(|b| b.is_ascii_digit()));
    }
    assert!(
        command(root)
            .args(["find_symbol_exact_definition", "wake"])
            .env("PARSELTONGUE_LOG", "0")
            .output()
            .unwrap()
            .status
            .success()
    );
    assert_eq!(run(root, &args, 0)["events"], history["events"]);
    run(
        root,
        &["search_workspace_source_text", "password=example"],
        0,
    );
    let latest = run(
        root,
        &[
            "show_session_query_history",
            "--session",
            "review",
            "--limit",
            "1",
        ],
        0,
    );
    assert_eq!(latest["returned"], 1);
    assert_eq!(latest["events"][0]["args"][0], "[redacted]");
    assert_eq!(latest["total"], history["total"].as_u64().unwrap() + 1);
    run(
        root,
        &[
            "search_workspace_source_text",
            r#"{"access_token": "example"}"#,
        ],
        0,
    );
    let updated = run(root, &args, 0);
    assert!(!updated.to_string().contains("example"));
    assert_eq!(
        run(
            root,
            &["show_session_query_history", "--session", "other"],
            0
        )["total"],
        0
    );
    fs::remove_dir_all(&logs).unwrap();
    fs::write(logs, "read only").unwrap();
    assert_eq!(
        run(root, &["list_symbol_incoming_callers", "Store::wake"], 0)["total"],
        1
    );
}

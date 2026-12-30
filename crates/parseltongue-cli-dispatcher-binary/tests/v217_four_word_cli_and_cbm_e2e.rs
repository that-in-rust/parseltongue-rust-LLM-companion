//! REQ-RUST-281.1 & REQ-RUST-282.1: pure four-word CLI commands, fixed CBM bridge,
//! auto-injected --project, and end-to-end surfaced MIR guard releases.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::Value;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

const FOUR_WORD_COMMANDS: [&str; 23] = [
    "index_workspace_code_graph",
    "rebuild_workspace_code_graph",
    "manage_workspace_index_config",
    "show_workspace_architecture_map",
    "search_workspace_code_graph",
    "search_workspace_source_text",
    "show_symbol_source_snippet",
    "show_session_query_history",
    "trace_workspace_call_path",
    "run_codebase_memory_tool",
    "find_symbol_exact_definition",
    "list_symbol_incoming_callers",
    "list_symbol_outgoing_callees",
    "list_trait_type_implementations",
    "list_symbol_reference_sites",
    "list_file_symbol_outline",
    "check_feature_cfg_gates",
    "list_workspace_compiler_diagnostics",
    "check_function_mir_hazards",
    "inspect_symbol_full_context",
    "run_readonly_sql_query",
    "show_duckdb_graph_schema",
    "show_agent_operating_guide",
];

const REMOVED_SHORT_COMMANDS: [&str; 18] = [
    "index", "reindex", "config", "def", "lookup", "callers", "callees", "impls", "hazards", "cfg",
    "diag", "refs", "outline", "inspect", "sql", "schema", "cbm", "sop",
];

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_parseltongue")
}

fn write_fake_cbm_script(dir: &Path) -> std::path::PathBuf {
    let script = dir.join("fake-cbm.sh");
    fs::write(
        &script,
        r#"#!/bin/sh
if [ "$1" = "cli" ] && [ "$2" = "index_repository" ]; then
  echo '{"project":"custom-cbm-proj-v217","nodes":12,"edges":20,"status":"indexed"}'
  exit 0
fi
printf '{"argv":"%s"}
' "$*"
"#,
    )
    .unwrap();
    let mut perms = fs::metadata(&script).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&script, perms).unwrap();
    script
}

fn write_demo_crate(dir: &Path) {
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(
        dir.join("Cargo.toml"),
        r#"[package]
name = "v217demo"
version = "0.1.0"
edition = "2021"
"#,
    )
    .unwrap();
    fs::write(
        dir.join("src/lib.rs"),
        r#"use std::sync::Mutex;

pub fn wake_worker() {}

pub struct Store {
    inner: Mutex<Vec<u32>>,
}

impl Store {
    pub fn push_and_wake(&self, value: u32) {
        let mut guard = self.inner.lock().unwrap();
        guard.push(value);
        drop(guard);
        wake_worker();
    }
}
"#,
    )
    .unwrap();
}

#[test]
fn req_rust_282_1_version_help_and_rejected_legacy_commands() {
    let ver = Command::new(bin()).arg("--version").output().unwrap();
    assert!(ver.status.success());
    let ver_str = String::from_utf8_lossy(&ver.stdout);
    assert!(
        ver_str.contains(env!("CARGO_PKG_VERSION")),
        "expected the workspace version, got: {ver_str}"
    );

    let help = Command::new(bin()).arg("--help").output().unwrap();
    assert!(help.status.success());
    let help_str = String::from_utf8_lossy(&help.stdout);
    for cmd in FOUR_WORD_COMMANDS {
        assert_eq!(
            cmd.split('_').count(),
            4,
            "command {cmd} must have exactly 4 words"
        );
        assert!(
            help_str.contains(cmd),
            "--help must list four-word command {cmd}"
        );
    }

    for legacy in REMOVED_SHORT_COMMANDS {
        let out = Command::new(bin()).arg(legacy).output().unwrap();
        assert_eq!(
            out.status.code(),
            Some(2),
            "legacy short command `{legacy}` must be rejected with exit code 2"
        );
    }
}

#[test]
fn req_rust_281_1_cbm_bridge_and_end_to_end_four_word_flow() {
    let tmp = tempfile::tempdir().unwrap();
    let ws = tmp.path().join("ws");
    let fake_cbm = write_fake_cbm_script(tmp.path());
    write_demo_crate(&ws);

    let idx = Command::new(bin())
        .args(["index_workspace_code_graph", "--no-tests"])
        .arg(&ws)
        .env("PARSELTongue_CBM_BIN", &fake_cbm)
        .output()
        .unwrap();
    assert!(
        idx.status.success(),
        "index_workspace_code_graph failed: {}",
        String::from_utf8_lossy(&idx.stderr)
    );
    let idx_json: Value = serde_json::from_slice(&idx.stdout).unwrap();
    assert_eq!(idx_json["cbm_indexed"], true);
    assert_eq!(idx_json["cbm_project_name"], "custom-cbm-proj-v217");

    // First-class CBM wide-map commands auto-inject the persisted CBM project name
    let arch = Command::new(bin())
        .arg("show_workspace_architecture_map")
        .arg(&ws)
        .env("PARSELTongue_CBM_BIN", &fake_cbm)
        .output()
        .unwrap();
    assert!(arch.status.success());
    let arch_out = String::from_utf8_lossy(&arch.stdout);
    assert!(
        arch_out.contains("get_architecture")
            && arch_out.contains("--project custom-cbm-proj-v217"),
        "expected auto-injected --project in show_workspace_architecture_map, got: {arch_out}"
    );

    let search = Command::new(bin())
        .args(["search_workspace_code_graph", "push_and_wake"])
        .arg(&ws)
        .env("PARSELTongue_CBM_BIN", &fake_cbm)
        .output()
        .unwrap();
    assert!(search.status.success());
    let search_out = String::from_utf8_lossy(&search.stdout);
    assert!(
        search_out.contains("search_graph")
            && search_out.contains("--project custom-cbm-proj-v217")
            && search_out.contains("--name-pattern push_and_wake"),
        "unexpected search_workspace_code_graph output: {search_out}"
    );

    let trace = Command::new(bin())
        .args(["trace_workspace_call_path", "push_and_wake"])
        .arg(&ws)
        .env("PARSELTongue_CBM_BIN", &fake_cbm)
        .output()
        .unwrap();
    assert!(trace.status.success());
    let trace_out = String::from_utf8_lossy(&trace.stdout);
    assert!(
        trace_out.contains("trace_path")
            && trace_out.contains("--project custom-cbm-proj-v217")
            && trace_out.contains("--function-name push_and_wake"),
        "unexpected trace_workspace_call_path output: {trace_out}"
    );

    let passthrough = Command::new(bin())
        .args(["run_codebase_memory_tool", "get_architecture"])
        .current_dir(&ws)
        .env("PARSELTongue_CBM_BIN", &fake_cbm)
        .output()
        .unwrap();
    assert!(passthrough.status.success());
    let pt_out = String::from_utf8_lossy(&passthrough.stdout);
    assert!(
        pt_out.contains("--project custom-cbm-proj-v217"),
        "expected auto-injected --project in run_codebase_memory_tool, got: {pt_out}"
    );

    // End-to-end MIR guard release + readable hazard_summary
    let haz = Command::new(bin())
        .args([
            "check_function_mir_hazards",
            "Store::push_and_wake",
            "--no-hints",
        ])
        .arg(&ws)
        .output()
        .unwrap();
    assert!(haz.status.success());
    let haz_json: Value = serde_json::from_slice(&haz.stdout).unwrap();
    let released = haz_json["mir_hazards"]["lock_guards_released"]
        .as_array()
        .expect("lock_guards_released bucket");
    assert!(
        released.iter().any(|r| {
            r["target"]
                .as_str()
                .is_some_and(|t| t.contains("wake_worker"))
        }),
        "expected wake_worker in lock_guards_released, got: {haz_json}"
    );
    let summary = haz_json["hazard_summary"]
        .as_array()
        .expect("hazard_summary");
    assert!(
        summary
            .iter()
            .filter_map(Value::as_str)
            .any(|s| s.contains("released") && s.contains("wake_worker")),
        "expected readable release summary, got: {summary:?}"
    );
}

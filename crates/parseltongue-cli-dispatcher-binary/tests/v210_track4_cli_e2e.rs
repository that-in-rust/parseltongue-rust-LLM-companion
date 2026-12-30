//! v2.1.0 Track 4 CLI E2E (`REQ-RUST-253.1`): focused query verbs, bounded `inspect` flags,
//! `sql --limit/--format`, `schema --json`, the quiet hints policy, and
//! `index --tests/--no-tests/--all-targets` target-selection flags.

#![forbid(unsafe_code)]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;

use serde_json::Value;
use tempfile::TempDir;

const FOCUSED_VERBS: [&str; 9] = [
    "find_symbol_exact_definition",
    "list_symbol_incoming_callers",
    "list_symbol_outgoing_callees",
    "list_trait_type_implementations",
    "check_function_mir_hazards",
    "check_feature_cfg_gates",
    "list_workspace_compiler_diagnostics",
    "list_symbol_reference_sites",
    "list_file_symbol_outline",
];
const GUIDANCE_KEYS: [&str; 3] = ["sop_reminder", "example_queries", "agent_sop"];

fn parseltongue_bin() -> &'static str {
    env!("CARGO_BIN_EXE_parseltongue")
}

fn run_pt_env(args: &[&str], envs: &[(&str, &str)]) -> Output {
    let mut cmd = Command::new(parseltongue_bin());
    cmd.args(args)
        .env_remove("PARSELTONGUE_HINTS")
        .env_remove("PARSELTONGUE_SOP")
        .env(
            "PARSELTONGUE_TARGET_DIR",
            std::env::temp_dir().join("pt-v210-track4-target"),
        );
    for (k, v) in envs {
        cmd.env(k, v);
    }
    cmd.output().expect("spawn parseltongue")
}

fn run_pt(args: &[&str]) -> Output {
    run_pt_env(args, &[])
}

fn stdout_json(out: &Output, ctx: &str) -> Value {
    serde_json::from_slice(&out.stdout).unwrap_or_else(|err| {
        panic!(
            "{ctx}: stdout must be strict JSON ({err}); stdout={} stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    })
}

fn assert_ok(out: &Output, ctx: &str) {
    assert!(
        out.status.success(),
        "{ctx}: expected exit 0, got {:?}; stderr={}",
        out.status.code(),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn assert_quiet(doc: &Value, ctx: &str) {
    for key in GUIDANCE_KEYS {
        assert!(
            doc.get(key).is_none(),
            "{ctx}: quiet hints policy must omit `{key}`: {doc}"
        );
    }
}

fn assert_guided(doc: &Value, ctx: &str) {
    assert!(
        doc["sop_reminder"]
            .as_str()
            .is_some_and(|s| s.contains("parseltongue show_agent_operating_guide")),
        "{ctx}: expected sop_reminder: {doc}"
    );
    assert!(
        doc["example_queries"]
            .as_array()
            .is_some_and(|a| !a.is_empty()),
        "{ctx}: expected example_queries: {doc}"
    );
    assert_eq!(
        doc["agent_sop"], "parseltongue show_agent_operating_guide",
        "{ctx}: expected agent_sop"
    );
}

fn write_single_package_crate(root: &Path) {
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"sample\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    fs::write(
        root.join("src/lib.rs"),
        r#"pub trait Pager {
    fn page(&self) -> Result<i32, String>;
}

pub struct OnCall;

impl Pager for OnCall {
    fn page(&self) -> Result<i32, String> {
        Ok(42)
    }
}

pub fn alert() -> Result<i32, String> {
    let code = OnCall.page()?;
    Ok(escalate(code))
}

fn escalate(code: i32) -> i32 {
    code + 1
}

pub fn notify() -> i32 {
    escalate(1) + escalate(2)
}
"#,
    )
    .unwrap();
}

struct IndexedWorkspace {
    _tmp: TempDir,
    root: PathBuf,
    index_payload: Value,
}

/// One shared single-package workspace indexed exactly once with default flags.
fn indexed_ws() -> &'static IndexedWorkspace {
    static WS: OnceLock<IndexedWorkspace> = OnceLock::new();
    WS.get_or_init(|| {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("sample_ws");
        write_single_package_crate(&root);
        let out = run_pt(&["index_workspace_code_graph", root.to_str().unwrap()]);
        assert_ok(&out, "index shared workspace");
        let index_payload = stdout_json(&out, "index shared workspace");
        IndexedWorkspace {
            _tmp: tmp,
            root,
            index_payload,
        }
    })
}

fn ws_dir() -> &'static str {
    indexed_ws().root.to_str().unwrap()
}

/// Sample invocation (verb + query positional) for each focused verb.
fn focused_verb_sample_args(verb: &str) -> Vec<&'static str> {
    match verb {
        "find_symbol_exact_definition" => vec!["find_symbol_exact_definition", "alert"],
        "list_symbol_incoming_callers" => vec!["list_symbol_incoming_callers", "escalate"],
        "list_symbol_outgoing_callees" => vec!["list_symbol_outgoing_callees", "alert"],
        "list_trait_type_implementations" => vec!["list_trait_type_implementations", "Pager"],
        "check_function_mir_hazards" => vec!["check_function_mir_hazards", "alert"],
        "check_feature_cfg_gates" => vec!["check_feature_cfg_gates", "src/lib.rs"],
        "list_workspace_compiler_diagnostics" => {
            vec!["list_workspace_compiler_diagnostics", "src/lib.rs"]
        }
        "list_symbol_reference_sites" => vec!["list_symbol_reference_sites", "escalate"],
        "list_file_symbol_outline" => vec!["list_file_symbol_outline", "src/lib.rs"],
        other => panic!("unknown focused verb {other}"),
    }
}

fn response_is_empty(doc: &Value) -> bool {
    if let Some(total) = doc.get("total").and_then(Value::as_u64) {
        return total == 0;
    }
    doc.get("cfg_status")
        .is_none_or(|c| c.is_null() || c.as_object().is_some_and(serde_json::Map::is_empty))
}

// ---------------------------------------------------------------------------
// REQ-RUST-253.1 A: --help documents every verb and flag
// ---------------------------------------------------------------------------

#[test]
fn test_help_lists_focused_verbs_and_v210_flags() {
    let out = run_pt(&["--help"]);
    assert_ok(&out, "--help");
    let help = String::from_utf8_lossy(&out.stdout);
    for verb in FOCUSED_VERBS {
        assert!(
            help.contains(&format!("parseltongue {verb} ")),
            "--help must document focused verb `{verb}`:\n{help}"
        );
    }
    for verb in [
        "inspect_symbol_full_context",
        "run_readonly_sql_query",
        "show_duckdb_graph_schema",
        "index_workspace_code_graph",
        "rebuild_workspace_code_graph",
        "show_workspace_architecture_map",
    ] {
        assert!(
            help.contains(&format!("parseltongue {verb} ")),
            "--help must document `{verb}`:\n{help}"
        );
    }
    for flag in [
        "--tests",
        "--no-tests",
        "--all-targets",
        "--sections",
        "--max-bytes",
        "--workspace-only",
        "--include-deps",
        "--full",
        "--hints",
        "--no-hints",
        "--limit",
        "--format json|tsv",
        "--json",
        "--kind try|drop|guard|vtable|slice",
        "--severity error|warning|weak_warning|hint",
        "--include-inactive",
        "--file",
    ] {
        assert!(
            help.contains(flag),
            "--help must document `{flag}`:\n{help}"
        );
    }
    assert!(
        !help.contains("MyType"),
        "--help must not use MyType placeholders"
    );
}

// ---------------------------------------------------------------------------
// REQ-RUST-253.1 A + D: focused verbs dispatch, parse flags, and follow the hints policy
// ---------------------------------------------------------------------------

#[test]
fn test_focused_cli_verbs_dispatch_and_follow_hint_policy() {
    for verb in FOCUSED_VERBS {
        let mut args = focused_verb_sample_args(verb);
        args.push(ws_dir());

        let out = run_pt(&args);
        assert_ok(&out, verb);
        let doc = stdout_json(&out, verb);
        assert!(doc.is_object(), "{verb}: response must be a JSON object");
        assert!(
            doc["freshness"].is_string(),
            "{verb}: response must report freshness: {doc}"
        );
        if response_is_empty(&doc) {
            assert_guided(&doc, &format!("{verb} (empty result)"));
        } else {
            assert_quiet(&doc, &format!("{verb} (non-empty result)"));
        }

        let mut hinted = args.clone();
        hinted.push("--hints");
        let out = run_pt(&hinted);
        assert_ok(&out, &format!("{verb} --hints"));
        assert_guided(
            &stdout_json(&out, &format!("{verb} --hints")),
            &format!("{verb} --hints"),
        );

        let mut quiet = args.clone();
        quiet.push("--no-hints");
        let out = run_pt(&quiet);
        assert_ok(&out, &format!("{verb} --no-hints"));
        assert_quiet(
            &stdout_json(&out, &format!("{verb} --no-hints")),
            &format!("{verb} --no-hints"),
        );

        let out = run_pt_env(&hinted, &[("PARSELTONGUE_HINTS", "0")]);
        assert_ok(&out, &format!("{verb} PARSELTONGUE_HINTS=0"));
        assert_quiet(
            &stdout_json(&out, &format!("{verb} PARSELTONGUE_HINTS=0")),
            &format!("{verb} PARSELTONGUE_HINTS=0"),
        );
    }
}

#[test]
fn test_focused_cli_verbs_accept_documented_flags() {
    let ws = ws_dir();
    let cases: Vec<Vec<&str>> = vec![
        vec![
            "find_symbol_exact_definition",
            "alert",
            "--file",
            "src/lib.rs",
            "--include-deps",
            "--limit",
            "3",
            "--hints",
            ws,
        ],
        vec![
            "list_symbol_incoming_callers",
            "escalate",
            "--file",
            "src/lib.rs",
            "--limit",
            "0",
            ws,
        ],
        vec![
            "list_symbol_outgoing_callees",
            "alert",
            "--file",
            "src/lib.rs",
            "--limit",
            "7",
            ws,
        ],
        vec![
            "list_trait_type_implementations",
            "Pager",
            "--file",
            "src/lib.rs",
            "--limit",
            "2",
            "--full",
            ws,
        ],
        vec![
            "check_function_mir_hazards",
            "alert",
            "--file",
            "src/lib.rs",
            "--kind",
            "try",
            "--limit",
            "4",
            "--full",
            ws,
        ],
        vec![
            "check_function_mir_hazards",
            "src/lib.rs",
            "--kind",
            "drop",
            ws,
        ],
        vec!["check_function_mir_hazards", "alert", "--kind", "guard", ws],
        vec![
            "check_function_mir_hazards",
            "alert",
            "--kind",
            "vtable",
            ws,
        ],
        vec!["check_function_mir_hazards", "alert", "--kind", "slice", ws],
        vec![
            "check_feature_cfg_gates",
            "alert",
            "--file",
            "src/lib.rs",
            ws,
        ],
        vec![
            "list_workspace_compiler_diagnostics",
            "src/lib.rs",
            "--severity",
            "warning",
            "--include-inactive",
            "--limit",
            "5",
            ws,
        ],
        vec![
            "list_workspace_compiler_diagnostics",
            "--severity",
            "error",
            ws,
        ],
        vec![
            "list_workspace_compiler_diagnostics",
            "--severity",
            "weak_warning",
            ws,
        ],
        vec![
            "list_workspace_compiler_diagnostics",
            "--severity",
            "hint",
            ws,
        ],
        vec!["list_workspace_compiler_diagnostics", ws],
        vec![
            "list_symbol_reference_sites",
            "escalate",
            "--file",
            "src/lib.rs",
            "--include-deps",
            "--limit",
            "9",
            ws,
        ],
        vec![
            "list_file_symbol_outline",
            "src/lib.rs",
            "--limit",
            "10",
            ws,
        ],
        // Flags may precede positionals.
        vec![
            "list_symbol_incoming_callers",
            "--limit",
            "1",
            "--file",
            "src/lib.rs",
            "escalate",
            ws,
        ],
    ];
    for case in &cases {
        let ctx = case.join(" ");
        let out = run_pt(case);
        assert_ok(&out, &ctx);
        let doc = stdout_json(&out, &ctx);
        assert!(doc.is_object(), "{ctx}: response must be a JSON object");
    }
}

#[test]
fn test_focused_cli_verbs_reject_malformed_arguments() {
    let ws = ws_dir();
    for verb in FOCUSED_VERBS {
        if verb != "list_workspace_compiler_diagnostics" {
            let out = run_pt(&[verb]);
            assert_eq!(
                out.status.code(),
                Some(2),
                "`{verb}` without its required positional must exit 2"
            );
            assert!(
                out.stdout.is_empty(),
                "{verb}: usage errors keep stdout empty"
            );
            assert!(
                String::from_utf8_lossy(&out.stderr).contains(&format!("parseltongue {verb}")),
                "{verb}: usage error must show the verb synopsis"
            );
        }
        let out = run_pt(&[verb, "alert", "--definitely-not-a-flag", ws]);
        assert_eq!(
            out.status.code(),
            Some(2),
            "`{verb}` must reject unknown flags with exit 2"
        );
    }
    for bad in [
        vec![
            "check_function_mir_hazards",
            "alert",
            "--kind",
            "banana",
            ws,
        ],
        vec![
            "list_workspace_compiler_diagnostics",
            "--severity",
            "fatal",
            ws,
        ],
        vec![
            "find_symbol_exact_definition",
            "alert",
            "--limit",
            "many",
            ws,
        ],
        vec!["find_symbol_exact_definition", "alert", "--limit"],
        vec!["list_symbol_incoming_callers", "escalate", "--file"],
        // Flags that belong to other verbs are rejected, not silently ignored.
        vec![
            "list_symbol_incoming_callers",
            "escalate",
            "--include-deps",
            ws,
        ],
        vec![
            "check_feature_cfg_gates",
            "alert",
            "--severity",
            "error",
            ws,
        ],
        vec![
            "list_file_symbol_outline",
            "src/lib.rs",
            "--file",
            "src/lib.rs",
            ws,
        ],
        vec![
            "find_symbol_exact_definition",
            "alert",
            ws,
            "extra-positional",
        ],
        vec![
            "find_symbol_exact_definition",
            "alert",
            "--hints",
            "--no-hints",
            ws,
        ],
    ] {
        let out = run_pt(&bad);
        assert_eq!(
            out.status.code(),
            Some(2),
            "`{}` must exit 2; stderr={}",
            bad.join(" "),
            String::from_utf8_lossy(&out.stderr)
        );
    }

    // Missing snapshot -> exit 3 (not found), never a panic.
    let empty = TempDir::new().unwrap();
    for verb in FOCUSED_VERBS {
        let mut args = focused_verb_sample_args(verb);
        args.push(empty.path().to_str().unwrap());
        let out = run_pt(&args);
        assert_eq!(
            out.status.code(),
            Some(3),
            "`{verb}` on an unindexed workspace must exit 3; stderr={}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            String::from_utf8_lossy(&out.stderr)
                .contains("parseltongue show_agent_operating_guide"),
            "{verb}: errors must point at the agent guide on stderr"
        );
    }
}

#[test]
fn test_legacy_lookup_alias_is_rejected_in_v217() {
    let ws = ws_dir();
    let out = run_pt(&["lookup", "alert", ws]);
    assert_eq!(
        out.status.code(),
        Some(2),
        "legacy lookup must exit 2 in v2.1.7"
    );
}

#[test]
fn test_inspect_flags_and_quiet_hint_policy() {
    let ws = ws_dir();

    let out = run_pt(&["inspect_symbol_full_context", "alert", ws]);
    assert_ok(&out, "inspect alert");
    let card = stdout_json(&out, "inspect alert");
    assert!(
        !card["definitions"].as_array().unwrap().is_empty()
            || !card["calls"]["outgoing"].as_array().unwrap().is_empty(),
        "fixture sanity: inspect alert must be non-empty: {card}"
    );
    assert_quiet(&card, "inspect alert (non-empty)");

    let out = run_pt(&["inspect_symbol_full_context", "alert", "--hints", ws]);
    assert_ok(&out, "inspect --hints");
    let hinted = stdout_json(&out, "inspect --hints");
    assert_guided(&hinted, "inspect --hints");
    assert!(
        hinted["example_queries"]
            .as_array()
            .unwrap()
            .iter()
            .all(|q| !q.as_str().unwrap_or_default().contains("MyType")),
        "symbol-scoped examples must not use MyType placeholders"
    );

    let out = run_pt(&[
        "inspect_symbol_full_context",
        "alert",
        "--hints",
        "--no-hints",
        ws,
    ]);
    assert_eq!(out.status.code(), Some(2), "--hints/--no-hints conflict");

    let out = run_pt(&[
        "inspect_symbol_full_context",
        "zz_symbol_that_does_not_exist_zz",
        ws,
    ]);
    assert_ok(&out, "inspect unknown symbol");
    assert_guided(
        &stdout_json(&out, "inspect unknown symbol"),
        "inspect (empty result)",
    );
    let out = run_pt(&[
        "inspect_symbol_full_context",
        "zz_symbol_that_does_not_exist_zz",
        "--no-hints",
        ws,
    ]);
    assert_ok(&out, "inspect unknown symbol --no-hints");
    assert_quiet(
        &stdout_json(&out, "inspect unknown --no-hints"),
        "inspect --no-hints (empty result)",
    );

    let out = run_pt(&[
        "inspect_symbol_full_context",
        "alert",
        "--file",
        "src/lib.rs",
        "--sections",
        "defs,impls,calls,hazards,cfg,diag",
        "--limit",
        "0",
        "--max-bytes",
        "65536",
        "--workspace-only",
        "--full",
        ws,
    ]);
    assert_ok(&out, "inspect with every flag");
    assert_quiet(
        &stdout_json(&out, "inspect with every flag"),
        "inspect with every flag",
    );

    let out = run_pt(&[
        "inspect_symbol_full_context",
        "src/lib.rs",
        "--sections",
        "outline, diag",
        "--include-deps",
        "--limit",
        "2",
        ws,
    ]);
    assert_ok(&out, "inspect file with sections");
    stdout_json(&out, "inspect file with sections");

    for bad in [
        vec!["inspect_symbol_full_context"],
        vec![
            "inspect_symbol_full_context",
            "alert",
            "--sections",
            "defs,bogus",
            ws,
        ],
        vec!["inspect_symbol_full_context", "alert", "--sections", "", ws],
        vec!["inspect_symbol_full_context", "alert", "--limit", "-1", ws],
        vec![
            "inspect_symbol_full_context",
            "alert",
            "--max-bytes",
            "lots",
            ws,
        ],
        vec!["inspect_symbol_full_context", "alert", "--max-bytes"],
        vec![
            "inspect_symbol_full_context",
            "alert",
            "--workspace-only",
            "--include-deps",
            ws,
        ],
        vec!["inspect_symbol_full_context", "alert", "--frobnicate", ws],
    ] {
        let out = run_pt(&bad);
        assert_eq!(
            out.status.code(),
            Some(2),
            "`{}` must exit 2; stderr={}",
            bad.join(" "),
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

// ---------------------------------------------------------------------------
// REQ-RUST-253.1 C + D: sql --limit / --format and schema --json
// ---------------------------------------------------------------------------

#[test]
fn test_sql_limit_format_and_quiet_hint_policy() {
    let ws = ws_dir();
    let many = "SELECT range AS n, 'row' || range AS label FROM range(120) ORDER BY n";

    let out = run_pt(&["run_readonly_sql_query", many, ws]);
    assert_ok(&out, "sql default limit");
    let doc = stdout_json(&out, "sql default limit");
    assert_eq!(
        doc["rows"].as_array().unwrap().len(),
        50,
        "default --limit 50"
    );
    assert_eq!(doc["row_count"], 50);
    assert_eq!(doc["total_rows"], 120);
    assert_eq!(doc["truncated"], true);
    assert_eq!(doc["rows"][0]["n"], 0, "bounding keeps the leading rows");
    assert_eq!(doc["rows"][49]["n"], 49);
    assert!(doc["freshness"].is_string());
    assert_quiet(&doc, "sql (non-empty)");

    let out = run_pt(&["run_readonly_sql_query", many, "--limit", "7", ws]);
    let doc = stdout_json(&out, "sql --limit 7");
    assert_eq!(doc["row_count"], 7);
    assert_eq!(doc["total_rows"], 120);
    assert_eq!(doc["truncated"], true);

    let out = run_pt(&["run_readonly_sql_query", "--limit", "0", many, ws]);
    assert_ok(&out, "sql --limit 0");
    let doc = stdout_json(&out, "sql --limit 0");
    assert_eq!(doc["row_count"], 120, "--limit 0 is unbounded");
    assert_eq!(doc["total_rows"], 120);
    assert_eq!(doc["truncated"], false);

    let out = run_pt(&[
        "run_readonly_sql_query",
        many,
        "--limit",
        "500",
        "--format",
        "json",
        ws,
    ]);
    let doc = stdout_json(&out, "sql --limit 500");
    assert_eq!(doc["row_count"], 120);
    assert_eq!(doc["truncated"], false);

    let out = run_pt(&["run_readonly_sql_query", many, "--hints", ws]);
    assert_guided(&stdout_json(&out, "sql --hints"), "sql --hints");

    let empty_sql = "SELECT owner FROM v2_edges WHERE owner = 'zz_no_such_owner_zz'";
    let out = run_pt(&["run_readonly_sql_query", empty_sql, ws]);
    assert_ok(&out, "sql empty");
    let doc = stdout_json(&out, "sql empty");
    assert_eq!(doc["row_count"], 0);
    assert_eq!(doc["truncated"], false);
    assert_guided(&doc, "sql (empty result)");
    let out = run_pt(&["run_readonly_sql_query", empty_sql, "--no-hints", ws]);
    assert_quiet(&stdout_json(&out, "sql empty --no-hints"), "sql --no-hints");

    // --format tsv: header + tab-separated rows, no JSON envelope on stdout.
    let out = run_pt(&[
        "run_readonly_sql_query",
        many,
        "--limit",
        "3",
        "--format",
        "tsv",
        ws,
    ]);
    assert_ok(&out, "sql --format tsv");
    let tsv = String::from_utf8(out.stdout.clone()).unwrap();
    assert_eq!(tsv, "n\tlabel\n0\trow0\n1\trow1\n2\trow2\n");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("3 of 120"),
        "tsv truncation must be reported on stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let out = run_pt(&[
        "run_readonly_sql_query",
        "SELECT 'a\tb' AS tabbed, CAST(NULL AS VARCHAR) AS missing, 'line1\nline2' AS multi, CAST(1.5 AS DOUBLE) AS num, true AS flag",
        "--format",
        "tsv",
        ws,
    ]);
    assert_ok(&out, "sql tsv escaping");
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "tabbed\tmissing\tmulti\tnum\tflag\na\\tb\t\tline1\\nline2\t1.5\ttrue\n",
        "tsv cells escape tabs/newlines and render NULL as empty"
    );

    let out = run_pt(&["run_readonly_sql_query", empty_sql, "--format", "tsv", ws]);
    assert_ok(&out, "sql tsv empty");
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "owner\n");

    for bad in [
        vec!["run_readonly_sql_query"],
        vec!["run_readonly_sql_query", many, "--format", "csv", ws],
        vec!["run_readonly_sql_query", many, "--format"],
        vec!["run_readonly_sql_query", many, "--limit", "x", ws],
        vec!["run_readonly_sql_query", many, "--limit"],
        vec!["run_readonly_sql_query", many, "--bogus", ws],
        vec!["run_readonly_sql_query", many, ws, "extra"],
        vec!["run_readonly_sql_query", "DROP TABLE v2_edges", ws],
    ] {
        let out = run_pt(&bad);
        assert_eq!(
            out.status.code(),
            Some(2),
            "`{}` must exit 2; stderr={}",
            bad.join(" "),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(out.stdout.is_empty());
    }
}

#[test]
fn test_schema_json_and_text_modes() {
    let ws = ws_dir();

    let out = run_pt(&["show_duckdb_graph_schema", "--json", ws]);
    assert_ok(&out, "schema --json");
    let doc = stdout_json(&out, "schema --json");
    assert!(doc.is_object());
    assert!(
        doc.get("tables").is_some(),
        "schema --json reports tables: {doc}"
    );
    assert!(
        doc.get("views").is_some(),
        "schema --json reports views: {doc}"
    );
    assert_quiet(&doc, "schema --json");

    let out = run_pt(&["show_duckdb_graph_schema", ws, "--json", "--hints"]);
    assert_ok(&out, "schema --json --hints");
    assert_guided(
        &stdout_json(&out, "schema --json --hints"),
        "schema --hints",
    );

    let out = run_pt(&["show_duckdb_graph_schema", ws]);
    assert_ok(&out, "schema text");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("v2_edges") && text.contains("target_short"));
    assert!(
        serde_json::from_str::<Value>(&text).is_err(),
        "plain `schema` stays a text card"
    );
    assert!(!text.contains("sop_reminder") && !text.contains("agent_sop"));

    for bad in [
        vec!["show_duckdb_graph_schema", "--yaml", ws],
        vec!["show_duckdb_graph_schema", ws, "extra"],
        vec![
            "show_duckdb_graph_schema",
            "--json",
            "--hints",
            "--no-hints",
            ws,
        ],
    ] {
        let out = run_pt(&bad);
        assert_eq!(
            out.status.code(),
            Some(2),
            "`{}` must exit 2",
            bad.join(" ")
        );
    }
    let empty = TempDir::new().unwrap();
    let out = run_pt(&[
        "show_duckdb_graph_schema",
        "--json",
        empty.path().to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(3));
}

// ---------------------------------------------------------------------------
// REQ-RUST-253.1 D + REQ-RUST-254.1 B: index hints and target-selection flags
// ---------------------------------------------------------------------------

fn persisted_include_tests(ws: &str) -> Vec<bool> {
    let out = run_pt(&[
        "run_readonly_sql_query",
        "SELECT include_tests FROM v2_index_metadata ORDER BY features_csv",
        "--no-hints",
        ws,
    ]);
    assert_ok(&out, "sql include_tests");
    stdout_json(&out, "sql include_tests")["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["include_tests"].as_bool().expect("boolean include_tests"))
        .collect()
}

#[test]
fn test_index_emits_guidance_and_single_package_defaults_to_tests() {
    let ws = indexed_ws();
    assert_guided(&ws.index_payload, "index");
    assert_eq!(
        ws.index_payload["include_tests"], true,
        "single-package workspace defaults to include_tests: {}",
        ws.index_payload
    );
    assert_eq!(ws.index_payload["all_targets"], false);
    assert_eq!(persisted_include_tests(ws_dir()), vec![true]);

    // Reused (fresh) index responses still carry guidance; --no-hints / env suppress it.
    let out = run_pt(&["index_workspace_code_graph", ws_dir()]);
    assert_ok(&out, "index reuse");
    let reused = stdout_json(&out, "index reuse");
    assert_eq!(reused["reused"], true);
    assert_guided(&reused, "index reuse");
    let out = run_pt(&["index_workspace_code_graph", ws_dir(), "--no-hints"]);
    assert_quiet(&stdout_json(&out, "index --no-hints"), "index --no-hints");
    let out = run_pt_env(
        &["index_workspace_code_graph", ws_dir()],
        &[("PARSELTONGUE_HINTS", "0")],
    );
    assert_quiet(
        &stdout_json(&out, "index PARSELTONGUE_HINTS=0"),
        "index PARSELTONGUE_HINTS=0",
    );
}

#[test]
fn test_index_target_selection_flags_and_conservative_default() {
    for bad in [
        vec!["index_workspace_code_graph", "--tests", "--no-tests", "."],
        vec![
            "index_workspace_code_graph",
            "--all-targets",
            "--no-tests",
            ".",
        ],
        vec!["rebuild_workspace_code_graph", "--no-tests", "--tests", "."],
        vec!["index_workspace_code_graph", "--test", "."],
    ] {
        let out = run_pt(&bad);
        assert_eq!(
            out.status.code(),
            Some(2),
            "`{}` must exit 2; stderr={}",
            bad.join(" "),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(out.stdout.is_empty());
    }

    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("multi_ws");
    for member in ["alpha", "beta"] {
        fs::create_dir_all(root.join(member).join("src")).unwrap();
        fs::write(
            root.join(member).join("Cargo.toml"),
            format!("[package]\nname = \"{member}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n"),
        )
        .unwrap();
        fs::write(
            root.join(member).join("src/lib.rs"),
            "pub fn alert() -> i32 { page() }\nfn page() -> i32 { 42 }\n",
        )
        .unwrap();
    }
    fs::write(
        root.join("Cargo.toml"),
        "[workspace]\nresolver = \"2\"\nmembers = [\"alpha\", \"beta\"]\n",
    )
    .unwrap();
    let ws = root.to_str().unwrap();

    let run_index = |args: &[&str], ctx: &str| -> Value {
        let out = run_pt(args);
        assert_ok(&out, ctx);
        stdout_json(&out, ctx)
    };

    let doc = run_index(&["index_workspace_code_graph", ws], "multi-crate default");
    assert_eq!(
        doc["include_tests"], false,
        "multi-crate workspace without --package must not index tests by default: {doc}"
    );
    assert_eq!(doc["all_targets"], false);
    assert_eq!(persisted_include_tests(ws), vec![false]);

    let doc = run_index(
        &["rebuild_workspace_code_graph", "--tests", ws],
        "multi-crate --tests",
    );
    assert_eq!(doc["include_tests"], true);
    assert_eq!(doc["all_targets"], false);
    assert_eq!(persisted_include_tests(ws), vec![true]);

    let doc = run_index(
        &["rebuild_workspace_code_graph", ws, "--all-targets"],
        "multi-crate --all-targets",
    );
    assert_eq!(doc["include_tests"], true);
    assert_eq!(doc["all_targets"], true);

    let doc = run_index(
        &["rebuild_workspace_code_graph", ws, "--package", "alpha"],
        "multi-crate --package",
    );
    assert_eq!(
        doc["include_tests"], true,
        "explicit --package defaults to include_tests: {doc}"
    );

    let doc = run_index(
        &[
            "rebuild_workspace_code_graph",
            ws,
            "--package",
            "alpha",
            "--no-tests",
        ],
        "multi-crate --package --no-tests",
    );
    assert_eq!(doc["include_tests"], false);
}

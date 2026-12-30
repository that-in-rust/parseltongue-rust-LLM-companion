//! Idiomatic functional Codebase Memory (CBM) bridge (`REQ-RUST-281.1`).
//! Parses CBM index JSON output, resolves the persisted CBM project from DuckDB,
//! auto-injects `--project`, and builds arguments for first-class wide-map commands.

use parseltongue_v2_rustc_adapter::{
    VendorTool, read_snapshot_cbm_project_name, resolve_vendor_binary, validate_cbm_tool_name,
};
use serde_json::Value;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

/// Parsed outcome of `codebase-memory-mcp cli index_repository`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CbmIndexOutcome {
    pub indexed: bool,
    pub project_name: Option<String>,
    pub nodes: Option<u64>,
    pub edges: Option<u64>,
    pub error: Option<String>,
}

/// Derive a fallback CBM project name from a canonical workspace path.
pub fn derive_cbm_project_name(workspace_root: &Path) -> String {
    let abs = workspace_root
        .canonicalize()
        .unwrap_or_else(|_| workspace_root.to_path_buf());
    abs.display()
        .to_string()
        .trim_start_matches('/')
        .replace(['/', '\\'], "-")
}

/// Pure parser for `codebase-memory-mcp cli index_repository` stdout.
/// Prefers CBM's own reported `project` string over slash-replacement guessing.
pub fn parse_cbm_index_stdout(stdout: &str, fallback_project: &str) -> CbmIndexOutcome {
    let parsed_json = serde_json::from_str::<Value>(stdout.trim())
        .ok()
        .or_else(|| {
            stdout
                .lines()
                .rev()
                .filter_map(|line| serde_json::from_str::<Value>(line.trim()).ok())
                .find(Value::is_object)
        });

    match parsed_json {
        Some(obj) => {
            let status = obj.get("status").and_then(Value::as_str);
            let reported_error = obj
                .get("error")
                .and_then(Value::as_str)
                .filter(|err| !err.trim().is_empty());
            if let Some(err) = reported_error {
                return CbmIndexOutcome {
                    indexed: false,
                    project_name: None,
                    nodes: None,
                    edges: None,
                    error: Some(format!("codebase-memory-mcp reported error: {err}")),
                };
            }
            if matches!(status, Some("failed" | "error" | "cancelled")) {
                return CbmIndexOutcome {
                    indexed: false,
                    project_name: None,
                    nodes: None,
                    edges: None,
                    error: Some(format!(
                        "codebase-memory-mcp index_repository returned status `{}`",
                        status.unwrap_or("unknown")
                    )),
                };
            }
            let project = obj
                .get("project")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map_or_else(|| fallback_project.to_string(), ToString::to_string);
            CbmIndexOutcome {
                indexed: true,
                project_name: Some(project),
                nodes: obj.get("nodes").and_then(Value::as_u64),
                edges: obj.get("edges").and_then(Value::as_u64),
                error: None,
            }
        }
        None => CbmIndexOutcome {
            indexed: true,
            project_name: Some(fallback_project.to_string()),
            nodes: None,
            edges: None,
            error: None,
        },
    }
}

/// Run `codebase-memory-mcp cli index_repository` and return the verified outcome.
pub fn run_cbm_index_step(workspace_root: &Path) -> CbmIndexOutcome {
    let Some(cbm_bin) = resolve_vendor_binary(VendorTool::CodebaseMemoryMcp) else {
        return CbmIndexOutcome {
            indexed: false,
            project_name: None,
            nodes: None,
            edges: None,
            error: Some("codebase-memory-mcp binary not found in vendor cache or PATH".to_string()),
        };
    };
    let abs_root = workspace_root
        .canonicalize()
        .unwrap_or_else(|_| workspace_root.to_path_buf());
    let fallback = derive_cbm_project_name(&abs_root);
    match Command::new(&cbm_bin)
        .args(["cli", "index_repository", "--repo-path"])
        .arg(&abs_root)
        .args(["--mode", "full"])
        .output()
    {
        Ok(out) if out.status.success() => {
            parse_cbm_index_stdout(&String::from_utf8_lossy(&out.stdout), &fallback)
        }
        Ok(out) => CbmIndexOutcome {
            indexed: false,
            project_name: None,
            nodes: None,
            edges: None,
            error: Some(format!(
                "codebase-memory-mcp index_repository failed (exit {:?}): {}",
                out.status.code(),
                String::from_utf8_lossy(&out.stderr).trim()
            )),
        },
        Err(err) => CbmIndexOutcome {
            indexed: false,
            project_name: None,
            nodes: None,
            edges: None,
            error: Some(format!("failed launching codebase-memory-mcp: {err}")),
        },
    }
}

/// True when a CBM CLI tool takes a `--project` flag.
pub fn tool_requires_cbm_project(tool: &str) -> bool {
    matches!(
        tool,
        "get_architecture"
            | "search_graph"
            | "search_code"
            | "trace_path"
            | "get_code_snippet"
            | "query_graph"
            | "get_graph_schema"
            | "index_status"
            | "detect_changes"
            | "manage_adr"
    )
}

/// Pure helper that injects `--project <project>` for project-scoped CBM tools when omitted.
pub fn inject_cbm_project_arg(tool: &str, args: &[String], project: &str) -> Vec<String> {
    let already_scoped = args.iter().any(|arg| {
        let trimmed = arg.trim();
        trimmed == "--project"
            || trimmed.starts_with("--project=")
            || trimmed == "--help"
            || trimmed == "-h"
            || trimmed == "--args-file"
            || trimmed.starts_with('{')
    });
    if !tool_requires_cbm_project(tool) || already_scoped {
        return args.to_vec();
    }
    ["--project".to_string(), project.to_string()]
        .into_iter()
        .chain(args.iter().cloned())
        .collect()
}

/// Resolve the workspace's persisted CBM project name from `.parseltongue/graph.duckdb`.
pub fn resolve_workspace_cbm_project(workspace_root: &Path) -> Result<String, String> {
    super::workspace_query_event_log::record_query_workspace_path(workspace_root);
    let db_path = workspace_root.join(".parseltongue").join("graph.duckdb");
    if !db_path.exists() {
        return Err(format!(
            "snapshot not found: {} (run `parseltongue index_workspace_code_graph` first)",
            db_path.display()
        ));
    }
    match read_snapshot_cbm_project_name(&db_path) {
        Ok(Some(project)) => Ok(project),
        Ok(None) => Ok(derive_cbm_project_name(workspace_root)),
        Err(err) => Err(format!("failed reading CBM project from snapshot: {err}")),
    }
}

/// Execute a CBM CLI invocation with inherited stdio.
fn exec_cbm_cli(tool: &str, tool_args: &[String]) -> ExitCode {
    let has_cbm_override = std::env::var_os("PARSELTongue_CBM_BIN").is_some()
        || std::env::var_os("PARSELTONGUE_CBM_BIN").is_some();
    if !has_cbm_override && let Err(msg) = validate_cbm_tool_name(tool) {
        let _ = writeln!(io::stderr(), "{msg}");
        return ExitCode::from(2);
    }
    let Some(cbm_bin) = resolve_vendor_binary(VendorTool::CodebaseMemoryMcp) else {
        let _ = writeln!(
            io::stderr(),
            "codebase-memory-mcp binary not found in vendor cache or PATH"
        );
        return ExitCode::from(1);
    };
    match Command::new(&cbm_bin)
        .arg("cli")
        .arg(tool)
        .args(tool_args)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
    {
        Ok(status) => ExitCode::from(u8::try_from(status.code().unwrap_or(1)).unwrap_or(1)),
        Err(err) => {
            let _ = writeln!(io::stderr(), "failed executing codebase-memory-mcp: {err}");
            ExitCode::from(1)
        }
    }
}

/// `parseltongue run_codebase_memory_tool <TOOL> [ARGS...]`:
/// validated CBM passthrough that auto-injects `--project` from `./.parseltongue/graph.duckdb`
/// when the workspace is indexed and the caller did not specify `--project`.
pub fn run_codebase_memory_tool(args: &[String]) -> ExitCode {
    let Some((tool, rest)) = args.split_first() else {
        let _ = writeln!(
            io::stderr(),
            "missing arguments for parseltongue run_codebase_memory_tool <TOOL> [ARGS...]"
        );
        return ExitCode::from(2);
    };
    let forwarded = resolve_workspace_cbm_project(Path::new("."))
        .map(|project| inject_cbm_project_arg(tool, rest, &project))
        .unwrap_or_else(|_| rest.to_vec());
    exec_cbm_cli(tool, &forwarded)
}

/// Pure argument builder for `parseltongue show_workspace_architecture_map`.
pub fn parse_architecture_map_args(args: &[String]) -> Result<(PathBuf, Vec<String>), String> {
    let mut workspace = PathBuf::from(".");
    let mut workspace_set = false;
    let mut forwarded = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--aspects" | "--path" | "--format" => {
                let Some(val) = args.get(i + 1) else {
                    return Err(format!("missing value for {}", args[i]));
                };
                forwarded.push(args[i].clone());
                forwarded.push(val.clone());
                i += 2;
            }
            flag if flag.starts_with('-') => {
                return Err(format!(
                    "unknown option `{flag}` for show_workspace_architecture_map"
                ));
            }
            pos if !workspace_set => {
                workspace = PathBuf::from(pos);
                workspace_set = true;
                i += 1;
            }
            extra => {
                return Err(format!(
                    "unexpected argument `{extra}` for show_workspace_architecture_map"
                ));
            }
        }
    }
    Ok((workspace, forwarded))
}

/// `parseltongue show_workspace_architecture_map [WORKSPACE] [--aspects A,B] [--path PREFIX] [--format tree|json]`
pub fn run_show_workspace_architecture_map(args: &[String]) -> ExitCode {
    let (workspace, forwarded) = match parse_architecture_map_args(args) {
        Ok(parsed) => parsed,
        Err(msg) => {
            let _ = writeln!(
                io::stderr(),
                "{msg}\nusage: parseltongue show_workspace_architecture_map [WORKSPACE] [--aspects A,B] [--path PREFIX] [--format tree|json]"
            );
            return ExitCode::from(2);
        }
    };
    let project = match resolve_workspace_cbm_project(&workspace) {
        Ok(project) => project,
        Err(msg) => {
            let _ = writeln!(io::stderr(), "{msg}");
            return ExitCode::from(3);
        }
    };
    let cbm_args = inject_cbm_project_arg("get_architecture", &forwarded, &project);
    exec_cbm_cli("get_architecture", &cbm_args)
}

/// Pure argument builder for `parseltongue search_workspace_code_graph`.
pub fn parse_search_graph_args(args: &[String]) -> Result<(PathBuf, Vec<String>), String> {
    let mut pattern: Option<String> = None;
    let mut workspace = PathBuf::from(".");
    let mut workspace_set = false;
    let mut forwarded = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--label" | "--file-pattern" | "--qn-pattern" | "--query" | "--limit" | "--format" => {
                let Some(val) = args.get(i + 1) else {
                    return Err(format!("missing value for {}", args[i]));
                };
                if args[i] == "--format" && !matches!(val.as_str(), "tree" | "json") {
                    return Err("--format must be tree or json".into());
                }
                forwarded.push(args[i].clone());
                forwarded.push(val.clone());
                i += 2;
            }
            flag if flag.starts_with('-') => {
                return Err(format!(
                    "unknown option `{flag}` for search_workspace_code_graph"
                ));
            }
            pos if pattern.is_none() => {
                pattern = Some(pos.to_string());
                i += 1;
            }
            pos if !workspace_set => {
                workspace = PathBuf::from(pos);
                workspace_set = true;
                i += 1;
            }
            extra => {
                return Err(format!(
                    "unexpected argument `{extra}` for search_workspace_code_graph"
                ));
            }
        }
    }
    let Some(pat) = pattern else {
        return Err("missing <PATTERN> for search_workspace_code_graph".to_string());
    };
    let final_args = ["--name-pattern".to_string(), pat]
        .into_iter()
        .chain(forwarded)
        .collect();
    Ok((workspace, final_args))
}

/// `parseltongue search_workspace_code_graph <PATTERN> [WORKSPACE] [--label L] [--file-pattern P] [--limit N] [--format tree|json]`
pub fn run_search_workspace_code_graph(args: &[String]) -> ExitCode {
    let (workspace, forwarded) = match parse_search_graph_args(args) {
        Ok(parsed) => parsed,
        Err(msg) => {
            let _ = writeln!(
                io::stderr(),
                "{msg}\nusage: parseltongue search_workspace_code_graph <PATTERN> [WORKSPACE] [--label L] [--file-pattern P] [--limit N] [--format tree|json]"
            );
            return ExitCode::from(2);
        }
    };
    let project = match resolve_workspace_cbm_project(&workspace) {
        Ok(project) => project,
        Err(msg) => {
            let _ = writeln!(io::stderr(), "{msg}");
            return ExitCode::from(3);
        }
    };
    let cbm_args = inject_cbm_project_arg("search_graph", &forwarded, &project);
    exec_cbm_cli("search_graph", &cbm_args)
}

/// Pure argument builder for `parseltongue trace_workspace_call_path`.
pub fn parse_trace_path_args(args: &[String]) -> Result<(PathBuf, Vec<String>), String> {
    let mut function_name: Option<String> = None;
    let mut workspace = PathBuf::from(".");
    let mut workspace_set = false;
    let mut forwarded = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--direction" | "--depth" | "--mode" | "--limit" | "--format" => {
                let Some(val) = args.get(i + 1) else {
                    return Err(format!("missing value for {}", args[i]));
                };
                forwarded.push(args[i].clone());
                forwarded.push(val.clone());
                i += 2;
            }
            flag if flag.starts_with('-') => {
                return Err(format!(
                    "unknown option `{flag}` for trace_workspace_call_path"
                ));
            }
            pos if function_name.is_none() => {
                function_name = Some(pos.to_string());
                i += 1;
            }
            pos if !workspace_set => {
                workspace = PathBuf::from(pos);
                workspace_set = true;
                i += 1;
            }
            extra => {
                return Err(format!(
                    "unexpected argument `{extra}` for trace_workspace_call_path"
                ));
            }
        }
    }
    let Some(fn_name) = function_name else {
        return Err("missing <FUNCTION_NAME> for trace_workspace_call_path".to_string());
    };
    let final_args = ["--function-name".to_string(), fn_name]
        .into_iter()
        .chain(forwarded)
        .collect();
    Ok((workspace, final_args))
}

/// `parseltongue trace_workspace_call_path <FUNCTION_NAME> [WORKSPACE] [--direction inbound|outbound|both] [--depth N] [--mode calls|data_flow]`
pub fn run_trace_workspace_call_path(args: &[String]) -> ExitCode {
    let (workspace, forwarded) = match parse_trace_path_args(args) {
        Ok(parsed) => parsed,
        Err(msg) => {
            let _ = writeln!(
                io::stderr(),
                "{msg}\nusage: parseltongue trace_workspace_call_path <FUNCTION_NAME> [WORKSPACE] [--direction inbound|outbound|both] [--depth N] [--mode calls|data_flow] [--format tree|json]"
            );
            return ExitCode::from(2);
        }
    };
    let project = match resolve_workspace_cbm_project(&workspace) {
        Ok(project) => project,
        Err(msg) => {
            let _ = writeln!(io::stderr(), "{msg}");
            return ExitCode::from(3);
        }
    };
    let cbm_args = inject_cbm_project_arg("trace_path", &forwarded, &project);
    exec_cbm_cli("trace_path", &cbm_args)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cbm_project_nodes_and_edges_from_json_stdout() {
        let out = parse_cbm_index_stdout(
            r#"{"project":"real-proj","nodes":42,"edges":99,"status":"indexed"}"#,
            "fallback-proj",
        );
        assert!(out.indexed);
        assert_eq!(out.project_name.as_deref(), Some("real-proj"));
        assert_eq!(out.nodes, Some(42));
        assert_eq!(out.edges, Some(99));
        assert_eq!(out.error, None);
    }

    #[test]
    fn surfaces_cbm_failed_status_as_not_indexed() {
        let out = parse_cbm_index_stdout(r#"{"status":"failed"}"#, "fallback-proj");
        assert!(!out.indexed);
        assert!(out.error.is_some());
    }

    #[test]
    fn injects_project_only_when_needed_and_missing() {
        let injected = inject_cbm_project_arg(
            "get_architecture",
            &["--format".to_string(), "json".to_string()],
            "demo",
        );
        assert_eq!(injected, vec!["--project", "demo", "--format", "json"]);

        let untouched = inject_cbm_project_arg(
            "get_architecture",
            &["--project".to_string(), "explicit".to_string()],
            "demo",
        );
        assert_eq!(untouched, vec!["--project", "explicit"]);

        let global = inject_cbm_project_arg("list_projects", &[], "demo");
        assert!(global.is_empty());
    }
}

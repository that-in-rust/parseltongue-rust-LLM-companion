//! Translate CBM text matches into navigable workspace locations (REQ-RUST-286).
use super::{
    HintFlags, HintsMode, cbm_bridge::resolve_workspace_cbm_project, compute_live_freshness_label,
    default_db_path, parse_count_flag, take_flag_value, write_json_response,
};
use parseltongue_v2_rustc_adapter::{
    V2QueryOptions, VendorTool, execute_symbol_callers, execute_symbol_defs, resolve_vendor_binary,
};
use serde_json::{Map, Value, json};
use std::{
    path::Path,
    process::{Command, ExitCode},
};

pub const SEARCH: &str = "search_workspace_source_text";
pub const SNIPPET: &str = "show_symbol_source_snippet";

struct WorkspaceSourceNavigationRequest<'a> {
    dir: &'a Path,
    query: &'a str,
    file_pattern: Option<&'a str>,
    regex: bool,
    tool: &'static str,
    flags: Vec<String>,
    callers: bool,
    strict: bool,
    hints: bool,
}

fn parse_source_navigation_args<'a>(
    verb: &str,
    args: &'a [String],
) -> Result<WorkspaceSourceNavigationRequest<'a>, String> {
    let search = verb == SEARCH;
    let mut flags = Vec::new();
    let mut positional = Vec::new();
    let mut hints = HintFlags::default();
    let mut callers = false;
    let mut regex = false;
    let mut file_pattern = None;
    let mut strict = false;
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        if hints.consume(arg) {
            i += 1;
            continue;
        }
        match arg {
            "--callers" if search => callers = true,
            "--strict" => strict = true,
            "--regex" if search => {
                regex = true;
                flags.extend(["--regex".into(), "true".into()]);
            }
            "--file-pattern" if search => {
                let value = take_flag_value(args, i, arg)?;
                file_pattern = Some(value);
                flags.extend([arg.into(), value.into()]);
                i += 1;
            }
            "--limit" | "--max-lines" | "--start-line" if search == (arg == "--limit") => {
                let value = take_flag_value(args, i, arg)?;
                if parse_count_flag(value, arg)? == 0 {
                    return Err(format!("{arg} must be positive"));
                }
                flags.extend([arg.into(), value.into()]);
                i += 1;
            }
            "--" => {
                positional.extend(args[i + 1..].iter().map(String::as_str));
                break;
            }
            flag if flag.starts_with('-') => {
                return Err(format!("unknown option for {verb}: {flag}"));
            }
            value => positional.push(value),
        }
        i += 1;
    }
    let (query, workspace) = match positional.as_slice() {
        [query] => (*query, "."),
        [query, dir] => (*query, *dir),
        _ => return Err(format!("usage: parseltongue {verb} <QUERY> [WORKSPACE]")),
    };
    if query.is_empty() {
        return Err("supply a nonempty search pattern or symbol".into());
    }
    let tool = if search {
        flags.extend([
            "--mode".into(),
            "full".into(),
            "--pattern".into(),
            query.into(),
        ]);
        "search_code"
    } else {
        flags.extend(["--qualified-name".into(), query.into()]);
        "get_code_snippet"
    };
    Ok(WorkspaceSourceNavigationRequest {
        file_pattern,
        regex,
        dir: Path::new(workspace),
        query,
        tool,
        flags,
        callers,
        strict,
        hints: hints.resolve()? != HintsMode::Never,
    })
}

fn read_source_tool_response(
    request: &WorkspaceSourceNavigationRequest<'_>,
    project: &str,
) -> Result<Value, String> {
    let binary = resolve_vendor_binary(VendorTool::CodebaseMemoryMcp)
        .ok_or("codebase-memory-mcp missing from vendor cache or PATH")?;
    let output = Command::new(binary)
        .args([
            "cli",
            request.tool,
            "--project",
            project,
            "--format",
            "json",
        ])
        .args(&request.flags)
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(format!(
            "{} failed ({}): {}",
            request.tool,
            output.status,
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let data: Value = serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("invalid {} JSON: {e}", request.tool))?;
    if let Some(err) = data.get("error") {
        return Err(format!("{}: {err}", request.tool));
    }
    if !data.is_object() {
        return Err(format!("expected {} response object", request.tool));
    }
    Ok(data)
}

// Column order varies with CBM output mode. Keep ungrouped text hits separate.
fn decode_source_match_rows(table: &Value) -> Result<Vec<Value>, String> {
    let cols = table["cols"]
        .as_array()
        .ok_or("missing search_code columns")?;
    let rows = table["rows"].as_array().ok_or("missing search_code rows")?;
    rows.iter()
        .map(|row| {
            let cells = row
                .as_array()
                .filter(|cells| cells.len() == cols.len())
                .ok_or("invalid search_code row width")?;
            let mut result = Map::new();
            for (key, value) in cols.iter().zip(cells) {
                let name = match key.as_str().ok_or("invalid search_code column")? {
                    "qn" => "qualified_name",
                    "in" => "graph_in",
                    "out" => "graph_out",
                    other => other,
                };
                result.insert(name.to_owned(), value.clone());
            }
            Ok(Value::Object(result))
        })
        .collect()
}

fn matched_rust_symbol_name(row: &Value) -> Option<String> {
    let file = row["file"].as_str().or_else(|| row["file_path"].as_str())?;
    if !file.ends_with(".rs") {
        return None;
    }
    let mut segments = row["qualified_name"].as_str()?.rsplit('.');
    let name = segments.next()?;
    match row["label"].as_str()? {
        "Method" => Some(format!("{}::{name}", segments.next()?)),
        "Function" => Some(name.to_string()),
        _ => None,
    }
}

fn attach_verified_rust_callers(data: &mut Value, dir: &Path) -> Result<(), String> {
    if data["freshness"] != "current" {
        data["caller_status"] = json!("requires_current_build");
        return Ok(());
    }
    if data["total"] == 0 {
        data["caller_status"] = json!("no_text_matches");
        return Ok(());
    }
    if data["truncated"] == true || data["total"] != 1 || data["returned"] != 1 {
        data["caller_status"] = json!("ambiguous");
        return Ok(());
    }
    let hit = &data["matches"][0];
    let Some(symbol) = matched_rust_symbol_name(hit) else {
        data["caller_status"] = json!("no_callable_symbol");
        return Ok(());
    };
    let file = hit["file"].as_str().ok_or("missing match file")?;
    let span = hit["lines"]
        .as_str()
        .and_then(|lines| lines.split_once('-'))
        .and_then(|(lo, hi)| Some(lo.parse::<u64>().ok()?..=hi.parse::<u64>().ok()?))
        .ok_or("missing match span")?;
    let opts = V2QueryOptions {
        file_filter: Some(file.into()),
        limit: super::DEFAULT_FOCUSED_VERB_LIMIT,
        ..Default::default()
    };
    let db = default_db_path(dir);
    let defs = execute_symbol_defs(&db, dir, &symbol, &opts).map_err(|e| e.to_string())?;
    let def = &defs["definitions"][0];
    if defs["total"] != 1
        || def["def_file"] != file
        || !def["def_line"]
            .as_u64()
            .is_some_and(|line| span.contains(&line))
    {
        data["caller_status"] = json!("unresolved_definition");
        return Ok(());
    }
    let callers = execute_symbol_callers(&db, dir, &symbol, &opts).map_err(|e| e.to_string())?;
    if callers["resolved_definitions"] != json!([def["symbol_id"]]) {
        data["caller_status"] = json!("unresolved_definition");
        return Ok(());
    }
    data["caller_status"] = json!("resolved");
    data["callers"] = callers;
    Ok(())
}

fn build_search_navigation_result(
    request: &WorkspaceSourceNavigationRequest<'_>,
    response: &Value,
) -> Result<Value, String> {
    let mut matches = decode_source_match_rows(response)?;
    let raw = response
        .get("raw_matches")
        .map(decode_source_match_rows)
        .transpose()?
        .unwrap_or_default();
    let total = response["total_results"]
        .as_u64()
        .ok_or("missing search_code total")?
        .checked_add(
            response["raw_match_count"]
                .as_u64()
                .unwrap_or(raw.len() as u64),
        )
        .ok_or("invalid search_code total")?;
    let returned = matches.len() + raw.len();
    let truncated = returned as u64 != total
        || matches
            .iter()
            .any(|hit| hit["matches_omitted"].as_u64().unwrap_or(0) > 0)
        || ["truncated", "has_more", "raw_has_more"]
            .iter()
            .any(|key| response[*key] == true)
        || response["total_relation"]
            .as_str()
            .is_some_and(|r| r != "eq");
    let dir = request.dir;
    let mut next = Vec::new();
    for row in &mut matches {
        let name = row["qualified_name"]
            .as_str()
            .ok_or("missing match identity")?;
        let symbol = matched_rust_symbol_name(row);
        if request.hints && next.len() < 3 {
            let display = symbol.as_deref().unwrap_or(name);
            let file = row["file"].as_str().unwrap_or_default();
            next.push(json!({
                "question":format!("What does {display} do in {file}?"),
                "argv":[SNIPPET,name,dir]
            }));
        }
        if let Some(symbol) = symbol {
            row["rust_candidate"] = Value::String(symbol);
        }
    }
    let mut data = json!({
        "query":request.query, "evidence_source":"cbm_search_code",
        "regex":request.regex, "file_pattern":request.file_pattern,
        "matches":matches, "raw_matches":raw, "total":total, "returned":returned,
        "truncated":truncated, "text_hits":response["total_grep_matches"],
        "freshness":compute_live_freshness_label(dir,&default_db_path(dir)),
    });
    if total == 0 && !truncated {
        data["empty_reason"] = json!("no_text_matches");
        let term = request
            .query
            .split(|c: char| !c.is_alphanumeric())
            .find(|s| !s.is_empty());
        if let Some(term) = term {
            next.push(json!({
                "question": format!("Which symbols contain {term}?"),
                "argv": ["search_workspace_code_graph", term, dir, "--format", "json"]
            }));
        }
    }
    if request.callers {
        attach_verified_rust_callers(&mut data, dir)?;
    }
    if request.hints {
        if data["freshness"] != "current" {
            next.insert(0,json!({"question":"Can I refresh the compiler evidence?","argv":["rebuild_workspace_code_graph",dir,"--strict"]}));
        } else if data["caller_status"] == "unresolved_definition" {
            next.push(json!({
                "question":"Which Rust definitions are indexed in this file?",
                "argv":["list_file_symbol_outline",matches[0]["file"],dir]
            }));
        } else if let [hit] = matches.as_slice()
            && !truncated
            && total == 1
            && let Some(symbol) = matched_rust_symbol_name(hit)
        {
            let (question, argv) = if data["caller_status"] == "resolved" {
                (
                    "Which calls hold a lock?",
                    json!([
                        "check_function_mir_hazards",
                        symbol,
                        dir,
                        "--file",
                        hit["file"],
                        "--kind",
                        "guard",
                        "--strict"
                    ]),
                )
            } else {
                (
                    "Who calls this function?",
                    json!([
                        "list_symbol_incoming_callers",
                        symbol,
                        dir,
                        "--file",
                        hit["file"],
                        "--strict"
                    ]),
                )
            };
            next.push(json!({"question":question,"argv":argv}));
        }
        data["next_questions"] = json!(next);
    }
    Ok(data)
}

pub fn run_source_navigation_command(verb: &str, args: &[String]) -> ExitCode {
    let request = match parse_source_navigation_args(verb, args) {
        Ok(req) => req,
        Err(msg) => {
            eprintln!("{msg}");
            return ExitCode::from(2);
        }
    };
    let project = match resolve_workspace_cbm_project(request.dir) {
        Ok(project) => project,
        Err(_) if request.strict && !default_db_path(request.dir).exists() => {
            return super::report_missing_strict_snapshot(request.dir, request.hints);
        }
        Err(msg) => {
            eprintln!("{msg}");
            return ExitCode::from(3);
        }
    };
    let result = read_source_tool_response(&request, &project).and_then(|mut data| {
        if verb == SEARCH {
            return build_search_navigation_result(&request, &data);
        }
        data["freshness"] = json!(compute_live_freshness_label(
            request.dir,
            &default_db_path(request.dir)
        ));
        data["evidence_source"] = json!("cbm_get_code_snippet");
        if !request.hints {
            return Ok(data);
        }
        if let Some(choices) = data["suggestions"].as_array() {
            data["next_questions"] = choices.iter().take(5).filter_map(|choice|{
                let name = choice["qualified_name"].as_str()?;
                Some(json!({"question":format!("Read {name}?"),"argv":[SNIPPET,name,request.dir]}))
            }).collect();
        } else if let Some(symbol) = matched_rust_symbol_name(&data) {
            data["next_questions"] = json!([{
                "question":format!("Who calls {symbol} in this build?"),
                "argv":["list_symbol_incoming_callers",symbol,request.dir,"--file",data["file_path"],"--strict"]
            }]);
        }
        Ok(data)
    });
    match result {
        Ok(data) => {
            let failed = request.strict && data["freshness"] != "current";
            write_json_response(data);
            if failed {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            }
        }
        Err(msg) => {
            eprintln!("{msg}");
            ExitCode::FAILURE
        }
    }
}

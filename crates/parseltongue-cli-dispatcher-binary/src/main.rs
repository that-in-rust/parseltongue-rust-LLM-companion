#![recursion_limit = "256"]
#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

mod cbm_bridge;
mod workspace_query_event_log;
mod workspace_source_query_navigation;

use parseltongue_core_row_types::{
    BuildConfigIdentityKey, DEFAULT_INDEX_COOLDOWN_SECS, EvidenceProvenanceKind,
    SnapshotFreshnessState, V2CooldownEvaluationResult, V2IndexMetadataRecord,
    V2WorkspaceIndexConfig,
};
use parseltongue_table_store_traits::{
    V2AdjacencyQueryPort, V2AdjacencyWritePort, V2StoreQueryError,
};
use parseltongue_v2_rustc_adapter::{
    RustAnalyzerExternalOverlay, RustcThirMirCollector, V2IndexedAdjacencyStore, V2QueryOptions,
    VendorTool, build_cli_guidance_payload, collect_workspace_rs_files,
    compute_manifest_max_mtime_ns, compute_workspace_file_stamp, evaluate_reindex_cooldown_gate,
    evaluate_workspace_metadata_freshness, execute_cfg_status_query, execute_diagnostics_query,
    execute_file_outline, execute_readonly_sql_json_bounded, execute_symbol_callees,
    execute_symbol_callers, execute_symbol_defs, execute_symbol_hazards, execute_symbol_impls,
    execute_symbol_refs, execute_unified_symbol_inspect_with_options, extract_build_ra_diagnostics,
    filter_workspace_only_edges, inspect_database_schema_json, inspect_database_schema_summary,
    materialize_workspace_trait_impls, merge_zero_call_macro_impls, read_current_rustc_version,
    read_optional_git_revision, read_snapshot_index_metadata, read_workspace_index_config,
    resolve_effective_cooldown_secs, resolve_vendor_binary_detailed, third_party_licenses_text,
    write_workspace_index_config,
};
use serde_json::{Value, json};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const SOP: &str = include_str!("../../../docs/parseltongue-sop/SOP.md");
const SOP_COMMAND: &str = "parseltongue show_agent_operating_guide";

/// Placeholder the adapter falls back to when no symbol hint is available; never shown to agents.
const GUIDANCE_PLACEHOLDER_SYMBOL: &str = "MyType";
/// Default row cap for focused query verbs (`0` = unbounded).
const DEFAULT_FOCUSED_VERB_LIMIT: usize = 20;
/// Default row cap for `parseltongue sql` (`0` = unbounded).
const DEFAULT_SQL_ROW_LIMIT: usize = 50;

/// Serialize a response verbatim. Guidance (`agent_sop`, `sop_reminder`, `example_queries`)
/// is attached only by `attach_cli_guidance` under the quiet hints policy (`REQ-RUST-253.1` D).
fn write_json_response(response: Value) {
    workspace_query_event_log::record_query_response_fields(&response);
    let _ = writeln!(io::stdout(), "{response}");
}

/// Quiet hints policy for read-only query commands (`REQ-RUST-253.1` D).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum HintsMode {
    /// Emit guidance only when the result is empty.
    OnEmpty,
    /// `--hints`: always emit guidance.
    Always,
    /// `--no-hints` or `PARSELTONGUE_HINTS=0`: never emit guidance.
    Never,
}

fn hints_disabled_by_env() -> bool {
    std::env::var("PARSELTONGUE_HINTS").is_ok_and(|v| v.trim() == "0")
}

fn resolve_hints_mode(
    hints_flag: bool,
    no_hints_flag: bool,
    env_disabled: bool,
) -> Result<HintsMode, String> {
    if hints_flag && no_hints_flag {
        return Err("--hints and --no-hints are mutually exclusive".to_string());
    }
    Ok(if no_hints_flag || env_disabled {
        HintsMode::Never
    } else if hints_flag {
        HintsMode::Always
    } else {
        HintsMode::OnEmpty
    })
}

fn should_emit_query_guidance(mode: HintsMode, result_is_empty: bool) -> bool {
    match mode {
        HintsMode::Always => true,
        HintsMode::Never => false,
        HintsMode::OnEmpty => result_is_empty,
    }
}

/// True when a JSON value holds at least one list row anywhere inside it.
fn json_contains_any_rows(value: &Value) -> bool {
    match value {
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => map.values().any(json_contains_any_rows),
        _ => false,
    }
}

/// Empty-result detection for capped-list responses: `{total}` / `{total_rows, row_count}`
/// envelopes win; otherwise the response is empty when none of `section_keys` holds a row.
fn query_response_is_empty(response: &Value, section_keys: &[&str]) -> bool {
    for count_key in ["total", "total_rows", "row_count"] {
        if let Some(count) = response.get(count_key).and_then(Value::as_u64) {
            return count == 0;
        }
    }
    !section_keys
        .iter()
        .any(|key| response.get(*key).is_some_and(json_contains_any_rows))
}

const INSPECT_SECTION_KEYS: [&str; 7] = [
    "definitions",
    "trait_impls",
    "calls",
    "mir_hazards",
    "diagnostics",
    "outline",
    "symbols",
];

fn usage_text() -> String {
    format!(
        "Parseltongue v{} — Rust Compiler-Grounded Graph & DuckDB Companion to Codebase Memory MCP

Usage (explicit four-word commands):
  parseltongue index_workspace_code_graph [WORKSPACE] [--features F1,F2] [--all-features] [--package PKG]
                                          [--tests | --no-tests | --all-targets] [--cooldown-secs 300] [--force] [--no-hints] [--strict]
      Index via CBM + rustc THIR/MIR + rust-analyzer LSIF/diagnostics -> <WORKSPACE>/.parseltongue/graph.duckdb
      --tests        also index lib-test and integration-test targets (default for a single-package
                     workspace or when --package is given; multi-crate workspaces default to --no-tests)
      --no-tests     index lib/bin targets only
      --all-targets  --tests plus bench targets
  parseltongue rebuild_workspace_code_graph [WORKSPACE] [FLAGS...]
      Manual immediate clean rebuild (bypasses cooldown; same flags as index_workspace_code_graph)
  parseltongue manage_workspace_index_config [--cooldown-secs N] [WORKSPACE]
      Show or persist per-repo index settings in <WORKSPACE>/.parseltongue/config.json (default cooldown: 300s)

Wide-map queries (Codebase Memory, auto-linked to workspace snapshot):
  parseltongue show_workspace_architecture_map [WORKSPACE] [--aspects A,B] [--path PREFIX] [--format tree|json]
      High-level workspace architecture summary via Codebase Memory
  parseltongue search_workspace_code_graph <PATTERN> [WORKSPACE] [--label L] [--file-pattern P] [--limit N] [--format tree|json]
      Find symbols by name pattern. For expressions and error messages, use source text search.
  parseltongue search_workspace_source_text <TEXT> [WORKSPACE] [--regex] [--file-pattern P] [--limit N] [--callers] [--strict]
      Search literal code and comments. --callers checks a unique Rust match against the current build.
  parseltongue show_symbol_source_snippet <QUALIFIED_NAME> [WORKSPACE] [--start-line N] [--max-lines N] [--strict]
      Read a search result using its qualified_name. Follow next_questions[].argv or use --no-hints.
  parseltongue trace_workspace_call_path <FUNCTION_NAME> [WORKSPACE] [--direction inbound|outbound|both] [--depth N] [--mode calls|data_flow] [--format tree|json]
      Trace multi-hop call or data-flow paths via Codebase Memory
  parseltongue run_codebase_memory_tool <TOOL> [ARGS...]
      Validated passthrough to codebase-memory-mcp cli (auto-injects --project when omitted)

Focused compiler-grounded queries (one section each, JSON with {{total, returned, truncated}}; --limit default {focused_limit}, 0 = unbounded):
{focused_verbs}
Summary card, SQL, schema, and agent guide:
  parseltongue show_session_query_history [WORKSPACE] [--session ID] [--limit N]
      Read recent local queries from .parseltongue/logs/. Set PARSELTONGUE_SESSION to group commands or PARSELTONGUE_LOG=0 to disable.
  parseltongue inspect_symbol_full_context <SYMBOL_OR_FILE> [--file PATH] [--sections defs,impls,calls,hazards,cfg,diag,outline] [--limit N]
                                           [--max-bytes N] [--workspace-only | --include-deps] [--full] [--hints | --no-hints] [WORKSPACE]
      Compact context card: --limit per section (default 5, 0 = unbounded), --max-bytes (default 8192),
      --workspace-only (default) hides dependency rows, --full lifts the per-section caps
  parseltongue run_readonly_sql_query \"<QUERY>\" [--limit N] [--format json|tsv] [--hints | --no-hints] [WORKSPACE]
      Read-only SQL against <WORKSPACE>/.parseltongue/graph.duckdb; --limit default {sql_limit} (0 = unbounded),
      JSON reports {{row_count, total_rows, truncated}}; tsv prints a header line plus tab-separated rows
  parseltongue show_duckdb_graph_schema [--json] [--hints | --no-hints] [WORKSPACE]
      Print DuckDB tables, views, columns, and enum values (text card, or JSON with --json)
  parseltongue show_agent_operating_guide [--install [--repo [DIR] | --global]]
      Read the embedded agent guide and worked CLI examples, or install it as an agent skill

Flags:
  --help, -h       Show this help
  --version, -V    Show Parseltongue and companion tool versions
  --licenses       Show third-party license attributions
  --strict         Require current compiler evidence (exit 1 for stale or failed builds, 3 for a missing snapshot)
  --hints          Always attach sop_reminder / example_queries / agent_sop to a query response
  --no-hints       Never attach guidance (same as PARSELTONGUE_HINTS=0)

Hints policy: guidance is attached to index/rebuild output and to empty query results only;
non-empty query responses stay quiet unless --hints is passed. WORKSPACE defaults to `.'.

Exit codes: 0 ok | 1 unrecovered build/tool failure | 2 malformed CLI/SQL | 3 not found | 4 DB/IO error
",
        env!("CARGO_PKG_VERSION"),
        focused_limit = DEFAULT_FOCUSED_VERB_LIMIT,
        sql_limit = DEFAULT_SQL_ROW_LIMIT,
        focused_verbs = focused_verbs_usage_block(),
    )
}

fn version_text() -> String {
    let cbm = resolve_vendor_binary_detailed(VendorTool::CodebaseMemoryMcp)
        .map_or_else(|| "missing".to_string(), |r| r.format_provenance_label());
    let ra = resolve_vendor_binary_detailed(VendorTool::RustAnalyzer)
        .map_or_else(|| "missing".to_string(), |r| r.format_provenance_label());
    format!(
        "parseltongue {} (codebase-memory-mcp: {cbm}, rust-analyzer: {ra})\n",
        env!("CARGO_PKG_VERSION"),
    )
}

fn default_db_path(dir: &Path) -> PathBuf {
    dir.join(".parseltongue").join("graph.duckdb")
}

fn report_missing_strict_snapshot(dir: &Path, hints: bool) -> ExitCode {
    let mut response = json!({
        "freshness": "unavailable",
        "empty_reason": "snapshot_not_found"
    });
    if hints {
        response["next_questions"] = json!([{
            "question": "Can I index this workspace?",
            "argv": ["index_workspace_code_graph", dir, "--strict"]
        }]);
    }
    write_json_response(response);
    ExitCode::from(3)
}

fn isolated_cargo_target_dir(workspace_root: &Path) -> PathBuf {
    if let Ok(override_dir) = std::env::var("PARSELTONGUE_TARGET_DIR") {
        let trimmed = override_dir.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    let canonical = workspace_root
        .canonicalize()
        .unwrap_or_else(|_| workspace_root.to_path_buf());
    let mut hasher = DefaultHasher::new();
    canonical.hash(&mut hasher);
    let digest = hasher.finish();
    std::env::var_os("HOME")
        .map(|home| {
            PathBuf::from(home)
                .join(".cache")
                .join("parseltongue")
                .join("target")
                .join(format!("{digest:016x}"))
        })
        .unwrap_or_else(|| std::env::temp_dir().join(format!("parseltongue-target-{digest:016x}")))
}

fn ensure_parseltongue_gitignore(dir: &Path) -> io::Result<()> {
    let pt_dir = dir.join(".parseltongue");
    std::fs::create_dir_all(&pt_dir)?;
    let gitignore = pt_dir.join(".gitignore");
    if !gitignore.exists() {
        std::fs::write(gitignore, "*\n")?;
    }
    Ok(())
}

/// Pick a real indexed symbol for example queries so guidance never shows a placeholder.
fn load_snapshot_symbol_hint(db_path: &Path) -> Option<String> {
    let doc = execute_readonly_sql_json_bounded(
        db_path,
        "SELECT owner_short FROM v2_call_edges WHERE owner_short <> '' ORDER BY file_path, line_start, owner_short LIMIT 1",
        Some(1),
    )
    .ok()?;
    doc["rows"][0]["owner_short"].as_str().map(str::to_string)
}

/// Attach `agent_sop`, `sop_reminder`, and `example_queries`. Callers decide *whether* guidance
/// is due (index/reindex, empty results, `--hints`); `no_hints` is the hard off switch.
fn attach_cli_guidance(
    payload: &mut Value,
    no_hints: bool,
    db_path: &Path,
    available_features: &[String],
    inactive_code_files: &[String],
    symbol_hint: Option<&str>,
    file_hint: Option<&str>,
) {
    if no_hints {
        return;
    }
    let snapshot_symbol = match symbol_hint {
        Some(_) => None,
        None => load_snapshot_symbol_hint(db_path),
    };
    let effective_symbol = symbol_hint.or(snapshot_symbol.as_deref());
    let mut guidance = build_cli_guidance_payload(
        available_features,
        inactive_code_files,
        effective_symbol,
        file_hint,
    );
    if effective_symbol.is_none() {
        // No real symbol to anchor on: drop placeholder-based examples instead of printing them.
        guidance
            .example_queries
            .retain(|q| !q.contains(GUIDANCE_PLACEHOLDER_SYMBOL));
    }
    payload["agent_sop"] = Value::from(SOP_COMMAND);
    payload["sop_reminder"] = Value::from(guidance.sop_reminder);
    payload["example_queries"] = json!(guidance.example_queries);
}

fn load_snapshot_guidance_context(db_path: &Path) -> (Vec<String>, Vec<String>) {
    let Ok(meta_rows) = read_snapshot_index_metadata(db_path) else {
        return (Vec::new(), Vec::new());
    };
    let mut features: Vec<String> = Vec::new();
    let mut inactive: Vec<String> = Vec::new();
    for m in meta_rows {
        if let Ok(fs) = serde_json::from_str::<Vec<String>>(&m.available_features_json) {
            features.extend(fs);
        }
        if let Ok(files) = serde_json::from_str::<Vec<String>>(&m.inactive_code_files_json) {
            inactive.extend(files);
        }
    }
    features.sort();
    features.dedup();
    inactive.sort();
    inactive.dedup();
    (features, inactive)
}

fn normalize_features_csv(features: &[String]) -> String {
    if features.is_empty() {
        return String::new();
    }
    let mut sorted: Vec<&str> = features.iter().map(String::as_str).collect();
    sorted.sort_unstable();
    sorted.dedup();
    sorted.join(",")
}

fn current_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

fn compute_live_freshness_label(dir: &Path, db_path: &Path) -> &'static str {
    let Ok(live_stamp) = compute_workspace_file_stamp(dir) else {
        return SnapshotFreshnessState::Unavailable.as_str();
    };
    let Ok(records) = read_snapshot_index_metadata(db_path) else {
        return SnapshotFreshnessState::Unavailable.as_str();
    };
    evaluate_workspace_metadata_freshness(&records, &live_stamp).as_str()
}

struct ParsedIndexArgs {
    strict: bool,
    dir: PathBuf,
    features: Vec<String>,
    all_features: bool,
    packages: Vec<String>,
    force: bool,
    ra_timeout_secs: u64,
    cooldown_secs: Option<u64>,
    no_hints: bool,
    target_selection: IndexTargetSelection,
}

/// Explicit `--tests` / `--no-tests` / `--all-targets` request (`REQ-RUST-254.1` B).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct IndexTargetSelection {
    tests: bool,
    no_tests: bool,
    all_targets: bool,
}

/// Conservative `include_tests` default: explicit flags win; otherwise test targets are indexed
/// only for single-package workspaces or when `--package` narrows the build.
fn resolve_include_tests_default(
    selection: IndexTargetSelection,
    has_explicit_package: bool,
    workspace_package_count: usize,
) -> bool {
    if selection.tests || selection.all_targets {
        true
    } else if selection.no_tests {
        false
    } else {
        has_explicit_package || workspace_package_count <= 1
    }
}

fn parse_index_args(args: &[String], force_default: bool) -> Result<ParsedIndexArgs, String> {
    let mut strict = false;
    let mut dir: Option<PathBuf> = None;
    let mut features: Vec<String> = Vec::new();
    let mut all_features = false;
    let mut packages: Vec<String> = Vec::new();
    let mut force = force_default;
    let mut ra_timeout_secs: u64 = 60;
    let mut cooldown_secs: Option<u64> = None;
    let mut no_hints = false;
    let mut target_selection = IndexTargetSelection::default();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--strict" => {
                strict = true;
                i += 1;
            }
            "--tests" => {
                target_selection.tests = true;
                i += 1;
            }
            "--no-tests" => {
                target_selection.no_tests = true;
                i += 1;
            }
            "--all-targets" => {
                target_selection.all_targets = true;
                i += 1;
            }
            "--features" => {
                let Some(val) = args.get(i + 1) else {
                    return Err("missing value for --features".to_string());
                };
                if val.trim().is_empty() || val.split(',').any(|part| part.trim().is_empty()) {
                    return Err("empty feature name for --features".into());
                }
                features.extend(
                    val.split(',')
                        .flat_map(str::split_whitespace)
                        .map(String::from),
                );
                i += 2;
            }
            "--all-features" => {
                all_features = true;
                i += 1;
            }
            "--package" | "-p" => {
                let Some(val) = args.get(i + 1) else {
                    return Err("missing value for --package".to_string());
                };
                packages.push(val.trim().to_string());
                i += 2;
            }
            "--force" => {
                force = true;
                i += 1;
            }
            "--ra-timeout-secs" => {
                let Some(val) = args.get(i + 1) else {
                    return Err("missing value for --ra-timeout-secs".to_string());
                };
                ra_timeout_secs = val
                    .parse::<u64>()
                    .map_err(|_| format!("invalid --ra-timeout-secs value: {val}"))?;
                i += 2;
            }
            "--cooldown-secs" => {
                let Some(val) = args.get(i + 1) else {
                    return Err("missing value for --cooldown-secs".to_string());
                };
                cooldown_secs = Some(
                    val.parse::<u64>()
                        .map_err(|_| format!("invalid --cooldown-secs value: {val}"))?,
                );
                i += 2;
            }
            "--no-hints" => {
                no_hints = true;
                i += 1;
            }
            arg if arg.starts_with('-') => {
                return Err(format!("unknown option for index: {arg}"));
            }
            positional => {
                if dir.is_some() {
                    return Err(format!("unexpected extra argument for index: {positional}"));
                }
                dir = Some(PathBuf::from(positional));
                i += 1;
            }
        }
    }
    if target_selection.no_tests && (target_selection.tests || target_selection.all_targets) {
        return Err("--no-tests cannot be combined with --tests or --all-targets".to_string());
    }
    Ok(ParsedIndexArgs {
        strict,
        dir: dir.unwrap_or_else(|| PathBuf::from(".")),
        features,
        all_features,
        packages,
        force,
        ra_timeout_secs,
        cooldown_secs,
        no_hints,
        target_selection,
    })
}

fn is_non_target_source_path(file_path: &str) -> bool {
    let norm = file_path.replace('\\', "/");
    let norm = norm.strip_prefix("./").unwrap_or(&norm);
    norm == "build.rs"
        || norm.ends_with("/build.rs")
        || norm.starts_with("tests/")
        || norm.contains("/tests/")
        || norm.starts_with("benches/")
        || norm.contains("/benches/")
        || norm.starts_with("examples/")
        || norm.contains("/examples/")
}

fn analyzer_coverage(features: &[String]) -> &'static str {
    if features.is_empty() {
        "ok"
    } else {
        "default_features_only"
    }
}

// Compiler shards coexist, but v2_diagnostics belongs to just one attempt.
// Switch the shared rows and their provenance together, retaining compiler edges.
fn refresh_cached_diagnostics(
    output_path: &Path,
    workspace_root: &Path,
    timeout: std::time::Duration,
    features: &[String],
    cached: &V2IndexMetadataRecord,
) -> Result<&'static str, V2StoreQueryError> {
    let extracted = extract_build_ra_diagnostics(workspace_root, timeout, features)?;
    let status = if extracted.timed_out {
        "timed_out"
    } else {
        analyzer_coverage(features)
    };
    let mut store = V2IndexedAdjacencyStore::load_indexed_dataset_snapshot(output_path)?;
    let now_ms = current_epoch_ms();
    store.set_ra_diagnostics(extracted.diagnostics);
    store.upsert_index_metadata_record(V2IndexMetadataRecord {
        indexed_at_epoch_ms: now_ms,
        index_attempt_id: format!("attempt-{now_ms}"),
        ra_diagnostics_status: status.into(),
        ra_lsif_status: analyzer_coverage(features).into(),
        ..cached.clone()
    });
    store.persist_indexed_dataset_snapshot(output_path)?;
    Ok(status)
}

fn run_index_command(args: &[String], clean_reindex: bool) -> ExitCode {
    let parsed = match parse_index_args(args, clean_reindex) {
        Ok(parsed) => parsed,
        Err(msg) => {
            let _ = writeln!(io::stderr(), "{msg}\n{}", usage_text());
            return ExitCode::from(2);
        }
    };
    let workspace_root = parsed.dir;
    workspace_query_event_log::record_query_workspace_path(&workspace_root);
    let features = parsed.features;
    let all_features = parsed.all_features;
    let packages = parsed.packages;
    let force = parsed.force;
    let ra_timeout_secs = parsed.ra_timeout_secs;
    let persisted_config = read_workspace_index_config(&workspace_root).ok().flatten();
    let cooldown_secs =
        resolve_effective_cooldown_secs(parsed.cooldown_secs, persisted_config.as_ref());
    let no_hints = parsed.no_hints || hints_disabled_by_env();
    let target_selection = parsed.target_selection;
    if !workspace_root.exists() {
        let _ = writeln!(
            io::stderr(),
            "workspace directory not found: {}",
            workspace_root.display()
        );
        return ExitCode::from(3);
    }
    if let Err(err) = ensure_parseltongue_gitignore(&workspace_root) {
        let _ = writeln!(
            io::stderr(),
            "failed creating .parseltongue directory: {err}"
        );
        return ExitCode::from(4);
    }

    let output_path = default_db_path(&workspace_root);
    let target_dir = isolated_cargo_target_dir(&workspace_root);
    let start = Instant::now();
    let collector = RustcThirMirCollector::new(&workspace_root, &target_dir);
    if let Err(err) = collector.validate_workspace_features(&features, &packages) {
        let _ = writeln!(io::stderr(), "{err}");
        return ExitCode::from(2);
    }
    let available_features = collector.discover_workspace_features().unwrap_or_default();
    let effective_features = if all_features {
        available_features.clone()
    } else {
        features.clone()
    };
    let features_csv = normalize_features_csv(&effective_features);
    let indexed_packages_csv = {
        let mut pkgs = packages.clone();
        pkgs.sort();
        pkgs.dedup();
        pkgs.join(",")
    };
    let live_stamp = compute_workspace_file_stamp(&workspace_root).ok();
    let live_manifest_mtime_ns = compute_manifest_max_mtime_ns(&workspace_root);
    let rustc_version = read_current_rustc_version();

    let all_discovered =
        match collector.discover_all_workspace_targets(&effective_features, &packages) {
            Ok(d) => d,
            Err(err) => {
                let _ = writeln!(io::stderr(), "{err}");
                return ExitCode::from(1);
            }
        };
    let workspace_package_count = collector.workspace_package_count().unwrap_or_else(|_| {
        all_discovered
            .iter()
            .filter_map(|t| t.spec.package_name.as_deref())
            .collect::<std::collections::BTreeSet<_>>()
            .len()
    });
    let include_tests = resolve_include_tests_default(
        target_selection,
        !packages.is_empty(),
        workspace_package_count,
    );
    let all_targets = target_selection.all_targets;
    let (targets, mut target_coverage) = parseltongue_v2_rustc_adapter::select_targets_for_index(
        &all_discovered,
        include_tests,
        all_targets,
        &effective_features,
        false,
    );
    let targets_skipped = target_coverage
        .iter()
        .filter(|e| e.status.starts_with("skipped"))
        .count();
    let ra_timeout = std::time::Duration::from_secs(ra_timeout_secs);

    if !force
        && output_path.exists()
        && let Some(ref stamp) = live_stamp
        && let Ok(meta_rows) = read_snapshot_index_metadata(&output_path)
        && let Some(latest) = meta_rows.iter().max_by_key(|m| m.indexed_at_epoch_ms)
        && let Some(existing_meta) = meta_rows.iter().find(|m| {
            m.features_csv == features_csv
                && m.indexed_packages_csv == indexed_packages_csv
                && m.include_tests == include_tests
                && m.rustc_version == rustc_version
                && parseltongue_v2_rustc_adapter::target_coverage_entries_from_json(
                    &m.target_coverage_json,
                ) == target_coverage
        })
    {
        let unchanged = &existing_meta.file_stamp == stamp;
        let cooldown = evaluate_reindex_cooldown_gate(
            Some(existing_meta),
            stamp,
            live_manifest_mtime_ns,
            current_epoch_ms(),
            cooldown_secs,
            force,
            Vec::new(),
        );
        // Cooldown skips retain the last attempt's diagnostics. Do not mix a
        // fresh extraction with stale compiler or analyzer facts.
        let refresh = unchanged && latest.features_csv != features_csv;
        if existing_meta.freshness == SnapshotFreshnessState::Current
            && (unchanged || matches!(cooldown, V2CooldownEvaluationResult::SkipCooldown { .. }))
            && (!refresh || (latest.file_stamp == *stamp && latest.ra_lsif_status != "unavailable"))
        {
            let (diagnostics_status, lsif_status) = if refresh {
                match refresh_cached_diagnostics(
                    &output_path,
                    &workspace_root,
                    ra_timeout,
                    &effective_features,
                    existing_meta,
                ) {
                    Ok(status) => (status, analyzer_coverage(&effective_features)),
                    Err(err) => return report_query_error(&err),
                }
            } else {
                (
                    latest.ra_diagnostics_status.as_str(),
                    latest.ra_lsif_status.as_str(),
                )
            };
            let elapsed_ms = start.elapsed().as_millis() as u64;
            let inactive: Vec<String> =
                serde_json::from_str(&existing_meta.inactive_code_files_json).unwrap_or_default();
            let mut payload = json!({
                "workspace_root": workspace_root.display().to_string(),
                "output_db_path": output_path.display().to_string(),
                "features": features_csv,
                "available_features": available_features,
                "reused": true,
                "indexed_packages": packages,
                "include_tests": include_tests,
                "all_targets": all_targets,
                "targets_discovered": targets.len(),
                "targets_skipped": targets_skipped,
                "rustc_status": if unchanged { "ok" } else { "stale" },
                "ra_lsif_status": lsif_status,
                "ra_diagnostics_refreshed": refresh,
                "diagnostic_features_csv": if refresh { &features_csv } else { &latest.features_csv },
                "ra_diagnostics_status": diagnostics_status,
                "ra_diagnostics_timed_out": diagnostics_status == "timed_out",
                "cooldown_skipped": !unchanged,
                "freshness": evaluate_workspace_metadata_freshness(&meta_rows, stamp).as_str(),
                "cbm_indexed": existing_meta.cbm_indexed,
                "cbm_project_name": existing_meta.cbm_project_name,
                "elapsed_ms": elapsed_ms,
            });
            if let V2CooldownEvaluationResult::SkipCooldown {
                age_secs,
                next_reindex_in_secs,
                ..
            } = cooldown
            {
                let modified_files: Vec<_> = collect_workspace_rs_files(&workspace_root)
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|file| {
                        workspace_root
                            .join(file)
                            .metadata()
                            .and_then(|meta| meta.modified())
                            .ok()
                            .and_then(|mtime| mtime.duration_since(UNIX_EPOCH).ok())
                            .is_some_and(|mtime| {
                                mtime.as_nanos() > existing_meta.file_stamp.max_mtime_ns
                            })
                    })
                    .collect();

                payload["age_secs"] = json!(age_secs);
                payload["next_reindex_in_secs"] = json!(next_reindex_in_secs);
                payload["modified_files"] = json!(modified_files);
                if !no_hints {
                    payload["hint"] = json!(
                        "Run parseltongue rebuild_workspace_code_graph (or index_workspace_code_graph --force) to bypass the cooldown immediately."
                    );
                }
            }
            attach_cli_guidance(
                &mut payload,
                no_hints,
                &output_path,
                &available_features,
                &inactive,
                None,
                inactive.first().map(String::as_str),
            );
            return emit_index_build_result(payload, parsed.strict);
        }
    }

    let had_existing_snapshot = output_path.exists();
    let mut store = if !clean_reindex && had_existing_snapshot {
        V2IndexedAdjacencyStore::load_indexed_dataset_snapshot(&output_path)
            .unwrap_or_else(|_| V2IndexedAdjacencyStore::new())
    } else {
        V2IndexedAdjacencyStore::new()
    };

    store.prepare_target_snapshot_update(
        &features_csv,
        &target_coverage,
        include_tests,
        live_stamp.as_ref(),
    );
    let mut targets_succeeded = 0usize;
    let mut targets_ra_overlay = 0usize;
    let mut targets_failed = Vec::new();
    let mut level1_calls = 0usize;
    let mut level1_ra_overlay_edges = 0usize;
    let mut level2_implicit_try = 0usize;
    let mut level2_mir_lifecycle = 0usize;

    let mut ra_sample_diagnostics: Vec<String> = Vec::new();
    let mut ra_version: Option<String> = None;
    let mut ra_fallback_error: Option<String> = None;

    let (cbm_outcome, ra_enrichment_res, ra_diag_res) = std::thread::scope(|scope| {
        let ws_ref = &workspace_root;
        let cbm_handle = scope.spawn(move || {
            let _ = writeln!(io::stderr(), "[cbm] indexing {}", ws_ref.display());
            let res = cbm_bridge::run_cbm_index_step(ws_ref);
            let _ = writeln!(io::stderr(), "[cbm] done (indexed={})", res.indexed);
            res
        });
        let ra_enrich_handle = scope.spawn(move || {
            let _ = writeln!(io::stderr(), "[ra-lsif] enriching semantic symbols/refs");
            let res = parseltongue_v2_rustc_adapter::extract_workspace_semantic_enrichment(ws_ref);
            if let Ok(ref ok) = res {
                let _ = writeln!(
                    io::stderr(),
                    "[ra-lsif] done (symbols={}, refs={})",
                    ok.symbols.len(),
                    ok.references.len()
                );
            }
            res
        });
        let selected_features = &effective_features;
        let ra_diag_handle = scope.spawn(move || {
            let _ = writeln!(io::stderr(), "[ra-diag] extracting workspace diagnostics");
            let res = extract_build_ra_diagnostics(ws_ref, ra_timeout, selected_features);
            if let Ok(ref ok) = res {
                let _ = writeln!(
                    io::stderr(),
                    "[ra-diag] done (diagnostics={}, timed_out={})",
                    ok.diagnostics.len(),
                    ok.timed_out
                );
            }
            res
        });

        let total_targets = targets.len();
        for (idx, spec) in targets.iter().enumerate() {
            let _ = writeln!(
                io::stderr(),
                "[{}/{}] {}",
                idx + 1,
                total_targets,
                spec.build_config_label
            );
            let crate_name = spec.package_name.as_deref().unwrap_or("workspace");
            let build_cfg = BuildConfigIdentityKey(spec.build_config_label.clone());
            let l1 = collector.collect_level1_thir_calls(std::slice::from_ref(spec));
            let l2_try = collector.collect_level2_implicit_try(std::slice::from_ref(spec));
            let l2_mir = collector.collect_level2_mir_lifecycle(std::slice::from_ref(spec));
            match (l1, l2_try, l2_mir) {
                (Ok(r1), Ok(r2), Ok(r3)) => {
                    let r1 = filter_workspace_only_edges(r1);
                    targets_succeeded += 1;
                    level1_calls += r1.len();
                    level2_implicit_try += r2.len();
                    level2_mir_lifecycle += r3.len();
                    let mut combined = r1;
                    combined.extend(r2);
                    combined.extend(r3);
                    let _ = store.replace_build_config_edges(&build_cfg, crate_name, combined);
                }
                (e1, e2, e3) => {
                    let err_detail = e1
                        .err()
                        .or_else(|| e2.err())
                        .or_else(|| e3.err())
                        .map(|e| e.to_string())
                        .unwrap_or_else(|| "unknown rustc collection error".to_string());

                    // An overlay supplies partial evidence, never a successful compiler build.
                    parseltongue_v2_rustc_adapter::mark_target_coverage_failed(
                        &mut target_coverage,
                        &spec.build_config_label,
                        &err_detail,
                    );
                    targets_failed.push(format!("{}: {err_detail}", spec.build_config_label));
                    store.mark_shard_as_prior_build(&build_cfg, crate_name);
                }
            }
        }

        if !targets_failed.is_empty() {
            let overlay = RustAnalyzerExternalOverlay::new()
                .collect_workspace_overlay_calls(
                    &workspace_root,
                    &BuildConfigIdentityKey("ra-overlay".into()),
                )
                .and_then(|extracted| {
                    ra_version = Some(extracted.rust_analyzer_version);
                    collector.group_failed_overlay_calls(extracted.edges, &target_coverage)
                });
            match overlay {
                Ok(mut grouped) => {
                    // One workspace LSIF pass, at most one shard per failed package.
                    for failed in target_coverage.iter().filter(|entry| {
                        entry.status == parseltongue_v2_rustc_adapter::TARGET_STATUS_FAILED
                    }) {
                        let Some(mut edges) = grouped.remove(&failed.package) else {
                            continue;
                        };
                        let cfg = BuildConfigIdentityKey(format!(
                            "ra-overlay:{}",
                            failed.build_config_key
                        ));
                        for edge in &mut edges {
                            edge.build_config = cfg.clone();
                        }
                        match store.replace_build_config_edges(&cfg, &failed.package, edges) {
                            Ok(count) => {
                                targets_ra_overlay += 1;
                                level1_ra_overlay_edges += count;
                            }
                            Err(err) => ra_fallback_error = Some(err.to_string()),
                        }
                    }
                }
                Err(err) => ra_fallback_error = Some(err.to_string()),
            }
        }

        let cbm_out = cbm_handle
            .join()
            .unwrap_or_else(|_| cbm_bridge::CbmIndexOutcome {
                indexed: false,
                project_name: None,
                nodes: None,
                edges: None,
                error: Some("codebase-memory-mcp thread panicked".to_string()),
            });
        let ra_out = ra_enrich_handle.join().ok().and_then(Result::ok);
        let diag_out = ra_diag_handle.join().ok().and_then(Result::ok);
        (cbm_out, ra_out, diag_out)
    });

    let cbm_indexed = cbm_outcome.indexed;
    let cbm_project_name = cbm_outcome.project_name.clone();
    let cbm_nodes = cbm_outcome.nodes;
    let cbm_edges = cbm_outcome.edges;
    let cbm_error = cbm_outcome.error;
    let mut ra_symbols_indexed = 0usize;
    let mut ra_references_indexed = 0usize;
    let ra_coverage = analyzer_coverage(&effective_features);
    let ra_lsif_status = if let Some(enriched) = ra_enrichment_res {
        if ra_version.is_none() && !enriched.rust_analyzer_version.is_empty() {
            ra_version = Some(enriched.rust_analyzer_version);
        }
        ra_symbols_indexed = enriched.symbols.len();
        ra_references_indexed = enriched.references.len();
        store.set_ra_semantic_enrichment(enriched.symbols, enriched.references);
        ra_coverage.to_string()
    } else {
        "unavailable".to_string()
    };

    let mut ra_diagnostics_indexed = 0usize;
    let mut ra_diagnostics_timed_out = false;
    let ra_diagnostics_status = if let Some(diag_ext) = ra_diag_res {
        ra_diagnostics_timed_out = diag_ext.timed_out;
        ra_diagnostics_indexed = diag_ext.diagnostics.len();
        if !targets_failed.is_empty() {
            ra_sample_diagnostics =
                parseltongue_v2_rustc_adapter::sample_workspace_diagnostic_messages(
                    &diag_ext.diagnostics,
                );
        }
        store.set_ra_diagnostics(diag_ext.diagnostics);
        if ra_diagnostics_timed_out {
            "timed_out".to_string()
        } else {
            ra_coverage.to_string()
        }
    } else {
        "unavailable".to_string()
    };

    let rustc_diagnostics_indexed = if !targets_failed.is_empty() {
        let rustc_diags =
            collector.collect_rustc_json_diagnostics(&effective_features, &packages, all_features);
        let count = rustc_diags.len();
        store.append_diagnostic_records(rustc_diags);
        count
    } else {
        0
    };

    // Drop stale feature shards only AFTER current-target compilation succeeds (REQ-RUST-232.3)
    let dropped_stale_feature_shards = if !clean_reindex && targets_succeeded > 0 {
        if let Some(ref stamp) = live_stamp {
            store.drop_stale_feature_shards(stamp, &features_csv)
        } else {
            Vec::new()
        }
    } else {
        Vec::new()
    };

    let feature_coverage = collector.feature_coverage_json(&target_coverage, &all_discovered);
    let rs_files = collect_workspace_rs_files(&workspace_root).unwrap_or_default();
    let inactive_code_files = collector.inactive_member_files(
        rs_files
            .into_iter()
            .filter(|path| !is_non_target_source_path(path)),
        &feature_coverage,
    );
    let inactive_code_files_json =
        serde_json::to_string(&inactive_code_files).unwrap_or_else(|_| "[]".to_string());

    let mut trait_impls = materialize_workspace_trait_impls(
        &workspace_root,
        store.all_edges(),
        store.ra_symbol_records(),
        store.ra_reference_records(),
    );
    merge_zero_call_macro_impls(
        &mut trait_impls,
        &collector.collect_cached_thir_impl_items(),
    );
    let trait_impls_indexed = trait_impls.len();
    store.set_trait_impls(trait_impls);

    if let Some(ref err) = cbm_error {
        let _ = writeln!(io::stderr(), "warning: {err}");
    }

    if let Some(ref ra_err) = ra_fallback_error {
        let _ = writeln!(
            io::stderr(),
            "rust-analyzer fallback failed: {ra_err}\nInstall rust-analyzer (`rustup component add rust-analyzer`) or set PARSELTongue_RA_BIN."
        );
    }

    let now_ms = current_epoch_ms();
    let coverage = store.query_build_coverage_summary().unwrap_or_default();
    let targets_prior_preserved = coverage
        .iter()
        .filter(|row| row.evidence_source == EvidenceProvenanceKind::PriorBuildSnapshot)
        .count();
    let rustc_status = match (targets_succeeded, targets_failed.is_empty()) {
        (0, false) => "failed",
        (0, true) => "unavailable",
        (_, false) => "partial",
        (_, true) => "ok",
    };
    let snapshot_freshness =
        if targets_succeeded > 0 && targets_failed.is_empty() && targets_prior_preserved == 0 {
            SnapshotFreshnessState::Current
        } else if targets_prior_preserved > 0 || targets_succeeded > 0 || targets_ra_overlay > 0 {
            SnapshotFreshnessState::Stale
        } else {
            SnapshotFreshnessState::Unavailable
        };
    let should_persist = targets_succeeded > 0
        || targets_ra_overlay > 0
        || targets_prior_preserved > 0
        || rustc_diagnostics_indexed > 0
        || ra_diagnostics_indexed > 0;
    let post_stamp = compute_workspace_file_stamp(&workspace_root)
        .ok()
        .or(live_stamp);
    let post_manifest_mtime_ns = compute_manifest_max_mtime_ns(&workspace_root);
    if should_persist && let Some(stamp) = post_stamp {
        store.upsert_index_metadata_record(V2IndexMetadataRecord {
            features_csv: features_csv.clone(),
            file_stamp: stamp,
            rustc_version,
            git_rev: read_optional_git_revision(&workspace_root),
            index_attempt_id: format!("attempt-{now_ms}"),
            indexed_at_epoch_ms: now_ms,
            cbm_indexed,
            freshness: snapshot_freshness,
            available_features_json: serde_json::to_string(&available_features)
                .unwrap_or_else(|_| "[]".to_string()),
            indexed_packages_csv: indexed_packages_csv.clone(),
            cbm_project_name: cbm_project_name.clone(),
            ra_lsif_status: ra_lsif_status.clone(),
            ra_diagnostics_status: ra_diagnostics_status.clone(),
            manifest_mtime_ns: post_manifest_mtime_ns.max(live_manifest_mtime_ns),
            inactive_code_files_json: inactive_code_files_json.clone(),
            target_coverage_json: feature_coverage,
            effective_features_json: serde_json::to_string(&effective_features)
                .unwrap_or_else(|_| "[]".to_string()),
            include_tests,
        });
    }

    if should_persist && let Err(err) = store.persist_indexed_dataset_snapshot(&output_path) {
        let _ = writeln!(io::stderr(), "{err}");
        return ExitCode::from(4);
    }

    let elapsed_ms = start.elapsed().as_millis() as u64;
    let level2_status = if targets_ra_overlay == 0 && targets_failed.is_empty() {
        "complete"
    } else if targets_succeeded > 0 {
        "partial_unavailable"
    } else {
        "unavailable"
    };
    let build_coverage_json: Vec<Value> = coverage
        .iter()
        .map(|c| {
            json!({
                "build_config": c.build_config.as_str(),
                "crate_name": c.crate_name,
                "edge_count": c.edge_count,
                "evidence_source": c.evidence_source.as_str(),
            })
        })
        .collect();
    let mut payload = json!({
        "workspace_root": workspace_root.display().to_string(),
        "output_db_path": output_path.display().to_string(),
        "features": features_csv,
        "available_features": available_features,
        "indexed_packages": packages,
        "include_tests": include_tests,
        "all_targets": all_targets,
        "inactive_code_files": inactive_code_files,
        "dropped_stale_feature_shards": dropped_stale_feature_shards,
        "rustc_diagnostics_indexed": rustc_diagnostics_indexed,
        "ra_lsif_status": ra_lsif_status,
        "ra_diagnostics_status": ra_diagnostics_status,
        "reused": false,
        "cooldown_skipped": false,
        "freshness": snapshot_freshness.as_str(),
        "cbm_indexed": cbm_indexed,
        "cbm_project_name": cbm_project_name,
        "cbm_nodes": cbm_nodes,
        "cbm_edges": cbm_edges,
        "cbm_error": cbm_error,
        "targets_discovered": targets.len(),
        "targets_skipped": targets_skipped,
        "rustc_status": rustc_status,
        "targets_succeeded": targets_succeeded,
        "targets_ra_overlay": targets_ra_overlay,
        "targets_prior_preserved": targets_prior_preserved,
        "targets_failed": targets_failed,
        "level1_calls": level1_calls,
        "level1_ra_overlay_edges": level1_ra_overlay_edges,
        "level2_implicit_try": level2_implicit_try,
        "level2_mir_lifecycle": level2_mir_lifecycle,
        "level2_status": level2_status,
        "rust_analyzer_version": ra_version,
        "trait_impls_indexed": trait_impls_indexed,
        "ra_symbols_indexed": ra_symbols_indexed,
        "ra_references_indexed": ra_references_indexed,
        "ra_diagnostics_indexed": ra_diagnostics_indexed,
        "ra_diagnostics_timed_out": ra_diagnostics_timed_out,
        "ra_fallback_error": ra_fallback_error,
        "ra_diagnostics_count": ra_diagnostics_indexed,
        "ra_sample_diagnostics": ra_sample_diagnostics,
        "build_coverage": build_coverage_json,
        "elapsed_ms": elapsed_ms,
    });
    attach_cli_guidance(
        &mut payload,
        no_hints,
        &output_path,
        &available_features,
        &inactive_code_files,
        None,
        inactive_code_files.first().map(String::as_str),
    );
    let status = emit_index_build_result(payload, parsed.strict);
    if targets_succeeded == 0 && targets_ra_overlay == 0 {
        ExitCode::from(1)
    } else {
        status
    }
}

fn emit_index_build_result(payload: Value, strict: bool) -> ExitCode {
    let current = payload["freshness"] == "current" && payload["rustc_status"] == "ok";
    write_json_response(payload);
    if strict && !current {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn map_store_error_exit_code(err: &V2StoreQueryError) -> ExitCode {
    match err {
        V2StoreQueryError::DatasetNotFound { .. } => ExitCode::from(3),
        V2StoreQueryError::ParseFailure { .. } | V2StoreQueryError::InvalidRequest { .. } => {
            ExitCode::from(2)
        }
        V2StoreQueryError::IoFailure { .. } | V2StoreQueryError::ProducerCommandFailure { .. } => {
            ExitCode::from(4)
        }
    }
}

/// Split `[--hints] [--no-hints]` handling shared by every read-only query command.
#[derive(Default)]
struct HintFlags {
    hints: bool,
    no_hints: bool,
}

impl HintFlags {
    /// Consume `--hints` / `--no-hints`; returns `true` when `arg` was one of them.
    fn consume(&mut self, arg: &str) -> bool {
        match arg {
            "--hints" => self.hints = true,
            "--no-hints" => self.no_hints = true,
            _ => return false,
        }
        true
    }

    fn resolve(&self) -> Result<HintsMode, String> {
        resolve_hints_mode(self.hints, self.no_hints, hints_disabled_by_env())
    }
}

fn take_flag_value<'a>(args: &'a [String], idx: usize, flag: &str) -> Result<&'a str, String> {
    args.get(idx + 1)
        .map(String::as_str)
        .filter(|value| !value.starts_with("--"))
        .ok_or_else(|| format!("missing value for {flag}"))
}

fn normalize_workspace_file_filter(opts: &mut V2QueryOptions, dir: &Path) {
    let Some(file) = opts.file_filter.as_deref().map(Path::new) else {
        return;
    };
    if file.is_absolute()
        && let Ok(root) = dir.canonicalize()
        && let Ok(relative) = file.strip_prefix(root)
    {
        opts.file_filter = Some(relative.to_string_lossy().into_owned());
    }
}

fn parse_count_flag(value: &str, flag: &str) -> Result<usize, String> {
    value
        .parse::<usize>()
        .map_err(|_| format!("invalid {flag} value (must be a non-negative integer): {value}"))
}

fn parse_choice_flag(value: &str, flag: &str, allowed: &[&str]) -> Result<String, String> {
    if allowed.contains(&value) {
        Ok(value.to_string())
    } else {
        Err(format!(
            "invalid {flag} value `{value}` (expected {})",
            allowed.join("|")
        ))
    }
}

fn is_file_like_query(query: &str) -> bool {
    query.ends_with(".rs") || query.contains('/')
}

/// Reserve the newline and prefer query evidence over optional guidance.
fn fit_final_inspect_response(payload: &mut Value) {
    let Some(limit) = payload
        .pointer("/byte_budget/max_bytes")
        .and_then(Value::as_u64)
    else {
        return;
    };
    if limit == 0 || payload.to_string().len() < limit as usize {
        return;
    }
    if let Some(obj) = payload.as_object_mut() {
        for key in [
            "example_queries",
            "agent_sop",
            "sop_reminder",
            "next_questions",
        ] {
            obj.remove(key);
        }
    }
    payload["byte_budget"]["trimmed"] = json!(true);
    if payload.to_string().len() >= limit as usize {
        *payload = json!({"byte_budget":{"max_bytes":limit,"trimmed":true}});
        if payload.to_string().len() >= limit as usize {
            *payload = json!({});
        }
    }
}

/// Attach guidance when the hints policy asks for it, add live freshness, and print the response.
fn emit_query_response(
    mut payload: Value,
    dir: &Path,
    db_path: &Path,
    hints: HintsMode,
    result_is_empty: bool,
    symbol_hint: Option<&str>,
    file_hint: Option<&str>,
) -> ExitCode {
    if payload.is_object() && payload.get("freshness").is_none() {
        payload["freshness"] = Value::from(compute_live_freshness_label(dir, db_path));
    }
    if payload.is_object() && should_emit_query_guidance(hints, result_is_empty) {
        // Workspace feature names alone are not evidence about a missing symbol.
        let (avail, inactive) = if result_is_empty {
            (Vec::new(), Vec::new())
        } else {
            load_snapshot_guidance_context(db_path)
        };
        attach_cli_guidance(
            &mut payload,
            false,
            db_path,
            &avail,
            &inactive,
            symbol_hint,
            file_hint,
        );
    }
    fit_final_inspect_response(&mut payload);
    write_json_response(payload);
    ExitCode::SUCCESS
}

fn report_query_error(err: &V2StoreQueryError) -> ExitCode {
    let _ = writeln!(io::stderr(), "{err}");
    map_store_error_exit_code(err)
}

const HAZARD_KIND_CHOICES: [&str; 6] = ["try", "drop", "guard", "vtable", "slice", "panic"];
const DIAG_SEVERITY_CHOICES: [&str; 4] = ["error", "warning", "weak_warning", "hint"];
const INSPECT_SECTION_CHOICES: [&str; 7] = [
    "defs", "impls", "calls", "hazards", "cfg", "diag", "outline",
];

/// The focused single-section query verbs (`REQ-RUST-253.1` A).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum FocusedVerb {
    Def,
    Callers,
    Callees,
    Impls,
    Hazards,
    Cfg,
    Diag,
    Refs,
    Outline,
}

struct FocusedVerbSpec {
    verb: FocusedVerb,
    name: &'static str,
    positional: &'static str,
    positional_required: bool,
    /// Verb-specific flags accepted in addition to `--hints` / `--no-hints`.
    flags: &'static [&'static str],
    summary: &'static str,
}

const FOCUSED_VERB_SPECS: [FocusedVerbSpec; 9] = [
    FocusedVerbSpec {
        verb: FocusedVerb::Def,
        name: "find_symbol_exact_definition",
        positional: "<SYMBOL>",
        positional_required: true,
        flags: &["--file", "--include-deps", "--limit"],
        summary: "Definitions of a symbol (workspace-only unless --include-deps)",
    },
    FocusedVerbSpec {
        verb: FocusedVerb::Callers,
        name: "list_symbol_incoming_callers",
        positional: "<SYMBOL>",
        positional_required: true,
        flags: &["--file", "--limit"],
        summary: "Incoming compiler-resolved call edges (trait/type queries resolve member methods)",
    },
    FocusedVerbSpec {
        verb: FocusedVerb::Callees,
        name: "list_symbol_outgoing_callees",
        positional: "<SYMBOL>",
        positional_required: true,
        flags: &["--file", "--limit", "--internal-only"],
        summary: "Outgoing compiler-resolved call edges (--internal-only filters stdlib/external)",
    },
    FocusedVerbSpec {
        verb: FocusedVerb::Impls,
        name: "list_trait_type_implementations",
        positional: "<TRAIT_OR_TYPE>",
        positional_required: true,
        flags: &["--file", "--limit", "--full"],
        summary: "Trait, inherent, and macro-expanded impls (--full adds method lists)",
    },
    FocusedVerbSpec {
        verb: FocusedVerb::Hazards,
        name: "check_function_mir_hazards",
        positional: "<SYMBOL_OR_FILE>",
        positional_required: true,
        flags: &["--file", "--kind", "--limit", "--full"],
        summary: "Level-2 MIR hazards: implicit `?`, drops/unwind, live & released guards, vtables, slice ops, panic/abort + readable summary",
    },
    FocusedVerbSpec {
        verb: FocusedVerb::Cfg,
        name: "check_feature_cfg_gates",
        positional: "[SYMBOL_OR_FILE]",
        positional_required: false,
        flags: &["--file", "--feature", "--limit"],
        summary: "#[cfg] / feature-gate status for a symbol, file, or --feature <NAME>",
    },
    FocusedVerbSpec {
        verb: FocusedVerb::Diag,
        name: "list_workspace_compiler_diagnostics",
        positional: "[FILE]",
        positional_required: false,
        flags: &["--severity", "--include-inactive", "--limit"],
        summary: "rustc + rust-analyzer diagnostics (a lone directory argument is the WORKSPACE)",
    },
    FocusedVerbSpec {
        verb: FocusedVerb::Refs,
        name: "list_symbol_reference_sites",
        positional: "<SYMBOL>",
        positional_required: true,
        flags: &["--file", "--include-deps", "--limit"],
        summary: "Reference sites of a symbol",
    },
    FocusedVerbSpec {
        verb: FocusedVerb::Outline,
        name: "list_file_symbol_outline",
        positional: "<FILE>",
        positional_required: true,
        flags: &["--limit"],
        summary: "Symbols and line spans of one file (zero call edges)",
    },
];

fn focused_flag_synopsis(flag: &str) -> String {
    match flag {
        "--file" => "[--file PATH]".to_string(),
        "--feature" => "[--feature NAME]".to_string(),
        "--limit" => "[--limit N]".to_string(),
        "--line" => "[--line N]".to_string(),
        "--kind" => format!("[--kind {}]", HAZARD_KIND_CHOICES.join("|")),
        "--severity" => format!("[--severity {}]", DIAG_SEVERITY_CHOICES.join("|")),
        boolean => format!("[{boolean}]"),
    }
}

fn focused_verb_synopsis(spec: &FocusedVerbSpec) -> String {
    let flags: Vec<String> = spec
        .flags
        .iter()
        .map(|f| focused_flag_synopsis(f))
        .collect();
    format!(
        "parseltongue {} {} {} [--hints | --no-hints] [WORKSPACE]",
        spec.name,
        spec.positional,
        flags.join(" ")
    )
}

fn focused_verbs_usage_block() -> String {
    let mut out = String::new();
    for spec in &FOCUSED_VERB_SPECS {
        out.push_str(&format!(
            "  {}\n      {}\n",
            focused_verb_synopsis(spec),
            spec.summary
        ));
    }
    out
}

struct ParsedFocusedQuery {
    strict: bool,
    query: Option<String>,
    dir: PathBuf,
    opts: V2QueryOptions,
    hints: HintsMode,
}

fn parse_focused_verb_args(
    spec: &FocusedVerbSpec,
    args: &[String],
) -> Result<ParsedFocusedQuery, String> {
    let mut strict = false;
    let mut opts = V2QueryOptions::default();
    let mut explicit_limit = None;
    let mut hint_flags = HintFlags::default();
    let mut positionals: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        if hint_flags.consume(arg) {
            i += 1;
            continue;
        }
        if arg == "--strict" {
            strict = true;
            i += 1;
            continue;
        }
        if !arg.starts_with('-') {
            positionals.push(arg);
            i += 1;
            continue;
        }
        if !spec.flags.contains(&arg) {
            return Err(format!("unknown option for {}: {arg}", spec.name));
        }
        match arg {
            "--include-deps" => opts.include_deps = true,
            "--full" => opts.full = true,
            "--include-inactive" => opts.include_inactive = true,
            "--internal-only" => opts.internal_only = true,
            valued => {
                let value = take_flag_value(args, i, valued)?;
                match valued {
                    "--file" => opts.file_filter = Some(value.to_string()),
                    "--feature" => opts.feature_filter = Some(value.to_string()),
                    "--limit" => explicit_limit = Some(parse_count_flag(value, valued)?),
                    "--kind" => {
                        opts.kind_filter =
                            Some(parse_choice_flag(value, valued, &HAZARD_KIND_CHOICES)?);
                    }
                    "--severity" => {
                        opts.severity_filter =
                            Some(parse_choice_flag(value, valued, &DIAG_SEVERITY_CHOICES)?);
                    }
                    other => return Err(format!("unknown option for {}: {other}", spec.name)),
                }
                i += 1;
            }
        }
        i += 1;
    }
    let hints = hint_flags.resolve()?;

    opts.limit = explicit_limit.unwrap_or(if opts.full {
        0
    } else {
        DEFAULT_FOCUSED_VERB_LIMIT
    });
    let (query, dir) = match (spec.positional_required, positionals.as_slice()) {
        (true, []) => {
            return Err(format!(
                "missing {} for {}",
                spec.positional.trim_matches(['<', '>']),
                spec.name
            ));
        }
        (false, []) => (None, None),
        // `diag .` / `cfg --feature alloc /path/to/ws`: a lone existing directory is the workspace.
        (false, [only]) if Path::new(only).is_dir() => (None, Some(*only)),
        (_, [query]) => (Some(*query), None),
        (_, [query, dir]) => (Some(*query), Some(*dir)),
        (_, [_, _, extra, ..]) => {
            return Err(format!(
                "unexpected extra argument for {}: {extra}",
                spec.name
            ));
        }
    };
    if spec.verb == FocusedVerb::Cfg && query.is_none() && opts.feature_filter.is_none() {
        return Err("missing SYMBOL_OR_FILE or --feature NAME for cfg".to_string());
    }
    let dir = PathBuf::from(dir.unwrap_or("."));
    normalize_workspace_file_filter(&mut opts, &dir);
    Ok(ParsedFocusedQuery {
        strict,
        query: query.map(str::to_string),
        dir,
        opts,
        hints,
    })
}

fn focused_response_is_empty(verb: FocusedVerb, response: &Value) -> bool {
    match verb {
        FocusedVerb::Diag
            if response
                .get("hidden_inactive_count")
                .and_then(Value::as_u64)
                .unwrap_or(0)
                > 0 =>
        {
            false
        }
        FocusedVerb::Outline
            if response.get("file_active").and_then(Value::as_bool) == Some(false) =>
        {
            false
        }
        FocusedVerb::Callees
            if response
                .get("filtered_external_count")
                .and_then(Value::as_u64)
                .unwrap_or(0)
                > 0 =>
        {
            false
        }
        FocusedVerb::Cfg
            if response
                .get("cfg_status")
                .and_then(|s| s.get("file_active"))
                .and_then(Value::as_bool)
                == Some(false)
                || response
                    .get("cfg_status")
                    .and_then(|s| s.get("cfg_gates"))
                    .and_then(Value::as_array)
                    .is_some_and(|g| !g.is_empty()) =>
        {
            false
        }
        FocusedVerb::Cfg if response.get("total").is_none() => {
            response.get("cfg_status").is_none_or(|status| {
                status.is_null() || status.as_object().is_some_and(serde_json::Map::is_empty)
            })
        }
        _ => query_response_is_empty(
            response,
            &[
                "definitions",
                "incoming",
                "outgoing",
                "trait_impls",
                "mir_hazards",
                "diagnostics",
                "feature_sites",
                "references",
                "symbols",
            ],
        ),
    }
}

/// Merge the legacy v2.0.2 ranked-lookup keys (`match_quality`, `rows`, ...) into a `def`
/// response so existing `lookup` consumers keep working. Returns whether the legacy payload
/// carried any rows.
fn run_focused_verb_command(spec: &FocusedVerbSpec, args: &[String]) -> ExitCode {
    let parsed = match parse_focused_verb_args(spec, args) {
        Ok(parsed) => parsed,
        Err(msg) => {
            let _ = writeln!(
                io::stderr(),
                "{msg}\nusage: {}",
                focused_verb_synopsis(spec)
            );
            return ExitCode::from(2);
        }
    };
    let dir = parsed.dir.as_path();
    workspace_query_event_log::record_query_workspace_path(dir);
    let db_path = default_db_path(dir);
    if parsed.strict && !db_path.exists() {
        return report_missing_strict_snapshot(dir, parsed.hints != HintsMode::Never);
    }
    let opts = &parsed.opts;
    let query = parsed.query.as_deref();
    let symbol = query.unwrap_or_default();
    let result = match spec.verb {
        FocusedVerb::Def => execute_symbol_defs(&db_path, dir, symbol, opts),
        FocusedVerb::Callers => execute_symbol_callers(&db_path, dir, symbol, opts),
        FocusedVerb::Callees => execute_symbol_callees(&db_path, dir, symbol, opts),
        FocusedVerb::Impls => execute_symbol_impls(&db_path, dir, symbol, opts),
        FocusedVerb::Hazards => execute_symbol_hazards(&db_path, dir, symbol, opts),
        FocusedVerb::Cfg => execute_cfg_status_query(&db_path, dir, symbol, opts),
        FocusedVerb::Diag => execute_diagnostics_query(&db_path, dir, query, opts),
        FocusedVerb::Refs => execute_symbol_refs(&db_path, dir, symbol, opts),
        FocusedVerb::Outline => execute_file_outline(&db_path, dir, symbol, opts),
    };
    let mut payload = match result {
        Ok(payload) => payload,
        Err(err) => return report_query_error(&err),
    };
    // The adapter stubs never open the snapshot; a missing dataset must still be exit 3.
    if !db_path.exists() {
        return report_query_error(&V2StoreQueryError::DatasetNotFound {
            detail: format!(
                "snapshot not found: {} (run `parseltongue index_workspace_code_graph` first)",
                db_path.display()
            ),
        });
    }
    let status = verify_query_build_status(&mut payload, dir, &db_path, parsed.strict);
    let result_is_empty = focused_response_is_empty(spec.verb, &payload);
    if should_emit_query_guidance(parsed.hints, result_is_empty)
        && let Some(name) = query
        && payload["empty_reason"] == "symbol_not_found"
    {
        let short = name.rsplit("::").next().unwrap_or(name);
        payload["next_questions"] = json!([{
            "question": "Which definitions share this short name?",
            "argv": ["find_symbol_exact_definition", short, dir],
        }, {
            "question": "Does this name occur in source or comments?",
            "argv": ["search_workspace_source_text", short, dir],
        }]);
    }
    let (symbol_hint, file_hint) = match query {
        Some(q) if is_file_like_query(q) => (None, Some(q)),
        Some(q) => (Some(q), opts.file_filter.as_deref()),
        None => (None, None),
    };
    let _ = emit_query_response(
        payload,
        dir,
        &db_path,
        parsed.hints,
        result_is_empty,
        symbol_hint,
        file_hint,
    );
    status
}

fn verify_query_build_status(payload: &mut Value, dir: &Path, db: &Path, strict: bool) -> ExitCode {
    if strict {
        let freshness = compute_live_freshness_label(dir, db);
        payload["freshness"] = json!(freshness);
        if freshness != "current" {
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}

fn parse_inspect_sections(csv: &str) -> Result<Vec<String>, String> {
    let sections: Vec<String> = csv
        .split(',')
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    if sections.is_empty() {
        return Err(format!(
            "--sections needs at least one of {}",
            INSPECT_SECTION_CHOICES.join(",")
        ));
    }
    if let Some(bad) = sections
        .iter()
        .find(|s| !INSPECT_SECTION_CHOICES.contains(&s.as_str()))
    {
        return Err(format!(
            "unknown inspect section `{bad}` (expected a CSV of {})",
            INSPECT_SECTION_CHOICES.join(",")
        ));
    }
    Ok(sections)
}

const INSPECT_USAGE: &str = "parseltongue inspect_symbol_full_context <SYMBOL_OR_FILE> [--file PATH] [--sections CSV] [--limit N] [--max-bytes N] [--workspace-only | --include-deps] [--full] [--hints | --no-hints] [WORKSPACE]";

fn parse_inspect_args(args: &[String]) -> Result<ParsedFocusedQuery, String> {
    let mut strict = false;
    let mut opts = V2QueryOptions::default();
    let mut explicit_limit = None;
    let mut hint_flags = HintFlags::default();
    let mut workspace_only_flag = false;
    let mut positionals: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        if hint_flags.consume(arg) {
            i += 1;
            continue;
        }
        match arg {
            "--strict" => strict = true,
            "--workspace-only" => workspace_only_flag = true,
            "--include-deps" => opts.include_deps = true,
            "--full" => opts.full = true,
            "--file" | "--sections" | "--limit" | "--max-bytes" => {
                let value = take_flag_value(args, i, arg)?;
                match arg {
                    "--file" => opts.file_filter = Some(value.to_string()),
                    "--sections" => opts.sections = Some(parse_inspect_sections(value)?),
                    "--limit" => explicit_limit = Some(parse_count_flag(value, arg)?),
                    _ => opts.max_bytes = parse_count_flag(value, arg)?,
                }
                i += 1;
            }
            flag if flag.starts_with('-') => {
                return Err(format!("unknown option for inspect: {flag}"));
            }
            positional => positionals.push(positional),
        }
        i += 1;
    }
    if workspace_only_flag && opts.include_deps {
        return Err("--workspace-only and --include-deps are mutually exclusive".to_string());
    }
    let hints = hint_flags.resolve()?;
    opts.limit = explicit_limit.unwrap_or(if opts.full { 0 } else { opts.limit });
    if matches!(opts.max_bytes, 1 | 2) {
        return Err(
            "--max-bytes must allow at least 3 bytes for JSON and newline, or 0 for unlimited"
                .into(),
        );
    }
    let (query, dir) = match positionals.as_slice() {
        [] => return Err("missing symbol or file for inspect".to_string()),
        [query] => (*query, "."),
        [query, dir] => (*query, *dir),
        [_, _, extra, ..] => {
            return Err(format!("unexpected extra argument for inspect: {extra}"));
        }
    };
    normalize_workspace_file_filter(&mut opts, Path::new(dir));
    Ok(ParsedFocusedQuery {
        strict,
        query: Some(query.to_string()),
        dir: PathBuf::from(dir),
        opts,
        hints,
    })
}

fn run_inspect_command(args: &[String]) -> ExitCode {
    let parsed = match parse_inspect_args(args) {
        Ok(parsed) => parsed,
        Err(msg) => {
            let _ = writeln!(io::stderr(), "{msg}\nusage: {INSPECT_USAGE}");
            return ExitCode::from(2);
        }
    };
    let dir = parsed.dir.as_path();
    workspace_query_event_log::record_query_workspace_path(dir);
    let db_path = default_db_path(dir);
    if parsed.strict && !db_path.exists() {
        return report_missing_strict_snapshot(dir, parsed.hints != HintsMode::Never);
    }
    let query = parsed.query.as_deref().unwrap_or_default();
    match execute_unified_symbol_inspect_with_options(&db_path, dir, query, &parsed.opts) {
        // The adapter emits {} when even the budget marker would exceed the cap.
        Ok(card) if card.as_object().is_some_and(|obj| obj.is_empty()) => {
            write_json_response(card);
            if parsed.strict && compute_live_freshness_label(dir, &db_path) != "current" {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            }
        }
        Ok(mut card) => {
            let status = verify_query_build_status(&mut card, dir, &db_path, parsed.strict);
            let result_is_empty = !INSPECT_SECTION_KEYS
                .iter()
                .any(|key| card.get(*key).is_some_and(json_contains_any_rows));
            let (symbol_hint, file_hint) = if is_file_like_query(query) {
                (None, Some(query))
            } else {
                (Some(query), parsed.opts.file_filter.as_deref())
            };
            let _ = emit_query_response(
                card,
                dir,
                &db_path,
                parsed.hints,
                result_is_empty,
                symbol_hint,
                file_hint,
            );
            status
        }
        Err(err) => report_query_error(&err),
    }
}

const SCHEMA_USAGE: &str =
    "parseltongue show_duckdb_graph_schema [--json] [--hints | --no-hints] [WORKSPACE]";

fn run_schema_command(args: &[String]) -> ExitCode {
    let mut json_mode = false;
    let mut hint_flags = HintFlags::default();
    let mut dir: Option<&str> = None;
    for arg in args {
        let arg = arg.as_str();
        if hint_flags.consume(arg) {
            continue;
        }
        match arg {
            "--json" => json_mode = true,
            flag if flag.starts_with('-') => {
                let _ = writeln!(
                    io::stderr(),
                    "unknown option for schema: {flag}\nusage: {SCHEMA_USAGE}"
                );
                return ExitCode::from(2);
            }
            positional if dir.is_none() => dir = Some(positional),
            extra => {
                let _ = writeln!(
                    io::stderr(),
                    "unexpected extra argument for schema: {extra}\nusage: {SCHEMA_USAGE}"
                );
                return ExitCode::from(2);
            }
        }
    }
    let hints = match hint_flags.resolve() {
        Ok(mode) => mode,
        Err(msg) => {
            let _ = writeln!(io::stderr(), "{msg}\nusage: {SCHEMA_USAGE}");
            return ExitCode::from(2);
        }
    };
    let dir = PathBuf::from(dir.unwrap_or("."));
    workspace_query_event_log::record_query_workspace_path(&dir);
    let db_path = default_db_path(&dir);
    if json_mode {
        return match inspect_database_schema_json(&db_path) {
            // A schema card is never an "empty result": guidance only with --hints.
            Ok(doc) => emit_query_response(doc, &dir, &db_path, hints, false, None, None),
            Err(err) => report_query_error(&err),
        };
    }
    match inspect_database_schema_summary(&db_path) {
        Ok(text) => {
            let _ = write!(io::stdout(), "{text}");
            ExitCode::SUCCESS
        }
        Err(err) => report_query_error(&err),
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SqlOutputFormat {
    Json,
    Tsv,
}

struct ParsedSqlArgs {
    query: String,
    dir: PathBuf,
    /// `None` = unbounded (`--limit 0`).
    limit: Option<usize>,
    format: SqlOutputFormat,
    hints: HintsMode,
}

const SQL_USAGE: &str = "parseltongue run_readonly_sql_query \"<QUERY>\" [--limit N] [--format json|tsv] [--hints | --no-hints] [WORKSPACE]";

fn parse_sql_args(args: &[String]) -> Result<ParsedSqlArgs, String> {
    let mut limit = DEFAULT_SQL_ROW_LIMIT;
    let mut format = SqlOutputFormat::Json;
    let mut hint_flags = HintFlags::default();
    let mut positionals: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        if hint_flags.consume(arg) {
            i += 1;
            continue;
        }
        match arg {
            "--limit" => {
                limit = parse_count_flag(take_flag_value(args, i, arg)?, arg)?;
                i += 1;
            }
            "--format" => {
                format = match take_flag_value(args, i, arg)? {
                    "json" => SqlOutputFormat::Json,
                    "tsv" => SqlOutputFormat::Tsv,
                    other => {
                        return Err(format!(
                            "invalid --format value `{other}` (expected json|tsv)"
                        ));
                    }
                };
                i += 1;
            }
            flag if flag.starts_with('-') => {
                return Err(format!("unknown option for sql: {flag}"));
            }
            positional => positionals.push(positional),
        }
        i += 1;
    }
    let hints = hint_flags.resolve()?;
    let (query, dir) = match positionals.as_slice() {
        [] => return Err("missing SQL query".to_string()),
        [query] => (*query, "."),
        [query, dir] => (*query, *dir),
        [_, _, extra, ..] => return Err(format!("unexpected extra argument for sql: {extra}")),
    };
    Ok(ParsedSqlArgs {
        query: query.to_string(),
        dir: PathBuf::from(dir),
        limit: (limit > 0).then_some(limit),
        format,
        hints,
    })
}

/// Guarantee the `{row_count, total_rows, truncated}` envelope and the row bound regardless of
/// how much bounding the adapter already applied (idempotent on an already-bounded payload).
fn enforce_sql_row_bound(payload: &mut Value, limit: Option<usize>) {
    let as_count =
        |v: &Value| -> Option<usize> { v.as_u64().and_then(|n| usize::try_from(n).ok()) };
    let fetched = payload
        .get("rows")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    let total_rows = payload
        .get("total_rows")
        .and_then(as_count)
        .unwrap_or(fetched)
        .max(fetched);
    let returned = limit.map_or(fetched, |cap| fetched.min(cap));
    if returned < fetched
        && let Some(rows) = payload.get_mut("rows").and_then(Value::as_array_mut)
    {
        rows.truncate(returned);
    }
    let adapter_truncated = payload
        .get("truncated")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    payload["row_count"] = Value::from(returned);
    payload["total_rows"] = Value::from(total_rows);
    payload["truncated"] = Value::from(adapter_truncated || returned < total_rows);
}

fn render_tsv_cell(cell: &Value) -> String {
    let raw = match cell {
        Value::Null => return String::new(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    };
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            other => out.push(other),
        }
    }
    out
}

/// Render a SQL JSON payload as a header line plus one tab-separated line per row.
fn render_sql_tsv(payload: &Value) -> String {
    let columns: Vec<&str> = payload
        .get("columns")
        .and_then(Value::as_array)
        .map(|cols| cols.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let mut out = columns
        .iter()
        .map(|c| render_tsv_cell(&Value::from(*c)))
        .collect::<Vec<_>>()
        .join("\t");
    out.push('\n');
    for row in payload
        .get("rows")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let line = columns
            .iter()
            .map(|c| render_tsv_cell(row.get(*c).unwrap_or(&Value::Null)))
            .collect::<Vec<_>>()
            .join("\t");
        out.push_str(&line);
        out.push('\n');
    }
    out
}

fn run_sql_command(args: &[String]) -> ExitCode {
    let parsed = match parse_sql_args(args) {
        Ok(parsed) => parsed,
        Err(msg) => {
            let _ = writeln!(io::stderr(), "{msg}\nusage: {SQL_USAGE}");
            return ExitCode::from(2);
        }
    };
    let dir = parsed.dir.as_path();
    workspace_query_event_log::record_query_workspace_path(dir);
    let db_path = default_db_path(dir);
    let mut payload = match execute_readonly_sql_json_bounded(
        &db_path,
        &parsed.query,
        Some(parsed.limit.unwrap_or(0)),
    ) {
        Ok(payload) => payload,
        Err(err) => return report_query_error(&err),
    };
    enforce_sql_row_bound(&mut payload, parsed.limit);
    let result_is_empty = payload["total_rows"].as_u64() == Some(0);
    match parsed.format {
        SqlOutputFormat::Json => emit_query_response(
            payload,
            dir,
            &db_path,
            parsed.hints,
            result_is_empty,
            None,
            None,
        ),
        SqlOutputFormat::Tsv => {
            workspace_query_event_log::record_query_response_fields(&payload);
            let _ = write!(io::stdout(), "{}", render_sql_tsv(&payload));
            // TSV stdout stays pure data; envelope facts and guidance go to stderr.
            if payload["truncated"].as_bool() == Some(true) {
                let _ = writeln!(
                    io::stderr(),
                    "truncated: showing {} of {} rows (use --limit 0 for all)",
                    payload["row_count"],
                    payload["total_rows"]
                );
            }
            if should_emit_query_guidance(parsed.hints, result_is_empty) {
                let _ = writeln!(
                    io::stderr(),
                    "hint: run `{SOP_COMMAND}` or `parseltongue show_duckdb_graph_schema` for tables, views, and worked queries"
                );
            }
            ExitCode::SUCCESS
        }
    }
}

fn format_installable_skill_markdown() -> String {
    format!(
        "---\nname: parseltongue-rust-navigation\ndescription: Use Parseltongue v2 with rustc THIR/MIR, rust-analyzer, and Codebase Memory to investigate Rust callers, trait impls, feature-gated modules, and Level-2 MIR hazards.\n---\n\n{}",
        SOP.trim_start()
    )
}

fn run_sop_command(args: &[String]) -> ExitCode {
    if args.is_empty() {
        let _ = write!(io::stdout(), "{SOP}");
        return ExitCode::SUCCESS;
    }
    if args.first().map(String::as_str) != Some("--install") {
        let _ = writeln!(
            io::stderr(),
            "usage: {SOP_COMMAND} [--install [--repo [DIR] | --global]]"
        );
        return ExitCode::from(2);
    }

    let mut global = false;
    let mut repo_dir: Option<PathBuf> = None;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--global" => {
                global = true;
                i += 1;
            }
            "--repo" => {
                if let Some(next) = args.get(i + 1)
                    && !next.starts_with('-')
                {
                    repo_dir = Some(PathBuf::from(next));
                    i += 2;
                } else {
                    i += 1;
                }
            }
            other => {
                let _ = writeln!(
                    io::stderr(),
                    "unknown option for sop --install: {other}\nusage: {SOP_COMMAND} [--install [--repo [DIR] | --global]]"
                );
                return ExitCode::from(2);
            }
        }
    }

    let base_dir = if global {
        let Some(home) = std::env::var_os("HOME") else {
            let _ = writeln!(io::stderr(), "HOME is not set; cannot install global skill");
            return ExitCode::from(1);
        };
        PathBuf::from(home)
    } else {
        repo_dir.unwrap_or_else(|| PathBuf::from("."))
    };

    let skill_dir = base_dir
        .join(".agents")
        .join("skills")
        .join("parseltongue-rust-navigation");
    if let Err(err) = std::fs::create_dir_all(&skill_dir) {
        let _ = writeln!(
            io::stderr(),
            "failed creating skill directory {}: {err}",
            skill_dir.display()
        );
        return ExitCode::from(1);
    }
    let skill_path = skill_dir.join("SKILL.md");
    let tmp_path = skill_dir.join(".SKILL.md.tmp");
    let content = format_installable_skill_markdown();
    if let Err(err) = std::fs::write(&tmp_path, content) {
        let _ = writeln!(
            io::stderr(),
            "failed writing temporary skill file {}: {err}",
            tmp_path.display()
        );
        return ExitCode::from(1);
    }
    if let Err(err) = std::fs::rename(&tmp_path, &skill_path) {
        let _ = std::fs::remove_file(&tmp_path);
        let _ = writeln!(
            io::stderr(),
            "failed installing skill file {}: {err}",
            skill_path.display()
        );
        return ExitCode::from(1);
    }

    write_json_response(json!({
        "installed": true,
        "scope": if global { "global" } else { "repo" },
        "path": skill_path.display().to_string(),
    }));
    ExitCode::SUCCESS
}

fn run_config_command(args: &[String]) -> ExitCode {
    let mut set_cooldown_secs: Option<u64> = None;
    let mut dir: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--cooldown-secs" => {
                let Some(val) = args.get(i + 1) else {
                    let _ = writeln!(io::stderr(), "missing value for --cooldown-secs");
                    return ExitCode::from(2);
                };
                let Ok(parsed) = val.parse::<u64>() else {
                    let _ = writeln!(
                        io::stderr(),
                        "invalid --cooldown-secs value (must be non-negative integer seconds): {val}"
                    );
                    return ExitCode::from(2);
                };
                set_cooldown_secs = Some(parsed);
                i += 2;
            }
            other if other.starts_with('-') => {
                let _ = writeln!(io::stderr(), "unknown option for config: {other}");
                return ExitCode::from(2);
            }
            positional => {
                if dir.is_some() {
                    let _ = writeln!(
                        io::stderr(),
                        "unexpected extra argument for config: {positional}"
                    );
                    return ExitCode::from(2);
                }
                dir = Some(PathBuf::from(positional));
                i += 1;
            }
        }
    }
    let workspace_root = dir.unwrap_or_else(|| PathBuf::from("."));
    if !workspace_root.exists() {
        let _ = writeln!(
            io::stderr(),
            "workspace directory not found: {}",
            workspace_root.display()
        );
        return ExitCode::from(3);
    }
    if let Some(secs) = set_cooldown_secs {
        let cfg = V2WorkspaceIndexConfig {
            cooldown_secs: secs,
        };
        match write_workspace_index_config(&workspace_root, &cfg) {
            Ok(path) => {
                write_json_response(json!({
                    "config_path": path.display().to_string(),
                    "cooldown_secs": cfg.cooldown_secs,
                    "source": "config_file",
                }));
                return ExitCode::SUCCESS;
            }
            Err(err) => {
                let _ = writeln!(io::stderr(), "{err}");
                return ExitCode::from(4);
            }
        }
    }
    match read_workspace_index_config(&workspace_root) {
        Ok(Some(cfg)) => {
            write_json_response(json!({
                "config_path": workspace_root.join(".parseltongue").join("config.json").display().to_string(),
                "cooldown_secs": cfg.cooldown_secs,
                "source": "config_file",
            }));
            ExitCode::SUCCESS
        }
        Ok(None) => {
            write_json_response(json!({
                "config_path": workspace_root.join(".parseltongue").join("config.json").display().to_string(),
                "cooldown_secs": DEFAULT_INDEX_COOLDOWN_SECS,
                "source": "default",
            }));
            ExitCode::SUCCESS
        }
        Err(err) => {
            let _ = writeln!(io::stderr(), "{err}");
            ExitCode::from(4)
        }
    }
}

fn dispatch(args: &[String]) -> ExitCode {
    let Some(cmd) = args.first().map(String::as_str) else {
        let _ = write!(io::stderr(), "{}", usage_text());
        return ExitCode::from(2);
    };
    match cmd {
        "--help" | "-h" | "help" => {
            let _ = write!(io::stdout(), "{}", usage_text());
            ExitCode::SUCCESS
        }
        "--version" | "-V" => {
            let _ = write!(io::stdout(), "{}", version_text());
            ExitCode::SUCCESS
        }
        "--licenses" => {
            let _ = write!(io::stdout(), "{}", third_party_licenses_text());
            ExitCode::SUCCESS
        }
        "show_agent_operating_guide" => run_sop_command(&args[1..]),
        "show_session_query_history" => {
            workspace_query_event_log::show_session_query_history(&args[1..])
        }
        "index_workspace_code_graph" => run_index_command(&args[1..], false),
        "rebuild_workspace_code_graph" => run_index_command(&args[1..], true),
        "manage_workspace_index_config" => run_config_command(&args[1..]),
        "show_workspace_architecture_map" => {
            cbm_bridge::run_show_workspace_architecture_map(&args[1..])
        }
        "search_workspace_code_graph" => cbm_bridge::run_search_workspace_code_graph(&args[1..]),
        workspace_source_query_navigation::SEARCH | workspace_source_query_navigation::SNIPPET => {
            workspace_source_query_navigation::run_source_navigation_command(cmd, &args[1..])
        }
        "trace_workspace_call_path" => cbm_bridge::run_trace_workspace_call_path(&args[1..]),
        "run_codebase_memory_tool" => cbm_bridge::run_codebase_memory_tool(&args[1..]),
        "inspect_symbol_full_context" => run_inspect_command(&args[1..]),
        "show_duckdb_graph_schema" => run_schema_command(&args[1..]),
        "run_readonly_sql_query" => run_sql_command(&args[1..]),
        other => {
            if let Some(spec) = FOCUSED_VERB_SPECS.iter().find(|spec| spec.name == other) {
                return run_focused_verb_command(spec, &args[1..]);
            }
            let _ = writeln!(
                io::stderr(),
                "unknown subcommand `{other}`\n\n{}",
                usage_text()
            );
            ExitCode::from(2)
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let started = std::time::Instant::now();
    let status = dispatch(&args);
    workspace_query_event_log::append_query_log_event(&args, status, started.elapsed());
    let mut stderr = io::stderr().lock();
    let _ = writeln!(
        stderr,
        "Agent guide: run `{SOP_COMMAND}` (docs/parseltongue-sop/SOP.md)."
    );
    if args.as_slice() != ["show_agent_operating_guide"]
        && std::env::var("PARSELTONGUE_SOP").as_deref() == Ok("full")
    {
        let _ = write!(stderr, "{SOP}");
    }
    status
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn strings(args: &[&str]) -> Vec<String> {
        args.iter().map(|a| (*a).to_string()).collect()
    }

    #[test]
    fn test_resolve_include_tests_default_is_conservative() {
        let none = IndexTargetSelection::default();
        let tests = IndexTargetSelection {
            tests: true,
            ..none
        };
        let no_tests = IndexTargetSelection {
            no_tests: true,
            ..none
        };
        let all_targets = IndexTargetSelection {
            all_targets: true,
            ..none
        };
        // Explicit flags always win.
        assert!(resolve_include_tests_default(tests, false, 12));
        assert!(resolve_include_tests_default(all_targets, false, 12));
        assert!(!resolve_include_tests_default(no_tests, true, 1));
        // Defaults: single package or explicit --package => tests; multi-crate => no tests.
        assert!(resolve_include_tests_default(none, false, 1));
        assert!(resolve_include_tests_default(none, false, 0));
        assert!(resolve_include_tests_default(none, true, 12));
        assert!(!resolve_include_tests_default(none, false, 2));
    }

    #[test]
    fn test_parse_index_args_target_selection_flags() {
        let parsed = parse_index_args(&strings(&["--tests", "ws"]), false).unwrap();
        assert!(parsed.target_selection.tests);
        assert_eq!(parsed.dir, PathBuf::from("ws"));
        let parsed = parse_index_args(&strings(&["--all-targets", "--tests"]), true).unwrap();
        assert!(parsed.target_selection.all_targets && parsed.force);
        let parsed = parse_index_args(&strings(&["--no-tests"]), false).unwrap();
        assert!(parsed.target_selection.no_tests && !parsed.target_selection.tests);
        assert_eq!(
            parse_index_args(&[], false).unwrap().target_selection,
            IndexTargetSelection::default()
        );
        assert!(parse_index_args(&strings(&["--tests", "--no-tests"]), false).is_err());
        assert!(parse_index_args(&strings(&["--no-tests", "--all-targets"]), false).is_err());
    }

    #[test]
    fn test_hints_policy_matrix() {
        assert_eq!(
            resolve_hints_mode(false, false, false),
            Ok(HintsMode::OnEmpty)
        );
        assert_eq!(
            resolve_hints_mode(true, false, false),
            Ok(HintsMode::Always)
        );
        assert_eq!(resolve_hints_mode(false, true, false), Ok(HintsMode::Never));
        assert_eq!(resolve_hints_mode(true, false, true), Ok(HintsMode::Never));
        assert!(resolve_hints_mode(true, true, false).is_err());

        assert!(!should_emit_query_guidance(HintsMode::OnEmpty, false));
        assert!(should_emit_query_guidance(HintsMode::OnEmpty, true));
        assert!(should_emit_query_guidance(HintsMode::Always, false));
        assert!(!should_emit_query_guidance(HintsMode::Never, true));
    }

    #[test]
    fn test_query_response_emptiness_detection() {
        assert!(query_response_is_empty(
            &json!({"total": 0, "incoming": []}),
            &["incoming"]
        ));
        assert!(!query_response_is_empty(
            &json!({"total": 3, "incoming": []}),
            &["incoming"]
        ));
        assert!(!query_response_is_empty(
            &json!({"calls": {"incoming": [], "outgoing": [1]}}),
            &["calls"]
        ));
        assert!(query_response_is_empty(
            &json!({"calls": {"incoming": [], "outgoing": []}, "query": "x"}),
            &["calls"]
        ));
        assert!(focused_response_is_empty(
            FocusedVerb::Cfg,
            &json!({"cfg_status": {}})
        ));
        assert!(!focused_response_is_empty(
            FocusedVerb::Cfg,
            &json!({"cfg_status": {"active": true}})
        ));
    }

    #[test]
    fn test_parse_focused_verb_args_flags_and_positionals() {
        let hazards = FOCUSED_VERB_SPECS
            .iter()
            .find(|s| s.name == "check_function_mir_hazards")
            .unwrap();
        let parsed = parse_focused_verb_args(
            hazards,
            &strings(&[
                "--kind", "guard", "run", "--file", "src/a.rs", "--limit", "0", "--full", "ws",
            ]),
        )
        .unwrap();
        assert_eq!(parsed.query.as_deref(), Some("run"));
        assert_eq!(parsed.dir, PathBuf::from("ws"));
        assert_eq!(parsed.opts.kind_filter.as_deref(), Some("guard"));
        assert_eq!(parsed.opts.file_filter.as_deref(), Some("src/a.rs"));
        assert_eq!(parsed.opts.limit, 0);
        assert!(parsed.opts.full);
        assert_eq!(parsed.hints, HintsMode::OnEmpty);

        let def = &FOCUSED_VERB_SPECS[0];
        let parsed = parse_focused_verb_args(def, &strings(&["alert"])).unwrap();
        assert_eq!(parsed.opts.limit, DEFAULT_FOCUSED_VERB_LIMIT);
        assert_eq!(parsed.dir, PathBuf::from("."));
        assert!(!parsed.opts.include_deps);
        assert!(parse_focused_verb_args(def, &strings(&["alert", "--line", "3"])).is_err());

        let diag = FOCUSED_VERB_SPECS
            .iter()
            .find(|s| s.name == "list_workspace_compiler_diagnostics")
            .unwrap();
        let parsed = parse_focused_verb_args(diag, &strings(&["--include-inactive"])).unwrap();
        assert!(parsed.query.is_none() && parsed.opts.include_inactive);
        let parsed = parse_focused_verb_args(diag, &strings(&["src/lib.rs"])).unwrap();
        assert_eq!(parsed.query.as_deref(), Some("src/lib.rs"));
        let parsed = parse_focused_verb_args(diag, &strings(&["."])).unwrap();
        assert!(parsed.query.is_none());
        assert_eq!(parsed.dir, PathBuf::from("."));
    }

    #[test]
    fn test_parse_inspect_args_defaults_and_overrides() {
        let parsed = parse_inspect_args(&strings(&["alert"])).unwrap();
        assert_eq!(parsed.opts.limit, 5);
        assert_eq!(parsed.opts.max_bytes, 8192);
        assert!(!parsed.opts.include_deps && !parsed.opts.full);
        assert!(parsed.opts.sections.is_none());

        let parsed = parse_inspect_args(&strings(&[
            "alert",
            "--sections",
            "Defs, calls",
            "--limit",
            "0",
            "--max-bytes",
            "1024",
            "--include-deps",
            "--full",
            "--hints",
            "ws",
        ]))
        .unwrap();
        assert_eq!(
            parsed.opts.sections,
            Some(vec!["defs".to_string(), "calls".to_string()])
        );
        assert_eq!((parsed.opts.limit, parsed.opts.max_bytes), (0, 1024));
        assert!(parsed.opts.include_deps && parsed.opts.full);
        assert_eq!(parsed.hints, HintsMode::Always);
        assert!(parse_inspect_args(&strings(&["alert", "--sections", "nope"])).is_err());
    }

    #[test]
    fn test_sql_args_row_bound_and_tsv_rendering() {
        let parsed = parse_sql_args(&strings(&["SELECT 1"])).unwrap();
        assert_eq!(parsed.limit, Some(DEFAULT_SQL_ROW_LIMIT));
        assert_eq!(parsed.format, SqlOutputFormat::Json);
        let parsed =
            parse_sql_args(&strings(&["SELECT 1", "--limit", "0", "--format", "tsv"])).unwrap();
        assert_eq!(parsed.limit, None);
        assert_eq!(parsed.format, SqlOutputFormat::Tsv);

        let mut raw =
            json!({"columns": ["a"], "rows": [{"a": 1}, {"a": 2}, {"a": 3}], "row_count": 3});
        enforce_sql_row_bound(&mut raw, Some(2));
        assert_eq!(
            raw,
            json!({"columns": ["a"], "rows": [{"a": 1}, {"a": 2}], "row_count": 2, "total_rows": 3, "truncated": true})
        );
        // Idempotent on an adapter-bounded payload.
        let before = raw.clone();
        enforce_sql_row_bound(&mut raw, Some(2));
        assert_eq!(raw, before);
        let mut unbounded = json!({"columns": ["a"], "rows": [{"a": 1}], "row_count": 1});
        enforce_sql_row_bound(&mut unbounded, None);
        assert_eq!(unbounded["truncated"], false);
        assert_eq!(unbounded["total_rows"], 1);

        let tsv = render_sql_tsv(&json!({
            "columns": ["a", "b"],
            "rows": [{"a": "x\ty", "b": null}, {"a": 1, "b": [1, 2]}],
        }));
        assert_eq!(tsv, "a\tb\nx\\ty\t\n1\t[1,2]\n");
    }

    #[test]
    fn test_usage_text_documents_every_focused_verb() {
        let usage = usage_text();
        for spec in &FOCUSED_VERB_SPECS {
            assert!(
                usage.contains(&focused_verb_synopsis(spec)),
                "{}",
                spec.name
            );
            for flag in spec.flags {
                assert!(focused_verb_synopsis(spec).contains(flag));
            }
        }
        assert!(!usage.contains(GUIDANCE_PLACEHOLDER_SYMBOL));
    }
}

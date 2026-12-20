#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

use parseltongue_core_row_types::{
    BuildConfigIdentityKey, DEFAULT_INDEX_COOLDOWN_SECS, SnapshotFreshnessState,
    V2CooldownEvaluationResult, V2IndexMetadataRecord, V2RaOverlayExtractionResult,
    V2SymbolLookupRequest, V2WorkspaceIndexConfig,
};
use parseltongue_table_store_traits::{
    V2AdjacencyQueryPort, V2AdjacencyWritePort, V2OverlayDiagnosticPort, V2StoreQueryError,
};
use parseltongue_v2_rustc_adapter::{
    RustAnalyzerExternalOverlay, RustcThirMirCollector, V2IndexedAdjacencyStore, VendorTool,
    build_cli_guidance_payload, collect_workspace_rs_files, compute_manifest_max_mtime_ns,
    compute_workspace_file_stamp, evaluate_reindex_cooldown_gate,
    evaluate_workspace_metadata_freshness, execute_ranked_symbol_lookup, execute_readonly_sql_json,
    execute_trait_impl_audit, execute_unified_symbol_inspect, extract_workspace_ra_diagnostics,
    filter_workspace_only_edges, inspect_database_schema_summary, is_pure_reexport_barrel_file,
    materialize_workspace_trait_impls, merge_zero_call_macro_impls, read_current_rustc_version,
    read_optional_git_revision, read_snapshot_index_metadata, read_workspace_index_config,
    resolve_effective_cooldown_secs, resolve_vendor_binary, resolve_vendor_binary_detailed,
    third_party_licenses_text, validate_cbm_tool_name, write_workspace_index_config,
};
use serde_json::{Value, json};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const SOP: &str = include_str!("../../../docs/parseltongue-sop/SOP.md");
const SOP_COMMAND: &str = "parseltongue sop";

fn write_json_response(mut response: Value) {
    response["agent_sop"] = Value::from(SOP_COMMAND);
    let _ = writeln!(io::stdout(), "{response}");
}

fn usage_text() -> String {
    format!(
        "Parseltongue v{} — Rust Compiler-Grounded Graph & DuckDB Companion to Codebase Memory MCP

Usage:
  parseltongue index [DIR] [--features F1,F2] [--all-features] [--package PKG] [--cooldown-secs 300] [--force] [--no-hints]
                                                Index via CBM + rustc THIR/MIR + rust-analyzer LSIF/diagnostics -> <DIR>/.parseltongue/graph.duckdb
  parseltongue reindex [DIR] [FLAGS...]         Manual immediate rebuild (bypasses cooldown)
  parseltongue config [--cooldown-secs N] [DIR] Show or persist per-repo index settings in <DIR>/.parseltongue/config.json (default cooldown: 300s)
  parseltongue inspect <SYMBOL_OR_FILE> [--file PATH] [DIR]
                                                One-shot offline context card (defs, verified/structural impls, calls, MIR hazards, cfg, diagnostics)
  parseltongue cbm <TOOL> <ARGS...>             Forward arguments to vendored codebase-memory-mcp cli (with verb guardrails)
  parseltongue schema [DIR]                     Print DuckDB tables, columns, and enum values
  parseltongue sql \"<QUERY>\" [DIR]              Execute read-only SQL against <DIR>/.parseltongue/graph.duckdb
  parseltongue sop                              Read the embedded agent guide and worked CLI examples

Flags:
  --help, -h       Show this help
  --version, -V    Show Parseltongue and companion tool versions
  --licenses       Show third-party license attributions

Exit codes: 0 ok | 1 unrecovered build/tool failure | 2 malformed CLI/SQL | 3 not found | 4 DB/IO error
",
        env!("CARGO_PKG_VERSION")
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

fn run_cbm_index_step(workspace_root: &Path) -> (bool, Option<String>) {
    let Some(cbm_bin) = resolve_vendor_binary(VendorTool::CodebaseMemoryMcp) else {
        return (
            false,
            Some("codebase-memory-mcp binary not found in vendor cache or PATH".to_string()),
        );
    };
    let abs_root = workspace_root
        .canonicalize()
        .unwrap_or_else(|_| workspace_root.to_path_buf());
    let output = Command::new(&cbm_bin)
        .args(["cli", "index_repository", "--repo-path"])
        .arg(&abs_root)
        .args(["--mode", "full"])
        .output();
    match output {
        Ok(out) if out.status.success() => (true, None),
        Ok(out) => (
            false,
            Some(format!(
                "codebase-memory-mcp index_repository failed (exit {:?}): {}",
                out.status.code(),
                String::from_utf8_lossy(&out.stderr).trim()
            )),
        ),
        Err(err) => (
            false,
            Some(format!("failed launching codebase-memory-mcp: {err}")),
        ),
    }
}

fn attach_cli_guidance(
    payload: &mut Value,
    no_hints: bool,
    available_features: &[String],
    inactive_code_files: &[String],
    symbol_hint: Option<&str>,
    file_hint: Option<&str>,
) {
    if no_hints {
        return;
    }
    let guidance = build_cli_guidance_payload(
        available_features,
        inactive_code_files,
        symbol_hint,
        file_hint,
    );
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
    dir: PathBuf,
    features: Vec<String>,
    all_features: bool,
    packages: Vec<String>,
    force: bool,
    ra_timeout_secs: u64,
    cooldown_secs: Option<u64>,
    no_hints: bool,
}

fn derive_cbm_project_name(workspace_root: &Path) -> String {
    let abs = workspace_root
        .canonicalize()
        .unwrap_or_else(|_| workspace_root.to_path_buf());
    abs.display()
        .to_string()
        .trim_start_matches('/')
        .replace(['/', '\\'], "-")
}

fn parse_index_args(args: &[String], force_default: bool) -> Result<ParsedIndexArgs, String> {
    let mut dir: Option<PathBuf> = None;
    let mut features: Vec<String> = Vec::new();
    let mut all_features = false;
    let mut packages: Vec<String> = Vec::new();
    let mut force = force_default;
    let mut ra_timeout_secs: u64 = 60;
    let mut cooldown_secs: Option<u64> = None;
    let mut no_hints = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--features" => {
                let Some(val) = args.get(i + 1) else {
                    return Err("missing value for --features".to_string());
                };
                features.extend(
                    val.split(',')
                        .map(str::trim)
                        .filter(|f| !f.is_empty())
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
    Ok(ParsedIndexArgs {
        dir: dir.unwrap_or_else(|| PathBuf::from(".")),
        features,
        all_features,
        packages,
        force,
        ra_timeout_secs,
        cooldown_secs,
        no_hints,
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

fn run_index_command(args: &[String], clean_reindex: bool) -> ExitCode {
    let parsed = match parse_index_args(args, clean_reindex) {
        Ok(parsed) => parsed,
        Err(msg) => {
            let _ = writeln!(io::stderr(), "{msg}\n{}", usage_text());
            return ExitCode::from(2);
        }
    };
    let workspace_root = parsed.dir;
    let features = parsed.features;
    let all_features = parsed.all_features;
    let packages = parsed.packages;
    let force = parsed.force;
    let ra_timeout_secs = parsed.ra_timeout_secs;
    let persisted_config = read_workspace_index_config(&workspace_root).ok().flatten();
    let cooldown_secs =
        resolve_effective_cooldown_secs(parsed.cooldown_secs, persisted_config.as_ref());
    let no_hints = parsed.no_hints;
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

    if !force
        && output_path.exists()
        && let Some(ref stamp) = live_stamp
        && let Ok(meta_rows) = read_snapshot_index_metadata(&output_path)
        && let Some(existing_meta) = meta_rows.iter().find(|m| {
            m.features_csv == features_csv && m.indexed_packages_csv == indexed_packages_csv
        })
    {
        if existing_meta.freshness == SnapshotFreshnessState::Current
            && &existing_meta.file_stamp == stamp
            && existing_meta.rustc_version == rustc_version
        {
            let elapsed_ms = start.elapsed().as_millis() as u64;
            let inactive: Vec<String> =
                serde_json::from_str(&existing_meta.inactive_code_files_json).unwrap_or_default();
            let mut payload = json!({
                "workspace_root": workspace_root.display().to_string(),
                "output_db_path": output_path.display().to_string(),
                "features": features_csv,
                "available_features": available_features,
                "reused": true,
                "cooldown_skipped": false,
                "freshness": SnapshotFreshnessState::Current.as_str(),
                "cbm_indexed": existing_meta.cbm_indexed,
                "cbm_project_name": existing_meta.cbm_project_name,
                "elapsed_ms": elapsed_ms,
            });
            attach_cli_guidance(
                &mut payload,
                no_hints,
                &available_features,
                &inactive,
                None,
                inactive.first().map(String::as_str),
            );
            write_json_response(payload);
            return ExitCode::SUCCESS;
        }
        if let V2CooldownEvaluationResult::SkipCooldown {
            age_secs,
            next_reindex_in_secs,
            modified_files,
        } = evaluate_reindex_cooldown_gate(
            Some(existing_meta),
            stamp,
            live_manifest_mtime_ns,
            current_epoch_ms(),
            cooldown_secs,
            force,
            Vec::new(),
        ) {
            let elapsed_ms = start.elapsed().as_millis() as u64;
            let inactive: Vec<String> =
                serde_json::from_str(&existing_meta.inactive_code_files_json).unwrap_or_default();
            let mut payload = json!({
                "workspace_root": workspace_root.display().to_string(),
                "output_db_path": output_path.display().to_string(),
                "features": features_csv,
                "available_features": available_features,
                "reused": true,
                "cooldown_skipped": true,
                "freshness": SnapshotFreshnessState::Stale.as_str(),
                "age_secs": age_secs,
                "next_reindex_in_secs": next_reindex_in_secs,
                "modified_files": modified_files,
                "hint": "Run parseltongue reindex (or index --force) to bypass the 3-minute cooldown immediately.",
                "cbm_indexed": existing_meta.cbm_indexed,
                "cbm_project_name": existing_meta.cbm_project_name,
                "elapsed_ms": elapsed_ms,
            });
            attach_cli_guidance(
                &mut payload,
                no_hints,
                &available_features,
                &inactive,
                None,
                inactive.first().map(String::as_str),
            );
            write_json_response(payload);
            return ExitCode::SUCCESS;
        }
    }

    let discovery = match collector.discover_workspace_targets_filtered(
        &effective_features,
        &packages,
        all_features,
    ) {
        Ok(d) => d,
        Err(err) => {
            let _ = writeln!(io::stderr(), "{err}");
            return ExitCode::from(1);
        }
    };
    let targets = discovery.targets;
    let targets_skipped = discovery.skipped;

    let had_existing_snapshot = output_path.exists();
    let mut store = if !clean_reindex && had_existing_snapshot {
        V2IndexedAdjacencyStore::load_indexed_dataset_snapshot(&output_path)
            .unwrap_or_else(|_| V2IndexedAdjacencyStore::new())
    } else {
        V2IndexedAdjacencyStore::new()
    };

    let mut targets_succeeded = 0usize;
    let mut targets_ra_overlay = 0usize;
    let mut targets_prior_preserved = 0usize;
    let mut targets_failed = Vec::new();
    let mut level1_calls = 0usize;
    let mut level1_ra_overlay_edges = 0usize;
    let mut level2_implicit_try = 0usize;
    let mut level2_mir_lifecycle = 0usize;

    let mut cached_ra_overlay: Option<Result<V2RaOverlayExtractionResult, String>> = None;
    let mut ra_diagnostics_count = 0usize;
    let mut ra_sample_diagnostics: Vec<String> = Vec::new();
    let mut ra_version: Option<String> = None;
    let mut ra_fallback_error: Option<String> = None;
    let mut ra_overlaid_packages = std::collections::BTreeSet::new();

    let ra_timeout = std::time::Duration::from_secs(ra_timeout_secs);
    let ((cbm_indexed, cbm_error), ra_enrichment_res, ra_diag_res) = std::thread::scope(|scope| {
        let ws_ref = &workspace_root;
        let cbm_handle = scope.spawn(move || {
            let _ = writeln!(io::stderr(), "[cbm] indexing {}", ws_ref.display());
            let res = run_cbm_index_step(ws_ref);
            let _ = writeln!(io::stderr(), "[cbm] done (indexed={})", res.0);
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
        let ra_diag_handle = scope.spawn(move || {
            let _ = writeln!(io::stderr(), "[ra-diag] extracting workspace diagnostics");
            let res = extract_workspace_ra_diagnostics(ws_ref, ra_timeout);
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

                    let ra_result = cached_ra_overlay.get_or_insert_with(|| {
                        let overlay = RustAnalyzerExternalOverlay::new();
                        overlay
                            .collect_broken_workspace_overlay_edges(
                                &workspace_root,
                                &BuildConfigIdentityKey("ra-overlay".to_string()),
                            )
                            .map_err(|e| e.to_string())
                    });

                    match ra_result {
                        Ok(extracted) if !extracted.edges.is_empty() => {
                            ra_version = Some(extracted.rust_analyzer_version.clone());
                            ra_diagnostics_count = extracted.diagnostic_count;
                            ra_sample_diagnostics = extracted.sample_diagnostics.clone();
                            let pkg_edges: Vec<_> = extracted
                                .edges
                                .iter()
                                .filter(|e| {
                                    e.owner.starts_with(&format!("{crate_name}::"))
                                        || e.span
                                            .relative_file_path
                                            .contains(&format!("{crate_name}/"))
                                        || targets.len() == 1
                                })
                                .cloned()
                                .collect();
                            let to_store = if pkg_edges.is_empty() {
                                extracted.edges.clone()
                            } else {
                                pkg_edges
                            };
                            if ra_overlaid_packages.insert(crate_name.to_string()) {
                                targets_ra_overlay += 1;
                                level1_ra_overlay_edges += to_store.len();
                                let ra_cfg = BuildConfigIdentityKey(format!(
                                    "ra-overlay:{}",
                                    spec.build_config_label
                                ));
                                let mut aligned = to_store;
                                for edge in &mut aligned {
                                    edge.build_config = ra_cfg.clone();
                                }
                                let _ =
                                    store.replace_build_config_edges(&ra_cfg, crate_name, aligned);
                            }
                        }
                        Ok(_) => {
                            let msg = "rust-analyzer overlay produced 0 edges for broken target"
                                .to_string();
                            ra_fallback_error = Some(msg);
                            if store.mark_shard_as_prior_build(&build_cfg, crate_name) {
                                targets_prior_preserved += 1;
                            }
                            targets_failed
                                .push(format!("{}: {err_detail}", spec.build_config_label));
                        }
                        Err(ra_err) => {
                            ra_fallback_error = Some(ra_err.clone());
                            if store.mark_shard_as_prior_build(&build_cfg, crate_name) {
                                targets_prior_preserved += 1;
                            }
                            targets_failed
                                .push(format!("{}: {err_detail}", spec.build_config_label));
                        }
                    }
                }
            }
        }

        let cbm_out = cbm_handle.join().unwrap_or_else(|_| {
            (
                false,
                Some("codebase-memory-mcp thread panicked".to_string()),
            )
        });
        let ra_out = ra_enrich_handle.join().ok().and_then(Result::ok);
        let diag_out = ra_diag_handle.join().ok().and_then(Result::ok);
        (cbm_out, ra_out, diag_out)
    });

    let mut ra_symbols_indexed = 0usize;
    let mut ra_references_indexed = 0usize;
    let ra_lsif_status = if let Some(enriched) = ra_enrichment_res {
        if ra_version.is_none() && !enriched.rust_analyzer_version.is_empty() {
            ra_version = Some(enriched.rust_analyzer_version);
        }
        ra_symbols_indexed = enriched.symbols.len();
        ra_references_indexed = enriched.references.len();
        store.set_ra_semantic_enrichment(enriched.symbols, enriched.references);
        "ok".to_string()
    } else {
        "unavailable".to_string()
    };

    let mut ra_diagnostics_indexed = 0usize;
    let mut ra_diagnostics_timed_out = false;
    let ra_diagnostics_status = if let Some(diag_ext) = ra_diag_res {
        ra_diagnostics_timed_out = diag_ext.timed_out;
        ra_diagnostics_indexed = diag_ext.diagnostics.len();
        store.set_ra_diagnostics(diag_ext.diagnostics);
        if ra_diagnostics_timed_out {
            "timed_out".to_string()
        } else {
            "ok".to_string()
        }
    } else {
        "unavailable".to_string()
    };

    let rustc_diagnostics_indexed = if !targets_failed.is_empty() || targets_ra_overlay > 0 {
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

    // Compute truthful inactive_code_files (exclude active shards and tests/benches/examples/build.rs)
    let rs_files = collect_workspace_rs_files(&workspace_root).unwrap_or_default();
    let mut edge_counts_by_file: std::collections::HashMap<String, u64> =
        std::collections::HashMap::new();
    for edge in store.all_edges() {
        *edge_counts_by_file
            .entry(edge.span.relative_file_path.clone())
            .or_insert(0) += 1;
    }
    let mut inactive_code_files: Vec<String> = rs_files
        .into_iter()
        .filter(|file_path| {
            !is_non_target_source_path(file_path)
                && edge_counts_by_file.get(file_path).copied().unwrap_or(0) == 0
                && !std::fs::read_to_string(workspace_root.join(file_path))
                    .map(|src| is_pure_reexport_barrel_file(&src))
                    .unwrap_or(false)
        })
        .collect();
    inactive_code_files.sort();
    inactive_code_files.dedup();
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
    let snapshot_freshness = if targets_succeeded > 0 || targets_ra_overlay > 0 {
        SnapshotFreshnessState::Current
    } else if targets_prior_preserved > 0 {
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
    if let Some(stamp) = post_stamp {
        if snapshot_freshness == SnapshotFreshnessState::Current
            || (should_persist && targets_prior_preserved == 0)
        {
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
                cbm_project_name: if cbm_indexed {
                    Some(derive_cbm_project_name(&workspace_root))
                } else {
                    None
                },
                ra_lsif_status: ra_lsif_status.clone(),
                ra_diagnostics_status: ra_diagnostics_status.clone(),
                manifest_mtime_ns: post_manifest_mtime_ns.max(live_manifest_mtime_ns),
                inactive_code_files_json: inactive_code_files_json.clone(),
                target_coverage_json: "[]".to_string(),
                effective_features_json: "[]".to_string(),
                include_tests: false,
            });
        } else if targets_prior_preserved > 0 {
            store.mark_index_metadata_stale(&features_csv);
        }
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
    let coverage = store.query_build_coverage_summary().unwrap_or_default();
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
        "inactive_code_files": inactive_code_files,
        "dropped_stale_feature_shards": dropped_stale_feature_shards,
        "rustc_diagnostics_indexed": rustc_diagnostics_indexed,
        "ra_lsif_status": ra_lsif_status,
        "ra_diagnostics_status": ra_diagnostics_status,
        "reused": false,
        "cooldown_skipped": false,
        "freshness": snapshot_freshness.as_str(),
        "cbm_indexed": cbm_indexed,
        "cbm_project_name": if cbm_indexed { Some(derive_cbm_project_name(&workspace_root)) } else { None },
        "cbm_error": cbm_error,
        "targets_discovered": targets.len(),
        "targets_skipped": targets_skipped,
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
        "ra_diagnostics_count": ra_diagnostics_count,
        "ra_sample_diagnostics": ra_sample_diagnostics,
        "build_coverage": build_coverage_json,
        "elapsed_ms": elapsed_ms,
    });
    attach_cli_guidance(
        &mut payload,
        no_hints,
        &available_features,
        &inactive_code_files,
        None,
        inactive_code_files.first().map(String::as_str),
    );
    write_json_response(payload);

    if targets_succeeded == 0 && targets_ra_overlay == 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn run_cbm_command(args: &[String]) -> ExitCode {
    if args.is_empty() {
        let _ = writeln!(
            io::stderr(),
            "missing arguments for parseltongue cbm <TOOL> <ARGS...>"
        );
        return ExitCode::from(2);
    }
    let has_cbm_override = std::env::var_os("PARSELTongue_CBM_BIN").is_some()
        || std::env::var_os("PARSELTONGUE_CBM_BIN").is_some();
    if !has_cbm_override
        && let Some(first_arg) = args.first()
        && let Err(msg) = validate_cbm_tool_name(first_arg)
    {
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
    let status = Command::new(&cbm_bin)
        .arg("cli")
        .args(args)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status();
    match status {
        Ok(s) => {
            let code = s.code().unwrap_or(1);
            ExitCode::from(u8::try_from(code).unwrap_or(1))
        }
        Err(err) => {
            let _ = writeln!(io::stderr(), "failed executing codebase-memory-mcp: {err}");
            ExitCode::from(1)
        }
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

fn run_schema_command(args: &[String]) -> ExitCode {
    if args.len() > 1 {
        let _ = writeln!(io::stderr(), "usage: parseltongue schema [DIR]");
        return ExitCode::from(2);
    }
    let dir = args
        .first()
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    let db_path = default_db_path(&dir);
    match inspect_database_schema_summary(&db_path) {
        Ok(text) => {
            let _ = write!(io::stdout(), "{text}");
            ExitCode::SUCCESS
        }
        Err(err) => {
            let _ = writeln!(io::stderr(), "{err}");
            map_store_error_exit_code(&err)
        }
    }
}

fn parse_lookup_args(args: &[String]) -> Result<(V2SymbolLookupRequest, PathBuf), String> {
    let mut symbol: Option<String> = None;
    let mut file_filter: Option<String> = None;
    let mut line_hint: Option<u32> = None;
    let mut limit: usize = 20;
    let mut dir: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--file" => {
                let Some(val) = args.get(i + 1) else {
                    return Err("missing value for --file".to_string());
                };
                file_filter = Some(val.clone());
                i += 2;
            }
            "--line" => {
                let Some(val) = args.get(i + 1) else {
                    return Err("missing value for --line".to_string());
                };
                let parsed = val
                    .parse::<u32>()
                    .map_err(|_| format!("invalid --line number: {val}"))?;
                line_hint = Some(parsed);
                i += 2;
            }
            "--limit" => {
                let Some(val) = args.get(i + 1) else {
                    return Err("missing value for --limit".to_string());
                };
                let parsed = val
                    .parse::<usize>()
                    .map_err(|_| format!("invalid --limit number: {val}"))?;
                limit = parsed.max(1);
                i += 2;
            }
            arg if arg.starts_with('-') => {
                return Err(format!("unknown option for lookup: {arg}"));
            }
            positional => {
                if symbol.is_none() {
                    symbol = Some(positional.to_string());
                } else if dir.is_none() {
                    dir = Some(PathBuf::from(positional));
                } else {
                    return Err(format!(
                        "unexpected extra argument for lookup: {positional}"
                    ));
                }
                i += 1;
            }
        }
    }
    let Some(symbol) = symbol else {
        return Err(
            "missing symbol: parseltongue lookup <SYMBOL> [--file PATH] [--line N] [--limit K] [DIR]"
                .to_string(),
        );
    };
    Ok((
        V2SymbolLookupRequest {
            symbol,
            file_filter,
            line_hint,
            limit,
        },
        dir.unwrap_or_else(|| PathBuf::from(".")),
    ))
}

fn run_inspect_command(args: &[String]) -> ExitCode {
    let mut query: Option<String> = None;
    let mut dir: Option<PathBuf> = None;
    let mut file_filter: Option<String> = None;
    let mut no_hints = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--file" => {
                let Some(val) = args.get(i + 1) else {
                    let _ = writeln!(io::stderr(), "missing value for --file");
                    return ExitCode::from(2);
                };
                file_filter = Some(val.clone());
                i += 2;
            }
            "--no-hints" => {
                no_hints = true;
                i += 1;
            }
            arg if arg.starts_with('-') => {
                let _ = writeln!(io::stderr(), "unknown option for inspect: {arg}");
                return ExitCode::from(2);
            }
            positional => {
                if query.is_none() {
                    query = Some(positional.to_string());
                } else if dir.is_none() {
                    dir = Some(PathBuf::from(positional));
                } else {
                    let _ = writeln!(
                        io::stderr(),
                        "unexpected extra argument for inspect: {positional}"
                    );
                    return ExitCode::from(2);
                }
                i += 1;
            }
        }
    }
    let Some(query) = query else {
        let _ = writeln!(
            io::stderr(),
            "missing symbol or file: parseltongue inspect <SYMBOL_OR_FILE> [--file PATH] [DIR] [--no-hints]"
        );
        return ExitCode::from(2);
    };
    let dir = dir.unwrap_or_else(|| PathBuf::from("."));
    let db_path = default_db_path(&dir);
    match execute_unified_symbol_inspect(&db_path, &dir, &query, file_filter.as_deref()) {
        Ok(mut card) => {
            let (avail, inactive) = load_snapshot_guidance_context(&db_path);
            attach_cli_guidance(
                &mut card,
                no_hints,
                &avail,
                &inactive,
                Some(&query),
                file_filter.as_deref(),
            );
            write_json_response(card);
            ExitCode::SUCCESS
        }
        Err(err) => {
            let _ = writeln!(io::stderr(), "{err}");
            map_store_error_exit_code(&err)
        }
    }
}

fn run_lookup_command(args: &[String]) -> ExitCode {
    let (request, dir) = match parse_lookup_args(args) {
        Ok(parsed) => parsed,
        Err(msg) => {
            let _ = writeln!(io::stderr(), "{msg}");
            return ExitCode::from(2);
        }
    };
    let db_path = default_db_path(&dir);
    match execute_ranked_symbol_lookup(&db_path, &request) {
        Ok(mut json_val) => {
            json_val["freshness"] = Value::from(compute_live_freshness_label(&dir, &db_path));
            write_json_response(json_val);
            ExitCode::SUCCESS
        }
        Err(err) => {
            let _ = writeln!(io::stderr(), "{err}");
            map_store_error_exit_code(&err)
        }
    }
}

fn parse_impls_args(args: &[String]) -> Result<(String, Option<String>, PathBuf), String> {
    let mut symbol: Option<String> = None;
    let mut file_filter: Option<String> = None;
    let mut dir: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--file" => {
                let Some(val) = args.get(i + 1) else {
                    return Err("missing value for --file".to_string());
                };
                file_filter = Some(val.clone());
                i += 2;
            }
            arg if arg.starts_with('-') => {
                return Err(format!("unknown option for impls: {arg}"));
            }
            positional => {
                if symbol.is_none() {
                    symbol = Some(positional.to_string());
                } else if dir.is_none() {
                    dir = Some(PathBuf::from(positional));
                } else {
                    return Err(format!("unexpected extra argument for impls: {positional}"));
                }
                i += 1;
            }
        }
    }
    let Some(symbol) = symbol else {
        return Err(
            "missing trait or type: parseltongue impls <TRAIT_OR_TYPE> [--file PATH] [DIR]"
                .to_string(),
        );
    };
    Ok((
        symbol,
        file_filter,
        dir.unwrap_or_else(|| PathBuf::from(".")),
    ))
}

fn run_impls_command(args: &[String]) -> ExitCode {
    let (symbol, file_filter, dir) = match parse_impls_args(args) {
        Ok(parsed) => parsed,
        Err(msg) => {
            let _ = writeln!(io::stderr(), "{msg}");
            return ExitCode::from(2);
        }
    };
    let db_path = default_db_path(&dir);
    match execute_trait_impl_audit(&db_path, &dir, &symbol, file_filter.as_deref()) {
        Ok(mut json_val) => {
            json_val["freshness"] = Value::from(compute_live_freshness_label(&dir, &db_path));
            write_json_response(json_val);
            ExitCode::SUCCESS
        }
        Err(err) => {
            let _ = writeln!(io::stderr(), "{err}");
            map_store_error_exit_code(&err)
        }
    }
}

fn run_sql_command(args: &[String]) -> ExitCode {
    let mut query: Option<String> = None;
    let mut dir: Option<PathBuf> = None;
    let mut no_hints = false;
    for arg in args {
        match arg.as_str() {
            "--no-hints" => no_hints = true,
            other if other.starts_with('-') => {
                let _ = writeln!(io::stderr(), "unknown option for sql: {other}");
                return ExitCode::from(2);
            }
            positional => {
                if query.is_none() {
                    query = Some(positional.to_string());
                } else if dir.is_none() {
                    dir = Some(PathBuf::from(positional));
                } else {
                    let _ = writeln!(
                        io::stderr(),
                        "usage: parseltongue sql \"<QUERY>\" [DIR] [--no-hints]"
                    );
                    return ExitCode::from(2);
                }
            }
        }
    }
    let Some(query) = query else {
        let _ = writeln!(
            io::stderr(),
            "missing SQL query: parseltongue sql \"<QUERY>\" [DIR] [--no-hints]"
        );
        return ExitCode::from(2);
    };
    let dir = dir.unwrap_or_else(|| PathBuf::from("."));
    let db_path = default_db_path(&dir);
    match execute_readonly_sql_json(&db_path, &query) {
        Ok(mut json_val) => {
            json_val["freshness"] = Value::from(compute_live_freshness_label(&dir, &db_path));
            let (avail, inactive) = load_snapshot_guidance_context(&db_path);
            attach_cli_guidance(&mut json_val, no_hints, &avail, &inactive, None, None);
            write_json_response(json_val);
            ExitCode::SUCCESS
        }
        Err(err) => {
            let _ = writeln!(io::stderr(), "{err}");
            map_store_error_exit_code(&err)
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
        "sop" => run_sop_command(&args[1..]),
        "index" => run_index_command(&args[1..], false),
        "reindex" => run_index_command(&args[1..], true),
        "config" => run_config_command(&args[1..]),
        "inspect" => run_inspect_command(&args[1..]),
        "lookup" => run_lookup_command(&args[1..]),
        "impls" => run_impls_command(&args[1..]),
        "cbm" => run_cbm_command(&args[1..]),
        "schema" => run_schema_command(&args[1..]),
        "sql" => run_sql_command(&args[1..]),
        other => {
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
    let status = dispatch(&args);
    let mut stderr = io::stderr().lock();
    let _ = writeln!(
        stderr,
        "Agent guide: run `{SOP_COMMAND}` (docs/parseltongue-sop/SOP.md)."
    );
    if args.as_slice() != ["sop"] && std::env::var("PARSELTONGUE_SOP").as_deref() == Ok("full") {
        let _ = write!(stderr, "{SOP}");
    }
    status
}

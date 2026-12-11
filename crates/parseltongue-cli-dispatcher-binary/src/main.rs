#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

use parseltongue_core_row_types::{
    BuildConfigIdentityKey, SnapshotFreshnessState, V2IndexMetadataRecord,
    V2RaOverlayExtractionResult, V2SymbolLookupRequest,
};
use parseltongue_table_store_traits::{
    V2AdjacencyQueryPort, V2AdjacencyWritePort, V2OverlayDiagnosticPort, V2StoreQueryError,
};
use parseltongue_v2_rustc_adapter::{
    RustAnalyzerExternalOverlay, RustcThirMirCollector, V2IndexedAdjacencyStore, VendorTool,
    compute_workspace_file_stamp, evaluate_workspace_metadata_freshness,
    execute_ranked_symbol_lookup, execute_readonly_sql_json, execute_trait_impl_audit,
    extract_workspace_ra_diagnostics, filter_workspace_only_edges, inspect_database_schema_summary,
    read_current_rustc_version, read_optional_git_revision, read_snapshot_index_metadata,
    resolve_vendor_binary, resolve_vendor_binary_detailed, third_party_licenses_text,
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
  parseltongue index [DIR] [--features F1,F2] [--force] [--ra-timeout-secs N]
                                                Index via CBM + rustc THIR/MIR + rust-analyzer LSIF/diagnostics -> <DIR>/.parseltongue/graph.duckdb
  parseltongue lookup <SYMBOL> [--file PATH] [--line N] [--limit K] [DIR]
                                                Ranked offline compiler + RA semantic lookup by symbol + source span
  parseltongue impls <TRAIT_OR_TYPE> [--file PATH] [DIR]
                                                Offline source-classified trait impl & overridden/inherited method audit
  parseltongue cbm <ARGS...>                    Forward arguments verbatim to vendored codebase-memory-mcp cli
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

fn normalize_features_csv(features: &[String]) -> String {
    if features.is_empty() {
        return "default".to_string();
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

fn parse_index_args(args: &[String]) -> Result<(PathBuf, Vec<String>, bool, u64), String> {
    let mut dir: Option<PathBuf> = None;
    let mut features: Vec<String> = Vec::new();
    let mut force = false;
    let mut ra_timeout_secs: u64 = 60;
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
    Ok((
        dir.unwrap_or_else(|| PathBuf::from(".")),
        features,
        force,
        ra_timeout_secs,
    ))
}

fn run_index_command(args: &[String]) -> ExitCode {
    let (workspace_root, features, force, ra_timeout_secs) = match parse_index_args(args) {
        Ok(parsed) => parsed,
        Err(msg) => {
            let _ = writeln!(io::stderr(), "{msg}\n{}", usage_text());
            return ExitCode::from(2);
        }
    };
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
    let features_csv = normalize_features_csv(&features);
    let live_stamp = compute_workspace_file_stamp(&workspace_root).ok();
    let rustc_version = read_current_rustc_version();

    if !force
        && output_path.exists()
        && let Some(ref stamp) = live_stamp
        && let Ok(meta_rows) = read_snapshot_index_metadata(&output_path)
        && let Some(existing_meta) = meta_rows.iter().find(|m| m.features_csv == features_csv)
        && existing_meta.freshness == SnapshotFreshnessState::Current
        && &existing_meta.file_stamp == stamp
        && existing_meta.rustc_version == rustc_version
    {
        let elapsed_ms = start.elapsed().as_millis() as u64;
        write_json_response(json!({
            "workspace_root": workspace_root.display().to_string(),
            "output_db_path": output_path.display().to_string(),
            "features": features_csv,
            "reused": true,
            "freshness": SnapshotFreshnessState::Current.as_str(),
            "cbm_indexed": existing_meta.cbm_indexed,
            "elapsed_ms": elapsed_ms,
        }));
        return ExitCode::SUCCESS;
    }

    let collector = RustcThirMirCollector::new(&workspace_root, &target_dir);
    let discovery = match collector.discover_workspace_targets_detailed(&features) {
        Ok(d) => d,
        Err(err) => {
            let _ = writeln!(io::stderr(), "{err}");
            return ExitCode::from(1);
        }
    };
    let targets = discovery.targets;
    let targets_skipped = discovery.skipped;

    let had_existing_snapshot = output_path.exists();
    let mut store = if had_existing_snapshot {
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
    if let Some(enriched) = ra_enrichment_res {
        if ra_version.is_none() && !enriched.rust_analyzer_version.is_empty() {
            ra_version = Some(enriched.rust_analyzer_version);
        }
        ra_symbols_indexed = enriched.symbols.len();
        ra_references_indexed = enriched.references.len();
        store.set_ra_semantic_enrichment(enriched.symbols, enriched.references);
    }

    let mut ra_diagnostics_indexed = 0usize;
    let mut ra_diagnostics_timed_out = false;
    if let Some(diag_ext) = ra_diag_res {
        ra_diagnostics_timed_out = diag_ext.timed_out;
        ra_diagnostics_indexed = diag_ext.diagnostics.len();
        store.set_ra_diagnostics(diag_ext.diagnostics);
    }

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
    let post_stamp = compute_workspace_file_stamp(&workspace_root)
        .ok()
        .or(live_stamp);
    if let Some(stamp) = post_stamp {
        if snapshot_freshness == SnapshotFreshnessState::Current {
            store.upsert_index_metadata_record(V2IndexMetadataRecord {
                features_csv: features_csv.clone(),
                file_stamp: stamp,
                rustc_version,
                git_rev: read_optional_git_revision(&workspace_root),
                index_attempt_id: format!("attempt-{now_ms}"),
                indexed_at_epoch_ms: now_ms,
                cbm_indexed,
                freshness: SnapshotFreshnessState::Current,
            });
        } else if targets_prior_preserved > 0 {
            store.mark_index_metadata_stale(&features_csv);
        }
    }

    let should_persist =
        targets_succeeded > 0 || targets_ra_overlay > 0 || targets_prior_preserved > 0;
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
    let payload = json!({
        "workspace_root": workspace_root.display().to_string(),
        "output_db_path": output_path.display().to_string(),
        "features": features_csv,
        "reused": false,
        "freshness": snapshot_freshness.as_str(),
        "cbm_indexed": cbm_indexed,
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
        "ra_symbols_indexed": ra_symbols_indexed,
        "ra_references_indexed": ra_references_indexed,
        "ra_diagnostics_indexed": ra_diagnostics_indexed,
        "ra_diagnostics_timed_out": ra_diagnostics_timed_out,
        "ra_fallback_error": ra_fallback_error,
        "ra_diagnostics_count": ra_diagnostics_count,
        "ra_sample_diagnostics": ra_sample_diagnostics,
        "build_coverage": coverage.iter().map(|c| json!({
            "build_config": c.build_config.as_str(),
            "crate_name": c.crate_name,
            "edge_count": c.edge_count,
            "evidence_source": c.evidence_source.as_str(),
        })).collect::<Vec<_>>(),
        "elapsed_ms": elapsed_ms,
    });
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
            "missing arguments for `parseltongue cbm <ARGS...>`"
        );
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
    let Some(query) = args.first() else {
        let _ = writeln!(
            io::stderr(),
            "missing SQL query: parseltongue sql \"<QUERY>\" [DIR]"
        );
        return ExitCode::from(2);
    };
    if args.len() > 2 {
        let _ = writeln!(io::stderr(), "usage: parseltongue sql \"<QUERY>\" [DIR]");
        return ExitCode::from(2);
    }
    let dir = args
        .get(1)
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    let db_path = default_db_path(&dir);
    match execute_readonly_sql_json(&db_path, query) {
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
        "sop" if args.len() == 1 => {
            let _ = write!(io::stdout(), "{SOP}");
            ExitCode::SUCCESS
        }
        "sop" => {
            let _ = writeln!(io::stderr(), "usage: {SOP_COMMAND}");
            ExitCode::from(2)
        }
        "index" => run_index_command(&args[1..]),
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

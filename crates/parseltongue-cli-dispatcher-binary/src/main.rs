#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

use parseltongue_core_row_types::{BuildConfigIdentityKey, V2RaOverlayExtractionResult};
use parseltongue_table_store_traits::{
    V2AdjacencyQueryPort, V2AdjacencyWritePort, V2OverlayDiagnosticPort,
};
use parseltongue_v2_rustc_adapter::{
    RustAnalyzerExternalOverlay, RustcThirMirCollector, V2IndexedAdjacencyStore,
    execute_v2_offline_query,
};
use serde_json::json;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

fn usage_text() -> &'static str {
    "Parseltongue v1.9.0 — Compiler-Grounded Rust Code Graph (Level 1 + Level 2 + RA Broken Overlay)

Usage:
  parseltongue index --workspace <DIR> --output <GRAPH.duckdb> [--features <F1,F2>] [--target-dir <DIR>]
  parseltongue <QUERY> --dataset-file-path <GRAPH.duckdb> [OPTIONS]

Queries (offline, <10 ms, zero compiler startup):
  search         --dataset-file-path <DB> --query <TEXT> [--limit N]
  callees        --dataset-file-path <DB> --entity <KEY>
  callers        --dataset-file-path <DB> --entity <KEY> [--hops N]
  impact         --dataset-file-path <DB> --entity <KEY>
  implicit-try   --dataset-file-path <DB>
  live-guards    --dataset-file-path <DB>
  unwind-cleanup --dataset-file-path <DB>
  vtable-unsize  --dataset-file-path <DB>

Exit codes: 0 ok | 1 internal/unrecovered build failure | 2 malformed | 3 not found | 4 dataset error
"
}

fn flag_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.windows(2)
        .find(|w| w[0] == flag)
        .map(|w| w[1].as_str())
}

fn run_index_command(args: &[String]) -> ExitCode {
    let Some(ws_str) =
        flag_value(args, "--workspace").or_else(|| flag_value(args, "--workspace-root-path-value"))
    else {
        let _ = writeln!(io::stderr(), "missing --workspace <DIR>");
        return ExitCode::from(2);
    };
    let Some(out_str) = flag_value(args, "--output")
        .or_else(|| flag_value(args, "--store-path"))
        .or_else(|| flag_value(args, "--dataset-output-file-path"))
    else {
        let _ = writeln!(io::stderr(), "missing --output <GRAPH.duckdb>");
        return ExitCode::from(2);
    };
    let features: Vec<String> = flag_value(args, "--features")
        .map(|s| {
            s.split(',')
                .map(str::trim)
                .filter(|f| !f.is_empty())
                .map(String::from)
                .collect()
        })
        .unwrap_or_default();
    let workspace_root = PathBuf::from(ws_str);
    let output_path = PathBuf::from(out_str);
    let target_dir = flag_value(args, "--target-dir").map_or_else(
        || std::env::temp_dir().join("parseltongue-v19-target"),
        PathBuf::from,
    );

    let start = Instant::now();
    let collector = RustcThirMirCollector::new(&workspace_root, &target_dir);
    let targets = match collector.discover_workspace_targets(&features) {
        Ok(t) => t,
        Err(err) => {
            let _ = writeln!(io::stderr(), "{err}");
            return ExitCode::from(1);
        }
    };

    // D02-00b: Load existing snapshot first so a failed target never erases prior compiler facts.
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

    // Cache one rust-analyzer LSIF + diagnostics run per broken workspace invocation.
    let mut cached_ra_overlay: Option<Result<V2RaOverlayExtractionResult, String>> = None;
    let mut ra_diagnostics_count = 0usize;
    let mut ra_sample_diagnostics: Vec<String> = Vec::new();
    let mut ra_version: Option<String> = None;
    let mut ra_overlaid_packages = std::collections::BTreeSet::new();

    for spec in &targets {
        let crate_name = spec.package_name.as_deref().unwrap_or("workspace");
        let build_cfg = BuildConfigIdentityKey(spec.build_config_label.clone());
        let l1 = collector.collect_level1_thir_calls(std::slice::from_ref(spec));
        let l2_try = collector.collect_level2_implicit_try(std::slice::from_ref(spec));
        let l2_mir = collector.collect_level2_mir_lifecycle(std::slice::from_ref(spec));
        match (l1, l2_try, l2_mir) {
            (Ok(r1), Ok(r2), Ok(r3)) => {
                level1_calls += r1.len();
                level2_implicit_try += r2.len();
                level2_mir_lifecycle += r3.len();
                let mut combined = Vec::with_capacity(r1.len() + r2.len() + r3.len());
                combined.extend(r1);
                combined.extend(r2);
                combined.extend(r3);
                if let Err(err) = store.replace_build_config_edges(&build_cfg, crate_name, combined)
                {
                    targets_failed.push(format!("{}: {err}", spec.build_config_label));
                } else {
                    targets_succeeded += 1;
                }
            }
            (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => {
                targets_failed.push(format!("{}: {e}", spec.build_config_label));

                let ra_result = cached_ra_overlay.get_or_insert_with(|| {
                    RustAnalyzerExternalOverlay::new()
                        .collect_broken_workspace_overlay_edges(&workspace_root, &build_cfg)
                        .map_err(|err| err.to_string())
                });

                match ra_result {
                    Ok(extracted) if !extracted.edges.is_empty() => {
                        ra_diagnostics_count = extracted.diagnostic_count;
                        ra_sample_diagnostics.clone_from(&extracted.sample_diagnostics);
                        ra_version = Some(extracted.rust_analyzer_version.clone());

                        if !ra_overlaid_packages.insert(crate_name.to_string()) {
                            // Workspace LSIF already captured this failing package via an earlier target.
                            targets_ra_overlay += 1;
                            continue;
                        }

                        let pkg_prefix = format!("{crate_name}/");
                        let has_pkg_scoped = extracted
                            .edges
                            .iter()
                            .any(|e| e.span.relative_file_path.starts_with(&pkg_prefix));
                        let mut target_edges: Vec<_> = extracted
                            .edges
                            .iter()
                            .filter(|e| {
                                !has_pkg_scoped
                                    || e.span.relative_file_path.starts_with(&pkg_prefix)
                            })
                            .cloned()
                            .collect();
                        for edge in &mut target_edges {
                            edge.build_config = build_cfg.clone();
                        }
                        match store.replace_build_config_edges(&build_cfg, crate_name, target_edges)
                        {
                            Ok(count) => {
                                targets_ra_overlay += 1;
                                level1_ra_overlay_edges += count;
                            }
                            Err(_) => {
                                if store.mark_shard_as_prior_build(&build_cfg, crate_name) {
                                    targets_prior_preserved += 1;
                                }
                            }
                        }
                    }
                    _ => {
                        // D02-00b: Never wipe a prior good shard when both rustc and RA yield nothing.
                        if store.mark_shard_as_prior_build(&build_cfg, crate_name) {
                            targets_prior_preserved += 1;
                        }
                    }
                }
            }
        }
    }

    let unrecovered_total_failure = targets_succeeded == 0 && targets_ra_overlay == 0;
    let should_persist = if unrecovered_total_failure {
        // Only persist if we preserved prior shards (updating their provenance to prior-build);
        // never overwrite an existing DB with an empty snapshot.
        targets_prior_preserved > 0 && store.total_edge_count() > 0
    } else {
        true
    };

    if should_persist && let Err(err) = store.persist_indexed_dataset_snapshot(&output_path) {
        let _ = writeln!(io::stderr(), "{err}");
        return ExitCode::from(4);
    }

    let level2_status = if targets_failed.is_empty() {
        "complete"
    } else if targets_succeeded > 0 {
        "partial_unavailable"
    } else {
        "unavailable"
    };

    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
    let doc = json!({
        "command": "index",
        "workspace_root": workspace_root.display().to_string(),
        "output_db_path": output_path.display().to_string(),
        "elapsed_ms": elapsed_ms,
        "targets_discovered": targets.len(),
        "targets_succeeded": targets_succeeded,
        "targets_ra_overlay": targets_ra_overlay,
        "targets_prior_preserved": targets_prior_preserved,
        "targets_failed": targets_failed,
        "total_edges_indexed": store.total_edge_count(),
        "level1_calls": level1_calls,
        "level1_ra_overlay_edges": level1_ra_overlay_edges,
        "level2_implicit_try": level2_implicit_try,
        "level2_mir_lifecycle": level2_mir_lifecycle,
        "level2_status": level2_status,
        "rust_analyzer_version": ra_version,
        "ra_diagnostics_count": ra_diagnostics_count,
        "ra_sample_diagnostics": ra_sample_diagnostics,
    });
    let _ = writeln!(io::stdout(), "{doc}");

    if unrecovered_total_failure {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first().map(String::as_str) else {
        let _ = write!(io::stdout(), "{}", usage_text());
        return ExitCode::SUCCESS;
    };
    if matches!(cmd, "-h" | "--help" | "help") {
        let _ = write!(io::stdout(), "{}", usage_text());
        return ExitCode::SUCCESS;
    }
    if matches!(cmd, "-V" | "--version") {
        let _ = writeln!(io::stdout(), "parseltongue {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    if cmd == "index" {
        return run_index_command(&args[1..]);
    }

    let Some(db_str) = flag_value(&args[1..], "--dataset-file-path")
        .or_else(|| flag_value(&args[1..], "--store-path"))
    else {
        let _ = writeln!(io::stderr(), "missing --dataset-file-path <GRAPH.duckdb>");
        return ExitCode::from(2);
    };

    let store = match V2IndexedAdjacencyStore::load_indexed_dataset_snapshot(&PathBuf::from(db_str))
    {
        Ok(s) => s,
        Err(err) => {
            let _ = writeln!(io::stderr(), "{err}");
            return ExitCode::from(4);
        }
    };

    let mut stdout = io::stdout();
    let mut stderr = io::stderr();
    let code = execute_v2_offline_query(&args, &store, &mut stdout, &mut stderr);
    ExitCode::from(code as u8)
}

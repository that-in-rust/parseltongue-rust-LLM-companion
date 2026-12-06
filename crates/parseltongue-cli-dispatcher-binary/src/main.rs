#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

use parseltongue_core_row_types::BuildConfigIdentityKey;
use parseltongue_table_store_traits::V2AdjacencyWritePort;
use parseltongue_v2_rustc_adapter::{
    RustcThirMirCollector, V2IndexedAdjacencyStore, WorkspaceIndexReport, execute_v2_offline_query,
};
use serde_json::json;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

fn usage_text() -> &'static str {
    "Parseltongue v1.9.0 — Compiler-Grounded Rust Code Graph (Level 1 + Level 2)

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

Exit codes: 0 ok | 1 internal | 2 malformed | 3 not found | 4 dataset error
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

    let mut store = V2IndexedAdjacencyStore::new();
    let mut targets_succeeded = 0usize;
    let mut targets_failed = Vec::new();
    let mut level1_calls = 0usize;
    let mut level2_implicit_try = 0usize;
    let mut level2_mir_lifecycle = 0usize;

    for spec in &targets {
        let crate_name = spec.package_name.as_deref().unwrap_or("workspace");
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
                if let Err(err) = store.replace_build_config_edges(
                    &BuildConfigIdentityKey(spec.build_config_label.clone()),
                    crate_name,
                    combined,
                ) {
                    targets_failed.push(format!("{}: {err}", spec.build_config_label));
                } else {
                    targets_succeeded += 1;
                }
            }
            (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => {
                targets_failed.push(format!("{}: {e}", spec.build_config_label));
            }
        }
    }

    if let Err(err) = store.persist_indexed_dataset_snapshot(&output_path) {
        let _ = writeln!(io::stderr(), "{err}");
        return ExitCode::from(4);
    }

    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
    let report = WorkspaceIndexReport {
        workspace_root: workspace_root.display().to_string(),
        output_db_path: output_path.display().to_string(),
        targets_discovered: targets.len(),
        targets_succeeded,
        targets_failed,
        total_edges_indexed: level1_calls + level2_implicit_try + level2_mir_lifecycle,
        level1_calls,
        level2_implicit_try,
        level2_mir_lifecycle,
    };
    let doc = json!({
        "command": "index",
        "workspace_root": report.workspace_root,
        "output_db_path": report.output_db_path,
        "elapsed_ms": elapsed_ms,
        "targets_discovered": report.targets_discovered,
        "targets_succeeded": report.targets_succeeded,
        "targets_failed": report.targets_failed,
        "total_edges_indexed": report.total_edges_indexed,
        "level1_calls": report.level1_calls,
        "level2_implicit_try": report.level2_implicit_try,
        "level2_mir_lifecycle": report.level2_mir_lifecycle,
    });
    let _ = writeln!(io::stdout(), "{doc}");
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first().map(String::as_str) else {
        let _ = write!(io::stderr(), "{}", usage_text());
        return ExitCode::from(2);
    };
    if cmd == "--help" || cmd == "-h" || cmd == "help" {
        let _ = write!(io::stdout(), "{}", usage_text());
        return ExitCode::SUCCESS;
    }
    if cmd == "--version" || cmd == "-V" {
        let _ = writeln!(io::stdout(), "parseltongue {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    if cmd == "index" || cmd == "map-workspace-full-run" {
        return run_index_command(&args[1..]);
    }

    let Some(db_str) = flag_value(&args[1..], "--dataset-file-path") else {
        let _ = writeln!(io::stderr(), "missing --dataset-file-path <GRAPH.duckdb>");
        return ExitCode::from(2);
    };
    let store = match V2IndexedAdjacencyStore::load_indexed_dataset_snapshot(
        PathBuf::from(db_str).as_path(),
    ) {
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

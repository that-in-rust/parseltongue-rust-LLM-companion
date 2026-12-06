#![allow(clippy::expect_used, clippy::unwrap_used)]

use parseltongue_core_row_types::{
    BuildConfigIdentityKey, EvidenceProvenanceKind, SemanticRelationKind, V2SemanticEdgeRecord,
    V2SourceSpanRange,
};
use parseltongue_table_store_traits::{
    V2AdjacencyQueryPort, V2AdjacencyWritePort, V2OverlayDiagnosticPort,
};
use parseltongue_v2_rustc_adapter::{
    RustAnalyzerExternalOverlay, RustcBuildTargetSpec, RustcThirMirCollector,
    V2IndexedAdjacencyStore, V2QueryExitCode, execute_v2_offline_query,
};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Instant;

fn fixture3_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../test-fixtures/fixture-3")
}

fn mini_redis_dir() -> PathBuf {
    fixture3_dir().join("mini-redis")
}

fn fixture3_target_dir() -> PathBuf {
    PathBuf::from("/tmp/fixture3-target")
}

fn load_jsonl(path: &Path) -> Vec<Value> {
    let raw = std::fs::read_to_string(path).expect("frozen fixture jsonl must exist");
    raw.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str::<Value>(line).expect("valid jsonl row"))
        .collect()
}

fn fixture3_level1_targets() -> Vec<RustcBuildTargetSpec> {
    vec![
        RustcBuildTargetSpec {
            package_name: None,
            features: vec![],
            target_kind: "lib".to_string(),
            target_name: None,
            build_config_label: "default:lib".to_string(),
        },
        RustcBuildTargetSpec {
            package_name: None,
            features: vec![],
            target_kind: "bin".to_string(),
            target_name: Some("mini-redis-cli".to_string()),
            build_config_label: "default:bin:mini-redis-cli".to_string(),
        },
        RustcBuildTargetSpec {
            package_name: None,
            features: vec![],
            target_kind: "bin".to_string(),
            target_name: Some("mini-redis-server".to_string()),
            build_config_label: "default:bin:mini-redis-server".to_string(),
        },
        RustcBuildTargetSpec {
            package_name: None,
            features: vec!["otel".to_string()],
            target_kind: "bin".to_string(),
            target_name: Some("mini-redis-server".to_string()),
            build_config_label: "otel:bin:mini-redis-server".to_string(),
        },
    ]
}

fn fixture3_try_targets() -> Vec<RustcBuildTargetSpec> {
    vec![
        RustcBuildTargetSpec {
            package_name: None,
            features: vec![],
            target_kind: "lib".to_string(),
            target_name: None,
            build_config_label: "default:lib".to_string(),
        },
        RustcBuildTargetSpec {
            package_name: None,
            features: vec![],
            target_kind: "bin".to_string(),
            target_name: Some("mini-redis-cli".to_string()),
            build_config_label: "default:bin:mini-redis-cli".to_string(),
        },
        RustcBuildTargetSpec {
            package_name: None,
            features: vec![],
            target_kind: "bin".to_string(),
            target_name: Some("mini-redis-server".to_string()),
            build_config_label: "default:bin:mini-redis-server".to_string(),
        },
    ]
}

fn fixture3_mir_targets() -> Vec<RustcBuildTargetSpec> {
    vec![
        RustcBuildTargetSpec {
            package_name: None,
            features: vec![],
            target_kind: "lib".to_string(),
            target_name: None,
            build_config_label: "default:lib".to_string(),
        },
        RustcBuildTargetSpec {
            package_name: None,
            features: vec![],
            target_kind: "bin".to_string(),
            target_name: Some("mini-redis-server".to_string()),
            build_config_label: "default:bin:mini-redis-server".to_string(),
        },
    ]
}

#[test]
fn test_construct_typed_v2_records() {
    let record = V2SemanticEdgeRecord {
        build_config: BuildConfigIdentityKey("default:lib".to_string()),
        relation: SemanticRelationKind::ImplicitTry,
        owner: "parse::next_string".to_string(),
        target: "FromResidual".to_string(),
        span: V2SourceSpanRange {
            relative_file_path: "src/parse.rs".to_string(),
            line_columns: [57, 26, 57, 27],
            byte_range: Some([100, 101]),
        },
        evidence_source: EvidenceProvenanceKind::RustcMir,
        from_hir_call: None,
        syntax_context: None,
        detail_label: Some("Result<String, ParseError>".to_string()),
        secondary_type: Some("Result<!, ParseError>".to_string()),
        basic_block: Some("bb2".to_string()),
        local_slot: None,
        guard_types: vec![],
    };
    let mut store = V2IndexedAdjacencyStore::new();
    let written = store
        .replace_build_config_edges(&record.build_config, "mini_redis", vec![record.clone()])
        .expect("v2 store write must succeed");
    assert_eq!(written, 1);
    let out = store
        .query_outgoing_semantic_edges(&record.owner, Some(SemanticRelationKind::ImplicitTry))
        .expect("v2 outgoing query must succeed");
    assert_eq!(out, vec![record]);
}

#[test]
fn test_query_indexed_adjacency_latency() {
    let collector = RustcThirMirCollector::new(mini_redis_dir(), fixture3_target_dir());
    let l1 = collector
        .collect_level1_thir_calls(&fixture3_level1_targets())
        .expect("l1 collection must succeed");
    let l2_try = collector
        .collect_level2_implicit_try(&fixture3_try_targets())
        .expect("l2 try collection must succeed");
    let l2_mir = collector
        .collect_level2_mir_lifecycle(&fixture3_mir_targets())
        .expect("l2 mir collection must succeed");

    let mut store = V2IndexedAdjacencyStore::new();
    let mut combined = Vec::with_capacity(l1.len() + l2_try.len() + l2_mir.len());
    combined.extend(l1);
    combined.extend(l2_try);
    combined.extend(l2_mir);
    let total = combined.len();
    assert_eq!(total, 3384);

    store
        .replace_build_config_edges(
            &BuildConfigIdentityKey("fixture3:all".to_string()),
            "mini_redis",
            combined,
        )
        .expect("bulk insert must succeed");

    let tmp = tempfile::tempdir().expect("tempdir");
    let db_path = tmp.path().join("fixture3-v2.duckdb");
    store
        .persist_indexed_dataset_snapshot(&db_path)
        .expect("duckdb snapshot persist must succeed");
    let reloaded =
        V2IndexedAdjacencyStore::load_indexed_dataset_snapshot(&db_path).expect("reload duckdb");

    let candidates = reloaded
        .search_entities_by_query("shutdown_purge_task", 10)
        .expect("search must succeed");
    let target_key = candidates
        .iter()
        .find(|k| k.contains("::db::") && k.ends_with("shutdown_purge_task"))
        .expect("shutdown_purge_task entity must exist");

    let start = Instant::now();
    let incoming = reloaded
        .query_incoming_semantic_edges(target_key, None, 1)
        .expect("incoming query");
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
    println!(
        "DuckDB reloaded indexed adjacency query latency: {elapsed_ms:.4} ms ({} incoming edges)",
        incoming.len()
    );
    assert!(!incoming.is_empty());
    assert!(
        elapsed_ms < 10.0,
        "indexed adjacency query took {elapsed_ms:.3} ms (must be < 10 ms)"
    );
}

#[test]
fn test_match_fixture3_level1_calls() {
    let collector = RustcThirMirCollector::new(mini_redis_dir(), fixture3_target_dir());
    let actual = collector
        .collect_level1_thir_calls(&fixture3_level1_targets())
        .expect("l1 collection must succeed");
    let frozen = load_jsonl(&fixture3_dir().join("expected-dataset/l1-calls-and-items.jsonl"));
    assert_eq!(actual.len(), frozen.len());

    let actual_keys: BTreeSet<_> = actual
        .iter()
        .map(|r| {
            (
                r.build_config.as_str().to_string(),
                r.owner.clone(),
                r.target.clone(),
                r.relation.as_str().to_string(),
                r.span.relative_file_path.clone(),
                r.span.line_columns,
                r.span.byte_range,
                r.from_hir_call,
            )
        })
        .collect();
    let frozen_keys: BTreeSet<_> = frozen
        .iter()
        .map(|v| {
            let lc = v["line_columns"].as_array().expect("lc");
            let br = v["byte_range"]
                .as_array()
                .map(|a| [a[0].as_u64().expect("b0"), a[1].as_u64().expect("b1")]);
            (
                v["build_config"].as_str().expect("bc").to_string(),
                v["owner"].as_str().expect("owner").to_string(),
                v["callee"].as_str().expect("callee").to_string(),
                v["call_kind"].as_str().expect("kind").to_string(),
                v["file"].as_str().expect("file").to_string(),
                [
                    lc[0].as_u64().expect("l0") as u32,
                    lc[1].as_u64().expect("l1") as u32,
                    lc[2].as_u64().expect("l2") as u32,
                    lc[3].as_u64().expect("l3") as u32,
                ],
                br,
                v["from_hir_call"].as_bool(),
            )
        })
        .collect();
    assert_eq!(actual_keys, frozen_keys);
}

#[test]
fn test_match_fixture3_implicit_try() {
    let collector = RustcThirMirCollector::new(mini_redis_dir(), fixture3_target_dir());
    let actual = collector
        .collect_level2_implicit_try(&fixture3_try_targets())
        .expect("l2 try collection must succeed");
    let frozen = load_jsonl(&fixture3_dir().join("expected-dataset/l2-implicit-try.jsonl"));
    assert_eq!(actual.len(), frozen.len());

    let actual_keys: BTreeSet<_> = actual
        .iter()
        .map(|r| {
            (
                r.build_config.as_str().to_string(),
                r.owner.clone(),
                r.span.relative_file_path.clone(),
                r.span.line_columns,
                r.span.byte_range,
                r.detail_label.clone().unwrap_or_default(),
                r.secondary_type.clone().unwrap_or_default(),
            )
        })
        .collect();
    let frozen_keys: BTreeSet<_> = frozen
        .iter()
        .map(|v| {
            let lc = v["line_columns"].as_array().expect("lc");
            let br = v["byte_range"]
                .as_array()
                .map(|a| [a[0].as_u64().expect("b0"), a[1].as_u64().expect("b1")]);
            (
                v["build_config"].as_str().expect("bc").to_string(),
                v["owner"].as_str().expect("owner").to_string(),
                v["file"].as_str().expect("file").to_string(),
                [
                    lc[0].as_u64().expect("l0") as u32,
                    lc[1].as_u64().expect("l1") as u32,
                    lc[2].as_u64().expect("l2") as u32,
                    lc[3].as_u64().expect("l3") as u32,
                ],
                br,
                v["target_return_type"].as_str().expect("trt").to_string(),
                v["residual_type"].as_str().expect("rt").to_string(),
            )
        })
        .collect();
    assert_eq!(actual_keys, frozen_keys);
}

#[test]
fn test_match_fixture3_drop_unsize() {
    let collector = RustcThirMirCollector::new(mini_redis_dir(), fixture3_target_dir());
    let actual = collector
        .collect_level2_mir_lifecycle(&fixture3_mir_targets())
        .expect("l2 mir collection must succeed");
    let frozen = load_jsonl(&fixture3_dir().join("expected-dataset/l2-drop-guards-vtables.jsonl"));

    let filter_rel =
        |rel: &str| matches!(rel, "implicit_drop" | "unwind_cleanup" | "vtable_unsize");
    let actual_keys: BTreeSet<_> = actual
        .iter()
        .filter(|r| filter_rel(r.relation.as_str()))
        .map(|r| {
            (
                r.build_config.as_str().to_string(),
                r.relation.as_str().to_string(),
                r.owner.clone(),
                r.target.clone(),
                r.span.relative_file_path.clone(),
                r.span.line_columns,
                r.span.byte_range,
            )
        })
        .collect();
    let frozen_keys: BTreeSet<_> = frozen
        .iter()
        .filter(|v| filter_rel(v["relation"].as_str().expect("rel")))
        .map(|v| {
            let lc = v["line_columns"].as_array().expect("lc");
            let br = v["byte_range"]
                .as_array()
                .map(|a| [a[0].as_u64().expect("b0"), a[1].as_u64().expect("b1")]);
            (
                v["build_config"].as_str().expect("bc").to_string(),
                v["relation"].as_str().expect("rel").to_string(),
                v["owner"].as_str().expect("owner").to_string(),
                v["target_type"].as_str().expect("ty").to_string(),
                v["file"].as_str().expect("file").to_string(),
                [
                    lc[0].as_u64().expect("l0") as u32,
                    lc[1].as_u64().expect("l1") as u32,
                    lc[2].as_u64().expect("l2") as u32,
                    lc[3].as_u64().expect("l3") as u32,
                ],
                br,
            )
        })
        .collect();
    assert_eq!(actual_keys, frozen_keys);
}

#[test]
fn test_exclude_released_guard_calls() {
    let collector = RustcThirMirCollector::new(mini_redis_dir(), fixture3_target_dir());
    let actual = collector
        .collect_level2_mir_lifecycle(&fixture3_mir_targets())
        .expect("l2 mir collection must succeed");

    let live_guards: Vec<_> = actual
        .iter()
        .filter(|r| r.relation == SemanticRelationKind::LiveGuardAtCall)
        .collect();
    let released_guards: Vec<_> = actual
        .iter()
        .filter(|r| r.relation == SemanticRelationKind::NegativeGuardReleasedBeforeCall)
        .collect();
    assert_eq!(live_guards.len(), 33);
    assert_eq!(released_guards.len(), 4);

    let false_notify = live_guards
        .iter()
        .any(|r| r.owner.contains("shutdown_purge_task") && r.target.contains("notify_one"));
    assert!(
        !false_notify,
        "notify_one after drop(state) must NOT be live_guard_at_call"
    );

    let true_neg_notify = released_guards
        .iter()
        .any(|r| r.owner.contains("shutdown_purge_task") && r.target.contains("notify_one"));
    assert!(
        true_neg_notify,
        "notify_one after drop(state) must be recorded as negative exclusion"
    );
}

#[test]
fn test_verify_broken_overlay_truthfulness() {
    let overlay = RustAnalyzerExternalOverlay::new();
    let ra = overlay
        .collect_analyzer_crosscheck_summary(&mini_redis_dir())
        .expect("ra crosscheck must succeed");
    assert_eq!(ra.otel_inactive_regions.len(), 5);
    assert!(ra.lsif_vertex_count > 10_000);

    let cases = overlay
        .evaluate_broken_overlay_cases(&mini_redis_dir(), &fixture3_target_dir())
        .expect("broken overlay cases must run");
    assert_eq!(cases.len(), 3);
    for case in &cases {
        assert!(case.rustc_exit_code > 0);
        assert!(case.untouched_modules_must_retain_rustc_facts);
        if case.fault_kind == "borrowck_error" {
            assert!(case.rustc_error_codes.iter().any(|c| c == "E0382"));
            assert_eq!(case.ra_diagnostic_count, 0);
        } else {
            assert!(case.ra_diagnostic_count > 0);
        }
    }
}

#[test]
fn test_execute_end_to_end_cli_apis() {
    let collector = RustcThirMirCollector::new(mini_redis_dir(), fixture3_target_dir());
    let l1 = collector
        .collect_level1_thir_calls(&fixture3_level1_targets())
        .expect("l1");
    let l2_try = collector
        .collect_level2_implicit_try(&fixture3_try_targets())
        .expect("l2 try");
    let l2_mir = collector
        .collect_level2_mir_lifecycle(&fixture3_mir_targets())
        .expect("l2 mir");

    let mut store = V2IndexedAdjacencyStore::new();
    let mut all = Vec::new();
    all.extend(l1);
    all.extend(l2_try);
    all.extend(l2_mir);
    store
        .replace_build_config_edges(
            &BuildConfigIdentityKey("fixture3:e2e".to_string()),
            "mini_redis",
            all,
        )
        .expect("write");

    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let code = execute_v2_offline_query(
        &[
            "search".to_string(),
            "--query".to_string(),
            "shutdown_purge_task".to_string(),
        ],
        &store,
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(code, V2QueryExitCode::Success);
    assert!(stderr.is_empty());
    let doc: Value = serde_json::from_slice(&stdout).expect("valid json");
    assert!(!doc["matches"].as_array().expect("matches").is_empty());

    stdout.clear();
    let code_try = execute_v2_offline_query(
        &["implicit-try".to_string()],
        &store,
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(code_try, V2QueryExitCode::Success);
    let try_doc: Value = serde_json::from_slice(&stdout).expect("valid json");
    assert_eq!(try_doc["rows"].as_array().expect("rows").len(), 138);

    stdout.clear();
    let code_impact = execute_v2_offline_query(
        &[
            "impact".to_string(),
            "--entity".to_string(),
            "db::Db::shutdown_purge_task".to_string(),
        ],
        &store,
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(code_impact, V2QueryExitCode::Success);
    let impact_doc: Value = serde_json::from_slice(&stdout).expect("valid impact json");
    assert_eq!(impact_doc["command"], "impact");
    assert!(
        !impact_doc["build_coverage"]
            .as_array()
            .expect("cov")
            .is_empty()
    );

    stdout.clear();
    let code_bad = execute_v2_offline_query(
        &["unknown-subcommand".to_string()],
        &store,
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(code_bad, V2QueryExitCode::MalformedRequest);
}

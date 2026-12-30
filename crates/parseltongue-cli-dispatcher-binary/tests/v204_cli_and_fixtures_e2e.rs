#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;

fn parseltongue_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_parseltongue"))
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

fn copy_dir_recursive(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let ty = entry.file_type().unwrap();
        let name = entry.file_name();
        if name == "target" || name == ".parseltongue" {
            continue;
        }
        let to = dst.join(name);
        if ty.is_dir() {
            copy_dir_recursive(&entry.path(), &to);
        } else {
            fs::copy(entry.path(), to).unwrap();
        }
    }
}

#[test]
fn test_fixture1_itoa_macro_impls_and_empty_diags() {
    let tmp = TempDir::new().unwrap();
    let fx1 = tmp.path().join("itoa");
    copy_dir_recursive(&workspace_root().join("test-fixtures/fixture-1/itoa"), &fx1);

    let idx = Command::new(parseltongue_bin())
        .args(["index_workspace_code_graph", fx1.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        idx.status.success(),
        "fixture-1 index failed: {}",
        String::from_utf8_lossy(&idx.stderr)
    );
    let idx_json: Value = serde_json::from_slice(&idx.stdout).unwrap();
    assert!(
        idx_json["available_features"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f == "no-panic")
    );
    assert!(idx_json["trait_impls_indexed"].as_u64().unwrap() >= 4);

    let insp = Command::new(parseltongue_bin())
        .args([
            "inspect_symbol_full_context",
            "--full",
            "--limit",
            "0",
            "--max-bytes",
            "0",
            "src/lib.rs",
            fx1.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(insp.status.success());
    let card: Value = serde_json::from_slice(&insp.stdout).unwrap();
    let verified = card["trait_impls"]["verified_impls"].as_array().unwrap();
    assert!(
        verified.len() >= 6,
        "expected Default + inherent Buffer + derive Clone + 4 macro Sealed impls, got: {verified:?}"
    );
    let macro_count = verified
        .iter()
        .filter(|i| {
            i["impl_kind"] == "macro_expanded" && i["evidence_source"] == "rustc_thir_macro_impl"
        })
        .count();
    assert!(
        macro_count >= 4,
        "expected >= 4 distinct macro_expanded {{impl#N}} rows, got {macro_count}"
    );

    // Unconditional 0-row v2_diagnostics query must succeed without Catalog Error
    let sql = Command::new(parseltongue_bin())
        .args([
            "run_readonly_sql_query",
            "SELECT COUNT(*) AS n FROM v2_diagnostics",
            fx1.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        sql.status.success(),
        "v2_diagnostics SQL failed: {}",
        String::from_utf8_lossy(&sql.stderr)
    );
}

#[test]
fn test_fixture2_multifeature_inspect_cooldown_and_cbm_guardrail() {
    let tmp = TempDir::new().unwrap();
    let fx2 = tmp.path().join("fixture-2");
    copy_dir_recursive(&workspace_root().join("test-fixtures/fixture-2"), &fx2);

    // 1. Default index discovers both features + proc-macro target
    let idx1 = Command::new(parseltongue_bin())
        .args(["index_workspace_code_graph", fx2.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        idx1.status.success(),
        "fixture-2 index failed: {}",
        String::from_utf8_lossy(&idx1.stderr)
    );
    let j1: Value = serde_json::from_slice(&idx1.stdout).unwrap();
    let avail = j1["available_features"].as_array().unwrap();
    assert!(avail.iter().any(|f| f == "audit"));
    assert!(avail.iter().any(|f| f == "serde_mode"));
    let inactive = j1["inactive_code_files"].as_array().unwrap();
    assert!(
        inactive
            .iter()
            .any(|f| f.as_str().unwrap_or("").ends_with("serde_bridge.rs")),
        "expected serde_bridge.rs in inactive_code_files under default features: {inactive:?}"
    );
    assert!(
        !inactive
            .iter()
            .any(|f| f.as_str().unwrap_or("").contains("tests/smoke.rs")),
        "tests/smoke.rs must NOT be flagged as inactive: {inactive:?}"
    );

    // 2. Inspect inactive file under default features gives feature hint
    let insp_file = Command::new(parseltongue_bin())
        .args([
            "inspect_symbol_full_context",
            "codec-core/src/serde_bridge.rs",
            fx2.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(insp_file.status.success());
    let fcard: Value = serde_json::from_slice(&insp_file.stdout).unwrap();
    assert_eq!(fcard["query_kind"], "file");
    assert!(
        fcard["cfg_status"]["inactive_feature_hint"]
            .as_str()
            .unwrap()
            .contains("serde_mode")
    );

    // 3. Index with --features audit,serde_mode and inspect FastCodec in one call
    let idx2 = Command::new(parseltongue_bin())
        .args([
            "index_workspace_code_graph",
            "--features",
            "audit,serde_mode",
            fx2.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(idx2.status.success());
    let insp_sym = Command::new(parseltongue_bin())
        .args([
            "inspect_symbol_full_context",
            "FastCodec",
            fx2.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(insp_sym.status.success());
    let scard: Value = serde_json::from_slice(&insp_sym.stdout).unwrap();
    let fast_verified = scard["trait_impls"]["verified_impls"].as_array().unwrap();
    assert!(!fast_verified.is_empty());
    let fast_codec_impl = fast_verified
        .iter()
        .find(|i| i["trait_name"] == "Codec" && i["impl_type"] == "FastCodec")
        .expect("expected impl Codec for FastCodec");
    assert_eq!(
        fast_codec_impl["inherited_default_methods"],
        serde_json::json!(["is_compact"]),
        "FastCodec must inherit default method is_compact: {fast_codec_impl}"
    );
    assert!(
        !scard["mir_hazards"]["lock_guards_held"]
            .as_array()
            .unwrap()
            .is_empty(),
        "expected FastCodec::encode MutexGuard hazard via span join: {scard}"
    );

    // 3b. Feature-gated symbol absent from default-feature RA still resolves via v2_edges fallback
    let insp_feat = Command::new(parseltongue_bin())
        .args([
            "inspect_symbol_full_context",
            "encode_framed_json",
            fx2.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(insp_feat.status.success());
    let feat_card: Value = serde_json::from_slice(&insp_feat.stdout).unwrap();
    assert!(
        !feat_card["mir_hazards"]["implicit_try"]
            .as_array()
            .unwrap()
            .is_empty(),
        "expected implicit_try for feature-gated encode_framed_json: {feat_card}"
    );

    // 4. Edit a .rs file -> index skips within 180s cooldown -> reindex bypasses immediately
    let lib_rs = fx2.join("codec-core/src/lib.rs");
    let mut src = fs::read_to_string(&lib_rs).unwrap();
    src.push_str("\n// minor edit\n");
    fs::write(&lib_rs, src).unwrap();
    let cd = Command::new(parseltongue_bin())
        .args(["index_workspace_code_graph", fx2.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(cd.status.success());
    let jcd: Value = serde_json::from_slice(&cd.stdout).unwrap();
    assert_eq!(jcd["cooldown_skipped"], true);
    assert_eq!(jcd["freshness"], "stale");

    let reidx = Command::new(parseltongue_bin())
        .args(["rebuild_workspace_code_graph", fx2.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(reidx.status.success());
    let jre: Value = serde_json::from_slice(&reidx.stdout).unwrap();
    assert_eq!(jre["cooldown_skipped"], false);
    assert_eq!(jre["reused"], false);

    // Clean fresh-store reindex wiped the prior audit,serde_mode shard
    let meta_sql = Command::new(parseltongue_bin())
        .args([
            "run_readonly_sql_query",
            "SELECT features_csv FROM v2_index_metadata",
            fx2.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(meta_sql.status.success());
    let mdoc: Value = serde_json::from_slice(&meta_sql.stdout).unwrap();
    assert_eq!(
        mdoc["row_count"].as_u64(),
        Some(1),
        "clean reindex must leave only the freshly built shard: {mdoc}"
    );

    // 5. CBM guardrail rejects hallucinated tool name with exit code 2
    let bad_cbm = Command::new(parseltongue_bin())
        .args([
            "run_codebase_memory_tool",
            "search_pattern",
            "--pattern",
            "Codec",
        ])
        .output()
        .unwrap();
    assert_eq!(bad_cbm.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&bad_cbm.stderr);
    assert!(stderr.contains("search_graph") && stderr.contains("search_code"));
}

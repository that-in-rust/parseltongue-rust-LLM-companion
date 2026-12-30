#![forbid(unsafe_code)]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

fn parseltongue_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_parseltongue"))
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root")
        .to_path_buf()
}

fn fixture_dir(rel: &str) -> PathBuf {
    repo_root().join("test-fixtures").join(rel)
}

fn run_pt(args: &[&str], target_dir: &Path) -> (bool, String, String) {
    let out = Command::new(parseltongue_bin())
        .args(args)
        .env("PARSELTONGUE_TARGET_DIR", target_dir)
        .output()
        .expect("spawn parseltongue");
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn test_cli_responses_include_example_queries() {
    let fix1 = fixture_dir("fixture-1/itoa");
    let target_dir = std::env::temp_dir().join("pt-v205-e2e-fix1");

    let (ok, stdout, stderr) = run_pt(
        &["rebuild_workspace_code_graph", fix1.to_str().expect("utf8")],
        &target_dir,
    );
    assert!(ok, "reindex failed: {stderr}");
    let j: Value = serde_json::from_str(&stdout).expect("json");
    assert_eq!(
        j["features"].as_str(),
        Some(""),
        "default features must be empty string"
    );
    assert!(
        j["sop_reminder"]
            .as_str()
            .is_some_and(|s| s.contains("parseltongue show_agent_operating_guide")),
        "missing sop_reminder in index output: {j}"
    );
    let examples = j["example_queries"]
        .as_array()
        .expect("example_queries array in index");
    assert!(
        (5..=6).contains(&examples.len()),
        "expected 5-6 example_queries, got {}",
        examples.len()
    );

    let (ok, stdout, stderr) = run_pt(
        &[
            "inspect_symbol_full_context",
            "--hints",
            "Buffer",
            fix1.to_str().expect("utf8"),
        ],
        &target_dir,
    );
    assert!(ok, "inspect failed: {stderr}");
    let ji: Value = serde_json::from_str(&stdout).expect("json");
    assert!(
        ji["sop_reminder"].as_str().is_some(),
        "missing sop_reminder in inspect --hints"
    );
    assert!(
        (5..=6).contains(&ji["example_queries"].as_array().map_or(0, Vec::len)),
        "expected 5-6 example_queries in inspect --hints"
    );

    let (ok, stdout, stderr) = run_pt(
        &[
            "run_readonly_sql_query",
            "--hints",
            "SELECT evidence_source FROM v2_diagnostics LIMIT 5",
            fix1.to_str().expect("utf8"),
        ],
        &target_dir,
    );
    assert!(ok, "sql failed: {stderr}");
    let js: Value = serde_json::from_str(&stdout).expect("json");
    assert!(
        js["sop_reminder"].as_str().is_some(),
        "missing sop_reminder in sql --hints"
    );
    assert!(
        (5..=6).contains(&js["example_queries"].as_array().map_or(0, Vec::len)),
        "expected 5-6 example_queries in sql --hints"
    );
    let rows = js["rows"].as_array().expect("rows");
    assert!(!rows.is_empty(), "fixture 1 has 1 inactive_code diagnostic");
    assert_eq!(rows[0]["evidence_source"].as_str(), Some("rust_analyzer"));

    let (ok, stdout, stderr) = run_pt(
        &[
            "run_readonly_sql_query",
            "--no-hints",
            "SELECT COUNT(*) FROM v2_edges",
            fix1.to_str().expect("utf8"),
        ],
        &target_dir,
    );
    assert!(ok, "sql --no-hints failed: {stderr}");
    let js_quiet: Value = serde_json::from_str(&stdout).expect("json");
    assert!(
        js_quiet.get("sop_reminder").is_none(),
        "--no-hints must omit sop_reminder"
    );
    assert!(
        js_quiet.get("example_queries").is_none(),
        "--no-hints must omit example_queries"
    );

    for q in examples {
        let cmd_str = q.as_str().expect("string");
        if let Some(after) = cmd_str.strip_prefix("parseltongue run_readonly_sql_query \"")
            && let Some((sql, _)) = after.rsplit_once("\" .")
        {
            let (q_ok, _, q_err) = run_pt(
                &[
                    "run_readonly_sql_query",
                    "--no-hints",
                    sql,
                    fix1.to_str().expect("utf8"),
                ],
                &target_dir,
            );
            assert!(q_ok, "example_query SQL failed: {sql}\nstderr: {q_err}");
        }
    }
}

#[test]
fn test_skill_install_matches_embedded_sop() {
    let tmp = std::env::temp_dir().join("pt-v205-skill-install");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).expect("mkdir");

    let (ok, stdout, stderr) = run_pt(
        &[
            "show_agent_operating_guide",
            "--install",
            "--repo",
            tmp.to_str().expect("utf8"),
        ],
        &tmp,
    );
    assert!(ok, "sop --install failed: {stderr}");
    let j: Value = serde_json::from_str(&stdout).expect("json");
    assert_eq!(j["installed"].as_bool(), Some(true));

    let installed_path = tmp.join(".agents/skills/parseltongue-rust-navigation/SKILL.md");
    let installed = std::fs::read_to_string(&installed_path).expect("read installed skill");
    let sop = std::fs::read_to_string(repo_root().join("docs/parseltongue-sop/SOP.md"))
        .expect("read SOP.md");
    assert!(installed.starts_with("---\nname: parseltongue-rust-navigation\n"));
    assert!(
        installed.contains(sop.trim()),
        "installed SKILL.md must contain full SOP.md body"
    );
    assert!(
        !installed.contains("parseltongue lookup "),
        "installed SKILL.md must not contain legacy lookup command"
    );
    for command in [
        "find_symbol_exact_definition",
        "search_workspace_source_text",
        "show_symbol_source_snippet",
        "show_session_query_history",
    ] {
        assert!(
            installed.contains(&format!("parseltongue {command} ")),
            "missing {command}"
        );
    }

    let repo_skill = std::fs::read_to_string(
        repo_root().join(".agents/skills/parseltongue-rust-navigation/SKILL.md"),
    )
    .expect("read repo SKILL.md");
    assert_eq!(
        repo_skill.trim(),
        installed.trim(),
        "repo SKILL.md must stay synchronized with `parseltongue show_agent_operating_guide --install`"
    );

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn test_fixture2_captures_zero_call_macro_impls() {
    let fix2 = fixture_dir("fixture-2");
    let target_dir = std::env::temp_dir().join("pt-v205-e2e-fix2");

    let (ok, _, stderr) = run_pt(
        &["rebuild_workspace_code_graph", fix2.to_str().expect("utf8")],
        &target_dir,
    );
    assert!(ok, "fixture-2 reindex failed: {stderr}");

    let (ok, stdout, stderr) = run_pt(
        &[
            "run_readonly_sql_query",
            "--no-hints",
            "SELECT impl_type, overridden_methods_json, evidence_source FROM v2_trait_impls WHERE impl_kind = 'macro_expanded'",
            fix2.to_str().expect("utf8"),
        ],
        &target_dir,
    );
    assert!(ok, "fixture-2 sql failed: {stderr}");
    let j: Value = serde_json::from_str(&stdout).expect("json");
    let rows = j["rows"].as_array().expect("rows");
    let codec_tag_rows = rows
        .iter()
        .filter(|r| {
            r["overridden_methods_json"]
                .as_str()
                .is_some_and(|m| m.contains("codec_tag"))
        })
        .count();
    assert_eq!(
        codec_tag_rows, 2,
        "expected both #[derive(CodecTag)] zero-call macro impls (FastCodec + CompactCodec), got rows: {rows:?}"
    );
}

#[test]
fn test_fixture3_excludes_barrel_files_inactive() {
    let fix3 = fixture_dir("fixture-3/mini-redis");
    let target_dir = std::env::temp_dir().join("pt-v205-e2e-fix3");

    let (ok, stdout, stderr) = run_pt(
        &["rebuild_workspace_code_graph", fix3.to_str().expect("utf8")],
        &target_dir,
    );
    assert!(ok, "fixture-3 reindex failed: {stderr}");
    let j: Value = serde_json::from_str(&stdout).expect("json");
    let inactive = j["inactive_code_files"]
        .as_array()
        .expect("inactive_code_files array");
    assert!(
        inactive.is_empty(),
        "Fixture 3 pure re-export barrel files (src/lib.rs, src/clients/mod.rs) must NOT be flagged inactive, got: {inactive:?}"
    );

    // Verify every fenced ```sql query in docs/parseltongue-sop/SOP.md executes cleanly against Fixture 3
    let sop = std::fs::read_to_string(repo_root().join("docs/parseltongue-sop/SOP.md"))
        .expect("read SOP.md");
    let mut in_sql = false;
    let mut buf = String::new();
    let mut executed = 0usize;
    for line in sop.lines() {
        let trimmed = line.trim();
        if trimmed == "```sql" {
            in_sql = true;
            buf.clear();
            continue;
        }
        if in_sql && trimmed == "```" {
            in_sql = false;
            let sql = buf
                .replace("<Trait>", "Drop")
                .replace("<Type>", "Db")
                .replace("<file>", "db.rs")
                .replace("<Symbol>", "new");
            let (q_ok, _, q_err) = run_pt(
                &[
                    "run_readonly_sql_query",
                    "--no-hints",
                    &sql,
                    fix3.to_str().expect("utf8"),
                ],
                &target_dir,
            );
            assert!(
                q_ok,
                "SOP.md SQL failed on Fixture 3: {sql}\nstderr: {q_err}"
            );
            executed += 1;
            continue;
        }
        if in_sql {
            buf.push_str(line);
            buf.push('\n');
        }
    }
    assert!(
        executed >= 4,
        "expected >= 4 executable SQL queries in SOP.md, ran {executed}"
    );
}

#[test]
fn test_cli_config_sets_cooldown_seconds() {
    let tmp = std::env::temp_dir().join("pt-v206-cli-config");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).expect("mkdir");

    // Default config reports 300 seconds
    let (ok, stdout, stderr) = run_pt(
        &["manage_workspace_index_config", tmp.to_str().expect("utf8")],
        &tmp,
    );
    assert!(ok, "config default failed: {stderr}");
    let j: Value = serde_json::from_str(&stdout).expect("json");
    assert_eq!(j["cooldown_secs"].as_u64(), Some(300));
    assert_eq!(j["source"].as_str(), Some("default"));

    // Persist cooldown_secs = 1 (immediate reindex on code change)
    let (ok, stdout, stderr) = run_pt(
        &[
            "manage_workspace_index_config",
            "--cooldown-secs",
            "1",
            tmp.to_str().expect("utf8"),
        ],
        &tmp,
    );
    assert!(ok, "config set failed: {stderr}");
    let j2: Value = serde_json::from_str(&stdout).expect("json");
    assert_eq!(j2["cooldown_secs"].as_u64(), Some(1));
    assert_eq!(j2["source"].as_str(), Some("config_file"));

    // Subsequent read reflects persisted value
    let (ok, stdout, stderr) = run_pt(
        &["manage_workspace_index_config", tmp.to_str().expect("utf8")],
        &tmp,
    );
    assert!(ok, "config readback failed: {stderr}");
    let j3: Value = serde_json::from_str(&stdout).expect("json");
    assert_eq!(j3["cooldown_secs"].as_u64(), Some(1));
    assert_eq!(j3["source"].as_str(), Some("config_file"));

    // Invalid value fails with non-zero exit and preserves persisted file
    let (ok_bad, _, _) = run_pt(
        &[
            "manage_workspace_index_config",
            "--cooldown-secs",
            "-5",
            tmp.to_str().expect("utf8"),
        ],
        &tmp,
    );
    assert!(!ok_bad, "negative cooldown must fail");

    let _ = std::fs::remove_dir_all(&tmp);
}

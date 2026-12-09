use parseltongue_core_row_types::{
    BuildConfigIdentityKey, EvidenceProvenanceKind, SemanticRelationKind,
    V2BrokenOverlayCaseRecord, V2RaCrosscheckSummary, V2RaOverlayExtractionResult,
    V2SemanticEdgeRecord, V2SourceSpanRange,
};
use parseltongue_table_store_traits::{V2OverlayDiagnosticPort, V2StoreQueryError};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::process::Command;

#[derive(Clone, Debug, Default)]
pub struct RustAnalyzerExternalOverlay;

impl RustAnalyzerExternalOverlay {
    pub fn new() -> Self {
        Self
    }
}

fn rust_analyzer_command() -> Command {
    match crate::vendor_binary_resolver::resolve_vendor_binary(
        crate::vendor_binary_resolver::VendorTool::RustAnalyzer,
    ) {
        Some(path) => Command::new(path),
        None => Command::new("rust-analyzer"),
    }
}

struct FaultSpec {
    case_id: &'static str,
    fault_kind: &'static str,
    target_file: &'static str,
    needle: &'static str,
    replacement: &'static str,
    expected_l2_status: &'static str,
}

const FIXTURE3_FAULTS: &[FaultSpec] = &[
    FaultSpec {
        case_id: "B1-syntax-error-server",
        fault_kind: "syntax_error",
        target_file: "src/server.rs",
        needle: "pub async fn run(listener: TcpListener, shutdown: impl Future) {",
        replacement: "pub async fn run(listener: TcpListener, shutdown: impl Future) { let broken = (;",
        expected_l2_status: "unavailable",
    },
    FaultSpec {
        case_id: "B2-type-error-cmd-get",
        fault_kind: "type_error",
        target_file: "src/cmd/get.rs",
        needle: "pub fn key(&self) -> &str {",
        replacement: "pub fn key(&self) -> &str { let _bad: usize = self.key.as_str();",
        expected_l2_status: "unavailable",
    },
    FaultSpec {
        case_id: "B3-borrowck-error-db",
        fault_kind: "borrowck_error",
        target_file: "src/db.rs",
        needle: "drop(state);",
        replacement: "drop(state); let _use_after_move = state.shutdown;",
        expected_l2_status: "partial_or_unavailable",
    },
];

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), V2StoreQueryError> {
    std::fs::create_dir_all(dst).map_err(|e| V2StoreQueryError::IoFailure {
        detail: format!("create_dir_all {}: {e}", dst.display()),
    })?;
    let entries = std::fs::read_dir(src).map_err(|e| V2StoreQueryError::IoFailure {
        detail: format!("read_dir {}: {e}", src.display()),
    })?;
    for entry_res in entries {
        let entry = entry_res.map_err(|e| V2StoreQueryError::IoFailure {
            detail: format!("dir entry error: {e}"),
        })?;
        let file_name = entry.file_name();
        if file_name == "target" || file_name == ".git" {
            continue;
        }
        let from = entry.path();
        let to = dst.join(file_name);
        if from.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else {
            std::fs::copy(&from, &to).map_err(|e| V2StoreQueryError::IoFailure {
                detail: format!("copy {} -> {}: {e}", from.display(), to.display()),
            })?;
        }
    }
    Ok(())
}

fn extract_rustc_error_codes(stderr: &str) -> Vec<String> {
    let mut codes = BTreeSet::new();
    let mut rest = stderr;
    while let Some((_, after)) = rest.split_once("error[E") {
        if let Some(digits) = after.get(..4)
            && digits.chars().all(|c| c.is_ascii_digit())
            && after.as_bytes().get(4) == Some(&b']')
        {
            codes.insert(format!("E{digits}"));
        }
        rest = after;
    }
    codes.into_iter().collect()
}

impl V2OverlayDiagnosticPort for RustAnalyzerExternalOverlay {
    fn collect_analyzer_crosscheck_summary(
        &self,
        workspace_root: &Path,
    ) -> Result<V2RaCrosscheckSummary, V2StoreQueryError> {
        let ver_out = rust_analyzer_command()
            .arg("--version")
            .output()
            .map_err(|e| V2StoreQueryError::ProducerCommandFailure {
                detail: format!("failed running rust-analyzer --version: {e}"),
            })?;
        let rust_analyzer_version = String::from_utf8_lossy(&ver_out.stdout).trim().to_string();

        let lsif_out = rust_analyzer_command()
            .arg("lsif")
            .arg(workspace_root)
            .arg("--exclude-vendored-libraries")
            .output()
            .map_err(|e| V2StoreQueryError::ProducerCommandFailure {
                detail: format!("failed running rust-analyzer lsif: {e}"),
            })?;
        if !lsif_out.status.success() {
            return Err(V2StoreQueryError::ProducerCommandFailure {
                detail: format!("rust-analyzer lsif exited with {}", lsif_out.status),
            });
        }
        let lsif_text = String::from_utf8_lossy(&lsif_out.stdout);
        let mut lsif_vertex_count = 0usize;
        let mut lsif_edge_count = 0usize;
        let mut lsif_document_count = 0usize;
        for line in lsif_text.lines().filter(|l| !l.trim().is_empty()) {
            let val: Value =
                serde_json::from_str(line).map_err(|e| V2StoreQueryError::ParseFailure {
                    detail: format!("invalid rust-analyzer lsif json line: {e}"),
                })?;
            match val.get("type").and_then(Value::as_str) {
                Some("vertex") => {
                    lsif_vertex_count += 1;
                    if val.get("label").and_then(Value::as_str) == Some("document") {
                        lsif_document_count += 1;
                    }
                }
                Some("edge") => lsif_edge_count += 1,
                _ => {}
            }
        }

        let diag_out = rust_analyzer_command()
            .arg("diagnostics")
            .arg(workspace_root)
            .output()
            .map_err(|e| V2StoreQueryError::ProducerCommandFailure {
                detail: format!("failed running rust-analyzer diagnostics: {e}"),
            })?;
        let diag_combined = format!(
            "{}\n{}",
            String::from_utf8_lossy(&diag_out.stdout),
            String::from_utf8_lossy(&diag_out.stderr)
        );
        let prefix = format!("{}/", workspace_root.display());
        let otel_inactive_regions = diag_combined
            .lines()
            .filter(|l| {
                l.contains("src/bin/server.rs") && l.contains("feature = \"otel\" is disabled")
            })
            .map(|l| l.trim().replace(&prefix, ""))
            .collect();

        Ok(V2RaCrosscheckSummary {
            rust_analyzer_version,
            lsif_vertex_count,
            lsif_edge_count,
            lsif_document_count,
            otel_inactive_regions,
        })
    }

    fn evaluate_broken_overlay_cases(
        &self,
        workspace_root: &Path,
        cargo_target_dir: &Path,
    ) -> Result<Vec<V2BrokenOverlayCaseRecord>, V2StoreQueryError> {
        let tmp = tempfile::tempdir().map_err(|e| V2StoreQueryError::IoFailure {
            detail: format!("failed creating tempdir for broken overlay: {e}"),
        })?;
        let mut results = Vec::with_capacity(FIXTURE3_FAULTS.len());

        for spec in FIXTURE3_FAULTS {
            let work = tmp.path().join(spec.case_id);
            copy_dir_recursive(workspace_root, &work)?;
            let target_file = work.join(spec.target_file);
            let orig = std::fs::read_to_string(&target_file).map_err(|e| {
                V2StoreQueryError::IoFailure {
                    detail: format!("failed reading {}: {e}", target_file.display()),
                }
            })?;
            if !orig.contains(spec.needle) {
                return Err(V2StoreQueryError::ParseFailure {
                    detail: format!("needle not found in {}", spec.target_file),
                });
            }
            let patched = orig.replacen(spec.needle, spec.replacement, 1);
            std::fs::write(&target_file, patched).map_err(|e| V2StoreQueryError::IoFailure {
                detail: format!("failed writing patched {}: {e}", target_file.display()),
            })?;

            let rc = Command::new("cargo")
                .arg("check")
                .arg("--manifest-path")
                .arg(work.join("Cargo.toml"))
                .arg("--lib")
                .env("CARGO_TARGET_DIR", cargo_target_dir)
                .output()
                .map_err(|e| V2StoreQueryError::ProducerCommandFailure {
                    detail: format!("cargo check failed for {}: {e}", spec.case_id),
                })?;
            let rustc_exit_code = rc.status.code().unwrap_or(1);
            let rustc_error_codes = extract_rustc_error_codes(&String::from_utf8_lossy(&rc.stderr));

            let ra = rust_analyzer_command()
                .arg("diagnostics")
                .arg(&work)
                .output()
                .map_err(|e| V2StoreQueryError::ProducerCommandFailure {
                    detail: format!("rust-analyzer diagnostics failed for {}: {e}", spec.case_id),
                })?;
            let ra_combined = format!(
                "{}\n{}",
                String::from_utf8_lossy(&ra.stdout),
                String::from_utf8_lossy(&ra.stderr)
            );
            let ra_diagnostic_count = ra_combined
                .lines()
                .filter(|ln| {
                    ln.contains(spec.target_file)
                        && (ln.contains("Error")
                            || ln.contains("Severity::Error")
                            || ln.to_ascii_lowercase().contains("error"))
                })
                .count();

            results.push(V2BrokenOverlayCaseRecord {
                case_id: spec.case_id.to_string(),
                fault_kind: spec.fault_kind.to_string(),
                target_file: spec.target_file.to_string(),
                rustc_exit_code,
                rustc_error_codes,
                ra_diagnostic_count,
                expected_broken_file_evidence: EvidenceProvenanceKind::RustAnalyzerHir,
                expected_untouched_module_evidence: EvidenceProvenanceKind::PriorBuildSnapshot,
                expected_l2_status_in_broken_file: spec.expected_l2_status.to_string(),
                untouched_modules_must_retain_rustc_facts: true,
            });
        }
        Ok(results)
    }

    fn collect_broken_workspace_overlay_edges(
        &self,
        workspace_root: &Path,
        build_config: &BuildConfigIdentityKey,
    ) -> Result<V2RaOverlayExtractionResult, V2StoreQueryError> {
        let ver_out = rust_analyzer_command()
            .arg("--version")
            .output()
            .map_err(|e| V2StoreQueryError::ProducerCommandFailure {
                detail: format!("failed running rust-analyzer --version: {e}"),
            })?;
        let rust_analyzer_version = String::from_utf8_lossy(&ver_out.stdout).trim().to_string();

        let lsif_out = rust_analyzer_command()
            .arg("lsif")
            .arg(workspace_root)
            .arg("--exclude-vendored-libraries")
            .output()
            .map_err(|e| V2StoreQueryError::ProducerCommandFailure {
                detail: format!("failed running rust-analyzer lsif: {e}"),
            })?;
        if !lsif_out.status.success() {
            let stderr = String::from_utf8_lossy(&lsif_out.stderr);
            return Err(V2StoreQueryError::ProducerCommandFailure {
                detail: format!(
                    "rust-analyzer lsif exited with {}: {}",
                    lsif_out.status,
                    stderr.trim()
                ),
            });
        }
        let lsif_text = String::from_utf8_lossy(&lsif_out.stdout);
        let edges = parse_lsif_callable_overlay_edges(&lsif_text, workspace_root, build_config)?;

        let diag_out = rust_analyzer_command()
            .arg("diagnostics")
            .arg(workspace_root)
            .output()
            .map_err(|e| V2StoreQueryError::ProducerCommandFailure {
                detail: format!("failed running rust-analyzer diagnostics: {e}"),
            })?;
        let diag_combined = format!(
            "{}\n{}",
            String::from_utf8_lossy(&diag_out.stdout),
            String::from_utf8_lossy(&diag_out.stderr)
        );
        let prefix = format!("{}/", workspace_root.display());
        let error_lines: Vec<String> = diag_combined
            .lines()
            .filter(|ln| {
                let lower = ln.to_ascii_lowercase();
                lower.contains("error") && !lower.contains("0 errors")
            })
            .map(|ln| ln.trim().replace(&prefix, ""))
            .collect();
        let diagnostic_count = error_lines.len();
        let sample_diagnostics = error_lines.into_iter().take(10).collect();

        Ok(V2RaOverlayExtractionResult {
            edges,
            diagnostic_count,
            sample_diagnostics,
            rust_analyzer_version,
        })
    }
}

fn hover_is_callable_fn(hover_md: &str) -> bool {
    let header = hover_md.split("\n---").next().unwrap_or(hover_md);
    let mut in_rust_fence = false;
    for line in header.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```rust") {
            in_rust_fence = true;
            continue;
        }
        if trimmed.starts_with("```") {
            in_rust_fence = false;
            continue;
        }
        if in_rust_fence
            && (trimmed.starts_with("fn ")
                || trimmed.starts_with("pub fn ")
                || trimmed.starts_with("pub(") && trimmed.contains(" fn ")
                || trimmed.starts_with("async fn ")
                || trimmed.starts_with("pub async fn ")
                || trimmed.starts_with("unsafe fn ")
                || trimmed.starts_with("pub unsafe fn ")
                || trimmed.starts_with("const fn ")
                || trimmed.starts_with("pub const fn ")
                || trimmed.contains(" async fn ")
                || trimmed.contains(" unsafe fn ")
                || trimmed.contains(" const fn "))
        {
            return true;
        }
    }
    false
}

fn fallback_fn_name_from_hover(hover_md: &str) -> Option<String> {
    let header = hover_md.split("\n---").next().unwrap_or(hover_md);
    let mut module_path = String::new();
    let mut fn_sig = String::new();
    let mut fence_idx = 0usize;
    let mut in_fence = false;
    for line in header.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```rust") {
            in_fence = true;
            fence_idx += 1;
            continue;
        }
        if trimmed.starts_with("```") {
            in_fence = false;
            continue;
        }
        if in_fence {
            if fence_idx == 1 && module_path.is_empty() && !trimmed.contains("fn ") {
                module_path = trimmed.to_string();
            } else if trimmed.contains("fn ")
                && fn_sig.is_empty()
                && let Some((_, after_fn)) = trimmed.split_once("fn ")
            {
                let name: String = after_fn
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .collect();
                if !name.is_empty() {
                    fn_sig = name;
                }
            }
        }
    }
    if fn_sig.is_empty() {
        None
    } else if module_path.is_empty() {
        Some(fn_sig)
    } else {
        Some(format!("{module_path}::{fn_sig}"))
    }
}

pub fn parse_lsif_callable_overlay_edges(
    lsif_jsonl: &str,
    workspace_root: &Path,
    build_config: &BuildConfigIdentityKey,
) -> Result<Vec<V2SemanticEdgeRecord>, V2StoreQueryError> {
    let canonical_root = workspace_root
        .canonicalize()
        .unwrap_or_else(|_| workspace_root.to_path_buf());
    let root_uri = format!("file://{}/", canonical_root.display());
    let raw_uri = format!("file://{}/", workspace_root.display());

    let mut docs: HashMap<u64, String> = HashMap::new();
    let mut ranges: HashMap<u64, [u32; 4]> = HashMap::new();
    let mut hovers: HashMap<u64, String> = HashMap::new();
    let mut monikers: HashMap<u64, String> = HashMap::new();
    let mut rs_to_hover: HashMap<u64, u64> = HashMap::new();
    let mut rs_to_moniker: HashMap<u64, u64> = HashMap::new();
    let mut rs_to_refres: HashMap<u64, u64> = HashMap::new();
    let mut refres_items: HashMap<u64, Vec<(u64, String, Vec<u64>)>> = HashMap::new();

    for line in lsif_jsonl.lines().filter(|l| !l.trim().is_empty()) {
        let val: Value =
            serde_json::from_str(line).map_err(|e| V2StoreQueryError::ParseFailure {
                detail: format!("invalid rust-analyzer lsif json line: {e}"),
            })?;
        let kind = val.get("type").and_then(Value::as_str).unwrap_or("");
        let label = val.get("label").and_then(Value::as_str).unwrap_or("");
        if kind == "vertex" {
            let Some(id) = val.get("id").and_then(Value::as_u64) else {
                continue;
            };
            match label {
                "document" => {
                    if let Some(uri) = val.get("uri").and_then(Value::as_str) {
                        let rel = uri
                            .strip_prefix(&root_uri)
                            .or_else(|| uri.strip_prefix(&raw_uri));
                        if let Some(rel_path) = rel
                            && !rel_path.starts_with("target/")
                        {
                            docs.insert(id, rel_path.to_string());
                        }
                    }
                }
                "range" => {
                    let s_line = val
                        .pointer("/start/line")
                        .and_then(Value::as_u64)
                        .unwrap_or(0) as u32
                        + 1;
                    let s_col = val
                        .pointer("/start/character")
                        .and_then(Value::as_u64)
                        .unwrap_or(0) as u32;
                    let e_line = val
                        .pointer("/end/line")
                        .and_then(Value::as_u64)
                        .unwrap_or(0) as u32
                        + 1;
                    let e_col = val
                        .pointer("/end/character")
                        .and_then(Value::as_u64)
                        .unwrap_or(0) as u32;
                    ranges.insert(id, [s_line, s_col, e_line, e_col]);
                }
                "hoverResult" => {
                    if let Some(md) = val
                        .pointer("/result/contents/value")
                        .and_then(Value::as_str)
                    {
                        hovers.insert(id, md.to_string());
                    }
                }
                "moniker" => {
                    if let Some(ident) = val.get("identifier").and_then(Value::as_str) {
                        monikers.insert(id, ident.to_string());
                    }
                }
                _ => {}
            }
        } else if kind == "edge" {
            match label {
                "textDocument/hover" => {
                    if let (Some(out_v), Some(in_v)) = (
                        val.get("outV").and_then(Value::as_u64),
                        val.get("inV").and_then(Value::as_u64),
                    ) {
                        rs_to_hover.insert(out_v, in_v);
                    }
                }
                "moniker" => {
                    if let (Some(out_v), Some(in_v)) = (
                        val.get("outV").and_then(Value::as_u64),
                        val.get("inV").and_then(Value::as_u64),
                    ) {
                        rs_to_moniker.insert(out_v, in_v);
                    }
                }
                "textDocument/references" => {
                    if let (Some(out_v), Some(in_v)) = (
                        val.get("outV").and_then(Value::as_u64),
                        val.get("inV").and_then(Value::as_u64),
                    ) {
                        rs_to_refres.insert(out_v, in_v);
                    }
                }
                "item" => {
                    let Some(out_v) = val.get("outV").and_then(Value::as_u64) else {
                        continue;
                    };
                    let Some(doc_id) = val.get("document").and_then(Value::as_u64) else {
                        continue;
                    };
                    let prop = val
                        .get("property")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let in_vs: Vec<u64> = val
                        .get("inVs")
                        .and_then(Value::as_array)
                        .map(|arr| arr.iter().filter_map(Value::as_u64).collect())
                        .unwrap_or_default();
                    if !in_vs.is_empty() && (prop == "references" || prop == "definitions") {
                        refres_items
                            .entry(out_v)
                            .or_default()
                            .push((doc_id, prop, in_vs));
                    }
                }
                _ => {}
            }
        }
    }

    // Pass 1: collect callable fn definitions per workspace file to assign enclosing owners
    let mut fn_defs_by_file: BTreeMap<String, Vec<(u32, String)>> = BTreeMap::new();
    let mut callable_targets: HashMap<u64, String> = HashMap::new();

    for (&rs_id, &hover_id) in &rs_to_hover {
        let Some(hover_md) = hovers.get(&hover_id) else {
            continue;
        };
        if !hover_is_callable_fn(hover_md) {
            continue;
        }
        let symbol_name = rs_to_moniker
            .get(&rs_id)
            .and_then(|mid| monikers.get(mid))
            .cloned()
            .or_else(|| fallback_fn_name_from_hover(hover_md));
        let Some(sym) = symbol_name else {
            continue;
        };
        callable_targets.insert(rs_id, sym.clone());

        if let Some(&refres_id) = rs_to_refres.get(&rs_id)
            && let Some(items) = refres_items.get(&refres_id)
        {
            for (doc_id, prop, range_ids) in items {
                if prop != "definitions" {
                    continue;
                }
                let Some(rel_path) = docs.get(doc_id) else {
                    continue;
                };
                for &rid in range_ids {
                    if let Some(lc) = ranges.get(&rid) {
                        fn_defs_by_file
                            .entry(rel_path.clone())
                            .or_default()
                            .push((lc[0], sym.clone()));
                    }
                }
            }
        }
    }

    for defs in fn_defs_by_file.values_mut() {
        defs.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        defs.dedup();
    }

    // Pass 2: emit deterministic ra-hir Level 1 edges for every callable reference in workspace files
    let mut deduped: BTreeSet<V2SemanticEdgeRecord> = BTreeSet::new();
    for (&rs_id, target_name) in &callable_targets {
        let Some(&refres_id) = rs_to_refres.get(&rs_id) else {
            continue;
        };
        let Some(items) = refres_items.get(&refres_id) else {
            continue;
        };
        for (doc_id, prop, range_ids) in items {
            if prop != "references" {
                continue;
            }
            let Some(rel_path) = docs.get(doc_id) else {
                continue;
            };
            let file_defs = fn_defs_by_file.get(rel_path);
            let file_content = std::fs::read_to_string(workspace_root.join(rel_path)).ok();
            let file_lines: Option<Vec<String>> = file_content
                .as_deref()
                .map(|c| c.split_inclusive('\n').map(String::from).collect());
            for &rid in range_ids {
                let Some(&lc) = ranges.get(&rid) else {
                    continue;
                };
                let owner = file_defs
                    .and_then(|defs| {
                        let idx = defs.partition_point(|(line, _)| *line <= lc[0]);
                        idx.checked_sub(1).and_then(|i| defs.get(i))
                    })
                    .map_or_else(|| format!("{rel_path}::<module>"), |(_, name)| name.clone());
                let byte_range = file_lines
                    .as_deref()
                    .and_then(|lines| compute_utf8_byte_range(lines, lc));

                deduped.insert(V2SemanticEdgeRecord {
                    build_config: build_config.clone(),
                    relation: SemanticRelationKind::DirectFnDefCall,
                    owner,
                    target: target_name.clone(),
                    span: V2SourceSpanRange {
                        relative_file_path: rel_path.clone(),
                        line_columns: lc,
                        byte_range,
                    },
                    evidence_source: EvidenceProvenanceKind::RustAnalyzerHir,
                    from_hir_call: Some(true),
                    syntax_context: None,
                    detail_label: Some("ra_lsif_broken_overlay;level2=unavailable".to_string()),
                    secondary_type: None,
                    basic_block: None,
                    local_slot: None,
                    guard_types: Vec::new(),
                });
            }
        }
    }

    Ok(deduped.into_iter().collect())
}

fn compute_utf8_byte_range(lines: &[String], lc: [u32; 4]) -> Option<[u64; 2]> {
    let start_line = usize::try_from(lc[0]).ok()?.checked_sub(1)?;
    let start_col = usize::try_from(lc[1]).ok()?.checked_sub(1)?;
    let end_line = usize::try_from(lc[2]).ok()?.checked_sub(1)?;
    let end_col = usize::try_from(lc[3]).ok()?.checked_sub(1)?;
    if start_line >= lines.len() || end_line >= lines.len() {
        return None;
    }
    let start_prefix: usize = lines.get(..start_line)?.iter().map(String::len).sum();
    let end_prefix: usize = lines.get(..end_line)?.iter().map(String::len).sum();
    let start_line_str = lines.get(start_line)?;
    let end_line_str = lines.get(end_line)?;
    let start_off = start_line_str
        .char_indices()
        .nth(start_col)
        .map_or(start_line_str.len(), |(idx, _)| idx);
    let end_off = end_line_str
        .char_indices()
        .nth(end_col)
        .map_or(end_line_str.len(), |(idx, _)| idx);
    let byte_start = u64::try_from(start_prefix.checked_add(start_off)?).ok()?;
    let byte_end = u64::try_from(end_prefix.checked_add(end_off)?).ok()?;
    (byte_end >= byte_start).then_some([byte_start, byte_end])
}

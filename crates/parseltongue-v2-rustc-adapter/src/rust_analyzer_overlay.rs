use parseltongue_core_row_types::{
    BuildConfigIdentityKey, EvidenceProvenanceKind, SemanticRelationKind,
    V2BrokenOverlayCaseRecord, V2RaCrosscheckSummary, V2RaDiagnosticRecord, V2RaDiagnosticSeverity,
    V2RaDiagnosticsExtraction, V2RaOverlayExtractionResult, V2RaReferenceRecord,
    V2RaSemanticEnrichment, V2RaSymbolRecord, V2SemanticEdgeRecord, V2SourceSpanRange,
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

fn parse_hover_signature_metadata(hover_markdown: &str) -> (String, String, String, String) {
    let mut blocks: Vec<String> = Vec::new();
    let mut in_rust = false;
    let mut current = Vec::new();
    for line in hover_markdown.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```rust") {
            in_rust = true;
            current.clear();
        } else if trimmed == "```" && in_rust {
            in_rust = false;
            let joined = current.join("\n").trim().to_string();
            if !joined.is_empty() {
                blocks.push(joined);
            }
        } else if in_rust {
            current.push(line.trim_end());
        }
    }

    let (module_path, signature) = match blocks.len() {
        0 => (String::new(), hover_markdown.trim().to_string()),
        1 => (String::new(), blocks[0].clone()),
        _ => (blocks[0].clone(), blocks[1].clone()),
    };

    let first_line = signature.lines().next().unwrap_or("").trim();
    let (symbol_kind, symbol_short) = extract_kind_and_ident_from_sig(first_line);
    (module_path, symbol_kind, symbol_short, signature)
}

fn extract_kind_and_ident_from_sig(line: &str) -> (String, String) {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    let keywords = [
        ("trait", "trait"),
        ("struct", "struct"),
        ("enum", "enum"),
        ("type", "type"),
        ("fn", "fn"),
        ("const", "const"),
        ("static", "static"),
        ("mod", "mod"),
        ("macro_rules!", "macro"),
        ("union", "union"),
    ];
    for (idx, tok) in tokens.iter().enumerate() {
        for (kw, kind) in keywords {
            if *tok == kw
                && let Some(next_tok) = tokens.get(idx + 1)
            {
                let ident: String = next_tok
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .collect();
                if !ident.is_empty() {
                    return (kind.to_string(), ident);
                }
            }
        }
    }
    if let Some((lhs, _)) = line.split_once(':') {
        let ident = lhs
            .split_whitespace()
            .last()
            .unwrap_or("")
            .trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '_');
        if !ident.is_empty() {
            return ("field".to_string(), ident.to_string());
        }
    }
    ("unknown".to_string(), String::new())
}

fn strip_workspace_relative_uri(uri: &str, workspace_root: &Path) -> Option<String> {
    let path_str = uri.strip_prefix("file://").unwrap_or(uri);
    let doc_path = Path::new(path_str);
    let canonical_ws = workspace_root
        .canonicalize()
        .unwrap_or_else(|_| workspace_root.to_path_buf());
    if let Ok(rel) = doc_path.strip_prefix(&canonical_ws) {
        return Some(rel.to_string_lossy().replace('\\', "/"));
    }
    if let Ok(rel) = doc_path.strip_prefix(workspace_root) {
        return Some(rel.to_string_lossy().replace('\\', "/"));
    }
    None
}

/// Parse rust-analyzer LSIF JSONL output into semantic symbols (with type-resolved hover
/// signatures) and workspace-local definition/reference sites (V203-01).
pub fn parse_lsif_semantic_enrichment(
    lsif_stdout: &str,
    workspace_root: &Path,
) -> Result<(Vec<V2RaSymbolRecord>, Vec<V2RaReferenceRecord>), V2StoreQueryError> {
    let mut doc_rel_by_id: HashMap<i64, String> = HashMap::new();
    let mut range_pos_by_id: HashMap<i64, (u32, u32)> = HashMap::new();
    let mut range_doc_by_id: HashMap<i64, i64> = HashMap::new();
    let mut hover_by_id: HashMap<i64, String> = HashMap::new();
    let mut moniker_by_id: HashMap<i64, String> = HashMap::new();
    let mut rs_hover: HashMap<i64, i64> = HashMap::new();
    let mut rs_moniker: HashMap<i64, i64> = HashMap::new();
    let mut rs_ref_result: HashMap<i64, i64> = HashMap::new();
    let mut rs_def_result: HashMap<i64, i64> = HashMap::new();
    let mut ref_items_by_result: HashMap<i64, Vec<(String, i64)>> = HashMap::new();
    let mut def_items_by_result: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut result_sets: BTreeSet<i64> = BTreeSet::new();

    for line in lsif_stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        let kind = v.get("type").and_then(Value::as_str).unwrap_or("");
        let label = v.get("label").and_then(Value::as_str).unwrap_or("");
        if kind == "vertex" {
            let Some(id) = v.get("id").and_then(Value::as_i64) else {
                continue;
            };
            match label {
                "document" => {
                    if let Some(uri) = v.get("uri").and_then(Value::as_str)
                        && let Some(rel) = strip_workspace_relative_uri(uri, workspace_root)
                    {
                        doc_rel_by_id.insert(id, rel);
                    }
                }
                "range" => {
                    let ln = v
                        .pointer("/start/line")
                        .and_then(Value::as_u64)
                        .unwrap_or(0) as u32
                        + 1;
                    let col = v
                        .pointer("/start/character")
                        .and_then(Value::as_u64)
                        .unwrap_or(0) as u32
                        + 1;
                    range_pos_by_id.insert(id, (ln, col));
                }
                "resultSet" => {
                    result_sets.insert(id);
                }
                "hoverResult" => {
                    if let Some(val) = v.pointer("/result/contents/value").and_then(Value::as_str) {
                        hover_by_id.insert(id, val.to_string());
                    }
                }
                "moniker" => {
                    if let Some(ident) = v.get("identifier").and_then(Value::as_str) {
                        moniker_by_id.insert(id, ident.to_string());
                    }
                }
                _ => {}
            }
        } else if kind == "edge" {
            let out_v = v.get("outV").and_then(Value::as_i64);
            let in_v = v.get("inV").and_then(Value::as_i64);
            match label {
                "contains" => {
                    if let (Some(doc_id), Some(in_vs)) =
                        (out_v, v.get("inVs").and_then(Value::as_array))
                        && doc_rel_by_id.contains_key(&doc_id)
                    {
                        for iv in in_vs.iter().filter_map(Value::as_i64) {
                            range_doc_by_id.insert(iv, doc_id);
                        }
                    }
                }
                "textDocument/hover" => {
                    if let (Some(rs), Some(hid)) = (out_v, in_v) {
                        rs_hover.insert(rs, hid);
                    }
                }
                "moniker" => {
                    if let (Some(rs), Some(mid)) = (out_v, in_v) {
                        rs_moniker.insert(rs, mid);
                    }
                }
                "textDocument/references" => {
                    if let (Some(rs), Some(rid)) = (out_v, in_v) {
                        rs_ref_result.insert(rs, rid);
                    }
                }
                "textDocument/definition" => {
                    if let (Some(rs), Some(did)) = (out_v, in_v) {
                        rs_def_result.insert(rs, did);
                    }
                }
                "item" => {
                    if let (Some(res_id), Some(in_vs)) =
                        (out_v, v.get("inVs").and_then(Value::as_array))
                    {
                        let prop = v.get("property").and_then(Value::as_str).unwrap_or("");
                        if prop == "references" || prop == "definitions" {
                            let ref_kind = if prop == "definitions" {
                                "definition".to_string()
                            } else {
                                "reference".to_string()
                            };
                            let entry = ref_items_by_result.entry(res_id).or_default();
                            for iv in in_vs.iter().filter_map(Value::as_i64) {
                                entry.push((ref_kind.clone(), iv));
                            }
                        } else {
                            let entry = def_items_by_result.entry(res_id).or_default();
                            for iv in in_vs.iter().filter_map(Value::as_i64) {
                                entry.push(iv);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    let mut symbols: Vec<V2RaSymbolRecord> = Vec::new();
    let mut references: Vec<V2RaReferenceRecord> = Vec::new();

    for rs in result_sets {
        let Some(hover_md) = rs_hover.get(&rs).and_then(|hid| hover_by_id.get(hid)) else {
            continue;
        };
        let (module_path, symbol_kind, mut symbol_short, signature) =
            parse_hover_signature_metadata(hover_md);
        let moniker = rs_moniker
            .get(&rs)
            .and_then(|mid| moniker_by_id.get(mid))
            .cloned();
        if symbol_short.is_empty()
            && let Some(ref mon) = moniker
        {
            symbol_short = mon
                .rsplit("::")
                .next()
                .unwrap_or("")
                .trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .to_string();
        }
        if symbol_short.is_empty() {
            continue;
        }
        let symbol_id = moniker.unwrap_or_else(|| {
            if module_path.is_empty() {
                format!("{symbol_short}#rs{rs}")
            } else {
                format!("{module_path}::{symbol_short}#rs{rs}")
            }
        });

        let mut def_file: Option<String> = None;
        let mut def_line: Option<u32> = None;
        if let Some(def_res) = rs_def_result.get(&rs)
            && let Some(def_rids) = def_items_by_result.get(def_res)
        {
            for rid in def_rids {
                if let Some(doc_id) = range_doc_by_id.get(rid)
                    && let Some(rel) = doc_rel_by_id.get(doc_id)
                    && let Some((ln, _)) = range_pos_by_id.get(rid)
                {
                    def_file = Some(rel.clone());
                    def_line = Some(*ln);
                    break;
                }
            }
        }

        let mut local_refs: BTreeSet<(String, u32, u32, String)> = BTreeSet::new();
        if let Some(ref_res) = rs_ref_result.get(&rs)
            && let Some(items) = ref_items_by_result.get(ref_res)
        {
            for (rk, rid) in items {
                if let Some(doc_id) = range_doc_by_id.get(rid)
                    && let Some(rel) = doc_rel_by_id.get(doc_id)
                    && let Some((ln, col)) = range_pos_by_id.get(rid)
                {
                    if rk == "definition" && def_file.is_none() {
                        def_file = Some(rel.clone());
                        def_line = Some(*ln);
                    }
                    local_refs.insert((rel.clone(), *ln, *col, rk.clone()));
                }
            }
        }

        if def_file.is_none() && local_refs.is_empty() {
            continue;
        }

        let ref_count = local_refs.len() as u32;
        for (file_path, line_start, col_start, ref_kind) in local_refs {
            references.push(V2RaReferenceRecord {
                symbol_id: symbol_id.clone(),
                symbol_short: symbol_short.clone(),
                symbol_kind: symbol_kind.clone(),
                ref_kind,
                file_path,
                line_start,
                col_start,
                evidence_source: "ra_lsif".to_string(),
            });
        }

        let origin = if def_file.is_some() {
            "workspace".to_string()
        } else {
            "dependency".to_string()
        };
        symbols.push(V2RaSymbolRecord {
            symbol_id,
            symbol_short,
            module_path,
            symbol_kind,
            signature,
            def_file,
            def_line,
            ref_count,
            evidence_source: "ra_lsif".to_string(),
            origin,
        });
    }

    symbols.sort_by(|a, b| {
        a.symbol_short
            .cmp(&b.symbol_short)
            .then_with(|| a.symbol_id.cmp(&b.symbol_id))
    });
    references.sort_by(|a, b| {
        a.file_path
            .cmp(&b.file_path)
            .then_with(|| a.line_start.cmp(&b.line_start))
            .then_with(|| a.col_start.cmp(&b.col_start))
            .then_with(|| a.symbol_id.cmp(&b.symbol_id))
    });
    Ok((symbols, references))
}

/// Run external `rust-analyzer lsif` against a workspace (clean or broken) to extract
/// semantic symbols, type signatures, and cross-file references into DuckDB (V203-01).
pub fn extract_workspace_semantic_enrichment(
    workspace_root: &Path,
) -> Result<V2RaSemanticEnrichment, V2StoreQueryError> {
    let version_out = rust_analyzer_command()
        .arg("--version")
        .output()
        .map_err(|e| V2StoreQueryError::IoFailure {
            detail: format!("failed running rust-analyzer --version: {e}"),
        })?;
    let rust_analyzer_version = String::from_utf8_lossy(&version_out.stdout)
        .trim()
        .to_string();

    let lsif_out = rust_analyzer_command()
        .arg("lsif")
        .arg(workspace_root)
        .output()
        .map_err(|e| V2StoreQueryError::IoFailure {
            detail: format!("failed running rust-analyzer lsif: {e}"),
        })?;
    if !lsif_out.status.success() {
        return Err(V2StoreQueryError::IoFailure {
            detail: format!(
                "rust-analyzer lsif failed ({}): {}",
                lsif_out.status,
                String::from_utf8_lossy(&lsif_out.stderr)
            ),
        });
    }
    let stdout = String::from_utf8_lossy(&lsif_out.stdout);
    let (symbols, references) = parse_lsif_semantic_enrichment(&stdout, workspace_root)?;
    Ok(V2RaSemanticEnrichment {
        symbols,
        references,
        rust_analyzer_version,
    })
}

/// Run a rust-analyzer subcommand with a pure-stdlib bounded timeout (REQ-RUST-027.2).
/// Drains stdout/stderr on scoped threads so large outputs never deadlock pipes.
/// Returns Ok(None) if the process timed out and was terminated cleanly.
pub fn run_bounded_ra_subcommand(
    args: &[&str],
    timeout: std::time::Duration,
) -> Result<Option<std::process::Output>, V2StoreQueryError> {
    use std::io::Read;
    use std::process::Stdio;

    let mut cmd = rust_analyzer_command();
    cmd.args(args).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| V2StoreQueryError::IoFailure {
        detail: format!("failed spawning rust-analyzer {:?}: {e}", args),
    })?;

    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();
    let start = std::time::Instant::now();

    std::thread::scope(|scope| {
        let out_handle = scope.spawn(move || {
            let mut buf = Vec::new();
            if let Some(ref mut pipe) = stdout_pipe {
                let _ = pipe.read_to_end(&mut buf);
            }
            buf
        });
        let err_handle = scope.spawn(move || {
            let mut buf = Vec::new();
            if let Some(ref mut pipe) = stderr_pipe {
                let _ = pipe.read_to_end(&mut buf);
            }
            buf
        });

        let status = loop {
            match child.try_wait() {
                Ok(Some(st)) => break Some(st),
                Ok(None) => {
                    if start.elapsed() >= timeout {
                        let _ = child.kill();
                        let _ = child.wait();
                        break None;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(25));
                }
                Err(e) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(V2StoreQueryError::IoFailure {
                        detail: format!("failed waiting on rust-analyzer: {e}"),
                    });
                }
            }
        };

        let stdout = out_handle.join().unwrap_or_default();
        let stderr = err_handle.join().unwrap_or_default();
        Ok(status.map(|st| std::process::Output {
            status: st,
            stdout,
            stderr,
        }))
    })
}

fn parse_line_col_pair(raw: &str) -> Option<(u32, u32)> {
    let inner = raw.trim().strip_prefix("LineCol {")?.strip_suffix('}')?;
    let mut line: Option<u32> = None;
    let mut col: Option<u32> = None;
    for part in inner.split(',') {
        let p = part.trim();
        if let Some(v) = p.strip_prefix("line:") {
            line = v.trim().parse::<u32>().ok();
        } else if let Some(v) = p.strip_prefix("col:") {
            col = v.trim().parse::<u32>().ok();
        }
    }
    Some((line? + 1, col? + 1))
}

fn normalize_diag_file_path(raw_path: &str, workspace_root: &Path) -> String {
    let p = Path::new(raw_path.trim());
    if let Ok(rel) = p.strip_prefix(workspace_root) {
        return rel.to_string_lossy().replace('\\', "/");
    }
    if let (Ok(canon_p), Ok(canon_ws)) = (p.canonicalize(), workspace_root.canonicalize())
        && let Ok(rel) = canon_p.strip_prefix(&canon_ws)
    {
        return rel.to_string_lossy().replace('\\', "/");
    }
    raw_path.trim().replace('\\', "/")
}

fn parse_diag_header_line(line: &str, workspace_root: &Path) -> Option<V2RaDiagnosticRecord> {
    let rest = line.strip_prefix("at crate ")?;
    let (crate_name, after_crate) = rest.split_once(", file ")?;
    let (raw_file, after_file) = after_crate.split_once(": ")?;
    let (sev_and_code, after_from) = after_file.split_once(" from ")?;
    let (start_lc_str, after_to) = after_from.split_once(" to ")?;
    let (end_lc_inner, msg_head) = after_to.split_once("}: ")?;
    let end_lc_str = format!("{end_lc_inner}}}");

    let mut parts = sev_and_code.trim().splitn(2, char::is_whitespace);
    let sev_str = parts.next()?.trim();
    let code_str = parts.next().unwrap_or("").trim();
    let (line_start, col_start) = parse_line_col_pair(start_lc_str)?;
    let (line_end, _) = parse_line_col_pair(&end_lc_str)?;

    let severity = V2RaDiagnosticSeverity::parse_label(sev_str);
    let (code, code_source) = parseltongue_core_row_types::parse_ra_diagnostic_code(code_str);
    Some(V2RaDiagnosticRecord {
        crate_name: crate_name.trim().to_string(),
        file_path: normalize_diag_file_path(raw_file, workspace_root),
        line_start,
        line_end,
        col_start,
        severity,
        code,
        code_source,
        severity_rank: severity.severity_rank(),
        message: msg_head.trim().to_string(),
        evidence_source: parseltongue_core_row_types::EVIDENCE_SOURCE_RUST_ANALYZER.to_string(),
    })
}

/// Parse multi-line rust-analyzer diagnostics stdout into normalized 1-based records (REQ-RUST-027.2).
pub fn parse_ra_diagnostics_output(
    stdout: &str,
    workspace_root: &Path,
) -> Vec<V2RaDiagnosticRecord> {
    let mut records: Vec<V2RaDiagnosticRecord> = Vec::new();
    for line in stdout.lines() {
        if let Some(rec) = parse_diag_header_line(line, workspace_root) {
            records.push(rec);
        } else if !line.trim().is_empty()
            && let Some(last) = records.last_mut()
            && !line.starts_with("processing crate:")
            && !line.starts_with("diagnostic scan complete")
        {
            if !last.message.is_empty() {
                last.message.push('\n');
            }
            last.message.push_str(line.trim());
        }
    }
    records.sort_by(|a, b| {
        a.file_path
            .cmp(&b.file_path)
            .then_with(|| a.line_start.cmp(&b.line_start))
            .then_with(|| a.col_start.cmp(&b.col_start))
            .then_with(|| a.severity.cmp(&b.severity))
            .then_with(|| a.code.cmp(&b.code))
    });
    records.dedup();
    records
}

/// Extract workspace diagnostics via bounded rust-analyzer diagnostics (REQ-RUST-027.2).
pub fn extract_workspace_ra_diagnostics(
    workspace_root: &Path,
    timeout: std::time::Duration,
) -> Result<V2RaDiagnosticsExtraction, V2StoreQueryError> {
    let ws_str = workspace_root.to_string_lossy();
    let Some(output) = run_bounded_ra_subcommand(&["diagnostics", ws_str.as_ref()], timeout)?
    else {
        return Ok(V2RaDiagnosticsExtraction {
            diagnostics: Vec::new(),
            timed_out: true,
        });
    };
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let diagnostics = parse_ra_diagnostics_output(&combined, workspace_root);
    Ok(V2RaDiagnosticsExtraction {
        diagnostics,
        timed_out: false,
    })
}

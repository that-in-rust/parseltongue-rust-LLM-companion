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
        let mut result = self.collect_workspace_overlay_calls(workspace_root, build_config)?;
        let diagnostics =
            extract_workspace_ra_diagnostics(workspace_root, std::time::Duration::from_secs(60))?;
        result.diagnostic_count = diagnostics.diagnostics.len();
        result.sample_diagnostics = sample_workspace_diagnostic_messages(&diagnostics.diagnostics);
        Ok(result)
    }
}

pub fn sample_workspace_diagnostic_messages(diagnostics: &[V2RaDiagnosticRecord]) -> Vec<String> {
    diagnostics
        .iter()
        .take(10)
        .map(|row| format!("{}:{}: {}", row.file_path, row.line_start, row.message))
        .collect()
}

impl RustAnalyzerExternalOverlay {
    /// CLI indexing already runs bounded diagnostics concurrently. Only collect
    /// the LSIF calls here so a fallback cannot bypass its timeout.
    pub fn collect_workspace_overlay_calls(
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

        Ok(V2RaOverlayExtractionResult {
            edges,
            diagnostic_count: 0,
            sample_diagnostics: Vec::new(),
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
        let sym = strip_ra_trailing_path_separator(&sym).to_string();
        if sym.is_empty() {
            continue;
        }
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

/// Strip trailing `::` separators (and surrounding whitespace) from a symbol id, module path,
/// or closure owner such as `krate::f::{{closure#0}}::` (`REQ-RUST-255.1 C`).
pub fn strip_ra_trailing_path_separator(raw: &str) -> &str {
    let mut out = raw.trim();
    while let Some(stripped) = out.strip_suffix("::") {
        out = stripped.trim_end();
    }
    if out.chars().all(|c| c == ':') {
        ""
    } else {
        out
    }
}

/// Classify a `v2_ra_symbols` row as `workspace` | `sysroot` | `dependency` (`REQ-RUST-255.1 D`).
///
/// A workspace-relative `def_file` always wins. Otherwise the crate root of `symbol_id` or
/// `module_path` decides between the Rust sysroot crates and third-party dependencies.
pub fn classify_ra_symbol_origin(
    def_file: Option<&str>,
    symbol_id: &str,
    module_path: &str,
) -> &'static str {
    if def_file.is_some_and(is_workspace_relative_def_file) {
        return "workspace";
    }
    if has_sysroot_crate_root(symbol_id) || has_sysroot_crate_root(module_path) {
        "sysroot"
    } else {
        "dependency"
    }
}

fn is_workspace_relative_def_file(path: &str) -> bool {
    let p = path.trim().replace('\\', "/");
    let is_windows_absolute = p.as_bytes().get(1) == Some(&b':');
    !(p.is_empty()
        || p.starts_with('/')
        || is_windows_absolute
        || p.starts_with(".cargo/")
        || p.starts_with(".rustup/")
        || p.contains("/.cargo/")
        || p.contains("/.rustup/")
        || p.contains("/registry/src/")
        || p.starts_with("registry/src/"))
}

fn has_sysroot_crate_root(path: &str) -> bool {
    let root = path.trim().split("::").next().unwrap_or("").trim();
    matches!(root, "core" | "alloc" | "std" | "proc_macro" | "test")
}

/// What the caller knows about the LSIF moniker attached to a hover's result set.
#[derive(Clone, Copy)]
enum RaMonikerContext<'a> {
    /// Hover-only inference: moniker presence was not checked.
    Unchecked,
    /// The result set has no moniker: a local binding, generic parameter, or builtin.
    Absent,
    /// The result set has this moniker: a nameable (exported or imported) item.
    Present(&'a str),
}

fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn leading_ident(s: &str) -> &str {
    let s = s.strip_prefix("r#").unwrap_or(s);
    let end = s.find(|c: char| !is_ident_char(c)).unwrap_or(s.len());
    &s[..end]
}

fn starts_uppercase(ident: &str) -> bool {
    ident.chars().next().is_some_and(char::is_uppercase)
}

/// Strip `kw` plus at least one following whitespace character.
fn strip_keyword<'a>(s: &'a str, kw: &str) -> Option<&'a str> {
    let rest = s.strip_prefix(kw)?;
    rest.starts_with(char::is_whitespace)
        .then(|| rest.trim_start())
}

/// Split a path on `::` at bracket depth 0, so `impl::Vec<a::B>::len` yields 3 segments.
fn split_path_segments_depth_aware(path: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start = 0usize;
    let bytes = path.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'<' | b'(' | b'[' | b'{' => depth += 1,
            b'>' if i > 0 && bytes[i - 1] == b'-' => {}
            b'>' | b')' | b']' | b'}' => depth = (depth - 1).max(0),
            b':' if depth == 0 && bytes.get(i + 1) == Some(&b':') => {
                out.push(path[start..i].trim());
                i += 2;
                start = i;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    out.push(path[start..].trim());
    out
}

/// Skip a balanced leading `<...>` generic list (treating `->` as a non-bracket).
fn skip_leading_generics(s: &str) -> &str {
    if !s.starts_with('<') {
        return s;
    }
    let mut depth = 0i32;
    let mut prev = '\0';
    for (idx, c) in s.char_indices() {
        match c {
            '<' => depth += 1,
            '>' if prev != '-' => {
                depth -= 1;
                if depth == 0 {
                    return s[idx + 1..].trim_start();
                }
            }
            _ => {}
        }
        prev = c;
    }
    ""
}

/// Short name for a type expression: `&'a mut a::b::Vec<u8>` -> `Vec`, `[T]` -> `T`.
fn type_short_name(ty: &str) -> String {
    let mut t = ty.trim();
    loop {
        let before = t;
        t = t.trim_start_matches(['&', '*', '(', '[']).trim_start();
        for kw in ["mut", "const", "dyn"] {
            if let Some(rest) = strip_keyword(t, kw) {
                t = rest;
            }
        }
        if t.starts_with('\'') {
            let lifetime_len = 1 + leading_ident(&t[1..]).len();
            t = t[lifetime_len..].trim_start();
        }
        if t == before {
            break;
        }
    }
    let head_end = t
        .find(['<', ' ', ',', ';', ')', ']', '{'])
        .unwrap_or(t.len());
    let head = &t[..head_end];
    leading_ident(head.rsplit("::").next().unwrap_or(head)).to_string()
}

/// Find ` for ` at bracket depth 0 and return `(trait_part, self_type_part)`.
fn split_impl_for(header: &str) -> Option<(&str, &str)> {
    let mut depth = 0i32;
    let mut prev = '\0';
    for (idx, c) in header.char_indices() {
        match c {
            '<' | '(' | '[' => depth += 1,
            '>' if prev == '-' => {}
            '>' | ')' | ']' => depth -= 1,
            ' ' if depth == 0 && header[idx..].starts_with(" for ") => {
                return Some((header[..idx].trim(), header[idx + 5..].trim()));
            }
            _ => {}
        }
        prev = c;
    }
    None
}

fn impl_self_type_ident(after_impl: &str) -> String {
    let header = skip_leading_generics(after_impl.trim_start());
    let header = header.split(" where ").next().unwrap_or(header);
    let header = header.trim_end_matches('{').trim();
    let self_ty = split_impl_for(header).map_or(header, |(_, ty)| ty);
    type_short_name(self_ty)
}

/// True when a `fn` signature (text after the `fn` keyword) takes a `self` receiver.
fn fn_has_self_receiver(after_fn: &str) -> bool {
    let mut depth = 0i32;
    let mut prev = '\0';
    let mut params: Option<&str> = None;
    for (idx, c) in after_fn.char_indices() {
        match c {
            '<' => depth += 1,
            '>' if prev != '-' => depth -= 1,
            '(' if depth <= 0 => {
                params = Some(&after_fn[idx + 1..]);
                break;
            }
            _ => {}
        }
        prev = c;
    }
    let Some(params) = params else {
        return false;
    };
    let mut first = params.trim_start();
    loop {
        let before = first;
        first = first.trim_start_matches('&').trim_start();
        if first.starts_with('\'') {
            let lifetime_len = 1 + leading_ident(&first[1..]).len();
            first = first[lifetime_len..].trim_start();
        }
        if let Some(rest) = strip_keyword(first, "mut") {
            first = rest;
        }
        if first == before {
            break;
        }
    }
    first
        .strip_prefix("self")
        .is_some_and(|rest| rest.chars().next().is_none_or(|c| !is_ident_char(c)))
}

/// Context-free classification of one hover signature line.
struct RaSigLineShape {
    kind: &'static str,
    ident: String,
    has_visibility: bool,
    has_initializer: bool,
}

fn strip_visibility(line: &str) -> (&str, bool) {
    let Some(rest) = line.strip_prefix("pub") else {
        return (line, false);
    };
    if let Some(after_paren) = rest.strip_prefix('(') {
        return match after_paren.find(')') {
            Some(close) => (after_paren[close + 1..].trim_start(), true),
            None => (line, false),
        };
    }
    if rest.starts_with(char::is_whitespace) {
        (rest.trim_start(), true)
    } else {
        (line, false)
    }
}

fn strip_item_qualifiers(mut s: &str) -> &str {
    loop {
        let before = s;
        for kw in ["default", "async", "unsafe", "safe", "auto", "gen"] {
            if let Some(rest) = strip_keyword(s, kw) {
                s = rest;
            }
        }
        if let Some(rest) = strip_keyword(s, "extern")
            && !rest.starts_with("crate")
        {
            // `extern "C" fn` / `extern fn`
            s = match rest.strip_prefix('"') {
                Some(abi) => abi.find('"').map_or(rest, |q| abi[q + 1..].trim_start()),
                None => rest,
            };
        }
        if let Some(rest) = strip_keyword(s, "const")
            && ["fn", "unsafe", "async", "extern"]
                .iter()
                .any(|kw| strip_keyword(rest, kw).is_some())
        {
            s = rest;
        }
        if s == before {
            return s;
        }
    }
}

fn classify_sig_line_shape(line: &str) -> RaSigLineShape {
    let shape = |kind: &'static str, ident: &str, has_visibility: bool| RaSigLineShape {
        kind,
        ident: ident.to_string(),
        has_visibility,
        has_initializer: false,
    };
    let trimmed = line.trim();
    if let Some(after_tick) = trimmed.strip_prefix('\'') {
        let name = leading_ident(after_tick);
        if !name.is_empty() {
            return shape("lifetime", &format!("'{name}"), false);
        }
    }
    if let Some(after_let) = strip_keyword(trimmed, "let") {
        let binding = strip_keyword(after_let, "mut").unwrap_or(after_let);
        return shape("value", leading_ident(binding), false);
    }

    let (after_vis, has_visibility) = strip_visibility(trimmed);
    let s = strip_item_qualifiers(after_vis);

    if let Some(after_impl) = s.strip_prefix("impl")
        && after_impl
            .chars()
            .next()
            .is_none_or(|c| c == '<' || c.is_whitespace())
    {
        return shape("impl", &impl_self_type_ident(after_impl), has_visibility);
    }
    if let Some(rest) = strip_keyword(s, "fn") {
        let ident = leading_ident(rest);
        if !ident.is_empty() {
            let kind = if fn_has_self_receiver(rest) {
                "method"
            } else {
                "function"
            };
            return shape(kind, ident, has_visibility);
        }
    }
    if let Some(rest) = strip_keyword(s, "extern").and_then(|r| strip_keyword(r, "crate")) {
        return shape("extern_crate", leading_ident(rest), has_visibility);
    }
    if let Some(rest) = strip_keyword(s, "use") {
        let path = rest.trim_end_matches(';').trim();
        let name = match path.rsplit_once(" as ") {
            Some((_, alias)) => alias.trim(),
            None => path.rsplit("::").next().unwrap_or(path).trim(),
        };
        return shape("use", leading_ident(name), has_visibility);
    }
    if let Some(rest) = strip_keyword(s, "static") {
        let rest = strip_keyword(rest, "mut").unwrap_or(rest);
        return shape("static", leading_ident(rest), has_visibility);
    }
    if let Some(rest) = strip_keyword(s, "const") {
        let ident = leading_ident(rest);
        if !ident.is_empty() {
            return RaSigLineShape {
                kind: "const",
                ident: ident.to_string(),
                has_visibility,
                has_initializer: rest.contains('='),
            };
        }
    }
    for (kw, kind) in [
        ("struct", "struct"),
        ("enum", "enum"),
        ("union", "union"),
        ("trait", "trait"),
        ("type", "type_alias"),
        ("mod", "module"),
        ("macro_rules!", "macro"),
        ("macro", "macro"),
    ] {
        if let Some(rest) = strip_keyword(s, kw) {
            let ident = leading_ident(rest);
            if !ident.is_empty() {
                return shape(kind, ident, has_visibility);
            }
        }
    }

    // Keyword-less shapes: `name: Type`, `T: Bound`, `Variant`, `Variant(u8)`, `Enum::Variant`.
    let binding = strip_keyword(s, "mut").unwrap_or(s);
    let ident = leading_ident(binding);
    if ident.is_empty() {
        return shape("unknown", "", has_visibility);
    }
    let after_ident = binding[binding.find(ident).unwrap_or(0) + ident.len()..].trim_start();
    if after_ident.starts_with("::") {
        let segments = split_path_segments_depth_aware(binding);
        let last = leading_ident(segments.last().copied().unwrap_or(""));
        return if starts_uppercase(last) {
            shape("enum_variant", last, has_visibility)
        } else {
            shape("unknown", "", has_visibility)
        };
    }
    if after_ident.starts_with(':') {
        let kind = if !has_visibility && starts_uppercase(ident) {
            "type_param"
        } else {
            "field"
        };
        return shape(kind, ident, has_visibility);
    }
    let is_variant_tail = after_ident.is_empty() || after_ident.starts_with(['(', '{', '=', ',']);
    if is_variant_tail && starts_uppercase(ident) {
        return shape("enum_variant", ident, has_visibility);
    }
    shape("unknown", "", has_visibility)
}

/// Infer `(symbol_kind, identifier)` from a single hover signature line (`REQ-RUST-255.1 C`).
///
/// Kinds: `impl`, `function`, `method`, `struct`, `enum`, `union`, `trait`, `type_alias`,
/// `const`, `static`, `macro`, `module`, `extern_crate`, `use`, `lifetime`, `type_param`,
/// `enum_variant`, `field`, `value`, and `unknown` for unparseable text (never empty).
pub fn extract_kind_and_ident_from_sig(line: &str) -> (String, String) {
    let shape = classify_sig_line_shape(line);
    (shape.kind.to_string(), shape.ident)
}

/// Extract the rust code fences from the hover header (text before the first `---` docs rule).
fn hover_header_rust_blocks(hover_markdown: &str) -> Vec<String> {
    let header = hover_markdown
        .split("\n---")
        .next()
        .unwrap_or(hover_markdown);
    let mut blocks: Vec<String> = Vec::new();
    let mut in_rust = false;
    let mut current: Vec<&str> = Vec::new();
    for line in header.lines() {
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
    blocks
}

/// Unindented signature lines that can start an item (skips attributes, comments, `where`).
fn top_level_signature_lines(signature: &str) -> Vec<&str> {
    signature
        .lines()
        .filter(|l| {
            !l.is_empty()
                && !l.starts_with(char::is_whitespace)
                && !l.starts_with("//")
                && !l.starts_with("#[")
                && !l.starts_with("#![")
                && !l.starts_with(['{', '}'])
                && *l != "where"
        })
        .collect()
}

fn is_member_kind(kind: &str) -> bool {
    matches!(kind, "function" | "method" | "const" | "type_alias")
}

/// Parse hover markdown into `(module_path, symbol_kind, symbol_short, signature)` without
/// moniker knowledge. Prefer [`parse_hover_signature_metadata_with_moniker`] when the LSIF
/// moniker (or its absence) is known.
pub fn parse_hover_signature_metadata(hover_markdown: &str) -> (String, String, String, String) {
    infer_hover_symbol_metadata(hover_markdown, RaMonikerContext::Unchecked)
}

/// Parse hover markdown into `(module_path, symbol_kind, symbol_short, signature)` using the
/// result set's LSIF moniker (`REQ-RUST-255.1 C`).
///
/// `Some(moniker)` selects the signature line matching the moniker's target segment and emits
/// `impl` for impl monikers (`krate::impl::Vec<u8>::FromHex`) with a synthesized `impl ...`
/// signature instead of the self type's struct hover. `None` means the result set has no
/// moniker, i.e. a local binding (`value`), generic parameter (`type_param`), or lifetime.
pub fn parse_hover_signature_metadata_with_moniker(
    hover_markdown: &str,
    moniker: Option<&str>,
) -> (String, String, String, String) {
    let context = match moniker.map(strip_ra_trailing_path_separator) {
        Some(m) if !m.is_empty() => RaMonikerContext::Present(m),
        _ => RaMonikerContext::Absent,
    };
    infer_hover_symbol_metadata(hover_markdown, context)
}

fn infer_hover_symbol_metadata(
    hover_markdown: &str,
    context: RaMonikerContext<'_>,
) -> (String, String, String, String) {
    let blocks = hover_header_rust_blocks(hover_markdown);
    let (raw_module_path, signature) = match blocks.len() {
        0 => (String::new(), hover_markdown.trim().to_string()),
        1 => (String::new(), blocks[0].clone()),
        _ => (blocks[0].clone(), blocks[1].clone()),
    };
    let module_path = strip_ra_trailing_path_separator(&raw_module_path).to_string();
    let module_segments = split_path_segments_depth_aware(&module_path);
    let owner_is_type = starts_uppercase(module_segments.last().copied().unwrap_or(""));

    let lines = top_level_signature_lines(&signature);
    let shapes: Vec<RaSigLineShape> = lines.iter().map(|l| classify_sig_line_shape(l)).collect();
    let container_idx = shapes
        .first()
        .filter(|s| matches!(s.kind, "impl" | "trait"))
        .map(|_| 0usize);

    let moniker_segments = match context {
        RaMonikerContext::Present(m) => split_path_segments_depth_aware(m),
        _ => Vec::new(),
    };
    let impl_idx = moniker_segments.iter().position(|s| *s == "impl");
    let target = moniker_segments.last().map(|s| leading_ident(s));

    // Select the signature line describing the symbol itself.
    let matched_idx = target
        .filter(|t| !t.is_empty())
        .and_then(|t| shapes.iter().rposition(|s| s.ident == t));
    let member_after_container_idx = container_idx.and_then(|_| {
        shapes
            .iter()
            .skip(1)
            .position(|s| is_member_kind(s.kind))
            .map(|p| p + 1)
    });
    let selected_idx = matched_idx
        .or(member_after_container_idx)
        .or(if shapes.is_empty() { None } else { Some(0) });
    let Some(selected_idx) = selected_idx else {
        return (module_path, "unknown".to_string(), String::new(), signature);
    };
    let shape = &shapes[selected_idx];
    let has_container = container_idx.is_some_and(|c| c < selected_idx);

    // An impl block's own result set hovers as the self type; its moniker ends at the self
    // type (inherent) or trait (trait impl) segment and never matches a member line.
    let is_impl_member = |impl_pos: usize| {
        matched_idx.is_some()
            && is_member_kind(shape.kind)
            && moniker_segments.len() >= impl_pos + 3
    };
    if let Some(impl_pos) = impl_idx
        && !is_impl_member(impl_pos)
        && shape.kind != "impl"
    {
        let after_impl = &moniker_segments[impl_pos + 1..];
        let self_ty = after_impl.first().copied().unwrap_or("");
        let impl_signature = match after_impl.get(1) {
            Some(trait_name) if !self_ty.is_empty() => format!("impl {trait_name} for {self_ty}"),
            _ if !self_ty.is_empty() => format!("impl {self_ty}"),
            _ => "impl".to_string(),
        };
        let mut short = type_short_name(self_ty);
        if short.is_empty() {
            short.clone_from(&shape.ident);
        }
        if short.is_empty() {
            short = "impl".to_string();
        }
        return (module_path, "impl".to_string(), short, impl_signature);
    }

    let is_local = matches!(context, RaMonikerContext::Absent);
    let is_named = matches!(context, RaMonikerContext::Present(_));
    let kind: &str = match shape.kind {
        "function" if has_container || impl_idx.is_some() || owner_is_type => "method",
        "const" if !shape.has_initializer && !shape.has_visibility => {
            // `const N: usize` generic parameter vs an item-level `const`.
            if is_local || (!is_named && module_path.is_empty()) {
                "type_param"
            } else {
                "const"
            }
        }
        "field" if shape.has_visibility || is_named => "field",
        "field" if is_local || module_path.is_empty() => "value",
        "type_param" if is_named => "field",
        "enum_variant" if is_local || (!is_named && module_path.is_empty()) => "type_param",
        other => other,
    };
    (
        module_path,
        kind.to_string(),
        shape.ident.clone(),
        signature,
    )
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
        let moniker = rs_moniker
            .get(&rs)
            .and_then(|mid| moniker_by_id.get(mid))
            .map(|m| strip_ra_trailing_path_separator(m).to_string())
            .filter(|m| !m.is_empty());
        let (module_path, symbol_kind, mut symbol_short, signature) =
            parse_hover_signature_metadata_with_moniker(hover_md, moniker.as_deref());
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

        let origin =
            classify_ra_symbol_origin(def_file.as_deref(), &symbol_id, &module_path).to_string();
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

    if timeout.is_zero() {
        return Ok(None);
    }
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

/// Normalize the raw `{severity:?} {code:?}` code text of a rust-analyzer diagnostic header
/// into clean `(code, code_source)` (`REQ-RUST-257.1 A`).
fn normalize_ra_diag_code(sev_label: &str, raw_code: &str) -> (String, String) {
    let raw = raw_code.trim();
    // Codeless diagnostics must not repeat the severity word as their code.
    let raw = if raw.eq_ignore_ascii_case(sev_label.trim()) {
        ""
    } else {
        raw
    };
    let (code, code_source) = parseltongue_core_row_types::parse_ra_diagnostic_code(raw);
    if code_source == "syntax_error" {
        return ("syntax_error".to_string(), code_source);
    }
    (code, code_source)
}

/// Parse one `rust-analyzer diagnostics` header line
/// (`at crate C, file F: Severity Code from LineCol {..} to LineCol {..}: message`) into a
/// normalized 1-based record (`REQ-RUST-257.1 A`). Returns `None` for non-header lines.
///
/// `RaLint("inactive_code", WeakWarning)` becomes `code = "inactive_code"`,
/// `code_source = "ra_lint"`; unrecognized severity labels are preserved as
/// [`V2RaDiagnosticSeverity::Unknown`] rather than silently mapped to `Hint`.
pub fn parse_ra_diagnostic_line(line: &str, workspace_root: &Path) -> Option<V2RaDiagnosticRecord> {
    let rest = line.trim_start().strip_prefix("at crate ")?;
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
    let (code, code_source) = normalize_ra_diag_code(sev_str, code_str);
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
        if let Some(rec) = parse_ra_diagnostic_line(line, workspace_root) {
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
    // Deterministic order: (severity_rank, file_path, line_start, col_start, code), with the
    // remaining fields as tie-breakers so input order never leaks into the output.
    records.sort_by(|a, b| {
        a.severity_rank
            .cmp(&b.severity_rank)
            .then_with(|| a.file_path.cmp(&b.file_path))
            .then_with(|| a.line_start.cmp(&b.line_start))
            .then_with(|| a.col_start.cmp(&b.col_start))
            .then_with(|| a.code.cmp(&b.code))
            .then_with(|| a.code_source.cmp(&b.code_source))
            .then_with(|| a.line_end.cmp(&b.line_end))
            .then_with(|| a.crate_name.cmp(&b.crate_name))
            .then_with(|| a.message.cmp(&b.message))
    });
    records.dedup();
    records
}

/// The standalone diagnostics command always loads Cargo defaults. Its inactive
/// ranges are inapplicable to a selected build (REQ-RUST-269.1).
pub fn extract_build_ra_diagnostics(
    workspace_root: &Path,
    timeout: std::time::Duration,
    selected_features: &[String],
) -> Result<V2RaDiagnosticsExtraction, V2StoreQueryError> {
    let mut result = extract_workspace_ra_diagnostics(workspace_root, timeout)?;
    if !selected_features.is_empty() {
        result
            .diagnostics
            .retain(|row| !row.code.contains("inactive_code"));
    }
    Ok(result)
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
    // Parse the streams independently so stderr backtraces cannot become
    // continuation lines of the last stdout diagnostic.
    let mut diagnostics =
        parse_ra_diagnostics_output(&String::from_utf8_lossy(&output.stdout), workspace_root);
    if diagnostics.is_empty() && !output.status.success() {
        diagnostics =
            parse_ra_diagnostics_output(&String::from_utf8_lossy(&output.stderr), workspace_root);
        if diagnostics.is_empty() {
            return Err(V2StoreQueryError::ProducerCommandFailure {
                detail: format!("rust-analyzer diagnostics exited with {}", output.status),
            });
        }
    }
    Ok(V2RaDiagnosticsExtraction {
        diagnostics,
        timed_out: false,
    })
}

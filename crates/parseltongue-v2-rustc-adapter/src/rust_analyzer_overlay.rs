use parseltongue_core_row_types::{
    EvidenceProvenanceKind, V2BrokenOverlayCaseRecord, V2RaCrosscheckSummary,
};
use parseltongue_table_store_traits::{V2OverlayDiagnosticPort, V2StoreQueryError};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

#[derive(Clone, Debug, Default)]
pub struct RustAnalyzerExternalOverlay;

impl RustAnalyzerExternalOverlay {
    pub fn new() -> Self {
        Self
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
        let ver_out = Command::new("rust-analyzer")
            .arg("--version")
            .output()
            .map_err(|e| V2StoreQueryError::ProducerCommandFailure {
                detail: format!("failed running rust-analyzer --version: {e}"),
            })?;
        let rust_analyzer_version = String::from_utf8_lossy(&ver_out.stdout).trim().to_string();

        let lsif_out = Command::new("rust-analyzer")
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

        let diag_out = Command::new("rust-analyzer")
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

            let ra = Command::new("rust-analyzer")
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
}

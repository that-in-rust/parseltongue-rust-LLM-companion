use parseltongue_core_row_types::{
    BuildConfigIdentityKey, EvidenceProvenanceKind, SemanticRelationKind, V2RaDiagnosticRecord,
    V2RaDiagnosticSeverity, V2SemanticEdgeRecord, V2SourceSpanRange,
};
use parseltongue_table_store_traits::V2StoreQueryError;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct RustcBuildTargetSpec {
    pub package_name: Option<String>,
    pub features: Vec<String>,
    pub target_kind: String,
    pub target_name: Option<String>,
    pub build_config_label: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorkspaceTargetDiscovery {
    pub targets: Vec<RustcBuildTargetSpec>,
    pub skipped: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorkspaceIndexReport {
    pub workspace_root: String,
    pub output_db_path: String,
    pub targets_discovered: usize,
    pub targets_succeeded: usize,
    pub targets_failed: Vec<String>,
    pub total_edges_indexed: usize,
    pub level1_calls: usize,
    pub level2_implicit_try: usize,
    pub level2_mir_lifecycle: usize,
}

type DumpCacheKey = (Option<String>, Vec<String>, String, Option<String>);
type DumpCacheMap = HashMap<DumpCacheKey, (String, String)>;
type SourceLinesMap = HashMap<String, Vec<String>>;
type CachedSourceLines = OnceLock<Result<SourceLinesMap, V2StoreQueryError>>;

#[derive(Clone, Debug)]
pub struct RustcThirMirCollector {
    pub workspace_root: PathBuf,
    pub cargo_target_dir: PathBuf,
    dump_cache: Arc<Mutex<DumpCacheMap>>,
    metadata_cache: Arc<OnceLock<Result<serde_json::Value, V2StoreQueryError>>>,
    metadata_calls: Arc<AtomicUsize>,
    source_lines_cache: Arc<CachedSourceLines>,
}

impl RustcThirMirCollector {
    pub fn new(workspace_root: impl AsRef<Path>, cargo_target_dir: impl AsRef<Path>) -> Self {
        Self {
            workspace_root: workspace_root.as_ref().to_path_buf(),
            cargo_target_dir: cargo_target_dir.as_ref().to_path_buf(),
            dump_cache: Arc::new(Mutex::new(HashMap::new())),
            metadata_cache: Arc::new(OnceLock::new()),
            metadata_calls: Arc::new(AtomicUsize::new(0)),
            source_lines_cache: Arc::new(OnceLock::new()),
        }
    }

    pub fn metadata_invocations(&self) -> usize {
        self.metadata_calls.load(Ordering::Relaxed)
    }

    pub fn build_rustc_wrapper_passthrough_command(
        &self,
        wrapper_binary: &Path,
        features: &[String],
    ) -> Command {
        let mut cmd = Command::new("cargo");
        cmd.arg("check")
            .arg("--manifest-path")
            .arg(self.workspace_root.join("Cargo.toml"))
            .arg("--workspace")
            .arg("--all-targets");
        if !features.is_empty() {
            cmd.arg("--features").arg(features.join(","));
        }
        cmd.env("RUSTC_WRAPPER", wrapper_binary)
            .env("RUSTC_BOOTSTRAP", "1")
            .env("CARGO_TARGET_DIR", &self.cargo_target_dir);
        cmd
    }

    fn collect_thir_and_mir(
        &self,
        spec: &RustcBuildTargetSpec,
    ) -> Result<(String, String), V2StoreQueryError> {
        let key = (
            spec.package_name.clone(),
            spec.features.clone(),
            spec.target_kind.clone(),
            spec.target_name.clone(),
        );
        if let Ok(guard) = self.dump_cache.lock()
            && let Some(cached) = guard.get(&key)
        {
            return Ok(cached.clone());
        }

        let thir = self.run_cargo_rustc_dump(spec, &["-Zunpretty=thir-flat"])?;
        let mir = self.run_cargo_rustc_dump(spec, &["-Zunpretty=mir", "-Zmir-include-spans"])?;
        if let Ok(mut guard) = self.dump_cache.lock() {
            guard.insert(key, (thir.clone(), mir.clone()));
        }
        Ok((thir, mir))
    }

    /// Extract `{impl#N}::method` item headers (including zero-call macro impls) from cached THIR dumps (`REQ-RUST-244.1`).
    pub fn collect_cached_thir_impl_items(
        &self,
    ) -> Vec<parseltongue_core_row_types::V2ThirImplItem> {
        let Ok(guard) = self.dump_cache.lock() else {
            return Vec::new();
        };
        guard
            .values()
            .flat_map(|(thir, _)| crate::readonly_sql_runner::parse_thir_impl_items(thir))
            .filter(|item| !is_sysroot_macro_path(&item.file_path))
            .collect()
    }

    fn run_cargo_rustc_dump(
        &self,
        spec: &RustcBuildTargetSpec,
        rustc_flags: &[&str],
    ) -> Result<String, V2StoreQueryError> {
        let mut cmd = Command::new("cargo");
        cmd.arg("rustc")
            .arg("--manifest-path")
            .arg(self.workspace_root.join("Cargo.toml"));
        if let Some(pkg) = &spec.package_name {
            let pkg_spec = self.resolve_cargo_package_spec(pkg);
            cmd.arg("-p").arg(pkg_spec);
        }
        if !spec.features.is_empty() {
            cmd.arg("--features").arg(spec.features.join(","));
        }
        match spec.target_kind.as_str() {
            "lib" | "proc-macro" => {
                cmd.arg("--lib");
            }
            "bin" => {
                let name = spec.target_name.as_deref().ok_or_else(|| {
                    V2StoreQueryError::InvalidRequest {
                        detail: "target_name required for bin target".to_string(),
                    }
                })?;
                cmd.arg("--bin").arg(name);
            }
            other => {
                return Err(V2StoreQueryError::InvalidRequest {
                    detail: format!("unsupported target_kind: {other}"),
                });
            }
        }
        cmd.arg("--");
        for flag in rustc_flags {
            cmd.arg(flag);
        }
        cmd.env("RUSTC_BOOTSTRAP", "1")
            .env("CARGO_TARGET_DIR", &self.cargo_target_dir);

        let output = cmd
            .output()
            .map_err(|e| V2StoreQueryError::ProducerCommandFailure {
                detail: format!("failed spawning cargo rustc: {e}"),
            })?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(V2StoreQueryError::ProducerCommandFailure {
                detail: format!(
                    "cargo rustc failed for {} (status {}): {}",
                    spec.build_config_label, output.status, stderr
                ),
            });
        }
        String::from_utf8(output.stdout).map_err(|e| V2StoreQueryError::ParseFailure {
            detail: format!("non-UTF-8 rustc dump output: {e}"),
        })
    }

    fn load_workspace_metadata(&self) -> Result<serde_json::Value, V2StoreQueryError> {
        self.metadata_cache
            .get_or_init(|| {
                self.metadata_calls.fetch_add(1, Ordering::Relaxed);
                let out = Command::new("cargo")
                    .arg("metadata")
                    .arg("--manifest-path")
                    .arg(self.workspace_root.join("Cargo.toml"))
                    .arg("--no-deps")
                    .arg("--format-version")
                    .arg("1")
                    .output()
                    .map_err(|e| V2StoreQueryError::ProducerCommandFailure {
                        detail: format!("failed running cargo metadata: {e}"),
                    })?;
                if !out.status.success() {
                    return Err(V2StoreQueryError::ProducerCommandFailure {
                        detail: format!(
                            "cargo metadata failed: {}",
                            String::from_utf8_lossy(&out.stderr)
                        ),
                    });
                }
                serde_json::from_slice(&out.stdout).map_err(|e| V2StoreQueryError::ParseFailure {
                    detail: format!("invalid cargo metadata json: {e}"),
                })
            })
            .clone()
    }

    fn load_source_lines(&self) -> Result<HashMap<String, Vec<String>>, V2StoreQueryError> {
        self.source_lines_cache
            .get_or_init(|| {
                let mut out = HashMap::new();
                let canonical_root = self
                    .workspace_root
                    .canonicalize()
                    .unwrap_or_else(|_| self.workspace_root.clone());

                let mut base_root = canonical_root.clone();
                let mut source_dirs: BTreeSet<PathBuf> = BTreeSet::new();
                for subdir in ["src", "crates"] {
                    let dir = canonical_root.join(subdir);
                    if dir.is_dir() {
                        source_dirs.insert(dir);
                    }
                }
                if let Ok(meta) = self.load_workspace_metadata() {
                    if let Some(ws_str) = meta
                        .get("workspace_root")
                        .and_then(serde_json::Value::as_str)
                    {
                        let ws_path = PathBuf::from(ws_str);
                        base_root = ws_path.canonicalize().unwrap_or(ws_path);
                    }
                    if let Some(packages) =
                        meta.get("packages").and_then(serde_json::Value::as_array)
                    {
                        for pkg in packages {
                            if let Some(manifest_str) =
                                pkg.get("manifest_path").and_then(serde_json::Value::as_str)
                                && let Some(pkg_dir) = Path::new(manifest_str).parent()
                            {
                                let src_dir = pkg_dir.join("src");
                                if src_dir.is_dir() {
                                    source_dirs.insert(src_dir.canonicalize().unwrap_or(src_dir));
                                }
                            }
                            if let Some(targets) =
                                pkg.get("targets").and_then(serde_json::Value::as_array)
                            {
                                for target in targets {
                                    if let Some(src_path_str) =
                                        target.get("src_path").and_then(serde_json::Value::as_str)
                                        && let Some(parent) = Path::new(src_path_str).parent()
                                        && parent.is_dir()
                                    {
                                        let canon = parent
                                            .canonicalize()
                                            .unwrap_or_else(|_| parent.to_path_buf());
                                        if canon.starts_with(&base_root) {
                                            source_dirs.insert(canon);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                for dir in source_dirs {
                    if dir.starts_with(&base_root) {
                        collect_rs_files(&base_root, &dir, &mut out)?;
                    }
                }
                Ok(out)
            })
            .clone()
    }

    pub fn resolve_cargo_package_spec(&self, pkg_name: &str) -> String {
        if let Ok(meta) = self.load_workspace_metadata()
            && let Some(packages) = meta.get("packages").and_then(serde_json::Value::as_array)
        {
            for pkg in packages {
                if pkg.get("name").and_then(serde_json::Value::as_str) == Some(pkg_name)
                    && let Some(id) = pkg.get("id").and_then(serde_json::Value::as_str)
                {
                    return id.to_string();
                }
            }
        }
        pkg_name.to_string()
    }

    /// Discover all non-default optional Cargo features across workspace packages.
    pub fn discover_workspace_features(&self) -> Result<Vec<String>, V2StoreQueryError> {
        let meta = self.load_workspace_metadata()?;
        let mut features = BTreeSet::new();
        if let Some(packages) = meta.get("packages").and_then(serde_json::Value::as_array) {
            for pkg in packages {
                let declared = extract_package_feature_map(pkg);
                for feat_name in declared.keys() {
                    if feat_name != "default" {
                        features.insert(feat_name.clone());
                    }
                }
            }
        }
        Ok(features.into_iter().collect())
    }

    /// Discover workspace targets filtered by optional package names and `--all-features`.
    pub fn discover_workspace_targets_filtered(
        &self,
        features: &[String],
        packages: &[String],
        all_features: bool,
    ) -> Result<WorkspaceTargetDiscovery, V2StoreQueryError> {
        let effective_features = if all_features {
            self.discover_workspace_features()?
        } else {
            features.to_vec()
        };
        let mut discovery = self.discover_workspace_targets_detailed(&effective_features)?;
        if !packages.is_empty() {
            let wanted: BTreeSet<&str> = packages.iter().map(String::as_str).collect();
            discovery.targets.retain(|t| {
                t.package_name
                    .as_deref()
                    .is_some_and(|name| wanted.contains(name))
            });
        }
        Ok(discovery)
    }

    /// Parse `cargo check --message-format=json` lines into unified diagnostics.
    pub fn parse_rustc_json_diagnostics(stdout: &str) -> Vec<V2RaDiagnosticRecord> {
        let mut out = Vec::new();
        for line in stdout.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || !trimmed.starts_with('{') {
                continue;
            }
            let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) else {
                continue;
            };
            if val.get("reason").and_then(serde_json::Value::as_str) != Some("compiler-message") {
                continue;
            }
            let crate_name = val
                .get("target")
                .and_then(|t| t.get("name"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or("unknown")
                .to_string();
            let Some(msg_obj) = val.get("message") else {
                continue;
            };
            let level = msg_obj
                .get("level")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("warning");
            if !matches!(level, "error" | "warning") {
                continue;
            }
            let code = msg_obj
                .get("code")
                .and_then(|c| c.get("code"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or(level)
                .to_string();
            let message = msg_obj
                .get("message")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .to_string();
            let primary_span = msg_obj
                .get("spans")
                .and_then(serde_json::Value::as_array)
                .and_then(|spans| {
                    spans
                        .iter()
                        .find(|s| {
                            s.get("is_primary").and_then(serde_json::Value::as_bool) == Some(true)
                        })
                        .or_else(|| spans.first())
                });
            let Some(span) = primary_span else {
                continue;
            };
            let file_path = span
                .get("file_name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .replace('\\', "/");
            if file_path.is_empty() {
                continue;
            }
            let line_start = span
                .get("line_start")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(1) as u32;
            let line_end = span
                .get("line_end")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(u64::from(line_start)) as u32;
            let col_start = span
                .get("column_start")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(1) as u32;
            let severity = V2RaDiagnosticSeverity::parse_label(level);
            let code_source = if code.starts_with('E') && code.len() == 5 {
                "rustc_error".to_string()
            } else {
                "rustc_lint".to_string()
            };
            out.push(V2RaDiagnosticRecord {
                crate_name,
                file_path,
                line_start,
                line_end,
                col_start,
                severity,
                code,
                code_source,
                severity_rank: severity.severity_rank(),
                message,
                evidence_source: "rustc".to_string(),
            });
        }
        out
    }

    /// Run `cargo check --message-format=json` to capture rustc compiler diagnostics on broken targets.
    pub fn collect_rustc_json_diagnostics(
        &self,
        features: &[String],
        packages: &[String],
        all_features: bool,
    ) -> Vec<V2RaDiagnosticRecord> {
        let mut cmd = Command::new("cargo");
        cmd.arg("check")
            .arg("--manifest-path")
            .arg(self.workspace_root.join("Cargo.toml"))
            .arg("--message-format=json");
        if packages.is_empty() {
            cmd.arg("--workspace");
        } else {
            for pkg in packages {
                cmd.arg("-p").arg(self.resolve_cargo_package_spec(pkg));
            }
        }
        if all_features {
            cmd.arg("--all-features");
        } else if !features.is_empty() {
            cmd.arg("--features").arg(features.join(","));
        }
        cmd.env("CARGO_TARGET_DIR", &self.cargo_target_dir);
        let Ok(output) = cmd.output() else {
            return Vec::new();
        };
        let stdout = String::from_utf8_lossy(&output.stdout);
        Self::parse_rustc_json_diagnostics(&stdout)
    }

    pub fn discover_workspace_targets_detailed(
        &self,
        features: &[String],
    ) -> Result<WorkspaceTargetDiscovery, V2StoreQueryError> {
        let meta = self.load_workspace_metadata()?;
        let mut targets = Vec::new();
        let mut skipped = Vec::new();
        if let Some(packages) = meta.get("packages").and_then(serde_json::Value::as_array) {
            for pkg in packages {
                let Some(pkg_name) = pkg.get("name").and_then(serde_json::Value::as_str) else {
                    continue;
                };
                let declared_features = extract_package_feature_map(pkg);
                let pkg_features: Vec<String> = features
                    .iter()
                    .filter(|f| declared_features.contains_key(f.as_str()))
                    .cloned()
                    .collect();
                let effective_enabled =
                    expand_effective_features(&declared_features, &pkg_features);
                let feat_prefix = if pkg_features.is_empty() {
                    "default".to_string()
                } else {
                    pkg_features.join("+")
                };

                if let Some(pkg_targets) = pkg.get("targets").and_then(serde_json::Value::as_array)
                {
                    for target in pkg_targets {
                        let Some(kinds) = target.get("kind").and_then(serde_json::Value::as_array)
                        else {
                            continue;
                        };
                        let is_proc_macro = kinds.iter().any(|k| k.as_str() == Some("proc-macro"));
                        let is_lib = kinds.iter().any(|k| {
                            matches!(
                                k.as_str(),
                                Some("lib" | "rlib" | "dylib" | "cdylib" | "staticlib")
                            )
                        });
                        let is_bin = kinds.iter().any(|k| k.as_str() == Some("bin"));
                        let tname = target
                            .get("name")
                            .and_then(serde_json::Value::as_str)
                            .map(String::from);

                        if is_proc_macro {
                            targets.push(RustcBuildTargetSpec {
                                package_name: Some(pkg_name.to_string()),
                                features: pkg_features.clone(),
                                target_kind: "proc-macro".to_string(),
                                target_name: None,
                                build_config_label: format!("{feat_prefix}:{pkg_name}:proc-macro"),
                            });
                        } else if is_lib {
                            targets.push(RustcBuildTargetSpec {
                                package_name: Some(pkg_name.to_string()),
                                features: pkg_features.clone(),
                                target_kind: "lib".to_string(),
                                target_name: None,
                                build_config_label: format!("{feat_prefix}:{pkg_name}:lib"),
                            });
                        } else if is_bin && let Some(bin_name) = tname {
                            let missing_required: Vec<String> = target
                                .get("required-features")
                                .and_then(serde_json::Value::as_array)
                                .into_iter()
                                .flatten()
                                .filter_map(serde_json::Value::as_str)
                                .filter(|req| !effective_enabled.contains(*req))
                                .map(String::from)
                                .collect();
                            if !missing_required.is_empty() {
                                skipped.push(format!(
                                    "{pkg_name}:bin:{bin_name} (requires features: {})",
                                    missing_required.join(", ")
                                ));
                                continue;
                            }
                            targets.push(RustcBuildTargetSpec {
                                package_name: Some(pkg_name.to_string()),
                                features: pkg_features.clone(),
                                target_kind: "bin".to_string(),
                                target_name: Some(bin_name.clone()),
                                build_config_label: format!(
                                    "{feat_prefix}:{pkg_name}:bin:{bin_name}"
                                ),
                            });
                        }
                    }
                }
            }
        }
        Ok(WorkspaceTargetDiscovery { targets, skipped })
    }

    pub fn discover_workspace_targets(
        &self,
        features: &[String],
    ) -> Result<Vec<RustcBuildTargetSpec>, V2StoreQueryError> {
        Ok(self.discover_workspace_targets_detailed(features)?.targets)
    }

    pub fn collect_level1_thir_calls(
        &self,
        targets: &[RustcBuildTargetSpec],
    ) -> Result<Vec<V2SemanticEdgeRecord>, V2StoreQueryError> {
        let src_lines = self.load_source_lines()?;
        let mut rows = Vec::new();
        for spec in targets {
            let (thir, _) = self.collect_thir_and_mir(spec)?;
            let parsed = parse_thir_calls(&thir, &spec.build_config_label, &src_lines)?;
            rows.extend(parsed);
        }
        Ok(rows)
    }

    pub fn collect_level2_implicit_try(
        &self,
        targets: &[RustcBuildTargetSpec],
    ) -> Result<Vec<V2SemanticEdgeRecord>, V2StoreQueryError> {
        let src_lines = self.load_source_lines()?;
        let mut rows = Vec::new();
        for spec in targets {
            let (_, mir) = self.collect_thir_and_mir(spec)?;
            rows.extend(parse_mir_implicit_try(
                &mir,
                &spec.build_config_label,
                &src_lines,
            ));
        }
        Ok(rows)
    }

    pub fn collect_level2_mir_lifecycle(
        &self,
        targets: &[RustcBuildTargetSpec],
    ) -> Result<Vec<V2SemanticEdgeRecord>, V2StoreQueryError> {
        let src_lines = self.load_source_lines()?;
        let mut rows = Vec::new();
        for spec in targets {
            let (_, mir) = self.collect_thir_and_mir(spec)?;
            rows.extend(parse_mir_lifecycle_facts(
                &mir,
                &spec.build_config_label,
                &src_lines,
            ));
        }
        Ok(rows)
    }
}

fn extract_package_feature_map(pkg: &serde_json::Value) -> HashMap<String, Vec<String>> {
    pkg.get("features")
        .and_then(serde_json::Value::as_object)
        .map(|obj| {
            obj.iter()
                .map(|(k, v)| {
                    let deps = v
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(serde_json::Value::as_str)
                        .map(String::from)
                        .collect();
                    (k.clone(), deps)
                })
                .collect()
        })
        .unwrap_or_default()
}

fn expand_effective_features(
    declared: &HashMap<String, Vec<String>>,
    requested: &[String],
) -> BTreeSet<String> {
    let mut enabled: BTreeSet<String> = requested.iter().cloned().collect();
    if declared.contains_key("default") {
        enabled.insert("default".to_string());
    }
    let mut queue: Vec<String> = enabled.iter().cloned().collect();
    while let Some(feat) = queue.pop() {
        if let Some(children) = declared.get(&feat) {
            for child in children {
                let name = child.split('/').next().unwrap_or(child);
                if declared.contains_key(name) && enabled.insert(name.to_string()) {
                    queue.push(name.to_string());
                }
            }
        }
    }
    enabled
}

pub fn is_sysroot_macro_path(path: &str) -> bool {
    path.starts_with("library/std/")
        || path.starts_with("library/core/")
        || path.starts_with("library/alloc/")
        || path.starts_with("/rustc/")
        || path.starts_with("registry/")
        || path.contains("/lib/rustlib/src/rust/library/")
}

pub fn filter_workspace_only_edges(edges: Vec<V2SemanticEdgeRecord>) -> Vec<V2SemanticEdgeRecord> {
    edges
        .into_iter()
        .filter(|e| !is_sysroot_macro_path(&e.span.relative_file_path))
        .collect()
}

fn is_workspace_source_path(path: &str, src_lines: &HashMap<String, Vec<String>>) -> bool {
    if is_sysroot_macro_path(path) {
        return false;
    }
    if src_lines.contains_key(path) {
        return true;
    }
    !path.starts_with('/')
        && !path.starts_with("registry/")
        && !path.starts_with("library/")
        && (path.starts_with("src/") || path.starts_with("crates/"))
}

fn collect_rs_files(
    workspace_root: &Path,
    dir: &Path,
    out: &mut HashMap<String, Vec<String>>,
) -> Result<(), V2StoreQueryError> {
    let entries = std::fs::read_dir(dir).map_err(|e| V2StoreQueryError::IoFailure {
        detail: format!("failed reading {}: {e}", dir.display()),
    })?;
    for entry_res in entries {
        let entry = entry_res.map_err(|e| V2StoreQueryError::IoFailure {
            detail: format!("failed reading dir entry: {e}"),
        })?;
        let path = entry.path();
        if path.is_dir() {
            collect_rs_files(workspace_root, &path, out)?;
        } else if path.extension().and_then(|s| s.to_str()) == Some("rs") {
            let rel = path
                .strip_prefix(workspace_root)
                .map_err(|e| V2StoreQueryError::IoFailure {
                    detail: format!("strip_prefix failed: {e}"),
                })?
                .to_string_lossy()
                .replace('\\', "/");
            let content =
                std::fs::read_to_string(&path).map_err(|e| V2StoreQueryError::IoFailure {
                    detail: format!("failed reading {}: {e}", path.display()),
                })?;
            let lines: Vec<String> = content.split_inclusive('\n').map(String::from).collect();
            out.insert(rel, lines);
        }
    }
    Ok(())
}

fn byte_offset(lines: &[String], line: u32, col: u32) -> Option<u64> {
    let line_idx = line.checked_sub(1)? as usize;
    let target_line = lines.get(line_idx)?;
    let prefix_bytes: usize = lines.get(..line_idx)?.iter().map(String::len).sum();
    let col_idx = col.checked_sub(1)? as usize;
    let col_bytes: usize = target_line.chars().take(col_idx).map(char::len_utf8).sum();
    Some((prefix_bytes + col_bytes) as u64)
}

fn normalize_span(
    file_raw: &str,
    line_columns: [u32; 4],
    src_lines: &HashMap<String, Vec<String>>,
) -> V2SourceSpanRange {
    if let Some(lines) = src_lines.get(file_raw) {
        let start = byte_offset(lines, line_columns[0], line_columns[1]);
        let end = byte_offset(lines, line_columns[2], line_columns[3]);
        return V2SourceSpanRange {
            relative_file_path: file_raw.to_string(),
            line_columns,
            byte_range: start.zip(end).map(|(s, e)| [s, e]),
        };
    }
    for marker in [
        "/library/core/src/",
        "/library/alloc/src/",
        "/library/std/src/",
    ] {
        if let Some((_, rest)) = file_raw.split_once(marker) {
            return V2SourceSpanRange {
                relative_file_path: format!("{}{}", marker.trim_start_matches('/'), rest),
                line_columns,
                byte_range: None,
            };
        }
    }
    if let Some((_, after_reg)) = file_raw.split_once("/registry/src/") {
        let tail = after_reg
            .split_once('/')
            .map_or(after_reg, |(_, rest)| rest);
        return V2SourceSpanRange {
            relative_file_path: format!("registry/{tail}"),
            line_columns,
            byte_range: None,
        };
    }
    V2SourceSpanRange {
        relative_file_path: file_raw.to_string(),
        line_columns,
        byte_range: None,
    }
}

fn parse_span_coords(raw: &str) -> Option<(String, [u32; 4], Option<u32>)> {
    let (coords_part, ctx) = match raw.rfind(" (#") {
        Some(pos) => {
            let after = raw.get(pos + 3..)?;
            let ctx_num = after.strip_suffix(')')?.parse::<u32>().ok()?;
            (raw.get(..pos)?, Some(ctx_num))
        }
        None => (raw, None),
    };
    let (start_part, end_part) = coords_part.rsplit_once(": ")?;
    let (end_line_s, end_col_s) = end_part.split_once(':')?;
    let end_line = end_line_s.parse::<u32>().ok()?;
    let end_col = end_col_s.parse::<u32>().ok()?;

    let (file_and_line, start_col_s) = start_part.rsplit_once(':')?;
    let start_col = start_col_s.parse::<u32>().ok()?;
    let (file_part, start_line_s) = file_and_line.rsplit_once(':')?;
    let start_line = start_line_s.parse::<u32>().ok()?;
    Some((
        file_part.to_string(),
        [start_line, start_col, end_line, end_col],
        ctx,
    ))
}

fn parse_thir_calls(
    raw_thir: &str,
    build_config: &str,
    src_lines: &HashMap<String, Vec<String>>,
) -> Result<Vec<V2SemanticEdgeRecord>, V2StoreQueryError> {
    let expected_calls = raw_thir
        .lines()
        .filter(|line| *line == "            kind: Call {")
        .count();
    let lines: Vec<&str> = raw_thir.lines().collect();
    let mut rows = Vec::with_capacity(expected_calls);
    let mut synthetic_skipped = 0usize;
    let mut current_owner: Option<String> = None;
    let mut i = 0usize;

    while i < lines.len() {
        let line = lines[i];
        if line.starts_with("DefId(")
            && line.ends_with("):")
            && let Some((_, rest)) = line.split_once(" ~ ")
            && let Some(owner) = rest.strip_suffix("):")
        {
            current_owner = Some(owner.to_string());
            i += 1;
            continue;
        }
        if line == "        Expr {" && lines.get(i + 1).copied() == Some("            kind: Call {")
        {
            let owner = current_owner
                .clone()
                .ok_or_else(|| V2StoreQueryError::ParseFailure {
                    detail: "encountered THIR Call without enclosing DefId".to_string(),
                })?;
            let start = i + 2;
            let mut end = start;
            while end < lines.len() && lines[end] != "        }," {
                end += 1;
            }
            let block = &lines[start..end];
            let (target, relation) = match block.first().copied() {
                Some("                ty: FnDef(") => {
                    let def_line = block.get(1).copied().unwrap_or_default().trim();
                    let callee = def_line
                        .split_once(" ~ ")
                        .and_then(|(_, rest)| rest.strip_suffix("),"))
                        .ok_or_else(|| V2StoreQueryError::ParseFailure {
                            detail: format!("malformed FnDef line: {def_line}"),
                        })?;
                    (callee.to_string(), SemanticRelationKind::DirectFnDefCall)
                }
                Some(s) if s.starts_with("                ty: FnPtr(") => (
                    "<fn_ptr>".to_string(),
                    SemanticRelationKind::IndirectFnPtrCall,
                ),
                _ => (
                    "<closure_or_other>".to_string(),
                    SemanticRelationKind::OtherCallableCall,
                ),
            };

            let mut span_opt = None;
            let mut syntax_ctx = None;
            let mut from_hir_call = None;
            for &bl in block {
                if let Some(rest) = bl.strip_prefix("            span: ")
                    && let Some(trimmed) = rest.strip_suffix(',')
                    && let Some((file_raw, lc, ctx)) = parse_span_coords(trimmed)
                {
                    span_opt = Some(normalize_span(&file_raw, lc, src_lines));
                    syntax_ctx = ctx;
                } else if let Some(val) = bl.strip_prefix("                from_hir_call: ") {
                    from_hir_call = Some(val.trim_end_matches(',') == "true");
                }
            }

            let Some(span) = span_opt else {
                // Compiler-synthesized items (e.g. proc-macro _::_DECLS export shims) carry
                // `no-location` spans with no source file; skip them cleanly.
                synthetic_skipped += 1;
                i = end + 1;
                continue;
            };
            let hir = from_hir_call.ok_or_else(|| V2StoreQueryError::ParseFailure {
                detail: format!("missing from_hir_call in THIR Call under {owner}"),
            })?;

            let detail_label = is_sysroot_macro_path(&span.relative_file_path)
                .then(|| "sysroot_macro".to_string());
            rows.push(V2SemanticEdgeRecord {
                build_config: BuildConfigIdentityKey(build_config.to_string()),
                relation,
                owner,
                target,
                span,
                evidence_source: EvidenceProvenanceKind::RustcThir,
                from_hir_call: Some(hir),
                syntax_context: syntax_ctx,
                detail_label,
                secondary_type: None,
                basic_block: None,
                local_slot: None,
                guard_types: Vec::new(),
            });
            i = end + 1;
            continue;
        }
        i += 1;
    }

    if rows.len() + synthetic_skipped != expected_calls {
        return Err(V2StoreQueryError::ParseFailure {
            detail: format!(
                "THIR call count mismatch in {build_config}: parsed {} vs expected {expected_calls}",
                rows.len()
            ),
        });
    }
    Ok(rows)
}

fn extract_mir_span_comment(line: &str) -> Option<(String, [u32; 4])> {
    let (_, after_scope) = line.split_once("// scope ")?;
    let (_, after_at) = after_scope.split_once(" at ")?;
    let mut parts = after_at.splitn(3, ' ');
    let start_tok = parts.next()?;
    let end_tok = parts.next()?;
    let combined = format!("{start_tok} {end_tok}");
    let (file_raw, lc, _) = parse_span_coords(&combined)?;
    Some((file_raw, lc))
}

fn split_mir_bodies(mir: &str) -> Vec<(String, Vec<&str>)> {
    let lines: Vec<&str> = mir.lines().collect();
    let mut bodies = Vec::new();
    let mut i = 0usize;
    while i < lines.len() {
        let line = lines[i];
        if let Some(rest) = line.strip_prefix("fn ")
            && line.ends_with('{')
        {
            let owner = rest
                .split('{')
                .next()
                .unwrap_or_default()
                .trim()
                .split('(')
                .next()
                .unwrap_or_default()
                .trim()
                .to_string();
            let start = i + 1;
            let mut end = start;
            while end < lines.len() && lines[end] != "}" {
                end += 1;
            }
            bodies.push((owner, lines[start..end].to_vec()));
            i = end + 1;
            continue;
        }
        i += 1;
    }
    bodies
}

fn parse_from_residual_types(call_expr: &str) -> (String, String) {
    let Some(lt) = call_expr.find('<') else {
        return ("unknown".to_string(), "unknown".to_string());
    };
    let rest = &call_expr[lt + 1..];
    for marker in [
        " as std::ops::FromResidual<",
        " as core::ops::FromResidual<",
        " as FromResidual<",
    ] {
        if let Some((target_ty, after_marker)) = rest.split_once(marker)
            && let Some((residual_ty, _)) = after_marker.split_once(">>::from_residual")
        {
            return (target_ty.to_string(), residual_ty.to_string());
        }
    }
    ("unknown".to_string(), "unknown".to_string())
}

fn parse_mir_implicit_try(
    mir: &str,
    build_config: &str,
    src_lines: &HashMap<String, Vec<String>>,
) -> Vec<V2SemanticEdgeRecord> {
    let mut rows = Vec::new();
    for (owner, body_lines) in split_mir_bodies(mir) {
        for line in body_lines {
            if !line.contains("from_residual(") {
                continue;
            }
            let Some((file_raw, lc)) = extract_mir_span_comment(line) else {
                continue;
            };
            let span = normalize_span(&file_raw, lc, src_lines);
            if !is_workspace_source_path(&span.relative_file_path, src_lines) {
                continue;
            }
            let after_eq = line.split_once('=').map_or(line, |(_, r)| r);
            let call_expr = after_eq
                .split_once("->")
                .map_or(after_eq, |(l, _)| l)
                .trim();
            let (target_ty, residual_ty) = parse_from_residual_types(call_expr);
            rows.push(V2SemanticEdgeRecord {
                build_config: BuildConfigIdentityKey(build_config.to_string()),
                relation: SemanticRelationKind::ImplicitTry,
                owner: owner.clone(),
                target: call_expr.to_string(),
                span,
                evidence_source: EvidenceProvenanceKind::RustcMir,
                from_hir_call: None,
                syntax_context: None,
                detail_label: Some(target_ty),
                secondary_type: Some(residual_ty),
                basic_block: None,
                local_slot: None,
                guard_types: Vec::new(),
            });
        }
    }
    rows
}

fn parse_mir_lifecycle_facts(
    mir: &str,
    build_config: &str,
    src_lines: &HashMap<String, Vec<String>>,
) -> Vec<V2SemanticEdgeRecord> {
    let mut rows = Vec::new();
    for (owner, body_lines) in split_mir_bodies(mir) {
        let mut locals_map: HashMap<String, String> = HashMap::new();
        for &line in &body_lines {
            let trimmed = line
                .strip_prefix("    let mut ")
                .or_else(|| line.strip_prefix("    let "));
            if let Some(rest) = trimmed
                && rest.starts_with('_')
                && let Some((loc, after_colon)) = rest.split_once(": ")
                && let Some((ty, _)) = after_colon.split_once(';')
            {
                locals_map.insert(loc.to_string(), ty.trim().to_string());
            }
        }

        let guard_locals: BTreeSet<String> = locals_map
            .iter()
            .filter(|(_, ty)| ty.contains("MutexGuard"))
            .map(|(loc, _)| loc.clone())
            .collect();
        let sorted_guard_types: Vec<String> = guard_locals
            .iter()
            .filter_map(|g| locals_map.get(g).cloned())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();

        let mut guard_live = false;
        let mut guard_released = false;
        let mut i = 0usize;

        while i < body_lines.len() {
            let line = body_lines[i];
            if let Some(after_indent) = line.strip_prefix("    bb")
                && line.ends_with(": {")
            {
                let header = after_indent.trim_end_matches(": {");
                let (bb_num, is_cleanup) = match header.strip_suffix(" (cleanup)") {
                    Some(num) => (num, true),
                    None => (header, false),
                };
                let bb_name = format!("bb{bb_num}");
                let start = i + 1;
                let mut end = start;
                while end < body_lines.len() && body_lines[end] != "    }" {
                    end += 1;
                }

                for &raw_line in &body_lines[start..end] {
                    let trimmed = raw_line.trim();
                    let span_pair = extract_mir_span_comment(trimmed);

                    if let Some(after_drop) = trimmed.strip_prefix("drop(_")
                        && let Some((digits, _)) = after_drop.split_once(')')
                        && digits.chars().all(|c| c.is_ascii_digit())
                        && let Some((ref file_raw, lc)) = span_pair
                    {
                        let span = normalize_span(file_raw, lc, src_lines);
                        if is_workspace_source_path(&span.relative_file_path, src_lines) {
                            let loc = format!("_{digits}");
                            let target_type = locals_map
                                .get(&loc)
                                .cloned()
                                .unwrap_or_else(|| "unknown".to_string());
                            rows.push(V2SemanticEdgeRecord {
                                build_config: BuildConfigIdentityKey(build_config.to_string()),
                                relation: if is_cleanup {
                                    SemanticRelationKind::UnwindCleanup
                                } else {
                                    SemanticRelationKind::ImplicitDrop
                                },
                                owner: owner.clone(),
                                target: target_type,
                                span,
                                evidence_source: EvidenceProvenanceKind::RustcMir,
                                from_hir_call: None,
                                syntax_context: None,
                                detail_label: None,
                                secondary_type: None,
                                basic_block: Some(bb_name.clone()),
                                local_slot: Some(loc),
                                guard_types: Vec::new(),
                            });
                        }
                    }

                    if trimmed.contains("PointerCoercion(Unsize")
                        && let Some((ref file_raw, lc)) = span_pair
                    {
                        let span = normalize_span(file_raw, lc, src_lines);
                        if is_workspace_source_path(&span.relative_file_path, src_lines) {
                            let target_type = trimmed
                                .split_once(" as ")
                                .and_then(|(_, r)| r.split_once(" (PointerCoercion(Unsize"))
                                .map_or("unknown", |(ty, _)| ty.trim())
                                .to_string();
                            rows.push(V2SemanticEdgeRecord {
                                build_config: BuildConfigIdentityKey(build_config.to_string()),
                                relation: SemanticRelationKind::VtableUnsize,
                                owner: owner.clone(),
                                target: target_type,
                                span,
                                evidence_source: EvidenceProvenanceKind::RustcMir,
                                from_hir_call: None,
                                syntax_context: None,
                                detail_label: None,
                                secondary_type: None,
                                basic_block: Some(bb_name.clone()),
                                local_slot: None,
                                guard_types: Vec::new(),
                            });
                        }
                    }

                    if !guard_locals.is_empty()
                        && !is_cleanup
                        && trimmed.starts_with('_')
                        && let Some((lhs, rest)) = trimmed.split_once(" = ")
                        && let Some((rhs, _)) = rest.split_once(" -> [return:")
                    {
                        let callee = rhs.split('(').next().unwrap_or_default().trim();
                        if guard_locals.contains(lhs) {
                            guard_live = true;
                            continue;
                        }
                        if callee.contains("std::mem::drop") && callee.contains("MutexGuard") {
                            guard_live = false;
                            guard_released = true;
                            continue;
                        }
                        if let Some((ref file_raw, lc)) = span_pair {
                            let span = normalize_span(file_raw, lc, src_lines);
                            if is_workspace_source_path(&span.relative_file_path, src_lines) {
                                if guard_live {
                                    rows.push(V2SemanticEdgeRecord {
                                        build_config: BuildConfigIdentityKey(
                                            build_config.to_string(),
                                        ),
                                        relation: SemanticRelationKind::LiveGuardAtCall,
                                        owner: owner.clone(),
                                        target: callee.to_string(),
                                        span,
                                        evidence_source: EvidenceProvenanceKind::RustcMir,
                                        from_hir_call: None,
                                        syntax_context: None,
                                        detail_label: None,
                                        secondary_type: None,
                                        basic_block: Some(bb_name.clone()),
                                        local_slot: None,
                                        guard_types: sorted_guard_types.clone(),
                                    });
                                } else if guard_released {
                                    rows.push(V2SemanticEdgeRecord {
                                        build_config: BuildConfigIdentityKey(
                                            build_config.to_string(),
                                        ),
                                        relation:
                                            SemanticRelationKind::NegativeGuardReleasedBeforeCall,
                                        owner: owner.clone(),
                                        target: callee.to_string(),
                                        span,
                                        evidence_source: EvidenceProvenanceKind::RustcMir,
                                        from_hir_call: None,
                                        syntax_context: None,
                                        detail_label: None,
                                        secondary_type: None,
                                        basic_block: Some(bb_name.clone()),
                                        local_slot: None,
                                        guard_types: Vec::new(),
                                    });
                                }
                            }
                        }
                    }
                }
                i = end + 1;
                continue;
            }
            i += 1;
        }
    }
    rows
}

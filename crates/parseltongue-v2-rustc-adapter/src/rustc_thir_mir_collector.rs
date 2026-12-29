use parseltongue_core_row_types::{
    BuildConfigIdentityKey, EvidenceProvenanceKind, RustcTargetKind, SemanticRelationKind,
    V2RaDiagnosticRecord, V2RaDiagnosticSeverity, V2SemanticEdgeRecord, V2SourceSpanRange,
    classify_drop_significance,
};
use parseltongue_table_store_traits::V2StoreQueryError;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

mod guard_flow;

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct RustcBuildTargetSpec {
    pub package_name: Option<String>,
    pub features: Vec<String>,
    pub target_kind: String,
    pub target_name: Option<String>,
    pub build_config_label: String,
}

impl RustcBuildTargetSpec {
    /// Typed view of `target_kind` (`REQ-RUST-254.1 A`). `target_kind` stays the
    /// source of truth so existing struct-literal callers keep compiling.
    pub fn kind(&self) -> Option<RustcTargetKind> {
        parse_rustc_target_kind(&self.target_kind)
    }

    /// True when this spec compiles the library with `--lib --profile test`.
    pub fn is_lib_test(&self) -> bool {
        self.kind() == Some(RustcTargetKind::LibTest)
    }

    /// True for `LibTest`, `Test`, and `Bench` shards.
    pub fn is_test_or_bench(&self) -> bool {
        self.kind().is_some_and(RustcTargetKind::is_test_or_bench)
    }
}

/// Parse a `target_kind` label (`RustcTargetKind::as_str`) back into the enum.
pub fn parse_rustc_target_kind(label: &str) -> Option<RustcTargetKind> {
    match label {
        "lib" => Some(RustcTargetKind::Lib),
        "proc-macro" => Some(RustcTargetKind::ProcMacro),
        "bin" => Some(RustcTargetKind::Bin),
        "lib-test" => Some(RustcTargetKind::LibTest),
        "test" => Some(RustcTargetKind::Test),
        "bench" => Some(RustcTargetKind::Bench),
        "example" => Some(RustcTargetKind::Example),
        _ => None,
    }
}

/// One Cargo target discovered from `cargo metadata`, before index selection
/// (`REQ-RUST-254.1 A`). `spec.target_kind` is always `kind.as_str()`.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct RustcDiscoveredTarget {
    pub spec: RustcBuildTargetSpec,
    pub kind: RustcTargetKind,
    /// Cargo `required-features` declared on the target.
    pub required_features: Vec<String>,
    /// Features enabled for the owning package (requested + `default` closure).
    pub enabled_features: Vec<String>,
    /// True for the `LibTest` target synthesized from a `Lib` target.
    pub is_lib_test: bool,
}

pub const TARGET_STATUS_INDEXED: &str = "indexed";
pub const TARGET_STATUS_SKIPPED_NOT_REQUESTED: &str = "skipped_not_requested";
pub const TARGET_STATUS_SKIPPED_REQUIRED_FEATURES: &str = "skipped_required_features";
pub const TARGET_STATUS_FAILED: &str = "failed";

/// One row of `v2_index_metadata.target_coverage_json` (`REQ-RUST-254.1 A`).
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct V2TargetCoverageEntry {
    pub package: String,
    pub kind: String,
    pub name: String,
    /// `indexed`, `skipped_not_requested`, `skipped_required_features`, or `failed`.
    pub status: String,
    pub build_config_key: String,
    pub required_features: Vec<String>,
    pub error_summary: Option<String>,
}

impl V2TargetCoverageEntry {
    /// Serialize to JSON. Emits both `build_config` (spec name) and
    /// `build_config_key` (field name) so either reader convention works.
    pub fn to_json_value(&self) -> serde_json::Value {
        serde_json::json!({
            "package": self.package,
            "kind": self.kind,
            "name": self.name,
            "status": self.status,
            "build_config": self.build_config_key,
            "build_config_key": self.build_config_key,
            "required_features": self.required_features,
            "error_summary": self.error_summary,
        })
    }

    pub fn from_json_value(value: &serde_json::Value) -> Option<Self> {
        let text = |key: &str| value.get(key).and_then(serde_json::Value::as_str);
        Some(Self {
            package: text("package")?.to_string(),
            kind: text("kind")?.to_string(),
            name: text("name")?.to_string(),
            status: text("status")?.to_string(),
            build_config_key: text("build_config_key")
                .or_else(|| text("build_config"))?
                .to_string(),
            required_features: value
                .get("required_features")
                .and_then(serde_json::Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(serde_json::Value::as_str)
                .map(String::from)
                .collect(),
            error_summary: text("error_summary").map(String::from),
        })
    }

    /// Mark this target `failed` without touching any other shard (`REQ-RUST-254.1 B`).
    pub fn mark_failed(&mut self, error_summary: impl Into<String>) {
        self.status = TARGET_STATUS_FAILED.to_string();
        self.error_summary = Some(error_summary.into());
    }
}

/// Serialize coverage entries for `v2_index_metadata.target_coverage_json`.
pub fn target_coverage_entries_to_json(entries: &[V2TargetCoverageEntry]) -> String {
    serde_json::Value::Array(
        entries
            .iter()
            .map(V2TargetCoverageEntry::to_json_value)
            .collect(),
    )
    .to_string()
}

/// Parse `target_coverage_json`; malformed rows are dropped, malformed JSON yields `[]`.
pub fn target_coverage_entries_from_json(raw: &str) -> Vec<V2TargetCoverageEntry> {
    serde_json::from_str::<serde_json::Value>(raw)
        .ok()
        .as_ref()
        .and_then(serde_json::Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(V2TargetCoverageEntry::from_json_value)
                .collect()
        })
        .unwrap_or_default()
}

/// Mark the coverage entry for `build_config_key` as `failed`; returns whether one matched.
pub fn mark_target_coverage_failed(
    entries: &mut [V2TargetCoverageEntry],
    build_config_key: &str,
    error_summary: &str,
) -> bool {
    let mut matched = false;
    for entry in entries
        .iter_mut()
        .filter(|e| e.build_config_key == build_config_key)
    {
        entry.mark_failed(error_summary);
        matched = true;
    }
    matched
}

/// Choose which discovered targets to index and report every target's coverage
/// status (`REQ-RUST-254.1 A-B`).
///
/// - `Lib`, `ProcMacro`, `Bin` are always requested.
/// - `LibTest` and `Test` are requested by `include_tests`, `all_targets_flag`,
///   or `single_package_default_tests`.
/// - `Bench` and `Example` are requested only by `all_targets_flag`.
/// - A requested target whose `required-features` are not enabled (by the
///   package's enabled feature closure or `active_features`) is reported as
///   `skipped_required_features`.
pub fn select_targets_for_index(
    all_targets: &[RustcDiscoveredTarget],
    include_tests: bool,
    all_targets_flag: bool,
    active_features: &[String],
    single_package_default_tests: bool,
) -> (Vec<RustcBuildTargetSpec>, Vec<V2TargetCoverageEntry>) {
    let tests_requested = include_tests || all_targets_flag || single_package_default_tests;
    let mut selected = Vec::new();
    let mut coverage = Vec::with_capacity(all_targets.len());
    for target in all_targets {
        let requested = match target.kind {
            RustcTargetKind::Lib | RustcTargetKind::ProcMacro | RustcTargetKind::Bin => true,
            RustcTargetKind::LibTest | RustcTargetKind::Test => tests_requested,
            RustcTargetKind::Bench | RustcTargetKind::Example => all_targets_flag,
        };
        let missing: Vec<&String> = target
            .required_features
            .iter()
            .filter(|req| !target.enabled_features.contains(req) && !active_features.contains(req))
            .collect();
        let (status, error_summary) = if !requested {
            (TARGET_STATUS_SKIPPED_NOT_REQUESTED, None)
        } else if !missing.is_empty() {
            let names: Vec<&str> = missing.iter().map(|s| s.as_str()).collect();
            (
                TARGET_STATUS_SKIPPED_REQUIRED_FEATURES,
                Some(format!("requires features: {}", names.join(", "))),
            )
        } else {
            selected.push(target.spec.clone());
            (TARGET_STATUS_INDEXED, None)
        };
        coverage.push(V2TargetCoverageEntry {
            package: target.spec.package_name.clone().unwrap_or_default(),
            kind: target.kind.as_str().to_string(),
            name: target.spec.target_name.clone().unwrap_or_default(),
            status: status.to_string(),
            build_config_key: target.spec.build_config_label.clone(),
            required_features: target.required_features.clone(),
            error_summary,
        });
    }
    (selected, coverage)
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
    compiled_sources: Arc<Mutex<HashMap<String, BTreeSet<String>>>>,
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
            compiled_sources: Arc::default(),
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

        // rustc dep-info includes zero-call modules, even if no THIR edge mentions them.
        let depfile = tempfile::NamedTempFile::new().map_err(|e| {
            V2StoreQueryError::ProducerCommandFailure {
                detail: format!("cannot create rustc dependency file: {e}"),
            }
        })?;
        let dep_flag = format!("--emit=dep-info={}", depfile.path().display());
        let thir = self.run_cargo_rustc_dump(spec, &["-Zunpretty=thir-flat", &dep_flag])?;
        let mir = self.run_cargo_rustc_dump(spec, &["-Zunpretty=mir", "-Zmir-include-spans"])?;
        if let Ok(contents) = std::fs::read_to_string(depfile.path())
            && let Ok(mut cache) = self.compiled_sources.lock()
        {
            let files = contents
                .lines()
                .filter_map(|line| line.strip_suffix(':'))
                .filter(|path| path.ends_with(".rs"))
                .map(|path| path.replace("\\ ", " ").replace('\\', "/"))
                .collect();
            cache.insert(spec.build_config_label.clone(), files);
        }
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
            // `--profile test` compiles the library as `rustc --test`, so
            // `#[cfg(test)]` unit tests are present in the THIR/MIR dumps.
            "lib-test" => {
                cmd.arg("--lib").arg("--profile").arg("test");
            }
            kind @ ("bin" | "test" | "bench" | "example") => {
                let name = spec.target_name.as_deref().ok_or_else(|| {
                    V2StoreQueryError::InvalidRequest {
                        detail: format!("target_name required for {kind} target"),
                    }
                })?;
                cmd.arg(format!("--{kind}")).arg(name);
                if matches!(kind, "test" | "bench") {
                    cmd.arg("--profile").arg("test");
                }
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

    pub(crate) fn load_workspace_metadata(&self) -> Result<serde_json::Value, V2StoreQueryError> {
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

    pub fn validate_workspace_features(
        &self,
        features: &[String],
        packages: &[String],
    ) -> Result<(), V2StoreQueryError> {
        if features.is_empty() {
            return Ok(());
        }
        let meta = self.load_workspace_metadata()?;
        let members: Vec<_> = meta["packages"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|pkg| Some((pkg["name"].as_str()?, pkg["features"].as_object()?)))
            .filter(|(name, _)| packages.is_empty() || packages.iter().any(|pkg| pkg == name))
            .collect();
        for feature in features {
            if !members.iter().any(|(name, declared)| {
                local_feature_name(name, feature).is_some_and(|f| declared.contains_key(f))
            }) {
                return Err(V2StoreQueryError::InvalidRequest {
                    detail: format!("unknown feature '{feature}' for selected workspace packages"),
                });
            }
        }
        Ok(())
    }

    /// Save the per-target closure and rustc file evidence alongside existing coverage
    /// so two shards of a package are never conflated when querying the snapshot.
    pub fn feature_coverage_json(
        &self,
        coverage: &[V2TargetCoverageEntry],
        targets: &[RustcDiscoveredTarget],
    ) -> String {
        let Ok(cache) = self.compiled_sources.lock() else {
            return target_coverage_entries_to_json(coverage);
        };
        let mut rows = Vec::new();
        for entry in coverage {
            let mut row = entry.to_json_value();
            if let Some(target) = targets
                .iter()
                .find(|t| t.spec.build_config_label == entry.build_config_key)
            {
                row["enabled_features"] = serde_json::json!(target.enabled_features);
            }
            if let Some(files) = cache
                .get(&entry.build_config_key)
                .filter(|files| !files.is_empty())
            {
                row["compiled_files"] = serde_json::json!(files);
            }
            rows.push(row);
        }
        serde_json::Value::Array(rows).to_string()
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
                let pkg_features = package_features(pkg_name, &declared_features, features);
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

    // A feature on one workspace member may enable a dependency's feature.
    // Resolve once across the selection before compiling targets one at a time.
    fn resolved_member_features(
        &self,
        features: &[String],
        packages: &[String],
    ) -> HashMap<String, BTreeSet<String>> {
        let mut cmd = Command::new("cargo");
        cmd.args([
            "tree",
            "--offline",
            "--depth",
            "0",
            "--edges",
            "normal",
            "--format",
            "{p}|{f}",
            "--manifest-path",
        ])
        .arg(self.workspace_root.join("Cargo.toml"));
        if packages.is_empty() {
            cmd.arg("--workspace");
        } else {
            for package in packages {
                cmd.arg("-p").arg(package);
            }
        }
        if !features.is_empty() {
            cmd.arg("--features").arg(features.join(","));
        }
        let Ok(output) = cmd.output() else {
            return HashMap::new();
        };
        if !output.status.success() {
            return HashMap::new();
        }
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter_map(|line| {
                let (package, list) = line.rsplit_once('|')?;
                let name = package.split_whitespace().next()?;
                Some((
                    name.to_string(),
                    list.split(',')
                        .filter(|s| !s.is_empty())
                        .map(String::from)
                        .collect(),
                ))
            })
            .collect()
    }

    /// Discover EVERY Cargo target (`Lib`, `ProcMacro`, `Bin`, `LibTest`, `Test`,
    /// `Bench`, `Example`) for the workspace root this collector was built with
    /// (`REQ-RUST-254.1 A`). Nothing is filtered by `required-features` here;
    /// `select_targets_for_index` turns that into an explicit coverage status.
    ///
    /// `package_filter` restricts discovery to the named packages (empty = all).
    /// Each `Lib` target additionally yields a synthesized `LibTest` target so
    /// inline `#[cfg(test)]` unit tests get their own `{feat}:{pkg}:lib-test` shard.
    pub fn discover_all_workspace_targets(
        &self,
        features: &[String],
        package_filter: &[String],
    ) -> Result<Vec<RustcDiscoveredTarget>, V2StoreQueryError> {
        let meta = self.load_workspace_metadata()?;
        let mut out = Vec::new();
        let resolved = if meta["packages"]
            .as_array()
            .is_some_and(|pkgs| pkgs.len() > 1)
        {
            self.resolved_member_features(features, package_filter)
        } else {
            HashMap::new()
        };
        let packages = meta
            .get("packages")
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten();
        for pkg in packages {
            let Some(pkg_name) = pkg.get("name").and_then(serde_json::Value::as_str) else {
                continue;
            };
            if !package_filter.is_empty() && !package_filter.iter().any(|p| p == pkg_name) {
                continue;
            }
            let declared_features = extract_package_feature_map(pkg);
            let mut pkg_features = package_features(pkg_name, &declared_features, features);
            if let Some(unified) = resolved.get(pkg_name) {
                let local = expand_effective_features(&declared_features, &pkg_features);
                pkg_features.extend(
                    unified
                        .difference(&local)
                        .filter(|name| declared_features.contains_key(*name))
                        .cloned(),
                );
                pkg_features.sort();
            }
            let enabled_features: Vec<String> =
                expand_effective_features(&declared_features, &pkg_features)
                    .into_iter()
                    .collect();
            let feat_prefix = if pkg_features.is_empty() {
                "default".to_string()
            } else {
                pkg_features.join("+")
            };
            let pkg_targets = pkg
                .get("targets")
                .and_then(serde_json::Value::as_array)
                .into_iter()
                .flatten();
            for target in pkg_targets {
                let kinds: Vec<&str> = target
                    .get("kind")
                    .and_then(serde_json::Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(serde_json::Value::as_str)
                    .collect();
                let kind = if kinds.contains(&"proc-macro") {
                    RustcTargetKind::ProcMacro
                } else if kinds
                    .iter()
                    .any(|k| matches!(*k, "lib" | "rlib" | "dylib" | "cdylib" | "staticlib"))
                {
                    RustcTargetKind::Lib
                } else if kinds.contains(&"bin") {
                    RustcTargetKind::Bin
                } else if kinds.contains(&"test") {
                    RustcTargetKind::Test
                } else if kinds.contains(&"bench") {
                    RustcTargetKind::Bench
                } else if kinds.contains(&"example") {
                    RustcTargetKind::Example
                } else {
                    // `custom-build` (build.rs) is not an indexable Cargo target.
                    continue;
                };
                let tname = target
                    .get("name")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let required_features: Vec<String> = target
                    .get("required-features")
                    .and_then(serde_json::Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(serde_json::Value::as_str)
                    .map(String::from)
                    .collect();
                let mut push = |kind: RustcTargetKind| {
                    let named = !matches!(
                        kind,
                        RustcTargetKind::Lib
                            | RustcTargetKind::ProcMacro
                            | RustcTargetKind::LibTest
                    );
                    let label = if named {
                        format!("{feat_prefix}:{pkg_name}:{}:{tname}", kind.as_str())
                    } else {
                        format!("{feat_prefix}:{pkg_name}:{}", kind.as_str())
                    };
                    out.push(RustcDiscoveredTarget {
                        spec: RustcBuildTargetSpec {
                            package_name: Some(pkg_name.to_string()),
                            features: pkg_features.clone(),
                            target_kind: kind.as_str().to_string(),
                            // Preserve an explicit [lib] name for call filtering, while
                            // keeping the existing package-based lib build identity.
                            target_name: (named || tname != pkg_name.replace('-', "_"))
                                .then(|| tname.clone()),
                            build_config_label: label,
                        },
                        kind,
                        required_features: required_features.clone(),
                        enabled_features: enabled_features.clone(),
                        is_lib_test: kind == RustcTargetKind::LibTest,
                    });
                };
                push(kind);
                if kind == RustcTargetKind::Lib {
                    push(RustcTargetKind::LibTest);
                }
            }
        }
        Ok(out)
    }

    /// Number of workspace member packages (`cargo metadata --no-deps`); a
    /// single-package workspace indexes test targets by default (`REQ-RUST-254.1 B`).
    pub fn workspace_package_count(&self) -> Result<usize, V2StoreQueryError> {
        let meta = self.load_workspace_metadata()?;
        Ok(meta
            .get("packages")
            .and_then(serde_json::Value::as_array)
            .map_or(0, Vec::len))
    }

    /// LSIF covers the whole workspace. Attribute each call to the nearest
    /// Cargo package and skip entry points outside the failed target set.
    pub fn group_failed_overlay_calls(
        &self,
        edges: Vec<V2SemanticEdgeRecord>,
        coverage: &[V2TargetCoverageEntry],
    ) -> Result<HashMap<String, Vec<V2SemanticEdgeRecord>>, V2StoreQueryError> {
        let meta = self.load_workspace_metadata()?;
        let root = self
            .workspace_root
            .canonicalize()
            .unwrap_or_else(|_| self.workspace_root.clone());
        let mut packages = HashMap::new();
        let mut entry_points = HashMap::new();
        for pkg in meta["packages"].as_array().into_iter().flatten() {
            let (Some(name), Some(manifest)) =
                (pkg["name"].as_str(), pkg["manifest_path"].as_str())
            else {
                continue;
            };
            if let Some(dir) = Path::new(manifest).parent() {
                packages.insert(dir, name);
            }
            for target in pkg["targets"].as_array().into_iter().flatten() {
                let (Some(path), Some(kind), Some(target_name)) = (
                    target["src_path"].as_str(),
                    target["kind"][0].as_str(),
                    target["name"].as_str(),
                ) else {
                    continue;
                };
                let failed = coverage.iter().any(|entry| {
                    entry.package == name
                        && entry.status == TARGET_STATUS_FAILED
                        && match kind {
                            "lib" | "rlib" | "dylib" | "cdylib" | "staticlib" => {
                                matches!(entry.kind.as_str(), "lib" | "lib-test")
                            }
                            "proc-macro" => entry.kind == kind,
                            _ => entry.kind == kind && entry.name == target_name,
                        }
                });
                entry_points.insert(Path::new(path), failed);
            }
        }
        let mut grouped = HashMap::<String, Vec<_>>::new();
        // LSIF includes unit tests in the library source even when Cargo's
        // lib-test target was skipped. Filter before counting or storing edges.
        let mut excluded = TestOnlySites::default();
        if !edges.is_empty()
            && !coverage.iter().any(|entry| {
                matches!(entry.kind.as_str(), "lib-test" | "test" | "bench")
                    && matches!(
                        entry.status.as_str(),
                        TARGET_STATUS_INDEXED | TARGET_STATUS_FAILED
                    )
            })
        {
            for (file, lines) in self.load_source_lines()? {
                let is_root = entry_points.contains_key(root.join(&file).as_path());
                excluded.scan(Path::new(&file), &lines.concat(), is_root);
            }
        }
        for edge in edges {
            let path = root.join(&edge.span.relative_file_path);
            if entry_points.get(path.as_path()) == Some(&false) || excluded.contains(&edge.span) {
                continue;
            }
            if let Some(pkg) = path.ancestors().find_map(|dir| packages.get(dir)) {
                grouped.entry((*pkg).to_owned()).or_default().push(edge);
            }
        }
        Ok(grouped)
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
            let (thir, mir) = self.collect_thir_and_mir(spec)?;
            rows.extend(parse_mir_panic_facts(
                &mir,
                &thir,
                &spec.build_config_label,
                &src_lines,
            )?);
            rows.extend(parse_mir_lifecycle_facts(
                &mir,
                &spec.build_config_label,
                &src_lines,
            ));
        }
        Ok(rows)
    }
}

fn local_feature_name<'a>(package: &str, requested: &'a str) -> Option<&'a str> {
    match requested.split_once('/') {
        Some((name, feature)) => (name == package).then_some(feature),
        None => Some(requested),
    }
}

pub(crate) fn package_features(
    package: &str,
    declared: &HashMap<String, Vec<String>>,
    requested: &[String],
) -> Vec<String> {
    requested
        .iter()
        .filter_map(|s| local_feature_name(package, s))
        .filter(|s| declared.contains_key(*s))
        .map(str::to_owned)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

pub(crate) fn extract_package_feature_map(pkg: &serde_json::Value) -> HashMap<String, Vec<String>> {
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

pub(crate) fn expand_effective_features(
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

#[derive(Default)]
struct TestOnlySites {
    byte_ranges: HashMap<PathBuf, Vec<std::ops::Range<usize>>>,
    lines: HashMap<PathBuf, Vec<std::ops::RangeInclusive<usize>>>,
    modules: BTreeSet<PathBuf>,
}

// A type error still leaves a parseable file. Use item spans so a test can
// share its first or last line with production callers.
struct TestItemVisitor<'a> {
    source: &'a str,
    module_dir: PathBuf,
    ranges: &'a mut Vec<std::ops::Range<usize>>,
    modules: &'a mut BTreeSet<PathBuf>,
}

fn has_test_only_attribute(source: &str, attrs: &[syn::Attribute]) -> bool {
    use syn::spanned::Spanned;
    attrs.iter().any(|attr| {
        source
            .get(attr.span().byte_range())
            .is_some_and(parseltongue_core_row_types::excludes_non_test_build)
    })
}

impl<'ast> syn::visit::Visit<'ast> for TestItemVisitor<'_> {
    fn visit_item(&mut self, item: &'ast syn::Item) {
        use syn::spanned::Spanned;
        let attrs = match item {
            syn::Item::Fn(f) => &f.attrs,
            syn::Item::Mod(m) => &m.attrs,
            syn::Item::Impl(i) => &i.attrs,
            syn::Item::Trait(t) => &t.attrs,
            syn::Item::Const(c) => &c.attrs,
            syn::Item::Static(s) => &s.attrs,
            _ => return syn::visit::visit_item(self, item),
        };
        if has_test_only_attribute(self.source, attrs) {
            let span: proc_macro2::Span = item.span();
            self.ranges.push(span.byte_range());
            if let syn::Item::Mod(module) = item {
                self.modules
                    .insert(self.module_dir.join(module.ident.to_string()));
            }
        } else if let syn::Item::Mod(module) = item {
            self.module_dir.push(module.ident.to_string());
            syn::visit::visit_item_mod(self, module);
            self.module_dir.pop();
        } else {
            syn::visit::visit_item(self, item);
        }
    }
}

impl TestOnlySites {
    fn scan(&mut self, file: &Path, source: &str, is_root: bool) {
        if !source.contains('#') || !(source.contains("test") || source.contains("bench")) {
            return;
        }
        let dir = if is_root || file.ends_with("mod.rs") {
            file.parent().unwrap_or(Path::new("")).to_owned()
        } else {
            file.with_extension("")
        };
        if let Ok(parsed) = syn::parse_file(source) {
            use syn::visit::Visit;
            if has_test_only_attribute(source, &parsed.attrs) {
                self.modules.insert(file.with_extension(""));
                return;
            }
            TestItemVisitor {
                source,
                module_dir: dir,
                ranges: self.byte_ranges.entry(file.to_owned()).or_default(),
                modules: &mut self.modules,
            }
            .visit_file(&parsed);
            return;
        }
        // Keep best-effort line evidence for syntactically incomplete edits.
        for site in parseltongue_core_row_types::scan_test_only_items(source) {
            // A leading inner cfg governs the module, including later items.
            if site.attr.starts_with("#![")
                && source.lines().take(site.line_start - 1).all(|line| {
                    let line = line.trim();
                    line.is_empty() || line.starts_with("//") || line.starts_with("#![")
                })
            {
                self.modules.insert(file.with_extension(""));
                return;
            }
            let (first, last) = parseltongue_core_row_types::cfg_item_line_range(source, &site);
            self.lines
                .entry(file.to_owned())
                .or_default()
                .push(first..=last);
            // An out-of-line module has no calls at its declaration. Both
            // foo.rs and foo/mod.rs may contain the body, including children.
            if let Some((_, name)) = site.item_preview.split_once("mod ")
                && let Some((name, _)) = name.split_once(';')
            {
                self.modules.insert(dir.join(name.trim()));
            }
        }
    }

    fn contains(&self, span: &V2SourceSpanRange) -> bool {
        let file = Path::new(&span.relative_file_path);
        let line = span.line_columns[0] as usize;
        if let Some([start, _]) = span.byte_range
            && let Some(ranges) = self.byte_ranges.get(file)
            && ranges.iter().any(|range| range.contains(&(start as usize)))
        {
            return true;
        }
        self.lines
            .get(file)
            .is_some_and(|ranges| ranges.iter().any(|range| range.contains(&line)))
            || file
                .with_extension("")
                .ancestors()
                .any(|path| self.modules.contains(path))
    }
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

// FnDef's first substitution is Self for trait methods. Keep it separate
// from the DefId so call identity and ranking still use the declared path.
fn trait_self_substitution(block: &[&str], target: &str) -> Option<String> {
    if block.get(2)?.trim() != "Binder {" || block.get(3)?.trim() != "value: [" {
        return None;
    }
    parseltongue_core_row_types::extract_trait_from_callee_target(target)?;
    let ty = block.get(4)?.trim().strip_suffix(',')?;
    (!ty.is_empty() && ty != "]").then(|| ty.to_string())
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
            let secondary_type = trait_self_substitution(block, &target);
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
                secondary_type,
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

/// Split the top-level-comma-separated argument list that follows `(` in a MIR
/// signature, returning `(local, type)` pairs such as `("_1", "&[u8]")`.
fn parse_mir_signature_arg_locals(header: &str) -> Vec<(String, String)> {
    let Some(open) = header.find("(_1: ") else {
        return Vec::new();
    };
    let args = &header[open + 1..];
    let mut pieces = Vec::new();
    let mut depth = 0i32;
    let mut piece_start = 0usize;
    let mut prev = '\0';
    for (idx, ch) in args.char_indices() {
        match ch {
            '(' | '[' | '{' | '<' => depth += 1,
            // `->` inside `fn(A) -> B` types is not a closing angle bracket.
            '>' if prev == '-' => {}
            ')' | ']' | '}' | '>' => {
                if depth == 0 {
                    pieces.push(&args[piece_start..idx]);
                    piece_start = args.len();
                    break;
                }
                depth -= 1;
            }
            ',' if depth == 0 => {
                pieces.push(&args[piece_start..idx]);
                piece_start = idx + 1;
            }
            _ => {}
        }
        prev = ch;
    }
    if piece_start < args.len() {
        pieces.push(&args[piece_start..]);
    }
    pieces
        .into_iter()
        .filter_map(|piece| {
            let (loc, ty) = piece.trim().split_once(": ")?;
            let loc = loc.trim();
            let is_local = loc
                .strip_prefix('_')
                .is_some_and(|d| !d.is_empty() && d.chars().all(|c| c.is_ascii_digit()));
            is_local.then(|| (loc.to_string(), ty.trim().to_string()))
        })
        .collect()
}

/// Parse a `let _N: T;` / `let mut _N: T;` declaration at ANY indentation
/// (top-level or nested `scope N { ... }`), tolerating `;` inside `T`.
fn parse_mir_let_local(line: &str) -> Option<(String, String)> {
    let trimmed = line.trim_start();
    let rest = trimmed
        .strip_prefix("let mut ")
        .or_else(|| trimmed.strip_prefix("let "))?;
    let decl = rest.split_once("//").map_or(rest, |(d, _)| d).trim_end();
    let decl = decl.strip_suffix(';')?;
    let (loc, ty) = decl.split_once(": ")?;
    let is_local = loc
        .strip_prefix('_')
        .is_some_and(|d| !d.is_empty() && d.chars().all(|c| c.is_ascii_digit()));
    is_local.then(|| (loc.to_string(), ty.trim().to_string()))
}

/// Resolve every typed local of one MIR body: signature arguments plus all
/// `let` declarations in any scope (`REQ-RUST-256.1 B`).
fn collect_mir_local_types(body_lines: &[&str]) -> HashMap<String, String> {
    let mut locals_map: HashMap<String, String> = HashMap::new();
    if let Some(header) = body_lines.first() {
        locals_map.extend(parse_mir_signature_arg_locals(header));
    }
    for line in body_lines.iter().skip(1) {
        if let Some((loc, ty)) = parse_mir_let_local(line) {
            locals_map.insert(loc, ty);
        }
    }
    locals_map
}

/// True only for a real trait-object coercion target (`&dyn Trait`,
/// `Box<dyn Trait + Send>`, `dyn(...)`), which is what installs a vtable.
fn is_trait_object_unsize_target(target_type: &str) -> bool {
    // A dyn inside a slice element does not supply the outer pointer metadata.
    let target_type = target_type.split('[').next().unwrap_or_default();
    ["dyn ", "dyn+", "dyn("].iter().any(|marker| {
        target_type.match_indices(marker).any(|(pos, _)| {
            target_type[..pos]
                .chars()
                .next_back()
                .is_none_or(|c| !c.is_alphanumeric() && c != '_')
        })
    })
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
            // The `fn ...(...) -> ... {` header stays as the first body line so
            // argument locals can be typed from the signature (`REQ-RUST-256.1 B`).
            let start = i;
            let mut end = start + 1;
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

// rustc places the panic call in the sysroot. begin_panic's literal operand
// follows the terminator, while panic_fmt builds its arguments before it.
fn panic_macro_invocation_span(
    preceding: &[&str],
    following: &[&str],
    src_lines: &HashMap<String, Vec<String>>,
) -> Option<V2SourceSpanRange> {
    let (file, start, _) = preceding
        .iter()
        .find_map(|line| parse_span_coords(line.split_once("// return place in scope 0 at ")?.1))?;
    let source = src_lines.get(&file)?;
    let operand = following
        .iter()
        .take_while(|line| line.trim_start().starts_with("//"))
        .chain(preceding.iter().rev())
        .find_map(|line| {
            let raw = line
                .split_once("// + span: ")
                .or_else(|| line.split_once(" at "))?
                .1;
            let (path, coords, _) = parse_span_coords(raw)?;
            (path == file && coords[0] >= start[0]).then_some(coords)
        })
        .unwrap_or(start);
    let (first, last) = (start[0] as usize, operand[0] as usize);
    let find = |line: usize| {
        let text = source.get(line.checked_sub(1)?)?;
        let prefix = text.split("//").next()?;
        let offset = prefix
            .rmatch_indices("panic!")
            .find(|(offset, _)| {
                let col = prefix[..*offset].chars().count() as u32 + 1;
                (line != last || operand == start || col <= operand[1])
                    && (line != first || col >= start[1])
            })?
            .0;
        let col = prefix[..offset].chars().count() as u32 + 1;
        Some(normalize_span(
            &file,
            [line as u32, col, line as u32, col + 6],
            src_lines,
        ))
    };
    if let Some(span) = (first..=last).rev().find_map(find) {
        return Some(span);
    }
    // No message operand (panic!()). Stop at the end of the function.
    for line in last + 1..=source.len() {
        if let Some(span) = find(line) {
            return Some(span);
        }
        if source[line - 1].trim_start().starts_with('}') {
            break;
        }
    }
    None
}

fn parse_mir_panic_facts(
    mir: &str,
    thir: &str,
    build_config: &str,
    src_lines: &HashMap<String, Vec<String>>,
) -> Result<Vec<V2SemanticEdgeRecord>, V2StoreQueryError> {
    use parseltongue_core_row_types::{is_panic_or_abort_target, mir_panic_target};
    let mut rows = Vec::new();
    let mut identities = None;
    for (owner, body) in split_mir_bodies(mir) {
        for (index, line) in body.iter().enumerate() {
            let Some(target) = mir_panic_target(line) else {
                continue;
            };
            let Some((file, coords)) = extract_mir_span_comment(line) else {
                continue;
            };
            let original = normalize_span(&file, coords, src_lines);
            // Short MIR paths may refer to user definitions. Match the THIR
            // DefId at the original compiler span, before macro relocation.
            let target = if !target.contains("::")
                || target.starts_with("Option::<")
                || target.starts_with("Result::<")
            {
                if identities.is_none() {
                    identities = Some(
                        parse_thir_calls(thir, build_config, src_lines)?
                            .into_iter()
                            .filter(|row| is_panic_or_abort_target(&row.target))
                            .map(|row| {
                                (
                                    (row.span.relative_file_path, row.span.line_columns),
                                    row.target,
                                )
                            })
                            .collect::<HashMap<_, _>>(),
                    );
                }
                let Some(name) = identities
                    .as_ref()
                    .and_then(|map| map.get(&(original.relative_file_path.clone(), coords)))
                else {
                    continue;
                };
                name.clone()
            } else {
                target.to_string()
            };
            let span = if is_workspace_source_path(&file, src_lines) {
                original
            } else if is_sysroot_macro_path(&file) && file.ends_with("/panic.rs") {
                let Some(span) =
                    panic_macro_invocation_span(&body[..index], &body[index + 1..], src_lines)
                else {
                    continue;
                };
                span
            } else {
                continue;
            };
            rows.push(V2SemanticEdgeRecord {
                build_config: BuildConfigIdentityKey(build_config.to_string()),
                relation: SemanticRelationKind::PanicAbort,
                owner: owner.clone(),
                target,
                span,
                evidence_source: EvidenceProvenanceKind::RustcMir,
                from_hir_call: None,
                syntax_context: None,
                detail_label: None,
                secondary_type: None,
                basic_block: None,
                local_slot: None,
                guard_types: Vec::new(),
            });
        }
    }
    Ok(rows)
}

pub fn parse_mir_lifecycle_facts(
    mir: &str,
    build_config: &str,
    src_lines: &HashMap<String, Vec<String>>,
) -> Vec<V2SemanticEdgeRecord> {
    let mut rows = Vec::new();
    for (owner, body_lines) in split_mir_bodies(mir) {
        let locals_map = collect_mir_local_types(&body_lines);

        let guard_calls = guard_flow::analyze(&body_lines, &locals_map);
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

                for (offset, &raw_line) in body_lines[start..end].iter().enumerate() {
                    let trimmed = raw_line.trim();
                    let span_pair = extract_mir_span_comment(trimmed);

                    if let Some(place) = guard_flow::drop_place(trimmed)
                        && (place.starts_with('_')
                            || guard_flow::projected_guard_type(place).is_some())
                        && let Some((ref file_raw, lc)) = span_pair
                    {
                        let span = normalize_span(file_raw, lc, src_lines);
                        if is_workspace_source_path(&span.relative_file_path, src_lines) {
                            let loc = place.to_string();
                            let target_type = locals_map
                                .get(&loc)
                                .cloned()
                                .or_else(|| {
                                    guard_flow::projected_guard_type(place).map(str::to_string)
                                })
                                .unwrap_or_else(|| "unresolved_local".to_string());
                            let significance = classify_drop_significance(&target_type);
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
                                detail_label: Some(significance.to_string()),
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
                                .split_once(" (PointerCoercion(Unsize")
                                .and_then(|(cast, _)| cast.rsplit_once(" as "))
                                .map_or("unknown", |(_, ty)| ty.trim())
                                .to_string();
                            rows.push(V2SemanticEdgeRecord {
                                build_config: BuildConfigIdentityKey(build_config.to_string()),
                                relation: if is_trait_object_unsize_target(&target_type) {
                                    SemanticRelationKind::VtableUnsize
                                } else {
                                    SemanticRelationKind::SliceUnsize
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
                                local_slot: None,
                                guard_types: Vec::new(),
                            });
                        }
                    }

                    if let Some(call) = guard_calls.get(&(start + offset))
                        && let Some((ref file_raw, lc)) = span_pair
                    {
                        let span = normalize_span(file_raw, lc, src_lines);
                        if is_workspace_source_path(&span.relative_file_path, src_lines) {
                            rows.push(V2SemanticEdgeRecord {
                                build_config: BuildConfigIdentityKey(build_config.to_string()),
                                relation: if call.types.is_empty() {
                                    SemanticRelationKind::NegativeGuardReleasedBeforeCall
                                } else {
                                    SemanticRelationKind::LiveGuardAtCall
                                },
                                owner: owner.clone(),
                                target: call.callee.to_string(),
                                span,
                                evidence_source: EvidenceProvenanceKind::RustcMir,
                                from_hir_call: None,
                                syntax_context: None,
                                detail_label: None,
                                secondary_type: None,
                                basic_block: Some(bb_name.clone()),
                                local_slot: None,
                                guard_types: call.types.iter().map(|ty| ty.to_string()).collect(),
                            });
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

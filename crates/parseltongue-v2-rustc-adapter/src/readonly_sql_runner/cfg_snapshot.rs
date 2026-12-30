//! REQ-RUST-269.1. A cfg answer is definite only when all relevant builds agree.
use super::{V2IndexMetadataRecord, Value, normalize_lookup_path};
use crate::rustc_thir_mir_collector::{
    RustcThirMirCollector, expand_effective_features, extract_package_feature_map, package_features,
};
use parseltongue_core_row_types::{CfgGateSite, evaluate_cfg_gate_active};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

pub(super) fn consensus(mut values: impl Iterator<Item = Option<bool>>) -> Option<bool> {
    let first = values.next()??;
    values.all(|v| v == Some(first)).then_some(first)
}

#[derive(Default)]
struct Member {
    name: String,
    declared: HashMap<String, Vec<String>>,
    builds: Vec<Build>,
}

struct Build {
    enabled: BTreeSet<String>,
    compiled: Option<BTreeSet<String>>,
    inactive: BTreeSet<String>,
}

impl Build {
    fn active(&self, path: &str) -> Option<bool> {
        if self
            .compiled
            .as_ref()
            .is_some_and(|paths| paths.contains(path))
        {
            return Some(true);
        }
        if self.inactive.contains(path) {
            return Some(false);
        }
        self.compiled.is_none().then_some(true) // legacy snapshots only recorded inactive files
    }
}

pub(super) struct CfgSnapshot {
    root: PathBuf,
    members: HashMap<PathBuf, Member>,
    pub(super) legacy: bool,
}

fn member_map(collector: &RustcThirMirCollector) -> HashMap<PathBuf, Member> {
    let Ok(meta) = collector.load_workspace_metadata() else {
        return HashMap::new();
    };
    meta["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|pkg| {
            let dir = Path::new(pkg["manifest_path"].as_str()?).parent()?;
            Some((
                dir.to_path_buf(),
                Member {
                    name: pkg["name"].as_str()?.to_string(),
                    declared: extract_package_feature_map(pkg),
                    builds: Vec::new(),
                },
            ))
        })
        .collect()
}

fn member_for_path<'a>(
    root: &Path,
    members: &'a HashMap<PathBuf, Member>,
    file: &str,
) -> Option<&'a Member> {
    let absolute = root.join(file);
    let relative = absolute.strip_prefix(root).ok()?;
    if relative
        .components()
        .any(|part| matches!(part, std::path::Component::ParentDir))
    {
        return None;
    }
    for dir in absolute.ancestors().skip(1) {
        if let Some(member) = members.get(dir) {
            return Some(member);
        }
        if dir == root || dir.join("Cargo.toml").is_file() {
            break;
        }
    }
    None
}

fn compiled_files(rows: &[Value], package: &str) -> Option<BTreeSet<String>> {
    let mut paths = BTreeSet::new();
    for target in rows
        .iter()
        .filter(|t| t["package"] == package && t["status"] == "indexed")
    {
        paths.extend(
            target["compiled_files"]
                .as_array()?
                .iter()
                .filter_map(Value::as_str)
                .map(String::from),
        );
    }
    (!paths.is_empty()).then_some(paths)
}

impl RustcThirMirCollector {
    pub fn inactive_member_files(
        &self,
        files: impl Iterator<Item = String>,
        coverage: &str,
    ) -> Vec<String> {
        let root = self.workspace_root.canonicalize().unwrap_or_default();
        let members = member_map(self);
        let rows: Vec<Value> = serde_json::from_str(coverage).unwrap_or_default();
        let by_package: HashMap<_, _> = members
            .values()
            .filter_map(|member| Some((&member.name, compiled_files(&rows, &member.name)?)))
            .collect();
        files
            .filter(|path| {
                member_for_path(&root, &members, path)
                    .and_then(|m| by_package.get(&m.name))
                    .is_some_and(|compiled| !compiled.contains(path))
            })
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }
}

impl CfgSnapshot {
    pub(super) fn load(root: &Path, metadata: &[V2IndexMetadataRecord]) -> Self {
        let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        let mut members = member_map(&RustcThirMirCollector::new(&root, root.join("target")));
        let legacy = members.is_empty();
        if legacy {
            members.insert(root.clone(), Member::default());
        }
        for row in metadata {
            let coverage: Vec<Value> =
                serde_json::from_str(&row.target_coverage_json).unwrap_or_default();
            let mut requested: Vec<String> =
                serde_json::from_str(&row.effective_features_json).unwrap_or_default();
            requested.extend(
                row.features_csv
                    .split(',')
                    .filter(|s| !s.is_empty())
                    .map(String::from),
            );
            if legacy {
                let mut features = requested.into_iter().collect();
                super::expand_cargo_transitive_features(&root, &mut features);
                requested = features.into_iter().collect();
            }
            let inactive: BTreeSet<String> =
                serde_json::from_str(&row.inactive_code_files_json).unwrap_or_default();
            for member in members.values_mut() {
                if !legacy
                    && !row.indexed_packages_csv.is_empty()
                    && !row
                        .indexed_packages_csv
                        .split(',')
                        .any(|name| name == member.name)
                {
                    continue;
                }
                let targets: Vec<_> = coverage
                    .iter()
                    .filter(|t| t["package"] == member.name)
                    .collect();
                let indexed = targets.iter().find(|t| t["status"] == "indexed");
                if !targets.is_empty() && indexed.is_none() {
                    continue;
                }
                let enabled = indexed
                    .and_then(|t| serde_json::from_value(t["enabled_features"].clone()).ok())
                    .unwrap_or_else(|| {
                        if legacy {
                            return requested.iter().cloned().collect();
                        }
                        let selected = package_features(&member.name, &member.declared, &requested);
                        expand_effective_features(&member.declared, &selected)
                    });
                member.builds.push(Build {
                    enabled,
                    compiled: compiled_files(&coverage, &member.name),
                    inactive: inactive.clone(),
                });
            }
        }
        Self {
            root,
            members,
            legacy,
        }
    }

    fn member(&self, path: &str) -> Option<&Member> {
        member_for_path(&self.root, &self.members, &normalize_lookup_path(path))
    }

    pub(super) fn matches(&self, path: &str, package: Option<&str>) -> bool {
        self.member(path)
            .is_some_and(|m| !m.builds.is_empty() && package.is_none_or(|p| p == m.name))
    }

    pub(super) fn declared(&self, package: Option<&str>, feature: &str) -> bool {
        self.members
            .values()
            .any(|m| package.is_none_or(|p| p == m.name) && m.declared.contains_key(feature))
    }

    pub(super) fn feature(
        &self,
        path: Option<&str>,
        package: Option<&str>,
        feature: &str,
    ) -> Option<bool> {
        consensus(
            self.members
                .values()
                .filter(|m| {
                    package.is_none_or(|p| p == m.name)
                        && path.is_none_or(|file| {
                            self.member(file).is_some_and(|owner| owner.name == m.name)
                        })
                        && (self.legacy || m.declared.contains_key(feature))
                })
                .flat_map(|m| m.builds.iter())
                .map(|b| Some(b.enabled.contains(feature))),
        )
    }

    pub(super) fn file_active(&self, path: &str) -> Option<bool> {
        let path = normalize_lookup_path(path);
        if !self.root.join(&path).is_file() {
            return None;
        }
        consensus(self.member(&path)?.builds.iter().map(|b| b.active(&path)))
    }

    fn gate(&self, path: &str, site: &CfgGateSite, parents: &[&CfgGateSite]) -> Option<bool> {
        let member = self.member(path)?;
        consensus(member.builds.iter().map(|build| {
            let mut active = build.active(path);
            if active == Some(false) {
                return active;
            }
            for gate in parents.iter().copied().chain(std::iter::once(site)) {
                match evaluate_cfg_gate_active(gate, &build.enabled) {
                    Some(false) => return Some(false),
                    None => active = None,
                    Some(true) => {}
                }
            }
            active
        }))
    }

    pub(super) fn module_hint(&self, path: &str) -> Option<String> {
        let file = Path::new(path);
        let (dir, stem) = if file.file_name()? == "mod.rs" {
            (
                file.parent()?.parent()?,
                file.parent()?.file_name()?.to_str()?,
            )
        } else {
            (file.parent()?, file.file_stem()?.to_str()?)
        };
        let member = self.member(path)?;
        let build = member.builds.first()?;
        let parents = [
            dir.join("lib.rs"),
            dir.join("main.rs"),
            dir.join("mod.rs"),
            dir.with_extension("rs"),
        ];
        for parent in parents {
            let Ok(source) = std::fs::read_to_string(self.root.join(&parent)) else {
                continue;
            };
            for site in parseltongue_core_row_types::scan_source_for_all_cfgs(&source) {
                if !site.item_preview.ends_with(&format!("mod {stem};"))
                    || self.file_active(parent.to_str()?) != Some(true)
                    || evaluate_cfg_gate_active(&site, &build.enabled) != Some(false)
                {
                    continue;
                }
                for f in &site.positive_features {
                    if !member.declared.contains_key(f) || build.enabled.contains(f) {
                        continue;
                    }
                    let mut requested: Vec<_> = build.enabled.iter().cloned().collect();
                    requested.push(f.clone());
                    let enabled = expand_effective_features(&member.declared, &requested);
                    if evaluate_cfg_gate_active(&site, &enabled) == Some(true) {
                        let feature = if self.members.len() > 1 {
                            format!("{}/{f}", member.name)
                        } else {
                            f.clone()
                        };
                        return Some(format!(
                            "{}:{} gates {path}. Run parseltongue index_workspace_code_graph --features {feature}",
                            parent.display(),
                            site.line_start
                        ));
                    }
                }
            }
        }
        None
    }

    pub(super) fn gates(
        &self,
        path: &str,
        diagnostics: &[serde_json::Map<String, Value>],
        feature: Option<&str>,
    ) -> Vec<Value> {
        use super::{is_inactive_code_row, paths_refer_to_same_file, row_i64, row_str};
        use parseltongue_core_row_types::{cfg_item_line_range, scan_source_for_all_cfgs};
        use serde_json::json;
        if !self.matches(path, None) {
            return Vec::new();
        }
        let Ok(source) = std::fs::read_to_string(self.root.join(path)) else {
            return Vec::new();
        };
        let sites = scan_source_for_all_cfgs(&source);
        let ranges: Vec<_> = sites
            .iter()
            .map(|site| cfg_item_line_range(&source, site))
            .collect();
        let file_active = self.file_active(path);
        let mut result = Vec::new();
        for (index, site) in sites.iter().enumerate() {
            let positive =
                feature.is_some_and(|f| site.positive_features.iter().any(|name| f == name));
            if feature
                .is_some_and(|f| !positive && !site.negated_features.iter().any(|name| name == f))
            {
                continue;
            }
            let parents: Vec<_> = sites
                .iter()
                .enumerate()
                .filter(|(other, parent)| {
                    *other != index
                        && (ranges[*other].0 == ranges[index].0
                            || (parent.line_start < site.line_start
                                && (parent.attr.starts_with("#![")
                                    || ranges[*other].1 >= site.line_start)))
                })
                .map(|(_, parent)| parent)
                .collect();
            let mut active = self.gate(path, site, &parents);
            let mut enclosing = None;
            if file_active == Some(false) {
                enclosing = Some("file".to_string());
            } else if let Some(row) = diagnostics.iter().find(|row| {
                // A feature diagnostic can describe another build and must never
                // replace the full predicate. Retain enclosing test/target spans.
                is_inactive_code_row(row)
                    && paths_refer_to_same_file(row_str(row, "file_path"), path)
                    && !row_str(row, "message").contains("feature")
                    && (row_i64(row, "line_start")..=row_i64(row, "line_end"))
                        .contains(&(site.line_start as i64))
            }) {
                enclosing = Some(format!(
                    "{}-{}",
                    row_i64(row, "line_start"),
                    row_i64(row, "line_end")
                ));
                active = Some(false);
            }
            let mut gate = json!({
                "file_path": path,
                "line_start": site.line_start,
                "attr": site.attr,
                "item_preview": site.item_preview,
                "active_in_snapshot": active,
            });
            if feature.is_some() {
                gate["polarity"] = json!(if positive {
                    "requires_enabled"
                } else {
                    "disabled_when_enabled"
                });
            } else {
                gate["gate_kind"] = json!(site.gate_kind);
                gate["positive_features"] = json!(site.positive_features);
                gate["negated_features"] = json!(site.negated_features);
            }
            if let Some(label) = enclosing {
                gate["inactive_enclosing_region"] = json!(label);
            }
            result.push(gate);
        }
        result
    }
}

use duckdb::{Connection, params};
use parseltongue_core_row_types::{
    BuildConfigIdentityKey, EvidenceProvenanceKind, SemanticRelationKind, SnapshotFreshnessState,
    V2BuildCoverageRecord, V2DefaultMethodsStatus, V2ImplKind, V2IndexMetadataRecord,
    V2RaDiagnosticRecord, V2RaDiagnosticSeverity, V2RaReferenceRecord, V2RaSymbolRecord,
    V2SemanticEdgeRecord, V2SourceSpanRange, V2TraitImplRecord, WorkspaceFileStamp,
    extract_features_csv_from_build_config,
};
use parseltongue_table_store_traits::{
    V2AdjacencyQueryPort, V2AdjacencyWritePort, V2StoreQueryError,
};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::path::Path;

#[derive(Clone, Debug, Default)]
pub struct V2IndexedAdjacencyStore {
    shards: BTreeMap<(String, String), Vec<V2SemanticEdgeRecord>>,
    metadata_by_features: BTreeMap<String, V2IndexMetadataRecord>,
    ra_symbols: Vec<V2RaSymbolRecord>,
    ra_references: Vec<V2RaReferenceRecord>,
    ra_diagnostics: Vec<V2RaDiagnosticRecord>,
    trait_impls: Vec<V2TraitImplRecord>,
    edges: Vec<V2SemanticEdgeRecord>,
    outgoing_by_owner: HashMap<String, Vec<usize>>,
    incoming_by_target: HashMap<String, Vec<usize>>,
    by_relation: HashMap<SemanticRelationKind, Vec<usize>>,
    entities: BTreeSet<String>,
}

impl V2IndexedAdjacencyStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn upsert_index_metadata_record(&mut self, record: V2IndexMetadataRecord) {
        self.metadata_by_features
            .insert(record.features_csv.clone(), record);
    }

    /// REQ-RUST-272.1. Overlays describe one attempt only. Keep compiler
    /// shards for the requested targets until each replacement succeeds.
    pub fn prepare_target_snapshot_update(
        &mut self,
        features_csv: &str,
        coverage: &[crate::V2TargetCoverageEntry],
        include_tests: bool,
        live_stamp: Option<&WorkspaceFileStamp>,
    ) {
        let mut keep: BTreeSet<String> = coverage
            .iter()
            .filter(|entry| entry.status == crate::TARGET_STATUS_INDEXED)
            .map(|entry| entry.build_config_key.clone())
            .collect();
        // Other feature sets can coexist. Narrow their target coverage too,
        // since queries read the union of the retained shards.
        let excluded: BTreeSet<_> = coverage
            .iter()
            .filter(|entry| entry.status == crate::TARGET_STATUS_SKIPPED_NOT_REQUESTED)
            .map(|entry| entry.kind.as_str())
            .collect();
        let mut stale = BTreeSet::new();
        for meta in self
            .metadata_by_features
            .values_mut()
            .filter(|meta| meta.features_csv != features_csv)
        {
            let outdated = live_stamp != Some(&meta.file_stamp);
            if outdated {
                meta.freshness = SnapshotFreshnessState::Stale;
            }
            let mut entries = crate::target_coverage_entries_from_json(&meta.target_coverage_json);
            for entry in &mut entries {
                if excluded.contains(entry.kind.as_str()) {
                    entry.status = crate::TARGET_STATUS_SKIPPED_NOT_REQUESTED.into();
                    entry.error_summary = None;
                } else if matches!(
                    entry.status.as_str(),
                    crate::TARGET_STATUS_INDEXED | crate::TARGET_STATUS_FAILED
                ) {
                    keep.insert(entry.build_config_key.clone());
                    if outdated {
                        stale.insert(entry.build_config_key.clone());
                    }
                }
            }
            meta.include_tests &= include_tests;
            meta.target_coverage_json = crate::target_coverage_entries_to_json(&entries);
        }
        self.shards.retain(|(cfg, _), edges| {
            if stale.contains(cfg) {
                for edge in edges {
                    edge.evidence_source = EvidenceProvenanceKind::PriorBuildSnapshot;
                }
            }
            keep.contains(cfg)
        });
        self.ra_symbols.clear();
        self.ra_references.clear();
        self.ra_diagnostics.clear();
        self.rebuild_indexes();
    }

    pub fn mark_index_metadata_stale(&mut self, features_csv: &str) {
        if let Some(meta) = self.metadata_by_features.get_mut(features_csv) {
            meta.freshness = SnapshotFreshnessState::Stale;
        }
    }

    pub fn index_metadata_records(&self) -> Vec<V2IndexMetadataRecord> {
        self.metadata_by_features.values().cloned().collect()
    }

    pub fn set_ra_semantic_enrichment(
        &mut self,
        symbols: Vec<V2RaSymbolRecord>,
        references: Vec<V2RaReferenceRecord>,
    ) {
        self.ra_symbols = symbols;
        self.ra_references = references;
    }

    pub fn ra_symbol_records(&self) -> &[V2RaSymbolRecord] {
        &self.ra_symbols
    }

    pub fn ra_reference_records(&self) -> &[V2RaReferenceRecord] {
        &self.ra_references
    }

    pub fn set_ra_diagnostics(&mut self, diagnostics: Vec<V2RaDiagnosticRecord>) {
        self.ra_diagnostics = diagnostics;
    }

    pub fn ra_diagnostic_records(&self) -> &[V2RaDiagnosticRecord] {
        &self.ra_diagnostics
    }

    pub fn append_diagnostic_records(&mut self, extra: Vec<V2RaDiagnosticRecord>) {
        self.ra_diagnostics.extend(extra);
    }

    pub fn set_trait_impls(&mut self, impls: Vec<V2TraitImplRecord>) {
        self.trait_impls = impls;
    }

    pub fn trait_impl_records(&self) -> &[V2TraitImplRecord] {
        &self.trait_impls
    }

    pub fn all_edges(&self) -> &[V2SemanticEdgeRecord] {
        &self.edges
    }

    /// Drop carried-over feature shards from older file stamps (returns dropped feature labels).
    pub fn drop_stale_feature_shards(
        &mut self,
        current_stamp: &WorkspaceFileStamp,
        current_features_csv: &str,
    ) -> Vec<String> {
        let normalize = |raw: &str| -> String {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed == "default" {
                String::new()
            } else {
                let mut parts: Vec<&str> = trimmed
                    .split([',', '+'])
                    .map(str::trim)
                    .filter(|s| !s.is_empty() && *s != "default")
                    .collect();
                parts.sort_unstable();
                parts.dedup();
                parts.join(",")
            }
        };
        let current_norm = normalize(current_features_csv);
        let mut stale_keys: Vec<String> = Vec::new();
        let mut stale_norms: BTreeSet<String> = BTreeSet::new();
        for (feat_key, meta) in &self.metadata_by_features {
            let feat_norm = normalize(feat_key);
            if feat_norm != current_norm && &meta.file_stamp != current_stamp {
                stale_keys.push(feat_key.clone());
                stale_norms.insert(feat_norm);
            }
        }
        if stale_keys.is_empty() {
            return Vec::new();
        }
        for key in &stale_keys {
            self.metadata_by_features.remove(key);
        }
        self.shards.retain(|(cfg, _crate_name), _| {
            let shard_norm = extract_features_csv_from_build_config(cfg);
            !stale_norms.contains(&shard_norm)
        });
        self.rebuild_indexes();
        stale_keys.sort();
        stale_keys
    }

    fn rebuild_indexes(&mut self) {
        self.edges.clear();
        self.outgoing_by_owner.clear();
        self.incoming_by_target.clear();
        self.by_relation.clear();
        self.entities.clear();

        for shard_edges in self.shards.values() {
            for edge in shard_edges {
                let idx = self.edges.len();
                self.outgoing_by_owner
                    .entry(edge.owner.clone())
                    .or_default()
                    .push(idx);
                self.incoming_by_target
                    .entry(edge.target.clone())
                    .or_default()
                    .push(idx);
                self.by_relation.entry(edge.relation).or_default().push(idx);
                self.entities.insert(edge.owner.clone());
                self.entities.insert(edge.target.clone());
                self.edges.push(edge.clone());
            }
        }
    }

    pub fn load_indexed_dataset_snapshot(path: &Path) -> Result<Self, V2StoreQueryError> {
        let conn = Connection::open(path).map_err(|e| V2StoreQueryError::IoFailure {
            detail: format!("failed opening DuckDB v2 snapshot {}: {e}", path.display()),
        })?;
        let mut stmt = conn
            .prepare(
                "SELECT crate_name, build_config, relation, owner, target, file_path,
                        line_start, col_start, line_end, col_end,
                        byte_start, byte_end, evidence_source,
                        from_hir_call, syntax_context, detail_label,
                        secondary_type, basic_block, local_slot, guard_types_json
                 FROM v2_edges",
            )
            .map_err(|e| V2StoreQueryError::IoFailure {
                detail: format!("failed preparing v2_edges read: {e}"),
            })?;

        let rows = stmt
            .query_map([], |row| {
                let crate_name: String = row.get(0)?;
                let build_config: String = row.get(1)?;
                let relation_str: String = row.get(2)?;
                let owner: String = row.get(3)?;
                let target: String = row.get(4)?;
                let file_path: String = row.get(5)?;
                let l0: i64 = row.get(6)?;
                let l1: i64 = row.get(7)?;
                let l2: i64 = row.get(8)?;
                let l3: i64 = row.get(9)?;
                let b0: Option<i64> = row.get(10)?;
                let b1: Option<i64> = row.get(11)?;
                let evidence_str: String = row.get(12)?;
                let from_hir_call: Option<bool> = row.get(13)?;
                let syntax_context: Option<i64> = row.get(14)?;
                let detail_label: Option<String> = row.get(15)?;
                let secondary_type: Option<String> = row.get(16)?;
                let basic_block: Option<String> = row.get(17)?;
                let local_slot: Option<String> = row.get(18)?;
                let guard_types_json: String = row.get(19)?;
                Ok((
                    crate_name,
                    build_config,
                    relation_str,
                    owner,
                    target,
                    file_path,
                    [l0 as u32, l1 as u32, l2 as u32, l3 as u32],
                    b0.zip(b1).map(|(s, e)| [s as u64, e as u64]),
                    evidence_str,
                    from_hir_call,
                    syntax_context.map(|v| v as u32),
                    detail_label,
                    secondary_type,
                    basic_block,
                    local_slot,
                    guard_types_json,
                ))
            })
            .map_err(|e| V2StoreQueryError::IoFailure {
                detail: format!("failed querying v2_edges: {e}"),
            })?;

        let mut store = Self::new();
        for row_res in rows {
            let (
                crate_name,
                build_config,
                relation_str,
                owner,
                target,
                file_path,
                line_columns,
                byte_range,
                evidence_str,
                from_hir_call,
                syntax_context,
                detail_label,
                secondary_type,
                basic_block,
                local_slot,
                guard_types_json,
            ) = row_res.map_err(|e| V2StoreQueryError::ParseFailure {
                detail: format!("failed decoding v2_edges row: {e}"),
            })?;

            let relation = parse_relation_kind(&relation_str)?;
            let evidence_source = parse_evidence_kind(&evidence_str)?;
            let guard_types: Vec<String> =
                serde_json::from_str(&guard_types_json).map_err(|e| {
                    V2StoreQueryError::ParseFailure {
                        detail: format!("invalid guard_types_json: {e}"),
                    }
                })?;

            store
                .shards
                .entry((build_config.clone(), crate_name))
                .or_default()
                .push(V2SemanticEdgeRecord {
                    build_config: BuildConfigIdentityKey(build_config),
                    relation,
                    owner,
                    target,
                    span: V2SourceSpanRange {
                        relative_file_path: file_path,
                        line_columns,
                        byte_range,
                    },
                    evidence_source,
                    from_hir_call,
                    syntax_context,
                    detail_label,
                    secondary_type,
                    basic_block,
                    local_slot,
                    guard_types,
                });
        }
        if let Ok(mut meta_stmt) = conn.prepare(
            "SELECT features_csv, file_count, max_mtime_ns, total_bytes, rustc_version,
                    git_rev, index_attempt_id, indexed_at_epoch_ms, cbm_indexed, freshness,
                    available_features_json, indexed_packages_csv, cbm_project_name,
                    ra_lsif_status, ra_diagnostics_status, manifest_mtime_ns,
                    inactive_code_files_json, target_coverage_json, effective_features_json,
                    include_tests
             FROM v2_index_metadata",
        ) && let Ok(meta_rows) = meta_stmt.query_map([], |row| {
            let features_csv: String = row.get(0)?;
            let file_count: i64 = row.get(1)?;
            let max_mtime_str: String = row.get(2)?;
            let total_bytes: i64 = row.get(3)?;
            let rustc_version: String = row.get(4)?;
            let git_rev: Option<String> = row.get(5)?;
            let index_attempt_id: String = row.get(6)?;
            let indexed_at_epoch_ms: i64 = row.get(7)?;
            let cbm_indexed: bool = row.get(8)?;
            let freshness_str: String = row.get(9)?;
            let available_features_json: String = row.get(10)?;
            let indexed_packages_csv: String = row.get(11)?;
            let cbm_project_name: Option<String> = row.get(12)?;
            let ra_lsif_status: String = row.get(13)?;
            let ra_diagnostics_status: String = row.get(14)?;
            let manifest_mtime_str: String = row.get(15)?;
            let inactive_code_files_json: String = row.get(16)?;
            let target_coverage_json: String = row.get(17)?;
            let effective_features_json: String = row.get(18)?;
            let include_tests: bool = row.get(19)?;
            Ok(V2IndexMetadataRecord {
                features_csv,
                file_stamp: WorkspaceFileStamp {
                    file_count: file_count.max(0) as u64,
                    max_mtime_ns: max_mtime_str.parse::<u128>().unwrap_or(0),
                    total_bytes: total_bytes.max(0) as u64,
                },
                rustc_version,
                git_rev,
                index_attempt_id,
                indexed_at_epoch_ms: indexed_at_epoch_ms.max(0) as u64,
                cbm_indexed,
                freshness: SnapshotFreshnessState::parse_freshness_label(&freshness_str),
                available_features_json,
                indexed_packages_csv,
                cbm_project_name,
                ra_lsif_status,
                ra_diagnostics_status,
                manifest_mtime_ns: manifest_mtime_str.parse::<u128>().unwrap_or(0),
                inactive_code_files_json,
                target_coverage_json,
                effective_features_json,
                include_tests,
            })
        }) {
            for meta in meta_rows.flatten() {
                store.upsert_index_metadata_record(meta);
            }
        } else if let Ok(mut meta_stmt) = conn.prepare(
            "SELECT features_csv, file_count, max_mtime_ns, total_bytes, rustc_version,
                    git_rev, index_attempt_id, indexed_at_epoch_ms, cbm_indexed, freshness,
                    available_features_json, indexed_packages_csv, cbm_project_name,
                    ra_lsif_status, ra_diagnostics_status, manifest_mtime_ns,
                    inactive_code_files_json
             FROM v2_index_metadata",
        ) && let Ok(meta_rows) = meta_stmt.query_map([], |row| {
            let features_csv: String = row.get(0)?;
            let file_count: i64 = row.get(1)?;
            let max_mtime_str: String = row.get(2)?;
            let total_bytes: i64 = row.get(3)?;
            let rustc_version: String = row.get(4)?;
            let git_rev: Option<String> = row.get(5)?;
            let index_attempt_id: String = row.get(6)?;
            let indexed_at_epoch_ms: i64 = row.get(7)?;
            let cbm_indexed: bool = row.get(8)?;
            let freshness_str: String = row.get(9)?;
            let available_features_json: String = row.get(10)?;
            let indexed_packages_csv: String = row.get(11)?;
            let cbm_project_name: Option<String> = row.get(12)?;
            let ra_lsif_status: String = row.get(13)?;
            let ra_diagnostics_status: String = row.get(14)?;
            let manifest_mtime_str: String = row.get(15)?;
            let inactive_code_files_json: String = row.get(16)?;
            Ok(V2IndexMetadataRecord {
                features_csv,
                file_stamp: WorkspaceFileStamp {
                    file_count: file_count.max(0) as u64,
                    max_mtime_ns: max_mtime_str.parse::<u128>().unwrap_or(0),
                    total_bytes: total_bytes.max(0) as u64,
                },
                rustc_version,
                git_rev,
                index_attempt_id,
                indexed_at_epoch_ms: indexed_at_epoch_ms.max(0) as u64,
                cbm_indexed,
                freshness: SnapshotFreshnessState::parse_freshness_label(&freshness_str),
                available_features_json,
                indexed_packages_csv,
                cbm_project_name,
                ra_lsif_status,
                ra_diagnostics_status,
                manifest_mtime_ns: manifest_mtime_str.parse::<u128>().unwrap_or(0),
                inactive_code_files_json,
                target_coverage_json: "[]".to_string(),
                effective_features_json: "[]".to_string(),
                include_tests: false,
            })
        }) {
            for meta in meta_rows.flatten() {
                store.upsert_index_metadata_record(meta);
            }
        }
        if let Ok(mut sym_stmt) = conn.prepare(
            "SELECT symbol_id, symbol_short, module_path, symbol_kind, signature,
                    def_file, def_line, ref_count, evidence_source, origin
             FROM v2_ra_symbols",
        ) && let Ok(sym_rows) = sym_stmt.query_map([], |row| {
            let def_line: Option<i64> = row.get(6)?;
            let ref_count: i64 = row.get(7)?;
            Ok(V2RaSymbolRecord {
                symbol_id: row.get(0)?,
                symbol_short: row.get(1)?,
                module_path: row.get(2)?,
                symbol_kind: row.get(3)?,
                signature: row.get(4)?,
                def_file: row.get(5)?,
                def_line: def_line.map(|v| v.max(0) as u32),
                ref_count: ref_count.max(0) as u32,
                evidence_source: row.get(8)?,
                origin: row.get(9)?,
            })
        }) {
            store.ra_symbols = sym_rows.flatten().collect();
        } else if let Ok(mut sym_stmt) = conn.prepare(
            "SELECT symbol_id, symbol_short, module_path, symbol_kind, signature,
                    def_file, def_line, ref_count, evidence_source
             FROM v2_ra_symbols",
        ) && let Ok(sym_rows) = sym_stmt.query_map([], |row| {
            let def_file: Option<String> = row.get(5)?;
            let def_line: Option<i64> = row.get(6)?;
            let ref_count: i64 = row.get(7)?;
            let origin = if def_file.is_some() {
                "workspace".to_string()
            } else {
                "dependency".to_string()
            };
            Ok(V2RaSymbolRecord {
                symbol_id: row.get(0)?,
                symbol_short: row.get(1)?,
                module_path: row.get(2)?,
                symbol_kind: row.get(3)?,
                signature: row.get(4)?,
                def_file,
                def_line: def_line.map(|v| v.max(0) as u32),
                ref_count: ref_count.max(0) as u32,
                evidence_source: row.get(8)?,
                origin,
            })
        }) {
            store.ra_symbols = sym_rows.flatten().collect();
        }
        if let Ok(mut ref_stmt) = conn.prepare(
            "SELECT symbol_id, symbol_short, symbol_kind, ref_kind, file_path,
                    line_start, col_start, evidence_source
             FROM v2_ra_references",
        ) && let Ok(ref_rows) = ref_stmt.query_map([], |row| {
            let line_start: i64 = row.get(5)?;
            let col_start: i64 = row.get(6)?;
            Ok(V2RaReferenceRecord {
                symbol_id: row.get(0)?,
                symbol_short: row.get(1)?,
                symbol_kind: row.get(2)?,
                ref_kind: row.get(3)?,
                file_path: row.get(4)?,
                line_start: line_start.max(0) as u32,
                col_start: col_start.max(0) as u32,
                evidence_source: row.get(7)?,
            })
        }) {
            store.ra_references = ref_rows.flatten().collect();
        }
        if let Ok(mut diag_stmt) = conn.prepare(
            "SELECT crate_name, file_path, line_start, line_end, col_start,
                    severity, code, code_source, severity_rank, message, evidence_source
             FROM v2_diagnostics",
        ) && let Ok(diag_rows) = diag_stmt.query_map([], |row| {
            let line_start: i64 = row.get(2)?;
            let line_end: i64 = row.get(3)?;
            let col_start: i64 = row.get(4)?;
            let sev_str: String = row.get(5)?;
            let severity_rank: i64 = row.get(8)?;
            Ok(V2RaDiagnosticRecord {
                crate_name: row.get(0)?,
                file_path: row.get(1)?,
                line_start: line_start.max(0) as u32,
                line_end: line_end.max(0) as u32,
                col_start: col_start.max(0) as u32,
                severity: V2RaDiagnosticSeverity::parse_label(&sev_str),
                code: row.get(6)?,
                code_source: row.get(7)?,
                severity_rank: severity_rank.clamp(0, 255) as u8,
                message: row.get(9)?,
                evidence_source: row.get(10)?,
            })
        }) {
            store.ra_diagnostics = diag_rows.flatten().collect();
        } else if let Ok(mut diag_stmt) = conn.prepare(
            "SELECT crate_name, file_path, line_start, line_end, col_start,
                    severity, code, message, evidence_source
             FROM v2_diagnostics",
        ) && let Ok(diag_rows) = diag_stmt.query_map([], |row| {
            let line_start: i64 = row.get(2)?;
            let line_end: i64 = row.get(3)?;
            let col_start: i64 = row.get(4)?;
            let sev_str: String = row.get(5)?;
            let severity = V2RaDiagnosticSeverity::parse_label(&sev_str);
            let raw_code: String = row.get(6)?;
            let (code, code_source) =
                parseltongue_core_row_types::parse_ra_diagnostic_code(&raw_code);
            Ok(V2RaDiagnosticRecord {
                crate_name: row.get(0)?,
                file_path: row.get(1)?,
                line_start: line_start.max(0) as u32,
                line_end: line_end.max(0) as u32,
                col_start: col_start.max(0) as u32,
                severity,
                code,
                code_source,
                severity_rank: severity.severity_rank(),
                message: row.get(7)?,
                evidence_source: row.get(8)?,
            })
        }) {
            store.ra_diagnostics = diag_rows.flatten().collect();
        }
        if let Ok(mut ti_stmt) = conn.prepare(
            "SELECT trait_name, impl_type, impl_kind, impl_header, file_path,
                    line_start, line_end, overridden_methods_json,
                    inherited_default_methods_json, default_methods_status, evidence_source,
                    impl_def_path, impl_generics, where_clause, is_blanket
             FROM v2_trait_impls",
        ) && let Ok(ti_rows) = ti_stmt.query_map([], |row| {
            let impl_kind_str: String = row.get(2)?;
            let line_start: i64 = row.get(5)?;
            let line_end: i64 = row.get(6)?;
            let ov_json: String = row.get(7)?;
            let inh_json: String = row.get(8)?;
            let status_str: String = row.get(9)?;
            Ok(V2TraitImplRecord {
                trait_name: row.get(0)?,
                impl_type: row.get(1)?,
                impl_kind: V2ImplKind::parse_label(&impl_kind_str),
                impl_header: row.get(3)?,
                file_path: row.get(4)?,
                line_start: line_start.max(0) as u32,
                line_end: line_end.max(0) as u32,
                overridden_methods: serde_json::from_str(&ov_json).unwrap_or_default(),
                inherited_default_methods: serde_json::from_str(&inh_json).unwrap_or_default(),
                default_methods_status: V2DefaultMethodsStatus::parse_label(&status_str),
                evidence_source: row.get(10)?,
                impl_def_path: row.get(11)?,
                impl_generics: row.get(12)?,
                where_clause: row.get(13)?,
                is_blanket: row.get(14)?,
            })
        }) {
            store.trait_impls = ti_rows.flatten().collect();
        } else if let Ok(mut ti_stmt) = conn.prepare(
            "SELECT trait_name, impl_type, impl_kind, impl_header, file_path,
                    line_start, line_end, overridden_methods_json,
                    inherited_default_methods_json, default_methods_status, evidence_source
             FROM v2_trait_impls",
        ) && let Ok(ti_rows) = ti_stmt.query_map([], |row| {
            let impl_kind_str: String = row.get(2)?;
            let line_start: i64 = row.get(5)?;
            let line_end: i64 = row.get(6)?;
            let ov_json: String = row.get(7)?;
            let inh_json: String = row.get(8)?;
            let status_str: String = row.get(9)?;
            Ok(V2TraitImplRecord {
                trait_name: row.get(0)?,
                impl_type: row.get(1)?,
                impl_kind: V2ImplKind::parse_label(&impl_kind_str),
                impl_header: row.get(3)?,
                file_path: row.get(4)?,
                line_start: line_start.max(0) as u32,
                line_end: line_end.max(0) as u32,
                overridden_methods: serde_json::from_str(&ov_json).unwrap_or_default(),
                inherited_default_methods: serde_json::from_str(&inh_json).unwrap_or_default(),
                default_methods_status: V2DefaultMethodsStatus::parse_label(&status_str),
                evidence_source: row.get(10)?,
                impl_def_path: None,
                impl_generics: String::new(),
                where_clause: String::new(),
                is_blanket: false,
            })
        }) {
            store.trait_impls = ti_rows.flatten().collect();
        }
        store.rebuild_indexes();
        Ok(store)
    }
}

fn parse_relation_kind(raw: &str) -> Result<SemanticRelationKind, V2StoreQueryError> {
    match raw {
        "direct_fn_def" => Ok(SemanticRelationKind::DirectFnDefCall),
        "indirect_fn_ptr" => Ok(SemanticRelationKind::IndirectFnPtrCall),
        "other_callable" => Ok(SemanticRelationKind::OtherCallableCall),
        "implicit_try" => Ok(SemanticRelationKind::ImplicitTry),
        "implicit_drop" => Ok(SemanticRelationKind::ImplicitDrop),
        "unwind_cleanup" => Ok(SemanticRelationKind::UnwindCleanup),
        "live_guard_at_call" => Ok(SemanticRelationKind::LiveGuardAtCall),
        "negative_guard_released_before_call" => {
            Ok(SemanticRelationKind::NegativeGuardReleasedBeforeCall)
        }
        "vtable_unsize" => Ok(SemanticRelationKind::VtableUnsize),
        "slice_unsize" => Ok(SemanticRelationKind::SliceUnsize),
        "panic_abort" => Ok(SemanticRelationKind::PanicAbort),
        other => Err(V2StoreQueryError::ParseFailure {
            detail: format!("unknown SemanticRelationKind: {other}"),
        }),
    }
}

fn parse_evidence_kind(raw: &str) -> Result<EvidenceProvenanceKind, V2StoreQueryError> {
    match raw {
        "rustc_thir" => Ok(EvidenceProvenanceKind::RustcThir),
        "rustc_mir" => Ok(EvidenceProvenanceKind::RustcMir),
        "ra-hir" => Ok(EvidenceProvenanceKind::RustAnalyzerHir),
        "prior-build" => Ok(EvidenceProvenanceKind::PriorBuildSnapshot),
        "unavailable" => Ok(EvidenceProvenanceKind::Unavailable),
        other => Err(V2StoreQueryError::ParseFailure {
            detail: format!("unknown EvidenceProvenanceKind: {other}"),
        }),
    }
}

impl V2AdjacencyWritePort for V2IndexedAdjacencyStore {
    fn replace_build_config_edges(
        &mut self,
        build_config: &BuildConfigIdentityKey,
        crate_name: &str,
        edges: Vec<V2SemanticEdgeRecord>,
    ) -> Result<usize, V2StoreQueryError> {
        let count = edges.len();
        self.shards
            .insert((build_config.0.clone(), crate_name.to_string()), edges);
        self.rebuild_indexes();
        Ok(count)
    }

    fn mark_shard_as_prior_build(
        &mut self,
        build_config: &BuildConfigIdentityKey,
        crate_name: &str,
    ) -> bool {
        let key = (build_config.0.clone(), crate_name.to_string());
        let Some(shard) = self.shards.get_mut(&key) else {
            return false;
        };
        if shard.is_empty() {
            return false;
        }
        for edge in shard.iter_mut() {
            edge.evidence_source = EvidenceProvenanceKind::PriorBuildSnapshot;
        }
        self.rebuild_indexes();
        true
    }

    fn persist_indexed_dataset_snapshot(
        &self,
        output_path: &Path,
    ) -> Result<(), V2StoreQueryError> {
        let tmp_path = output_path.with_extension(format!("duckdb.tmp-{}", std::process::id()));
        if tmp_path.exists() {
            let _ = std::fs::remove_file(&tmp_path);
        }
        let conn = Connection::open(&tmp_path).map_err(|e| V2StoreQueryError::IoFailure {
            detail: format!(
                "failed creating temp DuckDB v2 snapshot {}: {e}",
                tmp_path.display()
            ),
        })?;
        conn.execute_batch(
            "CREATE TABLE v2_edges (
                crate_name VARCHAR NOT NULL,
                build_config VARCHAR NOT NULL,
                features_csv VARCHAR NOT NULL,
                relation VARCHAR NOT NULL,
                owner VARCHAR NOT NULL,
                owner_short VARCHAR NOT NULL,
                target VARCHAR NOT NULL,
                target_short VARCHAR NOT NULL,
                file_path VARCHAR NOT NULL,
                line_start BIGINT NOT NULL,
                col_start BIGINT NOT NULL,
                line_end BIGINT NOT NULL,
                col_end BIGINT NOT NULL,
                byte_start BIGINT,
                byte_end BIGINT,
                evidence_source VARCHAR NOT NULL,
                from_hir_call BOOLEAN,
                syntax_context BIGINT,
                detail_label VARCHAR,
                secondary_type VARCHAR,
                basic_block VARCHAR,
                local_slot VARCHAR,
                guard_types_json VARCHAR NOT NULL
            );
            CREATE TABLE v2_index_metadata (
                features_csv VARCHAR NOT NULL,
                file_count BIGINT NOT NULL,
                max_mtime_ns VARCHAR NOT NULL,
                total_bytes BIGINT NOT NULL,
                rustc_version VARCHAR NOT NULL,
                git_rev VARCHAR,
                index_attempt_id VARCHAR NOT NULL,
                indexed_at_epoch_ms BIGINT NOT NULL,
                cbm_indexed BOOLEAN NOT NULL,
                freshness VARCHAR NOT NULL,
                available_features_json VARCHAR NOT NULL,
                indexed_packages_csv VARCHAR NOT NULL,
                cbm_project_name VARCHAR,
                ra_lsif_status VARCHAR NOT NULL,
                ra_diagnostics_status VARCHAR NOT NULL,
                manifest_mtime_ns VARCHAR NOT NULL,
                inactive_code_files_json VARCHAR NOT NULL,
                target_coverage_json VARCHAR NOT NULL,
                effective_features_json VARCHAR NOT NULL,
                include_tests BOOLEAN NOT NULL
            );
            CREATE TABLE v2_ra_symbols (
                symbol_id VARCHAR NOT NULL,
                symbol_short VARCHAR NOT NULL,
                module_path VARCHAR NOT NULL,
                symbol_kind VARCHAR NOT NULL,
                signature VARCHAR NOT NULL,
                def_file VARCHAR,
                def_line BIGINT,
                ref_count BIGINT NOT NULL,
                evidence_source VARCHAR NOT NULL,
                origin VARCHAR NOT NULL
            );
            CREATE TABLE v2_ra_references (
                symbol_id VARCHAR NOT NULL,
                symbol_short VARCHAR NOT NULL,
                symbol_kind VARCHAR NOT NULL,
                ref_kind VARCHAR NOT NULL,
                file_path VARCHAR NOT NULL,
                line_start BIGINT NOT NULL,
                col_start BIGINT NOT NULL,
                evidence_source VARCHAR NOT NULL
            );
            CREATE TABLE v2_diagnostics (
                crate_name VARCHAR NOT NULL,
                file_path VARCHAR NOT NULL,
                line_start BIGINT NOT NULL,
                line_end BIGINT NOT NULL,
                col_start BIGINT NOT NULL,
                severity VARCHAR NOT NULL,
                code VARCHAR NOT NULL,
                code_source VARCHAR NOT NULL,
                severity_rank BIGINT NOT NULL,
                message VARCHAR NOT NULL,
                evidence_source VARCHAR NOT NULL
            );
            CREATE TABLE v2_trait_impls (
                trait_name VARCHAR NOT NULL,
                impl_type VARCHAR NOT NULL,
                impl_kind VARCHAR NOT NULL,
                impl_header VARCHAR NOT NULL,
                file_path VARCHAR NOT NULL,
                line_start BIGINT NOT NULL,
                line_end BIGINT NOT NULL,
                overridden_methods_json VARCHAR NOT NULL,
                inherited_default_methods_json VARCHAR NOT NULL,
                default_methods_status VARCHAR NOT NULL,
                evidence_source VARCHAR NOT NULL,
                impl_def_path VARCHAR,
                impl_generics VARCHAR NOT NULL,
                where_clause VARCHAR NOT NULL,
                is_blanket BOOLEAN NOT NULL
            );
            CREATE VIEW v2_call_edges AS
                SELECT * FROM v2_edges
                WHERE relation IN ('direct_fn_def', 'indirect_fn_ptr', 'other_callable');
            CREATE VIEW v2_mir_control_flow AS
                SELECT * FROM v2_edges
                WHERE relation NOT IN ('direct_fn_def', 'indirect_fn_ptr', 'other_callable');
            CREATE VIEW v2_mir_hazard_groups AS
                SELECT relation, file_path, line_start, target_short, detail_label,
                       COUNT(*) AS occurrence_count,
                       COUNT(DISTINCT owner) AS owner_count
                FROM v2_mir_control_flow
                GROUP BY relation, file_path, line_start, target_short, detail_label;",
        )
        .map_err(|e| V2StoreQueryError::IoFailure {
            detail: format!("failed initializing v2 DuckDB schema: {e}"),
        })?;

        let mut sorted_edges: Vec<(&str, &V2SemanticEdgeRecord)> = self
            .shards
            .iter()
            .flat_map(|((_cfg, crate_name), shard_edges)| {
                shard_edges.iter().map(move |e| (crate_name.as_str(), e))
            })
            .collect();
        sorted_edges.sort_by(|(_, a), (_, b)| {
            a.span
                .relative_file_path
                .cmp(&b.span.relative_file_path)
                .then_with(|| a.span.line_columns[0].cmp(&b.span.line_columns[0]))
                .then_with(|| a.span.line_columns[1].cmp(&b.span.line_columns[1]))
        });

        let mut appender = conn
            .appender("v2_edges")
            .map_err(|e| V2StoreQueryError::IoFailure {
                detail: format!("failed opening DuckDB appender: {e}"),
            })?;
        for (crate_name, edge) in sorted_edges {
            let guard_json = serde_json::to_string(&edge.guard_types).map_err(|e| {
                V2StoreQueryError::ParseFailure {
                    detail: format!("failed encoding guard_types: {e}"),
                }
            })?;
            let owner_short = crate::readonly_sql_runner::extract_short_symbol_name(&edge.owner);
            let target_short = crate::readonly_sql_runner::extract_short_symbol_name(&edge.target);
            let features_csv = extract_features_csv_from_build_config(edge.build_config.as_str());
            let byte_start = edge.span.byte_range.map(|r| r[0] as i64);
            let byte_end = edge.span.byte_range.map(|r| r[1] as i64);
            let syntax_ctx = edge.syntax_context.map(i64::from);
            appender
                .append_row(params![
                    crate_name,
                    edge.build_config.as_str(),
                    features_csv,
                    edge.relation.as_str(),
                    edge.owner,
                    owner_short,
                    edge.target,
                    target_short,
                    edge.span.relative_file_path,
                    i64::from(edge.span.line_columns[0]),
                    i64::from(edge.span.line_columns[1]),
                    i64::from(edge.span.line_columns[2]),
                    i64::from(edge.span.line_columns[3]),
                    byte_start,
                    byte_end,
                    edge.evidence_source.as_str(),
                    edge.from_hir_call,
                    syntax_ctx,
                    edge.detail_label,
                    edge.secondary_type,
                    edge.basic_block,
                    edge.local_slot,
                    guard_json,
                ])
                .map_err(|e| V2StoreQueryError::IoFailure {
                    detail: format!("failed appending v2_edges row: {e}"),
                })?;
        }
        appender.flush().map_err(|e| V2StoreQueryError::IoFailure {
            detail: format!("failed flushing v2_edges appender: {e}"),
        })?;
        drop(appender);

        for meta in self.metadata_by_features.values() {
            conn.execute(
                "INSERT INTO v2_index_metadata VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    meta.features_csv,
                    meta.file_stamp.file_count as i64,
                    meta.file_stamp.max_mtime_ns.to_string(),
                    meta.file_stamp.total_bytes as i64,
                    meta.rustc_version,
                    meta.git_rev,
                    meta.index_attempt_id,
                    meta.indexed_at_epoch_ms as i64,
                    meta.cbm_indexed,
                    meta.freshness.as_str(),
                    meta.available_features_json,
                    meta.indexed_packages_csv,
                    meta.cbm_project_name,
                    meta.ra_lsif_status,
                    meta.ra_diagnostics_status,
                    meta.manifest_mtime_ns.to_string(),
                    meta.inactive_code_files_json,
                    meta.target_coverage_json,
                    meta.effective_features_json,
                    meta.include_tests,
                ],
            )
            .map_err(|e| V2StoreQueryError::IoFailure {
                detail: format!("failed inserting v2_index_metadata: {e}"),
            })?;
        }

        if !self.ra_symbols.is_empty() {
            let mut appender =
                conn.appender("v2_ra_symbols")
                    .map_err(|e| V2StoreQueryError::IoFailure {
                        detail: format!("failed opening v2_ra_symbols appender: {e}"),
                    })?;
            for sym in &self.ra_symbols {
                appender
                    .append_row(params![
                        sym.symbol_id,
                        sym.symbol_short,
                        sym.module_path,
                        sym.symbol_kind,
                        sym.signature,
                        sym.def_file,
                        sym.def_line.map(i64::from),
                        i64::from(sym.ref_count),
                        sym.evidence_source,
                        sym.origin,
                    ])
                    .map_err(|e| V2StoreQueryError::IoFailure {
                        detail: format!("failed appending v2_ra_symbols row: {e}"),
                    })?;
            }
        }

        if !self.ra_references.is_empty() {
            let mut appender =
                conn.appender("v2_ra_references")
                    .map_err(|e| V2StoreQueryError::IoFailure {
                        detail: format!("failed opening v2_ra_references appender: {e}"),
                    })?;
            for r in &self.ra_references {
                appender
                    .append_row(params![
                        r.symbol_id,
                        r.symbol_short,
                        r.symbol_kind,
                        r.ref_kind,
                        r.file_path,
                        i64::from(r.line_start),
                        i64::from(r.col_start),
                        r.evidence_source,
                    ])
                    .map_err(|e| V2StoreQueryError::IoFailure {
                        detail: format!("failed appending v2_ra_references row: {e}"),
                    })?;
            }
        }

        if !self.ra_diagnostics.is_empty() {
            let mut appender =
                conn.appender("v2_diagnostics")
                    .map_err(|e| V2StoreQueryError::IoFailure {
                        detail: format!("failed opening v2_diagnostics appender: {e}"),
                    })?;
            for d in &self.ra_diagnostics {
                appender
                    .append_row(params![
                        d.crate_name,
                        d.file_path,
                        i64::from(d.line_start),
                        i64::from(d.line_end),
                        i64::from(d.col_start),
                        d.severity.as_str(),
                        d.code,
                        d.code_source,
                        i64::from(d.severity_rank),
                        d.message,
                        d.evidence_source,
                    ])
                    .map_err(|e| V2StoreQueryError::IoFailure {
                        detail: format!("failed appending v2_diagnostics row: {e}"),
                    })?;
            }
        }

        if !self.trait_impls.is_empty() {
            let mut appender =
                conn.appender("v2_trait_impls")
                    .map_err(|e| V2StoreQueryError::IoFailure {
                        detail: format!("failed opening v2_trait_impls appender: {e}"),
                    })?;
            for ti in &self.trait_impls {
                let ov_json = serde_json::to_string(&ti.overridden_methods)
                    .unwrap_or_else(|_| "[]".to_string());
                let inh_json = serde_json::to_string(&ti.inherited_default_methods)
                    .unwrap_or_else(|_| "[]".to_string());
                appender
                    .append_row(params![
                        ti.trait_name,
                        ti.impl_type,
                        ti.impl_kind.as_str(),
                        ti.impl_header,
                        ti.file_path,
                        i64::from(ti.line_start),
                        i64::from(ti.line_end),
                        ov_json,
                        inh_json,
                        ti.default_methods_status.as_str(),
                        ti.evidence_source,
                        ti.impl_def_path,
                        ti.impl_generics,
                        ti.where_clause,
                        ti.is_blanket,
                    ])
                    .map_err(|e| V2StoreQueryError::IoFailure {
                        detail: format!("failed appending v2_trait_impls row: {e}"),
                    })?;
            }
        }

        conn.execute_batch(
            "CREATE INDEX idx_v2_edges_owner_rel ON v2_edges (owner, relation);
             CREATE INDEX idx_v2_edges_target_rel ON v2_edges (target, relation);
             CREATE INDEX idx_v2_edges_owner_short ON v2_edges (owner_short);
             CREATE INDEX idx_v2_edges_target_short ON v2_edges (target_short);",
        )
        .map_err(|e| V2StoreQueryError::IoFailure {
            detail: format!("failed creating DuckDB adjacency indexes: {e}"),
        })?;
        drop(conn);
        std::fs::rename(&tmp_path, output_path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp_path);
            V2StoreQueryError::IoFailure {
                detail: format!(
                    "failed atomically replacing snapshot {} with {}: {e}",
                    output_path.display(),
                    tmp_path.display()
                ),
            }
        })?;
        Ok(())
    }
}

impl V2AdjacencyQueryPort for V2IndexedAdjacencyStore {
    fn search_entities_by_query(
        &self,
        query: &str,
        limit: usize,
    ) -> Result<Vec<String>, V2StoreQueryError> {
        let needle = query.trim().to_ascii_lowercase();
        if needle.is_empty() || limit == 0 {
            return Err(V2StoreQueryError::InvalidRequest {
                detail: "search query must be non-empty and limit >= 1".to_string(),
            });
        }
        let matches = self
            .entities
            .iter()
            .filter(|e| e.to_ascii_lowercase().contains(&needle))
            .take(limit)
            .cloned()
            .collect();
        Ok(matches)
    }

    fn query_outgoing_semantic_edges(
        &self,
        owner: &str,
        relation_filter: Option<SemanticRelationKind>,
    ) -> Result<Vec<V2SemanticEdgeRecord>, V2StoreQueryError> {
        let Some(indices) = self.outgoing_by_owner.get(owner) else {
            return Ok(Vec::new());
        };
        let out = indices
            .iter()
            .filter_map(|&idx| self.edges.get(idx))
            .filter(|edge| relation_filter.is_none_or(|rel| edge.relation == rel))
            .cloned()
            .collect();
        Ok(out)
    }

    fn query_incoming_semantic_edges(
        &self,
        target: &str,
        relation_filter: Option<SemanticRelationKind>,
        max_hops: usize,
    ) -> Result<Vec<V2SemanticEdgeRecord>, V2StoreQueryError> {
        if max_hops == 0 {
            return Err(V2StoreQueryError::InvalidRequest {
                detail: "max_hops must be >= 1".to_string(),
            });
        }
        let mut results = Vec::new();
        let mut seen_edges = BTreeSet::new();
        let mut visited_nodes = BTreeSet::new();
        let mut frontier = VecDeque::new();
        frontier.push_back((target.to_string(), 0usize));
        visited_nodes.insert(target.to_string());

        while let Some((node, depth)) = frontier.pop_front() {
            if depth >= max_hops {
                continue;
            }
            if let Some(indices) = self.incoming_by_target.get(&node) {
                for &idx in indices {
                    if let Some(edge) = self.edges.get(idx) {
                        if relation_filter.is_some_and(|rel| edge.relation != rel) {
                            continue;
                        }
                        if seen_edges.insert(idx) {
                            results.push(edge.clone());
                        }
                        if visited_nodes.insert(edge.owner.clone()) {
                            frontier.push_back((edge.owner.clone(), depth + 1));
                        }
                    }
                }
            }
        }
        Ok(results)
    }

    fn query_edges_by_relation(
        &self,
        relation: SemanticRelationKind,
    ) -> Result<Vec<V2SemanticEdgeRecord>, V2StoreQueryError> {
        let Some(indices) = self.by_relation.get(&relation) else {
            return Ok(Vec::new());
        };
        let out = indices
            .iter()
            .filter_map(|&idx| self.edges.get(idx))
            .cloned()
            .collect();
        Ok(out)
    }

    fn query_build_coverage_summary(
        &self,
    ) -> Result<Vec<V2BuildCoverageRecord>, V2StoreQueryError> {
        let summary = self
            .shards
            .iter()
            .map(|((build_config, crate_name), edges)| {
                let evidence_source = edges
                    .first()
                    .map_or(EvidenceProvenanceKind::Unavailable, |e| e.evidence_source);
                V2BuildCoverageRecord {
                    build_config: BuildConfigIdentityKey(build_config.clone()),
                    crate_name: crate_name.clone(),
                    edge_count: edges.len(),
                    evidence_source,
                }
            })
            .collect();
        Ok(summary)
    }

    fn total_edge_count(&self) -> usize {
        self.edges.len()
    }
}

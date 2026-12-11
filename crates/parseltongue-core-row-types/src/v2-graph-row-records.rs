//! Parallel v2 compiler-grounded graph records (L1, zero external dependencies).

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct BuildConfigIdentityKey(pub String);

impl BuildConfigIdentityKey {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum EvidenceProvenanceKind {
    RustcThir,
    RustcMir,
    RustAnalyzerHir,
    PriorBuildSnapshot,
    Unavailable,
}

impl EvidenceProvenanceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::RustcThir => "rustc_thir",
            Self::RustcMir => "rustc_mir",
            Self::RustAnalyzerHir => "ra-hir",
            Self::PriorBuildSnapshot => "prior-build",
            Self::Unavailable => "unavailable",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum SemanticRelationKind {
    DirectFnDefCall,
    IndirectFnPtrCall,
    OtherCallableCall,
    ImplicitTry,
    ImplicitDrop,
    UnwindCleanup,
    LiveGuardAtCall,
    NegativeGuardReleasedBeforeCall,
    VtableUnsize,
}

impl SemanticRelationKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::DirectFnDefCall => "direct_fn_def",
            Self::IndirectFnPtrCall => "indirect_fn_ptr",
            Self::OtherCallableCall => "other_callable",
            Self::ImplicitTry => "implicit_try",
            Self::ImplicitDrop => "implicit_drop",
            Self::UnwindCleanup => "unwind_cleanup",
            Self::LiveGuardAtCall => "live_guard_at_call",
            Self::NegativeGuardReleasedBeforeCall => "negative_guard_released_before_call",
            Self::VtableUnsize => "vtable_unsize",
        }
    }
}

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct V2SourceSpanRange {
    pub relative_file_path: String,
    pub line_columns: [u32; 4],
    pub byte_range: Option<[u64; 2]>,
}

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct V2SemanticEdgeRecord {
    pub build_config: BuildConfigIdentityKey,
    pub relation: SemanticRelationKind,
    pub owner: String,
    pub target: String,
    pub span: V2SourceSpanRange,
    pub evidence_source: EvidenceProvenanceKind,
    pub from_hir_call: Option<bool>,
    pub syntax_context: Option<u32>,
    pub detail_label: Option<String>,
    pub secondary_type: Option<String>,
    pub basic_block: Option<String>,
    pub local_slot: Option<String>,
    pub guard_types: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct V2BuildCoverageRecord {
    pub build_config: BuildConfigIdentityKey,
    pub crate_name: String,
    pub edge_count: usize,
    pub evidence_source: EvidenceProvenanceKind,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct V2BrokenOverlayCaseRecord {
    pub case_id: String,
    pub fault_kind: String,
    pub target_file: String,
    pub rustc_exit_code: i32,
    pub rustc_error_codes: Vec<String>,
    pub ra_diagnostic_count: usize,
    pub expected_broken_file_evidence: EvidenceProvenanceKind,
    pub expected_untouched_module_evidence: EvidenceProvenanceKind,
    pub expected_l2_status_in_broken_file: String,
    pub untouched_modules_must_retain_rustc_facts: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct V2RaCrosscheckSummary {
    pub rust_analyzer_version: String,
    pub lsif_vertex_count: usize,
    pub lsif_edge_count: usize,
    pub lsif_document_count: usize,
    pub otel_inactive_regions: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct V2RaOverlayExtractionResult {
    pub edges: Vec<V2SemanticEdgeRecord>,
    pub diagnostic_count: usize,
    pub sample_diagnostics: Vec<String>,
    pub rust_analyzer_version: String,
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum SnapshotFreshnessState {
    Current,
    Stale,
    Unavailable,
}

impl SnapshotFreshnessState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Current => "current",
            Self::Stale => "stale",
            Self::Unavailable => "unavailable",
        }
    }

    pub fn parse_freshness_label(raw: &str) -> Self {
        match raw {
            "current" => Self::Current,
            "stale" => Self::Stale,
            _ => Self::Unavailable,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum LookupMatchQuality {
    ExactSymbolSpan,
    ExactSymbol,
    FileOnly,
    NotFound,
}

impl LookupMatchQuality {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ExactSymbolSpan => "exact_symbol_span",
            Self::ExactSymbol => "exact_symbol",
            Self::FileOnly => "file_only",
            Self::NotFound => "not_found",
        }
    }
}

#[derive(Clone, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct WorkspaceFileStamp {
    pub file_count: u64,
    pub max_mtime_ns: u128,
    pub total_bytes: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct V2IndexMetadataRecord {
    pub features_csv: String,
    pub file_stamp: WorkspaceFileStamp,
    pub rustc_version: String,
    pub git_rev: Option<String>,
    pub index_attempt_id: String,
    pub indexed_at_epoch_ms: u64,
    pub cbm_indexed: bool,
    pub freshness: SnapshotFreshnessState,
    pub available_features_json: String,
    pub indexed_packages_csv: String,
    pub cbm_project_name: Option<String>,
    pub ra_lsif_status: String,
    pub ra_diagnostics_status: String,
    pub manifest_mtime_ns: u128,
    pub inactive_code_files_json: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum V2ImplKind {
    Trait,
    Inherent,
    MacroExpanded,
}

impl V2ImplKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Trait => "trait",
            Self::Inherent => "inherent",
            Self::MacroExpanded => "macro_expanded",
        }
    }

    pub fn parse_label(raw: &str) -> Self {
        match raw.trim() {
            "inherent" => Self::Inherent,
            "macro_expanded" => Self::MacroExpanded,
            _ => Self::Trait,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct V2TraitImplRecord {
    pub trait_name: String,
    pub impl_type: String,
    pub impl_kind: V2ImplKind,
    pub impl_header: String,
    pub file_path: String,
    pub line_start: u32,
    pub line_end: u32,
    pub overridden_methods: Vec<String>,
    pub inherited_default_methods: Vec<String>,
    pub default_methods_status: V2DefaultMethodsStatus,
    pub evidence_source: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum V2CooldownEvaluationResult {
    RunIndex,
    SkipCooldown {
        age_secs: u64,
        next_reindex_in_secs: u64,
        modified_files: Vec<String>,
    },
}

/// Extract normalized comma-separated features from a build_config label.
pub fn extract_features_csv_from_build_config(build_config: &str) -> String {
    let trimmed = build_config
        .strip_prefix("ra-overlay:")
        .unwrap_or(build_config);
    let prefix = trimmed.split(':').next().unwrap_or("");
    let prefix = prefix.strip_prefix("features=").unwrap_or(prefix);
    if prefix.is_empty() || prefix == "default" {
        return String::new();
    }
    let mut parts: Vec<&str> = prefix
        .split(['+', ','])
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "default")
        .collect();
    parts.sort_unstable();
    parts.dedup();
    parts.join(",")
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct V2SymbolLookupRequest {
    pub symbol: String,
    pub file_filter: Option<String>,
    pub line_hint: Option<u32>,
    pub limit: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct V2RaSymbolRecord {
    pub symbol_id: String,
    pub symbol_short: String,
    pub module_path: String,
    pub symbol_kind: String,
    pub signature: String,
    pub def_file: Option<String>,
    pub def_line: Option<u32>,
    pub ref_count: u32,
    pub evidence_source: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct V2RaReferenceRecord {
    pub symbol_id: String,
    pub symbol_short: String,
    pub symbol_kind: String,
    pub ref_kind: String,
    pub file_path: String,
    pub line_start: u32,
    pub col_start: u32,
    pub evidence_source: String,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct V2RaSemanticEnrichment {
    pub symbols: Vec<V2RaSymbolRecord>,
    pub references: Vec<V2RaReferenceRecord>,
    pub rust_analyzer_version: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum V2RaDiagnosticSeverity {
    Error,
    Warning,
    WeakWarning,
    Hint,
}

impl V2RaDiagnosticSeverity {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::WeakWarning => "weak_warning",
            Self::Hint => "hint",
        }
    }

    pub fn parse_label(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "error" => Self::Error,
            "warning" => Self::Warning,
            "weakwarning" | "weak_warning" => Self::WeakWarning,
            _ => Self::Hint,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct V2RaDiagnosticRecord {
    pub crate_name: String,
    pub file_path: String,
    pub line_start: u32,
    pub line_end: u32,
    pub col_start: u32,
    pub severity: V2RaDiagnosticSeverity,
    pub code: String,
    pub message: String,
    pub evidence_source: String,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct V2RaDiagnosticsExtraction {
    pub diagnostics: Vec<V2RaDiagnosticRecord>,
    pub timed_out: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum V2TraitRefKind {
    ImplBlock,
    TraitBound,
    UseImport,
    OtherRef,
}

impl V2TraitRefKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::ImplBlock => "impl_block",
            Self::TraitBound => "trait_bound",
            Self::UseImport => "use_import",
            Self::OtherRef => "other_ref",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum V2DefaultMethodsStatus {
    Enumerated,
    ExternalTraitDefaultsNotEnumerated,
    TraitDefinitionNotFound,
    NotApplicable,
}

impl V2DefaultMethodsStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Enumerated => "enumerated",
            Self::ExternalTraitDefaultsNotEnumerated => "external_trait_defaults_not_enumerated",
            Self::TraitDefinitionNotFound => "trait_definition_not_found",
            Self::NotApplicable => "not_applicable",
        }
    }

    pub fn parse_label(raw: &str) -> Self {
        match raw.trim() {
            "enumerated" => Self::Enumerated,
            "external_trait_defaults_not_enumerated" => Self::ExternalTraitDefaultsNotEnumerated,
            "not_applicable" => Self::NotApplicable,
            _ => Self::TraitDefinitionNotFound,
        }
    }
}

/// Canonical `v2_diagnostics.evidence_source` label for `rust-analyzer` diagnostics (`REQ-RUST-245.1`).
pub const EVIDENCE_SOURCE_RUST_ANALYZER: &str = "rust_analyzer";

/// Canonical `v2_diagnostics.evidence_source` label for `rustc` diagnostics (`REQ-RUST-245.1`).
pub const EVIDENCE_SOURCE_RUSTC: &str = "rustc";

/// Compiler THIR impl item header extracted from `-Zunpretty=thir-flat` (`REQ-RUST-244.1`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct V2ThirImplItem {
    pub owner: String,
    pub file_path: String,
    pub line_start: u32,
    pub line_end: u32,
}

/// Self-teaching guidance payload embedded in CLI JSON responses (`REQ-RUST-240.1`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CliGuidancePayload {
    pub sop_reminder: String,
    pub example_queries: Vec<String>,
}

/// Default routine re-index cooldown in seconds (`REQ-RUST-247.1`).
pub const DEFAULT_INDEX_COOLDOWN_SECS: u64 = 300;

/// Per-repository persistent indexing configuration stored at `.parseltongue/config.json` (`REQ-RUST-247.1`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct V2WorkspaceIndexConfig {
    pub cooldown_secs: u64,
}

impl Default for V2WorkspaceIndexConfig {
    fn default() -> Self {
        Self {
            cooldown_secs: DEFAULT_INDEX_COOLDOWN_SECS,
        }
    }
}

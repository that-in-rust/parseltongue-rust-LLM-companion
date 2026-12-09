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

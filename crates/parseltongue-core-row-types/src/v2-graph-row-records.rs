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
    SliceUnsize,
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
            Self::SliceUnsize => "slice_unsize",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum RustcTargetKind {
    Lib,
    ProcMacro,
    Bin,
    LibTest,
    Test,
    Bench,
    Example,
}

impl RustcTargetKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lib => "lib",
            Self::ProcMacro => "proc-macro",
            Self::Bin => "bin",
            Self::LibTest => "lib-test",
            Self::Test => "test",
            Self::Bench => "bench",
            Self::Example => "example",
        }
    }

    pub fn is_test_or_bench(self) -> bool {
        matches!(self, Self::LibTest | Self::Test | Self::Bench)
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
    pub target_coverage_json: String,
    pub effective_features_json: String,
    pub include_tests: bool,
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
    pub impl_def_path: Option<String>,
    pub impl_generics: String,
    pub where_clause: String,
    pub is_blanket: bool,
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
    pub origin: String,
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
    Unknown,
}

impl V2RaDiagnosticSeverity {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::WeakWarning => "weak_warning",
            Self::Hint => "hint",
            Self::Unknown => "unknown",
        }
    }

    pub fn severity_rank(self) -> u8 {
        match self {
            Self::Error => 0,
            Self::Warning => 1,
            Self::WeakWarning => 2,
            Self::Hint => 3,
            Self::Unknown => 4,
        }
    }

    pub fn parse_label(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "error" => Self::Error,
            "warning" => Self::Warning,
            "weakwarning" | "weak_warning" => Self::WeakWarning,
            "hint" | "information" | "info" => Self::Hint,
            _ => Self::Unknown,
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
    pub code_source: String,
    pub severity_rank: u8,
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

/// Parse a raw rust-analyzer diagnostic code such as `RaLint("inactive_code", WeakWarning)`
/// into `(normalized_code, code_source)` (`REQ-RUST-257.1 A`).
pub fn parse_ra_diagnostic_code(raw: &str) -> (String, String) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (String::new(), "ra_native".to_string());
    }
    let source = if trimmed.starts_with("RaLint(") {
        "ra_lint"
    } else if trimmed.starts_with("RustcHardError(") {
        "rustc_error"
    } else if trimmed.starts_with("RustcLint(") {
        "rustc_lint"
    } else if trimmed.starts_with("Clippy(") {
        "clippy"
    } else if trimmed.starts_with("SyntaxError") {
        "syntax_error"
    } else if trimmed.starts_with('E')
        && trimmed.len() == 5
        && trimmed[1..].bytes().all(|b| b.is_ascii_digit())
    {
        return (trimmed.to_string(), "rustc_error".to_string());
    } else {
        "ra_native"
    };
    if let Some(first_quote) = trimmed.find('"')
        && let Some(rest) = trimmed.get(first_quote + 1..)
        && let Some(second_quote) = rest.find('"')
    {
        let inner = &rest[..second_quote];
        let code = if source == "clippy" && !inner.starts_with("clippy::") {
            format!("clippy::{inner}")
        } else {
            inner.to_string()
        };
        return (code, source.to_string());
    }
    let variant = trimmed
        .split('(')
        .next()
        .unwrap_or(trimmed)
        .trim()
        .to_ascii_lowercase();
    (variant, source.to_string())
}

/// Return true if a MIR type string represents a lock or borrow guard (`REQ-RUST-256.1 B`).
pub fn is_guard_type_name(ty: &str) -> bool {
    let t = ty.trim();
    if t.is_empty() {
        return false;
    }
    const GUARD_TOKENS: &[&str] = &[
        "MutexGuard",
        "RwLockReadGuard",
        "RwLockWriteGuard",
        "MappedMutexGuard",
        "MappedRwLockReadGuard",
        "MappedRwLockWriteGuard",
        "OwnedMutexGuard",
        "OwnedRwLockReadGuard",
        "OwnedRwLockWriteGuard",
        "ReentrantMutexGuard",
        "Ref<",
        "RefMut<",
        "SemaphorePermit",
        "OwnedSemaphorePermit",
    ];
    if GUARD_TOKENS.iter().any(|tok| t.contains(tok)) {
        return true;
    }
    t.split(|c: char| !c.is_alphanumeric() && c != '_')
        .any(|ident| ident.ends_with("Guard") && ident.len() > "Guard".len())
}

/// Classify a MIR drop target type into `"guard"`, `"resource"`, or `"plain"` (`REQ-RUST-256.1 B`).
pub fn classify_drop_significance(ty: &str) -> &'static str {
    let t = ty.trim();
    if is_guard_type_name(t) {
        return "guard";
    }
    if t.is_empty() || t == "unresolved_local" || t == "unknown" {
        return "resource";
    }
    const RESOURCE_TOKENS: &[&str] = &[
        "File",
        "TcpStream",
        "TcpListener",
        "UdpSocket",
        "UnixStream",
        "JoinHandle",
        "Child",
        "Sender",
        "Receiver",
        "UnboundedSender",
        "UnboundedReceiver",
        "Oneshot",
        "Connection",
        "Transaction",
        "EnteredSpan",
        "Entered",
    ];
    if RESOURCE_TOKENS.iter().any(|tok| t.contains(tok)) {
        return "resource";
    }
    const PLAIN_PREFIXES: &[&str] = &[
        "alloc::vec::Vec<",
        "std::vec::Vec<",
        "Vec<",
        "alloc::string::String",
        "std::string::String",
        "String",
        "alloc::boxed::Box<",
        "std::boxed::Box<",
        "Box<",
        "core::option::Option<",
        "std::option::Option<",
        "Option<",
        "core::result::Result<",
        "std::result::Result<",
        "Result<",
        "alloc::collections::",
        "std::collections::",
        "alloc::sync::Arc<",
        "std::sync::Arc<",
        "alloc::rc::Rc<",
        "std::rc::Rc<",
        "alloc::borrow::Cow<",
        "std::borrow::Cow<",
        "std::path::PathBuf",
        "std::ffi::OsString",
        "std::ffi::CString",
    ];
    if PLAIN_PREFIXES.iter().any(|p| t.starts_with(p)) {
        return "plain";
    }
    if matches!(
        t,
        "()" | "bool"
            | "char"
            | "str"
            | "u8"
            | "u16"
            | "u32"
            | "u64"
            | "u128"
            | "usize"
            | "i8"
            | "i16"
            | "i32"
            | "i64"
            | "i128"
            | "isize"
            | "f32"
            | "f64"
    ) {
        return "plain";
    }
    "resource"
}

/// Normalize fixed array lengths (`[u8; 32]` -> `[u8; N]`) and impl ordinals (`{impl#107}` -> `{impl#*}`)
/// for server-side MIR hazard aggregation (`REQ-RUST-256.1 C`).
pub fn normalize_mir_target_for_grouping(target: &str) -> String {
    let bytes = target.as_bytes();
    let mut out = String::with_capacity(target.len());
    let mut i = 0;
    while i < bytes.len() {
        if target[i..].starts_with("; ") {
            out.push_str("; ");
            i += 2;
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i > start && i < bytes.len() && bytes[i] == b']' {
                out.push('N');
            } else {
                out.push_str(&target[start..i]);
            }
            continue;
        }
        if target[i..].starts_with("{impl#") {
            out.push_str("{impl#");
            i += 6;
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i > start && i < bytes.len() && bytes[i] == b'}' {
                out.push('*');
            } else {
                out.push_str(&target[start..i]);
            }
            continue;
        }
        if let Some(ch) = target[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

/// Parse an `inactive_code` diagnostic message into `(atom_kind, feature_name, polarity)` (`REQ-RUST-257.1 B`).
/// Polarity is `"needs_enabled"` when the message states `is disabled` and `"needs_disabled"` when `is enabled`.
pub fn parse_cfg_inactive_message(message: &str) -> Option<(String, Option<String>, String)> {
    let lower = message.to_ascii_lowercase();
    let polarity = if lower.contains("is disabled") {
        "needs_enabled"
    } else if lower.contains("is enabled") {
        "needs_disabled"
    } else {
        return None;
    };
    if let Some(pos) = message.find("feature = \"") {
        let rest = &message[pos + "feature = \"".len()..];
        if let Some(end) = rest.find('"') {
            let feat = rest[..end].trim();
            if !feat.is_empty() {
                return Some((
                    "feature".to_string(),
                    Some(feat.to_string()),
                    polarity.to_string(),
                ));
            }
        }
    }
    if lower.contains("test is ") || lower.contains("cfg(test)") {
        return Some(("test".to_string(), None, polarity.to_string()));
    }
    if lower.contains("doc is ") || lower.contains("cfg(doc)") {
        return Some(("doc".to_string(), None, polarity.to_string()));
    }
    if lower.contains("target_") {
        return Some(("target".to_string(), None, polarity.to_string()));
    }
    Some(("other".to_string(), None, polarity.to_string()))
}

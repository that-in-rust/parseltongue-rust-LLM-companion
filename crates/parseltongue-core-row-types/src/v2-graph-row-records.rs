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
    PanicAbort,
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
            Self::PanicAbort => "panic_abort",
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
    // Only the outer, owned type establishes liveness. A reference or a
    // Result<MutexGuard, PoisonError<MutexGuard>> isn't an acquired lock.
    let outer = ty.trim().split('<').next().unwrap_or_default().trim();
    if !outer
        .chars()
        .all(|ch| ch.is_alphanumeric() || matches!(ch, '_' | ':'))
    {
        return false;
    }
    matches!(
        outer.rsplit("::").next(),
        Some(
            "MutexGuard"
                | "RwLockReadGuard"
                | "RwLockWriteGuard"
                | "MappedMutexGuard"
                | "MappedRwLockReadGuard"
                | "MappedRwLockWriteGuard"
                | "OwnedMutexGuard"
                | "OwnedRwLockReadGuard"
                | "OwnedRwLockWriteGuard"
                | "ReentrantMutexGuard"
                | "Ref"
                | "RefMut"
                | "SemaphorePermit"
                | "OwnedSemaphorePermit"
        )
    )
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
    if is_generic_type_parameter_drop(t) {
        return "plain";
    }
    "resource"
}

/// Pure helper (`REQ-RUST-265.1 A`): returns `true` when `ty` is a bare generic type parameter
/// (`T`, `U`, `Self`, `T::Item`, `&T`, `&mut T`) rather than a concrete resource handle.
fn is_generic_type_parameter_drop(ty: &str) -> bool {
    let trimmed = ty
        .trim()
        .trim_start_matches("&mut ")
        .trim_start_matches('&')
        .trim();
    if trimmed.is_empty() {
        return false;
    }
    if trimmed == "Self" {
        return true;
    }
    let head = trimmed.split("::").next().unwrap_or(trimmed);
    let mut chars = head.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    first.is_ascii_uppercase() && chars.all(|c| c.is_ascii_digit())
}

/// Strip rustc hex crate disambiguator suffixes (e.g. `hex[fc23]::decode` -> `hex::decode`)
/// while preserving array syntax (`[u8; 32]`, `[u8; N]`) and impl ordinals (`{impl#107}`)
/// (`REQ-RUST-259.1 A`).
pub fn strip_crate_disambiguator(path: &str) -> String {
    let bytes = path.as_bytes();
    let mut out = String::with_capacity(path.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'['
            && i > 0
            && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_')
        {
            let mut j = i + 1;
            while j < bytes.len() && bytes[j].is_ascii_hexdigit() {
                j += 1;
            }
            let hex_len = j - (i + 1);
            if (1..=16).contains(&hex_len) && j < bytes.len() && bytes[j] == b']' {
                i = j + 1;
                continue;
            }
        }
        if let Some(ch) = path[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

/// Canonicalize a MIR target string for cross-shard deduplication (`REQ-RUST-259.1 D`):
/// strips crate disambiguators (`hex[fc23]::`) and collapses lowercase module prefixes before
/// PascalCase type names (`error::FromHexError` -> `FromHexError`), while preserving concrete
/// array lengths (`[u8; 1]` != `[u8; 2]`) so distinct macro array expansions stay separate.
pub fn canonicalize_mir_target_for_shard_dedup(target: &str) -> String {
    let stripped = strip_crate_disambiguator(target);
    let bytes = stripped.as_bytes();
    let mut out = String::with_capacity(stripped.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_lowercase() || bytes[i] == b'_' {
            // Check for one or more `lowercase_ident::` segments immediately followed by `UpperIdent`.
            let mut j = i;
            let mut matched_prefix_end = None;
            loop {
                let seg_start = j;
                if j >= bytes.len() || !(bytes[j].is_ascii_lowercase() || bytes[j] == b'_') {
                    break;
                }
                while j < bytes.len() && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
                    j += 1;
                }
                if j > seg_start && j + 1 < bytes.len() && bytes[j] == b':' && bytes[j + 1] == b':'
                {
                    j += 2;
                    if j < bytes.len() && bytes[j].is_ascii_uppercase() {
                        matched_prefix_end = Some(j);
                        break;
                    }
                    continue;
                }
                break;
            }
            if let Some(end) = matched_prefix_end {
                i = end;
                continue;
            }
        }
        if let Some(ch) = stripped[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

/// Normalize fixed array lengths (`[u8; 32]` -> `[u8; N]`), impl ordinals (`{impl#107}` -> `{impl#*}`),
/// and rustc crate disambiguators (`hex[fc23]::` -> `hex::`) for server-side MIR hazard aggregation
/// (`REQ-RUST-256.1 C`, `REQ-RUST-259.1 D`).
pub fn normalize_mir_target_for_grouping(target: &str) -> String {
    let stripped = strip_crate_disambiguator(target);
    let target = stripped.as_str();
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

/// A `#[cfg(...)]` site in a Rust source file referencing a specific Cargo feature (`REQ-RUST-260.1 D`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CfgFeatureSite {
    pub line_start: usize,
    pub attr: String,
    pub item_preview: String,
    pub polarity: String,
}

/// Parse a `#[cfg(...)]` inner expression into `(feature_name, is_positive)` atoms,
/// respecting nested `not(...)` polarity without external regex dependencies.
fn parse_cfg_feature_atoms(expr: &str) -> Vec<(String, bool)> {
    let bytes = expr.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    let mut negated = false;
    let mut paren_stack: Vec<bool> = Vec::new(); // true if this paren frame flipped negation

    while i < bytes.len() {
        if bytes[i].is_ascii_whitespace() || bytes[i] == b',' {
            i += 1;
            continue;
        }
        if bytes[i] == b'"' {
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 2;
                    continue;
                }
                if bytes[i] == b'"' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        if bytes[i] == b'(' {
            paren_stack.push(false);
            i += 1;
            continue;
        }
        if bytes[i] == b')' {
            if let Some(flipped) = paren_stack.pop()
                && flipped
            {
                negated = !negated;
            }
            i += 1;
            continue;
        }
        if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let ident = &expr[start..i];
            let mut k = i;
            while k < bytes.len() && bytes[k].is_ascii_whitespace() {
                k += 1;
            }
            if ident == "not" && k < bytes.len() && bytes[k] == b'(' {
                negated = !negated;
                paren_stack.push(true);
                i = k + 1;
                continue;
            }
            if ident == "feature" && k < bytes.len() && bytes[k] == b'=' {
                k += 1;
                while k < bytes.len() && bytes[k].is_ascii_whitespace() {
                    k += 1;
                }
                if k < bytes.len() && bytes[k] == b'"' {
                    k += 1;
                    let val_start = k;
                    while k < bytes.len() && bytes[k] != b'"' {
                        k += 1;
                    }
                    if k < bytes.len() {
                        let feat = &expr[val_start..k];
                        if !feat.is_empty() {
                            out.push((feat.to_string(), !negated));
                        }
                        i = k + 1;
                        continue;
                    }
                }
            }
            continue;
        }
        i += 1;
    }
    out
}

/// Extract the inner `...` of a `#[cfg(...)]` or `#![cfg(...)]` attribute block.
fn extract_cfg_attr_inner(attr: &str) -> Option<&str> {
    let trimmed = attr.trim();
    let rest = trimmed
        .strip_prefix("#![")
        .or_else(|| trimmed.strip_prefix("#["))?
        .strip_suffix(']')?
        .trim();
    let inner = rest.strip_prefix("cfg")?.trim();
    inner.strip_prefix('(')?.strip_suffix(')')
}

/// Collect balanced `#[...]` / `#![...]` attribute blocks across lines with their 1-based start/end lines.
fn collect_attr_blocks(lines: &[&str]) -> Vec<(usize, usize, String)> {
    let mut blocks = Vec::new();
    let mut idx = 0;
    while idx < lines.len() {
        let trimmed = lines[idx].trim();
        if trimmed.starts_with("#[") || trimmed.starts_with("#![") {
            let start = idx;
            let mut depth: i32 = 0;
            let mut combined = String::new();
            let mut in_str = false;
            loop {
                let line = lines[idx].trim();
                if !combined.is_empty() {
                    combined.push(' ');
                }
                let mut chars = line.chars().peekable();
                while let Some(c) = chars.next() {
                    combined.push(c);
                    if in_str {
                        if c == '\\' {
                            if let Some(escaped) = chars.next() {
                                combined.push(escaped);
                            }
                        } else if c == '"' {
                            in_str = false;
                        }
                        continue;
                    }
                    match c {
                        '"' => in_str = true,
                        '[' => depth += 1,
                        ']' => {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                if depth <= 0 || idx + 1 >= lines.len() {
                    break;
                }
                idx += 1;
            }
            blocks.push((start + 1, idx + 1, combined));
        }
        idx += 1;
    }
    blocks
}

/// Extract positive Cargo feature gates from contiguous preceding `#[cfg(...)]` attributes
/// immediately above 1-based `line_start` (`REQ-RUST-260.1 A`).
pub fn extract_cfg_feature_gates(source: &str, line_start: usize) -> Vec<String> {
    if line_start <= 1 {
        return Vec::new();
    }
    let lines: Vec<&str> = source.lines().collect();
    if lines.is_empty() {
        return Vec::new();
    }
    let target_idx = line_start.saturating_sub(1).min(lines.len());
    let blocks = collect_attr_blocks(&lines[..target_idx]);

    // Walk backward from target_idx - 1 through contiguous attributes, comments, and blank lines.
    let mut cursor = target_idx;
    let mut features = std::collections::BTreeSet::new();
    while cursor > 0 {
        let prev_line_num = cursor; // 1-based line number of lines[cursor - 1]
        if let Some((b_start, _b_end, attr)) =
            blocks.iter().find(|(_, end, _)| *end == prev_line_num)
        {
            if let Some(inner) = extract_cfg_attr_inner(attr) {
                for (feat, is_pos) in parse_cfg_feature_atoms(inner) {
                    if is_pos {
                        features.insert(feat);
                    }
                }
            }
            cursor = b_start.saturating_sub(1);
            continue;
        }
        let trimmed = lines[cursor - 1].trim();
        if trimmed.is_empty() || trimmed.starts_with("//") {
            cursor -= 1;
            continue;
        }
        break;
    }
    features.into_iter().collect()
}

/// Scan a Rust source file for every `#[cfg(...)]` / `#![cfg(...)]` attribute mentioning
/// `feature = "<feature>"` (`REQ-RUST-260.1 D`).
pub fn scan_source_for_feature_cfgs(source: &str, feature: &str) -> Vec<CfgFeatureSite> {
    let target_feat = feature.trim();
    if target_feat.is_empty() {
        return Vec::new();
    }
    let lines: Vec<&str> = source.lines().collect();
    let blocks = collect_attr_blocks(&lines);
    let mut sites = Vec::new();
    for (start_line, end_line, attr) in blocks {
        let Some(inner) = extract_cfg_attr_inner(&attr) else {
            continue;
        };
        let atoms = parse_cfg_feature_atoms(inner);
        let Some((_, is_pos)) = atoms.into_iter().find(|(f, _)| f == target_feat) else {
            continue;
        };
        let mut preview = String::new();
        for line in lines.iter().skip(end_line) {
            let t = line.trim();
            if t.is_empty() || t.starts_with("//") || t.starts_with("#[") || t.starts_with("#![") {
                continue;
            }
            preview = t.chars().take(120).collect();
            break;
        }
        sites.push(CfgFeatureSite {
            line_start: start_line,
            attr,
            item_preview: preview,
            polarity: if is_pos {
                "requires_enabled".to_string()
            } else {
                "disabled_when_enabled".to_string()
            },
        });
    }
    sites
}

/// Extract the trait or type name from a MIR callee target such as `<T as hex::FromHex>::from_hex`
/// or `hex[fc23]::FromHex::from_hex` (`REQ-RUST-261.1 A`).
/// Returns `None` for plain free functions or stdlib targets (`core`, `alloc`, `std`).
pub fn extract_trait_from_callee_target(target: &str) -> Option<String> {
    let clean = strip_crate_disambiguator(target);
    let trimmed = clean.trim();
    if trimmed.is_empty() {
        return None;
    }
    let is_stdlib_root = |path: &str| {
        let root = path.split("::").next().unwrap_or_default().trim();
        matches!(root, "core" | "alloc" | "std" | "proc_macro" | "test")
    };
    // Case 1: `<SelfTy as path::Trait<Args>>::method`
    if let Some(after_as) = trimmed.strip_prefix('<').and_then(|s| s.split_once(" as ")) {
        let trait_part = after_as
            .1
            .split_once(">::")
            .map(|(t, _)| t)
            .unwrap_or(after_as.1)
            .trim();
        if is_stdlib_root(trait_part) {
            return None;
        }
        let no_generics = trait_part.split('<').next().unwrap_or(trait_part).trim();
        let short = no_generics
            .rsplit("::")
            .next()
            .unwrap_or(no_generics)
            .trim();
        return short
            .chars()
            .next()
            .filter(|c| c.is_ascii_uppercase())
            .map(|_| short.to_string());
    }
    // Case 2: `crate::mod::Trait::method` (strip generic args before splitting)
    if is_stdlib_root(trimmed) {
        return None;
    }
    let no_generics = trimmed.split('<').next().unwrap_or(trimmed).trim();
    let segments: Vec<&str> = no_generics.split("::").collect();
    if segments.len() >= 2 {
        let penultimate = segments[segments.len() - 2].trim();
        if penultimate
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_uppercase())
        {
            return Some(penultimate.to_string());
        }
    }
    None
}

/// Complete `#[cfg(...)]` gate record for per-file cfg maps (`REQ-RUST-262.1 A`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CfgGateSite {
    pub line_start: usize,
    pub attr: String,
    pub item_preview: String,
    pub gate_kind: String,
    pub positive_features: Vec<String>,
    pub negated_features: Vec<String>,
    pub is_any_combinator: bool,
}

/// Scan a Rust source file for every `#[cfg(...)]` / `#![cfg(...)]` attribute (`REQ-RUST-262.1 A`).
pub fn scan_source_for_all_cfgs(source: &str) -> Vec<CfgGateSite> {
    scan_cfg_sites(source, false)
}

/// Items that cannot be present in a non-test build. Leave unrelated predicates
/// unknown: the absence of a test harness says nothing about Cargo features.
pub fn scan_test_only_items(source: &str) -> Vec<CfgGateSite> {
    scan_cfg_sites(source, true)
}

pub fn excludes_non_test_build(attr: &str) -> bool {
    if let Some(expr) = extract_cfg_attr_inner(attr) {
        return expr.contains("test")
            && evaluate_cfg_expression(expr, CfgFacts::NonTestBuild, 0) == Some(false);
    }
    let name = attr
        .trim_start_matches("#[")
        .trim_end_matches(']')
        .split('(')
        .next()
        .unwrap_or_default()
        .trim();
    matches!(name, "test" | "bench") || name.ends_with("::test")
}

// Multiple attributes can precede a function on the same line. Keep the
// original text for cfg_item_line_range, which matches the preview verbatim.
fn inline_test_attributes(mut item: &str) -> (bool, &str) {
    let mut excluded = false;
    while item.starts_with("#[")
        && let Some(end) = item.find(']')
    {
        let (attribute, rest) = item.split_at(end + 1);
        excluded |= excludes_non_test_build(attribute);
        item = rest.trim_start();
    }
    (excluded, item)
}

fn scan_cfg_sites(source: &str, test_only: bool) -> Vec<CfgGateSite> {
    let lines: Vec<&str> = source.lines().collect();
    collect_attr_blocks(&lines)
        .into_iter()
        .filter_map(|(start_line, end_line, attr)| {
            let inline = lines[end_line - 1]
                .split_once(']')
                .map(|(_, item)| item.trim());
            let inner = if test_only {
                (excludes_non_test_build(&attr)
                    || inline.is_some_and(|item| inline_test_attributes(item).0))
                .then_some("test")?
            } else {
                extract_cfg_attr_inner(&attr)?
            };
            let atoms = parse_cfg_feature_atoms(inner);
            let positive_features: Vec<String> = atoms
                .iter()
                .filter(|(_, pos)| *pos)
                .map(|(f, _)| f.clone())
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect();
            let negated_features: Vec<String> = atoms
                .iter()
                .filter(|(_, pos)| !*pos)
                .map(|(f, _)| f.clone())
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect();
            let inner_trimmed = inner.trim();
            let gate_kind = if !positive_features.is_empty() || !negated_features.is_empty() {
                "feature"
            } else if inner_trimmed == "test"
                || inner_trimmed.contains("test,")
                || inner_trimmed.contains("(test)")
                || inner_trimmed.contains(", test")
            {
                "test"
            } else if inner_trimmed.contains("target_")
                || inner_trimmed.contains("unix")
                || inner_trimmed.contains("windows")
            {
                "target"
            } else {
                "other"
            };
            let is_any_combinator = inner_trimmed.starts_with("any(");
            let item_preview = inline
                .into_iter()
                .chain(lines.iter().skip(end_line).map(|l| l.trim()))
                .find(|t| {
                    let t = if test_only {
                        inline_test_attributes(t).1
                    } else {
                        t
                    };
                    !t.is_empty()
                        && !t.starts_with("//")
                        && !t.starts_with("#[")
                        && !t.starts_with("#![")
                })
                .map(|t| t.chars().take(120).collect())
                .unwrap_or_default();
            Some(CfgGateSite {
                line_start: start_line,
                attr,
                item_preview,
                gate_kind: gate_kind.to_string(),
                positive_features,
                negated_features,
                is_any_combinator,
            })
        })
        .collect()
}

/// Determine the source extent of the gated item for nested gates in the same file.
/// The first line is the item line after stacked attributes, the last includes its closing brace.
pub fn cfg_item_line_range(source: &str, site: &CfgGateSite) -> (usize, usize) {
    let mut start = site.line_start;
    let mut depth = 0_u32;
    let mut quoted = false;
    let mut found = false;
    for (index, line) in source
        .lines()
        .enumerate()
        .skip(site.line_start.saturating_sub(1))
    {
        let line = line.trim();
        let line = if index + 1 == site.line_start {
            line.split_once(']').map_or("", |(_, item)| item.trim())
        } else {
            line
        };
        if !found {
            if !line.starts_with(&site.item_preview) || site.item_preview.is_empty() {
                continue;
            }
            start = index + 1;
            found = true;
        }
        let mut chars = line.chars().peekable();
        while let Some(ch) = chars.next() {
            match ch {
                '\\' if quoted => {
                    chars.next();
                }
                '"' => quoted = !quoted,
                '/' if !quoted && chars.peek() == Some(&'/') => break,
                '{' if !quoted => depth += 1,
                '}' if !quoted => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return (start, index + 1);
                    }
                }
                ';' if !quoted && depth == 0 => return (start, index + 1),
                _ => {}
            }
        }
    }
    (start, start)
}

/// Evaluate whether a `CfgGateSite` is active given the set of enabled Cargo features (`REQ-RUST-262.1 B`).
/// Returns `None` for non-feature predicates (`test`, `target_*`, `other`) rather than guessing.
pub fn evaluate_cfg_gate_active(
    site: &CfgGateSite,
    enabled_features: &std::collections::BTreeSet<String>,
) -> Option<bool> {
    evaluate_cfg_expression(
        extract_cfg_attr_inner(&site.attr)?,
        CfgFacts::Features(enabled_features),
        0,
    )
}

#[derive(Clone, Copy)]
enum CfgFacts<'a> {
    Features(&'a std::collections::BTreeSet<String>),
    NonTestBuild,
}

// REQ-RUST-269.1. Preserve nesting and use three-valued logic for predicates
// outside the Cargo feature set, e.g. any(unix, feature = "portable").
fn evaluate_cfg_expression(expr: &str, facts: CfgFacts<'_>, depth: usize) -> Option<bool> {
    if depth > 128 {
        return None;
    }
    let expr = expr.trim();
    if expr == "test" && matches!(facts, CfgFacts::NonTestBuild) {
        return Some(false);
    }
    if let CfgFacts::Features(enabled) = facts
        && let Some(feature) = expr.strip_prefix("feature")
    {
        let value = feature.trim().strip_prefix('=')?.trim();
        return Some(enabled.contains(value.strip_prefix('"')?.strip_suffix('"')?));
    }
    let (op, body) = expr.split_once('(')?;
    let body = body.strip_suffix(')')?.trim().trim_end_matches(',');
    let any = match op.trim() {
        "not" => return evaluate_cfg_expression(body, facts, depth + 1).map(|b| !b),
        "all" => false,
        "any" => true,
        _ => return None,
    };
    let mut nesting = 0_u32;
    let mut quoted = false;
    let mut result = Some(!any);
    let terms = body.split_terminator(|ch| {
        match ch {
            '"' => quoted = !quoted,
            '(' if !quoted => nesting += 1,
            ')' if !quoted => nesting = nesting.saturating_sub(1),
            ',' if !quoted && nesting == 0 => return true,
            _ => {}
        }
        false
    });
    for term in terms {
        match evaluate_cfg_expression(term, facts, depth + 1) {
            Some(value) if value == any => return Some(value),
            None => result = None,
            _ => {}
        }
    }
    result
}

/// Return `true` when a MIR callee target belongs to Rust stdlib (`core`/`alloc`/`std`/`proc_macro`/`test`)
/// or an external crate outside `workspace_crates` (`REQ-RUST-263.1 A`).
pub fn is_external_or_stdlib_target(
    target: &str,
    workspace_crates: &std::collections::BTreeSet<String>,
) -> bool {
    let clean = strip_crate_disambiguator(target);
    let trimmed = clean.trim();
    if trimmed.is_empty() {
        return false;
    }
    let effective_path = trimmed
        .strip_prefix('<')
        .and_then(|s| s.split_once(" as "))
        .map(|(_, rhs)| rhs.trim())
        .unwrap_or(trimmed);
    let Some((first_seg, _)) = effective_path.split_once("::") else {
        return false;
    };
    let crate_root = first_seg
        .trim_start_matches('&')
        .trim_start_matches('*')
        .trim_start_matches('<')
        .split('<')
        .next()
        .unwrap_or(first_seg)
        .trim();
    if matches!(crate_root, "core" | "alloc" | "std" | "proc_macro" | "test") {
        return true;
    }
    if matches!(crate_root, "crate" | "self" | "super")
        || crate_root.is_empty()
        || crate_root
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_uppercase())
    {
        return false;
    }
    !workspace_crates.is_empty() && !workspace_crates.contains(&crate_root.replace('-', "_"))
}

/// Renaming `pub use ... as Alias` or `pub type Alias = ...` declaration (`REQ-RUST-263.1 B`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceAliasRecord {
    pub alias: String,
    pub target_path: String,
    pub target_short: String,
    pub alias_kind: String,
    pub line_start: usize,
}

/// Extract renaming `pub use ... as Alias;` and `pub type Alias = Target;` declarations from a Rust
/// source file using a pure functional iterator pipeline (`REQ-RUST-263.1 B`).
pub fn extract_source_reexport_aliases(source: &str) -> Vec<SourceAliasRecord> {
    let is_ident =
        |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    let mut declarations = Vec::new();
    let mut pending = String::new();
    let mut start = 0;
    for (idx, line) in source.lines().enumerate() {
        let part = line.split("//").next().unwrap_or_default().trim();
        if pending.is_empty() {
            if ![
                "pub use ",
                "pub(crate) use ",
                "pub type ",
                "pub(crate) type ",
            ]
            .iter()
            .any(|prefix| part.starts_with(prefix))
            {
                continue;
            }
            start = idx + 1;
        } else {
            pending.push(' ');
        }
        pending.push_str(part);
        if pending.ends_with(';') {
            declarations.push((start, std::mem::take(&mut pending)));
        }
    }
    declarations
        .into_iter()
        .flat_map(|(line_start, declaration)| {
            let trimmed = declaration.trim();
            let mut found = Vec::new();
            // `pub use foo::Bar as Baz;` or `pub use foo::{A as B, C as D};`
            if let Some(rest) = trimmed
                .strip_prefix("pub use ")
                .or_else(|| trimmed.strip_prefix("pub(crate) use "))
                .and_then(|s| s.strip_suffix(';'))
            {
                if let Some((prefix, group)) = rest.split_once('{') {
                    let prefix = prefix.trim().trim_end_matches("::");
                    let inner = group.trim_end_matches('}');
                    for item in inner.split(',') {
                        if let Some((lhs, rhs)) = item.trim().split_once(" as ") {
                            let target_seg = lhs.trim();
                            let alias = rhs.trim();
                            if is_ident(alias) && !target_seg.is_empty() {
                                let target_path = if prefix.is_empty() {
                                    target_seg.to_string()
                                } else {
                                    format!("{prefix}::{target_seg}")
                                };
                                let target_short = target_path
                                    .rsplit("::")
                                    .next()
                                    .unwrap_or(&target_path)
                                    .to_string();
                                found.push(SourceAliasRecord {
                                    alias: alias.to_string(),
                                    target_path,
                                    target_short,
                                    alias_kind: "pub_use_rename".to_string(),
                                    line_start,
                                });
                            }
                        }
                    }
                } else if let Some((lhs, rhs)) = rest.split_once(" as ") {
                    let target_path = lhs.trim().to_string();
                    let alias = rhs.trim();
                    if is_ident(alias) && !target_path.is_empty() {
                        let target_short = target_path
                            .rsplit("::")
                            .next()
                            .unwrap_or(&target_path)
                            .to_string();
                        found.push(SourceAliasRecord {
                            alias: alias.to_string(),
                            target_path,
                            target_short,
                            alias_kind: "pub_use_rename".to_string(),
                            line_start,
                        });
                    }
                }
            }
            // `pub type Alias<T> = path::Target<T>;`
            if let Some(rest) = trimmed
                .strip_prefix("pub type ")
                .or_else(|| trimmed.strip_prefix("pub(crate) type "))
                .and_then(|s| s.strip_suffix(';'))
                && let Some((lhs, rhs)) = rest.split_once('=')
            {
                let alias = lhs.split('<').next().unwrap_or(lhs).trim();
                let target_clean = rhs.split('<').next().unwrap_or(rhs).trim();
                let target_short = target_clean
                    .rsplit("::")
                    .next()
                    .unwrap_or(target_clean)
                    .trim();
                if is_ident(alias) && is_ident(target_short) && alias != target_short {
                    found.push(SourceAliasRecord {
                        alias: alias.to_string(),
                        target_path: target_clean.to_string(),
                        target_short: target_short.to_string(),
                        alias_kind: "type_alias".to_string(),
                        line_start,
                    });
                }
            }
            found
        })
        .collect()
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

/// Pure helper (`REQ-RUST-264.1 A`): resolve a `#[cfg(...)]` gate's effective activity in the
/// snapshot, overriding to `Some(false)` with the enclosing span label when `enclosing_inactive`
/// covers the gate's line.
pub fn resolve_cfg_gate_with_enclosing(
    site: &CfgGateSite,
    enabled_features: &std::collections::BTreeSet<String>,
    enclosing_inactive: Option<(i64, i64)>,
) -> (Option<bool>, Option<String>) {
    if let Some((start, end)) = enclosing_inactive {
        return (Some(false), Some(format!("{start}-{end}")));
    }
    (evaluate_cfg_gate_active(site, enabled_features), None)
}

/// Pure helper (`REQ-RUST-266.1 A`): returns `true` when a MIR call target is a panic, abort,
/// `unwrap`/`expect`, or slice-bounds-check failure site.
pub fn is_panic_or_abort_target(target: &str) -> bool {
    let stripped = strip_crate_disambiguator(target.trim());
    if matches!(
        stripped.as_str(),
        "std::rt::begin_panic"
            | "std::rt::panic_display"
            | "std::rt::panic_fmt"
            | "std::panic::panic_any"
            | "core::slice::index::slice_index_fail"
            | "core::intrinsics::abort"
            | "std::process::abort"
    ) {
        return true;
    }
    let Some((owner, method)) = stripped.rsplit_once("::") else {
        return false;
    };
    if matches!(owner, "core::panicking" | "std::panicking") {
        return method == "panic"
            || method.starts_with("panic_")
            || matches!(method, "begin_panic" | "assert_failed");
    }
    let owner = owner.split_once("::<").map_or(owner, |(ty, _)| ty);
    let mut path = owner.split("::");
    let (Some("core" | "std"), Some(module), Some(ty), None) =
        (path.next(), path.next(), path.next(), path.next())
    else {
        return false;
    };
    let is_impl = ty
        .strip_prefix("{impl#")
        .and_then(|n| n.strip_suffix('}'))
        .is_some_and(|n| n.parse::<u32>().is_ok());
    match module {
        "option" if is_impl || ty == "Option" => matches!(method, "unwrap" | "expect"),
        "result" if is_impl || ty == "Result" => {
            matches!(method, "unwrap" | "expect" | "unwrap_err" | "expect_err")
        }
        _ => false,
    }
}

/// Classify MIR terminators only. Short paths require THIR identity confirmation.
pub fn mir_panic_target(line: &str) -> Option<&str> {
    let (statement, _) = line.trim().rsplit_once(" -> ")?;
    if statement.starts_with("assert(") && statement.contains("\"index out of bounds:") {
        return Some("core::panicking::panic_bounds_check");
    }
    let (_, call) = statement.split_once(" = ")?;
    // A generic argument can itself be a tuple or a function type.
    let mut depth = 0usize;
    let args = call.find(|ch| {
        match ch {
            '<' => depth += 1,
            '>' => depth = depth.saturating_sub(1),
            _ => {}
        }
        ch == '(' && depth == 0
    })?;
    let target = &call[..args];
    if target.starts_with("Option::<") || target.starts_with("Result::<") {
        let (_, method) = target.rsplit_once("::")?;
        return matches!(method, "unwrap" | "expect" | "unwrap_err" | "expect_err")
            .then_some(target);
    }
    // Rust 2018 begin_panic::<&str> and panic_any::<T> specialize the
    // function itself. Keep receiver generics on methods such as unwrap.
    let function = target
        .strip_suffix('>')
        .and_then(|path| path.split_once("::<"))
        .map_or(target, |(name, _)| name);
    let short = matches!(
        function,
        "begin_panic" | "panic" | "panic_any" | "panic_display" | "panic_fmt"
    );
    (short || is_panic_or_abort_target(function)).then_some(function)
}

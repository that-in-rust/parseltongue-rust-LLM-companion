//! Read-only DuckDB SQL query runner, schema card inspector, and short-name extraction.

use duckdb::{AccessMode, Config, Connection, types::ValueRef};
use parseltongue_core_row_types::{
    EvidenceProvenanceKind, LookupMatchQuality, SnapshotFreshnessState, V2DefaultMethodsStatus,
    V2ImplKind, V2IndexMetadataRecord, V2RaReferenceRecord, V2RaSymbolRecord, V2SemanticEdgeRecord,
    V2SymbolLookupRequest, V2TraitImplRecord, V2TraitRefKind, WorkspaceFileStamp,
};
use parseltongue_table_store_traits::V2StoreQueryError;
use serde_json::{Map, Value, json};
use std::path::Path;

/// Extract the final identifier segment from a Rust qualified path after stripping
/// balanced trailing `<...>` generic arguments.
///
/// Examples:
/// - `pager::alert` -> `alert`
/// - `core::option::Option::<Foo::Bar>::unwrap` -> `unwrap`
/// - `foo::bar::<a::b>` -> `bar`
/// - `std::vec::Vec<u8>` -> `Vec`
pub fn extract_short_symbol_name(full: &str) -> String {
    let trimmed = full.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let without_call_args = strip_trailing_balanced(trimmed, b'(', b')').trim_end();
    let without_trailing_generics = strip_trailing_balanced(without_call_args, b'<', b'>');
    let cleaned = without_trailing_generics
        .strip_suffix("::")
        .unwrap_or(without_trailing_generics);
    split_last_top_level_segment(cleaned).to_string()
}

fn strip_trailing_balanced(s: &str, open: u8, close: u8) -> &str {
    let bytes = s.as_bytes();
    if bytes.last() != Some(&close) {
        return s;
    }
    let mut depth = 0usize;
    for (idx, &b) in bytes.iter().enumerate().rev() {
        if b == close {
            depth += 1;
        } else if b == open {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return &s[..idx];
            }
        }
    }
    s
}

fn split_last_top_level_segment(s: &str) -> &str {
    let bytes = s.as_bytes();
    let mut depth = 0usize;
    let mut i = bytes.len();
    while i >= 2 {
        i -= 1;
        match bytes[i] {
            b'>' => depth += 1,
            b'<' => depth = depth.saturating_sub(1),
            b':' if depth == 0 && i >= 1 && bytes[i - 1] == b':' => {
                return &s[i + 1..];
            }
            _ => {}
        }
    }
    s
}

fn open_readonly_connection(db_path: &Path) -> Result<Connection, V2StoreQueryError> {
    if !db_path.exists() {
        return Err(V2StoreQueryError::DatasetNotFound {
            detail: format!("graph database not found: {}", db_path.display()),
        });
    }
    let config = Config::default()
        .access_mode(AccessMode::ReadOnly)
        .map_err(|e| V2StoreQueryError::IoFailure {
            detail: format!("failed configuring read-only DuckDB: {e}"),
        })?;
    Connection::open_with_flags(db_path, config).map_err(|e| V2StoreQueryError::IoFailure {
        detail: format!("failed opening DuckDB read-only {}: {e}", db_path.display()),
    })
}

fn value_ref_to_json(val: ValueRef<'_>) -> Value {
    match val {
        ValueRef::Null => Value::Null,
        ValueRef::Boolean(b) => Value::Bool(b),
        ValueRef::TinyInt(n) => json!(n),
        ValueRef::SmallInt(n) => json!(n),
        ValueRef::Int(n) => json!(n),
        ValueRef::BigInt(n) => json!(n),
        ValueRef::HugeInt(n) => json!(n.to_string()),
        ValueRef::UTinyInt(n) => json!(n),
        ValueRef::USmallInt(n) => json!(n),
        ValueRef::UInt(n) => json!(n),
        ValueRef::UBigInt(n) => json!(n),
        ValueRef::Float(f) => json!(f),
        ValueRef::Double(f) => json!(f),
        ValueRef::Text(bytes) => Value::String(String::from_utf8_lossy(bytes).into_owned()),
        ValueRef::Blob(bytes) => Value::String(format!("<blob {} bytes>", bytes.len())),
        other => Value::String(format!("{other:?}")),
    }
}

/// Execute a read-only SQL query against a DuckDB snapshot and return JSON
/// `{ "columns": [...], "rows": [...], "row_count": N }`.
pub fn execute_readonly_sql_json(db_path: &Path, sql: &str) -> Result<Value, V2StoreQueryError> {
    let mut result = execute_readonly_sql_json_bounded(db_path, sql, Some(0))?;
    if let Some(obj) = result.as_object_mut() {
        obj.retain(|key, _| matches!(key.as_str(), "columns" | "rows" | "row_count"));
    }
    Ok(result)
}

/// Inspect a DuckDB snapshot read-only and render a concise LLM schema & enum card.
pub fn inspect_database_schema_summary(db_path: &Path) -> Result<String, V2StoreQueryError> {
    let conn = open_readonly_connection(db_path)?;
    let mut out = String::new();
    out.push_str(&format!("Database: {}\n\n", db_path.display()));

    for table in [
        "v2_edges",
        "v2_ra_symbols",
        "v2_ra_references",
        "v2_trait_impls",
        "v2_diagnostics",
        "v2_index_metadata",
    ] {
        out.push_str(&format!("Table: {table}\n"));
        let mut stmt = conn.prepare(&format!("DESCRIBE {table}")).map_err(|e| {
            V2StoreQueryError::IoFailure {
                detail: format!("failed describing {table}: {e}"),
            }
        })?;
        let mut rows = stmt.query([]).map_err(|e| V2StoreQueryError::IoFailure {
            detail: format!("failed querying DESCRIBE {table}: {e}"),
        })?;
        while let Some(row) = rows.next().map_err(|e| V2StoreQueryError::IoFailure {
            detail: format!("failed reading DESCRIBE {table}: {e}"),
        })? {
            let name: String = row.get(0).unwrap_or_default();
            let ty: String = row.get(1).unwrap_or_default();
            out.push_str(&format!("  - {name}: {ty}\n"));
        }
        out.push('\n');
    }

    let collect_distinct = |col: &str| -> Vec<String> {
        conn.prepare(&format!("SELECT DISTINCT {col} FROM v2_edges ORDER BY 1"))
            .ok()
            .and_then(|mut s| {
                s.query_map([], |r| r.get::<_, String>(0))
                    .ok()
                    .map(|iter| iter.filter_map(Result::ok).collect())
            })
            .unwrap_or_default()
    };

    let relations = collect_distinct("relation");
    let sources = collect_distinct("evidence_source");
    out.push_str(&format!(
        "Distinct relation values: {}\n",
        relations.join(", ")
    ));
    out.push_str(&format!(
        "Distinct evidence_source values: {}\n",
        sources.join(", ")
    ));
    Ok(out)
}

fn normalize_lookup_path(raw: &str) -> String {
    let slash = raw.trim().replace('\\', "/");
    slash.strip_prefix("./").unwrap_or(&slash).to_string()
}

fn file_path_matches_suffix(row_path: &str, filter: &str) -> bool {
    let norm_row = normalize_lookup_path(row_path);
    let norm_filter = normalize_lookup_path(filter);
    if norm_filter.is_empty() {
        return true;
    }
    norm_row == norm_filter
        || norm_row
            .strip_suffix(&norm_filter)
            .is_some_and(|prefix| prefix.ends_with('/'))
}

#[derive(Clone, Debug)]
struct LookupRowCandidate {
    crate_name: String,
    build_config: String,
    relation: String,
    owner: String,
    owner_short: String,
    target: String,
    target_short: String,
    file_path: String,
    line_start: u32,
    line_end: u32,
    evidence_source: String,
    detail_label: Option<String>,
    guard_types_json: String,
}

impl LookupRowCandidate {
    fn to_json(&self) -> Value {
        json!({
            "crate_name": self.crate_name,
            "build_config": self.build_config,
            "relation": self.relation,
            "owner": self.owner,
            "owner_short": self.owner_short,
            "target": self.target,
            "target_short": self.target_short,
            "file_path": self.file_path,
            "line_start": self.line_start,
            "line_end": self.line_end,
            "evidence_source": self.evidence_source,
            "detail_label": self.detail_label,
            "guard_types_json": self.guard_types_json,
        })
    }

    fn matches_exact_symbol(&self, symbol: &str) -> bool {
        self.owner_short == symbol
            || self.target_short == symbol
            || self.owner == symbol
            || self.target == symbol
    }

    fn line_distance(&self, line_hint: u32) -> u32 {
        if line_hint >= self.line_start && line_hint <= self.line_end {
            0
        } else {
            self.line_start.abs_diff(line_hint)
        }
    }
}

/// Ranked offline symbol + span lookup against `v2_edges` (REQ-RUST-021.2).
pub fn execute_ranked_symbol_lookup(
    db_path: &Path,
    request: &V2SymbolLookupRequest,
) -> Result<Value, V2StoreQueryError> {
    let symbol = request.symbol.trim();
    if symbol.is_empty() {
        return Err(V2StoreQueryError::InvalidRequest {
            detail: "lookup symbol must be non-empty".to_string(),
        });
    }
    let limit = request.limit.max(1);
    let conn = open_readonly_connection(db_path)?;
    let mut stmt = conn
        .prepare(
            "SELECT crate_name, build_config, relation, owner, owner_short,
                    target, target_short, file_path, line_start, line_end,
                    evidence_source, detail_label, guard_types_json
             FROM v2_edges",
        )
        .map_err(|e| V2StoreQueryError::IoFailure {
            detail: format!("failed preparing ranked lookup query: {e}"),
        })?;

    let all_rows = stmt
        .query_map([], |row| {
            Ok(LookupRowCandidate {
                crate_name: row.get(0)?,
                build_config: row.get(1)?,
                relation: row.get(2)?,
                owner: row.get(3)?,
                owner_short: row.get(4)?,
                target: row.get(5)?,
                target_short: row.get(6)?,
                file_path: row.get(7)?,
                line_start: row.get::<_, i64>(8)?.max(0) as u32,
                line_end: row.get::<_, i64>(9)?.max(0) as u32,
                evidence_source: row.get(10)?,
                detail_label: row.get(11)?,
                guard_types_json: row.get(12)?,
            })
        })
        .map_err(|e| V2StoreQueryError::IoFailure {
            detail: format!("failed querying v2_edges for lookup: {e}"),
        })?;

    let mut exact_matches: Vec<LookupRowCandidate> = Vec::new();
    let mut file_only_matches: Vec<LookupRowCandidate> = Vec::new();

    for row in all_rows.flatten() {
        let file_ok = request
            .file_filter
            .as_deref()
            .is_none_or(|f| file_path_matches_suffix(&row.file_path, f));
        if !file_ok {
            continue;
        }
        if row.matches_exact_symbol(symbol) {
            exact_matches.push(row);
        } else if request.file_filter.is_some() {
            file_only_matches.push(row);
        }
    }

    let (quality, mut chosen, diagnostic) = if !exact_matches.is_empty() {
        let q = if request.file_filter.is_some() && request.line_hint.is_some() {
            LookupMatchQuality::ExactSymbolSpan
        } else {
            LookupMatchQuality::ExactSymbol
        };
        (q, exact_matches, None)
    } else if !file_only_matches.is_empty() {
        (
            LookupMatchQuality::FileOnly,
            file_only_matches,
            Some(format!(
                "no direct compiler call edge matched symbol `{symbol}` (it may be a type, inherited trait default without a direct call site, or unindexed target); returning file-only rows for context"
            )),
        )
    } else {
        (
            LookupMatchQuality::NotFound,
            Vec::new(),
            Some(format!(
                "no direct compiler call edge matched symbol `{symbol}` (check spelling, active --features build, or whether it is a type/trait default with no direct call edge)"
            )),
        )
    };

    if let Some(hint) = request.line_hint {
        chosen.sort_by(|a, b| {
            a.line_distance(hint)
                .cmp(&b.line_distance(hint))
                .then_with(|| a.line_start.cmp(&b.line_start))
                .then_with(|| a.owner.cmp(&b.owner))
                .then_with(|| a.target.cmp(&b.target))
        });
    } else {
        chosen.sort_by(|a, b| {
            a.file_path
                .cmp(&b.file_path)
                .then_with(|| a.line_start.cmp(&b.line_start))
                .then_with(|| a.owner.cmp(&b.owner))
                .then_with(|| a.target.cmp(&b.target))
        });
    }

    let total_matched = chosen.len();
    let rows_json: Vec<Value> = chosen
        .into_iter()
        .take(limit)
        .map(|r| r.to_json())
        .collect();
    let (semantic_symbols, semantic_references) = query_ra_semantic_matches(
        &conn,
        symbol,
        request.file_filter.as_deref(),
        request.line_hint,
        limit,
    );

    Ok(json!({
        "symbol": symbol,
        "file_filter": request.file_filter,
        "line_hint": request.line_hint,
        "match_quality": quality.as_str(),
        "diagnostic": diagnostic,
        "total_matched": total_matched,
        "row_count": rows_json.len(),
        "rows": rows_json,
        "semantic_symbols": semantic_symbols,
        "semantic_references": semantic_references,
    }))
}

/// Read persisted `v2_index_metadata` rows from a DuckDB snapshot (read-only, v2.0.3+ compatible).
pub fn read_snapshot_index_metadata(
    db_path: &Path,
) -> Result<Vec<V2IndexMetadataRecord>, V2StoreQueryError> {
    snapshot_metadata_from_connection(&open_readonly_connection(db_path)?)
}

fn snapshot_metadata_from_connection(
    conn: &Connection,
) -> Result<Vec<V2IndexMetadataRecord>, V2StoreQueryError> {
    const LEGACY_COLUMNS: &str =
        "features_csv, file_count, max_mtime_ns, total_bytes, rustc_version,
                git_rev, index_attempt_id, indexed_at_epoch_ms, cbm_indexed, freshness,
                available_features_json, indexed_packages_csv, cbm_project_name,
                ra_lsif_status, ra_diagnostics_status, manifest_mtime_ns,
                inactive_code_files_json";
    // v2.1.0 snapshots carry target coverage + effective features; older ones fall back to
    // neutral defaults so they stay readable.
    let (mut stmt, has_v210_columns) = match conn.prepare(&format!(
        "SELECT {LEGACY_COLUMNS}, target_coverage_json, effective_features_json, include_tests
         FROM v2_index_metadata"
    )) {
        Ok(stmt) => (stmt, true),
        Err(_) => {
            let Ok(stmt) = conn.prepare(&format!("SELECT {LEGACY_COLUMNS} FROM v2_index_metadata"))
            else {
                return Ok(Vec::new());
            };
            (stmt, false)
        }
    };
    let rows = stmt
        .query_map([], |row| {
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
            let (target_coverage_json, effective_features_json, include_tests) = if has_v210_columns
            {
                (
                    row.get::<_, String>(17)?,
                    row.get::<_, String>(18)?,
                    row.get::<_, bool>(19)?,
                )
            } else {
                ("[]".to_string(), "[]".to_string(), false)
            };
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
        })
        .map_err(|e| V2StoreQueryError::IoFailure {
            detail: format!("failed querying v2_index_metadata: {e}"),
        })?;
    Ok(rows.flatten().collect())
}

fn symbol_matches_ra_entry(
    query: &str,
    symbol_short: &str,
    symbol_id: &str,
    module_path: &str,
) -> bool {
    let q = query.trim();
    if symbol_short == q || symbol_id == q {
        return true;
    }
    if let Some(tail) = q.rsplit("::").next()
        && !tail.is_empty()
        && symbol_short == tail
    {
        if let Some((prefix, _)) = q.rsplit_once("::") {
            let prefix_tail = prefix.rsplit("::").next().unwrap_or(prefix);
            return module_path.contains(prefix_tail) || symbol_id.contains(prefix_tail);
        }
        return true;
    }
    false
}

fn query_ra_semantic_matches(
    conn: &Connection,
    symbol: &str,
    file_filter: Option<&str>,
    line_hint: Option<u32>,
    limit: usize,
) -> (Vec<Value>, Vec<Value>) {
    let mut matched_symbol_ids: std::collections::BTreeSet<String> =
        std::collections::BTreeSet::new();
    let mut symbols_out: Vec<Value> = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT symbol_id, symbol_short, module_path, symbol_kind, signature,
                def_file, def_line, ref_count, evidence_source
         FROM v2_ra_symbols",
    ) && let Ok(rows) = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, String>(4)?,
            row.get::<_, Option<String>>(5)?,
            row.get::<_, Option<i64>>(6)?,
            row.get::<_, i64>(7)?,
            row.get::<_, String>(8)?,
        ))
    }) {
        for (sid, sshort, mpath, skind, sig, dfile, dline, rcount, ev) in rows.flatten() {
            if symbol_matches_ra_entry(symbol, &sshort, &sid, &mpath) {
                matched_symbol_ids.insert(sid.clone());
                if symbols_out.len() < limit {
                    symbols_out.push(json!({
                        "symbol_id": sid,
                        "symbol_short": sshort,
                        "module_path": mpath,
                        "symbol_kind": skind,
                        "signature": sig,
                        "def_file": dfile,
                        "def_line": dline,
                        "ref_count": rcount,
                        "evidence_source": ev,
                    }));
                }
            }
        }
    }

    let mut refs_candidates: Vec<(u32, String, u32, Value)> = Vec::new();
    if !matched_symbol_ids.is_empty()
        && let Ok(mut stmt) = conn.prepare(
            "SELECT symbol_id, symbol_short, symbol_kind, ref_kind, file_path,
                    line_start, col_start, evidence_source
             FROM v2_ra_references",
        )
        && let Ok(rows) = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, i64>(5)?,
                row.get::<_, i64>(6)?,
                row.get::<_, String>(7)?,
            ))
        })
    {
        for (sid, sshort, skind, rkind, fpath, lstart, cstart, ev) in rows.flatten() {
            if !matched_symbol_ids.contains(&sid) {
                continue;
            }
            if let Some(ff) = file_filter
                && !file_path_matches_suffix(&fpath, ff)
            {
                continue;
            }
            let ln = lstart.max(0) as u32;
            let dist = line_hint.map_or(0, |h| ln.abs_diff(h));
            refs_candidates.push((
                dist,
                fpath.clone(),
                ln,
                json!({
                    "symbol_id": sid,
                    "symbol_short": sshort,
                    "symbol_kind": skind,
                    "ref_kind": rkind,
                    "file_path": fpath,
                    "line_start": ln,
                    "col_start": cstart.max(0),
                    "evidence_source": ev,
                }),
            ));
        }
    }

    refs_candidates.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.cmp(&b.2))
    });
    let refs_out: Vec<Value> = refs_candidates
        .into_iter()
        .take(limit * 4)
        .map(|(_, _, _, v)| v)
        .collect();
    (symbols_out, refs_out)
}

fn extract_fn_ident_from_line(trimmed: &str) -> Option<String> {
    let after_fn = if let Some(rest) = trimmed.strip_prefix("fn ") {
        rest
    } else {
        let idx = trimmed.find(" fn ")?;
        &trimmed[idx + 4..]
    };
    let ident: String = after_fn
        .trim_start()
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    if ident.is_empty() { None } else { Some(ident) }
}

fn collect_brace_block_lines(lines: &[&str], start_idx: usize) -> Vec<String> {
    let mut depth: i32 = 0;
    let mut opened = false;
    let mut out = Vec::new();
    for line in lines.iter().skip(start_idx) {
        out.push((*line).to_string());
        for ch in line.chars() {
            if ch == '{' {
                depth += 1;
                opened = true;
            } else if ch == '}' {
                depth -= 1;
            }
        }
        if opened && depth <= 0 {
            break;
        }
    }
    out
}

fn extract_methods_from_impl_block(lines: &[&str], impl_start_idx: usize) -> (String, Vec<String>) {
    let block = collect_brace_block_lines(lines, impl_start_idx);
    let mut header_parts = Vec::new();
    for l in &block {
        let t = l.trim();
        if let Some((before, _)) = t.split_once('{') {
            if !before.trim().is_empty() {
                header_parts.push(before.trim().to_string());
            }
            break;
        }
        if !t.is_empty() {
            header_parts.push(t.to_string());
        }
    }
    let header = header_parts.join(" ");

    let mut methods = Vec::new();
    let mut depth: i32 = 0;
    for l in &block {
        let trimmed = l.trim();
        if depth == 1
            && !trimmed.starts_with("//")
            && let Some(name) = extract_fn_ident_from_line(trimmed)
            && !methods.contains(&name)
        {
            methods.push(name);
        }
        for ch in l.chars() {
            if ch == '{' {
                depth += 1;
            } else if ch == '}' {
                depth -= 1;
            }
        }
    }
    (header, methods)
}

fn extract_default_methods_from_trait(lines: &[&str], trait_start_idx: usize) -> Vec<String> {
    let block = collect_brace_block_lines(lines, trait_start_idx);
    let mut defaults = Vec::new();
    let mut depth: i32 = 0;
    let mut pending_fn: Option<String> = None;

    for l in &block {
        let trimmed = l.trim();
        if depth == 1 && !trimmed.starts_with("//") {
            if let Some(name) = extract_fn_ident_from_line(trimmed) {
                pending_fn = Some(name);
            }
            if let Some(ref fname) = pending_fn {
                if trimmed.contains('{') {
                    if !defaults.contains(fname) {
                        defaults.push(fname.clone());
                    }
                    pending_fn = None;
                } else if trimmed.contains(';') {
                    pending_fn = None;
                }
            }
        }
        for ch in l.chars() {
            if ch == '{' {
                depth += 1;
            } else if ch == '}' {
                depth -= 1;
            }
        }
    }
    defaults
}

fn classify_reference_in_source(lines: &[&str], line_idx: usize) -> (V2TraitRefKind, usize) {
    let line = lines.get(line_idx).copied().unwrap_or("").trim();
    if line.starts_with("use ")
        || line.starts_with("pub use ")
        || line.starts_with("pub(crate) use ")
    {
        return (V2TraitRefKind::UseImport, line_idx);
    }
    let start_scan = line_idx.saturating_sub(5);
    for idx in (start_scan..=line_idx).rev() {
        let t = lines.get(idx).copied().unwrap_or("").trim();
        if t.starts_with("impl ")
            || t.starts_with("impl<")
            || t.starts_with("unsafe impl ")
            || t.starts_with("unsafe impl<")
        {
            return (V2TraitRefKind::ImplBlock, idx);
        }
        if idx < line_idx && (t.ends_with(';') || t.ends_with('}')) {
            break;
        }
    }
    if line.contains("where ") || line.contains(": ") || line.contains("+ ") {
        return (V2TraitRefKind::TraitBound, line_idx);
    }
    (V2TraitRefKind::OtherRef, line_idx)
}

/// Offline source-classified trait-impl and method audit (REQ-RUST-028.2).
pub fn execute_trait_impl_audit(
    db_path: &Path,
    workspace_root: &Path,
    trait_or_type: &str,
    file_filter: Option<&str>,
) -> Result<Value, V2StoreQueryError> {
    let query = trait_or_type.trim();
    if query.is_empty() {
        return Err(V2StoreQueryError::InvalidRequest {
            detail: "impls query must be non-empty".to_string(),
        });
    }
    let conn = open_readonly_connection(db_path)?;
    let (sem_syms, sem_refs) = query_ra_semantic_matches(&conn, query, file_filter, None, 64);

    let trait_symbol = sem_syms
        .iter()
        .find(|s| s["symbol_kind"].as_str() == Some("trait"))
        .or_else(|| sem_syms.first())
        .cloned();

    let (default_methods_status, trait_default_methods) = match &trait_symbol {
        None => (V2DefaultMethodsStatus::TraitDefinitionNotFound, Vec::new()),
        Some(sym) => match (sym["def_file"].as_str(), sym["def_line"].as_u64()) {
            (Some(def_file), Some(def_line)) if def_line >= 1 => {
                let full_path = workspace_root.join(def_file);
                if let Ok(content) = std::fs::read_to_string(&full_path) {
                    let lines: Vec<&str> = content.lines().collect();
                    let defaults =
                        extract_default_methods_from_trait(&lines, (def_line as usize) - 1);
                    (V2DefaultMethodsStatus::Enumerated, defaults)
                } else {
                    (V2DefaultMethodsStatus::TraitDefinitionNotFound, Vec::new())
                }
            }
            _ => (
                V2DefaultMethodsStatus::ExternalTraitDefaultsNotEnumerated,
                Vec::new(),
            ),
        },
    };

    let mut file_cache: std::collections::HashMap<String, String> =
        std::collections::HashMap::new();
    let mut implementations: Vec<Value> = Vec::new();
    let mut other_references: Vec<Value> = Vec::new();
    let mut seen_impl_keys: std::collections::BTreeSet<(String, usize)> =
        std::collections::BTreeSet::new();

    for r in &sem_refs {
        let Some(rel_file) = r["file_path"].as_str() else {
            continue;
        };
        let line_start = r["line_start"].as_u64().unwrap_or(0) as usize;
        if line_start == 0 {
            continue;
        }
        let content = file_cache.entry(rel_file.to_string()).or_insert_with(|| {
            std::fs::read_to_string(workspace_root.join(rel_file)).unwrap_or_default()
        });
        let lines: Vec<&str> = content.lines().collect();
        let line_idx = line_start.saturating_sub(1);
        let (kind, header_idx) = classify_reference_in_source(&lines, line_idx);

        match kind {
            V2TraitRefKind::ImplBlock => {
                if !seen_impl_keys.insert((rel_file.to_string(), header_idx)) {
                    continue;
                }
                let (impl_header, overridden_methods) =
                    extract_methods_from_impl_block(&lines, header_idx);
                let inherited_default_methods: Vec<String> =
                    if default_methods_status == V2DefaultMethodsStatus::Enumerated {
                        trait_default_methods
                            .iter()
                            .filter(|m| !overridden_methods.contains(m))
                            .cloned()
                            .collect()
                    } else {
                        Vec::new()
                    };
                implementations.push(json!({
                    "file_path": rel_file,
                    "line_start": header_idx + 1,
                    "ref_line": line_start,
                    "impl_header": impl_header,
                    "overridden_methods": overridden_methods,
                    "inherited_default_methods": inherited_default_methods,
                    "evidence_source": "ra_lsif",
                }));
            }
            _ => {
                let snippet = lines.get(line_idx).copied().unwrap_or("").trim();
                other_references.push(json!({
                    "file_path": rel_file,
                    "line_start": line_start,
                    "ref_kind": kind.as_str(),
                    "snippet": snippet,
                    "evidence_source": "ra_lsif",
                }));
            }
        }
    }

    let diagnostic = if implementations.is_empty() {
        Some(format!(
            "no impl blocks matched '{query}' in indexed v2_ra_references (other_references={})",
            other_references.len()
        ))
    } else if default_methods_status == V2DefaultMethodsStatus::ExternalTraitDefaultsNotEnumerated {
        Some(
            "trait is defined in an external crate; all workspace impl blocks and overridden methods are listed, while external default methods are not enumerated"
                .to_string(),
        )
    } else {
        None
    };

    Ok(json!({
        "query": query,
        "trait_symbol": trait_symbol.unwrap_or(Value::Null),
        "implementations": implementations,
        "other_references": other_references,
        "default_methods_status": default_methods_status.as_str(),
        "diagnostic": diagnostic,
    }))
}

fn extract_impl_block_with_span(
    lines: &[&str],
    impl_start_idx: usize,
) -> (String, u32, Vec<String>) {
    let block = collect_brace_block_lines(lines, impl_start_idx);
    let line_end = (impl_start_idx + block.len().max(1)) as u32;
    let (header, methods) = extract_methods_from_impl_block(lines, impl_start_idx);
    (header, line_end, methods)
}

fn strip_leading_generic_params(raw: &str) -> &str {
    let trimmed = raw.trim();
    if !trimmed.starts_with('<') {
        return trimmed;
    }
    let mut depth = 0usize;
    for (idx, ch) in trimmed.char_indices() {
        match ch {
            '<' => depth += 1,
            '>' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return trimmed[idx + 1..].trim();
                }
            }
            _ => {}
        }
    }
    trimmed
}

fn parse_impl_header_parts(impl_header: &str) -> (V2ImplKind, String, String) {
    let without_unsafe = impl_header
        .trim()
        .strip_prefix("unsafe ")
        .unwrap_or(impl_header.trim())
        .trim();
    let after_impl = without_unsafe
        .strip_prefix("impl")
        .unwrap_or(without_unsafe)
        .trim();
    let after_generics = strip_leading_generic_params(after_impl);
    if let Some((lhs, rhs)) = after_generics.split_once(" for ") {
        let trait_name = lhs.trim().to_string();
        let impl_type = rhs
            .split(" where ")
            .next()
            .unwrap_or(rhs)
            .split('{')
            .next()
            .unwrap_or(rhs)
            .trim()
            .to_string();
        (V2ImplKind::Trait, trait_name, impl_type)
    } else {
        let impl_type = after_generics
            .split(" where ")
            .next()
            .unwrap_or(after_generics)
            .split('{')
            .next()
            .unwrap_or(after_generics)
            .trim()
            .to_string();
        (V2ImplKind::Inherent, String::new(), impl_type)
    }
}

fn extract_compiler_impl_id_and_method(owner: &str) -> Option<(String, String)> {
    let marker = "::{impl#";
    let start = owner.find(marker)?;
    let rest = &owner[start + 2..];
    let close = rest.find('}')?;
    let impl_id = rest[..=close].to_string();
    let after = rest[close + 1..].trim_start_matches("::");
    let method = after.split("::").next().unwrap_or("").trim().to_string();
    Some((impl_id, method))
}

fn find_narrowest_enclosing_impl_index(
    impls: &[V2TraitImplRecord],
    file_path: &str,
    line: u32,
) -> Option<usize> {
    impls
        .iter()
        .enumerate()
        .filter(|(_, imp)| {
            imp.impl_kind != V2ImplKind::MacroExpanded
                && imp.file_path == file_path
                && imp.line_start > 0
                && imp.line_start <= line
                && line <= imp.line_end
        })
        .min_by_key(|(_, imp)| imp.line_end.saturating_sub(imp.line_start))
        .map(|(idx, _)| idx)
}

fn is_compiler_verified_edge(edge: &V2SemanticEdgeRecord) -> bool {
    matches!(
        edge.evidence_source,
        EvidenceProvenanceKind::RustcThir | EvidenceProvenanceKind::RustcMir
    )
}

type ImplSpanAndMethods = (u32, u32, std::collections::BTreeSet<String>);

/// Extract compiler-verified trait impl records directly from explicit `<impl Trait for Type>`
/// DefPaths when present in edges.
pub fn extract_thir_trait_impls(edges: &[V2SemanticEdgeRecord]) -> Vec<V2TraitImplRecord> {
    let mut grouped: std::collections::BTreeMap<(String, String, String), ImplSpanAndMethods> =
        std::collections::BTreeMap::new();

    for edge in edges {
        let Some(impl_start) = edge.owner.find("<impl ") else {
            continue;
        };
        let rest = &edge.owner[impl_start + 6..];
        let Some(impl_end) = rest.find('>') else {
            continue;
        };
        let inner = &rest[..impl_end];
        let Some((trait_part, type_part)) = inner.split_once(" for ") else {
            continue;
        };
        let trait_name = trait_part.trim().to_string();
        let impl_type = type_part.trim().to_string();
        if trait_name.is_empty() || impl_type.is_empty() {
            continue;
        }
        let after = rest[impl_end + 1..].trim_start_matches("::");
        let method_name = after.split("::").next().unwrap_or("").trim().to_string();
        let key = (trait_name, impl_type, edge.span.relative_file_path.clone());
        let line_s = edge.span.line_columns[0];
        let line_e = edge.span.line_columns[2].max(line_s);
        let entry = grouped
            .entry(key)
            .or_insert_with(|| (line_s, line_e, std::collections::BTreeSet::new()));
        if line_s > 0 && (entry.0 == 0 || line_s < entry.0) {
            entry.0 = line_s;
        }
        if line_e > entry.1 {
            entry.1 = line_e;
        }
        if !method_name.is_empty() && !method_name.starts_with('{') {
            entry.2.insert(method_name);
        }
    }

    grouped
        .into_iter()
        .map(
            |((trait_name, impl_type, file_path), (line_start, line_end, methods))| {
                let impl_header = format!("impl {trait_name} for {impl_type}");
                V2TraitImplRecord {
                    trait_name,
                    impl_type,
                    impl_kind: V2ImplKind::Trait,
                    impl_header,
                    file_path,
                    line_start,
                    line_end: line_end.max(line_start),
                    overridden_methods: methods.into_iter().collect(),
                    inherited_default_methods: Vec::new(),
                    default_methods_status: V2DefaultMethodsStatus::NotApplicable,
                    evidence_source: "rustc_thir_verified".to_string(),
                    impl_def_path: None,
                    impl_generics: String::new(),
                    where_clause: String::new(),
                    is_blanket: false,
                }
            },
        )
        .collect()
}

const MACRO_TEMPLATE_EVIDENCE: &str = "source_macro_template";

/// Split an impl header into its generic parameter list (`<T: AsRef<[u8]>>`) and where clause.
fn parse_impl_header_generics(impl_header: &str) -> (String, String) {
    let head = impl_header.trim();
    let head = head.strip_prefix("unsafe ").unwrap_or(head).trim();
    let after_impl = head.strip_prefix("impl").unwrap_or(head).trim_start();
    let after_generics = strip_leading_generic_params(after_impl);
    let generics = if after_impl.starts_with('<') && after_generics.len() < after_impl.len() {
        after_impl[..after_impl.len() - after_generics.len()]
            .trim()
            .to_string()
    } else {
        String::new()
    };
    let where_clause = after_generics
        .split_once(" where ")
        .map(|(_, rest)| {
            rest.split('{')
                .next()
                .unwrap_or(rest)
                .trim()
                .trim_end_matches(',')
                .trim()
                .to_string()
        })
        .unwrap_or_default();
    (generics, where_clause)
}

/// `impl<T: Bound> Trait for T` (optionally `&T` / `&mut T`) is a blanket impl.
fn is_blanket_impl_self_type(impl_type: &str, impl_generics: &str) -> bool {
    let self_ty = impl_type.trim().trim_start_matches('&').trim();
    let self_ty = self_ty.strip_prefix("mut ").unwrap_or(self_ty).trim();
    let Some(inner) = impl_generics
        .trim()
        .strip_prefix('<')
        .and_then(|s| s.strip_suffix('>'))
    else {
        return false;
    };
    let mut depth = 0i32;
    let mut current = String::new();
    let mut params: Vec<String> = Vec::new();
    for ch in inner.chars() {
        match ch {
            '<' | '(' | '[' => depth += 1,
            '>' | ')' | ']' => depth -= 1,
            ',' if depth <= 0 => {
                params.push(std::mem::take(&mut current));
                continue;
            }
            _ => {}
        }
        current.push(ch);
    }
    params.push(current);
    params.iter().any(|param| {
        let p = param.trim();
        if p.starts_with('\'') || p.starts_with("const ") {
            return false;
        }
        let name = p.split([':', '=']).next().unwrap_or("").trim();
        !name.is_empty() && name == self_ty
    })
}

/// MIR owner of the form `<impl at FILE:L1:C1: L2:C2>::method`.
struct MirImplAtSpan {
    edge_file: String,
    edge_line: u32,
    header_line: u32,
    header_col: u32,
    header_end_line: u32,
    header_end_col: u32,
    method: String,
}

fn parse_mir_impl_at_owner(edge: &V2SemanticEdgeRecord) -> Option<MirImplAtSpan> {
    let rest = edge.owner.strip_prefix("<impl at ")?;
    let (span, after) = rest.split_once(">::")?;
    let (start, end) = span.rsplit_once(": ")?;
    let mut start_rev = start.rsplitn(3, ':');
    let header_col: u32 = start_rev.next()?.trim().parse().ok()?;
    let header_line: u32 = start_rev.next()?.trim().parse().ok()?;
    let span_file = start_rev.next()?.trim().replace('\\', "/");
    let (end_line, end_col) = end.split_once(':')?;
    let header_end_line: u32 = end_line.trim().parse().ok()?;
    let header_end_col: u32 = end_col.trim().parse().ok()?;
    let edge_file = edge.span.relative_file_path.clone();
    if !(file_path_matches_suffix(&span_file, &edge_file)
        || file_path_matches_suffix(&edge_file, &span_file))
    {
        return None;
    }
    let method = after.split("::").next().unwrap_or("").trim().to_string();
    Some(MirImplAtSpan {
        edge_file,
        edge_line: edge.span.line_columns[0],
        header_line,
        header_col,
        header_end_line: header_end_line.max(header_line),
        header_end_col,
        method,
    })
}

struct RecoveredImplIdentity {
    trait_name: String,
    impl_type: String,
    impl_header: String,
    line_start: u32,
    line_end: u32,
    impl_generics: String,
    where_clause: String,
}

/// `#[derive(Trait)]` expansions: the MIR impl span points at the trait name inside the derive
/// attribute, and the self type is the next `struct`/`enum`/`union` item.
fn recover_derive_impl_identity(
    lines: &[&str],
    span: &MirImplAtSpan,
) -> Option<RecoveredImplIdentity> {
    if span.header_line == 0 || span.header_line != span.header_end_line {
        return None;
    }
    let line_idx = (span.header_line - 1) as usize;
    let line = lines.get(line_idx)?;
    if !line.contains("derive") {
        return None;
    }
    let start = (span.header_col as usize).checked_sub(1)?;
    let end = (span.header_end_col as usize).checked_sub(1)?;
    let trait_name = line.get(start..end)?.trim();
    if trait_name.is_empty()
        || !trait_name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == ':')
    {
        return None;
    }
    let impl_type = lines.iter().skip(line_idx).take(40).find_map(|l| {
        let t = strip_visibility_prefix(l.trim());
        ["struct ", "enum ", "union "].iter().find_map(|kw| {
            let rest = t.strip_prefix(kw)?;
            let name: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            (!name.is_empty()).then_some(name)
        })
    })?;
    Some(RecoveredImplIdentity {
        impl_header: format!("impl {trait_name} for {impl_type}"),
        trait_name: trait_name.to_string(),
        impl_type,
        line_start: span.header_line,
        line_end: span.header_line,
        impl_generics: String::new(),
        where_clause: String::new(),
    })
}

/// Narrowest macro-expanded record with a recovered source identity whose span encloses `line`.
fn find_enclosing_macro_identity_index(
    records: &[V2TraitImplRecord],
    file_path: &str,
    line: u32,
) -> Option<usize> {
    records
        .iter()
        .enumerate()
        .filter(|(_, r)| {
            r.impl_kind == V2ImplKind::MacroExpanded
                && r.file_path == file_path
                && (r.evidence_source == MACRO_TEMPLATE_EVIDENCE || !r.trait_name.is_empty())
                && !r.impl_type.starts_with("{impl#")
                && r.line_start > 0
                && r.line_start <= line
                && line <= r.line_end
        })
        .min_by_key(|(_, r)| {
            (
                r.line_end.saturating_sub(r.line_start),
                r.evidence_source != MACRO_TEMPLATE_EVIDENCE,
            )
        })
        .map(|(idx, _)| idx)
}

/// Numeric ordering for `{impl#N}` so `{impl#10}` sorts after `{impl#9}`.
fn impl_ordinal_sort_key(impl_def_path: Option<&str>) -> (u64, String) {
    let raw = impl_def_path.unwrap_or("");
    let ordinal = raw
        .strip_prefix("{impl#")
        .and_then(|s| s.strip_suffix('}'))
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    (ordinal, raw.to_string())
}

/// Materialize span-resolved trait, inherent, and macro-expanded impls (`REQ-RUST-234.1`).
pub fn materialize_workspace_trait_impls(
    workspace_root: &Path,
    edges: &[V2SemanticEdgeRecord],
    ra_symbols: &[V2RaSymbolRecord],
    ra_references: &[V2RaReferenceRecord],
) -> Vec<V2TraitImplRecord> {
    let mut records: Vec<V2TraitImplRecord> = Vec::new();
    let mut seen_literal: std::collections::HashSet<(String, usize)> =
        std::collections::HashSet::new();
    let mut file_cache: std::collections::HashMap<String, String> =
        std::collections::HashMap::new();

    let mut trait_defaults_by_short: std::collections::HashMap<String, Vec<String>> =
        std::collections::HashMap::new();
    for sym in ra_symbols {
        if sym.symbol_kind.eq_ignore_ascii_case("trait")
            && let (Some(def_file), Some(def_line)) = (&sym.def_file, sym.def_line)
        {
            let content = file_cache.entry(def_file.clone()).or_insert_with(|| {
                std::fs::read_to_string(workspace_root.join(def_file)).unwrap_or_default()
            });
            let lines: Vec<&str> = content.lines().collect();
            let line_idx = def_line.saturating_sub(1) as usize;
            let def_src = lines.get(line_idx).copied().unwrap_or("").trim();
            if !def_src.contains("trait ") {
                continue;
            }
            let defaults = extract_default_methods_from_trait(&lines, line_idx);
            let entry = trait_defaults_by_short
                .entry(sym.symbol_short.clone())
                .or_default();
            for d in defaults {
                if !entry.contains(&d) {
                    entry.push(d);
                }
            }
        }
    }

    // Collect every workspace .rs file seen in RA refs or compiler edges (covers #[cfg(feature)] files too)
    let mut candidate_files: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for r in ra_references {
        if !r.file_path.is_empty() {
            candidate_files.insert(r.file_path.clone());
        }
    }
    for e in edges {
        if !e.span.relative_file_path.is_empty() {
            candidate_files.insert(e.span.relative_file_path.clone());
        }
    }

    for file_path in candidate_files {
        let content = file_cache.entry(file_path.clone()).or_insert_with(|| {
            std::fs::read_to_string(workspace_root.join(&file_path)).unwrap_or_default()
        });
        let lines: Vec<&str> = content.lines().collect();
        for (idx, line) in lines.iter().enumerate() {
            let trimmed = line.trim();
            let is_impl_header = trimmed.starts_with("impl ")
                || trimmed.starts_with("impl<")
                || trimmed.starts_with("unsafe impl ")
                || trimmed.starts_with("unsafe impl<");
            if !is_impl_header || !seen_literal.insert((file_path.clone(), idx)) {
                continue;
            }
            let (impl_header, line_end, overridden_methods) =
                extract_impl_block_with_span(&lines, idx);
            let (impl_kind, trait_name, impl_type) = parse_impl_header_parts(&impl_header);
            if impl_type.is_empty() && trait_name.is_empty() {
                continue;
            }
            let (impl_generics, where_clause) = parse_impl_header_generics(&impl_header);
            if impl_header.contains('$') {
                // `macro_rules!` impl template: keep its source identity (trait, header line,
                // self-type template such as `[u8; $len]`) so `{impl#N}` expansions can adopt it
                records.push(V2TraitImplRecord {
                    trait_name,
                    impl_type,
                    impl_kind: V2ImplKind::MacroExpanded,
                    impl_header,
                    file_path: file_path.clone(),
                    line_start: (idx + 1) as u32,
                    line_end,
                    overridden_methods,
                    inherited_default_methods: Vec::new(),
                    default_methods_status: V2DefaultMethodsStatus::NotApplicable,
                    evidence_source: MACRO_TEMPLATE_EVIDENCE.to_string(),
                    impl_def_path: None,
                    impl_generics,
                    where_clause,
                    is_blanket: false,
                });
                continue;
            }
            let is_blanket = is_blanket_impl_self_type(&impl_type, &impl_generics);
            let (inherited_default_methods, default_methods_status) = match impl_kind {
                V2ImplKind::Inherent | V2ImplKind::MacroExpanded => {
                    (Vec::new(), V2DefaultMethodsStatus::NotApplicable)
                }
                V2ImplKind::Trait => {
                    let trait_short = extract_short_symbol_name(&trait_name);
                    if let Some(defaults) = trait_defaults_by_short
                        .get(&trait_name)
                        .or_else(|| trait_defaults_by_short.get(&trait_short))
                    {
                        let inh: Vec<String> = defaults
                            .iter()
                            .filter(|m| !overridden_methods.contains(m))
                            .cloned()
                            .collect();
                        (inh, V2DefaultMethodsStatus::Enumerated)
                    } else {
                        (
                            Vec::new(),
                            V2DefaultMethodsStatus::ExternalTraitDefaultsNotEnumerated,
                        )
                    }
                }
            };
            records.push(V2TraitImplRecord {
                trait_name,
                impl_type,
                impl_kind,
                impl_header,
                file_path: file_path.clone(),
                line_start: (idx + 1) as u32,
                line_end,
                overridden_methods,
                inherited_default_methods,
                default_methods_status,
                evidence_source: "ra_lsif_source_scan".to_string(),
                impl_def_path: None,
                impl_generics,
                where_clause,
                is_blanket,
            });
        }
    }

    // Cross-verify literal impls via narrowest enclosing span, and collect macro-expanded {impl#N} rows
    let mut macro_grouped: std::collections::BTreeMap<
        (String, String),
        (u32, u32, std::collections::BTreeSet<String>),
    > = std::collections::BTreeMap::new();

    for edge in edges {
        if !is_compiler_verified_edge(edge) {
            continue;
        }
        let edge_line = edge.span.line_columns[0];
        let edge_line_end = edge.span.line_columns[2].max(edge_line);
        if let Some(matched_idx) =
            find_narrowest_enclosing_impl_index(&records, &edge.span.relative_file_path, edge_line)
        {
            records[matched_idx].evidence_source = "rustc_thir_verified".to_string();
        } else if let Some((impl_id, method)) = extract_compiler_impl_id_and_method(&edge.owner) {
            let key = (edge.span.relative_file_path.clone(), impl_id);
            let entry = macro_grouped
                .entry(key)
                .or_insert_with(|| (edge_line, edge_line_end, std::collections::BTreeSet::new()));
            if edge_line > 0 && (entry.0 == 0 || edge_line < entry.0) {
                entry.0 = edge_line;
            }
            if edge_line_end > entry.1 {
                entry.1 = edge_line_end;
            }
            if !method.is_empty() && !method.starts_with('{') {
                entry.2.insert(method);
            }
        }
    }

    // Recover macro/derive impl identity from macro source templates + MIR `<impl at ..>` spans
    // (`REQ-RUST-255.1 A`); only truly unresolvable expansions stay anonymous.
    let mir_impl_spans: Vec<MirImplAtSpan> =
        edges.iter().filter_map(parse_mir_impl_at_owner).collect();
    let mut adopted_templates: std::collections::BTreeSet<usize> =
        std::collections::BTreeSet::new();
    let mut recovered: Vec<V2TraitImplRecord> = Vec::new();
    for ((file_path, impl_id), (line_start, line_end, methods)) in macro_grouped {
        let header_span = mir_impl_spans.iter().find(|span| {
            span.edge_file == file_path
                && methods.contains(&span.method)
                && ((line_start <= span.edge_line && span.edge_line <= line_end)
                    || (span.header_line <= line_start && line_start <= span.header_end_line))
        });
        let template_idx = header_span
            .and_then(|span| {
                records.iter().position(|r| {
                    r.evidence_source == MACRO_TEMPLATE_EVIDENCE
                        && r.file_path == file_path
                        && r.line_start == span.header_line
                })
            })
            .or_else(|| find_enclosing_macro_identity_index(&records, &file_path, line_start));
        let identity = if let Some(idx) = template_idx {
            adopted_templates.insert(idx);
            let t = &records[idx];
            Some(RecoveredImplIdentity {
                trait_name: t.trait_name.clone(),
                impl_type: t.impl_type.clone(),
                impl_header: t.impl_header.clone(),
                line_start: t.line_start,
                line_end: t.line_end,
                impl_generics: t.impl_generics.clone(),
                where_clause: t.where_clause.clone(),
            })
        } else {
            header_span.and_then(|span| {
                let content = file_cache.get(&file_path)?;
                let lines: Vec<&str> = content.lines().collect();
                recover_derive_impl_identity(&lines, span)
            })
        };
        let methods: Vec<String> = methods.into_iter().collect();
        recovered.push(match identity {
            Some(id) => V2TraitImplRecord {
                trait_name: id.trait_name,
                impl_type: id.impl_type,
                impl_kind: V2ImplKind::MacroExpanded,
                impl_header: id.impl_header,
                file_path,
                line_start: id.line_start,
                line_end: id.line_end.max(id.line_start),
                overridden_methods: methods,
                inherited_default_methods: Vec::new(),
                default_methods_status: V2DefaultMethodsStatus::NotApplicable,
                evidence_source: "rustc_thir_macro_impl".to_string(),
                impl_def_path: Some(impl_id),
                impl_generics: id.impl_generics,
                where_clause: id.where_clause,
                is_blanket: false,
            },
            None => V2TraitImplRecord {
                trait_name: String::new(),
                impl_type: impl_id.clone(),
                impl_kind: V2ImplKind::MacroExpanded,
                impl_header: format!("macro-expanded {impl_id} at {file_path}:{line_start}"),
                file_path,
                line_start,
                line_end: line_end.max(line_start),
                overridden_methods: methods,
                inherited_default_methods: Vec::new(),
                default_methods_status: V2DefaultMethodsStatus::NotApplicable,
                evidence_source: "rustc_thir_macro_impl".to_string(),
                impl_def_path: Some(impl_id),
                impl_generics: String::new(),
                where_clause: String::new(),
                is_blanket: false,
            },
        });
    }
    // A template with compiler-verified expansions is represented by those expansions
    for idx in adopted_templates.into_iter().rev() {
        records.remove(idx);
    }
    records.extend(recovered);

    // Include any explicit `<impl Trait for Type>` THIR records not already covered by a literal span
    for explicit in extract_thir_trait_impls(edges) {
        let already = records.iter().any(|r| {
            r.file_path == explicit.file_path
                && r.trait_name == explicit.trait_name
                && r.impl_type == explicit.impl_type
        });
        if !already {
            records.push(explicit);
        }
    }

    records.sort_by(|a, b| {
        a.file_path
            .cmp(&b.file_path)
            .then_with(|| a.line_start.cmp(&b.line_start))
            .then_with(|| a.impl_type.cmp(&b.impl_type))
            .then_with(|| {
                impl_ordinal_sort_key(a.impl_def_path.as_deref())
                    .cmp(&impl_ordinal_sort_key(b.impl_def_path.as_deref()))
            })
    });
    records
}

/// Unified read-only offline context card for `parseltongue inspect <SYMBOL_OR_FILE> [--file PATH]`.
pub fn execute_unified_symbol_inspect(
    db_path: &Path,
    workspace_root: &Path,
    query: &str,
    file_filter: Option<&str>,
) -> Result<Value, V2StoreQueryError> {
    let opts = V2QueryOptions {
        file_filter: file_filter.map(str::to_string),
        ..V2QueryOptions::default()
    };
    execute_unified_symbol_inspect_with_options(db_path, workspace_root, query, &opts)
}

/// Validate a `parseltongue cbm <TOOL>` subcommand against CBM 0.12.1 tools.
pub fn validate_cbm_tool_name(tool: &str) -> Result<(), String> {
    const VALID_CBM_TOOLS: &[&str] = &[
        "list_projects",
        "index_repository",
        "search_graph",
        "search_code",
        "trace_path",
        "get_code_snippet",
        "get_architecture",
        "query_graph",
        "get_graph_schema",
        "index_status",
        "detect_changes",
        "manage_adr",
        "--help",
        "-h",
        "--version",
        "-V",
    ];
    if VALID_CBM_TOOLS.contains(&tool) {
        Ok(())
    } else {
        Err(format!(
            "unknown CBM tool '{tool}'. Valid codebase-memory-mcp tools: list_projects, index_repository, search_graph (--name-pattern), search_code (--pattern), trace_path (--function-name --direction --mode), get_code_snippet (--qualified-name), get_architecture, query_graph, get_graph_schema, index_status, detect_changes, manage_adr"
        ))
    }
}

fn strip_rust_comments_for_barrel_check(source: &str) -> String {
    let bytes = source.as_bytes();
    let mut out = String::with_capacity(source.len());
    let mut i = 0usize;
    let mut block_depth = 0usize;
    while i < bytes.len() {
        if block_depth > 0 {
            if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
                block_depth += 1;
                i += 2;
            } else if i + 1 < bytes.len() && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                block_depth -= 1;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            block_depth = 1;
            i += 2;
            continue;
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

fn strip_leading_attributes(mut stmt: &str) -> &str {
    loop {
        stmt = stmt.trim_start();
        if let Some(after_hash) = stmt.strip_prefix("#!") {
            if let Some(end) = after_hash.find(']') {
                stmt = &after_hash[end + 1..];
                continue;
            }
        } else if let Some(after_hash) = stmt.strip_prefix('#')
            && after_hash.starts_with('[')
            && let Some(end) = after_hash.find(']')
        {
            stmt = &after_hash[end + 1..];
            continue;
        }
        break;
    }
    stmt.trim()
}

fn strip_visibility_prefix(stmt: &str) -> &str {
    let trimmed = stmt.trim_start();
    if let Some(after_pub) = trimmed.strip_prefix("pub") {
        if let Some(after_paren) = after_pub.trim_start().strip_prefix('(')
            && let Some(close) = after_paren.find(')')
        {
            return after_paren[close + 1..].trim_start();
        }
        if after_pub.starts_with(char::is_whitespace) {
            return after_pub.trim_start();
        }
    }
    trimmed
}

/// Return true if a Rust source file consists solely of re-export/module/type-alias declarations
/// with no executable `fn` or `impl` items (`REQ-RUST-243.1`).
pub fn is_pure_reexport_barrel_file(source: &str) -> bool {
    let cleaned = strip_rust_comments_for_barrel_check(source);
    let mut saw_decl = false;
    for raw_stmt in cleaned.split(';') {
        let stmt = strip_leading_attributes(raw_stmt);
        if stmt.is_empty() {
            continue;
        }
        let body = strip_visibility_prefix(stmt);
        let is_barrel_decl = body.starts_with("mod ")
            || body.starts_with("use ")
            || body.starts_with("extern crate ")
            || body.starts_with("type ")
            || (body.starts_with("const ") && !body.starts_with("const fn "));
        if !is_barrel_decl {
            return false;
        }
        // Inline `mod foo { ... }` with a body is not a pure re-export barrel declaration
        if body.starts_with("mod ") && body.contains('{') {
            return false;
        }
        saw_decl = true;
    }
    saw_decl
}

fn parse_thir_span_line_range(span_str: &str) -> Option<(String, u32, u32)> {
    let before_ctx = span_str.split(" (#").next().unwrap_or(span_str).trim();
    let (start_part, end_part) = before_ctx.split_once(": ")?;
    let mut start_rev = start_part.rsplitn(3, ':');
    let _start_col: u32 = start_rev.next()?.trim().parse().ok()?;
    let start_line: u32 = start_rev.next()?.trim().parse().ok()?;
    let file_path = start_rev.next()?.trim().replace('\\', "/");
    let end_line: u32 = end_part.split(':').next()?.trim().parse().ok()?;
    if file_path.is_empty() || file_path.contains("no-location") {
        return None;
    }
    Some((file_path, start_line, end_line.max(start_line)))
}

/// Parse `{impl#N}::method` item headers (including zero-call bodies) from `-Zunpretty=thir-flat` (`REQ-RUST-244.1`).
pub fn parse_thir_impl_items(raw_thir: &str) -> Vec<parseltongue_core_row_types::V2ThirImplItem> {
    let mut items = Vec::new();
    let mut pending_owner: Option<String> = None;

    for line in raw_thir.lines() {
        let trimmed = line.trim();
        if line.starts_with("DefId(")
            && line.ends_with("):")
            && let Some((_, rest)) = line.split_once(" ~ ")
            && let Some(owner) = rest.strip_suffix("):")
        {
            pending_owner = if owner.contains("::{impl#") {
                Some(owner.to_string())
            } else {
                None
            };
            continue;
        }
        if let Some(ref owner) = pending_owner
            && let Some(span_raw) = trimmed.strip_prefix("span: ")
            && let Some((file_path, line_start, line_end)) =
                parse_thir_span_line_range(span_raw.trim_end_matches(','))
        {
            items.push(parseltongue_core_row_types::V2ThirImplItem {
                owner: owner.clone(),
                file_path,
                line_start,
                line_end,
            });
            pending_owner = None;
        }
    }
    items
}

/// Merge zero-call macro-expanded `{impl#N}` items into `v2_trait_impls` without duplicating existing rows (`REQ-RUST-244.1`).
pub fn merge_zero_call_macro_impls(
    records: &mut Vec<V2TraitImplRecord>,
    thir_items: &[parseltongue_core_row_types::V2ThirImplItem],
) {
    let mut grouped: std::collections::BTreeMap<(String, String), ImplSpanAndMethods> =
        std::collections::BTreeMap::new();

    for item in thir_items {
        if find_narrowest_enclosing_impl_index(records, &item.file_path, item.line_start).is_some()
        {
            continue;
        }
        let Some((impl_id, method)) = extract_compiler_impl_id_and_method(&item.owner) else {
            continue;
        };
        let entry = grouped
            .entry((item.file_path.clone(), impl_id))
            .or_insert_with(|| {
                (
                    item.line_start,
                    item.line_end,
                    std::collections::BTreeSet::new(),
                )
            });
        if item.line_start > 0 && (entry.0 == 0 || item.line_start < entry.0) {
            entry.0 = item.line_start;
        }
        if item.line_end > entry.1 {
            entry.1 = item.line_end;
        }
        if !method.is_empty() && !method.starts_with('{') {
            entry.2.insert(method);
        }
    }

    for ((file_path, impl_id), (line_start, line_end, methods)) in grouped {
        if let Some(existing) = records.iter_mut().find(|r| {
            r.impl_kind == V2ImplKind::MacroExpanded
                && r.file_path == file_path
                && (r.impl_def_path.as_deref() == Some(impl_id.as_str()) || r.impl_type == impl_id)
        }) {
            for m in methods {
                if !existing.overridden_methods.contains(&m) {
                    existing.overridden_methods.push(m);
                }
            }
            existing.overridden_methods.sort();
            continue;
        }
        // Adopt the source identity of the enclosing macro template / sibling expansion
        if let Some(idx) = find_enclosing_macro_identity_index(records, &file_path, line_start) {
            if records[idx].evidence_source == MACRO_TEMPLATE_EVIDENCE {
                let template = &mut records[idx];
                template.evidence_source = "rustc_thir_macro_impl".to_string();
                template.impl_def_path = Some(impl_id);
                for m in methods {
                    if !template.overridden_methods.contains(&m) {
                        template.overridden_methods.push(m);
                    }
                }
                template.overridden_methods.sort();
            } else {
                let mut sibling = records[idx].clone();
                sibling.impl_def_path = Some(impl_id);
                sibling.overridden_methods = methods.into_iter().collect();
                sibling.evidence_source = "rustc_thir_macro_impl".to_string();
                records.push(sibling);
            }
            continue;
        }
        records.push(V2TraitImplRecord {
            trait_name: String::new(),
            impl_type: impl_id.clone(),
            impl_kind: V2ImplKind::MacroExpanded,
            impl_header: format!("macro-expanded {impl_id} at {file_path}:{line_start}"),
            file_path,
            line_start,
            line_end: line_end.max(line_start),
            overridden_methods: methods.into_iter().collect(),
            inherited_default_methods: Vec::new(),
            default_methods_status: V2DefaultMethodsStatus::NotApplicable,
            evidence_source: "rustc_thir_macro_impl".to_string(),
            impl_def_path: Some(impl_id),
            impl_generics: String::new(),
            where_clause: String::new(),
            is_blanket: false,
        });
    }
}

/// Build the `sop_reminder` and 5–6 repo-aware `example_queries` payload (`REQ-RUST-240.1`).
pub fn build_cli_guidance_payload(
    available_features: &[String],
    inactive_code_files: &[String],
    symbol_hint: Option<&str>,
    file_hint: Option<&str>,
) -> parseltongue_core_row_types::CliGuidancePayload {
    let sym = symbol_hint
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("MyType");
    let sym_sql = sym.replace('\'', "''");

    let mut example_queries = Vec::with_capacity(6);
    if let Some(first_feat) = available_features.first() {
        let feat_arg = if !inactive_code_files.is_empty() && available_features.len() > 1 {
            available_features
                .iter()
                .take(3)
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join(",")
        } else {
            first_feat.clone()
        };
        example_queries.push(format!(
            "parseltongue index_workspace_code_graph --features {feat_arg} ."
        ));
    }

    let inspect_cmd = match file_hint.map(str::trim).filter(|s| !s.is_empty()) {
        Some(path) => format!("parseltongue inspect_symbol_full_context {sym} --file {path} ."),
        None => format!("parseltongue inspect_symbol_full_context {sym} ."),
    };
    example_queries.push(inspect_cmd);

    example_queries.push(format!(
        "parseltongue run_readonly_sql_query \"SELECT trait_name, impl_type, impl_kind, overridden_methods_json, inherited_default_methods_json FROM v2_trait_impls WHERE impl_type LIKE '%{sym_sql}%' LIMIT 20\" ."
    ));
    example_queries.push(
        "parseltongue run_readonly_sql_query \"SELECT owner, relation, target_short, file_path, line_start FROM v2_mir_control_flow WHERE relation IN ('implicit_try','implicit_drop','unwind_cleanup','live_guard_at_call','negative_guard_released_before_call','vtable_unsize') LIMIT 20\" .".to_string(),
    );
    example_queries.push(
        "parseltongue run_readonly_sql_query \"SELECT file_path, line_start, severity, code, message, evidence_source FROM v2_diagnostics ORDER BY severity, file_path, line_start LIMIT 20\" .".to_string(),
    );
    example_queries.push(format!(
        "parseltongue run_readonly_sql_query \"SELECT owner, target_short, file_path, line_start FROM v2_call_edges WHERE target_short = '{sym_sql}' LIMIT 20\" ."
    ));

    parseltongue_core_row_types::CliGuidancePayload {
        sop_reminder: "Run `parseltongue show_agent_operating_guide` (or invoke the `parseltongue-rust-navigation` skill; install via `parseltongue show_agent_operating_guide --install`) for the full 6-table workflow.".to_string(),
        example_queries,
    }
}

/// Shared options for v2.1.0 focused query verbs and bounded `inspect` (`REQ-RUST-253.1`).
#[derive(Clone, Debug)]
pub struct V2QueryOptions {
    pub file_filter: Option<String>,
    pub limit: usize,
    pub include_deps: bool,
    pub full: bool,
    pub sections: Option<Vec<String>>,
    pub max_bytes: usize,
    pub kind_filter: Option<String>,
    pub severity_filter: Option<String>,
    pub include_inactive: bool,
    pub feature_filter: Option<String>,
    pub internal_only: bool,
}

impl Default for V2QueryOptions {
    fn default() -> Self {
        Self {
            file_filter: None,
            limit: 5,
            include_deps: false,
            full: false,
            sections: None,
            max_bytes: 8192,
            kind_filter: None,
            severity_filter: None,
            include_inactive: false,
            feature_filter: None,
            internal_only: false,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// v2.1.0 focused agent query API (`REQ-RUST-253.1` .. `REQ-RUST-257.1`)
// ---------------------------------------------------------------------------------------------

const CALL_RELATIONS_SQL: &str = "('direct_fn_def', 'indirect_fn_ptr', 'other_callable')";
const EDGE_COLUMNS_SQL: &str = "crate_name, secondary_type, build_config, relation, owner, target, file_path, line_start, col_start, line_end, col_end, \
     evidence_source, detail_label, guard_types_json, basic_block, local_slot";

/// `limit == 0` means "unbounded" for every focused verb.
fn effective_row_limit(limit: usize) -> usize {
    if limit == 0 { usize::MAX } else { limit }
}

/// Run a read-only query and return each row as a JSON object. Missing tables/columns
/// (older snapshots) yield an empty result instead of an error.
fn fetch_json_rows(conn: &Connection, sql: &str, params: &[String]) -> Vec<Map<String, Value>> {
    let Ok(mut stmt) = conn.prepare(sql) else {
        return Vec::new();
    };
    let Ok(mut rows) = stmt.query(duckdb::params_from_iter(params.iter())) else {
        return Vec::new();
    };
    let col_count = rows.as_ref().map_or(0, duckdb::Statement::column_count);
    let columns: Vec<String> = (0..col_count)
        .map(|idx| {
            rows.as_ref()
                .and_then(|s| s.column_name(idx).ok())
                .cloned()
                .unwrap_or_else(|| format!("col_{idx}"))
        })
        .collect();
    let mut out = Vec::new();
    while let Ok(Some(row)) = rows.next() {
        let mut obj = Map::with_capacity(columns.len());
        for (idx, col_name) in columns.iter().enumerate() {
            let cell = row
                .get_ref(idx)
                .map(value_ref_to_json)
                .unwrap_or(Value::Null);
            obj.insert(col_name.clone(), cell);
        }
        out.push(obj);
    }
    out
}

fn count_sql_rows(conn: &Connection, sql: &str, params: &[String]) -> u64 {
    fetch_json_rows(conn, sql, params)
        .first()
        .and_then(|row| row.values().next().and_then(Value::as_u64))
        .unwrap_or(0)
}

fn row_str<'a>(row: &'a Map<String, Value>, key: &str) -> &'a str {
    row.get(key).and_then(Value::as_str).unwrap_or("")
}

fn row_i64(row: &Map<String, Value>, key: &str) -> i64 {
    row.get(key).and_then(Value::as_i64).unwrap_or(0)
}

fn is_file_like_query(trimmed: &str) -> bool {
    trimmed.ends_with(".rs") || trimmed.contains('/')
}

/// SQL predicate matching a normalized path suffix bound as `?1` on a path-component boundary.
fn sql_file_suffix_predicate(column: &str) -> String {
    format!("({column} = ?1 OR {column} LIKE '%/' || ?1)")
}

fn paths_refer_to_same_file(a: &str, b: &str) -> bool {
    file_path_matches_suffix(a, b) || file_path_matches_suffix(b, a)
}

fn serialized_json_len(value: &Value) -> usize {
    serde_json::to_string(value).map_or(0, |s| s.len())
}

// ----- path matching ---------------------------------------------------------------------------

/// Remove every balanced `<...>` generic argument group from a rustc/RA path.
fn strip_all_generic_args(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut depth = 0usize;
    let mut prev = '\0';
    for ch in raw.chars() {
        match ch {
            '<' => depth += 1,
            '>' if prev != '-' && depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
        prev = ch;
    }
    out
}

fn split_item_path_segments(raw: &str) -> Vec<String> {
    let clean = parseltongue_core_row_types::strip_crate_disambiguator(raw);
    let mut segments: Vec<String> = strip_all_generic_args(&clean)
        .split("::")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && s != "impl")
        .collect();
    // Some LSIF producers include the library target between crate and module.
    if segments.len() > 2 && segments[1] == "lib" {
        segments.remove(1);
    }
    while segments.len() > 1
        && segments
            .last()
            .is_some_and(|s| s.starts_with("{closure") || s.starts_with("{constant"))
    {
        segments.pop();
    }
    segments
}

/// Candidate item paths for a rustc owner/target: `<Self as Trait>::m` yields both
/// `Trait::m` and `Self::m`; plain paths yield themselves.
fn candidate_item_paths(raw: &str) -> Vec<Vec<String>> {
    let trimmed = raw.trim();
    if let Some(body) = trimmed.strip_prefix('<') {
        let mut depth = 1usize;
        let mut close_idx = None;
        let mut prev = '\0';
        for (idx, ch) in body.char_indices() {
            match ch {
                '<' => depth += 1,
                '>' if prev != '-' => {
                    depth -= 1;
                    if depth == 0 {
                        close_idx = Some(idx);
                        break;
                    }
                }
                _ => {}
            }
            prev = ch;
        }
        if let Some(idx) = close_idx {
            let inner = &body[..idx];
            let rest = &body[idx + 1..];
            if let Some((self_ty, trait_path)) = inner.split_once(" as ") {
                return vec![
                    split_item_path_segments(&format!("{trait_path}{rest}")),
                    split_item_path_segments(&format!("{self_ty}{rest}")),
                ];
            }
            return vec![split_item_path_segments(&format!("{inner}{rest}"))];
        }
    }
    vec![split_item_path_segments(trimmed)]
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ItemPathMatch {
    /// The path IS the queried item.
    Direct,
    /// The queried item is the parent of the final segment (trait/type -> member method).
    Member,
}

fn match_query_segments(segments: &[String], query: &[String]) -> Option<ItemPathMatch> {
    let (n, k) = (segments.len(), query.len());
    if k == 0 || n < k {
        return None;
    }
    if segments[n - k..] == *query {
        return Some(ItemPathMatch::Direct);
    }
    if n > k && segments[n - k - 1..n - 1] == *query {
        return Some(ItemPathMatch::Member);
    }
    None
}

fn shared_prefix_len(a: &[String], b: &[String]) -> usize {
    a.iter().zip(b.iter()).take_while(|(x, y)| x == y).count()
}

fn is_type_like_symbol_kind(kind: &str) -> bool {
    let k = kind.to_ascii_lowercase();
    [
        "trait",
        "struct",
        "enum",
        "union",
        "type",
        "class",
        "interface",
    ]
    .iter()
    .any(|tok| k.contains(tok))
}

// ----- symbol resolution -----------------------------------------------------------------------

/// Resolved definition identities for a symbol query: `--file` and workspace/dependency scoping
/// are applied here, BEFORE any ranking or row limit (`REQ-RUST-254.1 D`, `REQ-RUST-255.1 D`).
struct ResolvedSymbolScope {
    query_segments: Vec<String>,
    /// Same-named method declarations, including siblings excluded by qualification.
    method_sites: Vec<(String, i64, String)>,
    /// Definitions in scope, already ranked deterministically.
    selected: Vec<Map<String, Value>>,
    /// Paths used to attribute edges to in-scope definitions.
    selected_paths: Vec<Vec<String>>,
    /// Paths of same-named definitions that are out of scope (other files / dependencies).
    excluded_paths: Vec<Vec<String>>,
    dependency_collisions: usize,
    /// `Some("definition")` when `--file` resolved a definition, `Some("edge_location")` when it
    /// fell back to filtering edge locations, `None` without `--file`.
    file_scope_mode: Option<&'static str>,
    allows_member_match: bool,
}

impl ResolvedSymbolScope {
    fn last_segment(&self) -> &str {
        self.query_segments.last().map_or("", String::as_str)
    }

    fn selected_symbol_ids(&self) -> Vec<String> {
        self.selected
            .iter()
            .map(|d| row_str(d, "symbol_id").to_string())
            .collect()
    }

    fn definition_sites(&self) -> Vec<(String, i64)> {
        self.selected
            .iter()
            .filter_map(|d| {
                let file = d.get("def_file").and_then(Value::as_str)?;
                let line = d.get("def_line").and_then(Value::as_i64)?;
                Some((file.to_string(), line))
            })
            .collect()
    }

    /// Decide whether a rustc owner/target path refers to one of the in-scope definitions.
    fn classify_item_path(&self, raw: &str) -> Option<ItemPathMatch> {
        let candidates = candidate_item_paths(raw);
        let mut best: Option<ItemPathMatch> = None;
        for cand in &candidates {
            match match_query_segments(cand, &self.query_segments) {
                Some(ItemPathMatch::Direct) => {
                    best = Some(ItemPathMatch::Direct);
                    break;
                }
                Some(ItemPathMatch::Member) if self.allows_member_match => {
                    best = Some(ItemPathMatch::Member);
                }
                _ => {}
            }
        }
        let found = best?;
        if self.excluded_paths.is_empty() {
            return Some(found);
        }
        let score = |paths: &[Vec<String>]| -> usize {
            paths
                .iter()
                .flat_map(|p| candidates.iter().map(move |c| shared_prefix_len(p, c)))
                .max()
                .unwrap_or(0)
        };
        (score(&self.selected_paths) > score(&self.excluded_paths)).then_some(found)
    }
}

fn resolve_symbol_scope(
    conn: &Connection,
    query: &str,
    opts: &V2QueryOptions,
    two_step_file: bool,
) -> ResolvedSymbolScope {
    let trimmed = query.trim();
    let query_segments = split_item_path_segments(trimmed);
    let last = query_segments.last().cloned().unwrap_or_default();
    let order = "ORDER BY CASE WHEN origin = 'workspace' THEN 0 ELSE 1 END, ref_count DESC, \
                 def_file, def_line, symbol_id";
    let mut all = fetch_json_rows(
        conn,
        &format!(
            "SELECT symbol_id, symbol_short, module_path, symbol_kind, signature, def_file, \
                    def_line, ref_count, origin
             FROM v2_ra_symbols WHERE symbol_short = ?1 {order}"
        ),
        std::slice::from_ref(&last),
    );
    if all.is_empty() {
        // Pre-v2.1.0 snapshots have no `origin` column
        all = fetch_json_rows(
            conn,
            "SELECT symbol_id, symbol_short, module_path, symbol_kind, signature, def_file, \
                    def_line, ref_count,
                    CASE WHEN def_file IS NULL THEN 'dependency' ELSE 'workspace' END AS origin
             FROM v2_ra_symbols WHERE symbol_short = ?1
             ORDER BY 9 DESC, ref_count DESC, def_file, def_line, symbol_id",
            std::slice::from_ref(&last),
        );
    }
    let method_sites = all
        .iter()
        .filter(|d| row_str(d, "symbol_kind") == "method")
        .map(|d| {
            (
                row_str(d, "def_file").to_owned(),
                row_i64(d, "def_line"),
                row_str(d, "symbol_id").to_owned(),
            )
        })
        .collect();
    if query_segments.len() > 1 {
        all.retain(|d| {
            let path = split_item_path_segments(row_str(d, "symbol_id"));
            match_query_segments(&path, &query_segments) == Some(ItemPathMatch::Direct)
        });
    }

    let is_in_origin_scope =
        |d: &Map<String, Value>| opts.include_deps || row_str(d, "origin") == "workspace";
    let dependency_collisions = all.iter().filter(|d| !is_in_origin_scope(d)).count();
    let in_file = |d: &Map<String, Value>, filter: &str| {
        d.get("def_file")
            .and_then(Value::as_str)
            .is_some_and(|fp| file_path_matches_suffix(fp, filter))
    };

    let mut file_scope_mode = None;
    let mut selected_flags: Vec<bool> = all.iter().map(is_in_origin_scope).collect();
    if let Some(filter) = opts.file_filter.as_deref() {
        let any_in_file = all
            .iter()
            .zip(&selected_flags)
            .any(|(d, sel)| *sel && in_file(d, filter));
        if any_in_file || !two_step_file {
            file_scope_mode = Some("definition");
            for (d, sel) in all.iter().zip(selected_flags.iter_mut()) {
                *sel = *sel && in_file(d, filter);
            }
        } else {
            file_scope_mode = Some("edge_location");
        }
    }

    let mut selected = Vec::new();
    let mut selected_paths = Vec::new();
    let mut excluded_paths = Vec::new();
    for (d, sel) in all.into_iter().zip(selected_flags) {
        let path = split_item_path_segments(row_str(&d, "symbol_id"));
        if sel {
            selected_paths.push(path);
            selected.push(d);
        } else {
            excluded_paths.push(path);
        }
    }
    // With no in-scope definition there is nothing to disambiguate against: workspace code that
    // calls a dependency item must still be attributable to it.
    if selected.is_empty() && file_scope_mode != Some("definition") {
        excluded_paths.clear();
    }
    let allows_member_match = selected
        .iter()
        .any(|d| is_type_like_symbol_kind(row_str(d, "symbol_kind")))
        || last.chars().next().is_some_and(char::is_uppercase);

    ResolvedSymbolScope {
        query_segments,
        method_sites,
        selected,
        selected_paths,
        excluded_paths,
        dependency_collisions,
        file_scope_mode,
        allows_member_match,
    }
}

fn file_scope_json(scope: &ResolvedSymbolScope, opts: &V2QueryOptions) -> Option<Value> {
    let mode = scope.file_scope_mode?;
    Some(json!({ "file": opts.file_filter, "mode": mode }))
}

// ----- edges -----------------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct ScopedEdgeRow {
    crate_name: String,
    secondary_type: Option<String>,
    build_config: String,
    build_configs: Vec<String>,
    relation: String,
    owner: String,
    target: String,
    file_path: String,
    line: i64,
    col: i64,
    end: (i64, i64),
    evidence: String,
    evidence_sources: Vec<String>,
    detail: Option<String>,
    guard_types: Vec<String>,
    basic_block: Option<String>,
    local_slot: Option<String>,
}

impl ScopedEdgeRow {
    fn from_json_row(row: &Map<String, Value>) -> Self {
        let opt = |key: &str| row.get(key).and_then(Value::as_str).map(str::to_string);
        let build_config = row_str(row, "build_config").to_string();
        Self {
            build_configs: vec![build_config.clone()],
            crate_name: row_str(row, "crate_name").replace('-', "_"),
            secondary_type: opt("secondary_type"),
            build_config,
            relation: row_str(row, "relation").to_string(),
            owner: row_str(row, "owner").to_string(),
            target: row_str(row, "target").to_string(),
            file_path: row_str(row, "file_path").to_string(),
            line: row_i64(row, "line_start"),
            col: row_i64(row, "col_start"),
            end: (row_i64(row, "line_end"), row_i64(row, "col_end")),
            evidence: row_str(row, "evidence_source").to_string(),
            evidence_sources: Vec::new(),
            detail: opt("detail_label").filter(|s| !s.is_empty()),
            guard_types: serde_json::from_str(row_str(row, "guard_types_json")).unwrap_or_default(),
            basic_block: opt("basic_block"),
            local_slot: opt("local_slot"),
        }
    }

    fn merge_call_evidence(&mut self, mut other: Self) {
        if !self.build_configs.contains(&other.build_config) {
            self.build_configs.push(other.build_config.clone());
            self.build_configs.sort();
        }
        if self.evidence != other.evidence {
            self.evidence_sources
                .extend([self.evidence.clone(), other.evidence.clone()]);
            self.evidence_sources.sort();
            self.evidence_sources.dedup();
            // Prefer a current compiler fact, then live LSIF, then the retained snapshot.
            if self.evidence == "prior-build" || other.evidence == "rustc_thir" {
                other.build_configs = std::mem::take(&mut self.build_configs);
                other.evidence_sources = std::mem::take(&mut self.evidence_sources);
                *self = other;
            }
        }
    }

    /// Compact edge JSON: null `detail_label` and empty `guard_types` are omitted.
    fn to_json(&self) -> Value {
        let mut obj = Map::new();
        obj.insert("build_config".into(), json!(self.build_config));
        if self.build_configs.len() > 1 {
            obj.insert("build_configs".into(), json!(self.build_configs));
        }
        obj.insert("relation".into(), json!(self.relation));
        obj.insert("owner".into(), json!(self.owner));
        obj.insert("target".into(), json!(self.target));
        obj.insert("file_path".into(), json!(self.file_path));
        obj.insert("line_start".into(), json!(self.line));
        obj.insert("evidence_source".into(), json!(self.evidence));
        if !self.evidence_sources.is_empty() {
            obj.insert("evidence_sources".into(), json!(self.evidence_sources));
        }
        if let Some(detail) = &self.detail {
            obj.insert("detail_label".into(), json!(detail));
        }
        if !self.guard_types.is_empty() {
            obj.insert("guard_types".into(), json!(self.guard_types));
        }
        Value::Object(obj)
    }
}

fn fetch_edge_rows(conn: &Connection, predicate: &str, params: &[String]) -> Vec<ScopedEdgeRow> {
    fetch_json_rows(
        conn,
        &format!(
            "SELECT {EDGE_COLUMNS_SQL} FROM v2_edges WHERE {predicate}
             ORDER BY file_path, line_start, col_start, owner, target, relation, build_config"
        ),
        params,
    )
    .iter()
    .map(ScopedEdgeRow::from_json_row)
    .collect()
}

type ImplSpan = (String, i64, i64);

/// Edges located inside matched impl blocks (narrowest enclosing literal impl wins).
fn fetch_impl_span_edges(
    conn: &Connection,
    relation_predicate: &str,
    spans: &[ImplSpan],
) -> Vec<ScopedEdgeRow> {
    if spans.is_empty() {
        return Vec::new();
    }
    let mut literal_spans: std::collections::HashMap<String, Vec<(i64, i64)>> =
        std::collections::HashMap::new();
    for row in fetch_json_rows(
        conn,
        "SELECT file_path, line_start, line_end FROM v2_trait_impls
         WHERE impl_kind != 'macro_expanded'",
        &[],
    ) {
        literal_spans
            .entry(row_str(&row, "file_path").to_string())
            .or_default()
            .push((row_i64(&row, "line_start"), row_i64(&row, "line_end")));
    }
    let unique: std::collections::BTreeSet<&ImplSpan> = spans.iter().collect();
    let mut out = Vec::new();
    for (fp, ls, le) in unique {
        let rows = fetch_edge_rows(
            conn,
            &format!(
                "{relation_predicate} AND file_path = ?1 AND line_start >= {ls} AND line_start <= {le}"
            ),
            std::slice::from_ref(fp),
        );
        for r in rows {
            let narrowest = literal_spans.get(&r.file_path).and_then(|all| {
                all.iter()
                    .filter(|(s, e)| *s <= r.line && r.line <= *e)
                    .min_by_key(|(s, e)| e.saturating_sub(*s))
                    .copied()
            });
            if narrowest.is_none() || narrowest == Some((*ls, *le)) {
                out.push(r);
            }
        }
    }
    out
}

struct CallBucket {
    edges: Vec<ScopedEdgeRow>,
    member_methods: std::collections::BTreeSet<String>,
}

/// Per-bucket call query (`REQ-RUST-254.1 A-B`): direction comes from which side of the edge the
/// resolved identity sits on, never from substring heuristics, and ordering is deterministic.
fn collect_call_bucket(
    conn: &Connection,
    scope: &ResolvedSymbolScope,
    opts: &V2QueryOptions,
    incoming: bool,
    impl_spans: &[ImplSpan],
) -> CallBucket {
    let column = if incoming { "target" } else { "owner" };
    let like = format!("%{}%", scope.last_segment());
    let mut member_methods = std::collections::BTreeSet::new();
    // Rustc's {impl#N} is local to a module and build. A method name or a common
    // crate prefix cannot connect that ordinal to an LSIF receiver type.
    let narrow = !scope.selected.is_empty()
        && (scope.file_scope_mode == Some("definition") || scope.query_segments.len() > 1);
    let mut references = std::collections::HashMap::<String, Vec<(i64, i64)>>::new();
    let selected: std::collections::HashSet<_> = scope.selected_symbol_ids().into_iter().collect();
    if narrow && incoming {
        for row in query_reference_rows(conn, scope, opts) {
            if row_str(&row, "ref_kind") != "definition"
                && selected.contains(row_str(&row, "symbol_id"))
            {
                references
                    .entry(row_str(&row, "file_path").to_owned())
                    .or_default()
                    .push((row_i64(&row, "line_start"), row_i64(&row, "col_start")));
            }
        }
    }
    let mut edges: Vec<ScopedEdgeRow> = fetch_edge_rows(
        conn,
        &format!("relation IN {CALL_RELATIONS_SQL} AND {column} LIKE ?1"),
        std::slice::from_ref(&like),
    )
    .into_iter()
    .filter(|r| {
        let side = if incoming { &r.target } else { &r.owner };
        if narrow
            && side.contains("{impl#")
            && extract_short_symbol_name(side) == scope.last_segment()
        {
            if !incoming {
                // In a method body the closest preceding same-name declaration owns the
                // site. A second declaration on that same line is ambiguous in LSIF.
                let mut sites = scope
                    .method_sites
                    .iter()
                    .filter(|(file, line, _)| *file == r.file_path && *line <= r.line);
                let Some((_, start, id)) = sites.clone().max_by_key(|(_, line, _)| line) else {
                    return false;
                };
                return selected.contains(id)
                    && sites.all(|(_, line, other)| line != start || selected.contains(other));
            }
            return references.get(&r.file_path).is_some_and(|sites| {
                sites
                    .iter()
                    .any(|site| (r.line, r.col) <= *site && *site < r.end)
            });
        }
        match scope.classify_item_path(side) {
            Some(ItemPathMatch::Member) => {
                if incoming {
                    member_methods.insert(extract_short_symbol_name(side));
                }
                true
            }
            Some(ItemPathMatch::Direct) => true,
            None => false,
        }
    })
    .collect();
    if !incoming {
        edges.extend(fetch_impl_span_edges(
            conn,
            &format!("relation IN {CALL_RELATIONS_SQL}"),
            impl_spans,
        ));
    }
    if scope.file_scope_mode == Some("edge_location")
        && let Some(filter) = opts.file_filter.as_deref()
    {
        edges.retain(|r| file_path_matches_suffix(&r.file_path, filter));
    }
    edges.sort_by(|a, b| {
        let key = |r: &ScopedEdgeRow| {
            let (first, second) = if incoming {
                (r.owner.clone(), r.target.clone())
            } else {
                (r.target.clone(), r.owner.clone())
            };
            (
                r.file_path.clone(),
                r.line,
                r.col,
                first,
                second,
                r.build_config.clone(),
            )
        };
        key(a).cmp(&key(b))
    });
    if opts.full {
        let mut seen = std::collections::HashSet::new();
        edges.retain(|r| {
            seen.insert((
                r.build_config.clone(),
                r.relation.clone(),
                r.owner.clone(),
                r.target.clone(),
                r.file_path.clone(),
                r.line,
            ))
        });
    } else {
        // Cross-shard deduplication (`REQ-RUST-259.1 B`): collapse identical source sites across
        // build_config shards (e.g. lib + lib-test) into one row with sorted `build_configs`.
        let mut merged: Vec<ScopedEdgeRow> = Vec::with_capacity(edges.len());
        let mut index_by_site: std::collections::HashMap<
            (String, String, String, String, i64),
            usize,
        > = std::collections::HashMap::new();
        for mut row in edges {
            row.owner = parseltongue_core_row_types::strip_crate_disambiguator(&row.owner);
            row.target = parseltongue_core_row_types::strip_crate_disambiguator(&row.target);
            // Only the overlay's library target segment differs from the
            // compiler path. Keep the original identity in the emitted row.
            let site_path = |path: &str| {
                if incoming
                    && row.evidence == "ra-hir"
                    && let Some((krate, rest)) = path.split_once("::lib::")
                    && !krate.contains("::")
                {
                    return format!("{krate}::{rest}");
                }
                path.to_owned()
            };
            let site_key = (
                row.relation.clone(),
                site_path(&row.owner),
                site_path(&row.target),
                row.file_path.clone(),
                row.line,
            );
            if let Some(&idx) = index_by_site.get(&site_key) {
                merged[idx].merge_call_evidence(row);
            } else {
                index_by_site.insert(site_key, merged.len());
                merged.push(row);
            }
        }
        edges = merged;
    }
    CallBucket {
        edges,
        member_methods,
    }
}

fn truncate_to_json<T>(items: &[T], limit: usize, to_json: impl Fn(&T) -> Value) -> Vec<Value> {
    items
        .iter()
        .take(effective_row_limit(limit))
        .map(to_json)
        .collect()
}

// ----- snapshot context ------------------------------------------------------------------------

mod cfg_snapshot;
use cfg_snapshot::CfgSnapshot;

struct SnapshotQueryContext {
    meta_rows: Vec<V2IndexMetadataRecord>,
    freshness: SnapshotFreshnessState,
    features_indexed: Vec<String>,
    available_features: Vec<String>,

    indexed_packages: std::collections::BTreeSet<String>,
    inactive_code_files: Vec<String>,
    cbm_project_name: Option<String>,
}

// LSIF always sees Cargo defaults, including when the newest shard is default
// but queries still span retained compiler shards with additional features.
fn append_symbol_coverage(out: &mut Map<String, Value>, rows: &[V2IndexMetadataRecord]) {
    let Some(latest) = rows.iter().max_by_key(|row| row.indexed_at_epoch_ms) else {
        return;
    };
    let status = match latest.ra_lsif_status.as_str() {
        "ok" if rows.iter().any(|row| !row.features_csv.is_empty()) => "default_features_only",
        "ok" => return,
        status => status,
    };
    out.insert("ra_lsif_status".into(), json!(status));
}

/// Expand enabled Cargo features transitively using `[features]` from `workspace_root/Cargo.toml`
/// so indexing with `"default"` reflects transitive features like `default -> std -> alloc`.
fn expand_cargo_transitive_features(
    workspace_root: &Path,
    enabled: &mut std::collections::BTreeSet<String>,
) {
    let Ok(toml_text) = std::fs::read_to_string(workspace_root.join("Cargo.toml")) else {
        return;
    };
    let mut table: std::collections::HashMap<String, Vec<String>> =
        std::collections::HashMap::new();
    let mut in_features = false;
    for raw_line in toml_text.lines() {
        let line = raw_line.split('#').next().unwrap_or_default().trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') {
            in_features = line == "[features]";
            continue;
        }
        if !in_features {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let key = k.trim().trim_matches('"').to_string();
            let mut deps = Vec::new();
            let mut rest = v;
            while let Some(open) = rest.find('"') {
                rest = &rest[open + 1..];
                if let Some(close) = rest.find('"') {
                    let item = rest[..close].trim();
                    if !item.is_empty() && !item.contains('/') && !item.starts_with("dep:") {
                        deps.push(item.to_string());
                    }
                    rest = &rest[close + 1..];
                } else {
                    break;
                }
            }
            table.insert(key, deps);
        }
    }
    if table.is_empty() {
        return;
    }
    let mut queue: std::collections::VecDeque<String> = enabled.iter().cloned().collect();
    queue.push_back("default".to_string());
    let mut visited: std::collections::HashSet<String> = std::collections::HashSet::new();
    while let Some(feat) = queue.pop_front() {
        if !visited.insert(feat.clone()) {
            continue;
        }
        if feat != "default" {
            enabled.insert(feat.clone());
        }
        if let Some(deps) = table.get(&feat) {
            for dep in deps {
                if !visited.contains(dep) {
                    queue.push_back(dep.clone());
                }
            }
        }
    }
}

fn load_snapshot_query_context(db_path: &Path, workspace_root: &Path) -> SnapshotQueryContext {
    let meta_rows = read_snapshot_index_metadata(db_path).unwrap_or_default();
    let freshness =
        crate::workspace_fingerprint_scanner::compute_workspace_file_stamp(workspace_root)
            .ok()
            .as_ref()
            .map_or(SnapshotFreshnessState::Unavailable, |s| {
                crate::workspace_fingerprint_scanner::evaluate_workspace_metadata_freshness(
                    &meta_rows, s,
                )
            });
    let features_indexed: Vec<String> = meta_rows
        .iter()
        .map(|m| {
            if m.features_csv.is_empty() {
                "default".to_string()
            } else {
                m.features_csv.clone()
            }
        })
        .collect();
    let parse_list = |raw: &str| serde_json::from_str::<Vec<String>>(raw).unwrap_or_default();
    let mut seen = std::collections::BTreeSet::new();
    let available_features = meta_rows
        .iter()
        .flat_map(|m| parse_list(&m.available_features_json))
        .filter(|feature| seen.insert(feature.clone()))
        .collect();
    let inactive_code_files = meta_rows
        .iter()
        .map(|m| parse_list(&m.inactive_code_files_json))
        .reduce(|mut common, files| {
            common.retain(|file| files.contains(file));
            common
        })
        .unwrap_or_default();
    let mut indexed_packages: std::collections::BTreeSet<String> = meta_rows
        .iter()
        .flat_map(|m| m.indexed_packages_csv.split(','))
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| p.replace('-', "_"))
        .collect();
    // indexed_packages_csv stores the optional --package filter. Unfiltered
    // snapshots still record the discovered workspace in target coverage.
    for meta in &meta_rows {
        if let Ok(Value::Array(targets)) = serde_json::from_str(&meta.target_coverage_json) {
            for target in targets {
                // Cargo allows a binary or library to override the package name.
                // rustc qualifies calls with the target's crate name.
                if let Some(package) = target["package"].as_str() {
                    indexed_packages.insert(package.replace('-', "_"));
                }
                if matches!(target["status"].as_str(), Some("indexed" | "failed"))
                    && let Some(name) = target["name"].as_str().filter(|s| !s.is_empty())
                {
                    indexed_packages.insert(name.replace('-', "_"));
                }
            }
        }
    }
    let cbm_project_name = meta_rows.first().and_then(|m| m.cbm_project_name.clone());
    SnapshotQueryContext {
        meta_rows,
        freshness,
        features_indexed,
        available_features,
        indexed_packages,
        inactive_code_files,
        cbm_project_name,
    }
}

/// Which target kinds were actually indexed, so an empty `incoming` list is never mistaken for
/// "no callers" when test targets were skipped (`REQ-RUST-254.1 C`).
fn build_incoming_coverage(ctx: &SnapshotQueryContext) -> Value {
    let mut indexed: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut skipped: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut failed = std::collections::BTreeSet::new();
    for meta in &ctx.meta_rows {
        let Ok(Value::Array(entries)) = serde_json::from_str::<Value>(&meta.target_coverage_json)
        else {
            continue;
        };
        for entry in entries {
            let Some(kind) = entry.get("kind").and_then(Value::as_str) else {
                continue;
            };
            let status = entry
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("indexed");
            match status {
                "indexed" => {
                    indexed.insert(kind.to_string());
                }
                "failed" => {
                    failed.insert(kind.to_string());
                }
                _ => {
                    skipped.insert(kind.to_string());
                }
            }
        }
    }
    let skipped: Vec<String> = skipped.difference(&indexed).cloned().collect();
    let include_tests = ctx.meta_rows.iter().any(|m| m.include_tests);
    let test_targets_indexed = indexed
        .iter()
        .any(|k| k.to_ascii_lowercase().contains("test"));
    let mut obj = Map::new();
    obj.insert("indexed_target_kinds".into(), json!(indexed));
    obj.insert("skipped_target_kinds".into(), json!(skipped));
    obj.insert("test_targets_indexed".into(), json!(test_targets_indexed));
    obj.insert("include_tests".into(), json!(include_tests));
    if !failed.is_empty() {
        obj.insert("failed_target_kinds".into(), json!(failed));
        obj.insert(
            "note".into(),
            json!("Compiler targets failed. Check evidence_source for prior-build or ra-hir calls and run parseltongue list_workspace_compiler_diagnostics."),
        );
    } else if !test_targets_indexed {
        obj.insert(
            "note".into(),
            json!("No test targets were indexed. Use index_workspace_code_graph --tests for tests or --all-targets for tests, benches and examples."),
        );
    }
    Value::Object(obj)
}

// ----- definitions / callers / callees ---------------------------------------------------------

/// Attach `feature_gates: [...]` from workspace source files to symbol/impl JSON entries
/// whenever the item has preceding positive `#[cfg(feature = "...")]` attributes (`REQ-RUST-260.1 B`).
fn attach_source_feature_gates(
    workspace_root: &Path,
    entries: &mut [Value],
    file_key: &str,
    line_key: &str,
) {
    let mut cache: std::collections::HashMap<String, Option<String>> =
        std::collections::HashMap::new();
    for entry in entries {
        let Some(obj) = entry.as_object_mut() else {
            continue;
        };
        let Some(file_path) = obj
            .get(file_key)
            .and_then(Value::as_str)
            .map(str::to_string)
        else {
            continue;
        };
        let Some(line_start) = obj
            .get(line_key)
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
        else {
            continue;
        };
        let src = cache.entry(file_path.clone()).or_insert_with(|| {
            let full_path = workspace_root.join(&file_path);
            std::fs::read_to_string(full_path).ok()
        });
        if let Some(source) = src.as_deref() {
            let gates = parseltongue_core_row_types::extract_cfg_feature_gates(source, line_start);
            if !gates.is_empty() {
                obj.insert("feature_gates".into(), json!(gates));
            }
        }
    }
}

/// Recursively collect workspace-relative `.rs` file paths for `cfg --feature <F>` (`REQ-RUST-260.1 D`).
fn collect_workspace_rs_files(workspace_root: &Path) -> Vec<String> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            if ft.is_dir() {
                if matches!(
                    name_str.as_ref(),
                    "target" | ".git" | ".parseltongue" | "node_modules"
                ) || name_str.starts_with('.')
                {
                    continue;
                }
                walk(root, &path, out);
            } else if ft.is_file()
                && path.extension().is_some_and(|e| e == "rs")
                && let Ok(rel) = path.strip_prefix(root)
            {
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut files = Vec::new();
    walk(workspace_root, workspace_root, &mut files);
    files.sort();
    files
}

/// A qualifier on a re-export names its declaring module, independently of the target.
fn alias_matches_declaring_module(
    conn: &Connection,
    qualifier: &str,
    file: &str,
    source: &str,
    line: usize,
) -> bool {
    let modules = fetch_json_rows(
        conn,
        "SELECT symbol_id, def_line FROM v2_ra_symbols
         WHERE def_file = ?1 AND symbol_kind IN ('module', 'extern_crate')
         ORDER BY def_line DESC, length(symbol_id) DESC",
        &[file.to_owned()],
    );
    let lines: Vec<_> = source.lines().collect();
    let module = modules.iter().find(|row| {
        let start = row_i64(row, "def_line") as usize;
        if start == 0 || start > line {
            return false;
        }
        // A file module and the crate root start at line one. Inline modules have
        // a declaration and only own aliases inside their brace range.
        let inline = lines.get(start - 1).is_some_and(|text| {
            let name = extract_short_symbol_name(row_str(row, "symbol_id"));
            text.contains(&format!("mod {name}"))
        });
        if inline {
            line - start < collect_brace_block_lines(&lines, start - 1).len()
        } else {
            start == 1
        }
    });
    module.is_some_and(|row| {
        let path = row_str(row, "symbol_id").trim_end_matches("::crate");
        let segments = split_item_path_segments(path);
        let requested = split_item_path_segments(qualifier);
        if requested.first().is_some_and(|root| root == "crate") {
            return segments.get(1..) == requested.get(1..);
        }
        segments.ends_with(&requested)
    })
}

fn resolve_scope_with_aliases(
    conn: &Connection,
    workspace_root: &Path,
    trimmed: &str,
    opts: &V2QueryOptions,
    two_step_file: bool,
) -> (ResolvedSymbolScope, Vec<Value>) {
    let mut scope = resolve_symbol_scope(conn, trimmed, opts, two_step_file);
    let mut aliases_json: Vec<Value> = Vec::new();
    // REQ-RUST-263.1 C: when direct lookup finds 0 definitions, resolve renaming `pub use ... as Alias`
    // and `pub type Alias = Target` declarations across workspace Rust files.
    if scope.selected.is_empty() && !trimmed.is_empty() {
        let (qualifier, query_last) = trimmed
            .rsplit_once("::")
            .map_or((None, trimmed), |(module, name)| (Some(module), name));
        let matched_aliases: Vec<(String, parseltongue_core_row_types::SourceAliasRecord)> =
            collect_workspace_rs_files(workspace_root)
                .into_iter()
                .filter(|rel| {
                    opts.file_filter
                        .as_deref()
                        .is_none_or(|f| paths_refer_to_same_file(rel, f))
                })
                .flat_map(|rel| {
                    let source =
                        std::fs::read_to_string(workspace_root.join(&rel)).unwrap_or_default();
                    parseltongue_core_row_types::extract_source_reexport_aliases(&source)
                        .into_iter()
                        .filter_map(move |alias| {
                            if alias.alias != query_last
                                || qualifier.is_some_and(|module| {
                                    !alias_matches_declaring_module(
                                        conn,
                                        module,
                                        &rel,
                                        &source,
                                        alias.line_start,
                                    )
                                })
                            {
                                return None;
                            }
                            Some((rel.clone(), alias))
                        })
                })
                .collect();
        let target_paths: std::collections::BTreeSet<String> = matched_aliases
            .iter()
            .map(|(_, a)| a.target_path.trim_start_matches("crate::").to_owned())
            .collect();
        aliases_json = matched_aliases
            .into_iter()
            .map(|(file_path, a)| {
                json!({
                    "alias": a.alias,
                    "alias_kind": a.alias_kind,
                    "target_path": a.target_path,
                    "target_short": a.target_short,
                    "file_path": file_path,
                    "line_start": a.line_start,
                })
            })
            .collect();
        let mut seen_ids = std::collections::HashSet::new();
        for target_path in target_paths {
            let mut target_opts = opts.clone();
            target_opts.file_filter = None;
            let target = resolve_symbol_scope(conn, &target_path, &target_opts, false);
            if scope.selected.is_empty() {
                seen_ids.extend(target.selected_symbol_ids());
                scope = target;
            } else {
                for (def, path) in target.selected.into_iter().zip(target.selected_paths) {
                    if seen_ids.insert(row_str(&def, "symbol_id").to_owned()) {
                        scope.selected.push(def);
                        scope.selected_paths.push(path);
                    }
                }
            }
        }
    }
    (scope, aliases_json)
}

/// `parseltongue defs <SYMBOL>`: workspace-only by default; `--file` scopes BEFORE ranking/limit.
pub fn execute_symbol_defs(
    db_path: &Path,
    workspace_root: &Path,
    query: &str,
    opts: &V2QueryOptions,
) -> Result<Value, V2StoreQueryError> {
    let conn = open_readonly_connection(db_path)?;
    let trimmed = query.trim();
    let (scope, aliases_json) =
        resolve_scope_with_aliases(&conn, workspace_root, trimmed, opts, false);
    let selected = &scope.selected;
    let total = selected.len();
    let mut definitions = truncate_to_json(selected, opts.limit, |d| Value::Object(d.clone()));
    attach_source_feature_gates(workspace_root, &mut definitions, "def_file", "def_line");
    let mut out = Map::new();
    if total == 0 {
        out.insert("empty_reason".into(), json!("symbol_not_found"));
    }
    out.insert("query".into(), json!(trimmed));
    if let Some(fs) = file_scope_json(&scope, opts) {
        out.insert("file_scope".into(), fs);
    }
    out.insert("total".into(), json!(total));
    out.insert("returned".into(), json!(definitions.len()));
    out.insert("truncated".into(), json!(definitions.len() < total));
    out.insert(
        "dependency_collisions".into(),
        json!(scope.dependency_collisions),
    );
    if !aliases_json.is_empty() {
        out.insert("aliases".into(), Value::Array(aliases_json));
    }
    out.insert("definitions".into(), Value::Array(definitions));
    append_symbol_coverage(&mut out, &snapshot_metadata_from_connection(&conn)?);
    Ok(Value::Object(out))
}

fn query_matched_impl_spans(
    conn: &Connection,
    query: &str,
    opts: &V2QueryOptions,
) -> Vec<ImplSpan> {
    query_impl_rows(conn, query.trim(), false, opts)
        .iter()
        .map(|r| {
            (
                row_str(r, "file_path").to_string(),
                row_i64(r, "line_start"),
                row_i64(r, "line_end"),
            )
        })
        .collect()
}

/// `parseltongue callers <SYMBOL>`: separate incoming query with trait/type -> member-method
/// resolution and two-step `--file` (resolve the definition, then return ALL its callers).
pub fn execute_symbol_callers(
    db_path: &Path,
    workspace_root: &Path,
    query: &str,
    opts: &V2QueryOptions,
) -> Result<Value, V2StoreQueryError> {
    let conn = open_readonly_connection(db_path)?;
    let ctx = load_snapshot_query_context(db_path, workspace_root);
    let scope = resolve_symbol_scope(&conn, query, opts, true);
    let bucket = collect_call_bucket(&conn, &scope, opts, true, &[]);
    let total = bucket.edges.len();
    let incoming = truncate_to_json(&bucket.edges, opts.limit, ScopedEdgeRow::to_json);

    // Reference sites of the resolved symbol(s) that no call edge accounts for
    let edge_sites: std::collections::HashSet<(&str, i64)> = bucket
        .edges
        .iter()
        .map(|e| (e.file_path.as_str(), e.line))
        .collect();
    let unresolved_all: Vec<Value> = query_reference_rows(&conn, &scope, opts)
        .into_iter()
        .filter(|r| {
            row_str(r, "ref_kind") != "definition"
                && !edge_sites.contains(&(row_str(r, "file_path"), row_i64(r, "line_start")))
        })
        .map(|r| {
            json!({
                "file_path": row_str(&r, "file_path"),
                "line_start": row_i64(&r, "line_start"),
                "ref_kind": row_str(&r, "ref_kind"),
            })
        })
        .collect();
    let unresolved_total = unresolved_all.len();
    let unresolved: Vec<Value> = unresolved_all
        .into_iter()
        .take(effective_row_limit(opts.limit))
        .collect();

    let mut out = Map::new();
    out.insert("query".into(), json!(query.trim()));
    if let Some(fs) = file_scope_json(&scope, opts) {
        out.insert("file_scope".into(), fs);
    }
    out.insert(
        "resolved_definitions".into(),
        json!(scope.selected_symbol_ids()),
    );
    out.insert(
        "resolved_member_methods".into(),
        json!(bucket.member_methods),
    );
    out.insert("total".into(), json!(total));
    out.insert("returned".into(), json!(incoming.len()));
    out.insert("truncated".into(), json!(incoming.len() < total));
    out.insert("incoming".into(), Value::Array(incoming));
    if total == 0 && unresolved_total == 0 {
        let reason = if scope.selected.is_empty() {
            "symbol_not_found"
        } else {
            "no_indexed_callers"
        };
        out.insert("empty_reason".into(), json!(reason));
    }
    out.insert("unresolved_reference_total".into(), json!(unresolved_total));
    out.insert(
        "unresolved_reference_sites".into(),
        Value::Array(unresolved),
    );
    out.insert("incoming_coverage".into(), build_incoming_coverage(&ctx));
    Ok(Value::Object(out))
}

/// `parseltongue callees <SYMBOL> [--internal-only]`: separate outgoing query, deterministic order.
pub fn execute_symbol_callees(
    db_path: &Path,
    workspace_root: &Path,
    query: &str,
    opts: &V2QueryOptions,
) -> Result<Value, V2StoreQueryError> {
    let conn = open_readonly_connection(db_path)?;
    let ctx = load_snapshot_query_context(db_path, workspace_root);
    let scope = resolve_symbol_scope(&conn, query, opts, true);
    let spans = query_matched_impl_spans(&conn, query, opts);
    let bucket = collect_call_bucket(&conn, &scope, opts, false, &spans);
    let (edges, filtered_external_count) = if opts.internal_only {
        let before = bucket.edges.len();
        let kept: Vec<ScopedEdgeRow> = bucket
            .edges
            .into_iter()
            .filter(|e| {
                !parseltongue_core_row_types::is_external_or_stdlib_target(
                    &e.target,
                    &ctx.indexed_packages,
                )
            })
            .collect();
        let filtered = before.saturating_sub(kept.len());
        (kept, filtered)
    } else {
        let mut all = bucket.edges;
        sort_callees_workspace_first(&mut all, &ctx.indexed_packages);
        (all, 0)
    };
    let total = edges.len();
    let outgoing = truncate_to_json(&edges, opts.limit, ScopedEdgeRow::to_json);
    let mut out = Map::new();
    out.insert("query".into(), json!(query.trim()));
    if let Some(fs) = file_scope_json(&scope, opts) {
        out.insert("file_scope".into(), fs);
    }
    if opts.internal_only {
        out.insert("internal_only".into(), json!(true));
        out.insert(
            "filtered_external_count".into(),
            json!(filtered_external_count),
        );
    }
    out.insert("total".into(), json!(total));
    out.insert("returned".into(), json!(outgoing.len()));
    out.insert("truncated".into(), json!(outgoing.len() < total));
    out.insert("outgoing".into(), Value::Array(outgoing));
    Ok(Value::Object(out))
}

/// Rank workspace-internal callees ahead of stdlib/external callees while preserving
/// deterministic `(file_path, line, col, target)` ordering within each tier (`REQ-RUST-265.1 B`).
fn sort_callees_workspace_first(
    edges: &mut [ScopedEdgeRow],
    indexed_packages: &std::collections::BTreeSet<String>,
) {
    edges.sort_by(|a, b| {
        let a_ext =
            parseltongue_core_row_types::is_external_or_stdlib_target(&a.target, indexed_packages);
        let b_ext =
            parseltongue_core_row_types::is_external_or_stdlib_target(&b.target, indexed_packages);
        a_ext
            .cmp(&b_ext)
            .then_with(|| a.file_path.cmp(&b.file_path))
            .then_with(|| a.line.cmp(&b.line))
            .then_with(|| a.col.cmp(&b.col))
            .then_with(|| a.target.cmp(&b.target))
    });
}

// ----- trait impls -----------------------------------------------------------------------------

fn contains_identifier(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    let is_ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut from = 0;
    while let Some(pos) = haystack[from..].find(needle) {
        let start = from + pos;
        let end = start + needle.len();
        let before_ok = haystack[..start]
            .chars()
            .next_back()
            .is_none_or(|c| !is_ident(c));
        let after_ok = haystack[end..].chars().next().is_none_or(|c| !is_ident(c));
        if before_ok && after_ok {
            return true;
        }
        from = end;
    }
    false
}

/// Raw `v2_trait_impls` rows matching a symbol (trait or self type) or a file, ordered.
fn query_impl_rows(
    conn: &Connection,
    trimmed: &str,
    is_file_query: bool,
    opts: &V2QueryOptions,
) -> Vec<Map<String, Value>> {
    let base = "trait_name, impl_type, impl_kind, impl_header, file_path, line_start, line_end, \
                overridden_methods_json, inherited_default_methods_json, default_methods_status, \
                evidence_source";
    let order = "ORDER BY file_path, line_start, trait_name, impl_type";
    let (predicate, param) = if is_file_query {
        (
            sql_file_suffix_predicate("file_path"),
            normalize_lookup_path(trimmed),
        )
    } else {
        (
            "(trait_name LIKE ?1 OR impl_type LIKE ?1)".to_string(),
            format!("%{}%", extract_short_symbol_name(trimmed)),
        )
    };
    let params = [param];
    let mut rows = fetch_json_rows(
        conn,
        &format!(
            "SELECT {base}, impl_def_path, impl_generics, where_clause, is_blanket
             FROM v2_trait_impls WHERE {predicate} {order}, impl_def_path"
        ),
        &params,
    );
    if rows.is_empty() {
        // Pre-v2.1.0 snapshots lack the identity columns
        rows = fetch_json_rows(
            conn,
            &format!("SELECT {base} FROM v2_trait_impls WHERE {predicate} {order}"),
            &params,
        );
    }
    if !is_file_query {
        let short = extract_short_symbol_name(trimmed);
        rows.retain(|r| {
            contains_identifier(row_str(r, "trait_name"), &short)
                || contains_identifier(row_str(r, "impl_type"), &short)
        });
    }
    if let Some(filter) = opts.file_filter.as_deref() {
        rows.retain(|r| file_path_matches_suffix(row_str(r, "file_path"), filter));
    }
    rows
}

fn split_top_level_commas(raw: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut current = String::new();
    let mut prev = '\0';
    for ch in raw.chars() {
        match ch {
            '<' | '(' | '[' | '{' => depth += 1,
            '>' if prev == '-' => {}
            '>' | ')' | ']' | '}' => depth -= 1,
            ',' if depth <= 0 => {
                parts.push(current.trim().to_string());
                current.clear();
                prev = ch;
                continue;
            }
            _ => {}
        }
        current.push(ch);
        prev = ch;
    }
    if !current.trim().is_empty() {
        parts.push(current.trim().to_string());
    }
    parts
}

/// Bounds that constrain a blanket impl's self type parameter, e.g. `T: AsRef<[u8]>`.
fn blanket_impl_type_bounds(
    impl_type: &str,
    impl_generics: &str,
    where_clause: &str,
) -> Option<String> {
    let param = impl_type.trim().trim_start_matches('&').trim();
    let prefix = format!("{param}:");
    let inner = impl_generics
        .trim()
        .strip_prefix('<')
        .and_then(|s| s.strip_suffix('>'))
        .unwrap_or("");
    let mut bounds: Vec<String> = split_top_level_commas(inner)
        .into_iter()
        .chain(split_top_level_commas(where_clause))
        .filter(|part| part.starts_with(&prefix))
        .collect();
    bounds.dedup();
    if bounds.is_empty() {
        None
    } else {
        Some(bounds.join(", "))
    }
}

fn impl_row_to_json(row: &Map<String, Value>) -> Map<String, Value> {
    let parse_list =
        |key: &str| serde_json::from_str::<Value>(row_str(row, key)).unwrap_or_else(|_| json!([]));
    let mut obj = Map::new();
    for key in [
        "trait_name",
        "impl_type",
        "impl_kind",
        "impl_header",
        "file_path",
    ] {
        obj.insert(key.into(), json!(row_str(row, key)));
    }
    obj.insert("line_start".into(), json!(row_i64(row, "line_start")));
    obj.insert("line_end".into(), json!(row_i64(row, "line_end")));
    obj.insert(
        "overridden_methods".into(),
        parse_list("overridden_methods_json"),
    );
    obj.insert(
        "inherited_default_methods".into(),
        parse_list("inherited_default_methods_json"),
    );
    obj.insert(
        "default_methods_status".into(),
        json!(row_str(row, "default_methods_status")),
    );
    obj.insert(
        "evidence_source".into(),
        json!(row_str(row, "evidence_source")),
    );
    if let Some(def_path) = row.get("impl_def_path").and_then(Value::as_str) {
        obj.insert("impl_def_path".into(), json!(def_path));
    }
    let generics = row_str(row, "impl_generics");
    let where_clause = row_str(row, "where_clause");
    let is_blanket = row
        .get("is_blanket")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    obj.insert("impl_generics".into(), json!(generics));
    obj.insert("where_clause".into(), json!(where_clause));
    obj.insert("is_blanket".into(), json!(is_blanket));
    if is_blanket
        && let Some(bounds) =
            blanket_impl_type_bounds(row_str(row, "impl_type"), generics, where_clause)
    {
        obj.insert("impl_type_bounds".into(), json!(bounds));
    }
    obj
}

/// Convert impl rows to output entries. Unless `full`, repeated macro expansions sharing
/// `(trait_name, file_path, line_start)` collapse into one entry with `count` +
/// `sample_impl_types` (`REQ-RUST-255.1 A`).
fn build_impl_entries(rows: &[Map<String, Value>], full: bool) -> Vec<Value> {
    if full {
        return rows
            .iter()
            .map(|r| Value::Object(impl_row_to_json(r)))
            .collect();
    }
    let mut entries: Vec<Map<String, Value>> = Vec::new();
    let mut samples: Vec<Vec<String>> = Vec::new();
    let mut counts: Vec<usize> = Vec::new();
    let mut group_index: std::collections::HashMap<(String, String, i64), usize> =
        std::collections::HashMap::new();
    for row in rows {
        let is_macro = row_str(row, "impl_kind") == "macro_expanded";
        let key = (
            row_str(row, "trait_name").to_string(),
            row_str(row, "file_path").to_string(),
            row_i64(row, "line_start"),
        );
        let sample = row
            .get("impl_def_path")
            .and_then(Value::as_str)
            .unwrap_or_else(|| row_str(row, "impl_type"))
            .to_string();
        if is_macro && let Some(&idx) = group_index.get(&key) {
            counts[idx] += 1;
            if samples[idx].len() < 3 && !samples[idx].contains(&sample) {
                samples[idx].push(sample);
            }
            continue;
        }
        if is_macro {
            group_index.insert(key, entries.len());
        }
        entries.push(impl_row_to_json(row));
        samples.push(vec![sample]);
        counts.push(1);
    }
    entries
        .into_iter()
        .zip(samples)
        .zip(counts)
        .map(|((mut entry, sample), count)| {
            if count > 1 {
                entry.remove("impl_def_path");
                entry.insert("count".into(), json!(count));
                entry.insert("sample_impl_types".into(), json!(sample));
            }
            Value::Object(entry)
        })
        .collect()
}

/// `parseltongue impls <TRAIT_OR_TYPE>`.
pub fn execute_symbol_impls(
    db_path: &Path,
    workspace_root: &Path,
    query: &str,
    opts: &V2QueryOptions,
) -> Result<Value, V2StoreQueryError> {
    let conn = open_readonly_connection(db_path)?;
    let trimmed = query.trim();
    let rows = query_impl_rows(&conn, trimmed, is_file_like_query(trimmed), opts);
    let mut entries = build_impl_entries(&rows, opts.full);
    let total = entries.len();
    entries.truncate(effective_row_limit(opts.limit));
    attach_source_feature_gates(workspace_root, &mut entries, "file_path", "line_start");
    Ok(json!({
        "query": trimmed,
        "total": total,
        "total_rows": rows.len(),
        "returned": entries.len(),
        "truncated": entries.len() < total,
        "grouped": !opts.full,
        "trait_impls": entries,
    }))
}

// ----- MIR hazards -----------------------------------------------------------------------------

const HAZARD_BUCKETS: [&str; 7] = [
    "implicit_try",
    "drops_and_unwind",
    "lock_guards_held",
    "lock_guards_released",
    "vtables",
    "slice_unsize",
    "panic_abort",
];

fn hazard_bucket_for_relation(relation: &str) -> Option<usize> {
    match relation {
        "implicit_try" => Some(0),
        "implicit_drop" | "unwind_cleanup" => Some(1),
        "live_guard_at_call" => Some(2),
        "negative_guard_released_before_call" => Some(3),
        "vtable_unsize" => Some(4),
        "slice_unsize" => Some(5),
        "panic_abort" => Some(6),
        _ => None,
    }
}

fn resolve_visible_hazard_buckets(opts: &V2QueryOptions) -> Result<Vec<usize>, V2StoreQueryError> {
    match opts.kind_filter.as_deref().map(str::trim) {
        None | Some("") | Some("all") => Ok(if opts.full {
            vec![0, 1, 2, 3, 4, 5, 6]
        } else {
            vec![0, 1, 2, 3, 4, 6]
        }),
        Some("try") => Ok(vec![0]),
        Some("drop") => Ok(vec![1]),
        Some("guard") => Ok(vec![2, 3]),
        Some("vtable") => Ok(vec![4]),
        Some("slice") => Ok(vec![5]),
        Some("panic") => Ok(vec![6]),
        Some(other) => Err(V2StoreQueryError::ParseFailure {
            detail: format!(
                "unknown hazard kind `{other}`; expected one of: try, drop, guard, vtable, slice, panic"
            ),
        }),
    }
}

/// Format one aggregated MIR hazard group into a concise human/LLM-readable line (`REQ-RUST-280.1`).
fn format_hazard_summary_line(bucket: &str, group: &Value) -> Option<String> {
    let file = group.get("file_path").and_then(Value::as_str)?;
    let line = group.get("line_start").and_then(Value::as_i64)?;
    let target = group.get("target").and_then(Value::as_str)?;
    let relation = group
        .get("relation")
        .and_then(Value::as_str)
        .unwrap_or(bucket);
    let summary = match bucket {
        "lock_guards_released" => {
            format!("lock proved released before call at {file}:{line}: {target}")
        }
        "lock_guards_held" => {
            let guards = group
                .get("guard_types")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .filter(|g| !g.is_empty());
            match guards {
                Some(g) => format!("lock held at {file}:{line}: {target} ({g})"),
                None => format!("lock held at {file}:{line}: {target}"),
            }
        }
        "panic_abort" => format!("panic/abort at {file}:{line}: {target}"),
        "implicit_try" => format!("early `?` exit at {file}:{line}: {target}"),
        "drops_and_unwind" => {
            let drop_class = group
                .get("drop_class")
                .and_then(Value::as_str)
                .unwrap_or("value");
            let phase = if relation == "unwind_cleanup" {
                "unwind cleanup"
            } else {
                "implicit drop"
            };
            format!("{drop_class} {phase} at {file}:{line}: {target}")
        }
        "vtables" => format!("vtable unsize at {file}:{line}: {target}"),
        "slice_unsize" => format!("slice unsize at {file}:{line}: {target}"),
        _ => format!("{relation} at {file}:{line}: {target}"),
    };
    Some(summary)
}

/// Pure functional builder for concise hazard summary lines (`REQ-RUST-280.1`).
fn build_hazard_summary_lines(
    buckets: &[(&'static str, Vec<Value>)],
    plain_drops_summary: Option<&Value>,
    cap: usize,
) -> Vec<String> {
    let lines = buckets.iter().flat_map(|(name, groups)| {
        groups
            .iter()
            .take(cap)
            .filter_map(move |g| format_hazard_summary_line(name, g))
    });
    let plain_note = plain_drops_summary.and_then(|summary| {
        let count = summary.get("count").and_then(Value::as_u64)?;
        Some(format!(
            "{count} plain value drop(s) summarized (pass --full to list)"
        ))
    });
    lines.chain(plain_note).collect()
}

struct HazardAggregate {
    /// `(bucket name, aggregated groups)` for every visible bucket, in fixed order.
    buckets: Vec<(&'static str, Vec<Value>)>,
    plain_drops_summary: Option<Value>,
    total_rows: usize,
}

/// Aggregate MIR control-flow rows by `(relation, file, line, normalized target, drop class)`
/// (`REQ-RUST-256.1 C`). Guard/resource drops stay individual; plain drops are summarized unless
/// `full`.
fn aggregate_hazard_rows(rows: &[ScopedEdgeRow], visible: &[usize], full: bool) -> HazardAggregate {
    #[derive(Default)]
    struct Acc {
        count: usize,
        display_target: Option<String>,
        owners: std::collections::BTreeSet<String>,
        guards: std::collections::BTreeSet<String>,
    }
    type GroupKey = (usize, u8, String, i64, Option<i64>, String, String, String);
    let mut groups: std::collections::BTreeMap<GroupKey, Acc> = std::collections::BTreeMap::new();
    let mut total_rows = 0usize;
    for row in rows {
        let Some(bucket) = hazard_bucket_for_relation(&row.relation) else {
            continue;
        };
        if !visible.contains(&bucket) {
            continue;
        }
        total_rows += 1;
        let (class_rank, drop_class) = if bucket == 1 {
            let inferred = parseltongue_core_row_types::classify_drop_significance(&row.target);
            let class = match row.detail.as_deref() {
                Some("guard") => "guard",
                Some("plain") => "plain",
                Some("resource") if inferred != "plain" => "resource",
                _ => inferred,
            };
            let rank = match class {
                "guard" => 0,
                "resource" => 1,
                _ => 2,
            };
            (rank, class.to_string())
        } else {
            (0, "none".to_string())
        };
        let canonical_target =
            parseltongue_core_row_types::canonicalize_mir_target_for_shard_dedup(&row.target);
        let key = (
            bucket,
            class_rank,
            row.file_path.clone(),
            row.line,
            (row.relation == "panic_abort").then_some(row.col),
            row.relation.clone(),
            parseltongue_core_row_types::normalize_mir_target_for_grouping(&canonical_target),
            drop_class,
        );
        let acc = groups.entry(key).or_default();
        acc.count += 1;
        let normalized_display =
            parseltongue_core_row_types::normalize_mir_target_for_grouping(&row.target);
        if acc
            .display_target
            .as_ref()
            .is_none_or(|prev| normalized_display.len() < prev.len())
        {
            acc.display_target = Some(normalized_display);
        }
        acc.owners
            .insert(parseltongue_core_row_types::strip_crate_disambiguator(
                &row.owner,
            ));
        acc.guards.extend(row.guard_types.iter().cloned());
    }

    let mut buckets: Vec<(&'static str, Vec<Value>)> = visible
        .iter()
        .map(|idx| (HAZARD_BUCKETS[*idx], Vec::new()))
        .collect();
    let mut plain_rows = 0usize;
    let mut plain_groups = 0usize;
    for ((bucket, _, file_path, line, col, relation, target, drop_class), acc) in groups {
        if bucket == 1 && drop_class == "plain" && !full {
            plain_rows += acc.count;
            plain_groups += 1;
            continue;
        }
        let mut obj = Map::new();
        obj.insert("relation".into(), json!(relation));
        obj.insert("file_path".into(), json!(file_path));
        obj.insert("line_start".into(), json!(line));
        if let Some(col) = col {
            obj.insert("col_start".into(), json!(col));
        }
        obj.insert("target".into(), json!(acc.display_target.unwrap_or(target)));
        obj.insert("drop_class".into(), json!(drop_class));
        obj.insert("count".into(), json!(acc.count));
        obj.insert("owner_count".into(), json!(acc.owners.len()));
        obj.insert(
            "sample_owners".into(),
            json!(acc.owners.iter().take(3).collect::<Vec<_>>()),
        );
        if !acc.guards.is_empty() {
            obj.insert("guard_types".into(), json!(acc.guards));
        }
        if let Some(slot) = visible.iter().position(|v| *v == bucket) {
            buckets[slot].1.push(Value::Object(obj));
        }
    }
    let plain_drops_summary = (plain_rows > 0).then(|| {
        json!({
            "count": plain_rows,
            "group_count": plain_groups,
            "note": "plain value drops (Vec/String/Box/...) are summarized; pass --full to list them",
        })
    });
    HazardAggregate {
        buckets,
        plain_drops_summary,
        total_rows,
    }
}

fn hazard_owner_matches(scope: &ResolvedSymbolScope, row: &ScopedEdgeRow) -> bool {
    // MIR paths are relative to the crate, while THIR includes the crate and disambiguator.
    let owner = parseltongue_core_row_types::strip_crate_disambiguator(&row.owner);
    if scope.classify_item_path(&owner).is_some() {
        return true;
    }
    if row.relation == "direct_fn_def" {
        return false;
    }
    // Bare names can collide with dependency definitions. Compare the workspace
    // crate before falling back to a shortened owner backed by a definition.
    if scope
        .classify_item_path(&format!("{}::{}", row.crate_name, owner))
        .is_some()
    {
        return true;
    }
    // rustc shortens unique MIR owners even inside a module. Only restore
    // a missing qualifier when a selected definition backs it in this file.
    owner == scope.last_segment()
        && scope.selected.iter().any(|def| {
            row_str(def, "def_file") == row.file_path
                && row_str(def, "symbol_id").split("::").next() == Some(row.crate_name.as_str())
        })
}

// A short impl search also returns unrelated namespaces and generic arguments.
// Reconstruct qualified names from the impl's LSIF module and its source header.
fn hazard_impl_spans(conn: &Connection, path: &[String], opts: &V2QueryOptions) -> Vec<ImplSpan> {
    let Some((name, namespace)) = path.split_last() else {
        return Vec::new();
    };
    let candidates = query_impl_rows(conn, name, false, opts);
    if candidates.is_empty() {
        return Vec::new();
    }
    let sites = if namespace.is_empty() {
        Vec::new()
    } else {
        fetch_json_rows(
            conn,
            "SELECT symbol_id, def_file, def_line FROM v2_ra_symbols
             WHERE symbol_id LIKE ?1 AND def_file IS NOT NULL",
            &[format!("%::impl::%{name}%")],
        )
        .into_iter()
        .filter_map(|site| {
            let (module, _) = row_str(&site, "symbol_id").split_once("::impl::")?;
            Some((
                row_str(&site, "def_file").to_owned(),
                row_i64(&site, "def_line"),
                split_item_path_segments(module),
            ))
        })
        .collect()
    };
    candidates
        .iter()
        .filter_map(|row| {
            let file = row_str(row, "file_path");
            let start = row_i64(row, "line_start");
            let end = row_i64(row, "line_end");
            let matches = ["trait_name", "impl_type"].iter().any(|field| {
                let item = split_item_path_segments(row_str(row, field));
                if item.last() != Some(name) {
                    return false;
                }
                item.ends_with(path)
                    || sites.iter().any(|(fp, line, module)| {
                        fp == file
                            && (start..=end).contains(line)
                            && [module.as_slice(), &item].concat().ends_with(path)
                    })
            });
            matches.then(|| (file.to_owned(), start, end))
        })
        .collect()
}

// THIR gives the test body a numbered name. MIR omits that suffix. Require
// the actual harness-to-body edge before treating the two names as aliases.
fn test_harness_body(call: &ScopedEdgeRow) -> Option<&str> {
    let (owner, _) = call.owner.split_once("::{closure#")?;
    let (body, number) = call.target.rsplit_once('#')?;
    (owner == body && number.parse::<u32>().is_ok()).then_some(body)
}

fn test_body_hazard_rows(
    conn: &Connection,
    scope: &ResolvedSymbolScope,
    predicate: &str,
) -> Vec<ScopedEdgeRow> {
    use parseltongue_core_row_types::strip_crate_disambiguator;
    if !scope.last_segment().contains('#') {
        return Vec::new();
    }
    let harnesses = fetch_edge_rows(
        conn,
        "relation='direct_fn_def' AND target LIKE ?1",
        &[format!("%{}", scope.last_segment())],
    );
    let mut rows = Vec::new();
    for call in harnesses {
        let Some(body) = test_harness_body(&call) else {
            continue;
        };
        let Some((_, relative)) = body.split_once("::") else {
            continue;
        };
        if scope.classify_item_path(&strip_crate_disambiguator(&call.target))
            != Some(ItemPathMatch::Direct)
        {
            continue;
        }
        let relative = relative.to_owned();
        rows.extend(fetch_edge_rows(
            conn,
            &format!("{predicate} AND build_config=?1 AND file_path=?2 AND owner=?3"),
            &[call.build_config, call.file_path, relative],
        ));
    }
    rows
}

fn dedup_hazard_sites(rows: &mut Vec<ScopedEdgeRow>, full: bool) {
    let mut seen = std::collections::HashSet::new();
    rows.retain(|r| {
        seen.insert((
            full.then(|| r.build_config.clone()),
            r.relation.clone(),
            parseltongue_core_row_types::strip_crate_disambiguator(&r.owner),
            parseltongue_core_row_types::canonicalize_mir_target_for_shard_dedup(&r.target),
            r.file_path.clone(),
            (r.line, r.col),
            r.basic_block.clone(),
            r.local_slot.clone(),
        ))
    });
}

fn collect_hazard_rows(
    conn: &Connection,
    trimmed: &str,
    scope: Option<&ResolvedSymbolScope>,
    impl_spans: &[ImplSpan],
    opts: &V2QueryOptions,
) -> Vec<ScopedEdgeRow> {
    // Old snapshots have only call rows for panic targets. Never mix these
    // with the new MIR evidence in the same build.
    let relation_predicate = format!(
        "(relation NOT IN {CALL_RELATIONS_SQL} OR
        (relation='direct_fn_def' AND NOT EXISTS (SELECT 1 FROM v2_edges p
        WHERE p.relation='panic_abort' AND p.build_config=v2_edges.build_config)))"
    );
    let mut rows = match scope {
        None => fetch_edge_rows(
            conn,
            &format!(
                "{relation_predicate} AND {}",
                sql_file_suffix_predicate("file_path")
            ),
            &[normalize_lookup_path(trimmed)],
        ),
        Some(scope) => {
            let mut rows = fetch_edge_rows(
                conn,
                &format!("{relation_predicate} AND owner LIKE ?1"),
                &[format!("%{}%", scope.last_segment())],
            );
            rows.retain(|row| hazard_owner_matches(scope, row));
            rows.extend(test_body_hazard_rows(conn, scope, &relation_predicate));
            rows.extend(fetch_impl_span_edges(conn, &relation_predicate, impl_spans));
            if let Some((method, parent)) = scope.query_segments.split_last()
                && parent
                    .last()
                    .is_some_and(|name| name.starts_with(char::is_uppercase))
            {
                let spans = hazard_impl_spans(conn, parent, opts);
                rows.extend(
                    fetch_impl_span_edges(conn, &relation_predicate, &spans)
                        .into_iter()
                        .filter(|r| extract_short_symbol_name(&r.owner) == *method),
                );
            }
            rows
        }
    };
    rows.retain_mut(|r| {
        if r.relation == "direct_fn_def" {
            if !parseltongue_core_row_types::is_panic_or_abort_target(&r.target) {
                return false;
            }
            r.relation = "panic_abort".to_string();
        }
        opts.file_filter
            .as_deref()
            .is_none_or(|filter| file_path_matches_suffix(&r.file_path, filter))
    });
    dedup_hazard_sites(&mut rows, opts.full);
    rows
}

// rustc prints Vec's default allocator and fully qualified standard paths in THIR.
fn receiver_key(ty: &str) -> String {
    ty.replace(' ', "")
        .replace(",std::alloc::Global>", ">")
        .replace(",alloc::alloc::Global>", ">")
        .replace("std::vec::", "")
        .replace("alloc::vec::", "")
}

fn delegated_method_spans(
    conn: &Connection,
    trait_name: &str,
    receiver: Option<&str>,
    opts: &V2QueryOptions,
) -> (Vec<ImplSpan>, bool) {
    let mut candidates = query_impl_rows(conn, trait_name, false, opts);
    candidates.retain(|row| extract_short_symbol_name(row_str(row, "trait_name")) == trait_name);
    let concrete = receiver.filter(|ty| {
        !ty.starts_with("dyn ") && !ty.contains("/#") && !matches!(*ty, "T" | "Self" | "_")
    });
    if let Some(ty) = concrete {
        let key = receiver_key(ty);
        let matches = |row: &Map<String, Value>| {
            let impl_ty = receiver_key(row_str(row, "impl_type"));
            key == impl_ty
                || key
                    .strip_suffix(&impl_ty)
                    .is_some_and(|prefix| prefix.ends_with("::"))
        };
        if candidates.iter().any(matches) {
            candidates.retain(matches);
        } else {
            // An array const parameter or a blanket impl can still match.
            let base = |s: &str| s.split(['<', ';']).next().unwrap_or_default().to_string();
            candidates.retain(|row| {
                row.get("is_blanket").and_then(Value::as_bool) == Some(true)
                    || (base(&receiver_key(row_str(row, "impl_type"))) == base(&key)
                        && !row_str(row, "impl_generics").is_empty())
            });
        }
    }
    let spans: std::collections::BTreeSet<_> = candidates
        .iter()
        .map(|row| {
            (
                row_str(row, "file_path").to_string(),
                row_i64(row, "line_start"),
                row_i64(row, "line_end"),
            )
        })
        .collect();
    let ambiguous = spans.len() > 1 || (concrete.is_none() && !spans.is_empty());
    (spans.into_iter().collect(), ambiguous)
}

/// Follow only the called method, once, with the receiver and build of each call site.
fn collect_hazard_rows_with_delegation(
    conn: &Connection,
    query: &str,
    scope: Option<&ResolvedSymbolScope>,
    impl_spans: &[ImplSpan],
    opts: &V2QueryOptions,
) -> (Vec<ScopedEdgeRow>, &'static str, Vec<String>, bool) {
    use parseltongue_core_row_types::{
        extract_trait_from_callee_target, strip_crate_disambiguator,
    };
    let qualified_spans = scope
        .filter(|scope| scope.query_segments.len() > 1 && !impl_spans.is_empty())
        .map(|scope| hazard_impl_spans(conn, &scope.query_segments, opts));
    let impl_spans = qualified_spans.as_deref().unwrap_or(impl_spans);
    let direct = collect_hazard_rows(conn, query, scope, impl_spans, opts);
    // Plain argument cleanup alone must not hide a wrapper's delegated hazards.
    let only_plain_drops = direct.iter().all(|row| {
        hazard_bucket_for_relation(&row.relation) == Some(1)
            && parseltongue_core_row_types::classify_drop_significance(&row.target) == "plain"
    });
    if !direct.is_empty()
        && (scope.is_none() || !only_plain_drops || opts.kind_filter.as_deref() == Some("drop"))
    {
        return (direct, "direct", Vec::new(), false);
    }
    let Some(scope) = scope else {
        return (Vec::new(), "none", Vec::new(), false);
    };
    let mut calls = fetch_edge_rows(
        conn,
        "relation='direct_fn_def' AND owner LIKE ?1",
        &[format!("%{}%", scope.last_segment())],
    );
    // A test harness is not a user-level hop. Include calls made by its actual body.
    let bodies: Vec<_> = calls
        .iter()
        .filter(|call| test_harness_body(call).is_some() && hazard_owner_matches(scope, call))
        .map(|call| (call.build_config.clone(), call.target.clone()))
        .collect();
    calls.retain(|r| {
        (hazard_owner_matches(scope, r)
            || bodies
                .iter()
                .any(|(build, body)| r.build_config == *build && r.owner == *body))
            && opts
                .file_filter
                .as_deref()
                .is_none_or(|filter| file_path_matches_suffix(&r.file_path, filter))
    });
    calls.extend(fetch_impl_span_edges(
        conn,
        "relation='direct_fn_def'",
        impl_spans,
    ));

    let mut delegated = Vec::new();
    let mut sources = std::collections::BTreeSet::new();
    let mut seen_calls = std::collections::HashSet::new();
    let mut ambiguous = false;
    let mut callee_opts = opts.clone();
    callee_opts.file_filter = None;
    callee_opts.full = true;
    for call in calls {
        let target = strip_crate_disambiguator(&call.target);
        if parseltongue_core_row_types::is_external_or_stdlib_target(&target, &Default::default())
            || !seen_calls.insert((
                call.build_config.clone(),
                target.clone(),
                call.secondary_type.clone(),
            ))
        {
            continue;
        }
        let mut rows = if let Some(name) = extract_trait_from_callee_target(&target) {
            let receiver = target
                .strip_prefix('<')
                .and_then(|s| s.split_once(" as "))
                .map(|(ty, _)| ty)
                .or(call.secondary_type.as_deref());
            let (spans, uncertain) = delegated_method_spans(conn, &name, receiver, &callee_opts);
            ambiguous |= uncertain;
            let method = extract_short_symbol_name(&target);
            fetch_impl_span_edges(
                conn,
                &format!("relation NOT IN {CALL_RELATIONS_SQL}"),
                &spans,
            )
            .into_iter()
            // MIR closure owners can end in `method::` after span extraction.
            .filter(|r| extract_short_symbol_name(&r.owner) == method)
            .collect()
        } else {
            let callee_scope = resolve_symbol_scope(conn, &target, &callee_opts, true);
            collect_hazard_rows(conn, &target, Some(&callee_scope), &[], &callee_opts)
        };
        rows.retain(|r| r.crate_name != call.crate_name || r.build_config == call.build_config);
        if !rows.is_empty() {
            sources.insert(target);
            delegated.extend(rows);
        }
    }
    if delegated.is_empty() {
        let mode = if direct.is_empty() { "none" } else { "direct" };
        return (direct, mode, Vec::new(), ambiguous);
    }
    delegated.extend(direct);
    dedup_hazard_sites(&mut delegated, opts.full);
    (
        delegated,
        "delegated_1hop",
        sources.into_iter().collect(),
        ambiguous,
    )
}

/// `parseltongue hazards <SYMBOL_OR_FILE> [--kind try|drop|guard|vtable|slice]`.
pub fn execute_symbol_hazards(
    db_path: &Path,
    workspace_root: &Path,
    query: &str,
    opts: &V2QueryOptions,
) -> Result<Value, V2StoreQueryError> {
    let _ = workspace_root;
    let visible = resolve_visible_hazard_buckets(opts)?;
    let conn = open_readonly_connection(db_path)?;
    let trimmed = query.trim();
    let mut missing_symbol = false;
    let (rows, hazard_scope, delegated_from, ambiguous) = if is_file_like_query(trimmed) {
        collect_hazard_rows_with_delegation(&conn, trimmed, None, &[], opts)
    } else {
        let scope = resolve_symbol_scope(&conn, trimmed, opts, true);
        let spans = query_matched_impl_spans(&conn, trimmed, opts);
        missing_symbol = scope.selected.is_empty() && spans.is_empty();
        collect_hazard_rows_with_delegation(&conn, trimmed, Some(&scope), &spans, opts)
    };
    let aggregate = aggregate_hazard_rows(&rows, &visible, opts.full);
    let cap = effective_row_limit(opts.limit);
    let hazard_summary = build_hazard_summary_lines(
        &aggregate.buckets,
        aggregate.plain_drops_summary.as_ref(),
        cap,
    );
    let mut hazards = Map::new();
    let mut total = 0usize;
    let mut returned = 0usize;
    for (name, groups) in aggregate.buckets {
        total += groups.len();
        let shown: Vec<Value> = groups.into_iter().take(cap).collect();
        returned += shown.len();
        hazards.insert(name.to_string(), Value::Array(shown));
    }
    if let Some(summary) = aggregate.plain_drops_summary {
        hazards.insert("plain_drops_summary".into(), summary);
    }
    let mut out = Map::new();
    out.insert("query".into(), json!(trimmed));
    out.insert("hazard_scope".into(), json!(hazard_scope));
    if total == 0 && aggregate.total_rows == 0 {
        let reason = if missing_symbol {
            "symbol_not_found"
        } else {
            "no_indexed_hazards"
        };
        out.insert("empty_reason".into(), json!(reason));
    }
    if ambiguous {
        out.insert("delegation_ambiguous".into(), json!(true));
    }
    if !delegated_from.is_empty() {
        out.insert("delegated_from_callees".into(), json!(delegated_from));
    }
    out.insert(
        "totals".into(),
        json!({ "rows": aggregate.total_rows, "groups": total }),
    );
    out.insert("total".into(), json!(total));
    out.insert("returned".into(), json!(returned));
    out.insert("truncated".into(), json!(returned < total));
    out.insert("hazard_summary".into(), json!(hazard_summary));
    out.insert("mir_hazards".into(), Value::Object(hazards));
    Ok(Value::Object(out))
}

// ----- diagnostics + cfg -----------------------------------------------------------------------

fn fetch_ordered_diagnostic_rows(conn: &Connection) -> Vec<Map<String, Value>> {
    let columns = "crate_name, file_path, line_start, line_end, col_start, severity, code, \
                   message, evidence_source";
    let rows = fetch_json_rows(
        conn,
        &format!(
            "SELECT {columns} FROM v2_diagnostics
             ORDER BY severity_rank, file_path, line_start, col_start, code, message"
        ),
        &[],
    );
    if !rows.is_empty() {
        return rows;
    }
    fetch_json_rows(
        conn,
        &format!(
            "SELECT {columns} FROM v2_diagnostics
             ORDER BY file_path, line_start, col_start, code, message"
        ),
        &[],
    )
}

fn is_inactive_code_row(row: &Map<String, Value>) -> bool {
    row_str(row, "code").contains("inactive_code")
}

struct CfgStatusEvidence {
    inactive_code_files: Vec<String>,
    workspace_inactive_file_count: usize,
    inactive_regions: Vec<Value>,
    inactive_feature_hint: Option<String>,
}

/// Evidence-backed cfg status (`REQ-RUST-257.1 B-C`). A feature hint is emitted only when a
/// `feature = "x" is disabled` region covers the queried file or definition span, `x` is a real
/// workspace feature, and `x` is not already enabled in the indexed build.
fn compute_cfg_status_evidence(
    snapshot: &CfgSnapshot,
    ctx: &SnapshotQueryContext,
    diagnostic_rows: &[Map<String, Value>],
    trimmed: &str,
    is_file_query: bool,
    related_files: &std::collections::BTreeSet<String>,
    definition_sites: &[(String, i64)],
) -> CfgStatusEvidence {
    let is_related = |file: &str| {
        related_files
            .iter()
            .any(|rf| paths_refer_to_same_file(file, rf))
    };
    let mut inactive_regions = Vec::new();
    let mut any_parsed = false;
    let mut any_covering = false;
    let mut hint_features: Vec<String> = Vec::new();
    let mut hint_site: Option<String> = None;

    for row in diagnostic_rows.iter().filter(|r| is_inactive_code_row(r)) {
        let file = row_str(row, "file_path");
        if !is_related(file) {
            continue;
        }
        let (ls, le) = (row_i64(row, "line_start"), row_i64(row, "line_end"));
        let message = row_str(row, "message");
        let parsed = parseltongue_core_row_types::parse_cfg_inactive_message(message);
        if ctx.meta_rows.len() > 1 || (!snapshot.legacy && !snapshot.matches(file, None)) {
            continue;
        }
        if let Some((kind, Some(name), polarity)) = &parsed
            && kind == "feature"
            && !snapshot.legacy
            && snapshot.feature(Some(file), None, name) != Some(polarity == "needs_disabled")
        {
            continue;
        }
        let mut region = Map::new();
        region.insert("file_path".into(), json!(file));
        region.insert("lines".into(), json!([ls, le]));
        region.insert("message".into(), json!(message));
        if let Some((kind, feature, polarity)) = &parsed {
            region.insert("cfg_atom_kind".into(), json!(kind));
            if let Some(feature) = feature {
                region.insert("cfg_feature".into(), json!(feature));
            }
            region.insert("cfg_polarity".into(), json!(polarity));
        }
        inactive_regions.push(Value::Object(region));

        let covers = is_file_query
            || definition_sites.iter().any(|(def_file, def_line)| {
                paths_refer_to_same_file(file, def_file)
                    && ls <= *def_line
                    && *def_line <= le.max(ls)
            });
        if !covers {
            continue;
        }
        any_covering = true;
        let Some((kind, feature, polarity)) = parsed else {
            continue;
        };
        any_parsed = true;
        if kind == "feature"
            && polarity == "needs_enabled"
            && let Some(feature) = feature
            && ctx.available_features.contains(&feature)
            && snapshot.feature(Some(file), None, &feature) == Some(false)
        {
            if hint_site.is_none() {
                hint_site = Some(format!("{file}:{ls}-{le}"));
            }
            if !hint_features.contains(&feature) {
                hint_features.push(feature);
            }
        }
    }

    let workspace_inactive_file_count = ctx.inactive_code_files.len();
    let inactive_code_files: Vec<String> = ctx
        .inactive_code_files
        .iter()
        .filter(|f| f.contains(trimmed) || is_related(f))
        .cloned()
        .collect();

    let inactive_feature_hint = if ctx.meta_rows.len() != 1
        || (!snapshot.legacy && ctx.freshness == SnapshotFreshnessState::Stale)
    {
        None
    } else if any_parsed {
        // Precise evidence: never guess, never hint from a stale snapshot
        match (&hint_site, ctx.freshness) {
            (Some(site), freshness)
                if !hint_features.is_empty() && freshness != SnapshotFreshnessState::Stale =>
            {
                let features = hint_features.join(",");
                Some(format!(
                    "Code at {site} is inactive because feature `{features}` is disabled in the indexed build; run `parseltongue index_workspace_code_graph --features {features}` to index it"
                ))
            }
            _ => None,
        }
    } else if is_file_query && !snapshot.legacy && !inactive_code_files.is_empty() {
        snapshot.module_hint(trimmed)
    } else if snapshot.legacy && is_file_query && (any_covering || !inactive_code_files.is_empty())
    {
        // Atom-less evidence (pre-v2.1.0 snapshots, or a file excluded from the module tree by a
        // cfg on its `mod` declaration): the whole file is inactive, list not-yet-enabled features
        let candidates: Vec<&str> = ctx
            .available_features
            .iter()
            .filter(|f| snapshot.feature(Some(trimmed), None, f) == Some(false))
            .map(String::as_str)
            .collect();
        let sample = candidates
            .iter()
            .take(5)
            .copied()
            .collect::<Vec<_>>()
            .join(",");
        if candidates.is_empty() {
            None
        } else if candidates.len() > 5 {
            Some(format!(
                "Code in this file/symbol is inactive under current features; try parseltongue index_workspace_code_graph --features {sample} ({} workspace features total; run `parseltongue index_workspace_code_graph` to list all)",
                ctx.available_features.len()
            ))
        } else {
            Some(format!(
                "Code in this file/symbol is inactive under current features; try parseltongue index_workspace_code_graph --features {sample}"
            ))
        }
    } else {
        None
    };

    CfgStatusEvidence {
        inactive_code_files,
        workspace_inactive_file_count,
        inactive_regions,
        inactive_feature_hint,
    }
}

fn cfg_related_files(
    trimmed: &str,
    is_file_query: bool,
    scope: Option<&ResolvedSymbolScope>,
) -> (std::collections::BTreeSet<String>, Vec<(String, i64)>) {
    let mut related = std::collections::BTreeSet::new();
    let mut sites = Vec::new();
    if is_file_query {
        related.insert(normalize_lookup_path(trimmed));
    }
    if let Some(scope) = scope {
        sites = scope.definition_sites();
        for d in &scope.selected {
            if let Some(f) = d.get("def_file").and_then(Value::as_str) {
                related.insert(f.to_string());
            }
        }
    }
    (related, sites)
}

fn append_file_activity(
    out: &mut Map<String, Value>,
    root: &Path,
    query: &str,
    active: Option<bool>,
    diagnostics: &[Map<String, Value>],
) {
    out.insert("file_active".into(), json!(active));
    if active.is_none() {
        let reason = if is_file_like_query(query) && !root.join(query).is_file() {
            "file not found"
        } else {
            "mixed or missing build evidence"
        };
        out.insert("file_activity_unknown_reason".into(), json!(reason));
    }
    if active == Some(false) {
        let reason = diagnostics
            .iter()
            .find(|row| {
                is_inactive_code_row(row)
                    && paths_refer_to_same_file(row_str(row, "file_path"), query)
            })
            .map(|row| {
                format!(
                    "{}:{} — {}",
                    row_str(row, "file_path"),
                    row_i64(row, "line_start"),
                    row_str(row, "message")
                )
            })
            .unwrap_or_else(|| {
                format!("{query} is listed in inactive_code_files for the indexed build")
            });
        out.insert("file_inactive_reason".into(), json!(reason));
    }
}

/// `parseltongue cfg <SYMBOL_OR_FILE>` or `parseltongue cfg --feature <F>`.
pub fn execute_cfg_status_query(
    db_path: &Path,
    workspace_root: &Path,
    query: &str,
    opts: &V2QueryOptions,
) -> Result<Value, V2StoreQueryError> {
    let conn = open_readonly_connection(db_path)?;
    let ctx = load_snapshot_query_context(db_path, workspace_root);
    let diagnostics = fetch_ordered_diagnostic_rows(&conn);

    let snapshot = CfgSnapshot::load(workspace_root, &ctx.meta_rows);
    let diagnostics = if ctx.meta_rows.len() > 1 {
        Vec::new()
    } else {
        diagnostics
    };
    if let Some(feature_raw) = opts.feature_filter.as_deref() {
        let raw = feature_raw.trim();
        let (package, feature) = raw
            .split_once('/')
            .map_or((None, raw), |(name, f)| (Some(name), f));
        if !snapshot.legacy && !snapshot.declared(package, feature) {
            return Err(V2StoreQueryError::InvalidRequest {
                detail: format!("unknown workspace feature '{raw}'"),
            });
        }
        let positional = is_file_like_query(query).then_some(query);
        let filter = opts.file_filter.as_deref().or(positional);
        let feature_enabled = snapshot.feature(filter, package, feature);
        let mut all_sites = Vec::new();
        for rel_path in collect_workspace_rs_files(workspace_root) {
            if filter.is_some_and(|f| !paths_refer_to_same_file(&rel_path, f))
                || !snapshot.matches(&rel_path, package)
            {
                continue;
            }
            all_sites.extend(snapshot.gates(&rel_path, &diagnostics, Some(feature)));
        }
        let total = all_sites.len();
        let shown: Vec<Value> = all_sites
            .into_iter()
            .take(effective_row_limit(opts.limit))
            .collect();
        return Ok(json!({
            "feature": raw,
            "feature_enabled_in_snapshot": feature_enabled,
            "freshness": ctx.freshness.as_str(),
            "features_indexed": ctx.features_indexed,
            "available_features": ctx.available_features,
            "total": total,
            "returned": shown.len(),
            "truncated": shown.len() < total,
            "feature_sites": shown,
            "cfg_status": {
                "inactive_code_files": ctx.inactive_code_files,
                "workspace_inactive_file_count": ctx.inactive_code_files.len(),
            },
        }));
    }

    let trimmed = query.trim();
    let is_file_query = is_file_like_query(trimmed);
    let scope = (!is_file_query).then(|| resolve_symbol_scope(&conn, trimmed, opts, false));
    let (mut related, sites) = cfg_related_files(trimmed, is_file_query, scope.as_ref());
    // RA can lack selected-feature definitions. Use exact gated item names as a fallback.
    let fallback = !is_file_query && related.is_empty() && !trimmed.is_empty();
    let matches_symbol = |preview: &str| {
        preview
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .any(|word| word == trimmed)
    };
    if fallback {
        for file in collect_workspace_rs_files(workspace_root) {
            if snapshot.matches(&file, None)
                && opts
                    .file_filter
                    .as_deref()
                    .is_none_or(|filter| paths_refer_to_same_file(&file, filter))
                && let Ok(src) = std::fs::read_to_string(workspace_root.join(&file))
                && parseltongue_core_row_types::scan_source_for_all_cfgs(&src)
                    .iter()
                    .any(|gate| matches_symbol(&gate.item_preview))
            {
                related.insert(file);
            }
        }
    }
    let evidence = compute_cfg_status_evidence(
        &snapshot,
        &ctx,
        &diagnostics,
        trimmed,
        is_file_query,
        &related,
        &sites,
    );
    let inactive_region_count = evidence.inactive_regions.len();
    let regions: Vec<Value> = evidence
        .inactive_regions
        .into_iter()
        .take(effective_row_limit(opts.limit))
        .collect();
    let file_active =
        cfg_snapshot::consensus(related.iter().map(|file| snapshot.file_active(file)));
    let mut cfg_obj = Map::new();
    append_file_activity(
        &mut cfg_obj,
        workspace_root,
        trimmed,
        file_active,
        &diagnostics,
    );
    cfg_obj.insert(
        "inactive_code_files".into(),
        json!(evidence.inactive_code_files),
    );
    let mut cfg_gates: Vec<Value> = related
        .iter()
        .flat_map(|path| snapshot.gates(path, &diagnostics, None))
        .filter(|gate| !fallback || gate["item_preview"].as_str().is_some_and(matches_symbol))
        .collect();
    let total = cfg_gates.len();
    cfg_gates.truncate(effective_row_limit(opts.limit));
    let returned = cfg_gates.len();
    cfg_obj.insert("cfg_gates".into(), Value::Array(cfg_gates));
    cfg_obj.insert("inactive_region_count".into(), json!(inactive_region_count));
    cfg_obj.insert(
        "inactive_regions_truncated".into(),
        json!(regions.len() < inactive_region_count),
    );
    cfg_obj.insert(
        "workspace_inactive_file_count".into(),
        json!(evidence.workspace_inactive_file_count),
    );
    cfg_obj.insert("inactive_regions".into(), Value::Array(regions));
    cfg_obj.insert(
        "inactive_feature_hint".into(),
        json!(evidence.inactive_feature_hint),
    );
    Ok(json!({
        "query": trimmed,
        "freshness": ctx.freshness.as_str(),
        "features_indexed": ctx.features_indexed,
        "total": total,
        "returned": returned,
        "truncated": returned < total,
        "cfg_status": Value::Object(cfg_obj),
    }))
}

/// `parseltongue diag [FILE] [--severity S] [--include-inactive]`.
pub fn execute_diagnostics_query(
    db_path: &Path,
    workspace_root: &Path,
    file_query: Option<&str>,
    opts: &V2QueryOptions,
) -> Result<Value, V2StoreQueryError> {
    let ctx = load_snapshot_query_context(db_path, workspace_root);
    let conn = open_readonly_connection(db_path)?;
    let file_scope = file_query
        .map(str::trim)
        .filter(|f| !f.is_empty())
        .or(opts.file_filter.as_deref());
    let severity = opts
        .severity_filter
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let scoped_rows: Vec<Map<String, Value>> = fetch_ordered_diagnostic_rows(&conn)
        .into_iter()
        .filter(|r| {
            severity
                .as_deref()
                .is_none_or(|s| row_str(r, "severity").eq_ignore_ascii_case(s))
        })
        .filter(|r| file_scope.is_none_or(|f| paths_refer_to_same_file(row_str(r, "file_path"), f)))
        .collect();
    let hidden_inactive_count = if opts.include_inactive {
        0
    } else {
        scoped_rows
            .iter()
            .filter(|r| is_inactive_code_row(r))
            .count()
    };
    let matching: Vec<Map<String, Value>> = if opts.include_inactive {
        scoped_rows
    } else {
        scoped_rows
            .into_iter()
            .filter(|r| !is_inactive_code_row(r))
            .collect()
    };
    let total = matching.len();
    let diagnostics = truncate_to_json(&matching, opts.limit, |r| Value::Object(r.clone()));
    let mut out = Map::new();
    out.insert("file".into(), json!(file_scope));
    // Diagnostics are replaced per attempt, even for a retained snapshot.
    let latest = ctx
        .meta_rows
        .iter()
        .max_by_key(|meta| meta.indexed_at_epoch_ms);
    if ctx.meta_rows.len() > 1
        && let Some(meta) = latest
    {
        out.insert("diagnostic_features_csv".into(), json!(meta.features_csv));
        out.insert(
            "diagnostic_scope".into(),
            json!("latest index only, multiple feature sets indexed"),
        );
    }
    out.insert("include_inactive".into(), json!(opts.include_inactive));
    let status = latest.map_or("unavailable", |meta| meta.ra_diagnostics_status.as_str());
    out.insert("freshness".into(), json!(ctx.freshness.as_str()));
    out.insert("ra_diagnostics_status".into(), json!(status));
    out.insert(
        "ra_diagnostics_timed_out".into(),
        json!(status == "timed_out"),
    );
    out.insert("hidden_inactive_count".into(), json!(hidden_inactive_count));
    if hidden_inactive_count > 0 {
        out.insert(
            "note".into(),
            json!(format!(
                "{hidden_inactive_count} inactive_code diagnostic(s) hidden by default; pass --include-inactive to include them"
            )),
        );
    }
    out.insert("total".into(), json!(total));
    out.insert("returned".into(), json!(diagnostics.len()));
    out.insert("truncated".into(), json!(diagnostics.len() < total));
    out.insert("diagnostics".into(), Value::Array(diagnostics));
    Ok(Value::Object(out))
}

// ----- references + outline --------------------------------------------------------------------

fn query_reference_rows(
    conn: &Connection,
    scope: &ResolvedSymbolScope,
    opts: &V2QueryOptions,
) -> Vec<Map<String, Value>> {
    let last = scope.last_segment().to_string();
    let mut rows = fetch_json_rows(
        conn,
        "SELECT symbol_id, symbol_kind, ref_kind, file_path, line_start, col_start
         FROM v2_ra_references WHERE symbol_short = ?1
         ORDER BY file_path, line_start, col_start, symbol_id, ref_kind",
        std::slice::from_ref(&last),
    );
    let selected: std::collections::HashSet<String> =
        scope.selected_symbol_ids().into_iter().collect();
    rows.retain(|r| {
        let id = row_str(r, "symbol_id");
        if selected.contains(id) {
            return true;
        }
        // Out-of-scope definitions (dependencies / other files) are dropped; ids with no
        // definition row at all are kept only when nothing was excluded
        let path = split_item_path_segments(id);
        !scope.excluded_paths.contains(&path)
            && match_query_segments(&path, &scope.query_segments) == Some(ItemPathMatch::Direct)
            && scope.file_scope_mode != Some("definition")
    });
    if scope.file_scope_mode == Some("edge_location")
        && let Some(filter) = opts.file_filter.as_deref()
    {
        rows.retain(|r| file_path_matches_suffix(row_str(r, "file_path"), filter));
    }
    rows
}

/// `parseltongue refs <SYMBOL>`: rust-analyzer reference sites, workspace-only by default.
pub fn execute_symbol_refs(
    db_path: &Path,
    workspace_root: &Path,
    query: &str,
    opts: &V2QueryOptions,
) -> Result<Value, V2StoreQueryError> {
    let conn = open_readonly_connection(db_path)?;
    let (scope, _) = resolve_scope_with_aliases(&conn, workspace_root, query.trim(), opts, true);
    let rows = query_reference_rows(&conn, &scope, opts);
    let total = rows.len();
    let references = truncate_to_json(&rows, opts.limit, |r| Value::Object(r.clone()));
    let mut out = Map::new();
    out.insert("query".into(), json!(query.trim()));
    if let Some(fs) = file_scope_json(&scope, opts) {
        out.insert("file_scope".into(), fs);
    }
    out.insert("total".into(), json!(total));
    out.insert("returned".into(), json!(references.len()));
    out.insert("truncated".into(), json!(references.len() < total));
    out.insert(
        "dependency_collisions".into(),
        json!(scope.dependency_collisions),
    );
    out.insert("references".into(), Value::Array(references));
    if total == 0 {
        let reason = if scope.selected.is_empty() {
            "symbol_not_found"
        } else {
            "no_indexed_references"
        };
        out.insert("empty_reason".into(), json!(reason));
    }
    append_symbol_coverage(&mut out, &snapshot_metadata_from_connection(&conn)?);
    Ok(Value::Object(out))
}

struct FileOutline {
    symbols: Vec<Value>,
    counts: Value,
}

fn build_file_outline(conn: &Connection, file_query: &str) -> FileOutline {
    let param = [normalize_lookup_path(file_query)];
    let symbols: Vec<Value> = fetch_json_rows(
        conn,
        &format!(
            "SELECT symbol_short, symbol_kind, def_line, symbol_id FROM v2_ra_symbols
             WHERE {} ORDER BY def_line, symbol_id",
            sql_file_suffix_predicate("def_file")
        ),
        &param,
    )
    .into_iter()
    .map(Value::Object)
    .collect();
    let file_pred = sql_file_suffix_predicate("file_path");
    let count = |sql: String| count_sql_rows(conn, &sql, &param);
    let counts = json!({
        "symbols": symbols.len(),
        "call_edges": count(format!(
            "SELECT COUNT(*) FROM v2_edges WHERE relation IN {CALL_RELATIONS_SQL} AND {file_pred}"
        )),
        "hazards": count(format!(
            "SELECT COUNT(*) FROM v2_edges WHERE relation NOT IN {CALL_RELATIONS_SQL} AND {file_pred}"
        )),
        "impls": count(format!("SELECT COUNT(*) FROM v2_trait_impls WHERE {file_pred}")),
        "diagnostics": count(format!(
            "SELECT COUNT(*) FROM v2_diagnostics WHERE code NOT LIKE '%inactive_code%' AND {file_pred}"
        )),
        "inactive_regions": count(format!(
            "SELECT COUNT(*) FROM v2_diagnostics WHERE code LIKE '%inactive_code%' AND {file_pred}"
        )),
    });
    FileOutline { symbols, counts }
}

/// `parseltongue outline <FILE>`: symbols defined in the file ordered by line, plus counts.
pub fn execute_file_outline(
    db_path: &Path,
    workspace_root: &Path,
    file_query: &str,
    opts: &V2QueryOptions,
) -> Result<Value, V2StoreQueryError> {
    let conn = open_readonly_connection(db_path)?;
    let ctx = load_snapshot_query_context(db_path, workspace_root);
    let trimmed = file_query.trim();
    let mut outline = build_file_outline(&conn, trimmed);
    let hidden_inactive_diagnostics = outline
        .counts
        .get("inactive_regions")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    if let Some(counts_obj) = outline.counts.as_object_mut() {
        counts_obj.insert(
            "hidden_inactive_diagnostics".into(),
            json!(hidden_inactive_diagnostics),
        );
    }
    let file_active = CfgSnapshot::load(workspace_root, &ctx.meta_rows).file_active(trimmed);
    let total = outline.symbols.len();
    let symbols: Vec<Value> = outline
        .symbols
        .into_iter()
        .take(effective_row_limit(opts.limit))
        .collect();
    let mut out = Map::new();
    out.insert("file".into(), json!(trimmed));
    let diagnostics = if file_active == Some(false) {
        fetch_ordered_diagnostic_rows(&conn)
    } else {
        Vec::new()
    };
    append_file_activity(&mut out, workspace_root, trimmed, file_active, &diagnostics);
    append_symbol_coverage(&mut out, &ctx.meta_rows);
    out.insert("total".into(), json!(total));
    out.insert("returned".into(), json!(symbols.len()));
    out.insert("truncated".into(), json!(symbols.len() < total));
    out.insert("counts".into(), outline.counts);
    out.insert("symbols".into(), Value::Array(symbols));
    Ok(Value::Object(out))
}

// ----- bounded inspect card --------------------------------------------------------------------

/// One trimmable list inside the inspect card. `key` is a dotted JSON path.
struct InspectSection {
    key: &'static str,
    items: Vec<Value>,
    total: usize,
}

/// Section keys ordered from most to least important; trimming removes from the least important
/// among the currently largest sections first.
const INSPECT_SECTION_PRIORITY: [&str; 15] = [
    "definitions",
    "outline.symbols",
    "calls.incoming",
    "calls.outgoing",
    "trait_impls.verified_impls",
    "mir_hazards.lock_guards_held",
    "mir_hazards.lock_guards_released",
    "mir_hazards.panic_abort",
    "mir_hazards.implicit_try",
    "mir_hazards.drops_and_unwind",
    "mir_hazards.vtables",
    "mir_hazards.slice_unsize",
    "trait_impls.structural_impls",
    "diagnostics",
    "cfg_status.inactive_regions",
];

fn insert_at_dotted_path(root: &mut Map<String, Value>, key: &str, value: Value) {
    match key.split_once('.') {
        None => {
            root.insert(key.to_string(), value);
        }
        Some((parent, child)) => {
            let slot = root
                .entry(parent.to_string())
                .or_insert_with(|| Value::Object(Map::new()));
            if let Value::Object(obj) = slot {
                obj.insert(child.to_string(), value);
            }
        }
    }
}

fn render_inspect_card(
    header: &Map<String, Value>,
    extras: &[(&'static str, Value)],
    sections: &[InspectSection],
    caps: &[usize],
    max_bytes: usize,
    trimmed: bool,
) -> Value {
    let mut card = header.clone();
    let mut totals = Map::new();
    for (section, cap) in sections.iter().zip(caps) {
        let shown: Vec<Value> = section.items.iter().take(*cap).cloned().collect();
        totals.insert(
            section.key.to_string(),
            json!({
                "total": section.total,
                "returned": shown.len(),
                "truncated": shown.len() < section.total,
            }),
        );
        insert_at_dotted_path(&mut card, section.key, Value::Array(shown));
    }
    for (key, value) in extras {
        insert_at_dotted_path(&mut card, key, value.clone());
    }
    card.insert("section_totals".into(), Value::Object(totals));
    card.insert(
        "byte_budget".into(),
        json!({ "max_bytes": max_bytes, "trimmed": trimmed }),
    );
    Value::Object(card)
}

/// Enforce the hard byte budget by lowering section caps (never by cutting serialized bytes), so
/// the result is always valid JSON with honest `section_totals` (`REQ-RUST-253.1 B`).
fn assemble_bounded_inspect_card(
    header: &Map<String, Value>,
    extras: &[(&'static str, Value)],
    sections: &[InspectSection],
    max_bytes: usize,
) -> Value {
    let mut caps: Vec<usize> = sections.iter().map(|s| s.items.len()).collect();
    let card = render_inspect_card(header, extras, sections, &caps, max_bytes, false);
    if max_bytes == 0 || serialized_json_len(&card) <= max_bytes {
        return card;
    }
    let priority = |key: &str| {
        INSPECT_SECTION_PRIORITY
            .iter()
            .position(|k| *k == key)
            .unwrap_or(INSPECT_SECTION_PRIORITY.len())
    };
    // Largest section first; among equals the least important one gives up a row
    let pick_victim = |caps: &[usize]| -> Option<usize> {
        caps.iter()
            .enumerate()
            .filter(|(_, cap)| **cap > 0)
            .max_by_key(|(idx, cap)| (**cap, priority(sections[*idx].key)))
            .map(|(idx, _)| idx)
    };
    let item_sizes: Vec<Vec<usize>> = sections
        .iter()
        .map(|s| s.items.iter().map(|i| serialized_json_len(i) + 1).collect())
        .collect();
    let mut estimate = serialized_json_len(&render_inspect_card(
        header, extras, sections, &caps, max_bytes, true,
    ));
    while estimate > max_bytes {
        let Some(victim) = pick_victim(&caps) else {
            break;
        };
        caps[victim] -= 1;
        estimate = estimate.saturating_sub(item_sizes[victim][caps[victim]]);
    }
    loop {
        let card = render_inspect_card(header, extras, sections, &caps, max_bytes, true);
        if serialized_json_len(&card) <= max_bytes {
            return card;
        }
        let Some(victim) = pick_victim(&caps) else {
            break;
        };
        caps[victim] -= 1;
    }
    // Budget smaller than the empty card: degrade to totals only, then to the bare marker
    let mut minimal = Map::new();
    for key in ["query", "query_kind"] {
        if let Some(v) = header.get(key) {
            minimal.insert(key.to_string(), v.clone());
        }
    }
    let totals: Map<String, Value> = sections
        .iter()
        .map(|s| (s.key.to_string(), json!(s.total)))
        .collect();
    minimal.insert("section_row_totals".into(), Value::Object(totals));
    minimal.insert(
        "byte_budget".into(),
        json!({ "max_bytes": max_bytes, "trimmed": true, "minimal": true }),
    );
    let minimal = Value::Object(minimal);
    if serialized_json_len(&minimal) <= max_bytes {
        return minimal;
    }
    let marker = json!({ "byte_budget": { "max_bytes": max_bytes, "trimmed": true } });
    if serialized_json_len(&marker) <= max_bytes {
        marker
    } else {
        json!({})
    }
}

fn normalize_inspect_section_name(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "defs" | "def" | "definitions" => Some("defs"),
        "impls" | "impl" | "trait_impls" => Some("impls"),
        "calls" | "callers" | "callees" | "incoming" | "outgoing" => Some("calls"),
        "hazards" | "hazard" | "mir_hazards" | "mir" => Some("hazards"),
        "cfg" | "cfg_status" => Some("cfg"),
        "diag" | "diagnostics" | "diags" => Some("diag"),
        "outline" => Some("outline"),
        _ => None,
    }
}

fn into_capped_section(key: &'static str, mut items: Vec<Value>, cap: usize) -> InspectSection {
    let total = items.len();
    items.truncate(cap);
    InspectSection { key, items, total }
}

/// Bounded, deterministic context card for `parseltongue inspect` (`REQ-RUST-253.1 B-C`).
///
/// Symbol queries return definitions, grouped impls, per-bucket calls, aggregated MIR hazards,
/// evidence-backed cfg status and diagnostics, each capped at `opts.limit` rows. File queries
/// return a compact outline plus counts instead of every call edge. The serialized card never
/// exceeds `opts.max_bytes` (0 disables the budget).
pub fn execute_unified_symbol_inspect_with_options(
    db_path: &Path,
    workspace_root: &Path,
    query: &str,
    opts: &V2QueryOptions,
) -> Result<Value, V2StoreQueryError> {
    let conn = open_readonly_connection(db_path)?;
    let ctx = load_snapshot_query_context(db_path, workspace_root);
    let trimmed = query.trim();
    let is_file_query = is_file_like_query(trimmed);
    let cap = effective_row_limit(opts.limit);

    let requested: Vec<&'static str> = match &opts.sections {
        Some(names) => names
            .iter()
            .filter_map(|n| normalize_inspect_section_name(n))
            .collect(),
        None if is_file_query => vec!["outline", "impls", "cfg", "diag"],
        None => vec!["defs", "impls", "calls", "hazards", "cfg", "diag"],
    };
    let wants = |name: &str| requested.contains(&name);

    let mut header = Map::new();
    header.insert("query".into(), json!(trimmed));
    header.insert(
        "query_kind".into(),
        json!(if is_file_query { "file" } else { "symbol" }),
    );
    header.insert("freshness".into(), json!(ctx.freshness.as_str()));
    header.insert("features_indexed".into(), json!(ctx.features_indexed));
    append_symbol_coverage(&mut header, &ctx.meta_rows);
    header.insert(
        "available_feature_count".into(),
        json!(ctx.available_features.len()),
    );
    header.insert("cbm_project_name".into(), json!(ctx.cbm_project_name));

    let mut sections: Vec<InspectSection> = Vec::new();
    let mut extras: Vec<(&'static str, Value)> = Vec::new();

    let scope = (!is_file_query).then(|| {
        let (scope, aliases) =
            resolve_scope_with_aliases(&conn, workspace_root, trimmed, opts, true);
        if !aliases.is_empty() {
            header.insert("aliases".into(), Value::Array(aliases));
        }
        scope
    });
    if let Some(scope) = &scope {
        header.insert(
            "dependency_collisions".into(),
            json!(scope.dependency_collisions),
        );
        if let Some(fs) = file_scope_json(scope, opts) {
            header.insert("file_scope".into(), fs);
        }
        if wants("defs") {
            let defs: Vec<Value> = scope.selected.iter().cloned().map(Value::Object).collect();
            sections.push(into_capped_section("definitions", defs, cap));
        }
    }

    let impl_rows = query_impl_rows(&conn, trimmed, is_file_query, opts);
    let impl_spans: Vec<ImplSpan> = impl_rows
        .iter()
        .map(|r| {
            (
                row_str(r, "file_path").to_string(),
                row_i64(r, "line_start"),
                row_i64(r, "line_end"),
            )
        })
        .collect();

    if is_file_query && (wants("outline") || opts.sections.is_none()) {
        let outline = build_file_outline(&conn, trimmed);
        extras.push(("counts", outline.counts));
        sections.push(into_capped_section("outline.symbols", outline.symbols, cap));
    }

    if wants("impls") {
        let (verified, structural): (Vec<Value>, Vec<Value>) =
            build_impl_entries(&impl_rows, opts.full)
                .into_iter()
                .partition(|entry| {
                    matches!(
                        entry["evidence_source"].as_str(),
                        Some("rustc_thir_verified" | "rustc_thir_macro_impl" | "rustc_thir_impl")
                    )
                });
        sections.push(into_capped_section(
            "trait_impls.verified_impls",
            verified,
            cap,
        ));
        sections.push(into_capped_section(
            "trait_impls.structural_impls",
            structural,
            cap,
        ));
    }

    if wants("calls") {
        let (mut outgoing, incoming): (Vec<ScopedEdgeRow>, Vec<ScopedEdgeRow>) = match &scope {
            Some(scope) => (
                collect_call_bucket(&conn, scope, opts, false, &impl_spans).edges,
                collect_call_bucket(&conn, scope, opts, true, &[]).edges,
            ),
            None => {
                let mut rows = fetch_edge_rows(
                    &conn,
                    &format!(
                        "relation IN {CALL_RELATIONS_SQL} AND {}",
                        sql_file_suffix_predicate("file_path")
                    ),
                    &[normalize_lookup_path(trimmed)],
                );
                if let Some(filter) = opts.file_filter.as_deref() {
                    rows.retain(|r| file_path_matches_suffix(&r.file_path, filter));
                }
                (rows, Vec::new())
            }
        };
        sort_callees_workspace_first(&mut outgoing, &ctx.indexed_packages);
        for (key, edges) in [("calls.outgoing", outgoing), ("calls.incoming", incoming)] {
            let total = edges.len();
            let items: Vec<Value> = edges.iter().take(cap).map(ScopedEdgeRow::to_json).collect();
            sections.push(InspectSection { key, items, total });
        }
    }

    let diagnostic_rows = fetch_ordered_diagnostic_rows(&conn);
    let (mut related_files, definition_sites) =
        cfg_related_files(trimmed, is_file_query, scope.as_ref());

    let mut inspect_hazard_rows_count = 0usize;
    if wants("hazards") {
        let visible = resolve_visible_hazard_buckets(opts)?;
        let (rows, hazard_scope, delegated_from, ambiguous) =
            collect_hazard_rows_with_delegation(&conn, trimmed, scope.as_ref(), &impl_spans, opts);
        inspect_hazard_rows_count = rows.len();
        let aggregate = aggregate_hazard_rows(&rows, &visible, opts.full);
        let summary_cap = if cap == 0 { 12 } else { cap.min(12) };
        let hazard_summary = build_hazard_summary_lines(
            &aggregate.buckets,
            aggregate.plain_drops_summary.as_ref(),
            summary_cap,
        );
        extras.push(("mir_hazards.hazard_scope", json!(hazard_scope)));
        if ambiguous {
            extras.push(("mir_hazards.delegation_ambiguous", json!(true)));
        }
        if !delegated_from.is_empty() {
            extras.push(("mir_hazards.delegated_from_callees", json!(delegated_from)));
        }
        if !hazard_summary.is_empty() {
            extras.push(("mir_hazards.hazard_summary", json!(hazard_summary)));
        }
        for (name, groups) in aggregate.buckets {
            let key = match name {
                "implicit_try" => "mir_hazards.implicit_try",
                "drops_and_unwind" => "mir_hazards.drops_and_unwind",
                "lock_guards_held" => "mir_hazards.lock_guards_held",
                "lock_guards_released" => "mir_hazards.lock_guards_released",
                "vtables" => "mir_hazards.vtables",
                "panic_abort" => "mir_hazards.panic_abort",
                _ => "mir_hazards.slice_unsize",
            };
            sections.push(into_capped_section(key, groups, cap));
        }
        if let Some(summary) = aggregate.plain_drops_summary {
            extras.push(("mir_hazards.plain_drops_summary", summary));
        }
    }

    if wants("cfg") {
        let evidence = compute_cfg_status_evidence(
            &CfgSnapshot::load(workspace_root, &ctx.meta_rows),
            &ctx,
            &diagnostic_rows,
            trimmed,
            is_file_query,
            &related_files,
            &definition_sites,
        );
        sections.push(into_capped_section(
            "cfg_status.inactive_regions",
            evidence.inactive_regions,
            cap,
        ));
        extras.push((
            "cfg_status.inactive_code_files",
            json!(evidence.inactive_code_files),
        ));
        extras.push((
            "cfg_status.workspace_inactive_file_count",
            json!(evidence.workspace_inactive_file_count),
        ));
        extras.push((
            "cfg_status.inactive_feature_hint",
            json!(evidence.inactive_feature_hint),
        ));
    }

    // Diagnostics are scoped to the queried file / definition files / matched impl files
    for (fp, _, _) in &impl_spans {
        related_files.insert(fp.clone());
    }
    if let Some(filter) = opts.file_filter.as_deref() {
        related_files.retain(|f| paths_refer_to_same_file(f, filter));
    }
    let scoped_diagnostics: Vec<&Map<String, Value>> = diagnostic_rows
        .iter()
        .filter(|r| !is_inactive_code_row(r))
        .filter(|r| {
            related_files
                .iter()
                .any(|rf| paths_refer_to_same_file(row_str(r, "file_path"), rf))
        })
        .collect();
    let has_rustc_errors = scoped_diagnostics
        .iter()
        .any(|d| row_str(d, "evidence_source") == "rustc" && row_str(d, "severity") == "error");
    if wants("hazards") {
        extras.push((
            "mir_hazards.l2_status",
            json!(if has_rustc_errors {
                "unavailable_or_partial_rustc_failed"
            } else if inspect_hazard_rows_count == 0 {
                "no_mir_edges"
            } else {
                "available"
            }),
        ));
    }
    if wants("diag") {
        let total = scoped_diagnostics.len();
        let items: Vec<Value> = scoped_diagnostics
            .iter()
            .take(cap)
            .map(|r| Value::Object((*r).clone()))
            .collect();
        sections.push(InspectSection {
            key: "diagnostics",
            items,
            total,
        });
    }

    Ok(assemble_bounded_inspect_card(
        &header,
        &extras,
        &sections,
        opts.max_bytes,
    ))
}

// ----- bounded SQL + structured schema ---------------------------------------------------------

/// Execute read-only SQL with a row cap (`None` -> 50, `Some(0)` -> unbounded) and return
/// `{ columns, rows, total_rows, returned_rows, truncated }`.
pub fn execute_readonly_sql_json_bounded(
    db_path: &Path,
    sql: &str,
    limit: Option<usize>,
) -> Result<Value, V2StoreQueryError> {
    let cap = effective_row_limit(limit.unwrap_or(50));
    let conn = open_readonly_connection(db_path)?;
    let mut stmt = conn
        .prepare(sql)
        .map_err(|e| V2StoreQueryError::ParseFailure {
            detail: format!("SQL error: {e}"),
        })?;
    let mut rows_iter = stmt
        .query([])
        .map_err(|e| V2StoreQueryError::ParseFailure {
            detail: format!("SQL execution error: {e}"),
        })?;
    let col_count = rows_iter
        .as_ref()
        .map_or(0, duckdb::Statement::column_count);
    let columns: Vec<String> = (0..col_count)
        .map(|idx| {
            rows_iter
                .as_ref()
                .and_then(|s| s.column_name(idx).ok())
                .cloned()
                .unwrap_or_else(|| format!("col_{idx}"))
        })
        .collect();
    // The DuckDB row decoder cannot materialize an untyped Arrow Null column.
    // Typed columns containing individual NULL cells still use its normal decoder.
    let null_columns: Vec<bool> = (0..col_count)
        .map(|idx| {
            rows_iter.as_ref().is_some_and(|stmt| {
                stmt.column_type(idx) == duckdb::arrow::datatypes::DataType::Null
            })
        })
        .collect();
    let mut json_rows = Vec::new();
    let mut total_rows = 0usize;
    while let Some(row) = rows_iter.next().map_err(|e| V2StoreQueryError::IoFailure {
        detail: format!("SQL row iteration error: {e}"),
    })? {
        total_rows += 1;
        if json_rows.len() >= cap {
            continue;
        }
        let mut obj = Map::with_capacity(columns.len());
        for (idx, col_name) in columns.iter().enumerate() {
            if null_columns[idx] {
                obj.insert(col_name.clone(), Value::Null);
                continue;
            }
            let cell = row
                .get_ref(idx)
                .map(value_ref_to_json)
                .unwrap_or(Value::Null);
            obj.insert(col_name.clone(), cell);
        }
        json_rows.push(Value::Object(obj));
    }
    Ok(json!({
        "columns": columns,
        "total_rows": total_rows,
        "returned_rows": json_rows.len(),
        "row_count": json_rows.len(),
        "truncated": json_rows.len() < total_rows,
        "rows": json_rows,
    }))
}

/// Structured schema card for `parseltongue schema --json`: every table and view with column
/// names/types and row counts, plus the enum-like value sets agents need for SQL.
pub fn inspect_database_schema_json(db_path: &Path) -> Result<Value, V2StoreQueryError> {
    let conn = open_readonly_connection(db_path)?;
    let mut tables = Vec::new();
    let mut views = Vec::new();
    for entry in fetch_json_rows(
        &conn,
        "SELECT table_name, table_type FROM information_schema.tables
         WHERE table_schema = 'main' ORDER BY table_name",
        &[],
    ) {
        let name = row_str(&entry, "table_name");
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        let columns: Vec<Value> = fetch_json_rows(&conn, &format!("DESCRIBE {name}"), &[])
            .iter()
            .map(
                |c| json!({ "name": row_str(c, "column_name"), "type": row_str(c, "column_type") }),
            )
            .collect();
        let row_count = count_sql_rows(&conn, &format!("SELECT COUNT(*) FROM {name}"), &[]);
        let card = json!({ "name": name, "row_count": row_count, "columns": columns });
        if row_str(&entry, "table_type").eq_ignore_ascii_case("VIEW") {
            views.push(card);
        } else {
            tables.push(card);
        }
    }
    let distinct = |column: &str| -> Vec<Value> {
        fetch_json_rows(
            &conn,
            &format!("SELECT DISTINCT {column} AS v FROM v2_edges ORDER BY 1"),
            &[],
        )
        .iter()
        .map(|r| json!(row_str(r, "v")))
        .collect()
    };
    Ok(json!({
        "database": db_path.display().to_string(),
        "tables": tables,
        "views": views,
        "enums": {
            "v2_edges.relation": distinct("relation"),
            "v2_edges.evidence_source": distinct("evidence_source"),
        },
    }))
}

/// Read the persisted Codebase Memory project name from a workspace DuckDB snapshot (`REQ-RUST-281.1`).
pub fn read_snapshot_cbm_project_name(db_path: &Path) -> Result<Option<String>, V2StoreQueryError> {
    let conn = open_readonly_connection(db_path)?;
    let meta = snapshot_metadata_from_connection(&conn)?;
    Ok(meta
        .into_iter()
        .filter_map(|row| row.cbm_project_name)
        .find(|name| !name.trim().is_empty()))
}

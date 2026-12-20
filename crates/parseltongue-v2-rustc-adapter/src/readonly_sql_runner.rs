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

    let mut json_rows = Vec::new();
    while let Some(row) = rows_iter.next().map_err(|e| V2StoreQueryError::IoFailure {
        detail: format!("SQL row iteration error: {e}"),
    })? {
        let mut obj = Map::with_capacity(columns.len());
        for (idx, col_name) in columns.iter().enumerate() {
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
        "rows": json_rows,
        "row_count": json_rows.len(),
    }))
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
    let conn = open_readonly_connection(db_path)?;
    let Ok(mut stmt) = conn.prepare(
        "SELECT features_csv, file_count, max_mtime_ns, total_bytes, rustc_version,
                git_rev, index_attempt_id, indexed_at_epoch_ms, cbm_indexed, freshness,
                available_features_json, indexed_packages_csv, cbm_project_name,
                ra_lsif_status, ra_diagnostics_status, manifest_mtime_ns,
                inactive_code_files_json
         FROM v2_index_metadata",
    ) else {
        return Ok(Vec::new());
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
            let is_impl_header = (trimmed.starts_with("impl ")
                || trimmed.starts_with("impl<")
                || trimmed.starts_with("unsafe impl ")
                || trimmed.starts_with("unsafe impl<"))
                && !trimmed.contains('$');
            if !is_impl_header || !seen_literal.insert((file_path.clone(), idx)) {
                continue;
            }
            let (impl_header, line_end, overridden_methods) =
                extract_impl_block_with_span(&lines, idx);
            let (impl_kind, trait_name, impl_type) = parse_impl_header_parts(&impl_header);
            if impl_type.is_empty() && trait_name.is_empty() {
                continue;
            }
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
                impl_generics: String::new(),
                where_clause: String::new(),
                is_blanket: false,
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

    for ((file_path, impl_id), (line_start, line_end, methods)) in macro_grouped {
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
    let conn = open_readonly_connection(db_path)?;
    let meta_rows = read_snapshot_index_metadata(db_path).unwrap_or_default();
    let live_stamp =
        crate::workspace_fingerprint_scanner::compute_workspace_file_stamp(workspace_root).ok();
    let freshness = live_stamp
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
    let available_features: Vec<String> = meta_rows
        .first()
        .and_then(|m| serde_json::from_str::<Vec<String>>(&m.available_features_json).ok())
        .unwrap_or_default();
    let inactive_code_files: Vec<String> = meta_rows
        .first()
        .and_then(|m| serde_json::from_str::<Vec<String>>(&m.inactive_code_files_json).ok())
        .unwrap_or_default();
    let cbm_project_name = meta_rows.first().and_then(|m| m.cbm_project_name.clone());

    let trimmed = query.trim();
    let is_file_query = trimmed.ends_with(".rs") || trimmed.contains('/');
    let query_kind = if is_file_query { "file" } else { "symbol" };
    let like_pat = format!("%{trimmed}%");

    let mut definitions = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT symbol_id, symbol_short, module_path, symbol_kind, signature, def_file, def_line, ref_count
         FROM v2_ra_symbols
         WHERE symbol_short = ?1 OR symbol_id LIKE ?2 OR def_file LIKE ?2
         ORDER BY CASE WHEN symbol_short = ?1 THEN 0 ELSE 1 END, ref_count DESC
         LIMIT 50",
    ) && let Ok(rows) = stmt.query_map(duckdb::params![trimmed, like_pat], |row| {
        Ok(json!({
            "symbol_id": row.get::<_, String>(0)?,
            "symbol_short": row.get::<_, String>(1)?,
            "module_path": row.get::<_, String>(2)?,
            "symbol_kind": row.get::<_, String>(3)?,
            "signature": row.get::<_, String>(4)?,
            "def_file": row.get::<_, Option<String>>(5)?,
            "def_line": row.get::<_, Option<i64>>(6)?,
            "ref_count": row.get::<_, i64>(7)?,
        }))
    }) {
        for item in rows.flatten() {
            if let Some(ff) = file_filter
                && !item["def_file"]
                    .as_str()
                    .is_some_and(|fp| file_path_matches_suffix(fp, ff))
            {
                continue;
            }
            definitions.push(item);
            if definitions.len() >= 25 {
                break;
            }
        }
    }

    let mut all_impls_by_file: std::collections::HashMap<String, Vec<(i64, i64)>> =
        std::collections::HashMap::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT file_path, line_start, line_end
         FROM v2_trait_impls
         WHERE impl_kind != 'macro_expanded'",
    ) && let Ok(rows) = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, i64>(2)?,
        ))
    }) {
        for (fp, ls, le) in rows.flatten() {
            all_impls_by_file.entry(fp).or_default().push((ls, le));
        }
    }

    let mut verified_impls = Vec::new();
    let mut structural_impls = Vec::new();
    let mut matched_impl_spans: Vec<(String, i64, i64)> = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT trait_name, impl_type, impl_kind, impl_header, file_path,
                line_start, line_end, overridden_methods_json,
                inherited_default_methods_json, default_methods_status, evidence_source
         FROM v2_trait_impls
         WHERE trait_name LIKE ?1 OR impl_type LIKE ?1 OR file_path LIKE ?1
         LIMIT 60",
    ) && let Ok(rows) = stmt.query_map(duckdb::params![like_pat], |row| {
        let ov_str: String = row.get(7)?;
        let inh_str: String = row.get(8)?;
        let ev: String = row.get(10)?;
        Ok(json!({
            "trait_name": row.get::<_, String>(0)?,
            "impl_type": row.get::<_, String>(1)?,
            "impl_kind": row.get::<_, String>(2)?,
            "impl_header": row.get::<_, String>(3)?,
            "file_path": row.get::<_, String>(4)?,
            "line_start": row.get::<_, i64>(5)?,
            "line_end": row.get::<_, i64>(6)?,
            "overridden_methods": serde_json::from_str::<Value>(&ov_str).unwrap_or_else(|_| json!([])),
            "inherited_default_methods": serde_json::from_str::<Value>(&inh_str).unwrap_or_else(|_| json!([])),
            "default_methods_status": row.get::<_, String>(9)?,
            "evidence_source": ev,
        }))
    }) {
        for item in rows.flatten() {
            if let Some(ff) = file_filter
                && !item["file_path"]
                    .as_str()
                    .is_some_and(|fp| file_path_matches_suffix(fp, ff))
            {
                continue;
            }
            if let (Some(fp), Some(ls), Some(le)) = (
                item["file_path"].as_str(),
                item["line_start"].as_i64(),
                item["line_end"].as_i64(),
            ) {
                matched_impl_spans.push((fp.to_string(), ls, le));
            }
            let ev = item["evidence_source"].as_str().unwrap_or("");
            if ev == "rustc_thir_verified"
                || ev == "rustc_thir_macro_impl"
                || ev == "rustc_thir_impl"
            {
                verified_impls.push(item);
            } else {
                structural_impls.push(item);
            }
        }
    }

    let mut outgoing_calls = Vec::new();
    let mut incoming_calls = Vec::new();
    let mut implicit_try = Vec::new();
    let mut drops_and_unwind = Vec::new();
    let mut lock_guards_held = Vec::new();
    let mut vtables = Vec::new();
    let mut related_files: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    if is_file_query {
        related_files.insert(trimmed.to_string());
    }
    for d in &definitions {
        if let Some(f) = d["def_file"].as_str() {
            related_files.insert(f.to_string());
        }
    }
    for (fp, _, _) in &matched_impl_spans {
        related_files.insert(fp.clone());
    }

    struct InspectEdgeRow {
        cfg: String,
        rel: String,
        owner: String,
        target: String,
        fp: String,
        line: i64,
        ev: String,
        detail: Option<String>,
        guard_json: String,
        from_impl_span: bool,
    }
    let map_edge_row =
        |row: &duckdb::Row<'_>, from_impl_span: bool| -> duckdb::Result<InspectEdgeRow> {
            Ok(InspectEdgeRow {
                cfg: row.get(0)?,
                rel: row.get(1)?,
                owner: row.get(2)?,
                target: row.get(3)?,
                fp: row.get(4)?,
                line: row.get(5)?,
                ev: row.get(6)?,
                detail: row.get(7)?,
                guard_json: row.get(8)?,
                from_impl_span,
            })
        };

    let mut collected_edges: Vec<InspectEdgeRow> = Vec::new();
    let edge_sql = if is_file_query {
        "SELECT build_config, relation, owner, target, file_path, line_start, evidence_source, detail_label, guard_types_json
         FROM v2_edges
         WHERE file_path LIKE ?1
         LIMIT 120"
    } else {
        "SELECT build_config, relation, owner, target, file_path, line_start, evidence_source, detail_label, guard_types_json
         FROM v2_edges
         WHERE owner LIKE ?1 OR target LIKE ?1 OR owner_short = ?2 OR target_short = ?2
         LIMIT 120"
    };
    if let Ok(mut stmt) = conn.prepare(edge_sql) {
        if is_file_query {
            if let Ok(rows) = stmt.query_map(duckdb::params![like_pat], |r| map_edge_row(r, false))
            {
                collected_edges.extend(rows.flatten());
            }
        } else if let Ok(rows) = stmt.query_map(duckdb::params![like_pat, trimmed], |r| {
            map_edge_row(r, false)
        }) {
            collected_edges.extend(rows.flatten());
        }
    }

    // Span-containment join for matched trait/inherent/macro impl blocks (narrowest enclosing span wins)
    if !is_file_query
        && !matched_impl_spans.is_empty()
        && let Ok(mut span_stmt) = conn.prepare(
            "SELECT build_config, relation, owner, target, file_path, line_start, evidence_source, detail_label, guard_types_json
             FROM v2_edges
             WHERE file_path = ?1 AND line_start >= ?2 AND line_start <= ?3
             LIMIT 120",
        )
    {
        for (fp, ls, le) in &matched_impl_spans {
            if let Ok(rows) =
                span_stmt.query_map(duckdb::params![fp, *ls, *le], |r| map_edge_row(r, true))
            {
                for r in rows.flatten() {
                    let narrowest = all_impls_by_file.get(&r.fp).and_then(|spans| {
                        spans
                            .iter()
                            .filter(|(s, e)| *s <= r.line && r.line <= *e)
                            .min_by_key(|(s, e)| e.saturating_sub(*s))
                            .copied()
                    });
                    if narrowest.is_none() || narrowest == Some((*ls, *le)) {
                        collected_edges.push(r);
                    }
                }
            }
        }
    }

    let mut seen_edges: std::collections::HashSet<(String, String, String, String, String, i64)> =
        std::collections::HashSet::new();
    for r in collected_edges {
        if let Some(ff) = file_filter
            && !file_path_matches_suffix(&r.fp, ff)
        {
            continue;
        }
        let dedup_key = (
            r.cfg.clone(),
            r.rel.clone(),
            r.owner.clone(),
            r.target.clone(),
            r.fp.clone(),
            r.line,
        );
        if !seen_edges.insert(dedup_key) {
            continue;
        }
        related_files.insert(r.fp.clone());
        let rel = r.rel;
        let owner = r.owner;
        let entry = json!({
            "build_config": r.cfg,
            "relation": rel,
            "owner": owner,
            "target": r.target,
            "file_path": r.fp,
            "line_start": r.line,
            "evidence_source": r.ev,
            "detail_label": r.detail,
            "guard_types": serde_json::from_str::<Value>(&r.guard_json).unwrap_or_else(|_| json!([])),
        });
        match rel.as_str() {
            "direct_fn_def" | "indirect_fn_ptr" | "other_callable" => {
                if is_file_query || r.from_impl_span || owner.contains(trimmed) {
                    outgoing_calls.push(entry);
                } else {
                    incoming_calls.push(entry);
                }
            }
            "implicit_try" => implicit_try.push(entry),
            "implicit_drop" | "unwind_cleanup" => drops_and_unwind.push(entry),
            "live_guard_at_call" => lock_guards_held.push(entry),
            "vtable_unsize" => vtables.push(entry),
            _ => {}
        }
    }

    let mut diagnostics = Vec::new();
    let mut inactive_regions = Vec::new();
    let diag_patterns: Vec<String> = if related_files.is_empty() {
        vec![like_pat.clone()]
    } else {
        related_files.iter().map(|f| format!("%{f}%")).collect()
    };
    let mut seen_diags: std::collections::HashSet<(String, i64, String, String)> =
        std::collections::HashSet::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT crate_name, file_path, line_start, line_end, col_start, severity, code, message, evidence_source
         FROM v2_diagnostics
         WHERE file_path LIKE ?1
         LIMIT 50",
    ) {
        for pat in &diag_patterns {
            if let Ok(rows) = stmt.query_map(duckdb::params![pat], |row| {
                let fp: String = row.get(1)?;
                let ls: i64 = row.get(2)?;
                let code: String = row.get(6)?;
                let ev: String = row.get(8)?;
                Ok((
                    (fp.clone(), ls, code.clone(), ev.clone()),
                    json!({
                        "crate_name": row.get::<_, String>(0)?,
                        "file_path": fp,
                        "line_start": ls,
                        "line_end": row.get::<_, i64>(3)?,
                        "col_start": row.get::<_, i64>(4)?,
                        "severity": row.get::<_, String>(5)?,
                        "code": code,
                        "message": row.get::<_, String>(7)?,
                        "evidence_source": ev,
                    }),
                ))
            }) {
                for (key, item) in rows.flatten() {
                    if !seen_diags.insert(key) {
                        continue;
                    }
                    if item["code"]
                        .as_str()
                        .is_some_and(|c| c.contains("inactive_code"))
                    {
                        inactive_regions.push(item);
                    } else {
                        diagnostics.push(item);
                    }
                }
            }
        }
    }

    let workspace_inactive_file_count = inactive_code_files.len();
    let scoped_inactive_code_files: Vec<String> = inactive_code_files
        .into_iter()
        .filter(|f| {
            f.contains(trimmed)
                || related_files
                    .iter()
                    .any(|rf| f == rf || f.ends_with(rf.as_str()) || rf.ends_with(f.as_str()))
        })
        .collect();
    let query_hits_inactive_file = !scoped_inactive_code_files.is_empty();
    let inactive_feature_hint = if (query_hits_inactive_file || !inactive_regions.is_empty())
        && !available_features.is_empty()
    {
        let sample: Vec<&str> = available_features
            .iter()
            .take(5)
            .map(String::as_str)
            .collect();
        if available_features.len() > 5 {
            Some(format!(
                "Code in this file/symbol is inactive under current features; try parseltongue index --features {} ({} workspace features total; run `parseltongue index` to list all)",
                sample.join(","),
                available_features.len()
            ))
        } else {
            Some(format!(
                "Code in this file/symbol is inactive under current features; try parseltongue index --features {}",
                sample.join(",")
            ))
        }
    } else {
        None
    };

    let has_rustc_errors = diagnostics
        .iter()
        .any(|d| d["evidence_source"] == "rustc" && d["severity"] == "error");
    let l2_status = if has_rustc_errors {
        "unavailable_or_partial_rustc_failed"
    } else {
        "available"
    };

    Ok(json!({
        "query": trimmed,
        "query_kind": query_kind,
        "freshness": freshness.as_str(),
        "features_indexed": features_indexed,
        "available_feature_count": available_features.len(),
        "cbm_project_name": cbm_project_name,
        "definitions": definitions,
        "trait_impls": {
            "verified_impls": verified_impls,
            "structural_impls": structural_impls,
        },
        "calls": {
            "outgoing": outgoing_calls,
            "incoming": incoming_calls,
        },
        "mir_hazards": {
            "l2_status": l2_status,
            "implicit_try": implicit_try,
            "drops_and_unwind": drops_and_unwind,
            "lock_guards_held": lock_guards_held,
            "vtables": vtables,
        },
        "cfg_status": {
            "inactive_code_files": scoped_inactive_code_files,
            "workspace_inactive_file_count": workspace_inactive_file_count,
            "inactive_regions": inactive_regions,
            "inactive_feature_hint": inactive_feature_hint,
        },
        "diagnostics": diagnostics,
    }))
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
                && r.impl_type == impl_id
        }) {
            for m in methods {
                if !existing.overridden_methods.contains(&m) {
                    existing.overridden_methods.push(m);
                }
            }
            existing.overridden_methods.sort();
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
        example_queries.push(format!("parseltongue index --features {feat_arg} ."));
    }

    let inspect_cmd = match file_hint.map(str::trim).filter(|s| !s.is_empty()) {
        Some(path) => format!("parseltongue inspect {sym} --file {path} ."),
        None => format!("parseltongue inspect {sym} ."),
    };
    example_queries.push(inspect_cmd);

    example_queries.push(format!(
        "parseltongue sql \"SELECT trait_name, impl_type, impl_kind, overridden_methods_json, inherited_default_methods_json FROM v2_trait_impls WHERE impl_type LIKE '%{sym_sql}%' LIMIT 20\" ."
    ));
    example_queries.push(
        "parseltongue sql \"SELECT owner, relation, target_short, file_path, line_start FROM v2_mir_control_flow WHERE relation IN ('implicit_try','implicit_drop','unwind_cleanup','live_guard_at_call','vtable_unsize') LIMIT 20\" .".to_string(),
    );
    example_queries.push(
        "parseltongue sql \"SELECT file_path, line_start, severity, code, message, evidence_source FROM v2_diagnostics ORDER BY severity, file_path, line_start LIMIT 20\" .".to_string(),
    );
    example_queries.push(format!(
        "parseltongue sql \"SELECT owner, target_short, file_path, line_start FROM v2_call_edges WHERE target_short = '{sym_sql}' LIMIT 20\" ."
    ));

    parseltongue_core_row_types::CliGuidancePayload {
        sop_reminder: "Run `parseltongue sop` (or invoke the `parseltongue-rust-navigation` skill; install via `parseltongue sop --install`) for the full 6-table workflow.".to_string(),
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
        }
    }
}

pub fn execute_symbol_defs(
    db_path: &Path,
    workspace_root: &Path,
    query: &str,
    opts: &V2QueryOptions,
) -> Result<Value, V2StoreQueryError> {
    let _ = (db_path, workspace_root, query, opts);
    Ok(json!({ "definitions": [], "total": 0, "returned": 0, "truncated": false }))
}

pub fn execute_symbol_callers(
    db_path: &Path,
    workspace_root: &Path,
    query: &str,
    opts: &V2QueryOptions,
) -> Result<Value, V2StoreQueryError> {
    let _ = (db_path, workspace_root, query, opts);
    Ok(json!({ "incoming": [], "total": 0, "returned": 0, "truncated": false }))
}

pub fn execute_symbol_callees(
    db_path: &Path,
    workspace_root: &Path,
    query: &str,
    opts: &V2QueryOptions,
) -> Result<Value, V2StoreQueryError> {
    let _ = (db_path, workspace_root, query, opts);
    Ok(json!({ "outgoing": [], "total": 0, "returned": 0, "truncated": false }))
}

pub fn execute_symbol_impls(
    db_path: &Path,
    workspace_root: &Path,
    query: &str,
    opts: &V2QueryOptions,
) -> Result<Value, V2StoreQueryError> {
    let _ = (db_path, workspace_root, query, opts);
    Ok(json!({ "trait_impls": [], "total": 0, "returned": 0, "truncated": false }))
}

pub fn execute_symbol_hazards(
    db_path: &Path,
    workspace_root: &Path,
    query: &str,
    opts: &V2QueryOptions,
) -> Result<Value, V2StoreQueryError> {
    let _ = (db_path, workspace_root, query, opts);
    Ok(json!({ "mir_hazards": {}, "total": 0, "returned": 0, "truncated": false }))
}

pub fn execute_cfg_status_query(
    db_path: &Path,
    workspace_root: &Path,
    query: &str,
    opts: &V2QueryOptions,
) -> Result<Value, V2StoreQueryError> {
    let _ = (db_path, workspace_root, query, opts);
    Ok(json!({ "cfg_status": {} }))
}

pub fn execute_diagnostics_query(
    db_path: &Path,
    workspace_root: &Path,
    file_query: Option<&str>,
    opts: &V2QueryOptions,
) -> Result<Value, V2StoreQueryError> {
    let _ = (db_path, workspace_root, file_query, opts);
    Ok(json!({ "diagnostics": [], "total": 0, "returned": 0, "truncated": false }))
}

pub fn execute_symbol_refs(
    db_path: &Path,
    workspace_root: &Path,
    query: &str,
    opts: &V2QueryOptions,
) -> Result<Value, V2StoreQueryError> {
    let _ = (db_path, workspace_root, query, opts);
    Ok(json!({ "references": [], "total": 0, "returned": 0, "truncated": false }))
}

pub fn execute_file_outline(
    db_path: &Path,
    workspace_root: &Path,
    file_query: &str,
    opts: &V2QueryOptions,
) -> Result<Value, V2StoreQueryError> {
    let _ = (db_path, workspace_root, file_query, opts);
    Ok(json!({ "file": file_query, "symbols": [], "total": 0, "returned": 0, "truncated": false }))
}

pub fn execute_unified_symbol_inspect_with_options(
    db_path: &Path,
    workspace_root: &Path,
    query: &str,
    opts: &V2QueryOptions,
) -> Result<Value, V2StoreQueryError> {
    execute_unified_symbol_inspect(db_path, workspace_root, query, opts.file_filter.as_deref())
}

pub fn execute_readonly_sql_json_bounded(
    db_path: &Path,
    sql: &str,
    limit: Option<usize>,
) -> Result<Value, V2StoreQueryError> {
    let _ = limit;
    execute_readonly_sql_json(db_path, sql)
}

pub fn inspect_database_schema_json(db_path: &Path) -> Result<Value, V2StoreQueryError> {
    let text = inspect_database_schema_summary(db_path)?;
    Ok(json!({ "summary": text, "tables": [], "views": [] }))
}

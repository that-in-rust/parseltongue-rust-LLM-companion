//! Read-only DuckDB SQL query runner, schema card inspector, and short-name extraction.

use duckdb::{AccessMode, Config, Connection, types::ValueRef};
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

    for table in ["v2_edges", "v2_build_coverage"] {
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

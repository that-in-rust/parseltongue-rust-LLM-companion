use parseltongue_core_row_types::{SemanticRelationKind, V2SemanticEdgeRecord};
use parseltongue_table_store_traits::V2AdjacencyQueryPort;
use serde_json::{Value, json};
use std::io::Write;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum V2QueryExitCode {
    Success = 0,
    InternalError = 1,
    MalformedRequest = 2,
    NotFoundOrAmbiguous = 3,
    DatasetError = 4,
}

fn edge_to_json(edge: &V2SemanticEdgeRecord) -> Value {
    json!({
        "build_config_key": edge.build_config.as_str(),
        "relation": edge.relation.as_str(),
        "owner": edge.owner,
        "target": edge.target,
        "file": edge.span.relative_file_path,
        "line_columns": edge.span.line_columns,
        "byte_range": edge.span.byte_range,
        "evidence_source": edge.evidence_source.as_str(),
        "detail_label": edge.detail_label,
        "secondary_type": edge.secondary_type,
        "guard_types": edge.guard_types,
    })
}

fn parse_flag_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.windows(2)
        .find(|w| w[0] == flag)
        .map(|w| w[1].as_str())
}

fn write_json(stdout: &mut impl Write, payload: &Value) -> V2QueryExitCode {
    match serde_json::to_writer(&mut *stdout, payload)
        .and_then(|()| stdout.write_all(b"\n").map_err(serde_json::Error::io))
    {
        Ok(()) => V2QueryExitCode::Success,
        Err(_) => V2QueryExitCode::InternalError,
    }
}

pub fn execute_v2_offline_query(
    arguments: &[String],
    store: &dyn V2AdjacencyQueryPort,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> V2QueryExitCode {
    let Some(command) = arguments.first().map(String::as_str) else {
        let _ = writeln!(stderr, "missing subcommand");
        return V2QueryExitCode::MalformedRequest;
    };
    let rest = &arguments[1..];

    match command {
        "search" | "code-entities-search-fuzzy" => {
            let Some(query) = parse_flag_value(rest, "--query") else {
                let _ = writeln!(stderr, "missing --query");
                return V2QueryExitCode::MalformedRequest;
            };
            let limit = parse_flag_value(rest, "--limit")
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(20);
            match store.search_entities_by_query(query, limit) {
                Ok(matches) => {
                    write_json(stdout, &json!({ "command": "search", "matches": matches }))
                }
                Err(err) => {
                    let _ = writeln!(stderr, "{err}");
                    V2QueryExitCode::DatasetError
                }
            }
        }
        "callees" | "forward-callees-query-graph" => {
            let Some(entity) = parse_flag_value(rest, "--entity") else {
                let _ = writeln!(stderr, "missing --entity");
                return V2QueryExitCode::MalformedRequest;
            };
            match store.query_outgoing_semantic_edges(entity, None) {
                Ok(rows) if rows.is_empty() => {
                    let _ = write_json(
                        stdout,
                        &json!({ "status": "not_found", "entity": entity, "rows": [] }),
                    );
                    V2QueryExitCode::NotFoundOrAmbiguous
                }
                Ok(rows) => {
                    let json_rows: Vec<Value> = rows.iter().map(edge_to_json).collect();
                    write_json(
                        stdout,
                        &json!({ "command": "callees", "entity": entity, "rows": json_rows }),
                    )
                }
                Err(err) => {
                    let _ = writeln!(stderr, "{err}");
                    V2QueryExitCode::DatasetError
                }
            }
        }
        "callers" | "reverse-callers-query-graph" => {
            let Some(entity) = parse_flag_value(rest, "--entity") else {
                let _ = writeln!(stderr, "missing --entity");
                return V2QueryExitCode::MalformedRequest;
            };
            let hops = parse_flag_value(rest, "--hops")
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(1);
            match store.query_incoming_semantic_edges(entity, None, hops) {
                Ok(rows) if rows.is_empty() => {
                    let _ = write_json(
                        stdout,
                        &json!({ "status": "not_found", "entity": entity, "rows": [] }),
                    );
                    V2QueryExitCode::NotFoundOrAmbiguous
                }
                Ok(rows) => {
                    let json_rows: Vec<Value> = rows.iter().map(edge_to_json).collect();
                    write_json(
                        stdout,
                        &json!({ "command": "callers", "entity": entity, "hops": hops, "rows": json_rows }),
                    )
                }
                Err(err) => {
                    let _ = writeln!(stderr, "{err}");
                    V2QueryExitCode::DatasetError
                }
            }
        }
        "impact" => {
            let Some(entity) = parse_flag_value(rest, "--entity") else {
                let _ = writeln!(stderr, "missing --entity");
                return V2QueryExitCode::MalformedRequest;
            };
            let Ok(outgoing) = store.query_outgoing_semantic_edges(entity, None) else {
                return V2QueryExitCode::DatasetError;
            };
            let Ok(incoming) = store.query_incoming_semantic_edges(entity, None, 1) else {
                return V2QueryExitCode::DatasetError;
            };
            let Ok(coverage) = store.query_build_coverage_summary() else {
                return V2QueryExitCode::DatasetError;
            };
            let payload = json!({
                "command": "impact",
                "entity": entity,
                "outgoing_count": outgoing.len(),
                "incoming_count": incoming.len(),
                "outgoing": outgoing.iter().map(edge_to_json).collect::<Vec<_>>(),
                "incoming": incoming.iter().map(edge_to_json).collect::<Vec<_>>(),
                "build_coverage": coverage.iter().map(|c| json!({
                    "build_config_key": c.build_config.as_str(),
                    "crate_name": c.crate_name,
                    "edge_count": c.edge_count,
                    "evidence_source": c.evidence_source.as_str(),
                })).collect::<Vec<_>>(),
            });
            write_json(stdout, &payload)
        }
        "implicit-try" => emit_relation_query(
            store,
            SemanticRelationKind::ImplicitTry,
            "implicit-try",
            stdout,
            stderr,
        ),
        "live-guards" => emit_relation_query(
            store,
            SemanticRelationKind::LiveGuardAtCall,
            "live-guards",
            stdout,
            stderr,
        ),
        "unwind-cleanup" => emit_relation_query(
            store,
            SemanticRelationKind::UnwindCleanup,
            "unwind-cleanup",
            stdout,
            stderr,
        ),
        "vtable-unsize" => emit_relation_query(
            store,
            SemanticRelationKind::VtableUnsize,
            "vtable-unsize",
            stdout,
            stderr,
        ),
        other => {
            let _ = writeln!(stderr, "unknown subcommand: {other}");
            V2QueryExitCode::MalformedRequest
        }
    }
}

fn emit_relation_query(
    store: &dyn V2AdjacencyQueryPort,
    relation: SemanticRelationKind,
    command: &str,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> V2QueryExitCode {
    match store.query_edges_by_relation(relation) {
        Ok(rows) => {
            let json_rows: Vec<Value> = rows.iter().map(edge_to_json).collect();
            write_json(stdout, &json!({ "command": command, "rows": json_rows }))
        }
        Err(err) => {
            let _ = writeln!(stderr, "{err}");
            V2QueryExitCode::DatasetError
        }
    }
}

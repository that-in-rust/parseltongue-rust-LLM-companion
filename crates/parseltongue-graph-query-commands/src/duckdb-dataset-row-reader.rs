use duckdb::{AccessMode, Config, Connection};
use parseltongue_core_row_types::{
    GraphQueryDatasetInfo, GraphQueryEdgeRecord, GraphQueryNodeRecord, GraphQueryRowTables,
};
use parseltongue_table_store_traits::{GraphQueryRowReadError, GraphQueryRowSourcePort};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

const REQUIRED_DATASET_TABLE_NAMES: [&str; 3] = [
    "full_graph_dataset_info",
    "full_graph_node_rows",
    "full_graph_edge_rows",
];

const REQUIRED_DATASET_TABLE_COLUMNS: &[(&str, &str)] = &[
    ("full_graph_dataset_info", "run_generation_digest_value"),
    ("full_graph_dataset_info", "node_row_count_value"),
    ("full_graph_dataset_info", "edge_row_count_value"),
    ("full_graph_dataset_info", "node_file_digest_sha256"),
    ("full_graph_dataset_info", "edge_file_digest_sha256"),
    ("full_graph_node_rows", "node_identity_key_text"),
    ("full_graph_node_rows", "node_qualified_path_text"),
    ("full_graph_node_rows", "node_input_category"),
    ("full_graph_node_rows", "node_item_kind_value"),
    ("full_graph_node_rows", "node_owner_kind_value"),
    ("full_graph_node_rows", "node_source_relative_path"),
    ("full_graph_node_rows", "node_function_body_ancestry_flag"),
    ("full_graph_node_rows", "node_effective_visibility_kind"),
    ("full_graph_node_rows", "node_reachable_outside_crate_flag"),
    ("full_graph_node_rows", "node_signature_text"),
    ("full_graph_node_rows", "node_payload_json_text"),
    ("full_graph_edge_rows", "edge_identity_key_text"),
    ("full_graph_edge_rows", "edge_relation_kind"),
    ("full_graph_edge_rows", "source_node_identity_key"),
    ("full_graph_edge_rows", "target_node_identity_key"),
    ("full_graph_edge_rows", "edge_resolution_kind_value"),
    ("full_graph_edge_rows", "edge_unresolved_reason_value"),
    ("full_graph_edge_rows", "site_source_file_path"),
    ("full_graph_edge_rows", "site_byte_start_value"),
    ("full_graph_edge_rows", "site_byte_end_value"),
    ("full_graph_edge_rows", "edge_dispatch_metadata_text"),
    ("full_graph_edge_rows", "edge_payload_json_text"),
];

pub struct DuckdbDatasetRowReader {
    file_path: PathBuf,
}

impl DuckdbDatasetRowReader {
    pub fn new(file_path: PathBuf) -> Self {
        Self { file_path }
    }
}

impl GraphQueryRowSourcePort for DuckdbDatasetRowReader {
    fn read_graph_query_rows(&self) -> Result<GraphQueryRowTables, GraphQueryRowReadError> {
        validate_dataset_file_path(&self.file_path)?;
        let connection = build_read_only_connection(&self.file_path)?;
        validate_dataset_table_schema(&connection)?;

        let info = read_dataset_info_rows(&connection)?;
        let mut nodes = read_dataset_node_rows(&connection)?;
        nodes.sort_by(|left, right| {
            left.node_identity_key_text
                .cmp(&right.node_identity_key_text)
        });
        let mut edges = read_dataset_edge_rows(&connection)?;
        edges.sort_by(|left, right| {
            left.edge_relation_kind
                .cmp(&right.edge_relation_kind)
                .then_with(|| left.source_key.cmp(&right.source_key))
                .then_with(|| left.target_key.cmp(&right.target_key))
                .then_with(|| left.site_source_file_path.cmp(&right.site_source_file_path))
                .then_with(|| left.site_byte_start_value.cmp(&right.site_byte_start_value))
                .then_with(|| left.site_byte_end_value.cmp(&right.site_byte_end_value))
        });

        Ok(GraphQueryRowTables { info, nodes, edges })
    }
}

fn validate_dataset_file_path(file_path: &Path) -> Result<(), GraphQueryRowReadError> {
    match fs::metadata(file_path) {
        Ok(metadata) if metadata.is_file() => Ok(()),
        Ok(_) => Err(GraphQueryRowReadError::DatasetOpenFailed {
            file_path: file_path.to_path_buf(),
            detail: "dataset path is not a regular file".to_owned(),
        }),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            Err(GraphQueryRowReadError::DatasetFileMissing {
                file_path: file_path.to_path_buf(),
            })
        }
        Err(error) => Err(GraphQueryRowReadError::DatasetOpenFailed {
            file_path: file_path.to_path_buf(),
            detail: error.to_string(),
        }),
    }
}

fn build_read_only_connection(file_path: &Path) -> Result<Connection, GraphQueryRowReadError> {
    let map_open_failure = |error: duckdb::Error| GraphQueryRowReadError::DatasetOpenFailed {
        file_path: file_path.to_path_buf(),
        detail: error.to_string(),
    };
    let config = Config::default()
        .access_mode(AccessMode::ReadOnly)
        .and_then(|config| config.with("autoinstall_known_extensions", "false"))
        .and_then(|config| config.with("autoload_known_extensions", "false"))
        .and_then(|config| config.with("allow_community_extensions", "false"))
        .map_err(map_open_failure)?;
    Connection::open_with_flags(file_path, config).map_err(map_open_failure)
}

fn validate_dataset_table_schema(connection: &Connection) -> Result<(), GraphQueryRowReadError> {
    let dataset_table_names = read_dataset_table_names(connection)?;
    if let Some(table_name) = REQUIRED_DATASET_TABLE_NAMES
        .iter()
        .find(|table_name| !dataset_table_names.contains(**table_name))
    {
        return Err(GraphQueryRowReadError::DatasetTableMissing {
            table_name: (*table_name).to_owned(),
        });
    }

    let dataset_table_columns = read_dataset_table_columns(connection)?;
    if let Some((table_name, column_name)) =
        REQUIRED_DATASET_TABLE_COLUMNS
            .iter()
            .find(|(table_name, column_name)| {
                !dataset_table_columns.contains(&(table_name.to_string(), column_name.to_string()))
            })
    {
        return Err(GraphQueryRowReadError::DatasetColumnMissing {
            table_name: (*table_name).to_owned(),
            column_name: (*column_name).to_owned(),
        });
    }
    Ok(())
}

fn read_dataset_table_names(
    connection: &Connection,
) -> Result<HashSet<String>, GraphQueryRowReadError> {
    let mut statement = connection
        .prepare(
            "SELECT table_name
             FROM information_schema.tables
             WHERE table_schema = 'main'
               AND table_name IN (
                   'full_graph_dataset_info',
                   'full_graph_node_rows',
                   'full_graph_edge_rows'
               )",
        )
        .map_err(build_row_shape_error)?;
    statement
        .query_map([], |row| row.get::<_, String>(0))
        .and_then(Iterator::collect::<Result<HashSet<_>, _>>)
        .map_err(build_row_shape_error)
}

fn read_dataset_table_columns(
    connection: &Connection,
) -> Result<HashSet<(String, String)>, GraphQueryRowReadError> {
    let mut statement = connection
        .prepare(
            "SELECT table_name, column_name
             FROM information_schema.columns
             WHERE table_schema = 'main'
               AND table_name IN (
                   'full_graph_dataset_info',
                   'full_graph_node_rows',
                   'full_graph_edge_rows'
               )",
        )
        .map_err(build_row_shape_error)?;
    statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .and_then(Iterator::collect::<Result<HashSet<_>, _>>)
        .map_err(build_row_shape_error)
}

fn read_dataset_info_rows(
    connection: &Connection,
) -> Result<GraphQueryDatasetInfo, GraphQueryRowReadError> {
    let mut statement = connection
        .prepare(
            "SELECT run_generation_digest_value,
                    node_row_count_value,
                    edge_row_count_value,
                    node_file_digest_sha256,
                    edge_file_digest_sha256
             FROM full_graph_dataset_info",
        )
        .map_err(build_row_shape_error)?;
    let rows = statement
        .query_map([], |row| {
            Ok(GraphQueryDatasetInfo {
                run_generation_digest_value: row.get(0)?,
                node_row_count_value: row.get(1)?,
                edge_row_count_value: row.get(2)?,
                node_file_digest_sha256: row.get(3)?,
                edge_file_digest_sha256: row.get(4)?,
            })
        })
        .and_then(Iterator::collect::<Result<Vec<_>, _>>)
        .map_err(build_row_shape_error)?;
    if rows.len() != 1 {
        return Err(GraphQueryRowReadError::DatasetInfoRowCount {
            row_count: rows.len(),
        });
    }
    rows.into_iter()
        .next()
        .ok_or(GraphQueryRowReadError::DatasetInfoRowCount { row_count: 0 })
}

fn read_dataset_node_rows(
    connection: &Connection,
) -> Result<Vec<GraphQueryNodeRecord>, GraphQueryRowReadError> {
    let mut statement = connection
        .prepare(
            "SELECT node_identity_key_text,
                    node_qualified_path_text,
                    node_input_category,
                    node_item_kind_value,
                    node_owner_kind_value,
                    node_source_relative_path,
                    node_function_body_ancestry_flag,
                    node_effective_visibility_kind,
                    node_reachable_outside_crate_flag,
                    node_signature_text,
                    node_payload_json_text
             FROM full_graph_node_rows",
        )
        .map_err(build_row_shape_error)?;
    let node_rows = statement
        .query_map([], |row| {
            Ok(GraphQueryNodeRecord {
                node_identity_key_text: row.get(0)?,
                node_qualified_path_text: row.get(1)?,
                node_input_category: row.get(2)?,
                node_item_kind_value: row.get(3)?,
                node_owner_kind_value: row.get(4)?,
                node_source_relative_path: row.get(5)?,
                node_function_body_ancestry_flag: row.get(6)?,
                node_effective_visibility_kind: row.get(7)?,
                node_reachable_outside_crate_flag: row.get(8)?,
                node_signature_text: row.get(9)?,
                node_payload_json_text: row.get(10)?,
            })
        })
        .and_then(Iterator::collect::<Result<Vec<_>, _>>)
        .map_err(build_row_shape_error)?;
    node_rows.iter().try_for_each(|node_row| {
        serde_json::from_str::<serde_json::Value>(&node_row.node_payload_json_text)
            .map(|_| ())
            .map_err(build_row_shape_error)
    })?;
    Ok(node_rows)
}

fn read_dataset_edge_rows(
    connection: &Connection,
) -> Result<Vec<GraphQueryEdgeRecord>, GraphQueryRowReadError> {
    let mut statement = connection
        .prepare(
            "SELECT edge_row.edge_relation_kind,
                    edge_row.source_node_identity_key,
                    source_node.node_qualified_path_text,
                    edge_row.target_node_identity_key,
                    target_node.node_qualified_path_text,
                    edge_row.edge_resolution_kind_value,
                    edge_row.edge_unresolved_reason_value,
                    edge_row.site_source_file_path,
                    edge_row.site_byte_start_value,
                    edge_row.site_byte_end_value,
                    edge_row.edge_dispatch_metadata_text
             FROM full_graph_edge_rows AS edge_row
             LEFT JOIN full_graph_node_rows AS source_node
               ON source_node.node_identity_key_text = edge_row.source_node_identity_key
             LEFT JOIN full_graph_node_rows AS target_node
               ON target_node.node_identity_key_text = edge_row.target_node_identity_key",
        )
        .map_err(build_row_shape_error)?;
    let edge_rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, Option<String>>(6)?,
                row.get::<_, Option<String>>(7)?,
                row.get::<_, Option<i64>>(8)?,
                row.get::<_, Option<i64>>(9)?,
                row.get::<_, Option<String>>(10)?,
            ))
        })
        .and_then(Iterator::collect::<Result<Vec<_>, _>>)
        .map_err(build_row_shape_error)?;
    edge_rows
        .into_iter()
        .map(
            |(
                edge_relation_kind,
                source_identity_key,
                source_key,
                target_identity_key,
                target_key,
                edge_resolution_kind_value,
                edge_unresolved_reason_value,
                site_source_file_path,
                site_byte_start_value,
                site_byte_end_value,
                edge_dispatch_metadata_text,
            )| {
                let source_key =
                    source_key.ok_or_else(|| GraphQueryRowReadError::DatasetRowShapeInvalid {
                        detail: format!(
                            "edge source identity {source_identity_key:?} has no qualified path"
                        ),
                    })?;
                if let Some(missing_target_id) = target_identity_key
                    && target_key.is_none()
                {
                    return Err(GraphQueryRowReadError::DatasetRowShapeInvalid {
                        detail: format!(
                            "edge target identity {missing_target_id:?} has no matching node row"
                        ),
                    });
                }
                Ok(GraphQueryEdgeRecord {
                    edge_relation_kind,
                    source_key,
                    target_key,
                    edge_resolution_kind_value,
                    edge_unresolved_reason_value,
                    site_source_file_path,
                    site_byte_start_value,
                    site_byte_end_value,
                    edge_dispatch_metadata_text,
                })
            },
        )
        .collect()
}

fn build_row_shape_error(error: impl std::fmt::Display) -> GraphQueryRowReadError {
    GraphQueryRowReadError::DatasetRowShapeInvalid {
        detail: error.to_string(),
    }
}

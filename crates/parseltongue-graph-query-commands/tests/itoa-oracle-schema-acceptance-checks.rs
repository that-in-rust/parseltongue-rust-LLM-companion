#![allow(clippy::unwrap_used, dead_code, unused_variables)]

use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

type OracleCallEdgeSite = (String, String, Vec<(i64, i64)>);

fn load_oracle_calls_adjacency() -> BTreeMap<String, Vec<OracleCallEdgeSite>> {
    todo!("load frozen oracle 1 calls edges from itoa-expected-declarations-graph-edges.json")
}

fn compute_oracle_reverse_closure(
    adjacency: &BTreeMap<String, Vec<OracleCallEdgeSite>>,
    target_label: &str,
    max_hops: usize,
) -> BTreeMap<String, usize> {
    todo!("compute reverse BFS closure over oracle 1 calls edges")
}

fn validate_json_against_schema(
    document: &Value,
    schema_root: &Value,
    schema_node: &Value,
    pointer: &str,
) -> Result<(), Vec<String>> {
    todo!("validate JSON document against frozen schema-v1-query-responses.json")
}

fn collect_required_key_set(node: &Value) -> BTreeSet<String> {
    todo!("extract required keys from schema node")
}

#[test]
fn test_verify_oracle_calls_closure() {
    let _ = load_oracle_calls_adjacency();
}

#[test]
fn test_validate_schema_responses_v1() {
    let _ = validate_json_against_schema(&Value::Null, &Value::Null, &Value::Null, "$");
}

//! Indexed v2 adjacency query, write, and overlay ports (L2).

use parseltongue_core_row_types::{
    BuildConfigIdentityKey, SemanticRelationKind, V2BrokenOverlayCaseRecord, V2BuildCoverageRecord,
    V2RaCrosscheckSummary, V2RaOverlayExtractionResult, V2SemanticEdgeRecord, WorkspaceFileStamp,
};
use std::path::Path;
use thiserror::Error;

#[derive(Clone, Debug, Error, Eq, PartialEq)]
pub enum V2StoreQueryError {
    #[error("v2 store IO failure: {detail}")]
    IoFailure { detail: String },
    #[error("v2 compiler or analyzer command failed: {detail}")]
    ProducerCommandFailure { detail: String },
    #[error("v2 parse failure: {detail}")]
    ParseFailure { detail: String },
    #[error("v2 invalid request: {detail}")]
    InvalidRequest { detail: String },
    #[error("v2 dataset not found: {detail}")]
    DatasetNotFound { detail: String },
}

pub trait V2AdjacencyQueryPort: Send + Sync {
    fn search_entities_by_query(
        &self,
        query: &str,
        limit: usize,
    ) -> Result<Vec<String>, V2StoreQueryError>;

    fn query_outgoing_semantic_edges(
        &self,
        owner: &str,
        relation_filter: Option<SemanticRelationKind>,
    ) -> Result<Vec<V2SemanticEdgeRecord>, V2StoreQueryError>;

    fn query_incoming_semantic_edges(
        &self,
        target: &str,
        relation_filter: Option<SemanticRelationKind>,
        max_hops: usize,
    ) -> Result<Vec<V2SemanticEdgeRecord>, V2StoreQueryError>;

    fn query_edges_by_relation(
        &self,
        relation: SemanticRelationKind,
    ) -> Result<Vec<V2SemanticEdgeRecord>, V2StoreQueryError>;

    fn query_build_coverage_summary(&self)
    -> Result<Vec<V2BuildCoverageRecord>, V2StoreQueryError>;

    fn total_edge_count(&self) -> usize;
}

pub trait V2AdjacencyWritePort: Send + Sync {
    fn replace_build_config_edges(
        &mut self,
        build_config: &BuildConfigIdentityKey,
        crate_name: &str,
        edges: Vec<V2SemanticEdgeRecord>,
    ) -> Result<usize, V2StoreQueryError>;

    fn mark_shard_as_prior_build(
        &mut self,
        build_config: &BuildConfigIdentityKey,
        crate_name: &str,
    ) -> bool;

    fn persist_indexed_dataset_snapshot(&self, output_path: &Path)
    -> Result<(), V2StoreQueryError>;
}

pub trait V2OverlayDiagnosticPort: Send + Sync {
    fn collect_analyzer_crosscheck_summary(
        &self,
        workspace_root: &Path,
    ) -> Result<V2RaCrosscheckSummary, V2StoreQueryError>;

    fn evaluate_broken_overlay_cases(
        &self,
        workspace_root: &Path,
        cargo_target_dir: &Path,
    ) -> Result<Vec<V2BrokenOverlayCaseRecord>, V2StoreQueryError>;

    fn collect_broken_workspace_overlay_edges(
        &self,
        workspace_root: &Path,
        build_config: &BuildConfigIdentityKey,
    ) -> Result<V2RaOverlayExtractionResult, V2StoreQueryError>;
}

pub trait WorkspaceFingerprintProvider: Send + Sync {
    fn compute_workspace_file_stamp(
        &self,
        workspace_root: &Path,
    ) -> Result<WorkspaceFileStamp, V2StoreQueryError>;
}

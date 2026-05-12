//! Segregated Catalog Traits
//!
//! This module defines the trait hierarchy for Iceberg catalog operations.
//! Following Interface Segregation Principle, the monolithic Catalog trait
//! is split into focused, composable traits.
//!
//! # Trait Hierarchy
//!
//! ```text
//! ┌─────────────────────────────────────────────────────────────────┐
//! │                    IcebergCatalog (super trait)                 │
//! │           Combines all sub-traits for full functionality        │
//! └─────────────────────────────────────────────────────────────────┘
//!                               │
//!       ┌───────────────────────┼───────────────────────┐
//!       ▼                       ▼                       ▼
//! ┌─────────────┐       ┌─────────────┐       ┌─────────────┐
//! │ Namespace   │       │   Table     │       │    Ref      │
//! │  Catalog    │       │  Catalog    │       │  Catalog    │
//! └─────────────┘       └─────────────┘       └─────────────┘
//!                                                   │
//!                                           ┌─────────────┐
//!                                           │   Merge     │
//!                                           │  Catalog    │
//!                                           └─────────────┘
//! ```

use penguin_core::{
    schema::Schema,
    table::{PartitionSpec, SnapshotRef, TableMetadata},
    types::{Namespace, Properties, TableIdentifier},
    Result,
};
use std::collections::HashMap;

// ============================================================================
// Namespace Operations
// ============================================================================

/// Namespace management operations for an Iceberg catalog.
///
/// Namespaces are hierarchical containers for tables, similar to databases
/// or schemas in traditional RDBMS.
#[async_trait::async_trait]
pub trait NamespaceCatalog: Send + Sync {
    /// List all namespaces, optionally filtered by parent.
    ///
    /// # Arguments
    /// * `parent` - If provided, list child namespaces under this parent
    ///
    /// # Returns
    /// A vector of namespaces
    async fn list_namespaces(&self, parent: Option<&Namespace>) -> Result<Vec<Namespace>>;

    /// Create a new namespace with properties.
    ///
    /// # Arguments
    /// * `namespace` - The namespace to create
    /// * `properties` - Metadata properties for the namespace
    async fn create_namespace(
        &self,
        namespace: &Namespace,
        properties: Properties,
    ) -> Result<Namespace>;

    /// Get namespace properties.
    async fn get_namespace(&self, namespace: &Namespace) -> Result<Properties>;

    /// Check if a namespace exists.
    async fn namespace_exists(&self, namespace: &Namespace) -> Result<bool>;

    /// Update namespace properties.
    ///
    /// Properties are merged with existing ones.
    async fn update_namespace(
        &self,
        namespace: &Namespace,
        updates: Properties,
    ) -> Result<Properties>;

    /// Drop a namespace.
    ///
    /// # Errors
    /// Returns error if namespace contains tables or doesn't exist.
    async fn drop_namespace(&self, namespace: &Namespace) -> Result<()>;
}

// ============================================================================
// Table Operations
// ============================================================================

/// Table management operations for an Iceberg catalog.
///
/// Handles CRUD operations for Iceberg tables including schema,
/// partitioning, and metadata management.
#[async_trait::async_trait]
pub trait TableCatalog: Send + Sync {
    /// List all tables in a namespace.
    async fn list_tables(&self, namespace: &Namespace) -> Result<Vec<TableIdentifier>>;

    /// Create a new table.
    ///
    /// # Arguments
    /// * `identifier` - Fully qualified table name (namespace + table)
    /// * `schema` - Table schema definition
    /// * `partition_spec` - Optional partitioning specification
    /// * `properties` - Table properties
    async fn create_table(
        &self,
        identifier: &TableIdentifier,
        schema: Schema,
        partition_spec: Option<PartitionSpec>,
        properties: Properties,
    ) -> Result<TableMetadata>;

    /// Load table metadata.
    async fn load_table(&self, identifier: &TableIdentifier) -> Result<TableMetadata>;

    /// Check if a table exists.
    async fn table_exists(&self, identifier: &TableIdentifier) -> Result<bool>;

    /// Drop a table.
    ///
    /// For catalogs with garbage collection, this may perform a soft delete.
    async fn drop_table(&self, identifier: &TableIdentifier) -> Result<()>;

    /// Register an existing table from external metadata.
    ///
    /// Used when importing tables discovered from object storage.
    async fn register_table(
        &self,
        identifier: &TableIdentifier,
        metadata: TableMetadata,
    ) -> Result<TableMetadata>;

    /// Rename a table.
    async fn rename_table(
        &self,
        from: &TableIdentifier,
        to: &TableIdentifier,
    ) -> Result<TableMetadata>;

    /// Update table metadata.
    ///
    /// This is the core operation for committing changes to a table.
    async fn update_table(
        &self,
        identifier: &TableIdentifier,
        metadata: TableMetadata,
    ) -> Result<TableMetadata>;
}

// ============================================================================
// Reference (Branch/Tag) Operations
// ============================================================================

/// The source for creating a branch or tag.
/// 
/// Allows specifying either a specific snapshot ID or a reference name (branch/tag)
/// to base the new branch/tag on.
#[derive(Debug, Clone)]
pub enum RefSource {
    /// Create from a specific snapshot ID
    SnapshotId(i64),
    /// Create from an existing reference (branch or tag)
    Ref(String),
}

impl RefSource {
    /// Create from a snapshot ID
    pub fn snapshot(id: i64) -> Self {
        RefSource::SnapshotId(id)
    }

    /// Create from a reference name
    pub fn from_ref(name: impl Into<String>) -> Self {
        RefSource::Ref(name.into())
    }

    /// Create from main branch
    pub fn main() -> Self {
        RefSource::Ref("main".to_string())
    }
}

impl Default for RefSource {
    fn default() -> Self {
        RefSource::main()
    }
}

/// Branch and tag operations for Write-Audit-Publish (WAP) patterns.
///
/// Iceberg refs allow:
/// - **Branches**: Mutable pointers to snapshots for isolated writes
/// - **Tags**: Immutable pointers for marking releases/milestones
#[async_trait::async_trait]
pub trait RefCatalog: Send + Sync {
    /// Create a branch from a snapshot or another ref.
    ///
    /// # Arguments
    /// * `identifier` - The table
    /// * `branch_name` - Name for the new branch
    /// * `source` - The source to branch from (snapshot ID or ref name)
    /// * `min_snapshots_to_keep` - Retention policy
    /// * `max_snapshot_age_ms` - Max age before cleanup
    ///
    /// # Examples
    /// ```ignore
    /// // Branch from main
    /// catalog.create_branch(&table_id, "dev", RefSource::main(), None, None).await?;
    /// 
    /// // Branch from a specific snapshot
    /// catalog.create_branch(&table_id, "feature", RefSource::snapshot(12345), None, None).await?;
    /// 
    /// // Branch from another branch
    /// catalog.create_branch(&table_id, "hotfix", RefSource::from_ref("release-v1"), None, None).await?;
    /// ```
    async fn create_branch(
        &self,
        identifier: &TableIdentifier,
        branch_name: &str,
        source: RefSource,
        min_snapshots_to_keep: Option<i32>,
        max_snapshot_age_ms: Option<i64>,
    ) -> Result<()>;

    /// Create a tag for a snapshot or ref.
    ///
    /// Tags are immutable - once created, they always point to the same snapshot.
    async fn create_tag(
        &self,
        identifier: &TableIdentifier,
        tag_name: &str,
        source: RefSource,
    ) -> Result<()>;

    /// List all refs (branches and tags) for a table.
    async fn list_refs(
        &self,
        identifier: &TableIdentifier,
    ) -> Result<Vec<(String, SnapshotRef)>>;

    /// Get a specific ref by name.
    async fn get_ref(
        &self,
        identifier: &TableIdentifier,
        ref_name: &str,
    ) -> Result<SnapshotRef>;

    /// Delete a ref.
    ///
    /// # Errors
    /// Returns error if trying to delete the "main" branch.
    async fn delete_ref(&self, identifier: &TableIdentifier, ref_name: &str) -> Result<()>;

    /// Fast-forward a branch to a new snapshot.
    ///
    /// Used for publishing audited data from a staging branch.
    async fn fast_forward_branch(
        &self,
        identifier: &TableIdentifier,
        branch_name: &str,
        to_snapshot_id: i64,
    ) -> Result<()>;

    /// Load table metadata at a specific ref.
    ///
    /// Returns metadata with current_snapshot_id set to the ref's snapshot.
    async fn load_table_at_ref(
        &self,
        identifier: &TableIdentifier,
        ref_name: &str,
    ) -> Result<TableMetadata>;
}

// ============================================================================
// Merge Operations
// ============================================================================

/// Advanced branch merge operations.
///
/// These operations enable complex branching workflows similar to git.
#[async_trait::async_trait]
pub trait MergeCatalog: Send + Sync {
    /// Cherry-pick a snapshot from one branch to another.
    ///
    /// Applies changes from a specific snapshot without its history.
    ///
    /// # Returns
    /// The new snapshot ID created on the target branch.
    async fn cherry_pick(
        &self,
        identifier: &TableIdentifier,
        from_snapshot_id: i64,
        to_branch: &str,
    ) -> Result<i64>;

    /// Merge one branch into another.
    ///
    /// # Arguments
    /// * `source_branch` - Branch to merge from
    /// * `target_branch` - Branch to merge into
    /// * `strategy` - How to handle the merge
    async fn merge_branch(
        &self,
        identifier: &TableIdentifier,
        source_branch: &str,
        target_branch: &str,
        strategy: MergeStrategy,
    ) -> Result<MergeResult>;

    /// Detect conflicts between two branches.
    ///
    /// Returns a list of conflicts that would occur if merging.
    async fn detect_conflicts(
        &self,
        identifier: &TableIdentifier,
        branch_a: &str,
        branch_b: &str,
    ) -> Result<Vec<Conflict>>;

    /// Get branch lineage (ancestor snapshots).
    ///
    /// Returns snapshots from the branch tip back to the root.
    async fn get_branch_lineage(
        &self,
        identifier: &TableIdentifier,
        branch_name: &str,
    ) -> Result<Vec<SnapshotInfo>>;

    /// Cleanup old branches based on retention policy.
    ///
    /// # Returns
    /// Names of deleted branches.
    async fn cleanup_branches(&self, identifier: &TableIdentifier) -> Result<Vec<String>>;
}

// ============================================================================
// Combined Catalog Trait
// ============================================================================

/// Full Iceberg catalog interface.
///
/// This is the main trait that combines all catalog operations.
/// Implementations should implement this trait to provide full functionality.
pub trait IcebergCatalog: NamespaceCatalog + TableCatalog + RefCatalog + MergeCatalog {}

// Blanket implementation: any type implementing all sub-traits is an IcebergCatalog
impl<T> IcebergCatalog for T where T: NamespaceCatalog + TableCatalog + RefCatalog + MergeCatalog {}

// ============================================================================
// Supporting Types
// ============================================================================

/// Merge strategy for branch operations.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MergeStrategy {
    /// Fast-forward only (fails if not possible)
    FastForward,
    /// Create a merge commit combining both branches
    Merge,
    /// Squash source branch commits into a single commit
    Squash,
    /// Rebase source branch onto target
    Rebase,
    /// Resolve conflicts by preferring source
    ResolveWithSource,
    /// Resolve conflicts by preferring target
    ResolveWithTarget,
    /// Manual conflict resolution required
    Manual,
}

/// Result of a merge operation.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(tag = "status")]
pub enum MergeResult {
    /// Merge succeeded
    Success {
        merged_snapshot_id: i64,
        commits_merged: usize,
    },
    /// Merge has conflicts that need resolution
    Conflict(Vec<Conflict>),
}

/// Represents a conflict between branches.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Conflict {
    pub conflict_type: ConflictType,
    pub path: String,
    pub source_snapshot_id: i64,
    pub target_snapshot_id: i64,
    pub description: String,
}

/// Types of conflicts that can occur during merge.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ConflictType {
    /// Same file modified in both branches
    DataFileModified,
    /// File deleted in one branch, modified in another
    DeleteModify,
    /// Schema changed in incompatible ways
    SchemaEvolved,
    /// Partition spec conflicts
    PartitionConflict,
}

/// Snapshot information for lineage tracking.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SnapshotInfo {
    pub snapshot_id: i64,
    pub parent_snapshot_id: Option<i64>,
    pub timestamp_ms: i64,
    pub operation: String,
    pub summary: HashMap<String, String>,
}

//! State Store Backed Catalog Implementation
//!
//! This module provides `StateBackedCatalog`, a catalog implementation that
//! uses a `StateStore` as its persistence backend. This is the recommended
//! catalog type for production deployments without an external catalog.
//!
//! # Architecture
//!
//! ```text
//! ┌─────────────────────────────────────────────────────────────────┐
//! │                      StateBackedCatalog                         │
//! │                  (implements Catalog trait)                     │
//! └─────────────────────────────────────────────────────────────────┘
//!                               │
//!                               ▼
//! ┌─────────────────────────────────────────────────────────────────┐
//! │                        StateStore                               │
//! │              (trait for catalog state persistence)              │
//! └─────────────────────────────────────────────────────────────────┘
//!                               │
//!     ┌─────────┬─────────┬─────────┬─────────┬─────────┐
//!     ▼         ▼         ▼         ▼         ▼         ▼
//! ┌───────┐ ┌───────┐ ┌───────┐ ┌───────┐ ┌───────┐ ┌───────┐
//! │Memory │ │Postgres│ │Dynamo │ │Cosmos │ │Object │ │Iceberg│
//! └───────┘ └───────┘ └───────┘ └───────┘ └───────┘ └───────┘
//! ```
//!
//! # Supported Backends
//!
//! - **Memory**: In-memory storage (testing/development)
//! - **SQL/Postgres**: PostgreSQL for traditional deployments
//! - **DynamoDB**: AWS serverless (planned)
//! - **CosmosDB**: Azure serverless (planned)
//! - **Object Storage**: S3/GCS/Azure Blob (planned)
//! - **Iceberg**: JSON files in your data lake storage
//!
//! # Example
//!
//! ```rust,ignore
//! use penguin_catalog::{StateBackedCatalog, StateStoreFactory, StateStoreConfig};
//!
//! // Create a catalog backed by PostgreSQL
//! let store_config = StateStoreConfig::Sql {
//!     uri: "postgresql://localhost/penguin".to_string(),
//!     pool_size: 10,
//!     schema: "catalog".to_string(),
//! };
//! let state_store = StateStoreFactory::create(store_config).await?;
//! let catalog = StateBackedCatalog::new(state_store, "/warehouse".to_string());
//!
//! // Create a namespace
//! let ns = Namespace::from_str("analytics");
//! catalog.create_namespace(&ns, HashMap::new()).await?;
//! ```

use std::{collections::HashMap, sync::Arc};

use penguin_core::{
    schema::Schema,
    table::{PartitionSpec, RefType, Snapshot, SnapshotRef, SnapshotSummary, TableMetadata},
    types::{Namespace, Properties, TableIdentifier},
    PenguinError, Result,
};

use crate::{
    operations::{BranchOperations, MergeOperations},
    state::{NamespaceState, StateStore, TableState},
    traits::{
        Conflict, MergeCatalog, MergeResult, MergeStrategy, NamespaceCatalog, RefCatalog,
        RefSource, SnapshotInfo, TableCatalog,
    },
};

/// Catalog implementation backed by a StateStore.
///
/// This catalog stores all metadata in a `StateStore`, making it suitable
/// for production use with various backend storage options (PostgreSQL,
/// DynamoDB, Iceberg files, etc.).
pub struct StateBackedCatalog {
    /// The backing state store
    state_store: Arc<dyn StateStore>,
    /// Warehouse location for table data
    warehouse_location: String,
}

impl StateBackedCatalog {
    /// Create a new StateBackedCatalog.
    ///
    /// # Arguments
    ///
    /// * `state_store` - The state store to use for persistence
    /// * `warehouse_location` - Base path for table data storage
    pub fn new(state_store: Arc<dyn StateStore>, warehouse_location: String) -> Self {
        Self {
            state_store,
            warehouse_location,
        }
    }

    /// Create from a boxed state store.
    pub fn from_boxed(state_store: Box<dyn StateStore>, warehouse_location: String) -> Self {
        Self {
            state_store: Arc::from(state_store),
            warehouse_location,
        }
    }

    /// Get the state store type (for debugging).
    pub fn store_type(&self) -> &'static str {
        self.state_store.store_type()
    }

    /// Get the warehouse location.
    pub fn warehouse_location(&self) -> &str {
        &self.warehouse_location
    }
}

impl std::fmt::Debug for StateBackedCatalog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StateBackedCatalog")
            .field("store_type", &self.state_store.store_type())
            .field("warehouse_location", &self.warehouse_location)
            .finish()
    }
}

// ============================================================================
// NamespaceCatalog Implementation
// ============================================================================

#[async_trait::async_trait]
impl NamespaceCatalog for StateBackedCatalog {
    async fn list_namespaces(&self, parent: Option<&Namespace>) -> Result<Vec<Namespace>> {
        let mut namespaces = self.state_store.list_namespace_keys(parent).await?;
        namespaces.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(namespaces)
    }

    async fn create_namespace(
        &self,
        namespace: &Namespace,
        properties: Properties,
    ) -> Result<Namespace> {
        // Check if namespace already exists
        if self.state_store.get_namespace(namespace).await?.is_some() {
            return Err(PenguinError::Internal(format!(
                "Namespace already exists: {}",
                namespace.to_string()
            )));
        }

        let state = NamespaceState::new(properties);
        self.state_store.put_namespace(namespace, state).await?;
        Ok(namespace.clone())
    }

    async fn get_namespace(&self, namespace: &Namespace) -> Result<Properties> {
        self.state_store
            .get_namespace(namespace)
            .await?
            .map(|state| state.properties)
            .ok_or_else(|| PenguinError::NamespaceNotFound(namespace.to_string()))
    }

    async fn namespace_exists(&self, namespace: &Namespace) -> Result<bool> {
        Ok(self.state_store.get_namespace(namespace).await?.is_some())
    }

    async fn update_namespace(
        &self,
        namespace: &Namespace,
        updates: Properties,
    ) -> Result<Properties> {
        let mut state = self
            .state_store
            .get_namespace(namespace)
            .await?
            .ok_or_else(|| PenguinError::NamespaceNotFound(namespace.to_string()))?;

        state.properties.extend(updates);
        state.updated_at = chrono::Utc::now().timestamp_millis();
        self.state_store
            .put_namespace(namespace, state.clone())
            .await?;
        Ok(state.properties)
    }

    async fn drop_namespace(&self, namespace: &Namespace) -> Result<()> {
        if !self.state_store.delete_namespace(namespace).await? {
            return Err(PenguinError::NamespaceNotFound(namespace.to_string()));
        }
        Ok(())
    }
}

// ============================================================================
// TableCatalog Implementation
// ============================================================================

#[async_trait::async_trait]
impl TableCatalog for StateBackedCatalog {
    async fn list_tables(&self, namespace: &Namespace) -> Result<Vec<TableIdentifier>> {
        let mut tables = self.state_store.list_table_keys(namespace).await?;
        tables.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(tables)
    }

    async fn create_table(
        &self,
        identifier: &TableIdentifier,
        schema: Schema,
        partition_spec: Option<PartitionSpec>,
        properties: Properties,
    ) -> Result<TableMetadata> {
        // Check if table already exists
        if self.state_store.table_exists(identifier).await? {
            return Err(PenguinError::Internal(format!(
                "Table already exists: {}",
                identifier.fully_qualified_name()
            )));
        }

        // Ensure namespace exists, create if not
        if self
            .state_store
            .get_namespace(&identifier.namespace)
            .await?
            .is_none()
        {
            let ns_state = NamespaceState::new(HashMap::new());
            self.state_store
                .put_namespace(&identifier.namespace, ns_state)
                .await?;
        }

        // Create initial snapshot for the table
        let timestamp = chrono::Utc::now().timestamp_millis();
        let snapshot_id = 1;
        let initial_snapshot = Snapshot {
            snapshot_id,
            parent_snapshot_id: None,
            sequence_number: 0,
            timestamp_ms: timestamp,
            manifest_list: format!(
                "{}/{}/metadata/snap-{}-1.avro",
                self.warehouse_location,
                identifier.fully_qualified_name(),
                snapshot_id
            ),
            summary: SnapshotSummary {
                operation: "append".to_string(),
                additional_properties: HashMap::new(),
            },
            schema_id: Some(0),
        };

        // Initialize with main branch pointing to initial snapshot
        let mut refs = HashMap::new();
        refs.insert(
            "main".to_string(),
            SnapshotRef {
                snapshot_id,
                ref_type: RefType::Branch,
                min_snapshots_to_keep: None,
                max_ref_age_ms: None,
                max_snapshot_age_ms: None,
            },
        );

        let metadata = TableMetadata {
            format_version: 2,
            table_uuid: uuid::Uuid::new_v4(),
            location: format!(
                "{}/{}",
                self.warehouse_location,
                identifier.fully_qualified_name()
            ),
            last_sequence_number: 0,
            last_updated_ms: timestamp,
            last_column_id: schema.fields.iter().map(|f| f.id).max().unwrap_or(0),
            schemas: vec![schema],
            current_schema_id: 0,
            partition_specs: partition_spec.map(|spec| vec![spec]).unwrap_or_default(),
            default_spec_id: 0,
            last_partition_id: 0,
            properties,
            current_snapshot_id: Some(snapshot_id),
            snapshots: vec![initial_snapshot],
            snapshot_log: vec![],
            metadata_log: vec![],
            sort_orders: vec![],
            default_sort_order_id: 0,
            refs,
        };

        let state = TableState::new(metadata.clone());
        self.state_store.put_table(identifier, state).await?;
        Ok(metadata)
    }

    async fn load_table(&self, identifier: &TableIdentifier) -> Result<TableMetadata> {
        self.state_store
            .get_table(identifier)
            .await?
            .filter(|state| !state.deleted)
            .map(|state| state.metadata)
            .ok_or_else(|| PenguinError::TableNotFound(identifier.fully_qualified_name()))
    }

    async fn table_exists(&self, identifier: &TableIdentifier) -> Result<bool> {
        Ok(self
            .state_store
            .get_table(identifier)
            .await?
            .map(|state| !state.deleted)
            .unwrap_or(false))
    }

    async fn drop_table(&self, identifier: &TableIdentifier) -> Result<()> {
        if !self.state_store.delete_table(identifier).await? {
            return Err(PenguinError::TableNotFound(
                identifier.fully_qualified_name(),
            ));
        }
        Ok(())
    }

    async fn register_table(
        &self,
        identifier: &TableIdentifier,
        metadata: TableMetadata,
    ) -> Result<TableMetadata> {
        // Ensure namespace exists, create if not
        if self
            .state_store
            .get_namespace(&identifier.namespace)
            .await?
            .is_none()
        {
            let ns_state = NamespaceState::new(HashMap::new());
            self.state_store
                .put_namespace(&identifier.namespace, ns_state)
                .await?;
        }

        // Check if table already exists
        if self.state_store.table_exists(identifier).await? {
            return Err(PenguinError::Internal(format!(
                "Table already registered: {}",
                identifier.fully_qualified_name()
            )));
        }

        let state = TableState::new(metadata.clone());
        self.state_store.put_table(identifier, state).await?;
        Ok(metadata)
    }

    async fn rename_table(
        &self,
        from: &TableIdentifier,
        to: &TableIdentifier,
    ) -> Result<TableMetadata> {
        let state = self
            .state_store
            .get_table(from)
            .await?
            .filter(|s| !s.deleted)
            .ok_or_else(|| PenguinError::TableNotFound(from.fully_qualified_name()))?;

        // Create at new location
        self.state_store.put_table(to, state.clone()).await?;

        // Delete from old location
        self.state_store.delete_table(from).await?;

        Ok(state.metadata)
    }

    async fn update_table(
        &self,
        identifier: &TableIdentifier,
        metadata: TableMetadata,
    ) -> Result<TableMetadata> {
        let mut state = self
            .state_store
            .get_table(identifier)
            .await?
            .ok_or_else(|| PenguinError::TableNotFound(identifier.fully_qualified_name()))?;

        state.metadata = metadata.clone();
        state.updated_at = chrono::Utc::now().timestamp_millis();
        self.state_store.put_table(identifier, state).await?;
        Ok(metadata)
    }
}

// ============================================================================
// RefCatalog Implementation
// ============================================================================

#[async_trait::async_trait]
impl RefCatalog for StateBackedCatalog {
    async fn create_branch(
        &self,
        identifier: &TableIdentifier,
        branch_name: &str,
        source: RefSource,
        min_snapshots_to_keep: Option<i32>,
        max_snapshot_age_ms: Option<i64>,
    ) -> Result<()> {
        let mut state = self
            .state_store
            .get_table(identifier)
            .await?
            .filter(|s| !s.deleted)
            .ok_or_else(|| PenguinError::TableNotFound(identifier.fully_qualified_name()))?;

        let metadata = &mut state.metadata;

        // Resolve the snapshot ID from the source
        let snapshot_id = match &source {
            RefSource::SnapshotId(id) => *id,
            RefSource::Ref(ref_name) => metadata
                .refs
                .get(ref_name)
                .map(|r| r.snapshot_id)
                .ok_or_else(|| {
                    PenguinError::Internal(format!(
                        "Reference '{}' not found in table {}",
                        ref_name,
                        identifier.fully_qualified_name()
                    ))
                })?,
        };

        // Verify snapshot exists (if there are any snapshots)
        if !metadata.snapshots.is_empty()
            && !metadata
                .snapshots
                .iter()
                .any(|s| s.snapshot_id == snapshot_id)
        {
            return Err(PenguinError::Internal(format!(
                "Snapshot {} not found in table {}",
                snapshot_id,
                identifier.fully_qualified_name()
            )));
        }

        // Check if branch already exists
        if metadata.refs.contains_key(branch_name) {
            return Err(PenguinError::Internal(format!(
                "Branch {} already exists",
                branch_name
            )));
        }

        let snapshot_ref = SnapshotRef::branch_with_retention(
            snapshot_id,
            min_snapshots_to_keep,
            max_snapshot_age_ms,
        );
        metadata.refs.insert(branch_name.to_string(), snapshot_ref);

        state.updated_at = chrono::Utc::now().timestamp_millis();
        self.state_store.put_table(identifier, state).await?;
        Ok(())
    }

    async fn create_tag(
        &self,
        identifier: &TableIdentifier,
        tag_name: &str,
        source: RefSource,
    ) -> Result<()> {
        let mut state = self
            .state_store
            .get_table(identifier)
            .await?
            .filter(|s| !s.deleted)
            .ok_or_else(|| PenguinError::TableNotFound(identifier.fully_qualified_name()))?;

        let metadata = &mut state.metadata;

        // Resolve the snapshot ID from the source
        let snapshot_id = match &source {
            RefSource::SnapshotId(id) => *id,
            RefSource::Ref(ref_name) => metadata
                .refs
                .get(ref_name)
                .map(|r| r.snapshot_id)
                .ok_or_else(|| {
                    PenguinError::Internal(format!(
                        "Reference '{}' not found in table {}",
                        ref_name,
                        identifier.fully_qualified_name()
                    ))
                })?,
        };

        // Verify snapshot exists (if there are any snapshots)
        if !metadata.snapshots.is_empty()
            && !metadata
                .snapshots
                .iter()
                .any(|s| s.snapshot_id == snapshot_id)
        {
            return Err(PenguinError::Internal(format!(
                "Snapshot {} not found in table {}",
                snapshot_id,
                identifier.fully_qualified_name()
            )));
        }

        // Check if tag already exists
        if metadata.refs.contains_key(tag_name) {
            return Err(PenguinError::Internal(format!(
                "Tag {} already exists",
                tag_name
            )));
        }

        let snapshot_ref = SnapshotRef::tag(snapshot_id);
        metadata.refs.insert(tag_name.to_string(), snapshot_ref);

        state.updated_at = chrono::Utc::now().timestamp_millis();
        self.state_store.put_table(identifier, state).await?;
        Ok(())
    }

    async fn list_refs(&self, identifier: &TableIdentifier) -> Result<Vec<(String, SnapshotRef)>> {
        let state = self
            .state_store
            .get_table(identifier)
            .await?
            .filter(|s| !s.deleted)
            .ok_or_else(|| PenguinError::TableNotFound(identifier.fully_qualified_name()))?;

        let mut refs: Vec<_> = state
            .metadata
            .refs
            .iter()
            .map(|(name, ref_data)| (name.clone(), ref_data.clone()))
            .collect();
        refs.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(refs)
    }

    async fn get_ref(&self, identifier: &TableIdentifier, ref_name: &str) -> Result<SnapshotRef> {
        let state = self
            .state_store
            .get_table(identifier)
            .await?
            .filter(|s| !s.deleted)
            .ok_or_else(|| PenguinError::TableNotFound(identifier.fully_qualified_name()))?;

        state.metadata.refs.get(ref_name).cloned().ok_or_else(|| {
            PenguinError::Internal(format!(
                "Reference {} not found in table {}",
                ref_name,
                identifier.fully_qualified_name()
            ))
        })
    }

    async fn delete_ref(&self, identifier: &TableIdentifier, ref_name: &str) -> Result<()> {
        let mut state = self
            .state_store
            .get_table(identifier)
            .await?
            .filter(|s| !s.deleted)
            .ok_or_else(|| PenguinError::TableNotFound(identifier.fully_qualified_name()))?;

        // Don't allow deleting the main branch
        if ref_name == "main" {
            return Err(PenguinError::Internal(
                "Cannot delete main branch".to_string(),
            ));
        }

        if state.metadata.refs.remove(ref_name).is_none() {
            return Err(PenguinError::Internal(format!(
                "Reference {} not found in table {}",
                ref_name,
                identifier.fully_qualified_name()
            )));
        }

        state.updated_at = chrono::Utc::now().timestamp_millis();
        self.state_store.put_table(identifier, state).await?;
        Ok(())
    }

    async fn fast_forward_branch(
        &self,
        identifier: &TableIdentifier,
        branch_name: &str,
        to_snapshot_id: i64,
    ) -> Result<()> {
        let mut state = self
            .state_store
            .get_table(identifier)
            .await?
            .filter(|s| !s.deleted)
            .ok_or_else(|| PenguinError::TableNotFound(identifier.fully_qualified_name()))?;

        let metadata = &mut state.metadata;

        // Verify snapshot exists
        if !metadata
            .snapshots
            .iter()
            .any(|s| s.snapshot_id == to_snapshot_id)
        {
            return Err(PenguinError::Internal(format!(
                "Snapshot {} not found in table {}",
                to_snapshot_id,
                identifier.fully_qualified_name()
            )));
        }

        // Get the branch reference
        let branch_ref = metadata.refs.get_mut(branch_name).ok_or_else(|| {
            PenguinError::Internal(format!(
                "Branch {} not found in table {}",
                branch_name,
                identifier.fully_qualified_name()
            ))
        })?;

        // Ensure it's a branch, not a tag
        if branch_ref.ref_type != RefType::Branch {
            return Err(PenguinError::Internal(format!(
                "{} is a tag, not a branch",
                branch_name
            )));
        }

        // Fast-forward the branch
        branch_ref.snapshot_id = to_snapshot_id;

        // If fast-forwarding main, also update current_snapshot_id
        if branch_name == "main" {
            metadata.current_snapshot_id = Some(to_snapshot_id);
        }

        state.updated_at = chrono::Utc::now().timestamp_millis();
        self.state_store.put_table(identifier, state).await?;
        Ok(())
    }

    async fn load_table_at_ref(
        &self,
        identifier: &TableIdentifier,
        ref_name: &str,
    ) -> Result<TableMetadata> {
        let state = self
            .state_store
            .get_table(identifier)
            .await?
            .filter(|s| !s.deleted)
            .ok_or_else(|| PenguinError::TableNotFound(identifier.fully_qualified_name()))?;

        let mut metadata = state.metadata;

        // Get the reference
        let snapshot_ref = metadata.refs.get(ref_name).ok_or_else(|| {
            PenguinError::Internal(format!(
                "Reference {} not found in table {}",
                ref_name,
                identifier.fully_qualified_name()
            ))
        })?;

        // Set the current snapshot to the referenced snapshot
        metadata.current_snapshot_id = Some(snapshot_ref.snapshot_id);

        Ok(metadata)
    }
}

// ============================================================================
// MergeCatalog Implementation
// ============================================================================

#[async_trait::async_trait]
impl MergeCatalog for StateBackedCatalog {
    async fn cherry_pick(
        &self,
        identifier: &TableIdentifier,
        from_snapshot_id: i64,
        to_branch: &str,
    ) -> Result<i64> {
        let mut state = self
            .state_store
            .get_table(identifier)
            .await?
            .filter(|s| !s.deleted)
            .ok_or_else(|| PenguinError::TableNotFound(identifier.fully_qualified_name()))?;

        let metadata = &mut state.metadata;

        // Find the source snapshot
        let source_snapshot = metadata
            .snapshots
            .iter()
            .find(|s| s.snapshot_id == from_snapshot_id)
            .ok_or_else(|| {
                PenguinError::Internal(format!("Snapshot {} not found", from_snapshot_id))
            })?
            .clone();

        // Get target branch
        let target_ref = metadata
            .refs
            .get(to_branch)
            .ok_or_else(|| PenguinError::Internal(format!("Branch {} not found", to_branch)))?;

        if target_ref.ref_type != RefType::Branch {
            return Err(PenguinError::Internal(format!(
                "{} is not a branch",
                to_branch
            )));
        }

        // Create new snapshot based on cherry-picked changes
        let new_snapshot_id = chrono::Utc::now().timestamp_millis();
        let mut new_snapshot = source_snapshot;
        new_snapshot.snapshot_id = new_snapshot_id;
        new_snapshot.parent_snapshot_id = Some(target_ref.snapshot_id);
        new_snapshot.timestamp_ms = chrono::Utc::now().timestamp_millis();

        // Add cherry-pick info to summary
        new_snapshot.summary.additional_properties.insert(
            "cherry-picked-from".to_string(),
            from_snapshot_id.to_string(),
        );

        metadata.snapshots.push(new_snapshot);

        // Update branch ref
        if let Some(branch_ref) = metadata.refs.get_mut(to_branch) {
            branch_ref.snapshot_id = new_snapshot_id;
        }

        state.updated_at = chrono::Utc::now().timestamp_millis();
        self.state_store.put_table(identifier, state).await?;

        Ok(new_snapshot_id)
    }

    async fn merge_branch(
        &self,
        identifier: &TableIdentifier,
        source_branch: &str,
        target_branch: &str,
        strategy: MergeStrategy,
    ) -> Result<MergeResult> {
        let mut state = self
            .state_store
            .get_table(identifier)
            .await?
            .filter(|s| !s.deleted)
            .ok_or_else(|| PenguinError::TableNotFound(identifier.fully_qualified_name()))?;

        let metadata = &mut state.metadata;

        // Use the operations module for merge logic
        let result = MergeOperations::merge(metadata, source_branch, target_branch, strategy, None)
            .map_err(|e| PenguinError::Internal(e.to_string()))?;

        state.updated_at = chrono::Utc::now().timestamp_millis();
        self.state_store.put_table(identifier, state).await?;

        Ok(result)
    }

    async fn detect_conflicts(
        &self,
        identifier: &TableIdentifier,
        branch_a: &str,
        branch_b: &str,
    ) -> Result<Vec<Conflict>> {
        let state = self
            .state_store
            .get_table(identifier)
            .await?
            .filter(|s| !s.deleted)
            .ok_or_else(|| PenguinError::TableNotFound(identifier.fully_qualified_name()))?;

        // Use the operations module for conflict detection
        MergeOperations::detect_conflicts(&state.metadata, branch_a, branch_b)
            .map_err(|e| PenguinError::Internal(e.to_string()))
    }

    async fn get_branch_lineage(
        &self,
        identifier: &TableIdentifier,
        branch_name: &str,
    ) -> Result<Vec<SnapshotInfo>> {
        let state = self
            .state_store
            .get_table(identifier)
            .await?
            .filter(|s| !s.deleted)
            .ok_or_else(|| PenguinError::TableNotFound(identifier.fully_qualified_name()))?;

        let metadata = &state.metadata;

        // Use the operations module to get lineage
        let lineage_ids = BranchOperations::get_lineage(metadata, branch_name)
            .map_err(|e| PenguinError::Internal(e.to_string()))?;

        let mut lineage = Vec::new();
        for snapshot_id in lineage_ids {
            if let Some(snapshot) = metadata
                .snapshots
                .iter()
                .find(|s| s.snapshot_id == snapshot_id)
            {
                lineage.push(SnapshotInfo {
                    snapshot_id: snapshot.snapshot_id,
                    parent_snapshot_id: snapshot.parent_snapshot_id,
                    timestamp_ms: snapshot.timestamp_ms,
                    operation: snapshot.summary.operation.clone(),
                    summary: snapshot.summary.additional_properties.clone(),
                });
            }
        }

        Ok(lineage)
    }

    async fn cleanup_branches(&self, identifier: &TableIdentifier) -> Result<Vec<String>> {
        let mut state = self
            .state_store
            .get_table(identifier)
            .await?
            .filter(|s| !s.deleted)
            .ok_or_else(|| PenguinError::TableNotFound(identifier.fully_qualified_name()))?;

        let metadata = &mut state.metadata;

        let now = chrono::Utc::now().timestamp_millis();
        let mut deleted = Vec::new();

        let branches_to_delete: Vec<String> = metadata
            .refs
            .iter()
            .filter(|(name, ref_data)| {
                if *name == "main" {
                    return false; // Never delete main
                }
                if ref_data.ref_type != RefType::Branch {
                    return false; // Only cleanup branches, not tags
                }

                // Check max_ref_age_ms
                if let Some(max_age_ms) = ref_data.max_ref_age_ms {
                    if let Some(snapshot) = metadata
                        .snapshots
                        .iter()
                        .find(|s| s.snapshot_id == ref_data.snapshot_id)
                    {
                        let age_ms = now - snapshot.timestamp_ms;
                        if age_ms > max_age_ms {
                            return true;
                        }
                    }
                }

                false
            })
            .map(|(name, _)| name.clone())
            .collect();

        for branch_name in branches_to_delete {
            metadata.refs.remove(&branch_name);
            deleted.push(branch_name);
        }

        if !deleted.is_empty() {
            state.updated_at = chrono::Utc::now().timestamp_millis();
            self.state_store.put_table(identifier, state).await?;
        }

        Ok(deleted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::FastMemoryStateStore;

    fn create_test_catalog() -> StateBackedCatalog {
        let store = Arc::new(FastMemoryStateStore::new());
        StateBackedCatalog::new(store, "/warehouse".to_string())
    }

    #[tokio::test]
    async fn test_namespace_operations() {
        let catalog = create_test_catalog();
        let ns = Namespace::from_str("test");

        // Create namespace
        let result = catalog.create_namespace(&ns, HashMap::new()).await.unwrap();
        assert_eq!(result, ns);

        // Check exists
        assert!(catalog.namespace_exists(&ns).await.unwrap());

        // List namespaces
        let namespaces = catalog.list_namespaces(None).await.unwrap();
        assert_eq!(namespaces.len(), 1);

        // Drop namespace
        catalog.drop_namespace(&ns).await.unwrap();
        assert!(!catalog.namespace_exists(&ns).await.unwrap());
    }

    #[tokio::test]
    async fn test_table_operations() {
        let catalog = create_test_catalog();
        let ns = Namespace::from_str("test");
        let identifier = TableIdentifier {
            namespace: ns.clone(),
            name: "my_table".to_string(),
        };

        // Create table (auto-creates namespace)
        let schema = Schema {
            schema_id: 0,
            identifier_field_ids: None,
            fields: vec![],
        };
        let metadata = catalog
            .create_table(&identifier, schema, None, HashMap::new())
            .await
            .unwrap();

        assert!(metadata.refs.contains_key("main"));
        assert!(catalog.table_exists(&identifier).await.unwrap());

        // Load table
        let loaded = catalog.load_table(&identifier).await.unwrap();
        assert_eq!(loaded.table_uuid, metadata.table_uuid);

        // Drop table
        catalog.drop_table(&identifier).await.unwrap();
        assert!(!catalog.table_exists(&identifier).await.unwrap());
    }

    #[tokio::test]
    async fn test_branch_operations() {
        let catalog = create_test_catalog();
        let ns = Namespace::from_str("test");
        let identifier = TableIdentifier {
            namespace: ns,
            name: "my_table".to_string(),
        };

        // Create table
        let schema = Schema {
            schema_id: 0,
            identifier_field_ids: None,
            fields: vec![],
        };
        catalog
            .create_table(&identifier, schema, None, HashMap::new())
            .await
            .unwrap();

        // Create branch from main
        catalog
            .create_branch(
                &identifier,
                "feature",
                RefSource::Ref("main".to_string()),
                None,
                None,
            )
            .await
            .unwrap();

        // List refs
        let refs = catalog.list_refs(&identifier).await.unwrap();
        assert_eq!(refs.len(), 2);
        assert!(refs.iter().any(|(name, _)| name == "main"));
        assert!(refs.iter().any(|(name, _)| name == "feature"));

        // Delete branch
        catalog.delete_ref(&identifier, "feature").await.unwrap();
        let refs = catalog.list_refs(&identifier).await.unwrap();
        assert_eq!(refs.len(), 1);
    }
}

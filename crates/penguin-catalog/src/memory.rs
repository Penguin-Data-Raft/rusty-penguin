//! In-memory catalog implementation for testing and development
//!
//! This module provides `MemoryCatalog`, a fully in-memory implementation
//! of the Iceberg catalog. It implements all catalog traits:
//! - `NamespaceCatalog` - namespace CRUD
//! - `TableCatalog` - table CRUD
//! - `RefCatalog` - branch/tag operations
//! - `MergeCatalog` - merge/cherry-pick operations
//!
//! Since it implements all traits, it also satisfies the combined `Catalog`
//! trait.

use std::{
    collections::HashMap,
    sync::{Arc, RwLock},
};

use penguin_core::{
    schema::Schema,
    table::{PartitionSpec, RefType, Snapshot, SnapshotRef, SnapshotSummary, TableMetadata},
    types::{Namespace, Properties, TableIdentifier},
    PenguinError, Result,
};

use crate::{
    operations::{BranchOperations, MergeOperations},
    traits::{
        Conflict, MergeCatalog, MergeResult, MergeStrategy, NamespaceCatalog, RefCatalog,
        SnapshotInfo, TableCatalog,
    },
};

/// In-memory catalog implementation
#[derive(Debug, Clone)]
pub struct MemoryCatalog {
    namespaces: Arc<RwLock<HashMap<Namespace, Properties>>>,
    tables: Arc<RwLock<HashMap<TableIdentifier, TableMetadata>>>,
    warehouse_location: String,
}

impl Default for MemoryCatalog {
    fn default() -> Self {
        Self::new()
    }
}

impl MemoryCatalog {
    pub fn new() -> Self {
        Self {
            namespaces: Arc::new(RwLock::new(HashMap::new())),
            tables: Arc::new(RwLock::new(HashMap::new())),
            warehouse_location: "/warehouse".to_string(),
        }
    }

    pub fn with_warehouse(warehouse_location: String) -> Self {
        Self {
            namespaces: Arc::new(RwLock::new(HashMap::new())),
            tables: Arc::new(RwLock::new(HashMap::new())),
            warehouse_location,
        }
    }
}

// ============================================================================
// NamespaceCatalog Implementation
// ============================================================================

#[async_trait::async_trait]
impl NamespaceCatalog for MemoryCatalog {
    async fn list_namespaces(&self, parent: Option<&Namespace>) -> Result<Vec<Namespace>> {
        let namespaces = self.namespaces.read().unwrap();
        let mut result: Vec<Namespace> = namespaces
            .keys()
            .filter(|ns| match parent {
                Some(p) => ns.0.len() == p.0.len() + 1 && ns.0.starts_with(&p.0),
                None => ns.0.len() == 1,
            })
            .cloned()
            .collect();
        result.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(result)
    }

    async fn create_namespace(
        &self,
        namespace: &Namespace,
        properties: Properties,
    ) -> Result<Namespace> {
        let mut namespaces = self.namespaces.write().unwrap();
        if namespaces.contains_key(namespace) {
            return Err(PenguinError::Internal(format!(
                "Namespace already exists: {}",
                namespace.to_string()
            )));
        }
        namespaces.insert(namespace.clone(), properties);
        Ok(namespace.clone())
    }

    async fn get_namespace(&self, namespace: &Namespace) -> Result<Properties> {
        let namespaces = self.namespaces.read().unwrap();
        namespaces
            .get(namespace)
            .cloned()
            .ok_or_else(|| PenguinError::NamespaceNotFound(namespace.to_string()))
    }

    async fn namespace_exists(&self, namespace: &Namespace) -> Result<bool> {
        let namespaces = self.namespaces.read().unwrap();
        Ok(namespaces.contains_key(namespace))
    }

    async fn update_namespace(
        &self,
        namespace: &Namespace,
        updates: Properties,
    ) -> Result<Properties> {
        let mut namespaces = self.namespaces.write().unwrap();
        let props = namespaces
            .get_mut(namespace)
            .ok_or_else(|| PenguinError::NamespaceNotFound(namespace.to_string()))?;
        props.extend(updates);
        Ok(props.clone())
    }

    async fn drop_namespace(&self, namespace: &Namespace) -> Result<()> {
        let mut namespaces = self.namespaces.write().unwrap();
        namespaces
            .remove(namespace)
            .ok_or_else(|| PenguinError::NamespaceNotFound(namespace.to_string()))?;
        Ok(())
    }
}

// ============================================================================
// TableCatalog Implementation
// ============================================================================

#[async_trait::async_trait]
impl TableCatalog for MemoryCatalog {
    async fn list_tables(&self, namespace: &Namespace) -> Result<Vec<TableIdentifier>> {
        let tables = self.tables.read().unwrap();
        let mut result: Vec<TableIdentifier> = tables
            .keys()
            .filter(|id| &id.namespace == namespace)
            .cloned()
            .collect();
        result.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(result)
    }

    async fn create_table(
        &self,
        identifier: &TableIdentifier,
        schema: Schema,
        partition_spec: Option<PartitionSpec>,
        properties: Properties,
    ) -> Result<TableMetadata> {
        let mut tables = self.tables.write().unwrap();
        if tables.contains_key(identifier) {
            return Err(PenguinError::Internal(format!(
                "Table already exists: {}",
                identifier.fully_qualified_name()
            )));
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
                "/warehouse/{}/metadata/snap-{}-1.avro",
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
            partition_specs: partition_spec
                .map(|spec| vec![spec])
                .unwrap_or_else(|| vec![]),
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

        tables.insert(identifier.clone(), metadata.clone());
        Ok(metadata)
    }

    async fn load_table(&self, identifier: &TableIdentifier) -> Result<TableMetadata> {
        let tables = self.tables.read().unwrap();
        tables
            .get(identifier)
            .cloned()
            .ok_or_else(|| PenguinError::TableNotFound(identifier.fully_qualified_name()))
    }

    async fn table_exists(&self, identifier: &TableIdentifier) -> Result<bool> {
        let tables = self.tables.read().unwrap();
        Ok(tables.contains_key(identifier))
    }

    async fn drop_table(&self, identifier: &TableIdentifier) -> Result<()> {
        let mut tables = self.tables.write().unwrap();
        tables
            .remove(identifier)
            .ok_or_else(|| PenguinError::TableNotFound(identifier.fully_qualified_name()))?;
        Ok(())
    }

    async fn register_table(
        &self,
        identifier: &TableIdentifier,
        metadata: TableMetadata,
    ) -> Result<TableMetadata> {
        // Ensure the namespace exists
        {
            let mut namespaces = self.namespaces.write().unwrap();
            if !namespaces.contains_key(&identifier.namespace) {
                namespaces.insert(identifier.namespace.clone(), HashMap::new());
            }
        }

        // Register the table
        let mut tables = self.tables.write().unwrap();
        if tables.contains_key(identifier) {
            return Err(PenguinError::Internal(format!(
                "Table already registered: {}",
                identifier.fully_qualified_name()
            )));
        }
        tables.insert(identifier.clone(), metadata.clone());
        Ok(metadata)
    }

    async fn rename_table(
        &self,
        from: &TableIdentifier,
        to: &TableIdentifier,
    ) -> Result<TableMetadata> {
        let mut tables = self.tables.write().unwrap();
        let metadata = tables
            .remove(from)
            .ok_or_else(|| PenguinError::TableNotFound(from.fully_qualified_name()))?;
        tables.insert(to.clone(), metadata.clone());
        Ok(metadata)
    }

    async fn update_table(
        &self,
        identifier: &TableIdentifier,
        metadata: TableMetadata,
    ) -> Result<TableMetadata> {
        let mut tables = self.tables.write().unwrap();
        tables.insert(identifier.clone(), metadata.clone());
        Ok(metadata)
    }
}

// ============================================================================
// RefCatalog Implementation
// ============================================================================

use crate::traits::RefSource;

#[async_trait::async_trait]
impl RefCatalog for MemoryCatalog {
    async fn create_branch(
        &self,
        identifier: &TableIdentifier,
        branch_name: &str,
        source: RefSource,
        min_snapshots_to_keep: Option<i32>,
        max_snapshot_age_ms: Option<i64>,
    ) -> Result<()> {
        let mut tables = self.tables.write().unwrap();
        let metadata = tables
            .get_mut(identifier)
            .ok_or_else(|| PenguinError::TableNotFound(identifier.fully_qualified_name()))?;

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

        let snapshot_ref = penguin_core::table::SnapshotRef::branch_with_retention(
            snapshot_id,
            min_snapshots_to_keep,
            max_snapshot_age_ms,
        );
        metadata.refs.insert(branch_name.to_string(), snapshot_ref);
        Ok(())
    }

    async fn create_tag(
        &self,
        identifier: &TableIdentifier,
        tag_name: &str,
        source: RefSource,
    ) -> Result<()> {
        let mut tables = self.tables.write().unwrap();
        let metadata = tables
            .get_mut(identifier)
            .ok_or_else(|| PenguinError::TableNotFound(identifier.fully_qualified_name()))?;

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

        let snapshot_ref = penguin_core::table::SnapshotRef::tag(snapshot_id);
        metadata.refs.insert(tag_name.to_string(), snapshot_ref);
        Ok(())
    }

    async fn list_refs(
        &self,
        identifier: &TableIdentifier,
    ) -> Result<Vec<(String, penguin_core::table::SnapshotRef)>> {
        let tables = self.tables.read().unwrap();
        let metadata = tables
            .get(identifier)
            .ok_or_else(|| PenguinError::TableNotFound(identifier.fully_qualified_name()))?;

        let mut refs: Vec<_> = metadata
            .refs
            .iter()
            .map(|(name, ref_data)| (name.clone(), ref_data.clone()))
            .collect();
        refs.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(refs)
    }

    async fn get_ref(
        &self,
        identifier: &TableIdentifier,
        ref_name: &str,
    ) -> Result<penguin_core::table::SnapshotRef> {
        let tables = self.tables.read().unwrap();
        let metadata = tables
            .get(identifier)
            .ok_or_else(|| PenguinError::TableNotFound(identifier.fully_qualified_name()))?;

        metadata.refs.get(ref_name).cloned().ok_or_else(|| {
            PenguinError::Internal(format!(
                "Reference {} not found in table {}",
                ref_name,
                identifier.fully_qualified_name()
            ))
        })
    }

    async fn delete_ref(&self, identifier: &TableIdentifier, ref_name: &str) -> Result<()> {
        let mut tables = self.tables.write().unwrap();
        let metadata = tables
            .get_mut(identifier)
            .ok_or_else(|| PenguinError::TableNotFound(identifier.fully_qualified_name()))?;

        // Don't allow deleting the main branch
        if ref_name == "main" {
            return Err(PenguinError::Internal(
                "Cannot delete main branch".to_string(),
            ));
        }

        metadata.refs.remove(ref_name).ok_or_else(|| {
            PenguinError::Internal(format!(
                "Reference {} not found in table {}",
                ref_name,
                identifier.fully_qualified_name()
            ))
        })?;
        Ok(())
    }

    async fn fast_forward_branch(
        &self,
        identifier: &TableIdentifier,
        branch_name: &str,
        to_snapshot_id: i64,
    ) -> Result<()> {
        let mut tables = self.tables.write().unwrap();
        let metadata = tables
            .get_mut(identifier)
            .ok_or_else(|| PenguinError::TableNotFound(identifier.fully_qualified_name()))?;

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
        if branch_ref.ref_type != penguin_core::table::RefType::Branch {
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

        Ok(())
    }

    async fn load_table_at_ref(
        &self,
        identifier: &TableIdentifier,
        ref_name: &str,
    ) -> Result<TableMetadata> {
        let tables = self.tables.read().unwrap();
        let mut metadata = tables
            .get(identifier)
            .cloned()
            .ok_or_else(|| PenguinError::TableNotFound(identifier.fully_qualified_name()))?;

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
impl MergeCatalog for MemoryCatalog {
    async fn cherry_pick(
        &self,
        identifier: &TableIdentifier,
        from_snapshot_id: i64,
        to_branch: &str,
    ) -> Result<i64> {
        let mut tables = self.tables.write().unwrap();
        let metadata = tables
            .get_mut(identifier)
            .ok_or_else(|| PenguinError::TableNotFound(identifier.fully_qualified_name()))?;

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

        if target_ref.ref_type != penguin_core::table::RefType::Branch {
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

        Ok(new_snapshot_id)
    }

    async fn merge_branch(
        &self,
        identifier: &TableIdentifier,
        source_branch: &str,
        target_branch: &str,
        strategy: MergeStrategy,
    ) -> Result<MergeResult> {
        let mut tables = self.tables.write().unwrap();
        let metadata = tables
            .get_mut(identifier)
            .ok_or_else(|| PenguinError::TableNotFound(identifier.fully_qualified_name()))?;

        // Use the operations module for merge logic
        MergeOperations::merge(metadata, source_branch, target_branch, strategy, None)
            .map_err(|e| PenguinError::Internal(e.to_string()))
    }

    async fn detect_conflicts(
        &self,
        identifier: &TableIdentifier,
        branch_a: &str,
        branch_b: &str,
    ) -> Result<Vec<Conflict>> {
        let tables = self.tables.read().unwrap();
        let metadata = tables
            .get(identifier)
            .ok_or_else(|| PenguinError::TableNotFound(identifier.fully_qualified_name()))?;

        // Use the operations module for conflict detection
        MergeOperations::detect_conflicts(metadata, branch_a, branch_b)
            .map_err(|e| PenguinError::Internal(e.to_string()))
    }

    async fn get_branch_lineage(
        &self,
        identifier: &TableIdentifier,
        branch_name: &str,
    ) -> Result<Vec<SnapshotInfo>> {
        let tables = self.tables.read().unwrap();
        let metadata = tables
            .get(identifier)
            .ok_or_else(|| PenguinError::TableNotFound(identifier.fully_qualified_name()))?;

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
        let mut tables = self.tables.write().unwrap();
        let metadata = tables
            .get_mut(identifier)
            .ok_or_else(|| PenguinError::TableNotFound(identifier.fully_qualified_name()))?;

        let now = chrono::Utc::now().timestamp_millis();
        let mut deleted = Vec::new();

        let branches_to_delete: Vec<String> = metadata
            .refs
            .iter()
            .filter(|(name, ref_data)| {
                if *name == "main" {
                    return false; // Never delete main
                }
                if ref_data.ref_type != penguin_core::table::RefType::Branch {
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

        Ok(deleted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_namespace_operations() {
        let catalog = MemoryCatalog::new();
        let ns = Namespace::from_str("test");

        // Create namespace
        let result = catalog.create_namespace(&ns, HashMap::new()).await.unwrap();
        assert_eq!(result, ns);

        // Check exists
        assert!(catalog.namespace_exists(&ns).await.unwrap());

        // List namespaces
        let namespaces = catalog.list_namespaces(None).await.unwrap();
        assert_eq!(namespaces.len(), 1);
    }
}

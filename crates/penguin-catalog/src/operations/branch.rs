//! Branch Operations
//!
//! Business logic for branch and ref operations.
//! This is independent of the storage backend.

use crate::error::CatalogError;
use penguin_core::table::{RefType, SnapshotRef, TableMetadata};
use std::collections::{HashMap, HashSet};

/// Branch operations helper
pub struct BranchOperations;

impl BranchOperations {
    /// Create a new branch from a source ref
    pub fn create_branch(
        metadata: &mut TableMetadata,
        branch_name: &str,
        source_ref: Option<&str>,
    ) -> Result<(), CatalogError> {
        // Check if branch already exists
        if metadata.refs.contains_key(branch_name) {
            return Err(CatalogError::AlreadyExists(format!(
                "Branch '{}' already exists",
                branch_name
            )));
        }

        // Get the source snapshot
        let snapshot_id = match source_ref {
            Some(ref_name) => {
                let source = metadata.refs.get(ref_name).ok_or_else(|| {
                    CatalogError::RefNotFound(ref_name.to_string())
                })?;
                source.snapshot_id
            }
            None => {
                // Default to main branch or current snapshot
                metadata
                    .refs
                    .get("main")
                    .map(|r| r.snapshot_id)
                    .or(metadata.current_snapshot_id)
                    .unwrap_or(0)
            }
        };

        // Create the new branch
        metadata.refs.insert(
            branch_name.to_string(),
            SnapshotRef::branch(snapshot_id),
        );

        Ok(())
    }

    /// Create a tag at a specific ref
    pub fn create_tag(
        metadata: &mut TableMetadata,
        tag_name: &str,
        source_ref: &str,
    ) -> Result<(), CatalogError> {
        // Check if tag already exists
        if metadata.refs.contains_key(tag_name) {
            return Err(CatalogError::AlreadyExists(format!(
                "Tag '{}' already exists",
                tag_name
            )));
        }

        // Get the source snapshot
        let source = metadata.refs.get(source_ref).ok_or_else(|| {
            CatalogError::RefNotFound(source_ref.to_string())
        })?;

        // Create the tag
        metadata.refs.insert(
            tag_name.to_string(),
            SnapshotRef::tag(source.snapshot_id),
        );

        Ok(())
    }

    /// Drop a branch
    pub fn drop_branch(
        metadata: &mut TableMetadata,
        branch_name: &str,
    ) -> Result<(), CatalogError> {
        // Cannot drop main branch
        if branch_name == "main" {
            return Err(CatalogError::InvalidInput(
                "Cannot drop the main branch".to_string()
            ));
        }

        let existing = metadata.refs.get(branch_name).ok_or_else(|| {
            CatalogError::RefNotFound(branch_name.to_string())
        })?;

        if existing.ref_type != RefType::Branch {
            return Err(CatalogError::InvalidInput(format!(
                "'{}' is not a branch",
                branch_name
            )));
        }

        metadata.refs.remove(branch_name);
        Ok(())
    }

    /// Drop a tag
    pub fn drop_tag(
        metadata: &mut TableMetadata,
        tag_name: &str,
    ) -> Result<(), CatalogError> {
        let existing = metadata.refs.get(tag_name).ok_or_else(|| {
            CatalogError::RefNotFound(tag_name.to_string())
        })?;

        if existing.ref_type != RefType::Tag {
            return Err(CatalogError::InvalidInput(format!(
                "'{}' is not a tag",
                tag_name
            )));
        }

        metadata.refs.remove(tag_name);
        Ok(())
    }

    /// Get the lineage (history) of a branch
    ///
    /// Returns the list of snapshot IDs from newest to oldest
    pub fn get_lineage(
        metadata: &TableMetadata,
        ref_name: &str,
    ) -> Result<Vec<i64>, CatalogError> {
        let snapshot_ref = metadata.refs.get(ref_name).ok_or_else(|| {
            CatalogError::RefNotFound(ref_name.to_string())
        })?;

        let mut lineage = Vec::new();
        let mut current_id = Some(snapshot_ref.snapshot_id);

        // Build a parent map for efficient traversal
        let parent_map: HashMap<i64, Option<i64>> = metadata
            .snapshots
            .iter()
            .map(|s| (s.snapshot_id, s.parent_snapshot_id))
            .collect();

        // Walk the lineage
        while let Some(id) = current_id {
            lineage.push(id);
            current_id = parent_map.get(&id).copied().flatten();
        }

        Ok(lineage)
    }

    /// Find the common ancestor of two branches
    pub fn find_common_ancestor(
        metadata: &TableMetadata,
        branch_a: &str,
        branch_b: &str,
    ) -> Result<Option<i64>, CatalogError> {
        let lineage_a: HashSet<i64> = Self::get_lineage(metadata, branch_a)?
            .into_iter()
            .collect();

        let lineage_b = Self::get_lineage(metadata, branch_b)?;

        // Find the first snapshot in B's lineage that's also in A's
        for snapshot_id in lineage_b {
            if lineage_a.contains(&snapshot_id) {
                return Ok(Some(snapshot_id));
            }
        }

        Ok(None)
    }

    /// Get all snapshot IDs that are reachable from any ref
    pub fn get_reachable_snapshots(metadata: &TableMetadata) -> HashSet<i64> {
        let mut reachable = HashSet::new();

        // Build parent map
        let parent_map: HashMap<i64, Option<i64>> = metadata
            .snapshots
            .iter()
            .map(|s| (s.snapshot_id, s.parent_snapshot_id))
            .collect();

        // Walk from each ref
        for snapshot_ref in metadata.refs.values() {
            let mut current = Some(snapshot_ref.snapshot_id);
            while let Some(id) = current {
                if !reachable.insert(id) {
                    break; // Already visited
                }
                current = parent_map.get(&id).copied().flatten();
            }
        }

        reachable
    }

    /// Get orphaned snapshots (not reachable from any ref)
    pub fn get_orphaned_snapshots(metadata: &TableMetadata) -> Vec<i64> {
        let reachable = Self::get_reachable_snapshots(metadata);

        metadata
            .snapshots
            .iter()
            .map(|s| s.snapshot_id)
            .filter(|id| !reachable.contains(id))
            .collect()
    }

    /// Get snapshots in a branch that diverged from another
    ///
    /// Returns snapshots that are in source_branch but not in target_branch
    pub fn get_divergent_snapshots(
        metadata: &TableMetadata,
        source_branch: &str,
        target_branch: &str,
    ) -> Result<Vec<i64>, CatalogError> {
        let target_lineage: HashSet<i64> = Self::get_lineage(metadata, target_branch)?
            .into_iter()
            .collect();

        let source_lineage = Self::get_lineage(metadata, source_branch)?;

        Ok(source_lineage
            .into_iter()
            .take_while(|id| !target_lineage.contains(id))
            .collect())
    }

    /// Cleanup orphaned branches (branches with no valid snapshot)
    pub fn cleanup_orphan_refs(metadata: &mut TableMetadata) -> Vec<String> {
        let valid_snapshots: HashSet<i64> = metadata
            .snapshots
            .iter()
            .map(|s| s.snapshot_id)
            .collect();

        let orphaned: Vec<String> = metadata
            .refs
            .iter()
            .filter(|(name, r)| {
                // Don't remove main even if it has no snapshot
                *name != "main" && !valid_snapshots.contains(&r.snapshot_id)
            })
            .map(|(name, _)| name.clone())
            .collect();

        for name in &orphaned {
            metadata.refs.remove(name);
        }

        orphaned
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use penguin_core::table::{Snapshot, SnapshotSummary};
    use std::collections::HashMap;
    use uuid::Uuid;

    fn create_test_metadata() -> TableMetadata {
        let mut refs = HashMap::new();
        refs.insert("main".to_string(), SnapshotRef::branch(2));

        TableMetadata {
            format_version: 2,
            table_uuid: Uuid::new_v4(),
            location: "test-location".to_string(),
            last_sequence_number: 2,
            last_updated_ms: 0,
            last_column_id: 1,
            schemas: vec![],
            current_schema_id: 0,
            partition_specs: vec![],
            default_spec_id: 0,
            last_partition_id: 0,
            sort_orders: vec![],
            default_sort_order_id: 0,
            snapshots: vec![
                Snapshot {
                    snapshot_id: 1,
                    parent_snapshot_id: None,
                    sequence_number: 1,
                    timestamp_ms: 0,
                    summary: SnapshotSummary {
                        operation: "append".to_string(),
                        additional_properties: HashMap::new(),
                    },
                    manifest_list: "manifest-1".to_string(),
                    schema_id: Some(0),
                },
                Snapshot {
                    snapshot_id: 2,
                    parent_snapshot_id: Some(1),
                    sequence_number: 2,
                    timestamp_ms: 100,
                    summary: SnapshotSummary {
                        operation: "append".to_string(),
                        additional_properties: HashMap::new(),
                    },
                    manifest_list: "manifest-2".to_string(),
                    schema_id: Some(0),
                },
            ],
            refs,
            properties: HashMap::new(),
            current_snapshot_id: Some(2),
            metadata_log: vec![],
            snapshot_log: vec![],
        }
    }

    #[test]
    fn test_create_branch() {
        let mut metadata = create_test_metadata();
        BranchOperations::create_branch(&mut metadata, "feature", Some("main")).unwrap();

        assert!(metadata.refs.contains_key("feature"));
        assert_eq!(metadata.refs.get("feature").unwrap().snapshot_id, 2);
    }

    #[test]
    fn test_get_lineage() {
        let metadata = create_test_metadata();
        let lineage = BranchOperations::get_lineage(&metadata, "main").unwrap();

        assert_eq!(lineage, vec![2, 1]);
    }

    #[test]
    fn test_cannot_drop_main() {
        let mut metadata = create_test_metadata();
        let result = BranchOperations::drop_branch(&mut metadata, "main");
        assert!(result.is_err());
    }
}

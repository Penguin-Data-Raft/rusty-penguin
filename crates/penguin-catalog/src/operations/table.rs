//! Table Operations
//!
//! Business logic for table operations.
//! This is independent of the storage backend.

use penguin_core::table::{RefType, TableMetadata};

use crate::error::CatalogError;

/// Validates a table identifier
pub fn validate_table_identifier(namespace: &str, name: &str) -> Result<(), CatalogError> {
    if namespace.is_empty() {
        return Err(CatalogError::InvalidInput(
            "Table namespace cannot be empty".to_string(),
        ));
    }

    if name.is_empty() {
        return Err(CatalogError::InvalidInput(
            "Table name cannot be empty".to_string(),
        ));
    }

    // Check for invalid characters in table name
    if name.contains('.') || name.contains('/') || name.contains('\\') {
        return Err(CatalogError::InvalidInput(
            "Table name contains invalid characters".to_string(),
        ));
    }

    Ok(())
}

/// Table operations helper
pub struct TableOperations;

impl TableOperations {
    /// Create the next snapshot ID
    pub fn next_snapshot_id(metadata: &TableMetadata) -> i64 {
        let current_max = metadata
            .snapshots
            .iter()
            .map(|s| s.snapshot_id)
            .max()
            .unwrap_or(0);

        current_max + 1
    }

    /// Get the current snapshot for a branch
    pub fn get_branch_snapshot(metadata: &TableMetadata, branch: &str) -> Option<i64> {
        metadata.refs.get(branch).map(|r| r.snapshot_id)
    }

    /// Check if the table has any data
    pub fn is_empty(metadata: &TableMetadata) -> bool {
        metadata.snapshots.is_empty()
    }

    /// Get total number of snapshots
    pub fn snapshot_count(metadata: &TableMetadata) -> usize {
        metadata.snapshots.len()
    }

    /// Get the list of all branch names
    pub fn list_branches(metadata: &TableMetadata) -> Vec<String> {
        metadata
            .refs
            .iter()
            .filter(|(_, r)| r.ref_type == RefType::Branch)
            .map(|(name, _)| name.clone())
            .collect()
    }

    /// Get the list of all tag names
    pub fn list_tags(metadata: &TableMetadata) -> Vec<String> {
        metadata
            .refs
            .iter()
            .filter(|(_, r)| r.ref_type == RefType::Tag)
            .map(|(name, _)| name.clone())
            .collect()
    }

    /// Check if a branch exists
    pub fn branch_exists(metadata: &TableMetadata, branch: &str) -> bool {
        metadata
            .refs
            .get(branch)
            .map(|r| r.ref_type == RefType::Branch)
            .unwrap_or(false)
    }

    /// Check if a tag exists
    pub fn tag_exists(metadata: &TableMetadata, tag: &str) -> bool {
        metadata
            .refs
            .get(tag)
            .map(|r| r.ref_type == RefType::Tag)
            .unwrap_or(false)
    }

    /// Validate table properties
    pub fn validate_properties(
        properties: &std::collections::HashMap<String, String>,
    ) -> Result<(), CatalogError> {
        // Check for required properties or invalid values
        for (key, _value) in properties {
            if key.is_empty() {
                return Err(CatalogError::InvalidInput(
                    "Property key cannot be empty".to_string(),
                ));
            }
        }
        Ok(())
    }

    /// Get table location from properties or generate default
    pub fn resolve_location(
        namespace: &str,
        table_name: &str,
        warehouse: &str,
        properties: &std::collections::HashMap<String, String>,
    ) -> String {
        properties
            .get("location")
            .cloned()
            .unwrap_or_else(|| format!("{}/{}/{}", warehouse, namespace, table_name))
    }
}

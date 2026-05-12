//! Namespace Operations
//!
//! Business logic for namespace operations.
//! This is independent of the storage backend.

use std::collections::HashMap;

use crate::error::CatalogError;

/// Validates a namespace name
pub fn validate_namespace_name(namespace: &str) -> Result<(), CatalogError> {
    if namespace.is_empty() {
        return Err(CatalogError::InvalidInput(
            "Namespace name cannot be empty".to_string(),
        ));
    }

    // Check for invalid characters
    if namespace.contains('\0') {
        return Err(CatalogError::InvalidInput(
            "Namespace name contains invalid characters".to_string(),
        ));
    }

    // Namespace parts validation (e.g., "a.b.c")
    for part in namespace.split('.') {
        if part.is_empty() {
            return Err(CatalogError::InvalidInput(
                "Namespace contains empty parts".to_string(),
            ));
        }
        if part.starts_with('_') || part.starts_with('-') {
            return Err(CatalogError::InvalidInput(
                "Namespace parts cannot start with underscore or hyphen".to_string(),
            ));
        }
    }

    Ok(())
}

/// Validates namespace properties
pub fn validate_namespace_properties(
    properties: &HashMap<String, String>,
) -> Result<(), CatalogError> {
    for (key, _value) in properties {
        if key.is_empty() {
            return Err(CatalogError::InvalidInput(
                "Property key cannot be empty".to_string(),
            ));
        }
    }
    Ok(())
}

/// Merges namespace properties, with updates overwriting existing values
pub fn merge_namespace_properties(
    existing: &HashMap<String, String>,
    updates: HashMap<String, String>,
    removals: &[String],
) -> HashMap<String, String> {
    let mut result = existing.clone();

    // Apply removals first
    for key in removals {
        result.remove(key);
    }

    // Apply updates
    for (key, value) in updates {
        result.insert(key, value);
    }

    result
}

/// Namespace operations helper
pub struct NamespaceOperations;

impl NamespaceOperations {
    /// Check if a namespace is a parent of another
    pub fn is_parent_of(parent: &str, child: &str) -> bool {
        if parent.is_empty() {
            return true; // Root is parent of all
        }
        child.starts_with(parent) && child[parent.len()..].starts_with('.')
    }

    /// Get the parent namespace
    pub fn get_parent(namespace: &str) -> Option<String> {
        namespace
            .rsplit_once('.')
            .map(|(parent, _)| parent.to_string())
    }

    /// Get all parent namespaces (from root to immediate parent)
    pub fn get_ancestors(namespace: &str) -> Vec<String> {
        let parts: Vec<&str> = namespace.split('.').collect();
        let mut ancestors = Vec::new();

        for i in 1..parts.len() {
            ancestors.push(parts[..i].join("."));
        }

        ancestors
    }

    /// Normalize a namespace path
    pub fn normalize(namespace: &str) -> String {
        namespace
            .split('.')
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(".")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_namespace_name() {
        assert!(validate_namespace_name("valid").is_ok());
        assert!(validate_namespace_name("db.schema").is_ok());
        assert!(validate_namespace_name("").is_err());
    }

    #[test]
    fn test_is_parent_of() {
        assert!(NamespaceOperations::is_parent_of("db", "db.schema"));
        assert!(NamespaceOperations::is_parent_of(
            "db.schema",
            "db.schema.table"
        ));
        assert!(!NamespaceOperations::is_parent_of("db", "other"));
        assert!(!NamespaceOperations::is_parent_of("db", "db"));
    }

    #[test]
    fn test_get_ancestors() {
        let ancestors = NamespaceOperations::get_ancestors("a.b.c.d");
        assert_eq!(ancestors, vec!["a", "a.b", "a.b.c"]);
    }
}

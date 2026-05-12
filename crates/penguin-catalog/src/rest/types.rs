//! REST API Types
//!
//! This module contains the data types used for REST API requests
//! and responses, following the Iceberg REST Catalog specification.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

// =============================================================================
// Namespace Types
// =============================================================================

/// Response from listing namespaces
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListNamespacesResponse {
    /// List of namespace identifiers (each is a list of namespace parts)
    pub namespaces: Vec<Vec<String>>,

    /// Pagination token for next page
    #[serde(rename = "next-page-token")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_page_token: Option<String>,
}

/// Response containing namespace details
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NamespaceResponse {
    /// Namespace identifier parts
    pub namespace: Vec<String>,

    /// Namespace properties
    #[serde(default)]
    pub properties: HashMap<String, String>,
}

/// Request to create a namespace
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateNamespaceRequest {
    /// Namespace identifier parts
    pub namespace: Vec<String>,

    /// Optional namespace properties
    #[serde(default)]
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    pub properties: HashMap<String, String>,
}

/// Request to update namespace properties
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateNamespacePropertiesRequest {
    /// Properties to add or update
    #[serde(default)]
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    pub updates: HashMap<String, String>,

    /// Property keys to remove
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub removals: Vec<String>,
}

/// Response from updating namespace properties
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateNamespacePropertiesResponse {
    /// Updated property keys
    pub updated: Vec<String>,

    /// Removed property keys
    pub removed: Vec<String>,

    /// Properties that were missing (tried to remove but didn't exist)
    #[serde(default)]
    pub missing: Vec<String>,
}

// =============================================================================
// Table Types
// =============================================================================

/// Table identifier with namespace and name
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub struct TableIdentifier {
    /// Namespace parts
    pub namespace: Vec<String>,

    /// Table name
    pub name: String,
}

impl TableIdentifier {
    /// Create a new table identifier
    pub fn new(namespace: Vec<String>, name: impl Into<String>) -> Self {
        Self {
            namespace,
            name: name.into(),
        }
    }

    /// Create from a dot-separated string like "db.schema.table"
    pub fn parse(s: &str) -> Option<Self> {
        let parts: Vec<&str> = s.split('.').collect();
        if parts.len() < 2 {
            return None;
        }

        let (namespace_parts, name) = parts.split_at(parts.len() - 1);
        Some(Self {
            namespace: namespace_parts.iter().map(|s| s.to_string()).collect(),
            name: name[0].to_string(),
        })
    }

    /// Get the full name as a dot-separated string
    pub fn full_name(&self) -> String {
        let mut parts = self.namespace.clone();
        parts.push(self.name.clone());
        parts.join(".")
    }
}

impl std::fmt::Display for TableIdentifier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.full_name())
    }
}

/// Response from listing tables
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListTablesResponse {
    /// List of table identifiers
    pub identifiers: Vec<TableIdentifier>,

    /// Pagination token for next page
    #[serde(rename = "next-page-token")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_page_token: Option<String>,
}

/// Response from loading a table
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoadTableResponse {
    /// Metadata location
    #[serde(rename = "metadata-location")]
    pub metadata_location: String,

    /// Table metadata
    pub metadata: TableMetadata,

    /// Optional configuration
    #[serde(default)]
    pub config: HashMap<String, String>,
}

/// Table metadata (simplified)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableMetadata {
    /// Format version (1 or 2)
    #[serde(rename = "format-version")]
    pub format_version: i32,

    /// Table UUID
    #[serde(rename = "table-uuid")]
    pub table_uuid: String,

    /// Table location
    pub location: String,

    /// Last updated timestamp (milliseconds since epoch)
    #[serde(rename = "last-updated-ms")]
    pub last_updated_ms: i64,

    /// Last column ID
    #[serde(rename = "last-column-id")]
    pub last_column_id: i32,

    /// Current schema ID
    #[serde(rename = "current-schema-id")]
    pub current_schema_id: i32,

    /// Schemas
    pub schemas: Vec<Schema>,

    /// Current snapshot ID
    #[serde(rename = "current-snapshot-id")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_snapshot_id: Option<i64>,

    /// Snapshots
    #[serde(default)]
    pub snapshots: Vec<Snapshot>,

    /// Properties
    #[serde(default)]
    pub properties: HashMap<String, String>,
}

/// Schema definition (simplified)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Schema {
    /// Schema ID
    #[serde(rename = "schema-id")]
    pub schema_id: i32,

    /// Fields
    pub fields: Vec<Field>,
}

/// Field definition
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Field {
    /// Field ID
    pub id: i32,

    /// Field name
    pub name: String,

    /// Field type (as string, e.g., "string", "long", "timestamp")
    #[serde(rename = "type")]
    pub field_type: serde_json::Value,

    /// Whether the field is required
    pub required: bool,

    /// Optional documentation
    #[serde(skip_serializing_if = "Option::is_none")]
    pub doc: Option<String>,
}

/// Snapshot definition
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    /// Snapshot ID
    #[serde(rename = "snapshot-id")]
    pub snapshot_id: i64,

    /// Parent snapshot ID
    #[serde(rename = "parent-snapshot-id")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_snapshot_id: Option<i64>,

    /// Timestamp in milliseconds
    #[serde(rename = "timestamp-ms")]
    pub timestamp_ms: i64,

    /// Manifest list location
    #[serde(rename = "manifest-list")]
    pub manifest_list: String,

    /// Summary of changes
    #[serde(default)]
    pub summary: HashMap<String, String>,
}

// =============================================================================
// Request/Response Types
// =============================================================================

/// Request to create a table
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateTableRequest {
    /// Table name
    pub name: String,

    /// Table schema
    pub schema: Schema,

    /// Optional partition spec
    #[serde(rename = "partition-spec")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub partition_spec: Option<PartitionSpec>,

    /// Optional write order
    #[serde(rename = "write-order")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub write_order: Option<SortOrder>,

    /// Optional location override
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,

    /// Table properties
    #[serde(default)]
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    pub properties: HashMap<String, String>,
}

/// Partition specification
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartitionSpec {
    /// Spec ID
    #[serde(rename = "spec-id")]
    pub spec_id: i32,

    /// Partition fields
    pub fields: Vec<PartitionField>,
}

/// Partition field
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartitionField {
    /// Source field ID
    #[serde(rename = "source-id")]
    pub source_id: i32,

    /// Field ID
    #[serde(rename = "field-id")]
    pub field_id: i32,

    /// Field name
    pub name: String,

    /// Transform (identity, bucket, truncate, year, month, day, hour)
    pub transform: String,
}

/// Sort order
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SortOrder {
    /// Order ID
    #[serde(rename = "order-id")]
    pub order_id: i32,

    /// Sort fields
    pub fields: Vec<SortField>,
}

/// Sort field
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SortField {
    /// Source field ID
    #[serde(rename = "source-id")]
    pub source_id: i32,

    /// Transform
    pub transform: String,

    /// Sort direction (asc or desc)
    pub direction: String,

    /// Null order (nulls-first or nulls-last)
    #[serde(rename = "null-order")]
    pub null_order: String,
}

/// Request to rename a table
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenameTableRequest {
    /// Source table identifier
    pub source: TableIdentifier,

    /// Destination table identifier
    pub destination: TableIdentifier,
}

// =============================================================================
// Catalog Configuration
// =============================================================================

/// Response from GET /v1/config
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogConfig {
    /// Override properties
    #[serde(default)]
    pub overrides: HashMap<String, String>,

    /// Default properties
    #[serde(default)]
    pub defaults: HashMap<String, String>,
}

// =============================================================================
// Error Types
// =============================================================================

/// Error response from the catalog server
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorResponse {
    /// Error type
    #[serde(rename = "type")]
    pub error_type: String,

    /// Error code
    pub code: i32,

    /// Error message
    pub message: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_table_identifier_parse() {
        let id = TableIdentifier::parse("db.table").unwrap();
        assert_eq!(id.namespace, vec!["db"]);
        assert_eq!(id.name, "table");

        let id = TableIdentifier::parse("catalog.db.table").unwrap();
        assert_eq!(id.namespace, vec!["catalog", "db"]);
        assert_eq!(id.name, "table");

        assert!(TableIdentifier::parse("just_table").is_none());
    }

    #[test]
    fn test_table_identifier_full_name() {
        let id = TableIdentifier::new(vec!["db".to_string()], "table");
        assert_eq!(id.full_name(), "db.table");
        assert_eq!(id.to_string(), "db.table");
    }

    #[test]
    fn test_list_namespaces_response_deserialize() {
        let json = r#"{"namespaces": [["db"], ["catalog", "schema"]]}"#;
        let response: ListNamespacesResponse = serde_json::from_str(json).unwrap();
        assert_eq!(response.namespaces.len(), 2);
        assert_eq!(response.namespaces[0], vec!["db"]);
        assert_eq!(response.namespaces[1], vec!["catalog", "schema"]);
    }
}

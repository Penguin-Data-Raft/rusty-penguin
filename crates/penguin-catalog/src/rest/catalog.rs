//! REST Catalog implementation
//!
//! This module provides the RestCatalog struct which implements
//! the Catalog trait for remote REST catalog servers.

use std::collections::HashMap;

use super::{
    client::RestHttpClient,
    config::RestCatalogConfig,
    error::{NotFoundError, RestError, RestResult},
    types::{
        ListNamespacesResponse, ListTablesResponse, LoadTableResponse, NamespaceResponse,
        TableIdentifier,
    },
};

/// REST Catalog implementation
///
/// Provides access to a remote Iceberg catalog via the REST API.
/// Implements the standard Iceberg Catalog operations.
///
/// # Example
///
/// ```rust,ignore
/// use penguin_catalog::rest::{RestCatalogFactory, RestCatalogConfig};
///
/// let config = RestCatalogConfig::builder()
///     .uri("http://localhost:8181")
///     .build()?;
///
/// let catalog = RestCatalogFactory::new().create(config).await?;
///
/// // List namespaces
/// let namespaces = catalog.list_namespaces(None).await?;
///
/// // Get a table
/// let table = catalog.load_table("db.my_table").await?;
/// ```
#[derive(Debug)]
pub struct RestCatalog {
    /// Configuration
    config: RestCatalogConfig,

    /// HTTP client for making requests
    client: RestHttpClient,

    /// Cached catalog properties from server
    server_properties: HashMap<String, String>,
}

impl RestCatalog {
    /// Create a new REST catalog
    pub(crate) fn new(config: RestCatalogConfig, client: RestHttpClient) -> Self {
        Self {
            config,
            client,
            server_properties: HashMap::new(),
        }
    }

    /// Get the catalog URI
    pub fn uri(&self) -> &str {
        &self.config.uri
    }

    /// Get the warehouse, if configured
    pub fn warehouse(&self) -> Option<&str> {
        self.config.warehouse.as_deref()
    }

    /// Get a server property
    pub fn get_property(&self, key: &str) -> Option<&String> {
        self.server_properties.get(key)
    }

    /// Initialize the catalog by fetching configuration from the server
    pub async fn initialize(&mut self) -> RestResult<()> {
        // GET /v1/config
        // TODO: Implement actual config fetching
        tracing::debug!("Initializing REST catalog from {}", self.config.uri);
        Ok(())
    }

    // =========================================================================
    // Namespace Operations
    // =========================================================================

    /// List all namespaces
    ///
    /// # Arguments
    /// * `parent` - Optional parent namespace to list children of
    pub async fn list_namespaces(&self, parent: Option<&str>) -> RestResult<Vec<Vec<String>>> {
        let path = match parent {
            Some(ns) => format!("/v1/namespaces?parent={}", ns),
            None => "/v1/namespaces".to_string(),
        };

        let response: ListNamespacesResponse = self.client.get(&path).await?;
        Ok(response.namespaces)
    }

    /// Create a new namespace
    ///
    /// # Arguments
    /// * `namespace` - Namespace identifier (can be nested, e.g., ["db",
    ///   "schema"])
    /// * `properties` - Optional properties to set on the namespace
    pub async fn create_namespace(
        &self,
        namespace: Vec<String>,
        properties: Option<HashMap<String, String>>,
    ) -> RestResult<NamespaceResponse> {
        let request = serde_json::json!({
            "namespace": namespace,
            "properties": properties.unwrap_or_default()
        });

        self.client.post("/v1/namespaces", request).await
    }

    /// Load a namespace
    pub async fn load_namespace(&self, namespace: &str) -> RestResult<NamespaceResponse> {
        let path = format!("/v1/namespaces/{}", encode_namespace(namespace));
        self.client.get(&path).await
    }

    /// Drop a namespace
    pub async fn drop_namespace(&self, namespace: &str) -> RestResult<()> {
        let path = format!("/v1/namespaces/{}", encode_namespace(namespace));
        self.client.delete(&path).await
    }

    /// Update namespace properties
    pub async fn update_namespace_properties(
        &self,
        namespace: &str,
        updates: HashMap<String, String>,
        removals: Vec<String>,
    ) -> RestResult<()> {
        let path = format!("/v1/namespaces/{}/properties", encode_namespace(namespace));
        let request = serde_json::json!({
            "updates": updates,
            "removals": removals
        });
        self.client.post(&path, request).await
    }

    // =========================================================================
    // Table Operations
    // =========================================================================

    /// List tables in a namespace
    pub async fn list_tables(&self, namespace: &str) -> RestResult<Vec<TableIdentifier>> {
        let path = format!("/v1/namespaces/{}/tables", encode_namespace(namespace));
        let response: ListTablesResponse = self.client.get(&path).await?;
        Ok(response.identifiers)
    }

    /// Load a table
    pub async fn load_table(&self, name: &str) -> RestResult<LoadTableResponse> {
        let (namespace, table) = parse_table_name(name)?;
        let path = format!(
            "/v1/namespaces/{}/tables/{}",
            encode_namespace(&namespace),
            table
        );
        self.client.get(&path).await
    }

    /// Create a new table
    pub async fn create_table(
        &self,
        namespace: &str,
        name: &str,
        schema: serde_json::Value,
        properties: Option<HashMap<String, String>>,
    ) -> RestResult<LoadTableResponse> {
        let path = format!("/v1/namespaces/{}/tables", encode_namespace(namespace));
        let request = serde_json::json!({
            "name": name,
            "schema": schema,
            "properties": properties.unwrap_or_default()
        });
        self.client.post(&path, request).await
    }

    /// Drop a table
    pub async fn drop_table(&self, name: &str, purge: bool) -> RestResult<()> {
        let (namespace, table) = parse_table_name(name)?;
        let path = format!(
            "/v1/namespaces/{}/tables/{}{}",
            encode_namespace(&namespace),
            table,
            if purge { "?purgeRequested=true" } else { "" }
        );
        self.client.delete(&path).await
    }

    /// Check if a table exists
    pub async fn table_exists(&self, name: &str) -> RestResult<bool> {
        match self.load_table(name).await {
            Ok(_) => Ok(true),
            Err(RestError::NotFound(_)) => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// Rename a table
    pub async fn rename_table(&self, from: &str, to: &str) -> RestResult<()> {
        let (from_ns, from_table) = parse_table_name(from)?;
        let (to_ns, to_table) = parse_table_name(to)?;

        let request = serde_json::json!({
            "source": {
                "namespace": from_ns.split('.').collect::<Vec<_>>(),
                "name": from_table
            },
            "destination": {
                "namespace": to_ns.split('.').collect::<Vec<_>>(),
                "name": to_table
            }
        });

        self.client.post("/v1/tables/rename", request).await
    }

    // =========================================================================
    // Transaction Support
    // =========================================================================

    /// Commit table changes
    pub async fn commit_table(
        &self,
        name: &str,
        updates: serde_json::Value,
        requirements: serde_json::Value,
    ) -> RestResult<LoadTableResponse> {
        let (namespace, table) = parse_table_name(name)?;
        let path = format!(
            "/v1/namespaces/{}/tables/{}",
            encode_namespace(&namespace),
            table
        );

        let request = serde_json::json!({
            "updates": updates,
            "requirements": requirements
        });

        self.client.post(&path, request).await
    }
}

// =============================================================================
// Helper Functions
// =============================================================================

/// Encode a namespace for use in URLs
fn encode_namespace(namespace: &str) -> String {
    // Replace dots with %1F (unit separator) as per Iceberg REST spec
    namespace.replace('.', "%1F")
}

/// Parse a table name into namespace and table parts
fn parse_table_name(name: &str) -> RestResult<(String, String)> {
    match name.rsplit_once('.') {
        Some((namespace, table)) => Ok((namespace.to_string(), table.to_string())),
        None => Err(RestError::NotFound(NotFoundError::new(
            "Table",
            format!(
                "Invalid table identifier '{}': expected 'namespace.table'",
                name
            ),
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_encode_namespace() {
        assert_eq!(encode_namespace("db"), "db");
        assert_eq!(encode_namespace("db.schema"), "db%1Fschema");
        assert_eq!(encode_namespace("a.b.c"), "a%1Fb%1Fc");
    }

    #[test]
    fn test_parse_table_name() {
        let (ns, table) = parse_table_name("db.my_table").unwrap();
        assert_eq!(ns, "db");
        assert_eq!(table, "my_table");

        let (ns, table) = parse_table_name("a.b.c").unwrap();
        assert_eq!(ns, "a.b");
        assert_eq!(table, "c");
    }

    #[test]
    fn test_parse_table_name_invalid() {
        let result = parse_table_name("no_namespace");
        assert!(result.is_err());
    }
}

//! Iceberg-based State Store Implementation
//!
//! This state store persists catalog state (namespaces, tables, branches, tags)
//! to an Iceberg table location in object storage (S3, GCS, Azure Blob, etc.).
//!
//! # Architecture
//!
//! The state is stored as JSON files within a special `_penguin_state/` directory:
//!
//! ```text
//! s3://bucket/warehouse/_penguin_state/
//! ├── manifest.json              # Index of all state files
//! ├── namespaces/
//! │   ├── default.json           # Namespace "default" state
//! │   └── analytics.json         # Namespace "analytics" state
//! └── tables/
//!     ├── default__users.json    # Table "default.users" state
//!     └── analytics__events.json # Table "analytics.events" state
//! ```
//!
//! # Performance
//!
//! For best performance, wrap this in `CachedStateStore`:
//! - **Without cache**: ~50-200ms per operation (S3 round trip)
//! - **With cache**: ~100ns reads, async writes (no blocking)
//!
//! # When to Use
//!
//! - Using AWS Glue and don't want PostgreSQL dependency
//! - Want fully serverless state persistence
//! - Acceptable to lose state on concurrent server restarts (last-write-wins)
//!
//! # Limitations
//!
//! - No ACID transactions (use PostgreSQL for multi-server deployments)
//! - Last-write-wins semantics for concurrent writes
//! - Designed for single-server or read-heavy workloads

use super::{NamespaceState, StateStore, StateStoreStats, TableState};
use penguin_core::{
    error::PenguinError,
    types::{Namespace, TableIdentifier},
    Result,
};
use penguin_storage::FileIO;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tracing::{debug, error, info, warn};

// ============================================================================
// Iceberg State Store
// ============================================================================

/// State store backed by JSON files in object storage (S3/GCS/Azure).
///
/// This is ideal for serverless deployments where you don't want to
/// manage a PostgreSQL database. State is persisted to files in your
/// existing data lake storage.
///
/// # Example
///
/// ```rust,ignore
/// let file_io = FileIO::from_config(config)?;
/// let state_store = IcebergStateStore::new(
///     Arc::new(file_io),
///     "s3://my-bucket/warehouse/_penguin_state/"
/// );
///
/// // For production, wrap in CachedStateStore for microsecond reads
/// let cached = CachedStateStore::new_preloaded(Arc::new(state_store)).await?;
/// ```
pub struct IcebergStateStore {
    /// FileIO for reading/writing to object storage
    file_io: Arc<FileIO>,
    /// Base path for state files (e.g., "s3://bucket/warehouse/_penguin_state/")
    base_path: String,
}

impl std::fmt::Debug for IcebergStateStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IcebergStateStore")
            .field("base_path", &self.base_path)
            .finish()
    }
}

/// Manifest file tracking all state entries.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct StateManifest {
    /// Version of manifest format
    version: i32,
    /// List of namespace keys
    namespaces: Vec<String>,
    /// List of table keys (namespace__table format)
    tables: Vec<String>,
    /// Last update timestamp
    last_updated_ms: i64,
}

impl StateManifest {
    fn new() -> Self {
        Self {
            version: 1,
            namespaces: Vec::new(),
            tables: Vec::new(),
            last_updated_ms: chrono::Utc::now().timestamp_millis(),
        }
    }
}

impl IcebergStateStore {
    /// Create a new Iceberg state store.
    ///
    /// # Arguments
    ///
    /// * `file_io` - FileIO instance for storage operations
    /// * `base_path` - Base path for state files (must end with `/`)
    ///
    /// # Example
    ///
    /// ```rust,ignore
    /// let store = IcebergStateStore::new(
    ///     file_io,
    ///     "s3://bucket/warehouse/_penguin_state/"
    /// );
    /// ```
    pub fn new(file_io: Arc<FileIO>, base_path: impl Into<String>) -> Self {
        let mut path = base_path.into();
        if !path.ends_with('/') {
            path.push('/');
        }
        
        info!("Creating Iceberg state store at: {}", path);
        
        Self { file_io, base_path: path }
    }

    /// Initialize the state store (create manifest if not exists).
    pub async fn initialize(&self) -> Result<()> {
        let manifest_path = self.manifest_path();
        
        // Check if manifest exists
        if self.file_exists(&manifest_path).await {
            info!("Found existing state manifest at {}", manifest_path);
            return Ok(());
        }
        
        // Create empty manifest
        info!("Initializing new state store at {}", self.base_path);
        let manifest = StateManifest::new();
        self.write_manifest(&manifest).await?;
        
        Ok(())
    }

    // ========================================================================
    // Path Helpers
    // ========================================================================

    fn manifest_path(&self) -> String {
        format!("{}manifest.json", self.base_path)
    }

    fn namespace_path(&self, namespace: &Namespace) -> String {
        let key = Self::namespace_key(namespace);
        format!("{}namespaces/{}.json", self.base_path, key)
    }

    fn table_path(&self, identifier: &TableIdentifier) -> String {
        let key = Self::table_key(identifier);
        format!("{}tables/{}.json", self.base_path, key)
    }

    #[inline]
    fn namespace_key(namespace: &Namespace) -> String {
        namespace.0.join("__")
    }

    #[inline]
    fn table_key(identifier: &TableIdentifier) -> String {
        format!("{}_{}", Self::namespace_key(&identifier.namespace), identifier.name)
    }

    fn parse_namespace_key(key: &str) -> Namespace {
        let parts: Vec<String> = key.split("__").map(|s| s.to_string()).collect();
        Namespace::new(parts)
    }

    fn parse_table_key(key: &str) -> Option<TableIdentifier> {
        // Format: ns1__ns2__tablename (last underscore separates table name)
        let parts: Vec<&str> = key.rsplitn(2, '_').collect();
        if parts.len() == 2 {
            let table_name = parts[0].to_string();
            let ns_key = parts[1];
            let namespace = Self::parse_namespace_key(ns_key);
            Some(TableIdentifier::new(namespace, table_name))
        } else {
            None
        }
    }

    // ========================================================================
    // File Operations
    // ========================================================================

    async fn file_exists(&self, path: &str) -> bool {
        match self.file_io.read(path).await {
            Ok(_) => true,
            Err(_) => false,
        }
    }

    async fn read_manifest(&self) -> Result<StateManifest> {
        let path = self.manifest_path();
        match self.file_io.read(&path).await {
            Ok(bytes) => {
                let manifest: StateManifest = serde_json::from_slice(&bytes)
                    .map_err(|e| PenguinError::Storage(
                        format!("Failed to parse manifest: {}", e)
                    ))?;
                Ok(manifest)
            }
            Err(e) => {
                debug!("No manifest found ({}), returning empty", e);
                Ok(StateManifest::new())
            }
        }
    }

    async fn write_manifest(&self, manifest: &StateManifest) -> Result<()> {
        let path = self.manifest_path();
        let json = serde_json::to_vec_pretty(manifest)
            .map_err(|e| PenguinError::Storage(
                format!("Failed to serialize manifest: {}", e)
            ))?;
        
        self.file_io.write(&path, bytes::Bytes::from(json)).await?;
        debug!("Wrote manifest with {} namespaces, {} tables", 
            manifest.namespaces.len(), manifest.tables.len());
        Ok(())
    }

    async fn read_namespace_state(&self, path: &str) -> Result<Option<NamespaceState>> {
        match self.file_io.read(path).await {
            Ok(bytes) => {
                let state: NamespaceState = serde_json::from_slice(&bytes)
                    .map_err(|e| PenguinError::Storage(
                        format!("Failed to parse namespace state: {}", e)
                    ))?;
                Ok(Some(state))
            }
            Err(_) => Ok(None),
        }
    }

    async fn write_namespace_state(&self, path: &str, state: &NamespaceState) -> Result<()> {
        let json = serde_json::to_vec_pretty(state)
            .map_err(|e| PenguinError::Storage(
                format!("Failed to serialize namespace state: {}", e)
            ))?;
        
        self.file_io.write(path, bytes::Bytes::from(json)).await
    }

    async fn read_table_state(&self, path: &str) -> Result<Option<TableState>> {
        match self.file_io.read(path).await {
            Ok(bytes) => {
                let state: TableState = serde_json::from_slice(&bytes)
                    .map_err(|e| PenguinError::Storage(
                        format!("Failed to parse table state: {}", e)
                    ))?;
                Ok(Some(state))
            }
            Err(_) => Ok(None),
        }
    }

    async fn write_table_state(&self, path: &str, state: &TableState) -> Result<()> {
        let json = serde_json::to_vec_pretty(state)
            .map_err(|e| PenguinError::Storage(
                format!("Failed to serialize table state: {}", e)
            ))?;
        
        self.file_io.write(path, bytes::Bytes::from(json)).await
    }

    async fn delete_file(&self, path: &str) -> Result<()> {
        self.file_io.delete(path).await
    }

    /// Update manifest to add a namespace key.
    async fn add_namespace_to_manifest(&self, key: &str) -> Result<()> {
        let mut manifest = self.read_manifest().await?;
        if !manifest.namespaces.contains(&key.to_string()) {
            manifest.namespaces.push(key.to_string());
            manifest.last_updated_ms = chrono::Utc::now().timestamp_millis();
            self.write_manifest(&manifest).await?;
        }
        Ok(())
    }

    /// Update manifest to remove a namespace key.
    async fn remove_namespace_from_manifest(&self, key: &str) -> Result<()> {
        let mut manifest = self.read_manifest().await?;
        if let Some(idx) = manifest.namespaces.iter().position(|k| k == key) {
            manifest.namespaces.remove(idx);
            manifest.last_updated_ms = chrono::Utc::now().timestamp_millis();
            self.write_manifest(&manifest).await?;
        }
        Ok(())
    }

    /// Update manifest to add a table key.
    async fn add_table_to_manifest(&self, key: &str) -> Result<()> {
        let mut manifest = self.read_manifest().await?;
        if !manifest.tables.contains(&key.to_string()) {
            manifest.tables.push(key.to_string());
            manifest.last_updated_ms = chrono::Utc::now().timestamp_millis();
            self.write_manifest(&manifest).await?;
        }
        Ok(())
    }

    /// Update manifest to remove a table key.
    async fn remove_table_from_manifest(&self, key: &str) -> Result<()> {
        let mut manifest = self.read_manifest().await?;
        if let Some(idx) = manifest.tables.iter().position(|k| k == key) {
            manifest.tables.remove(idx);
            manifest.last_updated_ms = chrono::Utc::now().timestamp_millis();
            self.write_manifest(&manifest).await?;
        }
        Ok(())
    }
}

#[async_trait::async_trait]
impl StateStore for IcebergStateStore {
    fn store_type(&self) -> &'static str {
        "iceberg"
    }

    // ========================================================================
    // Namespace Operations
    // ========================================================================

    async fn list_namespace_keys(&self, parent: Option<&Namespace>) -> Result<Vec<Namespace>> {
        let manifest = self.read_manifest().await?;
        
        let mut result: Vec<Namespace> = manifest
            .namespaces
            .iter()
            .filter_map(|key| {
                let ns = Self::parse_namespace_key(key);
                match parent {
                    Some(p) => {
                        // Child namespaces: starts with parent and has one more level
                        if ns.0.len() == p.0.len() + 1 && ns.0.starts_with(&p.0) {
                            Some(ns)
                        } else {
                            None
                        }
                    }
                    None => {
                        // Top-level namespaces only
                        if ns.0.len() == 1 {
                            Some(ns)
                        } else {
                            None
                        }
                    }
                }
            })
            .collect();

        result.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(result)
    }

    async fn get_namespace(&self, namespace: &Namespace) -> Result<Option<NamespaceState>> {
        let path = self.namespace_path(namespace);
        self.read_namespace_state(&path).await
    }

    async fn put_namespace(&self, namespace: &Namespace, state: NamespaceState) -> Result<()> {
        let path = self.namespace_path(namespace);
        let key = Self::namespace_key(namespace);
        
        // Write the state file
        self.write_namespace_state(&path, &state).await?;
        
        // Update manifest
        self.add_namespace_to_manifest(&key).await?;
        
        debug!("Persisted namespace {} to Iceberg state store", namespace);
        Ok(())
    }

    async fn delete_namespace(&self, namespace: &Namespace) -> Result<bool> {
        let path = self.namespace_path(namespace);
        let key = Self::namespace_key(namespace);
        
        // Delete the state file
        if let Err(e) = self.delete_file(&path).await {
            warn!("Failed to delete namespace file (may not exist): {}", e);
        }
        
        // Update manifest
        self.remove_namespace_from_manifest(&key).await?;
        
        debug!("Deleted namespace {} from Iceberg state store", namespace);
        Ok(true)
    }

    // ========================================================================
    // Table Operations
    // ========================================================================

    async fn list_table_keys(&self, namespace: &Namespace) -> Result<Vec<TableIdentifier>> {
        let manifest = self.read_manifest().await?;
        let ns_prefix = format!("{}_", Self::namespace_key(namespace));
        
        let mut result: Vec<TableIdentifier> = manifest
            .tables
            .iter()
            .filter_map(|key| {
                if key.starts_with(&ns_prefix) {
                    Self::parse_table_key(key)
                } else {
                    None
                }
            })
            .collect();

        result.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(result)
    }

    async fn get_table(&self, identifier: &TableIdentifier) -> Result<Option<TableState>> {
        let path = self.table_path(identifier);
        self.read_table_state(&path).await
    }

    async fn put_table(&self, identifier: &TableIdentifier, state: TableState) -> Result<()> {
        let path = self.table_path(identifier);
        let key = Self::table_key(identifier);
        
        // Write the state file
        self.write_table_state(&path, &state).await?;
        
        // Update manifest
        self.add_table_to_manifest(&key).await?;
        
        debug!("Persisted table {} to Iceberg state store", identifier);
        Ok(())
    }

    async fn delete_table(&self, identifier: &TableIdentifier) -> Result<bool> {
        let path = self.table_path(identifier);
        let key = Self::table_key(identifier);
        
        // For soft delete, we update the state rather than deleting
        if let Some(mut state) = self.get_table(identifier).await? {
            state.soft_delete();
            self.write_table_state(&path, &state).await?;
            debug!("Soft-deleted table {} in Iceberg state store", identifier);
            return Ok(true);
        }
        
        // Remove from manifest if hard deleting
        self.remove_table_from_manifest(&key).await?;
        
        debug!("Deleted table {} from Iceberg state store", identifier);
        Ok(true)
    }

    // ========================================================================
    // Health & Maintenance
    // ========================================================================

    async fn health_check(&self) -> Result<bool> {
        // Try to read the manifest
        match self.read_manifest().await {
            Ok(_) => Ok(true),
            Err(e) => {
                error!("Iceberg state store health check failed: {}", e);
                Ok(false)
            }
        }
    }

    async fn stats(&self) -> Result<StateStoreStats> {
        let manifest = self.read_manifest().await?;
        
        Ok(StateStoreStats {
            namespace_count: manifest.namespaces.len() as u64,
            table_count: manifest.tables.len() as u64,
            deleted_table_count: 0, // Would need to scan files to count soft-deleted
            total_size_bytes: None,
        })
    }
}

// ============================================================================
// Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_namespace_key() {
        let ns = Namespace::new(vec!["default".to_string()]);
        assert_eq!(IcebergStateStore::namespace_key(&ns), "default");

        let ns = Namespace::new(vec!["prod".to_string(), "analytics".to_string()]);
        assert_eq!(IcebergStateStore::namespace_key(&ns), "prod__analytics");
    }

    #[test]
    fn test_table_key() {
        let id = TableIdentifier::new(
            Namespace::new(vec!["default".to_string()]),
            "users".to_string()
        );
        assert_eq!(IcebergStateStore::table_key(&id), "default_users");

        let id = TableIdentifier::new(
            Namespace::new(vec!["prod".to_string(), "db".to_string()]),
            "events".to_string()
        );
        assert_eq!(IcebergStateStore::table_key(&id), "prod__db_events");
    }

    #[test]
    fn test_parse_namespace_key() {
        let ns = IcebergStateStore::parse_namespace_key("default");
        assert_eq!(ns.0, vec!["default"]);

        let ns = IcebergStateStore::parse_namespace_key("prod__analytics");
        assert_eq!(ns.0, vec!["prod", "analytics"]);
    }

    #[test]
    fn test_parse_table_key() {
        let id = IcebergStateStore::parse_table_key("default_users").unwrap();
        assert_eq!(id.namespace.0, vec!["default"]);
        assert_eq!(id.name, "users");
    }

    #[test]
    fn test_manifest_serialization() {
        let manifest = StateManifest {
            version: 1,
            namespaces: vec!["default".to_string(), "prod".to_string()],
            tables: vec!["default_users".to_string()],
            last_updated_ms: 1234567890,
        };

        let json = serde_json::to_string(&manifest).unwrap();
        let parsed: StateManifest = serde_json::from_str(&json).unwrap();
        
        assert_eq!(parsed.version, 1);
        assert_eq!(parsed.namespaces.len(), 2);
        assert_eq!(parsed.tables.len(), 1);
    }
}

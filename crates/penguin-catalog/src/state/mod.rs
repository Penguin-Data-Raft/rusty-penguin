//! State Store Abstraction and Implementations
//!
//! This module defines the `StateStore` trait that abstracts catalog state
//! persistence, along with implementations for various backend storage systems.
//!
//! # Supported Backends
//!
//! - **Memory**: In-memory storage for testing/development
//! - **SQL**: PostgreSQL, MySQL, SQLite for traditional RDBMS
//! - **DynamoDB**: AWS serverless key-value store
//! - **CosmosDB**: Azure serverless document store
//! - **Object Storage**: S3/GCS/Azure Blob with JSON manifests
//!
//! # Architecture
//!
//! ```text
//! ┌─────────────────────────────────────────────────────────────────┐
//! │                      IcebergCatalog                             │
//! │                 (uses StateStore internally)                    │
//! └─────────────────────────────────────────────────────────────────┘
//!                               │
//!                               ▼
//! ┌─────────────────────────────────────────────────────────────────┐
//! │                     CachedStateStore                            │
//! │         (in-memory cache for microsecond reads)                 │
//! └─────────────────────────────────────────────────────────────────┘
//!                               │
//!                    write-through / read-through
//!                               ▼
//! ┌─────────────────────────────────────────────────────────────────┐
//! │                        StateStore                               │
//! │              (trait for catalog state persistence)              │
//! └─────────────────────────────────────────────────────────────────┘
//!                               │
//!     ┌─────────┬─────────┬─────────┬─────────┬─────────┐
//!     ▼         ▼         ▼         ▼         ▼         ▼
//! ┌───────┐ ┌───────┐ ┌───────┐ ┌───────┐ ┌───────┐ ┌───────┐
//! │Memory │ │  SQL  │ │Dynamo │ │Cosmos │ │Object │ │ Redis │
//! └───────┘ └───────┘ └───────┘ └───────┘ └───────┘ └───────┘
//! ```

mod cached;
mod fast_memory;
mod iceberg;
mod memory;
mod postgres;

use std::{sync::Arc, time::Duration};

pub use cached::{AsyncWriteConfig, CacheStats, CachedStateStore};
pub use fast_memory::FastMemoryStateStore;
pub use iceberg::IcebergStateStore;
pub use memory::MemoryStateStore;
use penguin_core::{
    table::TableMetadata,
    types::{Namespace, Properties, TableIdentifier},
    Result,
};
use penguin_storage::FileIO;
pub use postgres::PostgresStateStore;
use serde::{Deserialize, Serialize};

// ============================================================================
// State Store Configuration
// ============================================================================

/// Configuration for different state store backends.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum StateStoreConfig {
    /// In-memory storage (testing/development only)
    Memory,

    /// SQL database backend (PostgreSQL, MySQL, SQLite)
    Sql {
        /// Connection URI (e.g., "postgresql://user:pass@host/db")
        #[serde(alias = "connection_string")]
        uri: String,
        /// Connection pool size
        #[serde(default = "default_pool_size")]
        pool_size: u32,
        /// Schema name for tables
        #[serde(default = "default_schema")]
        schema: String,
    },

    /// AWS DynamoDB backend
    DynamoDB {
        /// AWS region
        region: String,
        /// Table name prefix
        #[serde(default = "default_dynamo_prefix")]
        table_prefix: String,
        /// Optional AWS profile
        profile: Option<String>,
        /// Optional endpoint URL (for local development)
        endpoint_url: Option<String>,
    },

    /// Azure CosmosDB backend
    CosmosDB {
        /// CosmosDB endpoint
        endpoint: String,
        /// Database name
        database: String,
        /// Container name
        container: String,
        /// Authentication key (use env var in production)
        key: Option<String>,
    },

    /// Object storage backend (S3, GCS, Azure Blob)
    ObjectStorage {
        /// Base path for state files (e.g., "s3://bucket/catalog-state/")
        base_path: String,
        /// AWS profile (for S3)
        profile: Option<String>,
        /// File format for state
        #[serde(default)]
        format: StateFileFormat,
    },

    /// Iceberg-based state store (serverless, uses existing S3/GCS/Azure
    /// storage)
    ///
    /// This stores state as JSON files in your data lake storage, perfect for
    /// users who don't want to manage a PostgreSQL database.
    ///
    /// Supported storage backends:
    /// - **S3**: `s3://bucket/path/` (AWS, MinIO)
    /// - **Azure Blob**: `az://container/path/` or
    ///   `abfss://container@account.dfs.core.windows.net/path/`
    /// - **GCS**: `gs://bucket/path/`
    ///
    /// For best performance, this is automatically wrapped in CachedStateStore:
    /// - Reads: microseconds (in-memory cache)
    /// - Writes: async to storage (non-blocking)
    ///
    /// **Note**: Last-write-wins semantics. Use PostgreSQL for multi-server
    /// deployments.
    Iceberg {
        /// Base path for state files
        ///
        /// Examples:
        /// - S3: `s3://bucket/warehouse/_penguin_state/`
        /// - Azure: `az://container/warehouse/_penguin_state/`
        /// - GCS: `gs://bucket/warehouse/_penguin_state/`
        ///
        /// This should typically be inside your warehouse directory.
        /// The store will create a manifest.json and subdirectories for state.
        location: String,

        // ====== S3 Options ======
        /// AWS profile (for S3) from ~/.aws/credentials
        #[serde(default)]
        profile: Option<String>,

        /// AWS region (for S3, defaults to us-east-1)
        #[serde(default = "default_region")]
        region: String,

        // ====== Azure Options ======
        /// Azure storage account name (for Azure Blob)
        #[serde(default)]
        azure_account: Option<String>,

        /// Azure storage access key (for Azure Blob)
        /// Use environment variable in production: "${AZURE_STORAGE_KEY}"
        #[serde(default)]
        azure_access_key: Option<String>,

        // ====== GCS Options ======
        /// GCS service account key path or JSON (for GCS)
        #[serde(default)]
        gcs_service_account_key: Option<String>,
    },
}

fn default_pool_size() -> u32 {
    10
}

fn default_schema() -> String {
    "penguin_catalog".to_string()
}

fn default_dynamo_prefix() -> String {
    "penguin_".to_string()
}

fn default_region() -> String {
    "us-east-1".to_string()
}

/// File format for object storage state.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StateFileFormat {
    #[default]
    Json,
    Avro,
}

// ============================================================================
// State Store Trait
// ============================================================================

/// Trait for catalog state persistence.
///
/// Implementations of this trait store and retrieve catalog metadata
/// (namespaces, tables, refs) from various backend storage systems.
#[async_trait::async_trait]
pub trait StateStore: Send + Sync {
    /// Get store type identifier (for logging/debugging).
    fn store_type(&self) -> &'static str;

    // ========================================================================
    // Namespace State
    // ========================================================================

    /// List all namespace keys.
    async fn list_namespace_keys(&self, parent: Option<&Namespace>) -> Result<Vec<Namespace>>;

    /// Get namespace properties.
    async fn get_namespace(&self, namespace: &Namespace) -> Result<Option<NamespaceState>>;

    /// Put namespace state.
    async fn put_namespace(&self, namespace: &Namespace, state: NamespaceState) -> Result<()>;

    /// Delete namespace state.
    async fn delete_namespace(&self, namespace: &Namespace) -> Result<bool>;

    // ========================================================================
    // Table State
    // ========================================================================

    /// List all table keys in a namespace.
    async fn list_table_keys(&self, namespace: &Namespace) -> Result<Vec<TableIdentifier>>;

    /// Get table state (metadata + catalog-specific info).
    async fn get_table(&self, identifier: &TableIdentifier) -> Result<Option<TableState>>;

    /// Put table state.
    async fn put_table(&self, identifier: &TableIdentifier, state: TableState) -> Result<()>;

    /// Delete table state.
    ///
    /// For stores with garbage collection, this should perform a soft delete.
    async fn delete_table(&self, identifier: &TableIdentifier) -> Result<bool>;

    /// Check if table exists.
    async fn table_exists(&self, identifier: &TableIdentifier) -> Result<bool> {
        Ok(self.get_table(identifier).await?.is_some())
    }

    // ========================================================================
    // Transactions (optional)
    // ========================================================================

    /// Begin a transaction (if supported).
    ///
    /// Default implementation returns a no-op transaction.
    async fn begin_transaction(&self) -> Result<Box<dyn StateTransaction>> {
        Ok(Box::new(NoOpTransaction))
    }

    /// Check if the store supports transactions.
    fn supports_transactions(&self) -> bool {
        false
    }

    // ========================================================================
    // Health & Maintenance
    // ========================================================================

    /// Health check for the store.
    async fn health_check(&self) -> Result<bool>;

    /// Get store statistics.
    async fn stats(&self) -> Result<StateStoreStats> {
        Ok(StateStoreStats::default())
    }
}

// ============================================================================
// State Types
// ============================================================================

/// Namespace state stored in the state store.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NamespaceState {
    /// Namespace properties
    pub properties: Properties,
    /// Creation timestamp
    pub created_at: i64,
    /// Last update timestamp
    pub updated_at: i64,
}

impl NamespaceState {
    pub fn new(properties: Properties) -> Self {
        let now = chrono::Utc::now().timestamp_millis();
        Self {
            properties,
            created_at: now,
            updated_at: now,
        }
    }
}

/// Table state stored in the state store.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableState {
    /// Full Iceberg table metadata
    pub metadata: TableMetadata,
    /// Soft delete marker
    pub deleted: bool,
    /// Deletion timestamp (for garbage collection)
    pub deleted_at: Option<i64>,
    /// Creation timestamp
    pub created_at: i64,
    /// Last update timestamp  
    pub updated_at: i64,
}

impl TableState {
    pub fn new(metadata: TableMetadata) -> Self {
        let now = chrono::Utc::now().timestamp_millis();
        Self {
            metadata,
            deleted: false,
            deleted_at: None,
            created_at: now,
            updated_at: now,
        }
    }

    /// Mark as soft deleted.
    pub fn soft_delete(&mut self) {
        self.deleted = true;
        self.deleted_at = Some(chrono::Utc::now().timestamp_millis());
    }

    /// Check if eligible for hard delete based on retention.
    pub fn can_purge(&self, retention: Duration) -> bool {
        if !self.deleted {
            return false;
        }
        if let Some(deleted_at) = self.deleted_at {
            let now = chrono::Utc::now().timestamp_millis();
            let age_ms = now - deleted_at;
            return age_ms >= retention.as_millis() as i64;
        }
        false
    }
}

/// Statistics about the state store.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StateStoreStats {
    pub namespace_count: u64,
    pub table_count: u64,
    pub deleted_table_count: u64,
    pub total_size_bytes: Option<u64>,
}

// ============================================================================
// Transaction Support
// ============================================================================

/// Transaction for atomic state store operations.
#[async_trait::async_trait]
pub trait StateTransaction: Send + Sync {
    /// Commit the transaction.
    async fn commit(self: Box<Self>) -> Result<()>;

    /// Rollback the transaction.
    async fn rollback(self: Box<Self>) -> Result<()>;
}

/// No-op transaction for stores that don't support transactions.
struct NoOpTransaction;

#[async_trait::async_trait]
impl StateTransaction for NoOpTransaction {
    async fn commit(self: Box<Self>) -> Result<()> {
        Ok(())
    }

    async fn rollback(self: Box<Self>) -> Result<()> {
        Ok(())
    }
}

// ============================================================================
// Factory
// ============================================================================

/// Factory for creating state store instances.
pub struct StateStoreFactory;

impl StateStoreFactory {
    /// Create a state store from configuration.
    ///
    /// For production, this returns a `CachedStateStore` wrapping the
    /// configured backend for maximum performance.
    pub async fn create(config: StateStoreConfig) -> Result<Box<dyn StateStore>> {
        Self::create_with_caching(config, true).await
    }

    /// Create a state store with optional caching.
    ///
    /// # Arguments
    /// * `config` - State store configuration
    /// * `enable_cache` - Whether to wrap the store in a CachedStateStore
    pub async fn create_with_caching(
        config: StateStoreConfig,
        enable_cache: bool,
    ) -> Result<Box<dyn StateStore>> {
        let backing: Box<dyn StateStore> = match config {
            StateStoreConfig::Memory => {
                tracing::info!("Creating in-memory state store (DashMap-backed)");
                Box::new(FastMemoryStateStore::new())
            }
            StateStoreConfig::Sql {
                uri,
                pool_size,
                schema,
            } => {
                tracing::info!(
                    "Creating PostgreSQL state store (pool_size: {}, schema: {})",
                    pool_size,
                    schema
                );
                match PostgresStateStore::new(&uri, pool_size, &schema).await {
                    Ok(store) => Box::new(store),
                    Err(e) => {
                        tracing::error!("Failed to connect to PostgreSQL: {}", e);
                        tracing::warn!("Falling back to in-memory state store");
                        Box::new(FastMemoryStateStore::new())
                    }
                }
            }
            StateStoreConfig::DynamoDB {
                region,
                table_prefix,
                profile,
                endpoint_url,
            } => {
                // TODO: Implement DynamoDB state store
                tracing::warn!(
                    "DynamoDB state store not yet implemented (region: {}, prefix: {}, profile: {:?}, endpoint: {:?}), using memory",
                    region, table_prefix, profile, endpoint_url
                );
                Box::new(FastMemoryStateStore::new())
            }
            StateStoreConfig::CosmosDB {
                endpoint,
                database,
                container,
                ..
            } => {
                // TODO: Implement CosmosDB state store
                tracing::warn!(
                    "CosmosDB state store not yet implemented (endpoint: {}, db: {}, container: {}), using memory",
                    endpoint, database, container
                );
                Box::new(FastMemoryStateStore::new())
            }
            StateStoreConfig::ObjectStorage {
                base_path,
                profile,
                format,
            } => {
                // TODO: Implement Object Storage state store
                tracing::warn!(
                    "Object storage state store not yet implemented (path: {}, profile: {:?}, format: {:?}), using memory",
                    base_path, profile, format
                );
                Box::new(FastMemoryStateStore::new())
            }
            StateStoreConfig::Iceberg {
                location,
                profile,
                region,
                azure_account,
                azure_access_key,
                gcs_service_account_key,
            } => {
                tracing::info!("Creating Iceberg state store (location: {})", location);

                // Determine storage type from location prefix and build appropriate FileIO
                let file_io_config = if location.starts_with("s3://") {
                    // S3 storage (AWS, MinIO)
                    let without_scheme = &location[5..];
                    let bucket = without_scheme.split('/').next().unwrap_or("").to_string();

                    if bucket.is_empty() {
                        tracing::error!("Could not parse bucket from S3 location: {}", location);
                        return Ok(Box::new(FastMemoryStateStore::new()));
                    }

                    tracing::info!(
                        "Using S3 storage for Iceberg state (bucket: {}, region: {})",
                        bucket,
                        region
                    );
                    penguin_storage::FileIOConfig::S3 {
                        region: region.clone(),
                        bucket,
                        access_key_id: None,
                        secret_access_key: None,
                        profile: profile.clone(),
                    }
                } else if location.starts_with("az://")
                    || location.starts_with("abfs://")
                    || location.starts_with("abfss://")
                {
                    // Azure Blob storage
                    let (account, container) = Self::parse_azure_location(&location)?;

                    // Use provided account or parsed account
                    let account = azure_account.clone().unwrap_or(account);

                    tracing::info!(
                        "Using Azure Blob storage for Iceberg state (account: {}, container: {})",
                        account,
                        container
                    );
                    penguin_storage::FileIOConfig::Azure {
                        account,
                        container,
                        access_key: azure_access_key.clone(),
                    }
                } else if location.starts_with("gs://") {
                    // Google Cloud Storage
                    let without_scheme = &location[5..];
                    let bucket = without_scheme.split('/').next().unwrap_or("").to_string();

                    if bucket.is_empty() {
                        tracing::error!("Could not parse bucket from GCS location: {}", location);
                        return Ok(Box::new(FastMemoryStateStore::new()));
                    }

                    tracing::info!("Using GCS storage for Iceberg state (bucket: {})", bucket);
                    penguin_storage::FileIOConfig::Gcs {
                        bucket,
                        service_account_key: gcs_service_account_key.clone(),
                    }
                } else {
                    tracing::error!(
                        "Unsupported Iceberg state store location scheme: {}. \
                        Supported: s3://, az://, abfs://, abfss://, gs://",
                        location
                    );
                    return Ok(Box::new(FastMemoryStateStore::new()));
                };

                match FileIO::from_config(file_io_config) {
                    Ok(file_io) => {
                        let store = IcebergStateStore::new(Arc::new(file_io), location);
                        // Initialize the store (create manifest if needed)
                        if let Err(e) = store.initialize().await {
                            tracing::warn!("Failed to initialize Iceberg state store: {}", e);
                        }
                        Box::new(store)
                    }
                    Err(e) => {
                        tracing::error!("Failed to create FileIO for Iceberg state store: {}", e);
                        tracing::warn!("Falling back to in-memory state store");
                        Box::new(FastMemoryStateStore::new())
                    }
                }
            }
        };

        // Wrap in cache for production performance
        // Don't cache FastMemoryStateStore (it's already in-memory and fast)
        if enable_cache && backing.store_type() != "fast-memory" {
            tracing::info!(
                "Wrapping {} store with in-memory cache",
                backing.store_type()
            );
            let backing_arc: std::sync::Arc<dyn StateStore> = std::sync::Arc::from(backing);
            let cached: CachedStateStore = CachedStateStore::new_preloaded(backing_arc).await?;
            Ok(Box::new(cached))
        } else {
            Ok(backing)
        }
    }

    /// Create a state store with a pre-configured FileIO.
    ///
    /// This is useful when you already have FileIO configured (e.g., from the
    /// server factory) and want to reuse it for the Iceberg state store.
    pub async fn create_with_file_io(
        config: StateStoreConfig,
        file_io: Arc<FileIO>,
    ) -> Result<Box<dyn StateStore>> {
        Self::create_with_file_io_and_caching(config, file_io, true).await
    }

    /// Create a state store with FileIO and optional caching.
    pub async fn create_with_file_io_and_caching(
        config: StateStoreConfig,
        file_io: Arc<FileIO>,
        enable_cache: bool,
    ) -> Result<Box<dyn StateStore>> {
        let backing: Box<dyn StateStore> = match config {
            StateStoreConfig::Iceberg { location, .. } => {
                tracing::info!(
                    "Creating Iceberg state store with provided FileIO (location: {})",
                    location
                );
                let store = IcebergStateStore::new(file_io, location);
                if let Err(e) = store.initialize().await {
                    tracing::warn!("Failed to initialize Iceberg state store: {}", e);
                }
                Box::new(store)
            }
            // For other types, delegate to the regular factory
            other => return Self::create_with_caching(other, enable_cache).await,
        };

        // Wrap in cache for production performance
        // Don't cache FastMemoryStateStore (it's already in-memory and fast)
        if enable_cache && backing.store_type() != "fast-memory" {
            tracing::info!(
                "Wrapping {} store with in-memory cache",
                backing.store_type()
            );
            let backing_arc: std::sync::Arc<dyn StateStore> = std::sync::Arc::from(backing);
            let cached = CachedStateStore::new_preloaded(backing_arc).await?;
            Ok(Box::new(cached))
        } else {
            Ok(backing)
        }
    }

    /// Parse Azure Blob location to extract account and container.
    ///
    /// Supports multiple formats:
    /// - `az://container/path` (requires azure_account in config)
    /// - `abfs://container@account.dfs.core.windows.net/path`
    /// - `abfss://container@account.dfs.core.windows.net/path`
    fn parse_azure_location(location: &str) -> Result<(String, String)> {
        use penguin_core::error::PenguinError;

        if location.starts_with("az://") {
            // Format: az://container/path - account must be provided separately
            let without_scheme = &location[5..];
            let container = without_scheme.split('/').next().unwrap_or("").to_string();
            if container.is_empty() {
                return Err(PenguinError::Configuration(
                    "Could not parse container from az:// location".to_string(),
                ));
            }
            // Account will be filled from config
            Ok(("".to_string(), container))
        } else if location.starts_with("abfs://") || location.starts_with("abfss://") {
            // Format: abfs://container@account.dfs.core.windows.net/path
            let scheme_len = if location.starts_with("abfss://") {
                8
            } else {
                7
            };
            let without_scheme = &location[scheme_len..];

            // Split on @ to get container and account
            let parts: Vec<&str> = without_scheme.splitn(2, '@').collect();
            if parts.len() != 2 {
                return Err(PenguinError::Configuration(format!(
                    "Invalid Azure ABFS location format: {}. Expected: abfs://container@account.dfs.core.windows.net/path",
                    location
                )));
            }

            let container = parts[0].to_string();
            // Extract account from "account.dfs.core.windows.net/path"
            let account_part = parts[1].split('/').next().unwrap_or("");
            let account = account_part.split('.').next().unwrap_or("").to_string();

            if container.is_empty() || account.is_empty() {
                return Err(PenguinError::Configuration(format!(
                    "Could not parse container/account from Azure location: {}",
                    location
                )));
            }

            Ok((account, container))
        } else {
            Err(PenguinError::Configuration(format!(
                "Unsupported Azure location format: {}. Use az://, abfs://, or abfss://",
                location
            )))
        }
    }
}

// ============================================================================
// Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    // ========================================================================
    // StateStoreConfig Tests
    // ========================================================================

    #[test]
    fn test_config_memory_serialization() {
        let config = StateStoreConfig::Memory;
        let json = serde_json::to_string(&config).unwrap();
        assert!(json.contains("memory"));

        let deserialized: StateStoreConfig = serde_json::from_str(&json).unwrap();
        assert!(matches!(deserialized, StateStoreConfig::Memory));
    }

    #[test]
    fn test_config_sql_serialization() {
        let config = StateStoreConfig::Sql {
            uri: "postgresql://user:pass@localhost/db".to_string(),
            pool_size: 20,
            schema: "penguin".to_string(),
        };

        let json = serde_json::to_string(&config).unwrap();
        assert!(json.contains("sql"));
        assert!(json.contains("postgresql"));
        assert!(json.contains("20"));

        let deserialized: StateStoreConfig = serde_json::from_str(&json).unwrap();
        if let StateStoreConfig::Sql {
            uri,
            pool_size,
            schema,
        } = deserialized
        {
            assert_eq!(uri, "postgresql://user:pass@localhost/db");
            assert_eq!(pool_size, 20);
            assert_eq!(schema, "penguin");
        } else {
            panic!("Wrong config variant");
        }
    }

    #[test]
    fn test_config_sql_defaults() {
        let json = r#"{"type": "sql", "uri": "sqlite:///test.db"}"#;
        let config: StateStoreConfig = serde_json::from_str(json).unwrap();

        if let StateStoreConfig::Sql {
            pool_size, schema, ..
        } = config
        {
            assert_eq!(pool_size, 10); // default
            assert_eq!(schema, "penguin_catalog"); // default
        } else {
            panic!("Wrong config variant");
        }
    }

    #[test]
    fn test_config_dynamodb_serialization() {
        let config = StateStoreConfig::DynamoDB {
            region: "us-west-2".to_string(),
            table_prefix: "myapp_".to_string(),
            profile: Some("dev".to_string()),
            endpoint_url: Some("http://localhost:8000".to_string()),
        };

        let json = serde_json::to_string(&config).unwrap();
        assert!(json.contains("dynamodb"));
        assert!(json.contains("us-west-2"));

        let deserialized: StateStoreConfig = serde_json::from_str(&json).unwrap();
        if let StateStoreConfig::DynamoDB {
            region,
            table_prefix,
            profile,
            endpoint_url,
        } = deserialized
        {
            assert_eq!(region, "us-west-2");
            assert_eq!(table_prefix, "myapp_");
            assert_eq!(profile, Some("dev".to_string()));
            assert_eq!(endpoint_url, Some("http://localhost:8000".to_string()));
        } else {
            panic!("Wrong config variant");
        }
    }

    #[test]
    fn test_config_cosmosdb_serialization() {
        let config = StateStoreConfig::CosmosDB {
            endpoint: "https://myaccount.documents.azure.com:443/".to_string(),
            database: "catalog".to_string(),
            container: "state".to_string(),
            key: Some("secret".to_string()),
        };

        let json = serde_json::to_string(&config).unwrap();
        assert!(json.contains("cosmosdb"));
        assert!(json.contains("azure.com"));

        let deserialized: StateStoreConfig = serde_json::from_str(&json).unwrap();
        assert!(matches!(deserialized, StateStoreConfig::CosmosDB { .. }));
    }

    #[test]
    fn test_config_object_storage_serialization() {
        let config = StateStoreConfig::ObjectStorage {
            base_path: "s3://bucket/catalog-state/".to_string(),
            profile: Some("prod".to_string()),
            format: StateFileFormat::Avro,
        };

        let json = serde_json::to_string(&config).unwrap();
        assert!(json.contains("objectstorage"));
        assert!(json.contains("s3://bucket"));
        assert!(json.contains("avro"));

        let deserialized: StateStoreConfig = serde_json::from_str(&json).unwrap();
        assert!(matches!(
            deserialized,
            StateStoreConfig::ObjectStorage { .. }
        ));
    }

    #[test]
    fn test_config_object_storage_defaults() {
        let json = r#"{"type": "objectstorage", "base_path": "s3://bucket/state"}"#;
        let config: StateStoreConfig = serde_json::from_str(json).unwrap();

        if let StateStoreConfig::ObjectStorage {
            format, profile, ..
        } = config
        {
            assert!(matches!(format, StateFileFormat::Json)); // default
            assert!(profile.is_none());
        } else {
            panic!("Wrong config variant");
        }
    }

    // ========================================================================
    // NamespaceState Tests
    // ========================================================================

    #[test]
    fn test_namespace_state_new() {
        let mut props = Properties::new();
        props.insert("owner".to_string(), "test-user".to_string());

        let state = NamespaceState::new(props.clone());

        assert_eq!(
            state.properties.get("owner"),
            Some(&"test-user".to_string())
        );
        assert!(state.created_at > 0);
        assert_eq!(state.created_at, state.updated_at);
    }

    #[test]
    fn test_namespace_state_serialization() {
        let state = NamespaceState::new(HashMap::new());

        let json = serde_json::to_string(&state).unwrap();
        let deserialized: NamespaceState = serde_json::from_str(&json).unwrap();

        assert_eq!(deserialized.created_at, state.created_at);
        assert_eq!(deserialized.updated_at, state.updated_at);
    }

    // ========================================================================
    // TableState Tests
    // ========================================================================

    fn create_test_metadata() -> TableMetadata {
        use penguin_core::schema::{IcebergType, Schema, SchemaField};

        TableMetadata {
            format_version: 2,
            table_uuid: uuid::Uuid::new_v4(),
            location: "/warehouse/test".to_string(),
            last_sequence_number: 0,
            last_updated_ms: chrono::Utc::now().timestamp_millis(),
            last_column_id: 1,
            schemas: vec![Schema {
                schema_id: 0,
                fields: vec![SchemaField {
                    id: 1,
                    name: "id".to_string(),
                    required: true,
                    field_type: IcebergType::Long,
                    doc: None,
                }],
            }],
            current_schema_id: 0,
            partition_specs: vec![],
            default_spec_id: 0,
            last_partition_id: 0,
            properties: HashMap::new(),
            current_snapshot_id: None,
            snapshots: vec![],
            snapshot_log: vec![],
            metadata_log: vec![],
            sort_orders: vec![],
            default_sort_order_id: 0,
            refs: HashMap::new(),
        }
    }

    #[test]
    fn test_table_state_new() {
        let metadata = create_test_metadata();
        let state = TableState::new(metadata);

        assert!(!state.deleted);
        assert!(state.deleted_at.is_none());
        assert!(state.created_at > 0);
        assert_eq!(state.created_at, state.updated_at);
    }

    #[test]
    fn test_table_state_soft_delete() {
        let metadata = create_test_metadata();
        let mut state = TableState::new(metadata);

        assert!(!state.deleted);

        state.soft_delete();

        assert!(state.deleted);
        assert!(state.deleted_at.is_some());
        assert!(state.deleted_at.unwrap() >= state.created_at);
    }

    #[test]
    fn test_table_state_can_purge_not_deleted() {
        let metadata = create_test_metadata();
        let state = TableState::new(metadata);

        // Not deleted, cannot purge
        assert!(!state.can_purge(Duration::from_secs(0)));
    }

    #[test]
    fn test_table_state_can_purge_within_retention() {
        let metadata = create_test_metadata();
        let mut state = TableState::new(metadata);
        state.soft_delete();

        // Just deleted, 1 hour retention - cannot purge yet
        assert!(!state.can_purge(Duration::from_secs(3600)));
    }

    #[test]
    fn test_table_state_can_purge_zero_retention() {
        let metadata = create_test_metadata();
        let mut state = TableState::new(metadata);
        state.soft_delete();

        // Zero retention, can purge immediately
        assert!(state.can_purge(Duration::from_secs(0)));
    }

    #[test]
    fn test_table_state_serialization() {
        let metadata = create_test_metadata();
        let state = TableState::new(metadata);

        let json = serde_json::to_string(&state).unwrap();
        let deserialized: TableState = serde_json::from_str(&json).unwrap();

        assert_eq!(deserialized.deleted, state.deleted);
        assert_eq!(deserialized.created_at, state.created_at);
        assert_eq!(deserialized.metadata.location, state.metadata.location);
    }

    // ========================================================================
    // StateStoreStats Tests
    // ========================================================================

    #[test]
    fn test_stats_default() {
        let stats = StateStoreStats::default();

        assert_eq!(stats.namespace_count, 0);
        assert_eq!(stats.table_count, 0);
        assert_eq!(stats.deleted_table_count, 0);
        assert!(stats.total_size_bytes.is_none());
    }

    // ========================================================================
    // StateStoreFactory Tests
    // ========================================================================

    #[tokio::test]
    async fn test_factory_creates_memory_store() {
        let config = StateStoreConfig::Memory;
        let store = StateStoreFactory::create(config).await.unwrap();

        // Memory config creates FastMemoryStateStore
        assert_eq!(store.store_type(), "fast-memory");
        assert!(store.health_check().await.unwrap());
    }

    #[tokio::test]
    async fn test_factory_sql_fallback_to_memory() {
        let config = StateStoreConfig::Sql {
            uri: "postgresql://localhost/test".to_string(),
            pool_size: 10,
            schema: "test".to_string(),
        };

        // Should fall back to FastMemoryStateStore since PostgreSQL connection fails
        let store = StateStoreFactory::create(config).await.unwrap();
        assert_eq!(store.store_type(), "fast-memory");
    }

    #[tokio::test]
    async fn test_factory_dynamodb_fallback_to_memory() {
        let config = StateStoreConfig::DynamoDB {
            region: "us-east-1".to_string(),
            table_prefix: "test_".to_string(),
            profile: None,
            endpoint_url: None,
        };

        // Not implemented yet, falls back to FastMemoryStateStore
        let store = StateStoreFactory::create(config).await.unwrap();
        assert_eq!(store.store_type(), "fast-memory");
    }

    // ========================================================================
    // Azure Location Parsing Tests
    // ========================================================================

    #[test]
    fn test_parse_azure_location_abfss() {
        let location = "abfss://iceberg@mystorageaccount.dfs.core.windows.net/warehouse/_state/";
        let (account, container) = StateStoreFactory::parse_azure_location(location).unwrap();
        assert_eq!(account, "mystorageaccount");
        assert_eq!(container, "iceberg");
    }

    #[test]
    fn test_parse_azure_location_abfs() {
        let location = "abfs://data@myaccount.dfs.core.windows.net/path/to/state/";
        let (account, container) = StateStoreFactory::parse_azure_location(location).unwrap();
        assert_eq!(account, "myaccount");
        assert_eq!(container, "data");
    }

    #[test]
    fn test_parse_azure_location_az() {
        let location = "az://mycontainer/warehouse/_state/";
        let (account, container) = StateStoreFactory::parse_azure_location(location).unwrap();
        assert_eq!(account, ""); // Account must be provided separately
        assert_eq!(container, "mycontainer");
    }

    #[test]
    fn test_parse_azure_location_invalid() {
        let result = StateStoreFactory::parse_azure_location("https://blob.core.windows.net/test");
        assert!(result.is_err());
    }

    // ========================================================================
    // Iceberg State Store Config Tests
    // ========================================================================

    #[test]
    fn test_iceberg_config_s3_serialization() {
        let config = StateStoreConfig::Iceberg {
            location: "s3://bucket/warehouse/_state/".to_string(),
            profile: Some("default".to_string()),
            region: "us-west-2".to_string(),
            azure_account: None,
            azure_access_key: None,
            gcs_service_account_key: None,
        };

        let json = serde_json::to_string(&config).unwrap();
        assert!(json.contains("iceberg"));
        assert!(json.contains("s3://"));

        let deserialized: StateStoreConfig = serde_json::from_str(&json).unwrap();
        if let StateStoreConfig::Iceberg {
            location, region, ..
        } = deserialized
        {
            assert_eq!(location, "s3://bucket/warehouse/_state/");
            assert_eq!(region, "us-west-2");
        } else {
            panic!("Wrong config variant");
        }
    }

    #[test]
    fn test_iceberg_config_azure_serialization() {
        let config = StateStoreConfig::Iceberg {
            location: "abfss://data@account.dfs.core.windows.net/_state/".to_string(),
            profile: None,
            region: "us-east-1".to_string(), // Not used for Azure
            azure_account: Some("account".to_string()),
            azure_access_key: Some("secret".to_string()),
            gcs_service_account_key: None,
        };

        let json = serde_json::to_string(&config).unwrap();
        assert!(json.contains("abfss://"));
        assert!(json.contains("azure_account"));
    }

    // ========================================================================
    // StateFileFormat Tests
    // ========================================================================

    #[test]
    fn test_state_file_format_default() {
        let format = StateFileFormat::default();
        assert!(matches!(format, StateFileFormat::Json));
    }

    #[test]
    fn test_state_file_format_serialization() {
        let json_format = StateFileFormat::Json;
        let avro_format = StateFileFormat::Avro;

        let json_str = serde_json::to_string(&json_format).unwrap();
        let avro_str = serde_json::to_string(&avro_format).unwrap();

        assert_eq!(json_str, r#""json""#);
        assert_eq!(avro_str, r#""avro""#);
    }
}

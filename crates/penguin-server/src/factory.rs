//! Server factory for creating PenguinServer instances
//!
//! This module provides the `ServerFactory` for constructing fully-configured
//! `PenguinServer` instances based on configuration or builder patterns.
//!
//! # Architecture
//!
//! ```text
//! ┌─────────────────────────────────────────────────────────────────┐
//! │                        ServerFactory                             │
//! │                                                                  │
//! │  ┌──────────────┐    ┌──────────────┐    ┌──────────────┐       │
//! │  │   Config     │───▶│   Factory    │───▶│   Server     │       │
//! │  └──────────────┘    └──────────────┘    └──────────────┘       │
//! │                            │                    │                │
//! │                            ▼                    ▼                │
//! │                    ┌──────────────┐    ┌──────────────┐         │
//! │                    │  Components  │    │   AppState   │         │
//! │                    │  - Catalog   │    │   - Router   │         │
//! │                    │  - FileIO    │    │   - Handlers │         │
//! │                    │  - Query     │    └──────────────┘         │
//! │                    │  - Discovery │                              │
//! │                    └──────────────┘                              │
//! └─────────────────────────────────────────────────────────────────┘
//! ```
//!
//! # Examples
//!
//! ## From Configuration File
//!
//! ```rust,ignore
//! use penguin_server::ServerFactory;
//!
//! let server = ServerFactory::from_config_file("config.yaml").await?;
//! server.serve(addr).await?;
//! ```
//!
//! ## Using Builder Pattern
//!
//! ```rust,ignore
//! use penguin_server::{ServerFactory, ServerConfig};
//! use penguin_catalog::memory::MemoryCatalog;
//!
//! let server = ServerFactory::builder()
//!     .with_memory_catalog()
//!     .with_local_storage("/tmp/warehouse")
//!     .with_rest_catalog_enabled(true)
//!     .with_sql_endpoint_enabled(true)
//!     .with_auto_discover(true)
//!     .build()
//!     .await?;
//! ```

use std::sync::Arc;

use anyhow::{Context, Result};
use penguin_catalog::{
    glue::{GlueCatalogConfig, GlueCatalogFactory},
    memory::MemoryCatalog,
    Catalog, CatalogConfig, StateBackedCatalog, StateStoreFactory, TableDiscoveryService,
};
use penguin_query::QueryEngine;
use penguin_storage::{FileIO, FileIOConfig};
use tracing::{error, info, warn};

use crate::{
    config::{Config, ServerConfig},
    server::PenguinServer,
};

// ============================================================================
// Server Factory
// ============================================================================

/// Factory for creating `PenguinServer` instances.
///
/// The `ServerFactory` provides multiple ways to construct a server:
/// - From a configuration file
/// - From a `Config` struct
/// - Using a builder pattern for programmatic configuration
pub struct ServerFactory;

impl ServerFactory {
    /// Create a server from a configuration file.
    ///
    /// # Arguments
    ///
    /// * `path` - Path to the YAML configuration file
    ///
    /// # Example
    ///
    /// ```rust,ignore
    /// let server = ServerFactory::from_config_file("config.yaml").await?;
    /// ```
    pub async fn from_config_file(path: &str) -> Result<PenguinServer> {
        let config = Config::from_file(path)
            .with_context(|| format!("Failed to load config from {}", path))?;
        Self::from_config(config).await
    }

    /// Create a server from a `Config` struct.
    ///
    /// # Arguments
    ///
    /// * `config` - Server configuration
    pub async fn from_config(config: Config) -> Result<PenguinServer> {
        info!("Initializing Penguin Server components...");

        // Create file I/O for storage operations FIRST (needed by some catalogs)
        let file_io = Self::create_file_io(&config.storage)?;
        info!("Initialized storage: {:?}", config.storage);

        // Create catalog based on configuration (may need file_io)
        let catalog =
            Self::create_catalog(&config.catalog, &config.server, file_io.clone()).await?;
        info!("Initialized catalog: {:?}", config.catalog);

        // Create query engine with FileIO for data access
        let query_engine = Arc::new(QueryEngine::new(catalog.clone(), file_io.clone()));
        info!("Initialized query engine");

        // Create discovery service with optional namespace filter
        let discovery_service = Arc::new(TableDiscoveryService::with_namespace_filter(
            file_io.clone(),
            catalog.clone(),
            config.server.warehouse_path.clone(),
            config.server.auto_discover_namespaces.clone(),
        ));

        // Initialize server state
        let server =
            Self::initialize_server(catalog, query_engine, file_io, discovery_service, config)
                .await?;

        Ok(server)
    }

    /// Create a builder for programmatic server configuration.
    pub fn builder() -> ServerFactoryBuilder {
        ServerFactoryBuilder::new()
    }

    /// Create a server with default configuration.
    ///
    /// Uses in-memory catalog and local file storage at
    /// `/tmp/penguin-warehouse`.
    pub async fn default_server() -> Result<PenguinServer> {
        Self::from_config(Config::default_config()).await
    }

    // ========================================================================
    // Internal Factory Methods
    // ========================================================================

    /// Create a catalog instance based on configuration.
    async fn create_catalog(
        catalog_config: &CatalogConfig,
        server_config: &ServerConfig,
        file_io: Arc<FileIO>,
    ) -> Result<Arc<dyn Catalog>> {
        match catalog_config {
            CatalogConfig::Memory => {
                info!("Creating in-memory catalog");
                Ok(Arc::new(MemoryCatalog::with_warehouse(
                    server_config.warehouse_path.clone(),
                )))
            }
            CatalogConfig::Rest {
                uri,
                credential: _,
                warehouse,
            } => {
                // REST catalog is a CLIENT that connects to an external REST catalog server
                // It does NOT implement the full Catalog trait - it's meant for proxy mode
                // where Penguin forwards requests to another catalog.
                //
                // For standalone Penguin deployments, use:
                // - `memory` for testing/development
                // - `glue` for AWS deployments with Glue as the catalog
                // - `statestore` for pure StateStore-backed catalog (PostgreSQL, Iceberg files,
                //   etc.)
                info!(
                    "REST catalog client configured at: {} (warehouse: {:?})",
                    uri, warehouse
                );
                warn!("╔══════════════════════════════════════════════════════════════════════════════╗");
                warn!("║  ⚠️  REST CATALOG TYPE IS FOR PROXY MODE ONLY                                 ║");
                warn!("╠══════════════════════════════════════════════════════════════════════════════╣");
                warn!("║  The 'rest' catalog type creates a CLIENT to an external REST catalog.      ║");
                warn!("║  It is NOT a standalone catalog implementation.                              ║");
                warn!("║                                                                              ║");
                warn!("║  For standalone Penguin deployments, use one of:                            ║");
                warn!("║                                                                              ║");
                warn!("║    catalog:                                                                  ║");
                warn!("║      type: memory                    # In-memory (dev/testing)              ║");
                warn!("║                                                                              ║");
                warn!("║    catalog:                                                                  ║");
                warn!("║      type: glue                      # AWS Glue Data Catalog                ║");
                warn!("║      region: us-east-1                                                      ║");
                warn!("║      warehouse: s3://bucket/path                                            ║");
                warn!("║                                                                              ║");
                warn!("║    catalog:                                                                  ║");
                warn!("║      type: statestore                # Pure StateStore-backed               ║");
                warn!("║      warehouse: s3://bucket/path                                            ║");
                warn!("║      state_store:                                                           ║");
                warn!("║        type: sql                                                            ║");
                warn!("║        uri: postgresql://user:pass@host/db                                  ║");
                warn!("║                                                                              ║");
                warn!("╚══════════════════════════════════════════════════════════════════════════════╝");
                Err(anyhow::anyhow!(
                    "REST catalog type is for proxy mode (connecting to external REST catalogs). \
                    For standalone Penguin, use 'memory', 'glue', or 'statestore' catalog types."
                ))
            }
            CatalogConfig::Sql { uri, warehouse } => {
                // SQL catalog in Iceberg typically refers to JDBC-style catalog (like Hive
                // Metastore). In Penguin, we recommend using StateStore with
                // SQL backend instead.
                //
                // This provides a migration path: CatalogConfig::Sql is rewritten to use
                // StateBackedCatalog with PostgreSQL StateStore.
                info!(
                    "SQL catalog configured at: {} (warehouse: {})",
                    uri, warehouse
                );
                info!("Creating StateBackedCatalog with PostgreSQL state store");

                let state_store_config = penguin_catalog::StateStoreConfig::Sql {
                    uri: uri.clone(),
                    pool_size: 10,
                    schema: "penguin_catalog".to_string(),
                };

                let state_store = StateStoreFactory::create(state_store_config)
                    .await
                    .map_err(|e| anyhow::anyhow!("Failed to create SQL state store: {}", e))?;

                let catalog = StateBackedCatalog::from_boxed(state_store, warehouse.clone());
                info!("Successfully created StateBackedCatalog with PostgreSQL backend");

                Ok(Arc::new(catalog))
            }
            CatalogConfig::Glue {
                region,
                catalog_id,
                warehouse,
                profile,
                auto_discover,
                state_store,
            } => {
                info!("Creating AWS Glue catalog - region: {}, catalog_id: {:?}, warehouse: {}, auto_discover: {}, state_store: {:?}", 
                    region, catalog_id, warehouse, auto_discover, state_store.as_ref().map(|_| "configured"));

                let mut config_builder = GlueCatalogConfig::builder()
                    .region(region.clone())
                    .warehouse(warehouse.clone());

                if let Some(id) = catalog_id {
                    config_builder = config_builder.catalog_id(id.clone());
                }

                if let Some(prof) = profile {
                    config_builder = config_builder.profile(prof.clone());
                }

                let glue_config = config_builder
                    .build()
                    .map_err(|e| anyhow::anyhow!("Failed to build Glue config: {}", e))?;

                // Create the catalog with FileIO and optionally StateStore
                let catalog = if let Some(store_config) = state_store {
                    info!("Creating Glue catalog with StateStore for persistent branch state");
                    let state_store = StateStoreFactory::create(store_config.clone())
                        .await
                        .map_err(|e| anyhow::anyhow!("Failed to create state store: {}", e))?;

                    GlueCatalogFactory::new()
                        .create_with_file_io_and_state_store(
                            glue_config,
                            file_io,
                            Arc::from(state_store),
                        )
                        .await
                        .map_err(|e| {
                            anyhow::anyhow!("Failed to create Glue catalog with state store: {}", e)
                        })?
                } else {
                    // ⚠️ LOUD WARNING: No persistent state store configured!
                    warn!("╔══════════════════════════════════════════════════════════════════════════════╗");
                    warn!("║  ⚠️  WARNING: GLUE CATALOG WITHOUT PERSISTENT STATE STORE                    ║");
                    warn!("╠══════════════════════════════════════════════════════════════════════════════╣");
                    warn!("║  Branch and tag state will be stored IN-MEMORY ONLY!                        ║");
                    warn!("║  ALL BRANCHES AND TAGS WILL BE LOST when the server restarts!               ║");
                    warn!("║                                                                              ║");
                    warn!("║  To persist state, configure a state_store in your config.yaml:             ║");
                    warn!("║                                                                              ║");
                    warn!("║    catalog:                                                                  ║");
                    warn!("║      type: glue                                                              ║");
                    warn!("║      state_store:                                                            ║");
                    warn!("║        type: sql  # PostgreSQL recommended                                   ║");
                    warn!("║        uri: postgresql://user:pass@host/db                                   ║");
                    warn!("║                                                                              ║");
                    warn!("║  Or use Iceberg for serverless state persistence:                           ║");
                    warn!("║                                                                              ║");
                    warn!("║    catalog:                                                                  ║");
                    warn!("║      type: glue                                                              ║");
                    warn!("║      state_store:                                                            ║");
                    warn!("║        type: iceberg                                                         ║");
                    warn!("║        location: s3://your-bucket/warehouse/_penguin_state/                 ║");
                    warn!("║                                                                              ║");
                    warn!("╚══════════════════════════════════════════════════════════════════════════════╝");

                    GlueCatalogFactory::new()
                        .create_with_file_io(glue_config, file_io)
                        .await
                        .map_err(|e| anyhow::anyhow!("Failed to create Glue catalog: {}", e))?
                };

                Ok(Arc::new(catalog))
            }
            CatalogConfig::StateBacked {
                state_store,
                warehouse,
            } => {
                // StateBackedCatalog is a catalog that stores all metadata in a StateStore.
                // This is the recommended catalog type for production without an external
                // catalog.
                //
                // Supported state stores:
                // - SQL (PostgreSQL) - traditional RDBMS, best for multi-server deployments
                // - Iceberg - serverless JSON files in your data lake (S3/Azure/GCS)
                // - Memory - in-memory only (development/testing)
                // - DynamoDB - AWS serverless (planned)
                // - CosmosDB - Azure serverless (planned)
                info!(
                    "Creating StateBackedCatalog - warehouse: {}, state_store: {:?}",
                    warehouse, state_store
                );

                let state_store_instance = StateStoreFactory::create(state_store.clone())
                    .await
                    .map_err(|e| anyhow::anyhow!("Failed to create state store: {}", e))?;

                let catalog =
                    StateBackedCatalog::from_boxed(state_store_instance, warehouse.clone());
                info!(
                    "Successfully created StateBackedCatalog with {} backend",
                    catalog.store_type()
                );

                Ok(Arc::new(catalog))
            }
        }
    }

    /// Create a FileIO instance based on configuration.
    fn create_file_io(config: &FileIOConfig) -> Result<Arc<FileIO>> {
        let file_io =
            FileIO::from_config(config.clone()).context("Failed to initialize file I/O")?;
        Ok(Arc::new(file_io))
    }

    /// Initialize server with all components.
    async fn initialize_server(
        catalog: Arc<dyn Catalog>,
        query_engine: Arc<QueryEngine>,
        file_io: Arc<FileIO>,
        discovery_service: Arc<TableDiscoveryService>,
        config: Config,
    ) -> Result<PenguinServer> {
        // Load previous state if configured
        if let Some(ref state_file) = config.server.state_file {
            match discovery_service.load_state(state_file).await {
                Ok(_) => info!("Loaded catalog state from {}", state_file),
                Err(e) => warn!("Failed to load catalog state: {}", e),
            }
        }

        let is_glue: bool = matches!(&config.catalog, CatalogConfig::Glue { .. });

        // Auto-discover tables on startup
        // - For Glue: Skip S3 discovery (Glue is the source of truth) unless explicitly
        //   enabled
        // - For Memory/other: Scan S3 to find and register Iceberg tables
        let should_discover = match &config.catalog {
            CatalogConfig::Glue { auto_discover, .. } => {
                *auto_discover && config.server.auto_discover_tables
            }
            _ => config.server.auto_discover_tables,
        };

        if should_discover {
            info!("Starting auto-discovery of Iceberg tables from storage...");
            match discovery_service.sync().await {
                Ok(result) => {
                    info!("Auto-discovery complete: {}", result);
                }
                Err(e) => error!("Auto-discovery failed: {}", e),
            }

            // Save state after sync
            if let Some(ref state_file) = config.server.state_file {
                if let Err(e) = discovery_service.save_state(state_file).await {
                    warn!("Failed to save catalog state: {}", e);
                }
            }
        }

        // Always refresh the query engine catalog at startup
        // This loads namespaces and tables from the catalog into DataFusion for SQL
        // queries
        // - For Glue: Loads from AWS Glue Data Catalog
        // - For Memory: Loads tables registered via auto-discovery or programmatically
        let catalog_source = if is_glue { "Glue" } else { "Memory catalog" };
        info!(
            "Refreshing query engine catalog from {} for SQL support...",
            catalog_source
        );
        match query_engine.refresh_catalog().await {
            Ok(_) => {
                // Log what was loaded
                let namespaces = catalog.list_namespaces(None).await.unwrap_or_default();
                let mut total_tables = 0;
                for ns in &namespaces {
                    if let Ok(tables) = catalog.list_tables(ns).await {
                        total_tables += tables.len();
                    }
                }
                info!(
                    "Query engine catalog ready: {} namespaces, {} tables available for SQL",
                    namespaces.len(),
                    total_tables
                );
            }
            Err(e) => {
                warn!("Failed to refresh query engine catalog: {}", e);
            }
        }

        Ok(PenguinServer {
            catalog,
            query_engine,
            file_io,
            discovery_service,
            config,
        })
    }
}

// ============================================================================
// Server Factory Builder
// ============================================================================

/// Builder for creating `PenguinServer` with programmatic configuration.
///
/// # Example
///
/// ```rust,ignore
/// let server = ServerFactoryBuilder::new()
///     .with_memory_catalog()
///     .with_local_storage("/data/warehouse")
///     .with_warehouse_path("/data/warehouse")
///     .with_rest_catalog_enabled(true)
///     .with_sql_endpoint_enabled(true)
///     .with_auto_discover(true)
///     .with_sync_interval(300) // 5 minutes
///     .build()
///     .await?;
/// ```
#[derive(Debug, Clone)]
pub struct ServerFactoryBuilder {
    catalog_config: CatalogConfig,
    storage_config: FileIOConfig,
    server_config: ServerConfig,
}

impl Default for ServerFactoryBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl ServerFactoryBuilder {
    /// Create a new builder with default settings.
    pub fn new() -> Self {
        Self {
            catalog_config: CatalogConfig::Memory,
            storage_config: FileIOConfig::Local {
                root: "/tmp/penguin-warehouse".to_string(),
            },
            server_config: ServerConfig::default(),
        }
    }

    // ========================================================================
    // Catalog Configuration
    // ========================================================================

    /// Use an in-memory catalog.
    pub fn with_memory_catalog(mut self) -> Self {
        self.catalog_config = CatalogConfig::Memory;
        self
    }

    /// Use a REST catalog.
    pub fn with_rest_catalog(mut self, uri: impl Into<String>) -> Self {
        self.catalog_config = CatalogConfig::Rest {
            uri: uri.into(),
            credential: None,
            warehouse: None,
        };
        self
    }

    /// Set the catalog configuration directly.
    pub fn with_catalog_config(mut self, config: CatalogConfig) -> Self {
        self.catalog_config = config;
        self
    }

    // ========================================================================
    // Storage Configuration
    // ========================================================================

    /// Use local file storage.
    pub fn with_local_storage(mut self, root: impl Into<String>) -> Self {
        self.storage_config = FileIOConfig::Local { root: root.into() };
        self
    }

    /// Use S3 storage.
    pub fn with_s3_storage(mut self, bucket: impl Into<String>, region: impl Into<String>) -> Self {
        self.storage_config = FileIOConfig::S3 {
            bucket: bucket.into(),
            region: region.into(),
            access_key_id: None,
            secret_access_key: None,
            profile: None,
        };
        self
    }

    /// Set the storage configuration directly.
    pub fn with_storage_config(mut self, config: FileIOConfig) -> Self {
        self.storage_config = config;
        self
    }

    // ========================================================================
    // Server Configuration
    // ========================================================================

    /// Set the warehouse path.
    pub fn with_warehouse_path(mut self, path: impl Into<String>) -> Self {
        self.server_config.warehouse_path = path.into();
        self
    }

    /// Enable or disable the REST catalog API.
    pub fn with_rest_catalog_enabled(mut self, enabled: bool) -> Self {
        self.server_config.enable_rest_catalog = enabled;
        self
    }

    /// Enable or disable the SQL query endpoint.
    pub fn with_sql_endpoint_enabled(mut self, enabled: bool) -> Self {
        self.server_config.enable_sql_endpoint = enabled;
        self
    }

    /// Enable or disable auto-discovery of tables on startup.
    pub fn with_auto_discover(mut self, enabled: bool) -> Self {
        self.server_config.auto_discover_tables = enabled;
        self
    }

    /// Set the sync interval in seconds for periodic table discovery.
    pub fn with_sync_interval(mut self, seconds: u64) -> Self {
        self.server_config.sync_interval_secs = Some(seconds);
        self
    }

    /// Disable periodic sync.
    pub fn without_sync(mut self) -> Self {
        self.server_config.sync_interval_secs = None;
        self
    }

    /// Set the state file path for persisting catalog state.
    pub fn with_state_file(mut self, path: impl Into<String>) -> Self {
        self.server_config.state_file = Some(path.into());
        self
    }

    /// Set the server configuration directly.
    pub fn with_server_config(mut self, config: ServerConfig) -> Self {
        self.server_config = config;
        self
    }

    // ========================================================================
    // Build
    // ========================================================================

    /// Build the configuration without creating the server.
    pub fn build_config(self) -> Config {
        Config {
            catalog: self.catalog_config,
            storage: self.storage_config,
            server: self.server_config,
            auth: crate::config::AuthConfig::default(),
        }
    }

    /// Build and create the `PenguinServer`.
    pub async fn build(self) -> Result<PenguinServer> {
        let config = self.build_config();
        ServerFactory::from_config(config).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_builder_defaults() {
        let builder = ServerFactoryBuilder::new();
        let config = builder.build_config();

        assert!(matches!(config.catalog, CatalogConfig::Memory));
        assert!(config.server.auto_discover_tables);
        assert!(config.server.enable_rest_catalog);
    }

    #[test]
    fn test_builder_with_memory_catalog() {
        let config = ServerFactoryBuilder::new()
            .with_memory_catalog()
            .with_warehouse_path("/data/warehouse")
            .build_config();

        assert!(matches!(config.catalog, CatalogConfig::Memory));
        assert_eq!(config.server.warehouse_path, "/data/warehouse");
    }

    #[test]
    fn test_builder_with_local_storage() {
        let config = ServerFactoryBuilder::new()
            .with_local_storage("/data/iceberg")
            .build_config();

        match config.storage {
            FileIOConfig::Local { root } => assert_eq!(root, "/data/iceberg"),
            _ => panic!("Expected local storage"),
        }
    }

    #[test]
    fn test_builder_with_s3_storage() {
        let config = ServerFactoryBuilder::new()
            .with_s3_storage("my-bucket", "us-east-1")
            .build_config();

        match config.storage {
            FileIOConfig::S3 { bucket, region, .. } => {
                assert_eq!(bucket, "my-bucket");
                assert_eq!(region, "us-east-1");
            }
            _ => panic!("Expected S3 storage"),
        }
    }

    #[test]
    fn test_builder_server_config() {
        let config = ServerFactoryBuilder::new()
            .with_rest_catalog_enabled(true)
            .with_sql_endpoint_enabled(false)
            .with_auto_discover(false)
            .with_sync_interval(300)
            .with_state_file("/tmp/state.json")
            .build_config();

        assert!(config.server.enable_rest_catalog);
        assert!(!config.server.enable_sql_endpoint);
        assert!(!config.server.auto_discover_tables);
        assert_eq!(config.server.sync_interval_secs, Some(300));
        assert_eq!(
            config.server.state_file,
            Some("/tmp/state.json".to_string())
        );
    }

    #[test]
    fn test_builder_without_sync() {
        let config = ServerFactoryBuilder::new()
            .with_sync_interval(60)
            .without_sync()
            .build_config();

        assert!(config.server.sync_interval_secs.is_none());
    }
}

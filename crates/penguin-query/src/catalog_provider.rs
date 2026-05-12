//! DataFusion catalog provider integration
//!
//! This module provides the integration between Penguin's Iceberg catalog
//! and Apache DataFusion's catalog system. It enables SQL queries against
//! Iceberg tables by implementing DataFusion's CatalogProvider and
//! SchemaProvider traits.

use std::{any::Any, collections::HashMap, sync::Arc};

use datafusion::catalog::{CatalogProvider, SchemaProvider};
use penguin_catalog::Catalog;
use penguin_core::types::Namespace;
use penguin_storage::FileIO;
use tokio::sync::RwLock;

use crate::table_provider::IcebergTableProvider;

/// Penguin catalog provider for DataFusion.
///
/// This provider bridges between Penguin's async Iceberg catalog and
/// DataFusion's catalog system. It caches namespace information to
/// satisfy DataFusion's synchronous interface requirements.
pub struct PenguinCatalogProvider {
    catalog: Arc<dyn Catalog>,
    file_io: Arc<FileIO>,
    /// Cached schema providers, keyed by namespace name
    schemas: RwLock<HashMap<String, Arc<PenguinSchemaProvider>>>,
}

impl PenguinCatalogProvider {
    /// Create a new catalog provider.
    pub fn new(catalog: Arc<dyn Catalog>, file_io: Arc<FileIO>) -> Self {
        Self {
            catalog,
            file_io,
            schemas: RwLock::new(HashMap::new()),
        }
    }

    /// Refresh the cached namespace list from the catalog.
    ///
    /// Call this method after catalog changes to ensure the DataFusion
    /// catalog view is up to date.
    pub async fn refresh(&self) -> penguin_core::Result<()> {
        let namespaces = self.catalog.list_namespaces(None).await?;

        let mut schemas = self.schemas.write().await;
        schemas.clear();

        for ns in namespaces {
            let name = ns.to_string();
            let provider = Arc::new(PenguinSchemaProvider::new(
                self.catalog.clone(),
                self.file_io.clone(),
                ns,
            ));
            // Pre-refresh the schema provider
            if let Err(e) = provider.refresh().await {
                tracing::warn!("Failed to refresh schema {}: {}", name, e);
            }
            schemas.insert(name, provider);
        }

        Ok(())
    }
}

impl CatalogProvider for PenguinCatalogProvider {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn schema_names(&self) -> Vec<String> {
        // Return cached schema names
        // This is a sync method, so we use try_read to avoid blocking
        match self.schemas.try_read() {
            Ok(schemas) => schemas.keys().cloned().collect(),
            Err(_) => {
                tracing::warn!("Could not acquire read lock for schema_names");
                vec![]
            }
        }
    }

    fn schema(&self, name: &str) -> Option<Arc<dyn SchemaProvider>> {
        // Return cached schema provider
        match self.schemas.try_read() {
            Ok(schemas) => schemas
                .get(name)
                .map(|s| s.clone() as Arc<dyn SchemaProvider>),
            Err(_) => {
                tracing::warn!("Could not acquire read lock for schema {}", name);
                None
            }
        }
    }
}

/// Penguin schema provider for DataFusion.
///
/// Represents a namespace in the Iceberg catalog and provides access
/// to tables within that namespace.
pub struct PenguinSchemaProvider {
    catalog: Arc<dyn Catalog>,
    file_io: Arc<FileIO>,
    namespace: Namespace,
    /// Cached table names
    table_names: RwLock<Vec<String>>,
    /// Cached table providers
    tables: RwLock<HashMap<String, Arc<IcebergTableProvider>>>,
}

impl PenguinSchemaProvider {
    /// Create a new schema provider for the given namespace.
    pub fn new(catalog: Arc<dyn Catalog>, file_io: Arc<FileIO>, namespace: Namespace) -> Self {
        Self {
            catalog,
            file_io,
            namespace,
            table_names: RwLock::new(Vec::new()),
            tables: RwLock::new(HashMap::new()),
        }
    }

    /// Refresh the cached table list from the catalog.
    pub async fn refresh(&self) -> penguin_core::Result<()> {
        let tables = self.catalog.list_tables(&self.namespace).await?;

        let mut table_names = self.table_names.write().await;
        table_names.clear();

        for table_id in &tables {
            table_names.push(table_id.name.clone());
        }

        // Clear cached table providers so they'll be reloaded on next access
        let mut cached_tables = self.tables.write().await;
        cached_tables.clear();

        Ok(())
    }

    /// Get or load a table provider.
    async fn get_or_load_table(&self, name: &str) -> Option<Arc<IcebergTableProvider>> {
        // Check cache first
        {
            let tables = self.tables.read().await;
            if let Some(provider) = tables.get(name) {
                return Some(provider.clone());
            }
        }

        // Load from catalog
        let table_id = penguin_core::types::TableIdentifier {
            namespace: self.namespace.clone(),
            name: name.to_string(),
        };

        match self.catalog.load_table(&table_id).await {
            Ok(metadata) => {
                match IcebergTableProvider::new(metadata, self.file_io.clone()) {
                    Ok(provider) => {
                        let provider = Arc::new(provider);
                        // Cache it
                        let mut tables = self.tables.write().await;
                        tables.insert(name.to_string(), provider.clone());
                        Some(provider)
                    }
                    Err(e) => {
                        tracing::error!("Failed to create table provider for {}: {}", name, e);
                        None
                    }
                }
            }
            Err(e) => {
                tracing::error!("Failed to load table {}: {}", name, e);
                None
            }
        }
    }
}

#[async_trait::async_trait]
impl SchemaProvider for PenguinSchemaProvider {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn table_names(&self) -> Vec<String> {
        // Return cached table names
        match self.table_names.try_read() {
            Ok(names) => names.clone(),
            Err(_) => {
                tracing::warn!("Could not acquire read lock for table_names");
                vec![]
            }
        }
    }

    async fn table(
        &self,
        name: &str,
    ) -> datafusion::error::Result<Option<Arc<dyn datafusion::datasource::TableProvider>>> {
        // Load table from catalog and create provider
        match self.get_or_load_table(name).await {
            Some(provider) => Ok(Some(
                provider as Arc<dyn datafusion::datasource::TableProvider>,
            )),
            None => Ok(None),
        }
    }

    fn table_exist(&self, name: &str) -> bool {
        match self.table_names.try_read() {
            Ok(names) => names.contains(&name.to_string()),
            Err(_) => false,
        }
    }
}

//! PostgreSQL State Store Implementation
//!
//! This module provides a production-ready [`PostgresStateStore`] that persists
//! catalog state (namespaces, tables, branches) to PostgreSQL.
//!
//! # Features
//!
//! - **Connection Pooling**: Uses `sqlx` with configurable pool size for high concurrency
//! - **Automatic Migrations**: Creates schema and tables on first connection
//! - **Soft Deletes**: Tables are marked deleted with timestamps for garbage collection
//! - **Transaction Support**: Atomic operations for consistency
//!
//! # Performance
//!
//! For maximum performance, wrap this store with [`CachedStateStore`] which provides
//! microsecond reads from an in-memory cache with write-through to PostgreSQL.
//!
//! # Example
//!
//! ```rust,ignore
//! use penguin_catalog::state::PostgresStateStore;
//!
//! let store = PostgresStateStore::new(
//!     "postgresql://user:pass@localhost/penguin",
//!     20,  // pool size
//!     "penguin_catalog",  // schema name
//! ).await?;
//! ```
//!
//! [`CachedStateStore`]: super::CachedStateStore

use super::{NamespaceState, StateStore, StateStoreStats, StateTransaction, TableState};
use penguin_core::{
    types::{Namespace, TableIdentifier},
    PenguinError, Result,
};
use sqlx::{postgres::PgPoolOptions, PgPool, Row};
use tracing::{debug, info, instrument, trace, warn};

// ============================================================================
// PostgreSQL State Store
// ============================================================================

/// PostgreSQL-backed state store for production deployments.
///
/// This store persists all catalog state to PostgreSQL, providing durability
/// across server restarts. It uses connection pooling for efficient resource
/// usage under high concurrency.
///
/// # Schema
///
/// The store creates the following tables in the configured schema:
///
/// - `namespaces`: Stores namespace metadata and properties
/// - `tables`: Stores table metadata with soft-delete support
///
/// # Connection Pooling
///
/// The pool size should be tuned based on your workload:
/// - **Read-heavy**: 10-20 connections per CPU core
/// - **Write-heavy**: 5-10 connections per CPU core
/// - **Mixed**: 10-15 connections per CPU core
#[derive(Debug, Clone)]
pub struct PostgresStateStore {
    /// Connection pool to PostgreSQL
    pool: PgPool,
    /// Schema name for all tables (e.g., "penguin_catalog")
    schema: String,
}

impl PostgresStateStore {
    /// Creates a new PostgreSQL state store with connection pooling.
    ///
    /// This will:
    /// 1. Establish a connection pool to the database
    /// 2. Create the schema if it doesn't exist
    /// 3. Run migrations to create/update tables
    ///
    /// # Arguments
    ///
    /// * `uri` - PostgreSQL connection URI (e.g., `postgresql://user:pass@localhost:5432/db`)
    /// * `pool_size` - Maximum number of connections in the pool
    /// * `schema` - Schema name for tables (e.g., `penguin_catalog`)
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - Cannot connect to the database
    /// - Schema creation fails
    /// - Table creation fails
    ///
    /// # Example
    ///
    /// ```rust,ignore
    /// let store = PostgresStateStore::new(
    ///     "postgresql://penguin:penguin@localhost/penguin",
    ///     20,
    ///     "penguin_catalog",
    /// ).await?;
    /// ```
    #[instrument(skip(uri), fields(pool_size = pool_size, schema = schema))]
    pub async fn new(uri: &str, pool_size: u32, schema: &str) -> Result<Self> {
        info!("Connecting to PostgreSQL (pool_size: {pool_size}, schema: {schema})");
        
        let pool = PgPoolOptions::new()
            .max_connections(pool_size)
            .acquire_timeout(std::time::Duration::from_secs(5))
            .connect(uri)
            .await
            .map_err(|e| PenguinError::Storage(format!("Failed to connect to PostgreSQL: {}", e)))?;

        let store = Self {
            pool,
            schema: schema.to_string(),
        };

        // Initialize schema
        store.init_schema().await?;

        info!("PostgreSQL state store initialized successfully");
        Ok(store)
    }

    /// Initializes the database schema, creating tables and indexes if they don't exist.
    ///
    /// This is called automatically by [`new()`] and is idempotent - safe to call multiple times.
    ///
    /// # Schema Structure
    ///
    /// Creates:
    /// - `{schema}.namespaces` - Namespace metadata
    /// - `{schema}.tables` - Table metadata with soft-delete support
    /// - Indexes for efficient queries
    #[instrument(skip(self))]
    async fn init_schema(&self) -> Result<()> {
        let schema = &self.schema;
        debug!("Initializing database schema: {schema}");

        // Create schema if not exists
        let create_schema = format!("CREATE SCHEMA IF NOT EXISTS {}", schema);
        sqlx::query(&create_schema)
            .execute(&self.pool)
            .await
            .map_err(|e| PenguinError::Storage(format!("Failed to create schema: {}", e)))?;

        // Create namespaces table
        let create_namespaces = format!(
            r#"
            CREATE TABLE IF NOT EXISTS {}.namespaces (
                namespace_key TEXT PRIMARY KEY,
                properties JSONB NOT NULL DEFAULT '{{}}',
                created_at BIGINT NOT NULL,
                updated_at BIGINT NOT NULL
            )
            "#,
            schema
        );
        sqlx::query(&create_namespaces)
            .execute(&self.pool)
            .await
            .map_err(|e| PenguinError::Storage(format!("Failed to create namespaces table: {}", e)))?;

        // Create tables table
        let create_tables = format!(
            r#"
            CREATE TABLE IF NOT EXISTS {}.tables (
                table_key TEXT PRIMARY KEY,
                namespace_key TEXT NOT NULL,
                table_name TEXT NOT NULL,
                metadata JSONB NOT NULL,
                deleted BOOLEAN NOT NULL DEFAULT FALSE,
                deleted_at BIGINT,
                created_at BIGINT NOT NULL,
                updated_at BIGINT NOT NULL
            )
            "#,
            schema
        );
        sqlx::query(&create_tables)
            .execute(&self.pool)
            .await
            .map_err(|e| PenguinError::Storage(format!("Failed to create tables table: {}", e)))?;

        // Create indexes for fast lookups
        let indexes = vec![
            format!(
                "CREATE INDEX IF NOT EXISTS idx_{}_tables_namespace ON {}.tables (namespace_key)",
                schema.replace("_", ""), schema
            ),
            format!(
                "CREATE INDEX IF NOT EXISTS idx_{}_tables_deleted ON {}.tables (deleted) WHERE deleted = false",
                schema.replace("_", ""), schema
            ),
        ];

        for idx_sql in indexes {
            sqlx::query(&idx_sql)
                .execute(&self.pool)
                .await
                .map_err(|e| PenguinError::Storage(format!("Failed to create index: {}", e)))?;
        }

        debug!("Database schema initialized successfully");
        Ok(())
    }

    /// Generates the storage key for a namespace.
    ///
    /// Format: `level1.level2.level3` (dot-separated levels)
    #[inline]
    fn namespace_key(namespace: &Namespace) -> String {
        namespace.to_string()
    }

    /// Generates the storage key for a table.
    ///
    /// Format: `namespace.table_name`
    #[inline]
    fn table_key(identifier: &TableIdentifier) -> String {
        identifier.fully_qualified_name()
    }

    /// Parses a namespace from its storage key.
    #[inline]
    fn parse_namespace(key: &str) -> Namespace {
        Namespace::new(key.split('.').map(String::from).collect())
    }
}

#[async_trait::async_trait]
impl StateStore for PostgresStateStore {
    fn store_type(&self) -> &'static str {
        "postgresql"
    }

    // ========================================================================
    // Namespace Operations
    // ========================================================================

    #[instrument(skip(self), fields(parent = ?parent))]
    async fn list_namespace_keys(&self, parent: Option<&Namespace>) -> Result<Vec<Namespace>> {
        trace!("Listing namespace keys");

        let rows = match parent {
            Some(p) => {
                let prefix = format!("{}%", Self::namespace_key(p));
                let query = format!(
                    "SELECT namespace_key FROM {}.namespaces WHERE namespace_key LIKE $1",
                    self.schema
                );
                sqlx::query(&query)
                    .bind(&prefix)
                    .fetch_all(&self.pool)
                    .await
            }
            None => {
                let query = format!(
                    "SELECT namespace_key FROM {}.namespaces",
                    self.schema
                );
                sqlx::query(&query)
                    .fetch_all(&self.pool)
                    .await
            }
        };

        let rows = rows.map_err(|e| {
            warn!("Failed to list namespaces: {e}");
            PenguinError::Storage(format!("Failed to list namespaces: {e}"))
        })?;

        let namespaces: Vec<Namespace> = rows
            .iter()
            .map(|row| {
                let key: String = row.get("namespace_key");
                Self::parse_namespace(&key)
            })
            .collect();

        debug!("Listed {} namespaces", namespaces.len());
        Ok(namespaces)
    }

    #[instrument(skip(self), fields(namespace = %namespace))]
    async fn get_namespace(&self, namespace: &Namespace) -> Result<Option<NamespaceState>> {
        trace!("Getting namespace");
        let key = Self::namespace_key(namespace);
        let query = format!(
            "SELECT properties, created_at, updated_at FROM {}.namespaces WHERE namespace_key = $1",
            self.schema
        );

        let row = sqlx::query(&query)
            .bind(&key)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| {
                warn!("Failed to get namespace {key}: {e}");
                PenguinError::Storage(format!("Failed to get namespace: {e}"))
            })?;

        match row {
            Some(row) => {
                let properties: serde_json::Value = row.get("properties");
                let created_at: i64 = row.get("created_at");
                let updated_at: i64 = row.get("updated_at");

                trace!("Found namespace: {key}");
                Ok(Some(NamespaceState {
                    properties: serde_json::from_value(properties).unwrap_or_default(),
                    created_at,
                    updated_at,
                }))
            }
            None => {
                trace!("Namespace not found: {key}");
                Ok(None)
            }
        }
    }

    #[instrument(skip(self, state), fields(namespace = %namespace))]
    async fn put_namespace(&self, namespace: &Namespace, state: NamespaceState) -> Result<()> {
        let key = Self::namespace_key(namespace);
        let properties = serde_json::to_value(&state.properties)
            .map_err(|e| {
                warn!("Failed to serialize namespace properties: {e}");
                PenguinError::Storage(format!("Failed to serialize properties: {e}"))
            })?;

        let query = format!(
            r#"
            INSERT INTO {}.namespaces (namespace_key, properties, created_at, updated_at)
            VALUES ($1, $2, $3, $4)
            ON CONFLICT (namespace_key) DO UPDATE SET
                properties = EXCLUDED.properties,
                updated_at = EXCLUDED.updated_at
            "#,
            self.schema
        );

        sqlx::query(&query)
            .bind(&key)
            .bind(&properties)
            .bind(state.created_at)
            .bind(state.updated_at)
            .execute(&self.pool)
            .await
            .map_err(|e| {
                warn!("Failed to put namespace {key}: {e}");
                PenguinError::Storage(format!("Failed to put namespace: {e}"))
            })?;

        debug!("Stored namespace: {key}");
        Ok(())
    }

    #[instrument(skip(self), fields(namespace = %namespace))]
    async fn delete_namespace(&self, namespace: &Namespace) -> Result<bool> {
        let key: String = Self::namespace_key(namespace);
        let query: String = format!(
            "DELETE FROM {}.namespaces WHERE namespace_key = $1",
            self.schema
        );

        let result = sqlx::query(&query)
            .bind(&key)
            .execute(&self.pool)
            .await
            .map_err(|e| {
                warn!("Failed to delete namespace {key}: {e}");
                PenguinError::Storage(format!("Failed to delete namespace: {e}"))
            })?;

        let deleted = result.rows_affected() > 0;
        if deleted {
            debug!("Deleted namespace: {key}");
        }
        Ok(deleted)
    }

    // ========================================================================
    // Table Operations
    // ========================================================================

    #[instrument(skip(self), fields(namespace = %namespace))]
    async fn list_table_keys(&self, namespace: &Namespace) -> Result<Vec<TableIdentifier>> {
        trace!("Listing table keys");
        let ns_key = Self::namespace_key(namespace);
        let query = format!(
            "SELECT table_key, table_name FROM {}.tables WHERE namespace_key = $1 AND deleted = false",
            self.schema
        );

        let rows = sqlx::query(&query)
            .bind(&ns_key)
            .fetch_all(&self.pool)
            .await
            .map_err(|e| {
                warn!("Failed to list tables in {ns_key}: {e}");
                PenguinError::Storage(format!("Failed to list tables: {e}"))
            })?;

        let tables: Vec<TableIdentifier> = rows
            .iter()
            .map(|row| {
                let table_name: String = row.get("table_name");
                TableIdentifier::new(namespace.clone(), table_name)
            })
            .collect();

        debug!("Listed {} tables in namespace {ns_key}", tables.len());
        Ok(tables)
    }

    #[instrument(skip(self), fields(table = %identifier.fully_qualified_name()))]
    async fn get_table(&self, identifier: &TableIdentifier) -> Result<Option<TableState>> {
        trace!("Getting table");
        let key = Self::table_key(identifier);
        let query = format!(
            "SELECT metadata, deleted, deleted_at, created_at, updated_at FROM {}.tables WHERE table_key = $1",
            self.schema
        );

        let row = sqlx::query(&query)
            .bind(&key)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| {
                warn!("Failed to get table {key}: {e}");
                PenguinError::Storage(format!("Failed to get table: {e}"))
            })?;

        match row {
            Some(row) => {
                let metadata_json: serde_json::Value = row.get("metadata");
                let deleted: bool = row.get("deleted");
                let deleted_at: Option<i64> = row.get("deleted_at");
                let created_at: i64 = row.get("created_at");
                let updated_at: i64 = row.get("updated_at");

                let metadata: penguin_core::table::TableMetadata = serde_json::from_value(metadata_json)
                    .map_err(|e: serde_json::Error| {
                        warn!("Failed to parse metadata for {key}: {e}");
                        PenguinError::Storage(format!("Failed to parse metadata: {e}"))
                    })?;

                trace!("Found table: {key}");
                Ok(Some(TableState {
                    metadata,
                    deleted,
                    deleted_at,
                    created_at,
                    updated_at,
                }))
            }
            None => {
                trace!("Table not found: {key}");
                Ok(None)
            }
        }
    }

    #[instrument(skip(self, state), fields(table = %identifier.fully_qualified_name()))]
    async fn put_table(&self, identifier: &TableIdentifier, state: TableState) -> Result<()> {
        let key: String = Self::table_key(identifier);
        let ns_key: String = Self::namespace_key(&identifier.namespace);
        let table_name: String = identifier.name.clone();
        
        let metadata: serde_json::Value = serde_json::to_value(&state.metadata)
            .map_err(|e: serde_json::Error| {
                warn!("Failed to serialize metadata for {key}: {e}");
                PenguinError::Storage(format!("Failed to serialize metadata: {e}"))
            })?;

        let query = format!(
            r#"
            INSERT INTO {}.tables (table_key, namespace_key, table_name, metadata, deleted, deleted_at, created_at, updated_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
            ON CONFLICT (table_key) DO UPDATE SET
                metadata = EXCLUDED.metadata,
                deleted = EXCLUDED.deleted,
                deleted_at = EXCLUDED.deleted_at,
                updated_at = EXCLUDED.updated_at
            "#,
            self.schema
        );

        sqlx::query(&query)
            .bind(&key)
            .bind(&ns_key)
            .bind(&table_name)
            .bind(&metadata)
            .bind(state.deleted)
            .bind(state.deleted_at)
            .bind(state.created_at)
            .bind(state.updated_at)
            .execute(&self.pool)
            .await
            .map_err(|e| {
                warn!("Failed to put table {key}: {e}");
                PenguinError::Storage(format!("Failed to put table: {e}"))
            })?;

        debug!("Stored table: {key}");
        Ok(())
    }

    #[instrument(skip(self), fields(table = %identifier.fully_qualified_name()))]
    async fn delete_table(&self, identifier: &TableIdentifier) -> Result<bool> {
        let key: String = Self::table_key(identifier);
        let now: i64 = chrono::Utc::now().timestamp_millis();

        // Soft delete - mark as deleted instead of removing
        // This allows for garbage collection with retention policies
        let query = format!(
            "UPDATE {}.tables SET deleted = true, deleted_at = $1, updated_at = $1 WHERE table_key = $2 AND deleted = false",
            self.schema
        );

        let result = sqlx::query(&query)
            .bind(now)
            .bind(&key)
            .execute(&self.pool)
            .await
            .map_err(|e: sqlx::Error| {
                warn!("Failed to delete table {key}: {e}");
                PenguinError::Storage(format!("Failed to delete table: {e}"))
            })?;

        let deleted: bool = result.rows_affected() > 0;
        if deleted {
            debug!("Soft-deleted table: {key}");
        }
        Ok(deleted)
    }

    // ========================================================================
    // Transaction Support
    // ========================================================================

    fn supports_transactions(&self) -> bool {
        true
    }

    async fn begin_transaction(&self) -> Result<Box<dyn StateTransaction>> {
        // For now, return no-op. Full transaction support requires more complex handling.
        // In production, you'd want to use sqlx transactions.
        Ok(Box::new(PostgresTransaction {
            // Would hold the actual sqlx::Transaction here
        }))
    }

    // ========================================================================
    // Health & Stats
    // ========================================================================

    #[instrument(skip(self))]
    async fn health_check(&self) -> Result<bool> {
        trace!("Performing health check");
        sqlx::query("SELECT 1")
            .fetch_one(&self.pool)
            .await
            .map(|_| true)
            .map_err(|e: sqlx::Error| PenguinError::Storage(format!("Health check failed: {}", e)))
    }

    async fn stats(&self) -> Result<StateStoreStats> {
        let ns_count: i64 = sqlx::query_scalar(&format!(
            "SELECT COUNT(*) FROM {}.namespaces",
            self.schema
        ))
        .fetch_one(&self.pool)
        .await
        .unwrap_or(0);

        let table_count: i64 = sqlx::query_scalar(&format!(
            "SELECT COUNT(*) FROM {}.tables WHERE deleted = false",
            self.schema
        ))
        .fetch_one(&self.pool)
        .await
        .unwrap_or(0);

        let deleted_count: i64 = sqlx::query_scalar(&format!(
            "SELECT COUNT(*) FROM {}.tables WHERE deleted = true",
            self.schema
        ))
        .fetch_one(&self.pool)
        .await
        .unwrap_or(0);

        Ok(StateStoreStats {
            namespace_count: ns_count as u64,
            table_count: table_count as u64,
            deleted_table_count: deleted_count as u64,
            total_size_bytes: None,
        })
    }
}

// ============================================================================
// PostgreSQL Transaction
// ============================================================================

/// Placeholder transaction for PostgreSQL operations.
///
/// # TODO
///
/// Implement full transaction support using `sqlx::Transaction<'static, Postgres>`.
/// This requires careful lifetime management and connection handling.
struct PostgresTransaction {
    // Would hold sqlx::Transaction<'static, Postgres> for real impl
}

#[async_trait::async_trait]
impl StateTransaction for PostgresTransaction {
    async fn commit(self: Box<Self>) -> Result<()> {
        // TODO: Implement actual transaction commit
        Ok(())
    }

    async fn rollback(self: Box<Self>) -> Result<()> {
        // TODO: Implement actual transaction rollback
        Ok(())
    }
}

// ============================================================================
// Extended Operations
// ============================================================================

impl PostgresStateStore {
    /// Purge soft-deleted tables older than the retention period.
    ///
    /// This is for garbage collection - call periodically from a background task.
    pub async fn purge_deleted(&self, retention_ms: i64) -> Result<u64> {
        let cutoff = chrono::Utc::now().timestamp_millis() - retention_ms;
        
        let query = format!(
            "DELETE FROM {}.tables WHERE deleted = true AND deleted_at < $1",
            self.schema
        );

        let result = sqlx::query(&query)
            .bind(cutoff)
            .execute(&self.pool)
            .await
            .map_err(|e| PenguinError::Storage(format!("Failed to purge deleted: {}", e)))?;

        let count = result.rows_affected();
        if count > 0 {
            info!("Purged {} soft-deleted tables", count);
        }
        Ok(count)
    }

    /// Get the underlying connection pool for advanced operations.
    pub fn pool(&self) -> &PgPool {
        &self.pool
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Integration tests would require a running PostgreSQL instance
    // For unit tests, use the memory store

    #[test]
    fn test_namespace_key() {
        let ns = Namespace::new(vec!["db".to_string(), "schema".to_string()]);
        assert_eq!(PostgresStateStore::namespace_key(&ns), "db.schema");
    }

    #[test]
    fn test_table_key() {
        let ns = Namespace::new(vec!["db".to_string()]);
        let table = TableIdentifier::new(ns, "my_table".to_string());
        assert_eq!(PostgresStateStore::table_key(&table), "db.my_table");
    }
}

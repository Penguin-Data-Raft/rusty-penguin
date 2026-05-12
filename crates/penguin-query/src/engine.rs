//! Query engine implementation
//!
//! This module provides the `QueryEngine` for executing SQL queries against
//! Iceberg tables, built on Apache DataFusion.
//!
//! # Examples
//!
//! ## Basic Usage
//!
//! ```rust,ignore
//! use penguin_query::QueryEngine;
//! use penguin_catalog::memory::MemoryCatalog;
//! use std::sync::Arc;
//!
//! let catalog = Arc::new(MemoryCatalog::new());
//! let engine = QueryEngine::new(catalog);
//! let results = engine.execute_sql("SELECT * FROM my_table").await?;
//! ```
//!
//! ## Using the Builder
//!
//! ```rust,ignore
//! use penguin_query::QueryEngineBuilder;
//! use penguin_catalog::memory::MemoryCatalog;
//! use std::sync::Arc;
//!
//! let catalog = Arc::new(MemoryCatalog::new());
//! let engine = QueryEngineBuilder::new()
//!     .with_catalog(catalog)
//!     .with_default_catalog_name("my_catalog")
//!     .with_default_schema_name("my_schema")
//!     .with_parallelism(8)
//!     .with_batch_size(8192)
//!     .enable_information_schema(true)
//!     .build()?;
//! ```

use std::sync::Arc;

use datafusion::{
    execution::context::{SessionConfig, SessionContext},
    prelude::*,
};
use penguin_catalog::{Catalog, RefSource};
use penguin_core::{types::Namespace, PenguinError, Result};

use crate::{
    branch_sql::{parse_branch_sql, BranchSource, BranchSqlResult, VersionRef},
    catalog_provider::PenguinCatalogProvider,
    table_provider::IcebergTableProvider,
};

/// Convert BranchSource (SQL parsing) to RefSource (catalog trait)
impl From<BranchSource> for RefSource {
    fn from(source: BranchSource) -> Self {
        match source {
            BranchSource::Main => RefSource::from_ref("main"),
            BranchSource::FromBranch(name) => RefSource::from_ref(name),
            BranchSource::FromSnapshot(id) => RefSource::snapshot(id),
        }
    }
}

// ============================================================================
// Query Engine Configuration
// ============================================================================

/// Configuration for the query engine.
///
/// This struct holds all the configuration options that can be set
/// via the `QueryEngineBuilder`.
#[derive(Debug, Clone)]
pub struct QueryEngineConfig {
    /// Default catalog name
    pub default_catalog: String,
    /// Default schema name
    pub default_schema: String,
    /// Target number of partitions for query execution
    pub target_partitions: usize,
    /// Batch size for query execution
    pub batch_size: usize,
    /// Whether to enable the information schema
    pub information_schema: bool,
    /// Memory limit in bytes (None = unlimited)
    pub memory_limit: Option<usize>,
    /// Whether to collect execution statistics
    pub collect_statistics: bool,
}

impl Default for QueryEngineConfig {
    fn default() -> Self {
        Self {
            default_catalog: "penguin".to_string(),
            default_schema: "default".to_string(),
            target_partitions: num_cpus::get(),
            batch_size: 8192,
            information_schema: true,
            memory_limit: None,
            collect_statistics: false,
        }
    }
}

// ============================================================================
// Query Engine Builder
// ============================================================================

/// Builder for creating `QueryEngine` instances.
///
/// Provides a fluent interface for configuring the query engine with
/// various DataFusion settings and catalog integration.
///
/// # Example
///
/// ```rust,ignore
/// use penguin_query::QueryEngineBuilder;
/// use penguin_catalog::memory::MemoryCatalog;
/// use penguin_storage::FileIO;
/// use std::sync::Arc;
///
/// let catalog = Arc::new(MemoryCatalog::new());
/// let file_io = Arc::new(FileIO::from_config(FileIOConfig::Local { root: "/tmp".into() })?);
/// let engine = QueryEngineBuilder::new()
///     .with_catalog(catalog)
///     .with_file_io(file_io)
///     .with_parallelism(4)
///     .with_batch_size(4096)
///     .with_memory_limit(1_000_000_000) // 1GB
///     .build()?;
/// ```
pub struct QueryEngineBuilder {
    catalog: Option<Arc<dyn Catalog>>,
    file_io: Option<Arc<penguin_storage::FileIO>>,
    config: QueryEngineConfig,
}

impl std::fmt::Debug for QueryEngineBuilder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("QueryEngineBuilder")
            .field("catalog", &self.catalog.as_ref().map(|_| "<Catalog>"))
            .field("file_io", &self.file_io.as_ref().map(|_| "<FileIO>"))
            .field("config", &self.config)
            .finish()
    }
}

impl Default for QueryEngineBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl QueryEngineBuilder {
    /// Create a new query engine builder with default settings.
    pub fn new() -> Self {
        Self {
            catalog: None,
            file_io: None,
            config: QueryEngineConfig::default(),
        }
    }

    /// Set the catalog to use for the query engine.
    ///
    /// This is required before calling `build()`.
    pub fn with_catalog(mut self, catalog: Arc<dyn Catalog>) -> Self {
        self.catalog = Some(catalog);
        self
    }

    /// Set the FileIO to use for reading data files.
    ///
    /// This is required before calling `build()`.
    pub fn with_file_io(mut self, file_io: Arc<penguin_storage::FileIO>) -> Self {
        self.file_io = Some(file_io);
        self
    }

    /// Set the default catalog name.
    ///
    /// Default: "penguin"
    pub fn with_default_catalog_name(mut self, name: impl Into<String>) -> Self {
        self.config.default_catalog = name.into();
        self
    }

    /// Set the default schema name.
    ///
    /// Default: "default"
    pub fn with_default_schema_name(mut self, name: impl Into<String>) -> Self {
        self.config.default_schema = name.into();
        self
    }

    /// Set the target number of partitions for parallel execution.
    ///
    /// This controls how many parallel tasks will be used for query execution.
    /// Default: number of CPU cores
    pub fn with_parallelism(mut self, partitions: usize) -> Self {
        self.config.target_partitions = partitions;
        self
    }

    /// Alias for `with_parallelism`.
    pub fn with_target_partitions(self, partitions: usize) -> Self {
        self.with_parallelism(partitions)
    }

    /// Set the batch size for query execution.
    ///
    /// This controls how many rows are processed at once.
    /// Default: 8192
    pub fn with_batch_size(mut self, size: usize) -> Self {
        self.config.batch_size = size;
        self
    }

    /// Enable or disable the information schema.
    ///
    /// When enabled, you can query metadata tables like
    /// `information_schema.tables`. Default: true
    pub fn enable_information_schema(mut self, enable: bool) -> Self {
        self.config.information_schema = enable;
        self
    }

    /// Alias for `enable_information_schema(true)`.
    pub fn with_information_schema(self) -> Self {
        self.enable_information_schema(true)
    }

    /// Set memory limit for query execution in bytes.
    ///
    /// Default: None (unlimited)
    pub fn with_memory_limit(mut self, bytes: usize) -> Self {
        self.config.memory_limit = Some(bytes);
        self
    }

    /// Set memory limit using a human-readable size.
    ///
    /// # Arguments
    /// * `gb` - Memory limit in gigabytes
    pub fn with_memory_limit_gb(self, gb: usize) -> Self {
        self.with_memory_limit(gb * 1024 * 1024 * 1024)
    }

    /// Set memory limit using megabytes.
    ///
    /// # Arguments
    /// * `mb` - Memory limit in megabytes
    pub fn with_memory_limit_mb(self, mb: usize) -> Self {
        self.with_memory_limit(mb * 1024 * 1024)
    }

    /// Enable or disable collection of execution statistics.
    ///
    /// Default: false
    pub fn collect_statistics(mut self, enable: bool) -> Self {
        self.config.collect_statistics = enable;
        self
    }

    /// Get the current configuration.
    pub fn config(&self) -> &QueryEngineConfig {
        &self.config
    }

    /// Build the `QueryEngine`.
    ///
    /// # Errors
    ///
    /// Returns an error if no catalog or file_io has been set.
    pub fn build(self) -> Result<QueryEngine> {
        let catalog = self.catalog.ok_or_else(|| {
            PenguinError::Configuration("QueryEngine requires a catalog".to_string())
        })?;

        let file_io = self.file_io.ok_or_else(|| {
            PenguinError::Configuration("QueryEngine requires a FileIO".to_string())
        })?;

        Ok(QueryEngine::with_config(catalog, file_io, self.config))
    }

    /// Build the `QueryEngine` with validation.
    ///
    /// Performs additional validation on the configuration.
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - No catalog has been set
    /// - Batch size is 0
    /// - Target partitions is 0
    pub fn build_validated(self) -> Result<QueryEngine> {
        // Validate configuration
        if self.config.batch_size == 0 {
            return Err(PenguinError::Configuration(
                "Batch size must be greater than 0".to_string(),
            ));
        }

        if self.config.target_partitions == 0 {
            return Err(PenguinError::Configuration(
                "Target partitions must be greater than 0".to_string(),
            ));
        }

        self.build()
    }
}

// ============================================================================
// Query Engine
// ============================================================================

/// Main query engine for executing SQL queries against Iceberg tables.
///
/// The `QueryEngine` is built on Apache DataFusion and provides SQL query
/// capabilities over Iceberg tables managed by Penguin catalogs.
///
/// # Creating a QueryEngine
///
/// Use the simple constructor for basic usage:
///
/// ```rust,ignore
/// let engine = QueryEngine::new(catalog, file_io);
/// ```
///
/// Or use the builder for more control:
///
/// ```rust,ignore
/// let engine = QueryEngineBuilder::new()
///     .with_catalog(catalog)
///     .with_file_io(file_io)
///     .with_parallelism(8)
///     .build()?;
/// ```
pub struct QueryEngine {
    ctx: SessionContext,
    config: QueryEngineConfig,
    catalog_provider: Arc<PenguinCatalogProvider>,
    /// Catalog for branch operations
    catalog: Arc<dyn Catalog>,
    /// FileIO for reading data files
    file_io: Arc<penguin_storage::FileIO>,
}

impl QueryEngine {
    /// Create a new query engine with the given catalog using default settings.
    ///
    /// For more configuration options, use `QueryEngineBuilder`.
    pub fn new(catalog: Arc<dyn Catalog>, file_io: Arc<penguin_storage::FileIO>) -> Self {
        Self::with_config(catalog, file_io, QueryEngineConfig::default())
    }

    /// Create a new query engine with custom configuration.
    ///
    /// This is typically called via `QueryEngineBuilder::build()`.
    pub fn with_config(
        catalog: Arc<dyn Catalog>,
        file_io: Arc<penguin_storage::FileIO>,
        config: QueryEngineConfig,
    ) -> Self {
        let session_config = SessionConfig::new()
            .with_information_schema(config.information_schema)
            .with_default_catalog_and_schema(&config.default_catalog, &config.default_schema)
            .with_target_partitions(config.target_partitions)
            .with_batch_size(config.batch_size)
            .with_collect_statistics(config.collect_statistics);

        // Apply memory limit if set
        if let Some(_limit) = config.memory_limit {
            // Note: DataFusion memory limit is set via RuntimeEnv, not
            // SessionConfig This would need additional setup with
            // MemoryPool For now, we store it in config for future
            // use
        }

        let ctx = SessionContext::new_with_config(session_config);

        // Register the catalog provider with FileIO for data access
        let catalog_provider = Arc::new(PenguinCatalogProvider::new(
            catalog.clone(),
            file_io.clone(),
        ));
        ctx.register_catalog(&config.default_catalog, catalog_provider.clone());

        Self {
            ctx,
            config,
            catalog_provider,
            catalog,
            file_io,
        }
    }

    /// Create a builder for configuring a new query engine.
    pub fn builder() -> QueryEngineBuilder {
        QueryEngineBuilder::new()
    }

    /// Refresh the catalog provider to pick up new tables.
    ///
    /// Call this after tables are added/removed from the catalog.
    pub async fn refresh_catalog(&self) -> Result<()> {
        self.catalog_provider.refresh().await
    }

    /// Execute a SQL query and return results as RecordBatches.
    ///
    /// Supports Iceberg-specific SQL syntax:
    /// - `VERSION AS OF 'branch_name'` - Query a specific branch
    /// - `VERSION AS OF snapshot_id` - Query a specific snapshot
    /// - `CREATE BRANCH name ON table AS OF snapshot_id` - Create a branch
    /// - `DROP BRANCH name ON table` - Delete a branch
    /// - `SHOW BRANCHES ON table` - List branches
    /// - `SHOW SNAPSHOTS ON table` - List snapshots
    /// - `MERGE BRANCH source INTO target FOR table` - Merge branches
    /// - `FAST-FORWARD branch TO target FOR table` - Fast-forward branch
    /// - `CHERRY-PICK snapshot_id TO branch FOR table` - Cherry-pick snapshot
    pub async fn execute_sql(&self, sql: &str) -> Result<Vec<arrow::record_batch::RecordBatch>> {
        // Parse for branch operations
        match parse_branch_sql(sql) {
            BranchSqlResult::RegularQuery(sql) => self.execute_regular_sql(&sql).await,
            BranchSqlResult::VersionAsOf {
                sql,
                table,
                version,
            } => self.execute_version_as_of(&sql, &table, version).await,
            BranchSqlResult::CreateBranch {
                branch_name,
                namespace,
                table,
                source,
            } => {
                self.execute_create_branch(&branch_name, &namespace, &table, source)
                    .await
            }
            BranchSqlResult::DropBranch {
                branch_name,
                namespace,
                table,
            } => {
                self.execute_drop_branch(&branch_name, &namespace, &table)
                    .await
            }
            BranchSqlResult::ShowBranches { namespace, table } => {
                self.execute_show_branches(&namespace, &table).await
            }
            BranchSqlResult::ShowSnapshots { namespace, table } => {
                self.execute_show_snapshots(&namespace, &table).await
            }
            BranchSqlResult::MergeBranch {
                source_branch,
                target_branch,
                namespace,
                table,
            } => {
                self.execute_merge_branch(&source_branch, &target_branch, &namespace, &table)
                    .await
            }
            BranchSqlResult::FastForward {
                branch_name,
                to_branch,
                namespace,
                table,
            } => {
                self.execute_fast_forward(&branch_name, &to_branch, &namespace, &table)
                    .await
            }
            BranchSqlResult::CherryPick {
                snapshot_id,
                to_branch,
                namespace,
                table,
            } => {
                self.execute_cherry_pick(snapshot_id, &to_branch, &namespace, &table)
                    .await
            }
        }
    }

    /// Execute a regular SQL query without branch operations.
    async fn execute_regular_sql(
        &self,
        sql: &str,
    ) -> Result<Vec<arrow::record_batch::RecordBatch>> {
        let df = self
            .ctx
            .sql(sql)
            .await
            .map_err(|e| PenguinError::Query(format!("SQL error: {}", e)))?;

        let batches = df
            .collect()
            .await
            .map_err(|e| PenguinError::Query(format!("Execution error: {}", e)))?;

        Ok(batches)
    }

    /// Execute a query with VERSION AS OF clause.
    async fn execute_version_as_of(
        &self,
        sql: &str,
        table_name: &str,
        version: VersionRef,
    ) -> Result<Vec<arrow::record_batch::RecordBatch>> {
        use penguin_core::types::TableIdentifier;

        // Parse table name (could be namespace.table or just table)
        let (namespace, table) = if let Some(dot_pos) = table_name.find('.') {
            (
                table_name[..dot_pos].to_string(),
                table_name[dot_pos + 1..].to_string(),
            )
        } else {
            (self.config.default_schema.clone(), table_name.to_string())
        };

        let identifier = TableIdentifier::new(Namespace::from_str(&namespace), table);

        // Load table metadata
        let metadata = self
            .catalog
            .load_table(&identifier)
            .await
            .map_err(|e| PenguinError::Query(format!("Failed to load table: {}", e)))?;

        // Create table provider for the specific version
        let provider = match version {
            VersionRef::RefName(ref_name) => {
                IcebergTableProvider::with_branch(metadata, self.file_io.clone(), &ref_name)
                    .map_err(|e| {
                        PenguinError::Query(format!("Failed to query branch '{}': {}", ref_name, e))
                    })?
            }
            VersionRef::SnapshotId(snapshot_id) => {
                IcebergTableProvider::with_snapshot(metadata, self.file_io.clone(), snapshot_id)
                    .map_err(|e| {
                        PenguinError::Query(format!(
                            "Failed to query snapshot {}: {}",
                            snapshot_id, e
                        ))
                    })?
            }
        };

        // Create a temporary context for this query
        let temp_ctx = SessionContext::new();

        // Register the table with just the simple table name (not namespace.table)
        // because the temporary context doesn't have the namespace registered
        let simple_table_name = table_name.split('.').last().unwrap_or(table_name);
        temp_ctx
            .register_table(simple_table_name, Arc::new(provider))
            .map_err(|e| PenguinError::Query(format!("Failed to register table: {}", e)))?;

        // Rewrite the SQL to use the simple table name
        let rewritten_sql = sql.replace(table_name, simple_table_name);

        // Execute the modified query
        let df = temp_ctx
            .sql(&rewritten_sql)
            .await
            .map_err(|e| PenguinError::Query(format!("SQL error: {}", e)))?;

        let batches = df
            .collect()
            .await
            .map_err(|e| PenguinError::Query(format!("Execution error: {}", e)))?;

        Ok(batches)
    }

    /// Execute CREATE BRANCH statement.
    async fn execute_create_branch(
        &self,
        branch_name: &str,
        namespace: &str,
        table: &str,
        source: BranchSource,
    ) -> Result<Vec<arrow::record_batch::RecordBatch>> {
        use arrow::{
            array::StringArray,
            datatypes::{DataType, Field, Schema},
            record_batch::RecordBatch,
        };
        use penguin_core::types::{Namespace, TableIdentifier};

        let identifier = TableIdentifier::new(Namespace::from_str(namespace), table.to_string());

        // Create description for the response message
        let source_desc = match &source {
            BranchSource::Main => "main".to_string(),
            BranchSource::FromBranch(name) => name.clone(),
            BranchSource::FromSnapshot(id) => format!("snapshot {}", id),
        };

        // Convert BranchSource to RefSource and pass directly to the catalog
        let ref_source: RefSource = source.into();

        self.catalog
            .create_branch(&identifier, branch_name, ref_source, None, None)
            .await
            .map_err(|e: PenguinError| {
                PenguinError::Query(format!("Failed to create branch: {}", e))
            })?;

        // Return success message as a result
        let schema = Arc::new(Schema::new(vec![Field::new(
            "result",
            DataType::Utf8,
            false,
        )]));
        let result = RecordBatch::try_new(
            schema,
            vec![Arc::new(StringArray::from(vec![format!(
                "Branch '{}' created on {}.{} from {}",
                branch_name, namespace, table, source_desc
            )]))],
        )
        .map_err(|e| PenguinError::Query(format!("Failed to create result: {}", e)))?;

        Ok(vec![result])
    }

    /// Execute DROP BRANCH statement.
    async fn execute_drop_branch(
        &self,
        branch_name: &str,
        namespace: &str,
        table: &str,
    ) -> Result<Vec<arrow::record_batch::RecordBatch>> {
        use arrow::{
            array::StringArray,
            datatypes::{DataType, Field, Schema},
            record_batch::RecordBatch,
        };
        use penguin_core::types::{Namespace, TableIdentifier};

        let identifier = TableIdentifier::new(Namespace::from_str(namespace), table.to_string());

        self.catalog
            .delete_ref(&identifier, branch_name)
            .await
            .map_err(|e| PenguinError::Query(format!("Failed to drop branch: {}", e)))?;

        let schema = Arc::new(Schema::new(vec![Field::new(
            "result",
            DataType::Utf8,
            false,
        )]));
        let result = RecordBatch::try_new(
            schema,
            vec![Arc::new(StringArray::from(vec![format!(
                "Branch '{}' dropped from {}.{}",
                branch_name, namespace, table
            )]))],
        )
        .map_err(|e| PenguinError::Query(format!("Failed to create result: {}", e)))?;

        Ok(vec![result])
    }

    /// Execute SHOW BRANCHES statement.
    async fn execute_show_branches(
        &self,
        namespace: &str,
        table: &str,
    ) -> Result<Vec<arrow::record_batch::RecordBatch>> {
        use arrow::{
            array::{Int64Array, StringArray},
            datatypes::{DataType, Field, Schema},
            record_batch::RecordBatch,
        };
        use penguin_core::types::{Namespace, TableIdentifier};

        let identifier = TableIdentifier::new(Namespace::from_str(namespace), table.to_string());

        let refs = self
            .catalog
            .list_refs(&identifier)
            .await
            .map_err(|e| PenguinError::Query(format!("Failed to list refs: {}", e)))?;

        let mut names = Vec::new();
        let mut types = Vec::new();
        let mut snapshot_ids = Vec::new();

        for (name, snapshot_ref) in refs {
            names.push(name);
            types.push(match snapshot_ref.ref_type {
                penguin_core::table::RefType::Branch => "branch".to_string(),
                penguin_core::table::RefType::Tag => "tag".to_string(),
            });
            snapshot_ids.push(snapshot_ref.snapshot_id);
        }

        let schema = Arc::new(Schema::new(vec![
            Field::new("name", DataType::Utf8, false),
            Field::new("type", DataType::Utf8, false),
            Field::new("snapshot_id", DataType::Int64, false),
        ]));

        let result = RecordBatch::try_new(
            schema,
            vec![
                Arc::new(StringArray::from(names)),
                Arc::new(StringArray::from(types)),
                Arc::new(Int64Array::from(snapshot_ids)),
            ],
        )
        .map_err(|e| PenguinError::Query(format!("Failed to create result: {}", e)))?;

        Ok(vec![result])
    }

    /// Execute SHOW SNAPSHOTS statement.
    async fn execute_show_snapshots(
        &self,
        namespace: &str,
        table: &str,
    ) -> Result<Vec<arrow::record_batch::RecordBatch>> {
        use arrow::{
            array::{Int64Array, StringArray},
            datatypes::{DataType, Field, Schema},
            record_batch::RecordBatch,
        };
        use penguin_core::types::{Namespace, TableIdentifier};

        let identifier = TableIdentifier::new(Namespace::from_str(namespace), table.to_string());

        let metadata = self
            .catalog
            .load_table(&identifier)
            .await
            .map_err(|e| PenguinError::Query(format!("Failed to load table: {}", e)))?;

        let mut snapshot_ids = Vec::new();
        let mut timestamps = Vec::new();
        let mut operations = Vec::new();
        let mut is_current = Vec::new();

        for snapshot in &metadata.snapshots {
            snapshot_ids.push(snapshot.snapshot_id);
            timestamps.push(snapshot.timestamp_ms);
            operations.push(snapshot.summary.operation.clone());
            is_current.push(
                if Some(snapshot.snapshot_id) == metadata.current_snapshot_id {
                    "yes"
                } else {
                    "no"
                }
                .to_string(),
            );
        }

        let schema = Arc::new(Schema::new(vec![
            Field::new("snapshot_id", DataType::Int64, false),
            Field::new("timestamp_ms", DataType::Int64, false),
            Field::new("operation", DataType::Utf8, false),
            Field::new("is_current", DataType::Utf8, false),
        ]));

        let result = RecordBatch::try_new(
            schema,
            vec![
                Arc::new(Int64Array::from(snapshot_ids)),
                Arc::new(Int64Array::from(timestamps)),
                Arc::new(StringArray::from(operations)),
                Arc::new(StringArray::from(is_current)),
            ],
        )
        .map_err(|e| PenguinError::Query(format!("Failed to create result: {}", e)))?;

        Ok(vec![result])
    }

    /// Execute MERGE BRANCH statement.
    async fn execute_merge_branch(
        &self,
        source_branch: &str,
        target_branch: &str,
        namespace: &str,
        table: &str,
    ) -> Result<Vec<arrow::record_batch::RecordBatch>> {
        use arrow::{
            array::StringArray,
            datatypes::{DataType, Field, Schema},
            record_batch::RecordBatch,
        };
        use penguin_catalog::traits::MergeStrategy;
        use penguin_core::types::{Namespace, TableIdentifier};

        let identifier = TableIdentifier::new(Namespace::from_str(namespace), table.to_string());

        let merge_result = self
            .catalog
            .merge_branch(
                &identifier,
                source_branch,
                target_branch,
                MergeStrategy::Merge,
            )
            .await
            .map_err(|e| PenguinError::Query(format!("Failed to merge branch: {}", e)))?;

        let message = match merge_result {
            penguin_catalog::traits::MergeResult::Success {
                merged_snapshot_id,
                commits_merged,
            } => {
                format!(
                    "Successfully merged '{}' into '{}' on {}.{} (new snapshot: {}, {} commits merged)",
                    source_branch, target_branch, namespace, table, merged_snapshot_id, commits_merged
                )
            }
            penguin_catalog::traits::MergeResult::Conflict(conflicts) => {
                format!(
                    "Merge conflict: {} conflicts between '{}' and '{}'",
                    conflicts.len(),
                    source_branch,
                    target_branch
                )
            }
        };

        let schema = Arc::new(Schema::new(vec![Field::new(
            "result",
            DataType::Utf8,
            false,
        )]));
        let result = RecordBatch::try_new(schema, vec![Arc::new(StringArray::from(vec![message]))])
            .map_err(|e| PenguinError::Query(format!("Failed to create result: {}", e)))?;

        Ok(vec![result])
    }

    /// Execute FAST-FORWARD statement.
    async fn execute_fast_forward(
        &self,
        branch_name: &str,
        to_branch: &str,
        namespace: &str,
        table: &str,
    ) -> Result<Vec<arrow::record_batch::RecordBatch>> {
        use arrow::{
            array::StringArray,
            datatypes::{DataType, Field, Schema},
            record_batch::RecordBatch,
        };
        use penguin_core::types::{Namespace, TableIdentifier};

        let identifier = TableIdentifier::new(Namespace::from_str(namespace), table.to_string());

        // Get the target branch's snapshot ID
        let refs = self
            .catalog
            .list_refs(&identifier)
            .await
            .map_err(|e| PenguinError::Query(format!("Failed to list refs: {}", e)))?;

        let target_ref = refs
            .iter()
            .find(|(name, _)| name == to_branch)
            .ok_or_else(|| PenguinError::Query(format!("Branch '{}' not found", to_branch)))?;

        let target_snapshot_id = target_ref.1.snapshot_id;

        self.catalog
            .fast_forward_branch(&identifier, branch_name, target_snapshot_id)
            .await
            .map_err(|e| PenguinError::Query(format!("Failed to fast-forward branch: {}", e)))?;

        let message = format!(
            "Fast-forwarded '{}' to '{}' on {}.{} (snapshot: {})",
            branch_name, to_branch, namespace, table, target_snapshot_id
        );

        let schema = Arc::new(Schema::new(vec![Field::new(
            "result",
            DataType::Utf8,
            false,
        )]));
        let result = RecordBatch::try_new(schema, vec![Arc::new(StringArray::from(vec![message]))])
            .map_err(|e| PenguinError::Query(format!("Failed to create result: {}", e)))?;

        Ok(vec![result])
    }

    /// Execute CHERRY-PICK statement.
    async fn execute_cherry_pick(
        &self,
        snapshot_id: i64,
        to_branch: &str,
        namespace: &str,
        table: &str,
    ) -> Result<Vec<arrow::record_batch::RecordBatch>> {
        use arrow::{
            array::StringArray,
            datatypes::{DataType, Field, Schema},
            record_batch::RecordBatch,
        };
        use penguin_core::types::{Namespace, TableIdentifier};

        let identifier = TableIdentifier::new(Namespace::from_str(namespace), table.to_string());

        let new_snapshot_id = self
            .catalog
            .cherry_pick(&identifier, snapshot_id, to_branch)
            .await
            .map_err(|e| PenguinError::Query(format!("Failed to cherry-pick: {}", e)))?;

        let message = format!(
            "Cherry-picked snapshot {} to '{}' on {}.{} (new snapshot: {})",
            snapshot_id, to_branch, namespace, table, new_snapshot_id
        );

        let schema = Arc::new(Schema::new(vec![Field::new(
            "result",
            DataType::Utf8,
            false,
        )]));
        let result = RecordBatch::try_new(schema, vec![Arc::new(StringArray::from(vec![message]))])
            .map_err(|e| PenguinError::Query(format!("Failed to create result: {}", e)))?;

        Ok(vec![result])
    }

    /// Execute a SQL query and return formatted results as a string.
    pub async fn execute_sql_to_string(&self, sql: &str) -> Result<String> {
        let batches = self.execute_sql(sql).await?;

        let formatted = arrow::util::pretty::pretty_format_batches(&batches)
            .map_err(|e| PenguinError::Query(format!("Format error: {}", e)))?;

        Ok(formatted.to_string())
    }

    /// Execute a SQL query and return a DataFrame for further processing.
    pub async fn execute_sql_to_dataframe(&self, sql: &str) -> Result<DataFrame> {
        self.ctx
            .sql(sql)
            .await
            .map_err(|e| PenguinError::Query(format!("SQL error: {}", e)))
    }

    /// Create a logical plan from SQL without executing.
    pub async fn create_logical_plan(
        &self,
        sql: &str,
    ) -> Result<datafusion::logical_expr::LogicalPlan> {
        self.ctx
            .state()
            .create_logical_plan(sql)
            .await
            .map_err(|e| PenguinError::Query(format!("Planning error: {}", e)))
    }

    /// Explain a SQL query and return the execution plan.
    pub async fn explain(&self, sql: &str) -> Result<String> {
        let df = self
            .ctx
            .sql(sql)
            .await
            .map_err(|e| PenguinError::Query(format!("SQL error: {}", e)))?;

        let plan = df
            .explain(true, false)
            .map_err(|e| PenguinError::Query(format!("Explain error: {}", e)))?
            .collect()
            .await
            .map_err(|e| PenguinError::Query(format!("Execution error: {}", e)))?;

        let formatted = arrow::util::pretty::pretty_format_batches(&plan)
            .map_err(|e| PenguinError::Query(format!("Format error: {}", e)))?;

        Ok(formatted.to_string())
    }

    /// Get the underlying DataFusion session context for advanced usage.
    pub fn context(&self) -> &SessionContext {
        &self.ctx
    }

    /// Get the query engine configuration.
    pub fn config(&self) -> &QueryEngineConfig {
        &self.config
    }

    /// Get the default catalog name.
    pub fn default_catalog(&self) -> &str {
        &self.config.default_catalog
    }

    /// Get the default schema name.
    pub fn default_schema(&self) -> &str {
        &self.config.default_schema
    }
}

#[cfg(test)]
mod tests {
    use penguin_catalog::memory::MemoryCatalog;
    use penguin_storage::{FileIO, FileIOConfig};

    use super::*;

    fn test_file_io() -> Arc<penguin_storage::FileIO> {
        Arc::new(
            FileIO::from_config(FileIOConfig::Local {
                root: "/tmp".to_string(),
            })
            .unwrap(),
        )
    }

    #[tokio::test]
    async fn test_query_engine_creation() {
        let catalog = Arc::new(MemoryCatalog::new());
        let file_io = test_file_io();
        let engine = QueryEngine::new(catalog, file_io);
        assert!(engine.context().catalog("penguin").is_some());
    }

    #[tokio::test]
    async fn test_query_engine_builder() {
        let catalog = Arc::new(MemoryCatalog::new());
        let file_io = test_file_io();
        let engine = QueryEngineBuilder::new()
            .with_catalog(catalog)
            .with_file_io(file_io)
            .with_default_catalog_name("test_catalog")
            .with_default_schema_name("test_schema")
            .with_parallelism(4)
            .with_batch_size(4096)
            .enable_information_schema(true)
            .build()
            .expect("Failed to build query engine");

        assert_eq!(engine.default_catalog(), "test_catalog");
        assert_eq!(engine.default_schema(), "test_schema");
        assert_eq!(engine.config().target_partitions, 4);
        assert_eq!(engine.config().batch_size, 4096);
    }

    #[tokio::test]
    async fn test_builder_without_catalog_fails() {
        let file_io = test_file_io();
        let result = QueryEngineBuilder::new().with_file_io(file_io).build();
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_builder_without_file_io_fails() {
        let catalog = Arc::new(MemoryCatalog::new());
        let result = QueryEngineBuilder::new().with_catalog(catalog).build();
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_builder_validation() {
        let catalog = Arc::new(MemoryCatalog::new());
        let file_io = test_file_io();

        // Zero batch size should fail validation
        let result = QueryEngineBuilder::new()
            .with_catalog(catalog.clone())
            .with_file_io(file_io.clone())
            .with_batch_size(0)
            .build_validated();
        assert!(result.is_err());

        // Zero partitions should fail validation
        let result = QueryEngineBuilder::new()
            .with_catalog(catalog)
            .with_file_io(file_io)
            .with_parallelism(0)
            .build_validated();
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_memory_limit_helpers() {
        let catalog = Arc::new(MemoryCatalog::new());
        let file_io = test_file_io();
        let engine = QueryEngineBuilder::new()
            .with_catalog(catalog)
            .with_file_io(file_io)
            .with_memory_limit_gb(2)
            .build()
            .expect("Failed to build query engine");

        assert_eq!(engine.config().memory_limit, Some(2 * 1024 * 1024 * 1024));
    }

    #[test]
    fn test_config_defaults() {
        let config = QueryEngineConfig::default();
        assert_eq!(config.default_catalog, "penguin");
        assert_eq!(config.default_schema, "default");
        assert_eq!(config.batch_size, 8192);
        assert!(config.information_schema);
        assert!(config.memory_limit.is_none());
    }

    #[tokio::test]
    async fn test_builder_static_method() {
        let catalog = Arc::new(MemoryCatalog::new());
        let file_io = test_file_io();
        let engine = QueryEngine::builder()
            .with_catalog(catalog)
            .with_file_io(file_io)
            .build()
            .expect("Failed to build");

        assert!(engine.context().catalog("penguin").is_some());
    }
}

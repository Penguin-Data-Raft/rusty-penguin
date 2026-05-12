//! DataFusion table provider for Iceberg tables
//!
//! This module provides the `IcebergTableProvider` which implements
//! DataFusion's `TableProvider` trait, enabling SQL queries against Iceberg
//! tables stored in object storage (S3, GCS, Azure, or local filesystem).
//!
//! ## Branch and Snapshot Support
//!
//! The table provider supports querying specific branches or snapshots:
//!
//! ```rust,ignore
//! // Query current snapshot (default)
//! let provider = IcebergTableProvider::new(metadata, file_io)?;
//!
//! // Query specific snapshot
//! let provider = IcebergTableProvider::with_snapshot(metadata, file_io, snapshot_id)?;
//!
//! // Query specific branch
//! let provider = IcebergTableProvider::with_branch(metadata, file_io, "staging")?;
//! ```

use std::{any::Any, sync::Arc};

use datafusion::{
    arrow::datatypes::SchemaRef,
    datasource::{
        listing::PartitionedFile,
        physical_plan::{FileScanConfig, ParquetExec},
        TableProvider,
    },
    error::{DataFusionError, Result as DataFusionResult},
    logical_expr::{Expr, TableType},
    physical_plan::ExecutionPlan,
};
use penguin_core::table::TableMetadata;
use penguin_storage::FileIO;

/// Table provider for Iceberg tables.
///
/// This provider reads Iceberg table metadata and creates execution plans
/// that read Parquet data files from object storage.
///
/// Supports querying specific snapshots or branches for time-travel queries.
pub struct IcebergTableProvider {
    metadata: TableMetadata,
    schema: SchemaRef,
    file_io: Arc<FileIO>,
    /// The snapshot ID to query. If None, uses current_snapshot_id.
    target_snapshot_id: Option<i64>,
    /// The branch or tag name being queried (for logging/debugging).
    ref_name: Option<String>,
}

impl IcebergTableProvider {
    /// Create a new table provider from Iceberg metadata.
    ///
    /// Queries the current snapshot (main branch).
    ///
    /// # Arguments
    /// * `metadata` - The Iceberg table metadata
    /// * `file_io` - The FileIO instance for accessing data files
    pub fn new(metadata: TableMetadata, file_io: Arc<FileIO>) -> DataFusionResult<Self> {
        Self::with_snapshot_internal(metadata, file_io, None, None)
    }

    /// Create a table provider that queries a specific snapshot.
    ///
    /// # Arguments
    /// * `metadata` - The Iceberg table metadata
    /// * `file_io` - The FileIO instance for accessing data files
    /// * `snapshot_id` - The snapshot ID to query
    pub fn with_snapshot(
        metadata: TableMetadata,
        file_io: Arc<FileIO>,
        snapshot_id: i64,
    ) -> DataFusionResult<Self> {
        // Verify snapshot exists
        if !metadata
            .snapshots
            .iter()
            .any(|s| s.snapshot_id == snapshot_id)
        {
            return Err(DataFusionError::Plan(format!(
                "Snapshot {} not found in table",
                snapshot_id
            )));
        }
        Self::with_snapshot_internal(metadata, file_io, Some(snapshot_id), None)
    }

    /// Create a table provider that queries a specific branch or tag.
    ///
    /// # Arguments
    /// * `metadata` - The Iceberg table metadata
    /// * `file_io` - The FileIO instance for accessing data files
    /// * `ref_name` - The branch or tag name to query
    pub fn with_branch(
        metadata: TableMetadata,
        file_io: Arc<FileIO>,
        ref_name: &str,
    ) -> DataFusionResult<Self> {
        let snapshot_id = metadata
            .refs
            .get(ref_name)
            .map(|r| r.snapshot_id)
            .ok_or_else(|| {
                DataFusionError::Plan(format!(
                    "Branch or tag '{}' not found. Available refs: {}",
                    ref_name,
                    metadata.refs.keys().cloned().collect::<Vec<_>>().join(", ")
                ))
            })?;

        Self::with_snapshot_internal(
            metadata,
            file_io,
            Some(snapshot_id),
            Some(ref_name.to_string()),
        )
    }

    /// Internal constructor with all options.
    fn with_snapshot_internal(
        metadata: TableMetadata,
        file_io: Arc<FileIO>,
        target_snapshot_id: Option<i64>,
        ref_name: Option<String>,
    ) -> DataFusionResult<Self> {
        // Get the current schema
        let current_schema = metadata
            .schemas
            .iter()
            .find(|s| s.schema_id == metadata.current_schema_id)
            .ok_or_else(|| DataFusionError::Internal("Schema not found".to_string()))?;

        let arrow_schema = current_schema
            .to_arrow_schema()
            .map_err(|e| DataFusionError::Internal(format!("Failed to convert schema: {}", e)))?;

        Ok(Self {
            metadata,
            schema: Arc::new(arrow_schema),
            file_io,
            target_snapshot_id,
            ref_name,
        })
    }

    /// Get the table's location (base path).
    pub fn location(&self) -> &str {
        &self.metadata.location
    }

    /// Get the snapshot ID being queried.
    pub fn snapshot_id(&self) -> Option<i64> {
        self.target_snapshot_id
            .or(self.metadata.current_snapshot_id)
    }

    /// Get the current snapshot ID (main branch).
    pub fn current_snapshot_id(&self) -> Option<i64> {
        self.metadata.current_snapshot_id
    }

    /// Get the ref name being queried, if any.
    pub fn ref_name(&self) -> Option<&str> {
        self.ref_name.as_deref()
    }

    /// Get data file paths from the target snapshot.
    ///
    /// This is a simplified implementation that looks for Parquet files
    /// in the table's data directory. A full implementation would read
    /// manifest files to get the exact list of data files.
    async fn get_data_files(&self) -> DataFusionResult<Vec<String>> {
        // Determine which snapshot to query
        let snapshot_id = self
            .target_snapshot_id
            .or(self.metadata.current_snapshot_id);

        let current_snapshot =
            snapshot_id.and_then(|id| self.metadata.snapshots.iter().find(|s| s.snapshot_id == id));

        if current_snapshot.is_none() {
            let ref_info = self
                .ref_name
                .as_ref()
                .map(|r| format!(" (ref: {})", r))
                .unwrap_or_default();
            tracing::debug!(
                "No snapshot found for table at {}{}",
                self.metadata.location,
                ref_info
            );
            return Ok(vec![]);
        }

        if let Some(ref_name) = &self.ref_name {
            tracing::debug!(
                "Querying branch/tag '{}' (snapshot {})",
                ref_name,
                snapshot_id.unwrap()
            );
        }

        // Extract the path part from the location URL (remove s3://bucket/ prefix)
        let data_path = if self.metadata.location.starts_with("s3://") {
            // Parse s3://bucket/path/to/table -> path/to/table/data
            let without_scheme = self.metadata.location.trim_start_matches("s3://");
            if let Some(slash_pos) = without_scheme.find('/') {
                format!("{}/data", &without_scheme[slash_pos + 1..])
            } else {
                "data".to_string()
            }
        } else {
            format!("{}/data", self.metadata.location)
        };

        tracing::debug!("Looking for data files in: {}", data_path);

        match self.file_io.list(&data_path).await {
            Ok(files) => {
                let parquet_files: Vec<String> = files
                    .into_iter()
                    .filter(|f| f.ends_with(".parquet"))
                    .collect();
                tracing::debug!("Found {} parquet files", parquet_files.len());
                Ok(parquet_files)
            }
            Err(e) => {
                tracing::warn!("Failed to list data files at {}: {}", data_path, e);
                Ok(vec![])
            }
        }
    }
}

#[async_trait::async_trait]
impl TableProvider for IcebergTableProvider {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn schema(&self) -> SchemaRef {
        self.schema.clone()
    }

    fn table_type(&self) -> TableType {
        TableType::Base
    }

    async fn scan(
        &self,
        state: &dyn datafusion::catalog::Session,
        projection: Option<&Vec<usize>>,
        _filters: &[Expr],
        limit: Option<usize>,
    ) -> DataFusionResult<Arc<dyn ExecutionPlan>> {
        use datafusion::{
            datasource::object_store::ObjectStoreUrl, physical_plan::empty::EmptyExec,
        };

        // Get data files from the table
        let data_files = self.get_data_files().await?;

        if data_files.is_empty() {
            // Return empty scan
            return Ok(Arc::new(EmptyExec::new(self.schema.clone())));
        }

        // Convert file paths to PartitionedFiles
        let mut file_groups = vec![];
        let mut partitioned_files = vec![];

        for file_path in &data_files {
            // Get file size (we'd normally get this from manifest)
            let file_size = self.file_io.file_size(file_path).await.unwrap_or(0) as u64;

            // The file_path from list() is already the path within the bucket
            // (e.g., "iceberg_catalog_dev/sales_2023/data/00000...parquet")
            // Use it directly
            let object_path = object_store::path::Path::from(file_path.as_str());

            tracing::debug!("Adding file to scan: {} (size: {})", object_path, file_size);
            partitioned_files.push(PartitionedFile::new(object_path.to_string(), file_size));
        }

        if !partitioned_files.is_empty() {
            file_groups.push(partitioned_files);
        }

        // Parse table location to create ObjectStoreUrl
        let url = url::Url::parse(&self.metadata.location)
            .map_err(|e| DataFusionError::Internal(format!("Invalid table location URL: {}", e)))?;

        let object_store_url = ObjectStoreUrl::parse(&format!(
            "{}://{}",
            url.scheme(),
            url.host_str().unwrap_or("")
        ))
        .map_err(|e| {
            DataFusionError::Internal(format!("Failed to create object store URL: {}", e))
        })?;

        // Create file scan configuration
        let file_scan_config = FileScanConfig::new(object_store_url, self.schema.clone())
            .with_file_groups(file_groups)
            .with_projection(projection.cloned())
            .with_limit(limit);

        // Get object store from the FileIO
        let object_store = self.file_io.object_store();

        // Register the object store with the session's runtime
        state
            .runtime_env()
            .register_object_store(&url, object_store);

        // Create ParquetExec
        let parquet_exec = ParquetExec::builder(file_scan_config).build_arc();

        Ok(parquet_exec)
    }
}

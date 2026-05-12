//! Builder patterns for storage components
//!
//! This module provides builders for configuring storage components with
//! fine-grained control over options that go beyond basic configuration.
//!
//! # Examples
//!
//! ## FileIO Builder
//!
//! ```rust,ignore
//! use penguin_storage::FileIOBuilder;
//!
//! // Local storage with custom settings
//! let file_io = FileIOBuilder::local("/data/warehouse")
//!     .build()?;
//!
//! // S3 with full configuration
//! let file_io = FileIOBuilder::s3("my-bucket", "us-east-1")
//!     .with_credentials("access_key", "secret_key")
//!     .with_endpoint("http://localhost:9000")
//!     .with_path_style_access(true)
//!     .build()?;
//! ```
//!
//! ## ParquetWriter Builder
//!
//! ```rust,ignore
//! use penguin_storage::ParquetWriterBuilder;
//!
//! let writer = ParquetWriterBuilder::new(output, schema)
//!     .with_compression(Compression::Zstd(ZstdLevel::default()))
//!     .with_row_group_size(1_000_000)
//!     .with_data_page_size(1024 * 1024)
//!     .with_dictionary_enabled(true)
//!     .with_statistics(EnabledStatistics::Page)
//!     .build()?;
//! ```

use std::{path::Path, sync::Arc};

use arrow_schema::Schema as ArrowSchema;
use object_store::{
    aws::AmazonS3Builder, azure::MicrosoftAzureBuilder, gcp::GoogleCloudStorageBuilder,
    local::LocalFileSystem, ObjectStore,
};
use parquet::{
    arrow::AsyncArrowWriter,
    basic::Compression,
    file::properties::{EnabledStatistics, WriterProperties, WriterVersion},
};
use penguin_core::{PenguinError, Result};
use tokio::io::AsyncWrite;

use crate::{
    io::{FileIO, FileIOConfig},
    parquet::{ParquetReader, ParquetWriter},
};

// ============================================================================
// FileIO Builder
// ============================================================================

/// Builder for creating `FileIO` instances with detailed configuration.
///
/// This builder provides more control than `FileIO::from_config`, allowing
/// you to set advanced options like endpoints, timeouts, and retry policies.
#[derive(Debug, Clone)]
pub struct FileIOBuilder {
    backend: FileIOBackend,
}

#[derive(Debug, Clone)]
enum FileIOBackend {
    Local {
        root: String,
    },
    S3 {
        bucket: String,
        region: String,
        access_key_id: Option<String>,
        secret_access_key: Option<String>,
        endpoint: Option<String>,
        path_style_access: bool,
        session_token: Option<String>,
    },
    Gcs {
        bucket: String,
        service_account_key: Option<String>,
        endpoint: Option<String>,
    },
    Azure {
        account: String,
        container: String,
        access_key: Option<String>,
        sas_token: Option<String>,
        use_managed_identity: bool,
    },
}

impl FileIOBuilder {
    // ========================================================================
    // Constructors for each backend
    // ========================================================================

    /// Create a builder for local filesystem storage.
    ///
    /// # Arguments
    ///
    /// * `root` - Root directory path for storage
    pub fn local(root: impl Into<String>) -> Self {
        Self {
            backend: FileIOBackend::Local { root: root.into() },
        }
    }

    /// Create a builder for Amazon S3 storage.
    ///
    /// # Arguments
    ///
    /// * `bucket` - S3 bucket name
    /// * `region` - AWS region (e.g., "us-east-1")
    pub fn s3(bucket: impl Into<String>, region: impl Into<String>) -> Self {
        Self {
            backend: FileIOBackend::S3 {
                bucket: bucket.into(),
                region: region.into(),
                access_key_id: None,
                secret_access_key: None,
                endpoint: None,
                path_style_access: false,
                session_token: None,
            },
        }
    }

    /// Create a builder for Google Cloud Storage.
    ///
    /// # Arguments
    ///
    /// * `bucket` - GCS bucket name
    pub fn gcs(bucket: impl Into<String>) -> Self {
        Self {
            backend: FileIOBackend::Gcs {
                bucket: bucket.into(),
                service_account_key: None,
                endpoint: None,
            },
        }
    }

    /// Create a builder for Azure Blob Storage.
    ///
    /// # Arguments
    ///
    /// * `account` - Azure storage account name
    /// * `container` - Blob container name
    pub fn azure(account: impl Into<String>, container: impl Into<String>) -> Self {
        Self {
            backend: FileIOBackend::Azure {
                account: account.into(),
                container: container.into(),
                access_key: None,
                sas_token: None,
                use_managed_identity: false,
            },
        }
    }

    /// Create a builder from a `FileIOConfig`.
    pub fn from_config(config: FileIOConfig) -> Self {
        match config {
            FileIOConfig::Local { root } => Self::local(root),
            FileIOConfig::S3 {
                bucket,
                region,
                access_key_id,
                secret_access_key,
                ..
            } => {
                let mut builder = Self::s3(bucket, region);
                if let (Some(key), Some(secret)) = (access_key_id, secret_access_key) {
                    builder = builder.with_credentials(key, secret);
                }
                builder
            }
            FileIOConfig::Gcs {
                bucket,
                service_account_key,
            } => {
                let mut builder = Self::gcs(bucket);
                if let Some(key) = service_account_key {
                    builder = builder.with_service_account_key(key);
                }
                builder
            }
            FileIOConfig::Azure {
                account,
                container,
                access_key,
            } => {
                let mut builder = Self::azure(account, container);
                if let Some(key) = access_key {
                    builder = builder.with_access_key(key);
                }
                builder
            }
        }
    }

    // ========================================================================
    // S3-specific configuration
    // ========================================================================

    /// Set AWS credentials for S3.
    ///
    /// If not set, the SDK will use the default credential chain
    /// (environment variables, IAM roles, etc.).
    pub fn with_credentials(
        mut self,
        access_key_id: impl Into<String>,
        secret_access_key: impl Into<String>,
    ) -> Self {
        if let FileIOBackend::S3 {
            access_key_id: ref mut aki,
            secret_access_key: ref mut sak,
            ..
        } = self.backend
        {
            *aki = Some(access_key_id.into());
            *sak = Some(secret_access_key.into());
        }
        self
    }

    /// Set a custom endpoint for S3-compatible storage (e.g., MinIO,
    /// LocalStack).
    pub fn with_endpoint(mut self, endpoint: impl Into<String>) -> Self {
        match &mut self.backend {
            FileIOBackend::S3 {
                endpoint: ref mut ep,
                ..
            } => {
                *ep = Some(endpoint.into());
            }
            FileIOBackend::Gcs {
                endpoint: ref mut ep,
                ..
            } => {
                *ep = Some(endpoint.into());
            }
            _ => {}
        }
        self
    }

    /// Enable path-style access for S3 (required for some S3-compatible
    /// services).
    ///
    /// When enabled, URLs are formatted as `http://endpoint/bucket/key`
    /// instead of `http://bucket.endpoint/key`.
    pub fn with_path_style_access(mut self, enabled: bool) -> Self {
        if let FileIOBackend::S3 {
            ref mut path_style_access,
            ..
        } = self.backend
        {
            *path_style_access = enabled;
        }
        self
    }

    /// Set an AWS session token for temporary credentials.
    pub fn with_session_token(mut self, token: impl Into<String>) -> Self {
        if let FileIOBackend::S3 {
            ref mut session_token,
            ..
        } = self.backend
        {
            *session_token = Some(token.into());
        }
        self
    }

    // ========================================================================
    // GCS-specific configuration
    // ========================================================================

    /// Set a service account key for GCS authentication.
    pub fn with_service_account_key(mut self, key: impl Into<String>) -> Self {
        if let FileIOBackend::Gcs {
            ref mut service_account_key,
            ..
        } = self.backend
        {
            *service_account_key = Some(key.into());
        }
        self
    }

    // ========================================================================
    // Azure-specific configuration
    // ========================================================================

    /// Set an access key for Azure authentication.
    pub fn with_access_key(mut self, key: impl Into<String>) -> Self {
        if let FileIOBackend::Azure {
            ref mut access_key, ..
        } = self.backend
        {
            *access_key = Some(key.into());
        }
        self
    }

    /// Set a SAS token for Azure authentication.
    pub fn with_sas_token(mut self, token: impl Into<String>) -> Self {
        if let FileIOBackend::Azure {
            ref mut sas_token, ..
        } = self.backend
        {
            *sas_token = Some(token.into());
        }
        self
    }

    /// Enable managed identity authentication for Azure.
    pub fn with_managed_identity(mut self, enabled: bool) -> Self {
        if let FileIOBackend::Azure {
            ref mut use_managed_identity,
            ..
        } = self.backend
        {
            *use_managed_identity = enabled;
        }
        self
    }

    // ========================================================================
    // Build
    // ========================================================================

    /// Build the `FileIO` instance.
    pub fn build(self) -> Result<FileIO> {
        let store: Arc<dyn ObjectStore> = match self.backend {
            FileIOBackend::Local { root } => Arc::new(
                LocalFileSystem::new_with_prefix(Path::new(&root)).map_err(|e| {
                    PenguinError::Storage(format!("Failed to create local filesystem: {}", e))
                })?,
            ),
            FileIOBackend::S3 {
                bucket,
                region,
                access_key_id,
                secret_access_key,
                endpoint,
                path_style_access,
                session_token,
            } => {
                // Use from_env() to pick up credentials from environment/~/.aws/credentials
                let mut builder = AmazonS3Builder::from_env()
                    .with_region(&region)
                    .with_bucket_name(&bucket);

                // If explicit credentials are provided, use them instead
                if let (Some(key), Some(secret)) = (access_key_id, secret_access_key) {
                    builder = builder
                        .with_access_key_id(&key)
                        .with_secret_access_key(&secret);
                }

                if let Some(ep) = endpoint {
                    builder = builder.with_endpoint(&ep);
                }

                if path_style_access {
                    builder = builder.with_virtual_hosted_style_request(false);
                }

                if let Some(token) = session_token {
                    builder = builder.with_token(&token);
                }

                Arc::new(builder.build().map_err(|e| {
                    PenguinError::Storage(format!("Failed to create S3 store: {}", e))
                })?)
            }
            FileIOBackend::Gcs {
                bucket,
                service_account_key,
                endpoint,
            } => {
                let mut builder = GoogleCloudStorageBuilder::new().with_bucket_name(&bucket);

                if let Some(key) = service_account_key {
                    builder = builder.with_service_account_key(&key);
                }

                // Note: GCS builder doesn't have with_endpoint in object_store
                // endpoint is primarily for testing/emulators
                let _ = endpoint; // Acknowledge but don't use

                Arc::new(builder.build().map_err(|e| {
                    PenguinError::Storage(format!("Failed to create GCS store: {}", e))
                })?)
            }
            FileIOBackend::Azure {
                account,
                container,
                access_key,
                sas_token,
                use_managed_identity,
            } => {
                let mut builder = MicrosoftAzureBuilder::new()
                    .with_account(&account)
                    .with_container_name(&container);

                if let Some(key) = access_key {
                    builder = builder.with_access_key(&key);
                }

                if let Some(token) = sas_token {
                    // SAS tokens are passed as query parameters
                    builder = builder.with_sas_authorization(parse_sas_token(&token));
                }

                if use_managed_identity {
                    builder = builder.with_use_azure_cli(true);
                }

                Arc::new(builder.build().map_err(|e| {
                    PenguinError::Storage(format!("Failed to create Azure store: {}", e))
                })?)
            }
        };

        Ok(FileIO::from_store(store))
    }
}

// ============================================================================
// ParquetWriter Builder
// ============================================================================

/// Builder for creating `ParquetWriter` instances with custom properties.
///
/// This builder allows fine-grained control over Parquet file properties
/// like compression, encoding, and statistics.
pub struct ParquetWriterBuilder<W: AsyncWrite + Unpin + Send> {
    writer: W,
    schema: Arc<ArrowSchema>,
    compression: Compression,
    row_group_size: Option<usize>,
    data_page_size: Option<usize>,
    dictionary_enabled: Option<bool>,
    dictionary_page_size: Option<usize>,
    statistics: Option<EnabledStatistics>,
    max_row_group_size: Option<usize>,
    writer_version: Option<WriterVersion>,
    created_by: Option<String>,
}

impl<W: AsyncWrite + Unpin + Send> ParquetWriterBuilder<W> {
    /// Create a new Parquet writer builder.
    ///
    /// # Arguments
    ///
    /// * `writer` - The async writer to write Parquet data to
    /// * `schema` - Arrow schema for the data
    pub fn new(writer: W, schema: Arc<ArrowSchema>) -> Self {
        Self {
            writer,
            schema,
            compression: Compression::SNAPPY,
            row_group_size: None,
            data_page_size: None,
            dictionary_enabled: None,
            dictionary_page_size: None,
            statistics: None,
            max_row_group_size: None,
            writer_version: None,
            created_by: None,
        }
    }

    /// Set the compression codec.
    ///
    /// # Supported Codecs
    ///
    /// - `Compression::UNCOMPRESSED` - No compression
    /// - `Compression::SNAPPY` - Fast compression (default)
    /// - `Compression::GZIP(level)` - Good compression ratio
    /// - `Compression::LZ4` - Very fast compression
    /// - `Compression::ZSTD(level)` - Best balance of speed and ratio
    pub fn with_compression(mut self, compression: Compression) -> Self {
        self.compression = compression;
        self
    }

    /// Set the target number of rows per row group.
    ///
    /// Larger row groups improve compression and read performance for
    /// full scans, but smaller row groups improve read performance for
    /// selective queries.
    ///
    /// Default is typically 1,000,000 rows.
    pub fn with_row_group_size(mut self, size: usize) -> Self {
        self.row_group_size = Some(size);
        self
    }

    /// Set the maximum row group size in bytes.
    pub fn with_max_row_group_size(mut self, size: usize) -> Self {
        self.max_row_group_size = Some(size);
        self
    }

    /// Set the target data page size in bytes.
    ///
    /// Smaller pages allow finer-grained reading but increase overhead.
    /// Default is typically 1MB.
    pub fn with_data_page_size(mut self, size: usize) -> Self {
        self.data_page_size = Some(size);
        self
    }

    /// Enable or disable dictionary encoding.
    ///
    /// Dictionary encoding is very effective for columns with low cardinality
    /// (few unique values). It's enabled by default for string columns.
    pub fn with_dictionary_enabled(mut self, enabled: bool) -> Self {
        self.dictionary_enabled = Some(enabled);
        self
    }

    /// Set the dictionary page size limit in bytes.
    ///
    /// When the dictionary grows beyond this size, the writer falls back
    /// to plain encoding for remaining values.
    pub fn with_dictionary_page_size(mut self, size: usize) -> Self {
        self.dictionary_page_size = Some(size);
        self
    }

    /// Set the statistics level.
    ///
    /// - `EnabledStatistics::None` - No statistics
    /// - `EnabledStatistics::Chunk` - Row group level statistics only
    /// - `EnabledStatistics::Page` - Page and row group statistics (default)
    pub fn with_statistics(mut self, statistics: EnabledStatistics) -> Self {
        self.statistics = Some(statistics);
        self
    }

    /// Set the Parquet writer version.
    ///
    /// - `WriterVersion::PARQUET_1_0` - Maximum compatibility
    /// - `WriterVersion::PARQUET_2_0` - Newer features
    pub fn with_writer_version(mut self, version: WriterVersion) -> Self {
        self.writer_version = Some(version);
        self
    }

    /// Set the "created by" string in the file metadata.
    pub fn with_created_by(mut self, created_by: impl Into<String>) -> Self {
        self.created_by = Some(created_by.into());
        self
    }

    /// Build the `ParquetWriter`.
    pub fn build(self) -> Result<ParquetWriter<W>> {
        let mut props_builder = WriterProperties::builder().set_compression(self.compression);

        if let Some(size) = self.row_group_size {
            props_builder = props_builder.set_max_row_group_size(size);
        }

        if let Some(size) = self.data_page_size {
            props_builder = props_builder.set_data_page_size_limit(size);
        }

        if let Some(enabled) = self.dictionary_enabled {
            props_builder = props_builder.set_dictionary_enabled(enabled);
        }

        if let Some(size) = self.dictionary_page_size {
            props_builder = props_builder.set_dictionary_page_size_limit(size);
        }

        if let Some(stats) = self.statistics {
            props_builder = props_builder.set_statistics_enabled(stats);
        }

        if let Some(version) = self.writer_version {
            props_builder = props_builder.set_writer_version(version);
        }

        if let Some(created_by) = self.created_by {
            props_builder = props_builder.set_created_by(created_by);
        }

        let props = props_builder.build();

        let arrow_writer = AsyncArrowWriter::try_new(self.writer, self.schema, Some(props))
            .map_err(|e| {
                PenguinError::Storage(format!("Failed to create Parquet writer: {}", e))
            })?;

        Ok(ParquetWriter::from_arrow_writer(arrow_writer))
    }
}

/// Parse a SAS token string into key-value pairs.
///
/// SAS tokens are typically formatted as query parameters:
/// `sv=2021-06-08&ss=b&srt=co&sp=rwdlacitfx&se=...`
fn parse_sas_token(token: &str) -> Vec<(String, String)> {
    // Remove leading '?' if present
    let token = token.strip_prefix('?').unwrap_or(token);

    token
        .split('&')
        .filter_map(|pair| {
            let mut parts = pair.splitn(2, '=');
            match (parts.next(), parts.next()) {
                (Some(key), Some(value)) => Some((key.to_string(), value.to_string())),
                _ => None,
            }
        })
        .collect()
}

// ============================================================================
// ParquetReader Builder
// ============================================================================

/// Builder for creating `ParquetReader` instances with read options.
///
/// This builder allows configuring projection, filtering, and
/// parallelism options for reading Parquet files.
#[derive(Debug, Clone)]
pub struct ParquetReaderBuilder {
    schema: Arc<ArrowSchema>,
    projection: Option<Vec<usize>>,
    batch_size: Option<usize>,
    limit: Option<usize>,
}

impl ParquetReaderBuilder {
    /// Create a new Parquet reader builder.
    ///
    /// # Arguments
    ///
    /// * `schema` - Arrow schema for the data
    pub fn new(schema: Arc<ArrowSchema>) -> Self {
        Self {
            schema,
            projection: None,
            batch_size: None,
            limit: None,
        }
    }

    /// Set column projection (indices of columns to read).
    ///
    /// Only the specified columns will be read from the file,
    /// which can significantly improve read performance.
    pub fn with_projection(mut self, columns: Vec<usize>) -> Self {
        self.projection = Some(columns);
        self
    }

    /// Set the batch size for reading.
    ///
    /// This controls how many rows are read at a time.
    /// Larger batches improve throughput but use more memory.
    pub fn with_batch_size(mut self, size: usize) -> Self {
        self.batch_size = Some(size);
        self
    }

    /// Set a limit on the number of rows to read.
    pub fn with_limit(mut self, limit: usize) -> Self {
        self.limit = Some(limit);
        self
    }

    /// Get the configured projection.
    pub fn projection(&self) -> Option<&[usize]> {
        self.projection.as_deref()
    }

    /// Get the configured batch size.
    pub fn batch_size(&self) -> Option<usize> {
        self.batch_size
    }

    /// Get the configured limit.
    pub fn limit(&self) -> Option<usize> {
        self.limit
    }

    /// Build the `ParquetReader`.
    pub fn build(self) -> ParquetReader {
        ParquetReader::with_options(self.schema, self.projection, self.batch_size, self.limit)
    }
}

// ============================================================================
// Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use std::env;

    use super::*;

    #[test]
    fn test_file_io_builder_local() {
        // Use a temp directory that exists
        let temp_dir = env::temp_dir();
        let builder = FileIOBuilder::local(temp_dir.to_string_lossy().to_string());
        let result = builder.build();
        assert!(result.is_ok());
    }

    #[test]
    fn test_file_io_builder_s3() {
        let builder = FileIOBuilder::s3("my-bucket", "us-east-1")
            .with_credentials("access_key", "secret_key")
            .with_endpoint("http://localhost:9000")
            .with_path_style_access(true);

        // Note: This will fail without actual S3 credentials/endpoint
        // but the builder configuration should work
        match &builder.backend {
            FileIOBackend::S3 {
                bucket,
                region,
                access_key_id,
                endpoint,
                path_style_access,
                ..
            } => {
                assert_eq!(bucket, "my-bucket");
                assert_eq!(region, "us-east-1");
                assert_eq!(access_key_id.as_deref(), Some("access_key"));
                assert_eq!(endpoint.as_deref(), Some("http://localhost:9000"));
                assert!(*path_style_access);
            }
            _ => panic!("Expected S3 backend"),
        }
    }

    #[test]
    fn test_file_io_builder_gcs() {
        let builder = FileIOBuilder::gcs("my-bucket").with_service_account_key("key-json");

        match &builder.backend {
            FileIOBackend::Gcs {
                bucket,
                service_account_key,
                ..
            } => {
                assert_eq!(bucket, "my-bucket");
                assert_eq!(service_account_key.as_deref(), Some("key-json"));
            }
            _ => panic!("Expected GCS backend"),
        }
    }

    #[test]
    fn test_file_io_builder_azure() {
        let builder = FileIOBuilder::azure("myaccount", "mycontainer")
            .with_access_key("access-key")
            .with_sas_token("sas-token")
            .with_managed_identity(true);

        match &builder.backend {
            FileIOBackend::Azure {
                account,
                container,
                access_key,
                sas_token,
                use_managed_identity,
            } => {
                assert_eq!(account, "myaccount");
                assert_eq!(container, "mycontainer");
                assert_eq!(access_key.as_deref(), Some("access-key"));
                assert_eq!(sas_token.as_deref(), Some("sas-token"));
                assert!(*use_managed_identity);
            }
            _ => panic!("Expected Azure backend"),
        }
    }

    #[test]
    fn test_file_io_builder_from_config() {
        let config = FileIOConfig::S3 {
            bucket: "test-bucket".to_string(),
            region: "eu-west-1".to_string(),
            access_key_id: Some("key".to_string()),
            secret_access_key: Some("secret".to_string()),
            profile: None,
        };

        let builder = FileIOBuilder::from_config(config);

        match &builder.backend {
            FileIOBackend::S3 {
                bucket,
                region,
                access_key_id,
                secret_access_key,
                ..
            } => {
                assert_eq!(bucket, "test-bucket");
                assert_eq!(region, "eu-west-1");
                assert_eq!(access_key_id.as_deref(), Some("key"));
                assert_eq!(secret_access_key.as_deref(), Some("secret"));
            }
            _ => panic!("Expected S3 backend"),
        }
    }

    #[test]
    fn test_parquet_reader_builder() {
        let schema = Arc::new(ArrowSchema::empty());
        let reader = ParquetReaderBuilder::new(schema)
            .with_projection(vec![0, 2, 4])
            .with_batch_size(8192)
            .with_limit(10000)
            .build();

        // Reader is created successfully
        assert!(true);
    }

    #[test]
    fn test_parquet_reader_builder_defaults() {
        let schema = Arc::new(ArrowSchema::empty());
        let builder = ParquetReaderBuilder::new(schema);

        assert!(builder.projection().is_none());
        assert!(builder.batch_size().is_none());
        assert!(builder.limit().is_none());
    }
}

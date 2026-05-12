//! Integration tests for penguin-storage builder patterns
//!
//! These tests verify the public API of the storage builders.

use std::sync::Arc;

use penguin_storage::{FileIOBuilder, FileIOConfig, ParquetReaderBuilder};

// ============================================================================
// FileIOBuilder Integration Tests
// ============================================================================

#[test]
fn test_file_io_builder_local_filesystem() {
    let temp_dir = std::env::temp_dir();
    let file_io = FileIOBuilder::local(temp_dir.to_string_lossy().to_string())
        .build()
        .expect("Should create local FileIO");

    // FileIO should be created successfully
    let _ = file_io.store();
}

#[test]
fn test_file_io_builder_s3_configuration() {
    // This test verifies the builder API without actually connecting to S3
    let _builder = FileIOBuilder::s3("my-bucket", "us-east-1")
        .with_credentials(
            "AKIAIOSFODNN7EXAMPLE",
            "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY",
        )
        .with_endpoint("http://localhost:9000")
        .with_path_style_access(true)
        .with_session_token("session-token");

    // Builder is configured correctly (build would fail without real S3)
}

#[test]
fn test_file_io_builder_gcs_configuration() {
    let _builder = FileIOBuilder::gcs("my-gcs-bucket")
        .with_service_account_key(r#"{"type": "service_account"}"#);

    // Builder is configured correctly
}

#[test]
fn test_file_io_builder_azure_configuration() {
    let _builder = FileIOBuilder::azure("mystorageaccount", "mycontainer")
        .with_access_key("access-key")
        .with_sas_token("sv=2021-06-08&ss=b&srt=co")
        .with_managed_identity(true);

    // Builder is configured correctly
}

#[test]
fn test_file_io_builder_from_config_local() {
    let config = FileIOConfig::Local {
        root: std::env::temp_dir().to_string_lossy().to_string(),
    };

    let file_io = FileIOBuilder::from_config(config)
        .build()
        .expect("Should create FileIO from config");

    let _ = file_io.store();
}

#[test]
fn test_file_io_builder_from_config_s3() {
    let config = FileIOConfig::S3 {
        bucket: "test-bucket".to_string(),
        region: "us-west-2".to_string(),
        access_key_id: Some("key".to_string()),
        secret_access_key: Some("secret".to_string()),
        profile: None,
    };

    // Verify the builder is created from config (won't build without real S3)
    let _builder = FileIOBuilder::from_config(config);
}

// ============================================================================
// ParquetReaderBuilder Integration Tests
// ============================================================================

#[test]
fn test_parquet_reader_builder_defaults() {
    let schema = Arc::new(arrow_schema::Schema::empty());
    let reader = ParquetReaderBuilder::new(schema).build();

    assert!(reader.projection().is_none());
    assert!(reader.batch_size().is_none());
    assert!(reader.limit().is_none());
}

#[test]
fn test_parquet_reader_builder_with_projection() {
    let schema = Arc::new(arrow_schema::Schema::empty());
    let reader = ParquetReaderBuilder::new(schema)
        .with_projection(vec![0, 2, 4])
        .build();

    assert_eq!(reader.projection(), Some(&[0, 2, 4][..]));
}

#[test]
fn test_parquet_reader_builder_with_batch_size() {
    let schema = Arc::new(arrow_schema::Schema::empty());
    let reader = ParquetReaderBuilder::new(schema)
        .with_batch_size(8192)
        .build();

    assert_eq!(reader.batch_size(), Some(8192));
}

#[test]
fn test_parquet_reader_builder_with_limit() {
    let schema = Arc::new(arrow_schema::Schema::empty());
    let reader = ParquetReaderBuilder::new(schema).with_limit(10000).build();

    assert_eq!(reader.limit(), Some(10000));
}

#[test]
fn test_parquet_reader_builder_full_config() {
    let schema = Arc::new(arrow_schema::Schema::empty());
    let reader = ParquetReaderBuilder::new(schema)
        .with_projection(vec![1, 3, 5])
        .with_batch_size(4096)
        .with_limit(50000)
        .build();

    assert_eq!(reader.projection(), Some(&[1, 3, 5][..]));
    assert_eq!(reader.batch_size(), Some(4096));
    assert_eq!(reader.limit(), Some(50000));
}

// ============================================================================
// ParquetWriterBuilder Integration Tests
// ============================================================================

// Note: ParquetWriterBuilder tests require an async writer, which is
// more complex to set up. These tests are in the unit test module.
// Here we test the configuration options.

#[test]
fn test_parquet_compression_options() {
    use parquet::basic::Compression;

    // Verify compression variants are accessible
    let _snappy = Compression::SNAPPY;
    let _uncompressed = Compression::UNCOMPRESSED;
    let _gzip = Compression::GZIP(parquet::basic::GzipLevel::default());
    let _zstd = Compression::ZSTD(parquet::basic::ZstdLevel::default());
    let _lz4 = Compression::LZ4;
}

#[test]
fn test_parquet_statistics_options() {
    use parquet::file::properties::EnabledStatistics;

    // Verify statistics options are accessible
    let _none = EnabledStatistics::None;
    let _chunk = EnabledStatistics::Chunk;
    let _page = EnabledStatistics::Page;
}

#[test]
fn test_parquet_writer_version_options() {
    use parquet::file::properties::WriterVersion;

    // Verify writer versions are accessible
    let _v1 = WriterVersion::PARQUET_1_0;
    let _v2 = WriterVersion::PARQUET_2_0;
}

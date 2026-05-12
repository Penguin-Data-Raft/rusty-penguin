//! Storage layer for Iceberg data files
//!
//! This crate handles reading and writing Iceberg data files,
//! including Parquet files, manifest files, and metadata files.
//!
//! # Builder Pattern
//!
//! This crate provides builder patterns for fine-grained configuration:
//!
//! ```rust,ignore
//! use penguin_storage::{FileIOBuilder, ParquetWriterBuilder, ParquetReaderBuilder};
//!
//! // FileIO with S3 configuration
//! let file_io = FileIOBuilder::s3("my-bucket", "us-east-1")
//!     .with_endpoint("http://localhost:9000")
//!     .with_path_style_access(true)
//!     .build()?;
//!
//! // ParquetWriter with compression settings
//! let writer = ParquetWriterBuilder::new(output, schema)
//!     .with_compression(Compression::ZSTD(ZstdLevel::default()))
//!     .with_row_group_size(1_000_000)
//!     .build()?;
//! ```

pub mod builder;
pub mod io;
pub mod manifest;
pub mod parquet;

pub use builder::{FileIOBuilder, ParquetReaderBuilder, ParquetWriterBuilder};
pub use io::{FileIO, FileIOConfig};

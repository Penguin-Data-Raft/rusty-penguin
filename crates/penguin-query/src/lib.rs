//! # Penguin Query Engine
//!
//! SQL query execution engine built on [Apache DataFusion](https://arrow.apache.org/datafusion/).
//!
//! This crate provides the query execution layer for Penguin, enabling SQL
//! queries against Iceberg tables stored in S3, GCS, Azure, or local
//! filesystem.
//!
//! ## Features
//!
//! - **Full SQL Support**: SELECT, WHERE, GROUP BY, ORDER BY, LIMIT, JOINs
//! - **Aggregations**: COUNT, SUM, AVG, MIN, MAX, and more
//! - **Direct Cloud Storage Access**: Query Parquet files from S3/GCS/Azure
//! - **Arrow Integration**: Results returned as Arrow RecordBatches
//! - **Configurable Parallelism**: Control CPU and memory usage
//!
//! ## Quick Start
//!
//! ```rust,ignore
//! use penguin_query::QueryEngine;
//! use penguin_catalog::memory::MemoryCatalog;
//! use penguin_storage::FileIO;
//! use std::sync::Arc;
//!
//! // Create catalog and storage
//! let catalog = Arc::new(MemoryCatalog::new());
//! let file_io = Arc::new(FileIO::from_url("s3://my-bucket")?);
//!
//! // Create query engine
//! let engine = QueryEngine::new(catalog, file_io);
//!
//! // Execute SQL
//! let results = engine.execute_sql("SELECT * FROM my_namespace.my_table LIMIT 10").await?;
//!
//! // Results are Arrow RecordBatches
//! for batch in results {
//!     println!("Got {} rows", batch.num_rows());
//! }
//! ```
//!
//! ## Using the Builder
//!
//! For more control over configuration, use `QueryEngineBuilder`:
//!
//! ```rust,ignore
//! use penguin_query::QueryEngineBuilder;
//! use penguin_catalog::memory::MemoryCatalog;
//! use penguin_storage::FileIO;
//! use std::sync::Arc;
//!
//! let catalog = Arc::new(MemoryCatalog::new());
//! let file_io = Arc::new(FileIO::from_url("s3://my-bucket")?);
//!
//! let engine = QueryEngineBuilder::new()
//!     .with_catalog(catalog)
//!     .with_file_io(file_io)
//!     .with_parallelism(8)           // Use 8 CPU cores
//!     .with_batch_size(8192)         // 8K rows per batch
//!     .with_memory_limit_gb(4)       // 4GB memory limit
//!     .enable_information_schema(true) // Enable SHOW TABLES, etc.
//!     .build()?;
//! ```
//!
//! ## Table Naming
//!
//! Tables are referenced using `{namespace}.{table_name}` format:
//!
//! ```sql
//! -- Query a table in namespace "my_db"
//! SELECT * FROM my_db.orders WHERE status = 'pending'
//!
//! -- Aggregations
//! SELECT region, SUM(amount) as total
//! FROM my_db.sales
//! GROUP BY region
//! ORDER BY total DESC
//! ```
//!
//! ## Architecture
//!
//! The query engine consists of three main components:
//!
//! - **QueryEngine**: Main entry point, wraps DataFusion SessionContext
//! - **PenguinCatalogProvider**: Bridges Penguin catalogs to DataFusion
//! - **IcebergTableProvider**: Executes Parquet scans for Iceberg tables
//!
//! ## Performance Tips
//!
//! - Use `LIMIT` to avoid scanning entire tables
//! - Filters in `WHERE` clauses enable predicate pushdown
//! - Select only needed columns to minimize I/O
//! - Tune `parallelism` based on your CPU cores
//! - Set appropriate `memory_limit` for large aggregations

pub mod branch_sql;
pub mod catalog_provider;
pub mod engine;
pub mod table_provider;

pub use branch_sql::{parse_branch_sql, BranchSqlResult, VersionRef};
pub use engine::{QueryEngine, QueryEngineBuilder, QueryEngineConfig};

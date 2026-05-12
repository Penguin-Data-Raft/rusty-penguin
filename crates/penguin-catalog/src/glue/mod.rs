//! AWS Glue Catalog Module
//!
//! This module provides a catalog implementation for AWS Glue Data Catalog,
//! enabling integration with AWS analytics services.
//!
//! # Architecture
//!
//! The module follows the Factory pattern for creating catalog instances:
//!
//! ```text
//! ┌─────────────────────────────────────────────────────────────┐
//! │                    GlueCatalogFactory                        │
//! │  - Creates GlueCatalog instances from configuration          │
//! │  - Manages AWS credentials and SDK clients                   │
//! └─────────────────────────────────────────────────────────────┘
//!                              │
//!                              ▼
//! ┌─────────────────────────────────────────────────────────────┐
//! │                      GlueCatalog                             │
//! │  - Implements Catalog trait                                  │
//! │  - Wraps AWS Glue SDK operations                             │
//! │  - Handles Iceberg metadata in Glue tables                   │
//! └─────────────────────────────────────────────────────────────┘
//!                              │
//!                              ▼
//! ┌─────────────────────────────────────────────────────────────┐
//! │                    AWS Glue SDK                              │
//! │  - aws-sdk-glue                                              │
//! │  - Database = Namespace                                      │
//! │  - Table = Iceberg Table (with metadata location)            │
//! └─────────────────────────────────────────────────────────────┘
//! ```
//!
//! # Usage
//!
//! ```rust,ignore
//! use penguin_catalog::glue::{GlueCatalogFactory, GlueCatalogConfig};
//!
//! let config = GlueCatalogConfig::builder()
//!     .region("us-east-1")
//!     .warehouse("s3://my-bucket/warehouse")
//!     .build()?;
//!
//! let factory = GlueCatalogFactory::new();
//! let catalog = factory.create(config).await?;
//!
//! // Use catalog...
//! let namespaces = catalog.list_namespaces(None).await?;
//! ```

// Submodules
pub mod catalog;
pub mod config;
pub mod error;
pub mod factory;
pub mod convert;

// Re-export public API for convenience
pub use catalog::GlueCatalog;
pub use config::{GlueCatalogConfig, GlueCatalogConfigBuilder};
pub use error::{GlueError, GlueResult};
pub use factory::GlueCatalogFactory;

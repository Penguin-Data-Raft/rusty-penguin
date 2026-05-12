//! Core types and utilities for Penguin Iceberg implementation
//!
//! This crate provides the foundational types, traits, and utilities
//! used across the Penguin project.
//!
//! # Builders
//!
//! This crate provides builder patterns for constructing complex types:
//!
//! - [`builder::SchemaBuilder`] - Build Iceberg schemas with field tracking
//! - [`builder::SchemaFieldBuilder`] - Build individual schema fields
//! - [`builder::TableMetadataBuilder`] - Build complete table metadata
//! - [`builder::PartitionSpecBuilder`] - Build partition specifications
//!
//! # Example
//!
//! ```rust
//! use penguin_core::builder::{TableMetadataBuilder, SchemaBuilder};
//! use penguin_core::schema::IcebergType;
//!
//! let schema = SchemaBuilder::new()
//!     .add_required_field(1, "id", IcebergType::Long)
//!     .add_optional_field(2, "name", IcebergType::String)
//!     .build();
//!
//! let metadata = TableMetadataBuilder::new("s3://bucket/warehouse/db/table")
//!     .with_schema(schema)
//!     .build();
//! ```

pub mod builder;
pub mod error;
pub mod schema;
pub mod table;
pub mod types;

pub use builder::{
    PartitionSpecBuilder, SchemaBuilder, SchemaFieldBuilder, TableMetadataBuilder,
};
pub use error::{PenguinError, Result};

//! Catalog Configuration and Factory
//!
//! This module provides catalog configuration types and the unified `Catalog` trait
//! that combines all catalog operations.
//!
//! # Architecture
//!
//! The `Catalog` trait is a super-trait combining:
//! - [`NamespaceCatalog`](crate::traits::NamespaceCatalog): Namespace CRUD operations
//! - [`TableCatalog`](crate::traits::TableCatalog): Table CRUD operations  
//! - [`RefCatalog`](crate::traits::RefCatalog): Branch and tag operations
//! - [`MergeCatalog`](crate::traits::MergeCatalog): Merge and cherry-pick operations
//!
//! This allows the REST and SQL APIs to use a single `Arc<dyn Catalog>` while
//! internal implementations can compose only the traits they need.

use serde::{Deserialize, Serialize};

// Re-export the combined Catalog trait from traits module
pub use crate::traits::{
    IcebergCatalog as Catalog,
    NamespaceCatalog, TableCatalog, RefCatalog, MergeCatalog,
    MergeStrategy, MergeResult, Conflict, ConflictType, SnapshotInfo,
};

/// Configuration for catalog implementations
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum CatalogConfig {
    /// In-memory catalog (for testing/development)
    Memory,
    
    /// SQL-backed catalog (PostgreSQL, MySQL, SQLite)
    Sql {
        /// Database connection URI
        uri: String,
        /// Warehouse location for table data
        warehouse: String,
    },
    
    /// Remote REST catalog client
    Rest {
        /// Catalog server URI
        uri: String,
        /// OAuth2 credential (client_id:client_secret) or bearer token
        credential: Option<String>,
        /// Warehouse identifier
        warehouse: Option<String>,
    },
    
    /// AWS Glue catalog
    Glue {
        /// AWS region
        region: String,
        /// Glue catalog ID (defaults to AWS account ID)
        catalog_id: Option<String>,
        /// Warehouse location in S3
        warehouse: String,
        /// AWS profile to use
        profile: Option<String>,
        /// Whether to auto-discover tables from S3 and sync to Glue
        /// Default: false (Glue is the source of truth)
        #[serde(default)]
        auto_discover: bool,
        /// Optional state store for persisting branch/ref state
        /// If not provided, branch state is in-memory only (lost on restart)
        /// Recommended: use DynamoDB or SQL for production
        state_store: Option<crate::state::StateStoreConfig>,
    },
    
    /// State store backed catalog (new architecture)
    #[serde(rename = "statestore")]
    StateBacked {
        /// State store configuration
        state_store: crate::state::StateStoreConfig,
        /// Warehouse location for table data
        warehouse: String,
    },
}

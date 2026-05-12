//! Iceberg Catalog implementation
//!
//! This crate provides the catalog interface and implementations for
//! managing Iceberg tables, namespaces, and metadata.
//!
//! # Architecture
//!
//! The catalog is built on a layered architecture:
//!
//! ```text
//! ┌─────────────────────────────────────────────────────────────────┐
//! │                    IcebergCatalog (trait)                       │
//! │  NamespaceCatalog + TableCatalog + RefCatalog + MergeCatalog   │
//! └─────────────────────────────────────────────────────────────────┘
//!                               │
//!                               ▼
//! ┌─────────────────────────────────────────────────────────────────┐
//! │                      StateStore (trait)                         │
//! │     Memory | SQL | DynamoDB | CosmosDB | ObjectStorage         │
//! └─────────────────────────────────────────────────────────────────┘
//! ```
//!
//! # Modules
//!
//! - [`traits`]: Segregated catalog traits (NamespaceCatalog, TableCatalog, etc.)
//! - [`state_store`]: State persistence abstraction
//! - [`state`]: State store implementations
//! - [`gc`]: Garbage collection for soft-deleted tables
//! - [`catalog`]: Legacy combined Catalog trait (for compatibility)
//! - [`memory`]: In-memory catalog implementation
//! - [`rest`]: REST catalog client
//! - [`glue`]: AWS Glue Data Catalog integration
//! - [`discovery`]: Table discovery from object storage

// Core trait modules
pub mod error;
pub mod traits;
pub mod state;
pub mod gc;
pub mod operations;

// Catalog implementations
pub mod catalog;
pub mod discovery;
pub mod glue;
pub mod memory;
pub mod rest;
pub mod statebacked;

// Re-export error types
pub use error::{CatalogError, CatalogResult};

// Re-export traits
pub use traits::{
    IcebergCatalog, NamespaceCatalog, TableCatalog, RefCatalog, MergeCatalog,
    MergeStrategy, MergeResult, Conflict, ConflictType, SnapshotInfo,
    RefSource,
};

// Re-export state store types
pub use state::{
    StateStore, StateStoreConfig, StateStoreFactory,
    NamespaceState, TableState, StateStoreStats,
    MemoryStateStore,
};

// Re-export state-backed catalog
pub use statebacked::StateBackedCatalog;

// Re-export garbage collection types
pub use gc::{
    GarbageCollector, GarbageCollectionConfig,
    DeletedTableInfo, PurgeResult, CleanupResult, OrphanedFile,
};

// Re-export operations
pub use operations::{BranchOperations, MergeOperations, NamespaceOperations, TableOperations};

// Re-export discovery types
pub use discovery::{CatalogState, SyncResult, TableDiscoveryService, TableEntry};

// Legacy exports (for backward compatibility during migration)
pub use catalog::{Catalog, CatalogConfig};

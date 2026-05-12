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
//! - [`traits`]: Segregated catalog traits (NamespaceCatalog, TableCatalog,
//!   etc.)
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
pub mod gc;
pub mod operations;
pub mod state;
pub mod traits;

// Catalog implementations
pub mod catalog;
pub mod discovery;
pub mod glue;
pub mod memory;
pub mod rest;
pub mod statebacked;

// Re-export error types
// Legacy exports (for backward compatibility during migration)
pub use catalog::{Catalog, CatalogConfig};
// Re-export discovery types
pub use discovery::{CatalogState, SyncResult, TableDiscoveryService, TableEntry};
pub use error::{CatalogError, CatalogResult};
// Re-export garbage collection types
pub use gc::{
    CleanupResult, DeletedTableInfo, GarbageCollectionConfig, GarbageCollector, OrphanedFile,
    PurgeResult,
};
// Re-export operations
pub use operations::{BranchOperations, MergeOperations, NamespaceOperations, TableOperations};
// Re-export state store types
pub use state::{
    MemoryStateStore, NamespaceState, StateStore, StateStoreConfig, StateStoreFactory,
    StateStoreStats, TableState,
};
// Re-export state-backed catalog
pub use statebacked::StateBackedCatalog;
// Re-export traits
pub use traits::{
    Conflict, ConflictType, IcebergCatalog, MergeCatalog, MergeResult, MergeStrategy,
    NamespaceCatalog, RefCatalog, RefSource, SnapshotInfo, TableCatalog,
};

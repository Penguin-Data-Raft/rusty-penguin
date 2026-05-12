//! Catalog Operations
//!
//! This module contains the business logic for catalog operations,
//! separated from the storage layer. Operations work on `TableMetadata`
//! and can be used with any storage backend.
//!
//! # Architecture
//!
//! ```text
//! ┌─────────────────────────────────────────────────────────────────┐
//! │                      CatalogService                             │
//! │         Composes StateStore + Operations                        │
//! └─────────────────────────────────────────────────────────────────┘
//!                     │                    │
//!                     ▼                    ▼
//! ┌─────────────────────────┐  ┌─────────────────────────┐
//! │      StateStore         │  │      Operations         │
//! │  (storage abstraction)  │  │  (business logic)       │
//! │  Memory/SQL/DynamoDB    │  │  branch/merge/conflict  │
//! └─────────────────────────┘  └─────────────────────────┘
//! ```

pub mod branch;
pub mod merge;
pub mod namespace;
pub mod table;

pub use branch::BranchOperations;
pub use merge::MergeOperations;
pub use namespace::NamespaceOperations;
pub use table::TableOperations;

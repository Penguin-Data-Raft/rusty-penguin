//! Catalog Error Types
//!
//! Error types specific to catalog operations.

use thiserror::Error;

/// Result type for catalog operations
pub type CatalogResult<T> = std::result::Result<T, CatalogError>;

/// Error type for catalog operations
#[derive(Debug, Error)]
pub enum CatalogError {
    /// Namespace not found
    #[error("Namespace not found: {0}")]
    NamespaceNotFound(String),

    /// Table not found
    #[error("Table not found: {0}")]
    TableNotFound(String),

    /// Ref (branch/tag) not found
    #[error("Ref not found: {0}")]
    RefNotFound(String),

    /// Resource not found (generic)
    #[error("Not found: {0}")]
    NotFound(String),

    /// Resource already exists
    #[error("Already exists: {0}")]
    AlreadyExists(String),

    /// Invalid input
    #[error("Invalid input: {0}")]
    InvalidInput(String),

    /// Namespace not empty
    #[error("Namespace not empty: {0}")]
    NamespaceNotEmpty(String),

    /// Merge conflict
    #[error("Merge conflict: {0}")]
    MergeConflict(String),

    /// Schema mismatch
    #[error("Schema mismatch: {0}")]
    SchemaMismatch(String),

    /// Invalid state
    #[error("Invalid state: {0}")]
    InvalidState(String),

    /// Storage error
    #[error("Storage error: {0}")]
    Storage(String),

    /// IO error
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    /// Serialization error
    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    /// Configuration error
    #[error("Configuration error: {0}")]
    Configuration(String),

    /// Permission denied
    #[error("Permission denied: {0}")]
    PermissionDenied(String),

    /// Not implemented
    #[error("Not implemented: {0}")]
    NotImplemented(String),

    /// Internal error
    #[error("Internal error: {0}")]
    Internal(String),
}

impl From<penguin_core::error::PenguinError> for CatalogError {
    fn from(err: penguin_core::error::PenguinError) -> Self {
        match err {
            penguin_core::error::PenguinError::TableNotFound(s) => CatalogError::TableNotFound(s),
            penguin_core::error::PenguinError::NamespaceNotFound(s) => {
                CatalogError::NamespaceNotFound(s)
            }
            penguin_core::error::PenguinError::Storage(s) => CatalogError::Storage(s),
            penguin_core::error::PenguinError::Schema(s) => CatalogError::SchemaMismatch(s),
            penguin_core::error::PenguinError::Configuration(s) => CatalogError::Configuration(s),
            penguin_core::error::PenguinError::NotImplemented(s) => CatalogError::NotImplemented(s),
            penguin_core::error::PenguinError::Internal(s) => CatalogError::Internal(s),
            penguin_core::error::PenguinError::Io(e) => CatalogError::Io(e),
            penguin_core::error::PenguinError::Serialization(e) => CatalogError::Serialization(e),
            penguin_core::error::PenguinError::InvalidMetadata(s) => CatalogError::InvalidInput(s),
            penguin_core::error::PenguinError::Query(s) => CatalogError::Internal(s),
        }
    }
}

impl From<CatalogError> for penguin_core::error::PenguinError {
    fn from(err: CatalogError) -> Self {
        match err {
            CatalogError::TableNotFound(s) => penguin_core::error::PenguinError::TableNotFound(s),
            CatalogError::NamespaceNotFound(s) => {
                penguin_core::error::PenguinError::NamespaceNotFound(s)
            }
            CatalogError::RefNotFound(s) => {
                penguin_core::error::PenguinError::Internal(format!("Ref not found: {}", s))
            }
            CatalogError::NotFound(s) => {
                penguin_core::error::PenguinError::Internal(format!("Not found: {}", s))
            }
            CatalogError::AlreadyExists(s) => {
                penguin_core::error::PenguinError::Internal(format!("Already exists: {}", s))
            }
            CatalogError::InvalidInput(s) => penguin_core::error::PenguinError::InvalidMetadata(s),
            CatalogError::NamespaceNotEmpty(s) => {
                penguin_core::error::PenguinError::Internal(format!("Namespace not empty: {}", s))
            }
            CatalogError::MergeConflict(s) => {
                penguin_core::error::PenguinError::Internal(format!("Merge conflict: {}", s))
            }
            CatalogError::SchemaMismatch(s) => penguin_core::error::PenguinError::Schema(s),
            CatalogError::InvalidState(s) => {
                penguin_core::error::PenguinError::Internal(format!("Invalid state: {}", s))
            }
            CatalogError::Storage(s) => penguin_core::error::PenguinError::Storage(s),
            CatalogError::Io(e) => penguin_core::error::PenguinError::Io(e),
            CatalogError::Serialization(e) => penguin_core::error::PenguinError::Serialization(e),
            CatalogError::Configuration(s) => penguin_core::error::PenguinError::Configuration(s),
            CatalogError::PermissionDenied(s) => {
                penguin_core::error::PenguinError::Internal(format!("Permission denied: {}", s))
            }
            CatalogError::NotImplemented(s) => penguin_core::error::PenguinError::NotImplemented(s),
            CatalogError::Internal(s) => penguin_core::error::PenguinError::Internal(s),
        }
    }
}

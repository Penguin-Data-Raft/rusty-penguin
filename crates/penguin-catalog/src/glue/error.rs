//! Error types for Glue Catalog operations
//!
//! This module provides error types for AWS Glue catalog operations,
//! including SDK errors, validation errors, and mapping to catalog errors.

use std::fmt;

/// Main error type for Glue Catalog operations
#[derive(Debug)]
pub enum GlueError {
    /// AWS SDK error
    Sdk(SdkError),

    /// Configuration error
    Config(super::config::ConfigError),

    /// Resource not found (database or table)
    NotFound(NotFoundError),

    /// Resource already exists
    AlreadyExists(AlreadyExistsError),

    /// Invalid input or parameters
    InvalidInput(String),

    /// Access denied
    AccessDenied(String),

    /// Metadata parsing error
    MetadataParsing(String),

    /// IO error (reading/writing metadata files)
    Io(std::io::Error),

    /// JSON serialization error
    Json(serde_json::Error),
}

impl std::error::Error for GlueError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Sdk(e) => Some(e),
            Self::Config(e) => Some(e),
            Self::NotFound(e) => Some(e),
            Self::AlreadyExists(e) => Some(e),
            Self::Io(e) => Some(e),
            Self::Json(e) => Some(e),
            _ => None,
        }
    }
}

impl fmt::Display for GlueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sdk(e) => write!(f, "AWS SDK error: {}", e),
            Self::Config(e) => write!(f, "Configuration error: {}", e),
            Self::NotFound(e) => write!(f, "Not found: {}", e),
            Self::AlreadyExists(e) => write!(f, "Already exists: {}", e),
            Self::InvalidInput(msg) => write!(f, "Invalid input: {}", msg),
            Self::AccessDenied(msg) => write!(f, "Access denied: {}", msg),
            Self::MetadataParsing(msg) => write!(f, "Metadata parsing error: {}", msg),
            Self::Io(e) => write!(f, "IO error: {}", e),
            Self::Json(e) => write!(f, "JSON error: {}", e),
        }
    }
}

/// AWS SDK error wrapper
#[derive(Debug)]
pub struct SdkError {
    pub message: String,
    pub code: Option<String>,
    pub request_id: Option<String>,
}

impl std::error::Error for SdkError {}

impl fmt::Display for SdkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (&self.code, &self.request_id) {
            (Some(code), Some(req_id)) => {
                write!(f, "[{}] {} (request_id: {})", code, self.message, req_id)
            }
            (Some(code), None) => write!(f, "[{}] {}", code, self.message),
            (None, Some(req_id)) => write!(f, "{} (request_id: {})", self.message, req_id),
            (None, None) => write!(f, "{}", self.message),
        }
    }
}

/// Resource not found error
#[derive(Debug)]
pub struct NotFoundError {
    pub resource_type: ResourceType,
    pub resource_name: String,
}

impl std::error::Error for NotFoundError {}

impl fmt::Display for NotFoundError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:?} not found: {}",
            self.resource_type, self.resource_name
        )
    }
}

/// Resource already exists error
#[derive(Debug)]
pub struct AlreadyExistsError {
    pub resource_type: ResourceType,
    pub resource_name: String,
}

impl std::error::Error for AlreadyExistsError {}

impl fmt::Display for AlreadyExistsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:?} already exists: {}",
            self.resource_type, self.resource_name
        )
    }
}

/// Types of resources in Glue catalog
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceType {
    Database,
    Table,
}

/// Result type for Glue operations
pub type GlueResult<T> = Result<T, GlueError>;

// Conversion from config errors
impl From<super::config::ConfigError> for GlueError {
    fn from(err: super::config::ConfigError) -> Self {
        GlueError::Config(err)
    }
}

impl From<std::io::Error> for GlueError {
    fn from(err: std::io::Error) -> Self {
        GlueError::Io(err)
    }
}

impl From<serde_json::Error> for GlueError {
    fn from(err: serde_json::Error) -> Self {
        GlueError::Json(err)
    }
}

/// Convert GlueError to penguin_core::PenguinError
impl From<GlueError> for penguin_core::PenguinError {
    fn from(err: GlueError) -> Self {
        match err {
            GlueError::NotFound(e) => match e.resource_type {
                ResourceType::Database => {
                    penguin_core::PenguinError::NamespaceNotFound(e.resource_name)
                }
                ResourceType::Table => penguin_core::PenguinError::TableNotFound(e.resource_name),
            },
            GlueError::AlreadyExists(e) => penguin_core::PenguinError::Internal(format!(
                "{:?} already exists: {}",
                e.resource_type, e.resource_name
            )),
            GlueError::AccessDenied(msg) => {
                penguin_core::PenguinError::Internal(format!("Access denied: {}", msg))
            }
            GlueError::InvalidInput(msg) => {
                penguin_core::PenguinError::Internal(format!("Invalid input: {}", msg))
            }
            GlueError::MetadataParsing(msg) => penguin_core::PenguinError::InvalidMetadata(msg),
            GlueError::Config(e) => penguin_core::PenguinError::Configuration(e.to_string()),
            GlueError::Sdk(e) => {
                penguin_core::PenguinError::Internal(format!("AWS SDK error: {}", e))
            }
            GlueError::Io(e) => penguin_core::PenguinError::Io(e),
            GlueError::Json(e) => penguin_core::PenguinError::Serialization(e),
        }
    }
}

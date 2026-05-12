//! Error types for REST Catalog operations
//!
//! This module provides a comprehensive error type hierarchy for REST catalog
//! operations, including HTTP errors, authentication failures, and data errors.

use std::fmt;

/// Main error type for REST Catalog operations
#[derive(Debug)]
pub enum RestError {
    /// HTTP request failed
    Http(HttpError),

    /// Authentication error
    Auth(super::auth::AuthError),

    /// Invalid response from server
    Response(ResponseError),

    /// Configuration error
    Config(ConfigError),

    /// Serialization/deserialization error
    Serde(SerdeError),

    /// Connection error
    Connection(ConnectionError),

    /// Rate limit exceeded
    RateLimited(RateLimitError),

    /// Resource not found
    NotFound(NotFoundError),

    /// Conflict with existing resource
    Conflict(ConflictError),
}

impl std::error::Error for RestError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Http(e) => Some(e),
            Self::Auth(e) => Some(e),
            Self::Response(e) => Some(e),
            Self::Config(e) => Some(e),
            Self::Serde(e) => Some(e),
            Self::Connection(e) => Some(e),
            Self::RateLimited(e) => Some(e),
            Self::NotFound(e) => Some(e),
            Self::Conflict(e) => Some(e),
        }
    }
}

impl fmt::Display for RestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Http(e) => write!(f, "HTTP error: {}", e),
            Self::Auth(e) => write!(f, "Authentication error: {}", e),
            Self::Response(e) => write!(f, "Response error: {}", e),
            Self::Config(e) => write!(f, "Configuration error: {}", e),
            Self::Serde(e) => write!(f, "Serialization error: {}", e),
            Self::Connection(e) => write!(f, "Connection error: {}", e),
            Self::RateLimited(e) => write!(f, "Rate limited: {}", e),
            Self::NotFound(e) => write!(f, "Not found: {}", e),
            Self::Conflict(e) => write!(f, "Conflict: {}", e),
        }
    }
}

/// HTTP request error with status code and message
#[derive(Debug)]
pub struct HttpError {
    pub status_code: u16,
    pub message: String,
    pub request_id: Option<String>,
}

impl std::error::Error for HttpError {}

impl fmt::Display for HttpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.request_id {
            Some(id) => write!(
                f,
                "HTTP {} (request_id: {}): {}",
                self.status_code, id, self.message
            ),
            None => write!(f, "HTTP {}: {}", self.status_code, self.message),
        }
    }
}

impl HttpError {
    /// Create a new HTTP error
    pub fn new(status_code: u16, message: impl Into<String>) -> Self {
        Self {
            status_code,
            message: message.into(),
            request_id: None,
        }
    }

    /// Add a request ID to the error
    pub fn with_request_id(mut self, request_id: impl Into<String>) -> Self {
        self.request_id = Some(request_id.into());
        self
    }

    /// Check if this is a retryable error (5xx or specific 4xx)
    pub fn is_retryable(&self) -> bool {
        matches!(self.status_code, 408 | 429 | 500..=599)
    }

    /// Check if this is a server error (5xx)
    pub fn is_server_error(&self) -> bool {
        (500..600).contains(&self.status_code)
    }

    /// Check if this is a client error (4xx)
    pub fn is_client_error(&self) -> bool {
        (400..500).contains(&self.status_code)
    }
}

/// Response parsing error
#[derive(Debug)]
pub struct ResponseError {
    pub message: String,
    pub body: Option<String>,
}

impl std::error::Error for ResponseError {}

impl fmt::Display for ResponseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.body {
            Some(body) => write!(f, "{}: {}", self.message, body),
            None => write!(f, "{}", self.message),
        }
    }
}

impl ResponseError {
    /// Create a new response error
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            body: None,
        }
    }

    /// Add response body context
    pub fn with_body(mut self, body: impl Into<String>) -> Self {
        self.body = Some(body.into());
        self
    }
}

/// Configuration error
#[derive(Debug)]
pub struct ConfigError {
    pub field: String,
    pub message: String,
}

impl std::error::Error for ConfigError {}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Invalid configuration for '{}': {}",
            self.field, self.message
        )
    }
}

impl ConfigError {
    /// Create a new configuration error
    pub fn new(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            field: field.into(),
            message: message.into(),
        }
    }

    /// Create a missing field error
    pub fn missing(field: impl Into<String>) -> Self {
        Self::new(field.into(), "field is required but was not provided")
    }

    /// Create an invalid value error
    pub fn invalid(field: impl Into<String>, reason: impl Into<String>) -> Self {
        Self::new(field, reason)
    }
}

/// Serialization/deserialization error
#[derive(Debug)]
pub struct SerdeError {
    pub operation: String,
    pub message: String,
    pub source: Option<Box<dyn std::error::Error + Send + Sync>>,
}

impl std::error::Error for SerdeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.source
            .as_ref()
            .map(|e| e.as_ref() as &(dyn std::error::Error + 'static))
    }
}

impl fmt::Display for SerdeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} failed: {}", self.operation, self.message)
    }
}

impl SerdeError {
    /// Create a serialization error
    pub fn serialize(message: impl Into<String>) -> Self {
        Self {
            operation: "Serialization".to_string(),
            message: message.into(),
            source: None,
        }
    }

    /// Create a deserialization error
    pub fn deserialize(message: impl Into<String>) -> Self {
        Self {
            operation: "Deserialization".to_string(),
            message: message.into(),
            source: None,
        }
    }
}

/// Connection error
#[derive(Debug)]
pub struct ConnectionError {
    pub message: String,
    pub is_timeout: bool,
}

impl std::error::Error for ConnectionError {}

impl fmt::Display for ConnectionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_timeout {
            write!(f, "Connection timeout: {}", self.message)
        } else {
            write!(f, "Connection failed: {}", self.message)
        }
    }
}

impl ConnectionError {
    /// Create a new connection error
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            is_timeout: false,
        }
    }

    /// Create a timeout error
    pub fn timeout(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            is_timeout: true,
        }
    }
}

/// Rate limit error with retry information
#[derive(Debug)]
pub struct RateLimitError {
    pub retry_after_secs: Option<u64>,
    pub message: String,
}

impl std::error::Error for RateLimitError {}

impl fmt::Display for RateLimitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.retry_after_secs {
            Some(secs) => write!(f, "{} (retry after {} seconds)", self.message, secs),
            None => write!(f, "{}", self.message),
        }
    }
}

impl RateLimitError {
    /// Create a new rate limit error
    pub fn new(message: impl Into<String>, retry_after: Option<u64>) -> Self {
        Self {
            retry_after_secs: retry_after,
            message: message.into(),
        }
    }
}

/// Resource not found error
#[derive(Debug)]
pub struct NotFoundError {
    pub resource_type: String,
    pub identifier: String,
}

impl std::error::Error for NotFoundError {}

impl fmt::Display for NotFoundError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} '{}' not found", self.resource_type, self.identifier)
    }
}

impl NotFoundError {
    /// Create a new not found error
    pub fn new(resource_type: impl Into<String>, identifier: impl Into<String>) -> Self {
        Self {
            resource_type: resource_type.into(),
            identifier: identifier.into(),
        }
    }

    /// Create a namespace not found error
    pub fn namespace(name: impl Into<String>) -> Self {
        Self::new("Namespace", name)
    }

    /// Create a table not found error
    pub fn table(name: impl Into<String>) -> Self {
        Self::new("Table", name)
    }
}

/// Conflict error for duplicate resources
#[derive(Debug)]
pub struct ConflictError {
    pub resource_type: String,
    pub identifier: String,
    pub message: String,
}

impl std::error::Error for ConflictError {}

impl fmt::Display for ConflictError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} '{}': {}",
            self.resource_type, self.identifier, self.message
        )
    }
}

impl ConflictError {
    /// Create a new conflict error
    pub fn new(
        resource_type: impl Into<String>,
        identifier: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            resource_type: resource_type.into(),
            identifier: identifier.into(),
            message: message.into(),
        }
    }

    /// Create a duplicate error
    pub fn already_exists(resource_type: impl Into<String>, identifier: impl Into<String>) -> Self {
        Self::new(resource_type, identifier, "already exists")
    }
}

// Conversion implementations for ergonomic error handling

impl From<super::auth::AuthError> for RestError {
    fn from(err: super::auth::AuthError) -> Self {
        Self::Auth(err)
    }
}

impl From<HttpError> for RestError {
    fn from(err: HttpError) -> Self {
        Self::Http(err)
    }
}

impl From<ResponseError> for RestError {
    fn from(err: ResponseError) -> Self {
        Self::Response(err)
    }
}

impl From<ConfigError> for RestError {
    fn from(err: ConfigError) -> Self {
        Self::Config(err)
    }
}

impl From<SerdeError> for RestError {
    fn from(err: SerdeError) -> Self {
        Self::Serde(err)
    }
}

impl From<ConnectionError> for RestError {
    fn from(err: ConnectionError) -> Self {
        Self::Connection(err)
    }
}

impl From<RateLimitError> for RestError {
    fn from(err: RateLimitError) -> Self {
        Self::RateLimited(err)
    }
}

impl From<NotFoundError> for RestError {
    fn from(err: NotFoundError) -> Self {
        Self::NotFound(err)
    }
}

impl From<ConflictError> for RestError {
    fn from(err: ConflictError) -> Self {
        Self::Conflict(err)
    }
}

/// Type alias for REST catalog results
pub type RestResult<T> = Result<T, RestError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_http_error_retryable() {
        assert!(HttpError::new(429, "Rate limited").is_retryable());
        assert!(HttpError::new(500, "Server error").is_retryable());
        assert!(HttpError::new(503, "Service unavailable").is_retryable());
        assert!(!HttpError::new(400, "Bad request").is_retryable());
        assert!(!HttpError::new(404, "Not found").is_retryable());
    }

    #[test]
    fn test_error_display() {
        let err = NotFoundError::table("my_table");
        assert_eq!(err.to_string(), "Table 'my_table' not found");

        let err = ConfigError::missing("uri");
        assert_eq!(
            err.to_string(),
            "Invalid configuration for 'uri': field is required but was not provided"
        );
    }
}

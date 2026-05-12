//! Configuration for REST Catalog Client
//!
//! Provides a builder pattern for constructing REST catalog configurations
//! with validation and sensible defaults.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::Duration;

/// Configuration for connecting to a REST catalog
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestCatalogConfig {
    /// Base URI of the REST catalog (e.g., "https://catalog.example.com")
    pub uri: String,

    /// Optional warehouse location override
    pub warehouse: Option<String>,

    /// Authentication configuration
    pub auth: AuthConfig,

    /// HTTP client configuration
    pub http: HttpConfig,

    /// Additional properties to send with requests
    pub properties: HashMap<String, String>,
}

impl RestCatalogConfig {
    /// Create a new builder for RestCatalogConfig
    pub fn builder() -> RestCatalogConfigBuilder {
        RestCatalogConfigBuilder::default()
    }
}

/// Authentication configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum AuthConfig {
    /// No authentication
    None,

    /// Bearer token authentication
    Bearer {
        token: String,
    },

    /// OAuth2 client credentials flow
    OAuth2 {
        client_id: String,
        client_secret: String,
        token_url: Option<String>,
        scope: Option<String>,
    },

    /// AWS SigV4 signing
    SigV4 {
        region: String,
        service: Option<String>,
    },
}

impl Default for AuthConfig {
    fn default() -> Self {
        Self::None
    }
}

/// HTTP client configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HttpConfig {
    /// Connection timeout in seconds
    #[serde(default = "default_connect_timeout_secs")]
    pub connect_timeout_secs: u64,

    /// Request timeout in seconds
    #[serde(default = "default_request_timeout_secs")]
    pub request_timeout_secs: u64,

    /// Maximum number of retry attempts
    #[serde(default = "default_max_retries")]
    pub max_retries: u32,

    /// Base delay between retries in milliseconds (exponential backoff)
    #[serde(default = "default_retry_delay_ms")]
    pub retry_delay_ms: u64,

    /// Custom headers to include in all requests
    #[serde(default)]
    pub headers: HashMap<String, String>,

    /// Whether to follow redirects
    #[serde(default = "default_follow_redirects")]
    pub follow_redirects: bool,
}

impl HttpConfig {
    /// Get connection timeout as Duration
    pub fn connect_timeout(&self) -> Duration {
        Duration::from_secs(self.connect_timeout_secs)
    }

    /// Get request timeout as Duration
    pub fn request_timeout(&self) -> Duration {
        Duration::from_secs(self.request_timeout_secs)
    }

    /// Get retry delay as Duration
    pub fn retry_delay(&self) -> Duration {
        Duration::from_millis(self.retry_delay_ms)
    }
}

impl Default for HttpConfig {
    fn default() -> Self {
        Self {
            connect_timeout_secs: default_connect_timeout_secs(),
            request_timeout_secs: default_request_timeout_secs(),
            max_retries: default_max_retries(),
            retry_delay_ms: default_retry_delay_ms(),
            headers: HashMap::new(),
            follow_redirects: default_follow_redirects(),
        }
    }
}

fn default_connect_timeout_secs() -> u64 {
    10
}

fn default_request_timeout_secs() -> u64 {
    30
}

fn default_max_retries() -> u32 {
    3
}

fn default_retry_delay_ms() -> u64 {
    100
}

fn default_follow_redirects() -> bool {
    true
}

/// Builder for RestCatalogConfig
#[derive(Debug, Default)]
pub struct RestCatalogConfigBuilder {
    uri: Option<String>,
    warehouse: Option<String>,
    auth: AuthConfig,
    http: HttpConfig,
    properties: HashMap<String, String>,
}

impl RestCatalogConfigBuilder {
    /// Set the base URI of the REST catalog
    pub fn uri(mut self, uri: impl Into<String>) -> Self {
        self.uri = Some(uri.into());
        self
    }

    /// Set the warehouse location
    pub fn warehouse(mut self, warehouse: impl Into<String>) -> Self {
        self.warehouse = Some(warehouse.into());
        self
    }

    /// Use bearer token authentication
    pub fn with_bearer_token(mut self, token: impl Into<String>) -> Self {
        self.auth = AuthConfig::Bearer {
            token: token.into(),
        };
        self
    }

    /// Use OAuth2 client credentials authentication
    pub fn with_oauth2(
        mut self,
        client_id: impl Into<String>,
        client_secret: impl Into<String>,
    ) -> Self {
        self.auth = AuthConfig::OAuth2 {
            client_id: client_id.into(),
            client_secret: client_secret.into(),
            token_url: None,
            scope: None,
        };
        self
    }

    /// Use OAuth2 with custom token URL
    pub fn with_oauth2_full(
        mut self,
        client_id: impl Into<String>,
        client_secret: impl Into<String>,
        token_url: impl Into<String>,
        scope: Option<String>,
    ) -> Self {
        self.auth = AuthConfig::OAuth2 {
            client_id: client_id.into(),
            client_secret: client_secret.into(),
            token_url: Some(token_url.into()),
            scope,
        };
        self
    }

    /// Use AWS SigV4 signing
    pub fn with_sigv4(mut self, region: impl Into<String>) -> Self {
        self.auth = AuthConfig::SigV4 {
            region: region.into(),
            service: None,
        };
        self
    }

    /// Set connection timeout
    pub fn connect_timeout(mut self, timeout: Duration) -> Self {
        self.http.connect_timeout_secs = timeout.as_secs();
        self
    }

    /// Set request timeout
    pub fn request_timeout(mut self, timeout: Duration) -> Self {
        self.http.request_timeout_secs = timeout.as_secs();
        self
    }

    /// Set maximum retry attempts
    pub fn max_retries(mut self, retries: u32) -> Self {
        self.http.max_retries = retries;
        self
    }

    /// Add a custom header
    pub fn header(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.http.headers.insert(key.into(), value.into());
        self
    }

    /// Add a property
    pub fn property(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.properties.insert(key.into(), value.into());
        self
    }

    /// Build the configuration
    pub fn build(self) -> Result<RestCatalogConfig, ConfigError> {
        let uri = self.uri.ok_or(ConfigError::MissingField("uri"))?;

        // Validate URI format
        if !uri.starts_with("http://") && !uri.starts_with("https://") {
            return Err(ConfigError::InvalidUri(uri));
        }

        Ok(RestCatalogConfig {
            uri,
            warehouse: self.warehouse,
            auth: self.auth,
            http: self.http,
            properties: self.properties,
        })
    }
}

/// Configuration errors
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("Missing required field: {0}")]
    MissingField(&'static str),

    #[error("Invalid URI: {0}")]
    InvalidUri(String),

    #[error("Invalid configuration: {0}")]
    Invalid(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_builder_basic() {
        let config = RestCatalogConfig::builder()
            .uri("https://catalog.example.com")
            .warehouse("s3://bucket/warehouse")
            .build()
            .unwrap();

        assert_eq!(config.uri, "https://catalog.example.com");
        assert_eq!(config.warehouse, Some("s3://bucket/warehouse".to_string()));
    }

    #[test]
    fn test_builder_with_oauth2() {
        let config = RestCatalogConfig::builder()
            .uri("https://catalog.example.com")
            .with_oauth2("my-client", "my-secret")
            .build()
            .unwrap();

        match config.auth {
            AuthConfig::OAuth2 { client_id, .. } => {
                assert_eq!(client_id, "my-client");
            }
            _ => panic!("Expected OAuth2 auth"),
        }
    }

    #[test]
    fn test_builder_missing_uri() {
        let result = RestCatalogConfig::builder().build();
        assert!(result.is_err());
    }

    #[test]
    fn test_builder_invalid_uri() {
        let result = RestCatalogConfig::builder()
            .uri("not-a-valid-uri")
            .build();
        assert!(result.is_err());
    }
}

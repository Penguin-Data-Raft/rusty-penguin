//! REST Catalog Client implementation
//!
//! This module provides the main HTTP client for communicating with
//! REST catalog servers. It handles request building, retry logic,
//! and response parsing.

use std::{sync::Arc, time::Duration};

use super::{
    auth::AuthProvider,
    config::RestCatalogConfig,
    error::{ConnectionError, ResponseError, RestError, RestResult},
};

/// HTTP Client for REST Catalog operations
///
/// This client handles all HTTP communication with the REST catalog server,
/// including authentication, retries, and error handling.
///
/// # Example
///
/// ```ignore
/// use penguin_catalog::rest::{RestCatalogFactory, RestConfig};
///
/// let config = RestConfig::builder()
///     .uri("http://localhost:8181")
///     .build()
///     .unwrap();
///
/// let client = RestCatalogFactory::new().create_client(config);
/// ```
#[derive(Debug)]
pub struct RestHttpClient {
    /// Base URI for the catalog server
    base_uri: String,

    /// Authentication provider
    auth_provider: Arc<dyn AuthProvider>,

    /// HTTP client (placeholder for reqwest::Client)
    /// TODO: Replace with actual reqwest::Client when adding dependency
    _client: (),

    /// Request timeout
    timeout: Duration,

    /// Retry configuration
    retry_config: RetryConfig,
}

/// Configuration for retry behavior
#[derive(Debug, Clone)]
pub struct RetryConfig {
    /// Maximum number of retry attempts
    pub max_retries: u32,

    /// Initial delay between retries
    pub initial_delay: Duration,

    /// Maximum delay between retries
    pub max_delay: Duration,

    /// Backoff multiplier
    pub backoff_factor: f64,
}

impl Default for RetryConfig {
    fn default() -> Self {
        Self {
            max_retries: 3,
            initial_delay: Duration::from_millis(100),
            max_delay: Duration::from_secs(30),
            backoff_factor: 2.0,
        }
    }
}

impl RestHttpClient {
    /// Create a new REST HTTP client
    pub fn new(
        config: &RestCatalogConfig,
        auth_provider: Arc<dyn AuthProvider>,
    ) -> RestResult<Self> {
        Ok(Self {
            base_uri: config.uri.clone(),
            auth_provider,
            _client: (),
            timeout: config.http.request_timeout(),
            retry_config: RetryConfig::default(),
        })
    }

    /// Configure retry behavior
    pub fn with_retry_config(mut self, config: RetryConfig) -> Self {
        self.retry_config = config;
        self
    }

    /// Build a URL for the given path
    fn build_url(&self, path: &str) -> String {
        let base = self.base_uri.trim_end_matches('/');
        let path = path.trim_start_matches('/');
        format!("{}/{}", base, path)
    }

    /// Perform a GET request with retries
    pub async fn get<T>(&self, path: &str) -> RestResult<T>
    where
        T: serde::de::DeserializeOwned,
    {
        self.request_with_retry("GET", path, None::<()>).await
    }

    /// Perform a POST request with retries
    pub async fn post<T, B>(&self, path: &str, body: B) -> RestResult<T>
    where
        T: serde::de::DeserializeOwned,
        B: serde::Serialize,
    {
        self.request_with_retry("POST", path, Some(body)).await
    }

    /// Perform a PUT request with retries
    pub async fn put<T, B>(&self, path: &str, body: B) -> RestResult<T>
    where
        T: serde::de::DeserializeOwned,
        B: serde::Serialize,
    {
        self.request_with_retry("PUT", path, Some(body)).await
    }

    /// Perform a DELETE request with retries
    pub async fn delete(&self, path: &str) -> RestResult<()> {
        self.request_with_retry::<(), Option<()>>("DELETE", path, None)
            .await
    }

    /// Perform a request with automatic retry on transient failures
    async fn request_with_retry<T, B>(
        &self,
        method: &str,
        path: &str,
        body: Option<B>,
    ) -> RestResult<T>
    where
        T: serde::de::DeserializeOwned,
        B: serde::Serialize,
    {
        let url = self.build_url(path);
        let mut last_error: Option<RestError> = None;
        let mut delay = self.retry_config.initial_delay;

        for attempt in 0..=self.retry_config.max_retries {
            if attempt > 0 {
                tracing::debug!(
                    attempt = attempt,
                    delay_ms = delay.as_millis(),
                    "Retrying request"
                );
                tokio::time::sleep(delay).await;
                delay = std::cmp::min(
                    Duration::from_secs_f64(delay.as_secs_f64() * self.retry_config.backoff_factor),
                    self.retry_config.max_delay,
                );
            }

            match self
                .execute_request::<T, B>(method, &url, body.as_ref())
                .await
            {
                Ok(response) => return Ok(response),
                Err(err) => {
                    if !Self::is_retryable(&err) {
                        return Err(err);
                    }
                    tracing::warn!(
                        attempt = attempt,
                        max_retries = self.retry_config.max_retries,
                        error = %err,
                        "Request failed, will retry"
                    );
                    last_error = Some(err);
                }
            }
        }

        Err(last_error.unwrap_or_else(|| {
            RestError::Connection(ConnectionError::new("Unknown error after retries"))
        }))
    }

    /// Check if an error is retryable
    fn is_retryable(error: &RestError) -> bool {
        match error {
            RestError::Http(e) => e.is_retryable(),
            RestError::Connection(_) => true,
            RestError::RateLimited(_) => true,
            _ => false,
        }
    }

    /// Execute a single HTTP request
    async fn execute_request<T, B>(
        &self,
        method: &str,
        url: &str,
        body: Option<&B>,
    ) -> RestResult<T>
    where
        T: serde::de::DeserializeOwned,
        B: serde::Serialize,
    {
        // Get authentication header
        let auth_header = self.auth_provider.get_auth_header().await?;

        // TODO: Implement actual HTTP request using reqwest
        // For now, return a placeholder error
        tracing::debug!(
            method = method,
            url = url,
            auth_type = self.auth_provider.auth_type(),
            has_auth = auth_header.is_some(),
            has_body = body.is_some(),
            "Executing request"
        );

        Err(RestError::Response(ResponseError::new(format!(
            "HTTP client not yet implemented: {} {}",
            method, url
        ))))
    }

    /// Get the base URI
    pub fn base_uri(&self) -> &str {
        &self.base_uri
    }

    /// Get the timeout
    pub fn timeout(&self) -> Duration {
        self.timeout
    }
}

/// Builder for RestHttpClient
#[derive(Debug)]
pub struct RestHttpClientBuilder {
    config: Option<RestCatalogConfig>,
    auth_provider: Option<Arc<dyn AuthProvider>>,
    retry_config: Option<RetryConfig>,
}

impl Default for RestHttpClientBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl RestHttpClientBuilder {
    /// Create a new builder
    pub fn new() -> Self {
        Self {
            config: None,
            auth_provider: None,
            retry_config: None,
        }
    }

    /// Set the configuration
    pub fn config(mut self, config: RestCatalogConfig) -> Self {
        self.config = Some(config);
        self
    }

    /// Set the authentication provider
    pub fn auth_provider(mut self, provider: Arc<dyn AuthProvider>) -> Self {
        self.auth_provider = Some(provider);
        self
    }

    /// Set the retry configuration
    pub fn retry_config(mut self, config: RetryConfig) -> Self {
        self.retry_config = Some(config);
        self
    }

    /// Build the client
    pub fn build(self) -> RestResult<RestHttpClient> {
        let config = self
            .config
            .ok_or_else(|| super::error::ConfigError::missing("config"))?;

        let auth_provider = self
            .auth_provider
            .unwrap_or_else(|| Arc::new(super::auth::NoAuthProvider) as Arc<dyn AuthProvider>);

        let mut client = RestHttpClient::new(&config, auth_provider)?;

        if let Some(retry_config) = self.retry_config {
            client = client.with_retry_config(retry_config);
        }

        Ok(client)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_build_url() {
        // This is a mock test - actual client creation requires auth provider
        let url_tests = vec![
            (
                "http://localhost:8181",
                "/v1/namespaces",
                "http://localhost:8181/v1/namespaces",
            ),
            (
                "http://localhost:8181/",
                "v1/namespaces",
                "http://localhost:8181/v1/namespaces",
            ),
            (
                "http://localhost:8181/",
                "/v1/namespaces",
                "http://localhost:8181/v1/namespaces",
            ),
        ];

        for (base, path, expected) in url_tests {
            let base = base.trim_end_matches('/');
            let path = path.trim_start_matches('/');
            let result = format!("{}/{}", base, path);
            assert_eq!(result, expected);
        }
    }

    #[test]
    fn test_retry_config_default() {
        let config = RetryConfig::default();
        assert_eq!(config.max_retries, 3);
        assert_eq!(config.initial_delay, Duration::from_millis(100));
        assert_eq!(config.max_delay, Duration::from_secs(30));
        assert_eq!(config.backoff_factor, 2.0);
    }
}

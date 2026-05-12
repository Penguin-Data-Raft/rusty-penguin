//! REST Catalog Factory
//!
//! Factory pattern implementation for creating RestCatalog instances.
//! This module handles the complexity of configuring HTTP clients,
//! authentication providers, and catalog instances.

use super::auth::{AuthProvider, BearerTokenProvider, NoAuthProvider, OAuth2TokenProvider};
use super::catalog::RestCatalog;
use super::client::RestHttpClient;
use super::config::{AuthConfig, RestCatalogConfig};
use super::error::RestResult;
use std::sync::Arc;

/// Factory for creating REST Catalog instances
///
/// The factory pattern encapsulates the complexity of:
/// - Configuring HTTP clients with appropriate settings
/// - Setting up authentication providers based on config
/// - Creating properly initialized catalog instances
///
/// # Example
///
/// ```rust,ignore
/// use penguin_catalog::rest::{RestCatalogFactory, RestCatalogConfig};
///
/// let factory = RestCatalogFactory::new();
///
/// let config = RestCatalogConfig::builder()
///     .uri("https://catalog.example.com")
///     .warehouse("s3://my-bucket/warehouse")
///     .with_bearer_token("my-token")
///     .build()?;
///
/// let catalog = factory.create(config).await?;
/// ```
#[derive(Debug, Default)]
pub struct RestCatalogFactory {
    /// Optional custom HTTP client builder
    /// Allows injection of custom HTTP client configuration
    _custom_client_builder: Option<()>,
}

impl RestCatalogFactory {
    /// Create a new factory with default settings
    pub fn new() -> Self {
        Self {
            _custom_client_builder: None,
        }
    }

    /// Create a REST catalog from configuration
    ///
    /// This is the main entry point for creating catalog instances.
    /// The factory will:
    /// 1. Create the appropriate authentication provider
    /// 2. Configure the HTTP client
    /// 3. Return a ready-to-use catalog instance
    pub async fn create(&self, config: RestCatalogConfig) -> RestResult<RestCatalog> {
        // Create auth provider based on config
        let auth_provider = self.create_auth_provider(&config);

        // Create HTTP client
        let http_client = RestHttpClient::new(&config, auth_provider)?;

        // Create catalog
        let catalog = RestCatalog::new(config, http_client);

        // TODO: Optionally fetch catalog configuration from server
        // catalog.initialize().await?;

        Ok(catalog)
    }

    /// Create a catalog with explicit authentication provider
    ///
    /// Use this when you need custom authentication that isn't
    /// covered by the standard configuration options.
    pub async fn create_with_auth(
        &self,
        config: RestCatalogConfig,
        auth_provider: Arc<dyn AuthProvider>,
    ) -> RestResult<RestCatalog> {
        let http_client = RestHttpClient::new(&config, auth_provider)?;
        let catalog = RestCatalog::new(config, http_client);
        Ok(catalog)
    }

    /// Create an authentication provider based on configuration
    fn create_auth_provider(&self, config: &RestCatalogConfig) -> Arc<dyn AuthProvider> {
        match &config.auth {
            AuthConfig::None => Arc::new(NoAuthProvider),

            AuthConfig::Bearer { token } => {
                Arc::new(BearerTokenProvider::new(token.clone()))
            }

            AuthConfig::OAuth2 {
                client_id,
                client_secret,
                token_url,
                scope,
            } => {
                let token_endpoint = token_url
                    .clone()
                    .unwrap_or_else(|| format!("{}/v1/oauth/tokens", config.uri));
                Arc::new(OAuth2TokenProvider::new(
                    client_id.clone(),
                    client_secret.clone(),
                    token_endpoint,
                    scope.clone(),
                ))
            }

            AuthConfig::SigV4 { region, service } => {
                // TODO: Implement SigV4 provider
                tracing::warn!(
                    region = %region,
                    service = ?service,
                    "SigV4 authentication not yet implemented, falling back to no auth"
                );
                Arc::new(NoAuthProvider)
            }
        }
    }
}

/// Builder for RestCatalogFactory
///
/// Allows customization of factory behavior before creating catalogs.
#[derive(Debug, Default)]
pub struct RestCatalogFactoryBuilder {
    // Future: custom HTTP client settings, connection pools, etc.
}

impl RestCatalogFactoryBuilder {
    /// Create a new builder
    pub fn new() -> Self {
        Self::default()
    }

    /// Build the factory
    pub fn build(self) -> RestCatalogFactory {
        RestCatalogFactory::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_factory_creation() {
        let factory = RestCatalogFactory::new();
        // Factory should be created successfully
        assert!(factory._custom_client_builder.is_none());
    }

    #[test]
    fn test_factory_builder() {
        let factory = RestCatalogFactoryBuilder::new().build();
        assert!(factory._custom_client_builder.is_none());
    }
}

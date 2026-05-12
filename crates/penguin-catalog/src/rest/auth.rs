//! Authentication providers for REST Catalog
//!
//! This module provides various authentication mechanisms for connecting
//! to REST catalogs. Each provider implements the `AuthProvider` trait.

use std::sync::Arc;

use async_trait::async_trait;
use tokio::sync::RwLock;

/// Trait for authentication providers
///
/// Implementations are responsible for:
/// - Providing authentication headers for requests
/// - Refreshing tokens when needed
/// - Handling authentication errors
#[async_trait]
pub trait AuthProvider: Send + Sync + std::fmt::Debug {
    /// Get the authentication header value
    ///
    /// Returns the header value to be used in the Authorization header,
    /// e.g., "Bearer <token>" or the full header for SigV4.
    async fn get_auth_header(&self) -> Result<Option<String>, AuthError>;

    /// Check if credentials need to be refreshed
    async fn needs_refresh(&self) -> bool;

    /// Refresh the credentials
    async fn refresh(&self) -> Result<(), AuthError>;

    /// Get the authentication type name for logging
    fn auth_type(&self) -> &'static str;
}

/// No authentication provider
#[derive(Debug, Default)]
pub struct NoAuthProvider;

#[async_trait]
impl AuthProvider for NoAuthProvider {
    async fn get_auth_header(&self) -> Result<Option<String>, AuthError> {
        Ok(None)
    }

    async fn needs_refresh(&self) -> bool {
        false
    }

    async fn refresh(&self) -> Result<(), AuthError> {
        Ok(())
    }

    fn auth_type(&self) -> &'static str {
        "none"
    }
}

/// Bearer token authentication provider
///
/// Simple static token authentication. The token is provided at creation
/// time and does not expire or refresh automatically.
#[derive(Debug)]
pub struct BearerTokenProvider {
    token: String,
}

impl BearerTokenProvider {
    /// Create a new bearer token provider
    pub fn new(token: impl Into<String>) -> Self {
        Self {
            token: token.into(),
        }
    }
}

#[async_trait]
impl AuthProvider for BearerTokenProvider {
    async fn get_auth_header(&self) -> Result<Option<String>, AuthError> {
        Ok(Some(format!("Bearer {}", self.token)))
    }

    async fn needs_refresh(&self) -> bool {
        false
    }

    async fn refresh(&self) -> Result<(), AuthError> {
        // Static token, nothing to refresh
        Ok(())
    }

    fn auth_type(&self) -> &'static str {
        "bearer"
    }
}

/// OAuth2 client credentials provider
///
/// Handles OAuth2 client credentials flow with automatic token refresh.
/// Tokens are cached and refreshed before expiration.
#[derive(Debug)]
pub struct OAuth2TokenProvider {
    _client_id: String,
    _client_secret: String,
    _token_url: String,
    _scope: Option<String>,

    /// Cached token state
    state: Arc<RwLock<OAuth2TokenState>>,
}

#[derive(Debug, Default)]
struct OAuth2TokenState {
    access_token: Option<String>,
    expires_at: Option<std::time::Instant>,
}

impl OAuth2TokenProvider {
    /// Create a new OAuth2 provider
    pub fn new(
        client_id: impl Into<String>,
        client_secret: impl Into<String>,
        token_url: impl Into<String>,
        scope: Option<String>,
    ) -> Self {
        Self {
            _client_id: client_id.into(),
            _client_secret: client_secret.into(),
            _token_url: token_url.into(),
            _scope: scope,
            state: Arc::new(RwLock::new(OAuth2TokenState::default())),
        }
    }

    /// Fetch a new token from the OAuth2 server
    async fn fetch_token(&self) -> Result<(String, std::time::Duration), AuthError> {
        // TODO: Implement actual OAuth2 token fetch using reqwest
        // For now, return a placeholder error
        Err(AuthError::NotImplemented(
            "OAuth2 token fetch not yet implemented".to_string(),
        ))
    }
}

#[async_trait]
impl AuthProvider for OAuth2TokenProvider {
    async fn get_auth_header(&self) -> Result<Option<String>, AuthError> {
        // Check if we need to refresh first
        if self.needs_refresh().await {
            self.refresh().await?;
        }

        let state = self.state.read().await;
        match &state.access_token {
            Some(token) => Ok(Some(format!("Bearer {}", token))),
            None => Err(AuthError::NoToken),
        }
    }

    async fn needs_refresh(&self) -> bool {
        let state = self.state.read().await;

        match (&state.access_token, state.expires_at) {
            (None, _) => true, // No token yet
            (_, Some(expires_at)) => {
                // Refresh if within 60 seconds of expiration
                let buffer = std::time::Duration::from_secs(60);
                std::time::Instant::now() + buffer >= expires_at
            }
            (Some(_), None) => false, // Token exists, no expiration
        }
    }

    async fn refresh(&self) -> Result<(), AuthError> {
        let (token, expires_in) = self.fetch_token().await?;

        let mut state = self.state.write().await;
        state.access_token = Some(token);
        state.expires_at = Some(std::time::Instant::now() + expires_in);

        Ok(())
    }

    fn auth_type(&self) -> &'static str {
        "oauth2"
    }
}

/// AWS SigV4 authentication provider
///
/// Signs requests using AWS Signature Version 4 for AWS-hosted catalogs.
#[derive(Debug)]
pub struct SigV4Provider {
    _region: String,
    _service: String,
}

impl SigV4Provider {
    /// Create a new SigV4 provider
    pub fn new(region: impl Into<String>, service: Option<String>) -> Self {
        Self {
            _region: region.into(),
            _service: service.unwrap_or_else(|| "execute-api".to_string()),
        }
    }
}

#[async_trait]
impl AuthProvider for SigV4Provider {
    async fn get_auth_header(&self) -> Result<Option<String>, AuthError> {
        // TODO: Implement AWS SigV4 signing
        // This requires the full request context (method, path, body, etc.)
        // For now, return a placeholder error
        Err(AuthError::NotImplemented(
            "SigV4 signing not yet implemented".to_string(),
        ))
    }

    async fn needs_refresh(&self) -> bool {
        // SigV4 uses AWS credentials which may need refresh
        false
    }

    async fn refresh(&self) -> Result<(), AuthError> {
        // TODO: Refresh AWS credentials if needed
        Ok(())
    }

    fn auth_type(&self) -> &'static str {
        "sigv4"
    }
}

/// Authentication errors
#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    #[error("No token available")]
    NoToken,

    #[error("Token refresh failed: {0}")]
    RefreshFailed(String),

    #[error("Invalid credentials: {0}")]
    InvalidCredentials(String),

    #[error("Not implemented: {0}")]
    NotImplemented(String),

    #[error("HTTP error: {0}")]
    HttpError(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_no_auth_provider() {
        let provider = NoAuthProvider;
        assert_eq!(provider.get_auth_header().await.unwrap(), None);
        assert!(!provider.needs_refresh().await);
        assert_eq!(provider.auth_type(), "none");
    }

    #[tokio::test]
    async fn test_bearer_token_provider() {
        let provider = BearerTokenProvider::new("test-token");
        let header = provider.get_auth_header().await.unwrap();
        assert_eq!(header, Some("Bearer test-token".to_string()));
        assert!(!provider.needs_refresh().await);
        assert_eq!(provider.auth_type(), "bearer");
    }
}

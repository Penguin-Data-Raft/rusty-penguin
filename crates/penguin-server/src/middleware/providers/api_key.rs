//! API Key authentication provider

use async_trait::async_trait;

use super::super::auth_provider::{
    ApiKeyEntry, AuthError, AuthenticatedIdentity, CloudAuthProvider, Credentials,
    ProviderMetadata, ProviderType,
};

/// Simple API key authentication
pub struct ApiKeyProvider {
    keys: Vec<ApiKeyEntry>,
}

impl ApiKeyProvider {
    pub fn new(keys: Vec<ApiKeyEntry>) -> Self {
        Self { keys }
    }
}

#[async_trait]
impl CloudAuthProvider for ApiKeyProvider {
    fn name(&self) -> &str {
        "api_key"
    }

    fn can_handle(&self, auth_type: &str) -> bool {
        matches!(
            auth_type.to_lowercase().as_str(),
            "apikey" | "api-key" | "x-api-key"
        )
    }

    async fn authenticate(
        &self,
        credentials: &Credentials,
    ) -> Result<AuthenticatedIdentity, AuthError> {
        let key = match credentials {
            Credentials::ApiKey(k) => k,
            _ => return Err(AuthError::InvalidCredentials),
        };

        self.keys
            .iter()
            .find(|k| k.key == *key)
            .map(|k| AuthenticatedIdentity {
                id: k.name.clone().unwrap_or_else(|| "api_key_user".to_string()),
                name: k.name.clone().unwrap_or_else(|| "API Key User".to_string()),
                provider: ProviderType::ApiKey,
                provider_metadata: ProviderMetadata::ApiKey {
                    key_name: k.name.clone(),
                },
            })
            .ok_or(AuthError::InvalidCredentials)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_api_key_auth() {
        let provider = ApiKeyProvider::new(vec![ApiKeyEntry {
            key: "secret-key-123".to_string(),
            name: Some("test-key".to_string()),
        }]);

        // Valid key
        let result = provider
            .authenticate(&Credentials::ApiKey("secret-key-123".to_string()))
            .await;
        assert!(result.is_ok());
        let identity = result.unwrap();
        assert_eq!(identity.id, "test-key");

        // Invalid key
        let result = provider
            .authenticate(&Credentials::ApiKey("wrong-key".to_string()))
            .await;
        assert!(result.is_err());
    }
}

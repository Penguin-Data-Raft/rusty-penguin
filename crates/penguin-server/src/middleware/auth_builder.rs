//! Authentication service builder
//!
//! Provides a fluent API for configuring multi-provider authentication.

use std::sync::Arc;

use super::{
    auth_provider::{
        ApiKeyEntry, AuthError, AuthenticatedIdentity, AuthorizationConfig, AuthorizedUser,
        CloudAuthProvider, Credentials, JwtProviderConfig, RoleTemplate, UserMapping,
    },
    providers,
};

/// Built authentication service
pub struct AuthService {
    providers: Vec<Arc<dyn CloudAuthProvider>>,
    authorization: AuthorizationConfig,
    enabled: bool,
}

impl AuthService {
    /// Check if authentication is enabled
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Authenticate credentials and authorize the user
    pub async fn authenticate_and_authorize(
        &self,
        auth_type: &str,
        credentials: Credentials,
    ) -> Result<AuthorizedUser, AuthError> {
        // Find all providers that can handle this auth type
        let matching_providers: Vec<_> = self
            .providers
            .iter()
            .filter(|p| p.can_handle(auth_type))
            .collect();

        if matching_providers.is_empty() {
            return Err(AuthError::ConfigError(format!(
                "No provider for auth type: {}",
                auth_type
            )));
        }

        // Try each provider until one succeeds
        let mut last_error = None;
        for provider in matching_providers {
            match provider.authenticate(&credentials).await {
                Ok(identity) => {
                    // Authorize
                    return self.authorization.authorize(&identity);
                }
                Err(e) => {
                    last_error = Some(e);
                }
            }
        }

        // All providers failed
        Err(last_error.unwrap_or(AuthError::InvalidCredentials))
    }

    /// Get anonymous user for disabled auth
    pub fn anonymous_user(&self) -> AuthorizedUser {
        use super::auth_provider::{Permission, ProviderMetadata, ProviderType};

        AuthorizedUser {
            identity: AuthenticatedIdentity {
                id: "anonymous".to_string(),
                name: "Anonymous".to_string(),
                provider: ProviderType::ApiKey,
                provider_metadata: ProviderMetadata::ApiKey { key_name: None },
            },
            permissions: vec![Permission::Admin], // Full access when auth disabled
            allowed_namespaces: vec![],
            allowed_tables: vec![],
        }
    }
}

/// Builder for configuring authentication
pub struct AuthBuilder {
    providers: Vec<Arc<dyn CloudAuthProvider>>,
    user_mappings: Vec<UserMapping>,
    default_role: Option<RoleTemplate>,
    deny_unmapped: bool,
    enabled: bool,
}

impl AuthBuilder {
    /// Create a new auth builder
    pub fn new() -> Self {
        Self {
            providers: vec![],
            user_mappings: vec![],
            default_role: None,
            deny_unmapped: true,
            enabled: true,
        }
    }

    /// Enable or disable authentication
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Add API key authentication
    pub fn with_api_keys(mut self, keys: Vec<ApiKeyEntry>) -> Self {
        if !keys.is_empty() {
            self.providers
                .push(Arc::new(providers::api_key::ApiKeyProvider::new(keys)));
        }
        self
    }

    /// Add a single API key
    pub fn with_api_key(mut self, key: &str, name: Option<&str>) -> Self {
        let entry = ApiKeyEntry {
            key: key.to_string(),
            name: name.map(String::from),
        };
        // Check if we already have an API key provider
        // For simplicity, just add a new one (could merge in production)
        self.providers
            .push(Arc::new(providers::api_key::ApiKeyProvider::new(vec![
                entry,
            ])));
        self
    }

    /// Add JWT authentication
    pub fn with_jwt(mut self, config: JwtProviderConfig) -> Result<Self, AuthError> {
        let provider = providers::jwt::JwtProvider::new(config)?;
        self.providers.push(Arc::new(provider));
        Ok(self)
    }

    /// Add JWT with simple secret
    pub fn with_jwt_secret(self, secret: &str) -> Result<Self, AuthError> {
        self.with_jwt(JwtProviderConfig {
            secret: secret.to_string(),
            algorithm: "HS256".to_string(),
            issuer: None,
            audience: None,
        })
    }

    /// Add AWS IAM authentication
    pub async fn with_aws_iam(mut self, region: &str) -> Result<Self, AuthError> {
        let provider = providers::aws::AwsIamProvider::new(region).await?;
        self.providers.push(Arc::new(provider));
        Ok(self)
    }

    /// Add Azure AD authentication
    pub async fn with_azure_ad(mut self, tenant_id: &str) -> Result<Self, AuthError> {
        let provider = providers::azure::AzureAdProvider::new(tenant_id).await?;
        self.providers.push(Arc::new(provider));
        Ok(self)
    }

    /// Add GCP IAM authentication
    pub async fn with_gcp_iam(mut self, project_id: &str) -> Result<Self, AuthError> {
        let provider = providers::gcp::GcpIamProvider::new(project_id).await?;
        self.providers.push(Arc::new(provider));
        Ok(self)
    }

    /// Add a custom provider
    pub fn with_provider(mut self, provider: Arc<dyn CloudAuthProvider>) -> Self {
        self.providers.push(provider);
        self
    }

    /// Add a user mapping
    pub fn with_user_mapping(mut self, mapping: UserMapping) -> Self {
        self.user_mappings.push(mapping);
        self
    }

    /// Add an admin user/role
    pub fn with_admin(mut self, identity_pattern: &str) -> Self {
        self.user_mappings.push(UserMapping {
            identity_pattern: identity_pattern.to_string(),
            role: RoleTemplate::Admin,
            allowed_namespaces: vec![],
            allowed_tables: vec![],
            description: Some(format!("Admin: {}", identity_pattern)),
        });
        self
    }

    /// Add a viewer user/role
    pub fn with_viewer(mut self, identity_pattern: &str, namespaces: Vec<String>) -> Self {
        self.user_mappings.push(UserMapping {
            identity_pattern: identity_pattern.to_string(),
            role: RoleTemplate::Viewer,
            allowed_namespaces: namespaces,
            allowed_tables: vec![],
            description: Some(format!("Viewer: {}", identity_pattern)),
        });
        self
    }

    /// Add an analyst user/role
    pub fn with_analyst(mut self, identity_pattern: &str, namespaces: Vec<String>) -> Self {
        self.user_mappings.push(UserMapping {
            identity_pattern: identity_pattern.to_string(),
            role: RoleTemplate::Analyst,
            allowed_namespaces: namespaces,
            allowed_tables: vec![],
            description: Some(format!("Analyst: {}", identity_pattern)),
        });
        self
    }

    /// Add an engineer user/role
    pub fn with_engineer(mut self, identity_pattern: &str, namespaces: Vec<String>) -> Self {
        self.user_mappings.push(UserMapping {
            identity_pattern: identity_pattern.to_string(),
            role: RoleTemplate::Engineer,
            allowed_namespaces: namespaces,
            allowed_tables: vec![],
            description: Some(format!("Engineer: {}", identity_pattern)),
        });
        self
    }

    /// Set default role for unmapped users
    pub fn with_default_role(mut self, role: RoleTemplate) -> Self {
        self.default_role = Some(role);
        self
    }

    /// Allow or deny unmapped users
    pub fn deny_unmapped(mut self, deny: bool) -> Self {
        self.deny_unmapped = deny;
        self
    }

    /// Build the auth service
    pub fn build(self) -> AuthService {
        AuthService {
            providers: self.providers,
            authorization: AuthorizationConfig {
                user_mappings: self.user_mappings,
                default_role: self.default_role,
                deny_unmapped: self.deny_unmapped,
            },
            enabled: self.enabled,
        }
    }
}

impl Default for AuthBuilder {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::{super::auth_provider::Permission, *};

    #[tokio::test]
    async fn test_auth_builder() {
        let auth = AuthBuilder::new()
            .with_api_key("secret-key", Some("admin-key"))
            .with_admin("admin-key")
            .with_viewer("viewer-*", vec!["public".to_string()])
            .deny_unmapped(true)
            .build();

        assert!(auth.is_enabled());

        // Test API key auth
        let result = auth
            .authenticate_and_authorize("apikey", Credentials::ApiKey("secret-key".to_string()))
            .await;

        assert!(result.is_ok());
        let user = result.unwrap();
        assert!(user.has_permission(&Permission::Admin));
    }

    #[test]
    fn test_builder_fluent_api() {
        let _auth = AuthBuilder::new()
            .enabled(true)
            .with_api_key("key1", Some("admin"))
            .with_api_key("key2", Some("viewer"))
            .with_admin("admin")
            .with_viewer("viewer", vec!["public".to_string()])
            .with_analyst("analyst-*", vec![])
            .with_engineer("engineer-*", vec![])
            .deny_unmapped(false)
            .with_default_role(RoleTemplate::Viewer)
            .build();
    }
}

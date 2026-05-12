//! Cloud authentication provider trait and factory
//!
//! Provides a unified interface for authenticating users across different cloud
//! providers. The actual data access (S3/Azure/GCS) uses the server's
//! credentials - this is for authenticating *users* to the catalog service.

use std::{collections::HashSet, sync::Arc};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

/// Catalog permissions - what actions a user can perform
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    // Discovery
    ListNamespaces,
    ListTables,

    // Read operations
    GetTableMetadata,
    QueryTable,

    // Branch operations (WAP - Write-Audit-Publish)
    ListBranches,
    QueryBranch,
    CreateBranch,
    DeleteBranch,

    // Write operations (restricted)
    MergeToMain,
    FastForward,
    CherryPick,

    // Admin operations
    CreateTable,
    DropTable,
    CreateNamespace,
    DropNamespace,
    ManageUsers,

    // Full access
    Admin,
}

impl Permission {
    /// Check if this permission grants access to an action
    pub fn allows(&self, action: &Permission) -> bool {
        match self {
            Permission::Admin => true,
            p => p == action,
        }
    }

    /// Expand permission to all granted actions
    pub fn expand(&self) -> HashSet<Permission> {
        match self {
            Permission::Admin => {
                // Admin gets everything
                vec![
                    Permission::ListNamespaces,
                    Permission::ListTables,
                    Permission::GetTableMetadata,
                    Permission::QueryTable,
                    Permission::ListBranches,
                    Permission::QueryBranch,
                    Permission::CreateBranch,
                    Permission::DeleteBranch,
                    Permission::MergeToMain,
                    Permission::FastForward,
                    Permission::CherryPick,
                    Permission::CreateTable,
                    Permission::DropTable,
                    Permission::CreateNamespace,
                    Permission::DropNamespace,
                    Permission::ManageUsers,
                    Permission::Admin,
                ]
                .into_iter()
                .collect()
            }
            p => vec![p.clone()].into_iter().collect(),
        }
    }
}

/// Predefined role templates
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoleTemplate {
    /// Read-only: list and query tables/branches
    Viewer,
    /// Analyst: viewer + create/delete branches
    Analyst,
    /// Engineer: analyst + merge/fast-forward/cherry-pick
    Engineer,
    /// Admin: full access
    Admin,
    /// Custom: explicit permission list
    Custom(Vec<Permission>),
}

impl RoleTemplate {
    pub fn permissions(&self) -> Vec<Permission> {
        match self {
            RoleTemplate::Viewer => vec![
                Permission::ListNamespaces,
                Permission::ListTables,
                Permission::GetTableMetadata,
                Permission::QueryTable,
                Permission::ListBranches,
                Permission::QueryBranch,
            ],
            RoleTemplate::Analyst => {
                let mut perms = RoleTemplate::Viewer.permissions();
                perms.extend(vec![Permission::CreateBranch, Permission::DeleteBranch]);
                perms
            }
            RoleTemplate::Engineer => {
                let mut perms = RoleTemplate::Analyst.permissions();
                perms.extend(vec![
                    Permission::MergeToMain,
                    Permission::FastForward,
                    Permission::CherryPick,
                ]);
                perms
            }
            RoleTemplate::Admin => vec![Permission::Admin],
            RoleTemplate::Custom(perms) => perms.clone(),
        }
    }
}

/// Authenticated identity from any provider
#[derive(Debug, Clone)]
pub struct AuthenticatedIdentity {
    /// Unique identifier (email, ARN, service account, etc.)
    pub id: String,

    /// Display name
    pub name: String,

    /// Which provider authenticated this user
    pub provider: ProviderType,

    /// Provider-specific metadata
    pub provider_metadata: ProviderMetadata,
}

#[derive(Debug, Clone)]
pub enum ProviderType {
    ApiKey,
    Jwt,
    AwsIam,
    AzureAd,
    GcpIam,
}

#[derive(Debug, Clone)]
pub enum ProviderMetadata {
    ApiKey {
        key_name: Option<String>,
    },
    Jwt {
        issuer: Option<String>,
        claims: serde_json::Value,
    },
    AwsIam {
        arn: String,
        account_id: String,
    },
    AzureAd {
        tenant_id: String,
        object_id: String,
    },
    GcpIam {
        project_id: String,
        service_account: Option<String>,
    },
}

/// Result of authentication + authorization
#[derive(Debug, Clone)]
pub struct AuthorizedUser {
    pub identity: AuthenticatedIdentity,
    pub permissions: Vec<Permission>,
    pub allowed_namespaces: Vec<String>, // Empty = all allowed (subject to permissions)
    pub allowed_tables: Vec<String>,     // Empty = all allowed
}

impl AuthorizedUser {
    /// Check if user has a specific permission
    pub fn has_permission(&self, action: &Permission) -> bool {
        self.permissions.iter().any(|p| p.allows(action))
    }

    /// Check if user can access a namespace
    pub fn can_access_namespace(&self, namespace: &str) -> bool {
        if !self.has_permission(&Permission::ListNamespaces) {
            return false;
        }
        self.allowed_namespaces.is_empty()
            || self.matches_pattern(&self.allowed_namespaces, namespace)
    }

    /// Check if user can access a table
    pub fn can_access_table(&self, namespace: &str, table: &str) -> bool {
        if !self.can_access_namespace(namespace) {
            return false;
        }
        if !self.has_permission(&Permission::ListTables) {
            return false;
        }
        if self.allowed_tables.is_empty() {
            return true;
        }
        let full_name = format!("{}.{}", namespace, table);
        self.matches_pattern(&self.allowed_tables, &full_name)
            || self.matches_pattern(&self.allowed_tables, table)
    }

    fn matches_pattern(&self, patterns: &[String], value: &str) -> bool {
        patterns.iter().any(|p| {
            p == "*"
                || p == value
                || (p.ends_with('*') && value.starts_with(&p[..p.len() - 1]))
                || (p.starts_with('*') && value.ends_with(&p[1..]))
        })
    }
}

/// Trait for cloud authentication providers
#[async_trait]
pub trait CloudAuthProvider: Send + Sync {
    /// Provider name for logging
    fn name(&self) -> &str;

    /// Check if this provider can handle the given credentials
    fn can_handle(&self, auth_type: &str) -> bool;

    /// Authenticate and return identity
    async fn authenticate(
        &self,
        credentials: &Credentials,
    ) -> Result<AuthenticatedIdentity, AuthError>;
}

/// Credentials passed to providers
#[derive(Debug, Clone)]
pub enum Credentials {
    /// API Key
    ApiKey(String),

    /// Bearer token (JWT)
    Bearer(String),

    /// AWS credentials
    AwsCredentials {
        access_key_id: String,
        secret_access_key: String,
        session_token: Option<String>,
    },

    /// Azure AD token
    AzureToken(String),

    /// GCP credentials
    GcpCredentials { token: String },
}

/// Authentication errors
#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    #[error("Invalid credentials")]
    InvalidCredentials,

    #[error("Expired credentials")]
    ExpiredCredentials,

    #[error("Provider error: {0}")]
    ProviderError(String),

    #[error("Identity not authorized: {0}")]
    NotAuthorized(String),

    #[error("Configuration error: {0}")]
    ConfigError(String),
}

/// User/role mapping for authorization
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserMapping {
    /// Pattern to match identity (supports wildcards)
    /// Examples: "user@example.com",
    /// "arn:aws:iam::123456789012:role/DataEngineer*"
    pub identity_pattern: String,

    /// Role template or custom permissions
    pub role: RoleTemplate,

    /// Restrict to specific namespaces (empty = all)
    #[serde(default)]
    pub allowed_namespaces: Vec<String>,

    /// Restrict to specific tables (empty = all)
    #[serde(default)]
    pub allowed_tables: Vec<String>,

    /// Optional description
    #[serde(default)]
    pub description: Option<String>,
}

/// Authorization configuration - admin-controlled access rules
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthorizationConfig {
    /// User/identity to role mappings
    #[serde(default)]
    pub user_mappings: Vec<UserMapping>,

    /// Default role for authenticated but unmapped users
    #[serde(default)]
    pub default_role: Option<RoleTemplate>,

    /// Deny all unmapped users
    #[serde(default = "default_true")]
    pub deny_unmapped: bool,
}

fn default_true() -> bool {
    true
}

impl Default for AuthorizationConfig {
    fn default() -> Self {
        Self {
            user_mappings: vec![],
            default_role: None,
            deny_unmapped: true,
        }
    }
}

impl AuthorizationConfig {
    /// Resolve permissions for an authenticated identity
    pub fn authorize(&self, identity: &AuthenticatedIdentity) -> Result<AuthorizedUser, AuthError> {
        // Find matching user mapping
        for mapping in &self.user_mappings {
            if self.identity_matches(&identity.id, &mapping.identity_pattern) {
                tracing::debug!(
                    identity = %identity.id,
                    pattern = %mapping.identity_pattern,
                    "Identity matched mapping"
                );
                return Ok(AuthorizedUser {
                    identity: identity.clone(),
                    permissions: mapping.role.permissions(),
                    allowed_namespaces: mapping.allowed_namespaces.clone(),
                    allowed_tables: mapping.allowed_tables.clone(),
                });
            }
        }

        // No mapping found - use default or deny
        // If deny_unmapped is false and we have a default role, use it
        // If deny_unmapped is false but no default role, still allow (as viewer-like
        // minimal access)
        if !self.deny_unmapped {
            if let Some(ref default_role) = self.default_role {
                tracing::info!(identity = %identity.id, "Using default role for unmapped identity");
                return Ok(AuthorizedUser {
                    identity: identity.clone(),
                    permissions: default_role.permissions(),
                    allowed_namespaces: vec![],
                    allowed_tables: vec![],
                });
            }
        }

        tracing::warn!(identity = %identity.id, "Unmapped identity denied access");
        Err(AuthError::NotAuthorized(format!(
            "Identity '{}' is not authorized",
            identity.id
        )))
    }

    fn identity_matches(&self, identity: &str, pattern: &str) -> bool {
        if pattern == "*" {
            return true;
        }
        if pattern.contains('*') {
            if pattern.ends_with('*') {
                return identity.starts_with(&pattern[..pattern.len() - 1]);
            }
            if pattern.starts_with('*') {
                return identity.ends_with(&pattern[1..]);
            }
        }
        identity == pattern
    }
}

/// Factory for creating auth providers
pub struct AuthProviderFactory;

impl AuthProviderFactory {
    /// Create AWS IAM provider
    pub async fn aws(region: &str) -> Result<Arc<dyn CloudAuthProvider>, AuthError> {
        use super::providers::aws::AwsIamProvider;
        Ok(Arc::new(AwsIamProvider::new(region).await?))
    }

    /// Create Azure AD provider
    pub async fn azure(tenant_id: &str) -> Result<Arc<dyn CloudAuthProvider>, AuthError> {
        use super::providers::azure::AzureAdProvider;
        Ok(Arc::new(AzureAdProvider::new(tenant_id).await?))
    }

    /// Create GCP IAM provider
    pub async fn gcp(project_id: &str) -> Result<Arc<dyn CloudAuthProvider>, AuthError> {
        use super::providers::gcp::GcpIamProvider;
        Ok(Arc::new(GcpIamProvider::new(project_id).await?))
    }

    /// Create API key provider
    pub fn api_key(keys: Vec<ApiKeyEntry>) -> Arc<dyn CloudAuthProvider> {
        Arc::new(super::providers::api_key::ApiKeyProvider::new(keys))
    }

    /// Create JWT provider
    pub fn jwt(config: JwtProviderConfig) -> Result<Arc<dyn CloudAuthProvider>, AuthError> {
        Ok(Arc::new(super::providers::jwt::JwtProvider::new(config)?))
    }
}

/// API key entry
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiKeyEntry {
    pub key: String,
    pub name: Option<String>,
}

/// JWT provider configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JwtProviderConfig {
    pub secret: String,
    #[serde(default = "default_algorithm")]
    pub algorithm: String,
    pub issuer: Option<String>,
    pub audience: Option<String>,
}

fn default_algorithm() -> String {
    "HS256".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_role_templates() {
        let viewer = RoleTemplate::Viewer.permissions();
        assert!(viewer.contains(&Permission::QueryTable));
        assert!(!viewer.contains(&Permission::CreateBranch));

        let analyst = RoleTemplate::Analyst.permissions();
        assert!(analyst.contains(&Permission::CreateBranch));
        assert!(!analyst.contains(&Permission::MergeToMain));

        let engineer = RoleTemplate::Engineer.permissions();
        assert!(engineer.contains(&Permission::MergeToMain));
    }

    #[test]
    fn test_authorization_matching() {
        let config = AuthorizationConfig {
            user_mappings: vec![
                UserMapping {
                    identity_pattern: "admin@example.com".to_string(),
                    role: RoleTemplate::Admin,
                    allowed_namespaces: vec![],
                    allowed_tables: vec![],
                    description: Some("Admin user".to_string()),
                },
                UserMapping {
                    identity_pattern: "*@partner.com".to_string(),
                    role: RoleTemplate::Viewer,
                    allowed_namespaces: vec!["shared".to_string()],
                    allowed_tables: vec![],
                    description: Some("Partner access".to_string()),
                },
            ],
            default_role: None,
            deny_unmapped: true,
        };

        // Admin matches exactly
        let admin = AuthenticatedIdentity {
            id: "admin@example.com".to_string(),
            name: "Admin".to_string(),
            provider: ProviderType::Jwt,
            provider_metadata: ProviderMetadata::Jwt {
                issuer: None,
                claims: serde_json::json!({}),
            },
        };
        let result = config.authorize(&admin);
        assert!(result.is_ok());
        let user = result.unwrap();
        assert!(user.has_permission(&Permission::Admin));

        // Partner matches wildcard
        let partner = AuthenticatedIdentity {
            id: "user@partner.com".to_string(),
            name: "Partner User".to_string(),
            provider: ProviderType::Jwt,
            provider_metadata: ProviderMetadata::Jwt {
                issuer: None,
                claims: serde_json::json!({}),
            },
        };
        let result = config.authorize(&partner);
        assert!(result.is_ok());
        let user = result.unwrap();
        assert!(user.has_permission(&Permission::QueryTable));
        assert!(!user.has_permission(&Permission::MergeToMain));
        assert_eq!(user.allowed_namespaces, vec!["shared"]);

        // Unknown user denied
        let unknown = AuthenticatedIdentity {
            id: "random@other.com".to_string(),
            name: "Unknown".to_string(),
            provider: ProviderType::Jwt,
            provider_metadata: ProviderMetadata::Jwt {
                issuer: None,
                claims: serde_json::json!({}),
            },
        };
        let result = config.authorize(&unknown);
        assert!(result.is_err());
    }

    #[test]
    fn test_namespace_access() {
        let user = AuthorizedUser {
            identity: AuthenticatedIdentity {
                id: "test".to_string(),
                name: "Test".to_string(),
                provider: ProviderType::ApiKey,
                provider_metadata: ProviderMetadata::ApiKey { key_name: None },
            },
            permissions: vec![
                Permission::ListNamespaces,
                Permission::ListTables,
                Permission::QueryTable,
            ],
            allowed_namespaces: vec!["shared_*".to_string(), "public".to_string()],
            allowed_tables: vec![],
        };

        assert!(user.can_access_namespace("shared_partner"));
        assert!(user.can_access_namespace("public"));
        assert!(!user.can_access_namespace("internal"));
    }
}

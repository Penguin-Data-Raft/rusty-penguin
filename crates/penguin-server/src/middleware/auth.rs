//! Authentication middleware for API key, JWT, and AWS IAM validation
//!
//! Supports three authentication methods:
//! - API Key: Static keys configured in config.yaml
//! - JWT: RS256/HS256 tokens with configurable validation
//! - AWS IAM: Cross-account trust via STS GetCallerIdentity

use axum::{
    body::Body,
    extract::State,
    http::{header::AUTHORIZATION, Request, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use jsonwebtoken::{decode, Algorithm, DecodingKey, Validation};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::Arc;

use super::aws_iam::{AwsIamAuthenticator, AwsIamConfig, AwsIdentity, Permission};

/// Authentication configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthConfig {
    /// Enable authentication (default: false for development)
    #[serde(default)]
    pub enabled: bool,

    /// API keys for static authentication
    #[serde(default)]
    pub api_keys: Vec<ApiKeyConfig>,

    /// JWT configuration for token-based auth
    #[serde(default)]
    pub jwt: Option<JwtConfig>,

    /// AWS IAM configuration for cross-account auth
    #[serde(default)]
    pub aws_iam: Option<AwsIamConfig>,
}

impl Default for AuthConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            api_keys: vec![],
            jwt: None,
            aws_iam: None,
        }
    }
}

/// API key configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiKeyConfig {
    /// The API key value (should be kept secret)
    pub key: String,
    /// Optional name for the key (for logging/audit)
    #[serde(default)]
    pub name: Option<String>,
    /// Permissions granted to this key
    #[serde(default)]
    pub permissions: Vec<String>,
}

/// JWT configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JwtConfig {
    /// Secret for HS256 or public key for RS256
    pub secret: String,
    /// Algorithm to use (HS256, RS256)
    #[serde(default = "default_algorithm")]
    pub algorithm: String,
    /// Expected issuer (optional)
    pub issuer: Option<String>,
    /// Expected audience (optional)
    pub audience: Option<String>,
}

fn default_algorithm() -> String {
    "HS256".to_string()
}

/// JWT claims structure
#[derive(Debug, Serialize, Deserialize)]
pub struct Claims {
    pub sub: String,
    pub exp: usize,
    #[serde(default)]
    pub iat: Option<usize>,
    #[serde(default)]
    pub iss: Option<String>,
    #[serde(default)]
    pub aud: Option<String>,
    #[serde(default)]
    pub permissions: Vec<String>,
}

/// Authenticated user information extracted from request
#[derive(Debug, Clone)]
pub struct AuthenticatedUser {
    pub identity: String,
    pub auth_method: AuthMethod,
    pub permissions: Vec<Permission>,
    /// For AWS IAM: allowed namespaces (empty = all)
    pub allowed_namespaces: Vec<String>,
    /// For AWS IAM: allowed tables (empty = all)
    pub allowed_tables: Vec<String>,
}

impl AuthenticatedUser {
    /// Check if user has a specific permission
    pub fn has_permission(&self, action: &Permission) -> bool {
        self.permissions.iter().any(|p| p.allows(action))
    }

    /// Check if user can access a namespace
    pub fn can_access_namespace(&self, namespace: &str) -> bool {
        self.allowed_namespaces.is_empty()
            || self.allowed_namespaces.iter().any(|n| {
                n == "*" || n == namespace || (n.ends_with('*') && namespace.starts_with(&n[..n.len()-1]))
            })
    }

    /// Check if user can access a table
    pub fn can_access_table(&self, namespace: &str, table: &str) -> bool {
        if !self.can_access_namespace(namespace) {
            return false;
        }
        let full_table = format!("{}.{}", namespace, table);
        self.allowed_tables.is_empty()
            || self.allowed_tables.iter().any(|t| {
                t == "*" || t == &full_table || t == table
                    || (t.ends_with('*') && full_table.starts_with(&t[..t.len()-1]))
            })
    }
}

#[derive(Debug, Clone)]
pub enum AuthMethod {
    ApiKey { name: Option<String> },
    Jwt,
    AwsIam { arn: String, account_id: String },
    Anonymous,
}

/// Authentication state shared across requests
pub struct AuthState {
    pub config: AuthConfig,
    pub aws_iam_auth: Option<AwsIamAuthenticator>,
}

impl AuthState {
    pub async fn new(config: AuthConfig) -> anyhow::Result<Self> {
        let aws_iam_auth = if let Some(ref aws_config) = config.aws_iam {
            if aws_config.enabled {
                Some(AwsIamAuthenticator::new(aws_config.clone()).await?)
            } else {
                None
            }
        } else {
            None
        };

        Ok(Self { config, aws_iam_auth })
    }

    /// Validate an API key
    pub fn validate_api_key(&self, key: &str) -> Option<AuthenticatedUser> {
        self.config
            .api_keys
            .iter()
            .find(|k| k.key == key)
            .map(|k| AuthenticatedUser {
                identity: k.name.clone().unwrap_or_else(|| "api_key".to_string()),
                auth_method: AuthMethod::ApiKey {
                    name: k.name.clone(),
                },
                permissions: k.permissions.iter()
                    .filter_map(|p| parse_permission(p))
                    .collect(),
                allowed_namespaces: vec![],
                allowed_tables: vec![],
            })
    }

    /// Validate AWS credentials
    pub async fn validate_aws_credentials(
        &self,
        access_key_id: &str,
        secret_access_key: &str,
        session_token: Option<&str>,
    ) -> Result<AuthenticatedUser, String> {
        let aws_auth = self.aws_iam_auth.as_ref()
            .ok_or("AWS IAM authentication not configured")?;

        let identity = aws_auth
            .validate_credentials(access_key_id, secret_access_key, session_token)
            .await?;

        Ok(AuthenticatedUser {
            identity: identity.arn.clone(),
            auth_method: AuthMethod::AwsIam {
                arn: identity.arn,
                account_id: identity.account_id,
            },
            permissions: identity.permissions,
            allowed_namespaces: identity.allowed_namespaces,
            allowed_tables: identity.allowed_tables,
        })
    }

    /// Validate a JWT token
    pub fn validate_jwt(&self, token: &str) -> Result<AuthenticatedUser, String> {
        let jwt_config = self
            .config
            .jwt
            .as_ref()
            .ok_or("JWT not configured")?;

        let algorithm = match jwt_config.algorithm.as_str() {
            "HS256" => Algorithm::HS256,
            "HS384" => Algorithm::HS384,
            "HS512" => Algorithm::HS512,
            "RS256" => Algorithm::RS256,
            "RS384" => Algorithm::RS384,
            "RS512" => Algorithm::RS512,
            _ => return Err(format!("Unsupported algorithm: {}", jwt_config.algorithm)),
        };

        let decoding_key = match algorithm {
            Algorithm::HS256 | Algorithm::HS384 | Algorithm::HS512 => {
                DecodingKey::from_secret(jwt_config.secret.as_bytes())
            }
            Algorithm::RS256 | Algorithm::RS384 | Algorithm::RS512 => {
                DecodingKey::from_rsa_pem(jwt_config.secret.as_bytes())
                    .map_err(|e| format!("Invalid RSA key: {}", e))?
            }
            _ => return Err("Unsupported algorithm".to_string()),
        };

        let mut validation = Validation::new(algorithm);
        
        if let Some(ref issuer) = jwt_config.issuer {
            validation.set_issuer(&[issuer]);
        }
        
        if let Some(ref audience) = jwt_config.audience {
            validation.set_audience(&[audience]);
        }

        let token_data = decode::<Claims>(token, &decoding_key, &validation)
            .map_err(|e| format!("JWT validation failed: {}", e))?;

        Ok(AuthenticatedUser {
            identity: token_data.claims.sub,
            auth_method: AuthMethod::Jwt,
            permissions: token_data.claims.permissions,
        })
    }
}

/// Extract the bearer token or API key from the Authorization header
fn extract_credentials(header_value: &str) -> Option<(&str, &str)> {
    let parts: Vec<&str> = header_value.splitn(2, ' ').collect();
    if parts.len() == 2 {
        Some((parts[0], parts[1]))
    } else {
        None
    }
}

/// Authentication middleware
pub async fn auth_middleware(
    State(auth_state): State<Arc<AuthState>>,
    mut request: Request<Body>,
    next: Next,
) -> Response {
    // Skip auth if disabled
    if !auth_state.config.enabled {
        request.extensions_mut().insert(AuthenticatedUser {
            identity: "anonymous".to_string(),
            auth_method: AuthMethod::Anonymous,
            permissions: vec!["*".to_string()],
        });
        return next.run(request).await;
    }

    // Allow health check without auth
    if request.uri().path() == "/health" || request.uri().path() == "/metrics" {
        request.extensions_mut().insert(AuthenticatedUser {
            identity: "anonymous".to_string(),
            auth_method: AuthMethod::Anonymous,
            permissions: vec![],
        });
        return next.run(request).await;
    }

    // Extract Authorization header
    let auth_header = match request.headers().get(AUTHORIZATION) {
        Some(header) => match header.to_str() {
            Ok(s) => s,
            Err(_) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "error": "Invalid Authorization header encoding" })),
                )
                    .into_response();
            }
        },
        None => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "error": "Missing Authorization header" })),
            )
                .into_response();
        }
    };

    // Parse credentials
    let (auth_type, credentials) = match extract_credentials(auth_header) {
        Some(c) => c,
        None => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "Invalid Authorization header format" })),
            )
                .into_response();
        }
    };

    // Validate based on auth type
    let user = match auth_type.to_lowercase().as_str() {
        "bearer" => match auth_state.validate_jwt(credentials) {
            Ok(user) => user,
            Err(e) => {
                tracing::warn!("JWT validation failed: {}", e);
                return (
                    StatusCode::UNAUTHORIZED,
                    Json(json!({ "error": "Invalid token", "details": e })),
                )
                    .into_response();
            }
        },
        "apikey" | "api-key" | "x-api-key" => match auth_state.validate_api_key(credentials) {
            Some(user) => user,
            None => {
                tracing::warn!("Invalid API key attempt");
                return (
                    StatusCode::UNAUTHORIZED,
                    Json(json!({ "error": "Invalid API key" })),
                )
                    .into_response();
            }
        },
        _ => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ 
                    "error": "Unsupported authorization type",
                    "supported": ["Bearer", "ApiKey"]
                })),
            )
                .into_response();
        }
    };

    tracing::debug!(
        identity = %user.identity,
        method = ?user.auth_method,
        "Request authenticated"
    );

    // Attach user to request extensions
    request.extensions_mut().insert(user);
    next.run(request).await
}

/// Extractor for authenticated user in handlers
#[derive(Clone)]
pub struct CurrentUser(pub AuthenticatedUser);

#[axum::async_trait]
impl<S> axum::extract::FromRequestParts<S> for CurrentUser
where
    S: Send + Sync,
{
    type Rejection = (StatusCode, Json<serde_json::Value>);

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        _state: &S,
    ) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<AuthenticatedUser>()
            .cloned()
            .map(CurrentUser)
            .ok_or((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "Authentication state not found" })),
            ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_api_key_validation() {
        let config = AuthConfig {
            enabled: true,
            api_keys: vec![ApiKeyConfig {
                key: "test-key-123".to_string(),
                name: Some("test-key".to_string()),
                permissions: vec!["read".to_string()],
            }],
            jwt: None,
        };

        let auth_state = AuthState::new(config);
        
        let user = auth_state.validate_api_key("test-key-123");
        assert!(user.is_some());
        let user = user.unwrap();
        assert_eq!(user.identity, "test-key");
        assert_eq!(user.permissions, vec!["read"]);

        let invalid = auth_state.validate_api_key("wrong-key");
        assert!(invalid.is_none());
    }

    #[test]
    fn test_extract_credentials() {
        assert_eq!(
            extract_credentials("Bearer token123"),
            Some(("Bearer", "token123"))
        );
        assert_eq!(
            extract_credentials("ApiKey my-secret-key"),
            Some(("ApiKey", "my-secret-key"))
        );
        assert_eq!(extract_credentials("InvalidFormat"), None);
    }
}

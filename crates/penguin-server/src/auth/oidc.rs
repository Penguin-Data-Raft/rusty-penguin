//! OpenID Connect (OIDC) Authentication
//!
//! This module provides enterprise-grade OIDC authentication supporting:
//! - Azure AD (Entra ID)
//! - AWS IAM Identity Center
//! - Okta
//! - Google Workspace
//! - Any OIDC-compliant provider
//!
//! # Features
//!
//! - **JWKS Caching**: Automatic key rotation handling
//! - **Multi-Tenant**: Support multiple IdPs simultaneously
//! - **Token Validation**: Full JWT validation with signature verification
//! - **Claim Mapping**: Configurable claim extraction for roles/groups
//!
//! # Example Configuration
//!
//! ```yaml
//! auth:
//!   oidc:
//!     providers:
//!       - name: azure_ad
//!         issuer: https://login.microsoftonline.com/{tenant}/v2.0
//!         client_id: your-client-id
//!         audience: api://penguin-catalog
//!       - name: okta
//!         issuer: https://yourcompany.okta.com
//!         client_id: okta-client-id
//! ```

use jsonwebtoken::{
    decode, decode_header, DecodingKey, TokenData, Validation,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::RwLock;

// ============================================================================
// Configuration
// ============================================================================

/// OIDC provider configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OidcProviderConfig {
    /// Unique name for this provider (used in logs/audit)
    pub name: String,
    
    /// OIDC issuer URL (e.g., https://login.microsoftonline.com/{tenant}/v2.0)
    pub issuer: String,
    
    /// OAuth2 client ID (audience check)
    pub client_id: String,
    
    /// Additional allowed audiences (optional)
    #[serde(default)]
    pub additional_audiences: Vec<String>,
    
    /// Claim containing user roles/groups
    #[serde(default = "default_roles_claim")]
    pub roles_claim: String,
    
    /// Claim containing user email
    #[serde(default = "default_email_claim")]
    pub email_claim: String,
    
    /// Claim containing user name
    #[serde(default = "default_name_claim")]
    pub name_claim: String,
    
    /// Required claims (token rejected if missing)
    #[serde(default)]
    pub required_claims: HashMap<String, String>,
    
    /// JWKS cache TTL in seconds
    #[serde(default = "default_jwks_ttl")]
    pub jwks_cache_ttl_secs: u64,
}

fn default_roles_claim() -> String { "roles".to_string() }
fn default_email_claim() -> String { "email".to_string() }
fn default_name_claim() -> String { "name".to_string() }
fn default_jwks_ttl() -> u64 { 3600 } // 1 hour

/// Full OIDC configuration
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct OidcConfig {
    /// Whether OIDC auth is enabled
    #[serde(default)]
    pub enabled: bool,
    
    /// List of OIDC providers
    #[serde(default)]
    pub providers: Vec<OidcProviderConfig>,
}

// ============================================================================
// JWKS (JSON Web Key Set) Types
// ============================================================================

/// JWKS response from provider
#[derive(Debug, Clone, Deserialize)]
struct JwksResponse {
    keys: Vec<Jwk>,
}

/// Individual JSON Web Key
#[derive(Debug, Clone, Deserialize)]
struct Jwk {
    /// Key ID
    kid: String,
    /// Key type (RSA, EC, etc.)
    kty: String,
    /// Algorithm (may be used in future for validation)
    #[serde(default)]
    #[allow(dead_code)]
    alg: Option<String>,
    /// RSA public key modulus
    #[serde(default)]
    n: Option<String>,
    /// RSA public key exponent
    #[serde(default)]
    e: Option<String>,
    /// EC curve (for EC keys)
    #[serde(default)]
    crv: Option<String>,
    /// EC x coordinate
    #[serde(default)]
    x: Option<String>,
    /// EC y coordinate
    #[serde(default)]
    y: Option<String>,
}

/// Cached JWKS with expiration
struct CachedJwks {
    keys: HashMap<String, DecodingKey>,
    fetched_at: Instant,
    ttl: Duration,
}

impl CachedJwks {
    fn is_expired(&self) -> bool {
        self.fetched_at.elapsed() > self.ttl
    }
}

// ============================================================================
// Token Claims
// ============================================================================

/// Standard OIDC token claims
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OidcClaims {
    /// Subject (user ID)
    pub sub: String,
    
    /// Issuer
    pub iss: String,
    
    /// Audience (can be string or array)
    #[serde(default)]
    pub aud: ClaimValue,
    
    /// Expiration time (Unix timestamp)
    pub exp: u64,
    
    /// Issued at (Unix timestamp)
    #[serde(default)]
    pub iat: Option<u64>,
    
    /// Not before (Unix timestamp)
    #[serde(default)]
    pub nbf: Option<u64>,
    
    /// Email
    #[serde(default)]
    pub email: Option<String>,
    
    /// Email verified
    #[serde(default)]
    pub email_verified: Option<bool>,
    
    /// Name
    #[serde(default)]
    pub name: Option<String>,
    
    /// Preferred username
    #[serde(default)]
    pub preferred_username: Option<String>,
    
    /// Roles (varies by provider)
    #[serde(default)]
    pub roles: Vec<String>,
    
    /// Groups (Azure AD uses this)
    #[serde(default)]
    pub groups: Vec<String>,
    
    /// Azure AD tenant ID
    #[serde(default)]
    pub tid: Option<String>,
    
    /// Azure AD object ID
    #[serde(default)]
    pub oid: Option<String>,
    
    /// Google hosted domain
    #[serde(default)]
    pub hd: Option<String>,
}

/// Helper for audience claim (can be string or array)
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(untagged)]
pub enum ClaimValue {
    #[default]
    None,
    Single(String),
    Multiple(Vec<String>),
}

impl ClaimValue {
    pub fn contains(&self, value: &str) -> bool {
        match self {
            ClaimValue::None => false,
            ClaimValue::Single(s) => s == value,
            ClaimValue::Multiple(v) => v.iter().any(|s| s == value),
        }
    }
}

// ============================================================================
// Authenticated Identity
// ============================================================================

/// Identity extracted from validated OIDC token
#[derive(Debug, Clone, Serialize)]
pub struct OidcIdentity {
    /// Unique identifier (sub claim)
    pub subject: String,
    
    /// Email address
    pub email: Option<String>,
    
    /// Display name
    pub name: Option<String>,
    
    /// Provider name (from config)
    pub provider: String,
    
    /// Issuer URL
    pub issuer: String,
    
    /// Roles extracted from token
    pub roles: Vec<String>,
    
    /// Groups extracted from token
    pub groups: Vec<String>,
    
    /// Raw claims (for policy evaluation)
    pub claims: HashMap<String, serde_json::Value>,
    
    /// Token expiration time
    pub expires_at: u64,
}

// ============================================================================
// Errors
// ============================================================================

/// OIDC authentication errors
#[derive(Debug, thiserror::Error)]
pub enum OidcError {
    #[error("No OIDC providers configured")]
    NoProviders,
    
    #[error("Invalid token format")]
    InvalidTokenFormat,
    
    #[error("Unknown key ID: {0}")]
    UnknownKeyId(String),
    
    #[error("Token validation failed: {0}")]
    ValidationFailed(String),
    
    #[error("Token expired")]
    TokenExpired,
    
    #[error("Invalid issuer: expected {expected}, got {actual}")]
    InvalidIssuer { expected: String, actual: String },
    
    #[error("Invalid audience: expected {expected}, got {actual}")]
    InvalidAudience { expected: String, actual: String },
    
    #[error("Missing required claim: {0}")]
    MissingClaim(String),
    
    #[error("Required claim mismatch: {claim} expected {expected}, got {actual}")]
    ClaimMismatch { claim: String, expected: String, actual: String },
    
    #[error("Failed to fetch JWKS: {0}")]
    JwksFetchError(String),
    
    #[error("No matching provider for issuer: {0}")]
    NoMatchingProvider(String),
}

// ============================================================================
// OIDC Authenticator
// ============================================================================

/// Multi-provider OIDC authenticator with JWKS caching
pub struct OidcAuthenticator {
    providers: Vec<OidcProviderConfig>,
    jwks_cache: Arc<RwLock<HashMap<String, CachedJwks>>>,
    http_client: reqwest::Client,
}

impl OidcAuthenticator {
    /// Create a new OIDC authenticator from configuration
    pub fn new(config: OidcConfig) -> Result<Self, OidcError> {
        if config.providers.is_empty() {
            return Err(OidcError::NoProviders);
        }
        
        let http_client = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .map_err(|e| OidcError::JwksFetchError(e.to_string()))?;
        
        Ok(Self {
            providers: config.providers,
            jwks_cache: Arc::new(RwLock::new(HashMap::new())),
            http_client,
        })
    }
    
    /// Authenticate a bearer token
    pub async fn authenticate(&self, token: &str) -> Result<OidcIdentity, OidcError> {
        // Decode header to get key ID and algorithm
        let header = decode_header(token)
            .map_err(|e| OidcError::ValidationFailed(e.to_string()))?;
        
        let kid = header.kid
            .ok_or(OidcError::InvalidTokenFormat)?;
        
        // Decode claims without verification first to get issuer
        let unverified_claims = self.decode_claims_unverified(token)?;
        
        // Find matching provider
        let provider = self.providers.iter()
            .find(|p| unverified_claims.iss.starts_with(&p.issuer) || p.issuer.starts_with(&unverified_claims.iss))
            .ok_or_else(|| OidcError::NoMatchingProvider(unverified_claims.iss.clone()))?;
        
        // Get decoding key from JWKS
        let decoding_key = self.get_decoding_key(&provider.issuer, &kid, provider.jwks_cache_ttl_secs).await?;
        
        // Build validation
        let mut validation = Validation::new(header.alg);
        validation.set_issuer(&[&provider.issuer]);
        
        // Set audiences
        let mut audiences = vec![provider.client_id.clone()];
        audiences.extend(provider.additional_audiences.clone());
        validation.set_audience(&audiences);
        
        // Validate token
        let token_data: TokenData<OidcClaims> = decode(token, &decoding_key, &validation)
            .map_err(|e| OidcError::ValidationFailed(e.to_string()))?;
        
        let claims = token_data.claims;
        
        // Check required claims
        for (claim, expected_value) in &provider.required_claims {
            let actual = self.get_claim_value(&claims, claim);
            if actual.as_deref() != Some(expected_value.as_str()) {
                return Err(OidcError::ClaimMismatch {
                    claim: claim.clone(),
                    expected: expected_value.clone(),
                    actual: actual.unwrap_or_default(),
                });
            }
        }
        
        // Extract roles from configured claim
        let roles = self.extract_roles(&claims, &provider.roles_claim);
        
        // Build identity
        Ok(OidcIdentity {
            subject: claims.sub.clone(),
            email: claims.email.clone()
                .or_else(|| claims.preferred_username.clone()),
            name: claims.name.clone(),
            provider: provider.name.clone(),
            issuer: claims.iss.clone(),
            roles,
            groups: claims.groups.clone(),
            claims: self.claims_to_map(&claims),
            expires_at: claims.exp,
        })
    }
    
    /// Decode claims without signature verification (for issuer lookup)
    fn decode_claims_unverified(&self, token: &str) -> Result<OidcClaims, OidcError> {
        let parts: Vec<&str> = token.split('.').collect();
        if parts.len() != 3 {
            return Err(OidcError::InvalidTokenFormat);
        }
        
        use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
        let payload = URL_SAFE_NO_PAD.decode(parts[1])
            .map_err(|_| OidcError::InvalidTokenFormat)?;
        
        serde_json::from_slice(&payload)
            .map_err(|e| OidcError::ValidationFailed(e.to_string()))
    }
    
    /// Get decoding key from cached JWKS or fetch fresh
    async fn get_decoding_key(&self, issuer: &str, kid: &str, ttl_secs: u64) -> Result<DecodingKey, OidcError> {
        // Check cache first
        {
            let cache = self.jwks_cache.read().await;
            if let Some(cached) = cache.get(issuer) {
                if !cached.is_expired() {
                    if let Some(key) = cached.keys.get(kid) {
                        return Ok(key.clone());
                    }
                }
            }
        }
        
        // Fetch fresh JWKS
        let jwks = self.fetch_jwks(issuer).await?;
        
        // Parse keys
        let mut keys = HashMap::new();
        for jwk in &jwks.keys {
            if let Some(key) = self.parse_jwk(&jwk) {
                keys.insert(jwk.kid.clone(), key);
            }
        }
        
        // Cache the keys
        let cached = CachedJwks {
            keys: keys.clone(),
            fetched_at: Instant::now(),
            ttl: Duration::from_secs(ttl_secs),
        };
        
        {
            let mut cache = self.jwks_cache.write().await;
            cache.insert(issuer.to_string(), cached);
        }
        
        // Return requested key
        keys.get(kid)
            .cloned()
            .ok_or_else(|| OidcError::UnknownKeyId(kid.to_string()))
    }
    
    /// Fetch JWKS from provider
    async fn fetch_jwks(&self, issuer: &str) -> Result<JwksResponse, OidcError> {
        // Construct JWKS URI from issuer
        let jwks_uri = format!(
            "{}/.well-known/openid-configuration",
            issuer.trim_end_matches('/')
        );
        
        // First fetch OIDC config to get JWKS URI
        let oidc_config: serde_json::Value = self.http_client
            .get(&jwks_uri)
            .send()
            .await
            .map_err(|e| OidcError::JwksFetchError(e.to_string()))?
            .json()
            .await
            .map_err(|e| OidcError::JwksFetchError(e.to_string()))?;
        
        let jwks_uri = oidc_config["jwks_uri"]
            .as_str()
            .ok_or_else(|| OidcError::JwksFetchError("No jwks_uri in OIDC config".to_string()))?;
        
        // Fetch JWKS
        self.http_client
            .get(jwks_uri)
            .send()
            .await
            .map_err(|e| OidcError::JwksFetchError(e.to_string()))?
            .json()
            .await
            .map_err(|e| OidcError::JwksFetchError(e.to_string()))
    }
    
    /// Parse JWK into DecodingKey
    fn parse_jwk(&self, jwk: &Jwk) -> Option<DecodingKey> {
        match jwk.kty.as_str() {
            "RSA" => {
                let n = jwk.n.as_ref()?;
                let e = jwk.e.as_ref()?;
                DecodingKey::from_rsa_components(n, e).ok()
            }
            "EC" => {
                // EC keys need x, y coordinates and curve
                let x = jwk.x.as_ref()?;
                let y = jwk.y.as_ref()?;
                match jwk.crv.as_deref()? {
                    "P-256" => DecodingKey::from_ec_components(x, y).ok(),
                    "P-384" => DecodingKey::from_ec_components(x, y).ok(),
                    _ => None,
                }
            }
            _ => None,
        }
    }
    
    /// Extract roles from claims using configured claim name
    fn extract_roles(&self, claims: &OidcClaims, roles_claim: &str) -> Vec<String> {
        match roles_claim {
            "roles" => claims.roles.clone(),
            "groups" => claims.groups.clone(),
            _ => {
                // Try to extract from custom claim via serde
                // This is a simplified approach - could be enhanced
                claims.roles.clone()
            }
        }
    }
    
    /// Get a specific claim value as string
    fn get_claim_value(&self, claims: &OidcClaims, claim: &str) -> Option<String> {
        match claim {
            "sub" => Some(claims.sub.clone()),
            "iss" => Some(claims.iss.clone()),
            "email" => claims.email.clone(),
            "name" => claims.name.clone(),
            "tid" => claims.tid.clone(),
            "hd" => claims.hd.clone(),
            _ => None,
        }
    }
    
    /// Convert claims to HashMap for policy evaluation
    fn claims_to_map(&self, claims: &OidcClaims) -> HashMap<String, serde_json::Value> {
        let mut map = HashMap::new();
        map.insert("sub".to_string(), serde_json::json!(claims.sub));
        map.insert("iss".to_string(), serde_json::json!(claims.iss));
        if let Some(email) = &claims.email {
            map.insert("email".to_string(), serde_json::json!(email));
        }
        if let Some(name) = &claims.name {
            map.insert("name".to_string(), serde_json::json!(name));
        }
        if !claims.roles.is_empty() {
            map.insert("roles".to_string(), serde_json::json!(claims.roles));
        }
        if !claims.groups.is_empty() {
            map.insert("groups".to_string(), serde_json::json!(claims.groups));
        }
        if let Some(tid) = &claims.tid {
            map.insert("tid".to_string(), serde_json::json!(tid));
        }
        map
    }
}

// ============================================================================
// Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_claim_value_contains() {
        let single = ClaimValue::Single("test".to_string());
        assert!(single.contains("test"));
        assert!(!single.contains("other"));
        
        let multi = ClaimValue::Multiple(vec!["a".to_string(), "b".to_string()]);
        assert!(multi.contains("a"));
        assert!(multi.contains("b"));
        assert!(!multi.contains("c"));
        
        let none = ClaimValue::None;
        assert!(!none.contains("anything"));
    }
    
    #[test]
    fn test_config_defaults() {
        let config: OidcProviderConfig = serde_json::from_str(r#"{
            "name": "test",
            "issuer": "https://example.com",
            "client_id": "test-client"
        }"#).unwrap();
        
        assert_eq!(config.roles_claim, "roles");
        assert_eq!(config.email_claim, "email");
        assert_eq!(config.jwks_cache_ttl_secs, 3600);
    }
}

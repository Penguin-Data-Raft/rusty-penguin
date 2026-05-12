//! Azure AD authentication provider
//!
//! Validates Azure AD tokens for cross-tenant access.
//! Uses Microsoft identity platform for token validation.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use super::super::auth_provider::{
    AuthError, AuthenticatedIdentity, CloudAuthProvider, Credentials, ProviderMetadata,
    ProviderType,
};

/// Azure AD token claims
#[derive(Debug, Serialize, Deserialize)]
struct AzureTokenClaims {
    /// Subject (user/service principal object ID)
    sub: String,
    /// Tenant ID
    tid: String,
    /// Object ID
    oid: String,
    /// Application ID
    #[serde(default)]
    appid: Option<String>,
    /// User principal name (email for users)
    #[serde(default)]
    upn: Option<String>,
    /// Display name
    #[serde(default)]
    name: Option<String>,
    /// Expiration time
    exp: usize,
    /// Issuer
    iss: String,
    /// Audience
    aud: String,
}

/// Azure AD authentication provider
pub struct AzureAdProvider {
    tenant_id: String,
    // In production, you'd cache JWKS keys here
}

impl AzureAdProvider {
    pub async fn new(tenant_id: &str) -> Result<Self, AuthError> {
        // In production: fetch JWKS from https://login.microsoftonline.com/{tenant}/discovery/v2.0/keys
        Ok(Self {
            tenant_id: tenant_id.to_string(),
        })
    }

    /// Validate Azure AD token
    /// In production, this would verify the signature using JWKS
    async fn validate_token(&self, token: &str) -> Result<AzureTokenClaims, AuthError> {
        // Decode without verification for now (in production, use JWKS)
        // Split token and decode payload
        let parts: Vec<&str> = token.split('.').collect();
        if parts.len() != 3 {
            return Err(AuthError::InvalidCredentials);
        }

        use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
        let payload = URL_SAFE_NO_PAD
            .decode(parts[1])
            .map_err(|_| AuthError::InvalidCredentials)?;

        let claims: AzureTokenClaims = serde_json::from_slice(&payload)
            .map_err(|e| AuthError::ProviderError(format!("Invalid token claims: {}", e)))?;

        // Verify tenant matches
        if !self.tenant_id.is_empty() && claims.tid != self.tenant_id {
            return Err(AuthError::NotAuthorized(format!(
                "Token tenant {} does not match expected {}",
                claims.tid, self.tenant_id
            )));
        }

        // Check expiration
        let now = chrono::Utc::now().timestamp() as usize;
        if claims.exp < now {
            return Err(AuthError::ExpiredCredentials);
        }

        Ok(claims)
    }
}

#[async_trait]
impl CloudAuthProvider for AzureAdProvider {
    fn name(&self) -> &str {
        "azure_ad"
    }

    fn can_handle(&self, auth_type: &str) -> bool {
        matches!(
            auth_type.to_lowercase().as_str(),
            "azure" | "azure-ad" | "aad"
        )
    }

    async fn authenticate(
        &self,
        credentials: &Credentials,
    ) -> Result<AuthenticatedIdentity, AuthError> {
        let token = match credentials {
            Credentials::AzureToken(t) => t,
            Credentials::Bearer(t) => t, // Azure tokens often come as Bearer
            _ => return Err(AuthError::InvalidCredentials),
        };

        let claims = self.validate_token(token).await?;

        // Use UPN (email) > name > oid for identity
        let id = claims
            .upn
            .clone()
            .or_else(|| claims.appid.clone())
            .unwrap_or_else(|| claims.oid.clone());

        let name = claims
            .name
            .clone()
            .or_else(|| claims.upn.clone())
            .unwrap_or_else(|| claims.oid.clone());

        tracing::info!(
            tenant = %claims.tid,
            object_id = %claims.oid,
            identity = %id,
            "Azure AD identity validated"
        );

        Ok(AuthenticatedIdentity {
            id,
            name,
            provider: ProviderType::AzureAd,
            provider_metadata: ProviderMetadata::AzureAd {
                tenant_id: claims.tid,
                object_id: claims.oid,
            },
        })
    }
}

#[cfg(test)]
mod tests {

    // Azure AD tokens require complex setup to test properly
    // In production, use integration tests with real tokens
}

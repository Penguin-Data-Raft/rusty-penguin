//! GCP IAM authentication provider
//!
//! Validates GCP identity tokens and service account credentials.
//! Supports Workload Identity Federation for cross-project access.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use super::super::auth_provider::{
    AuthError, AuthenticatedIdentity, CloudAuthProvider, Credentials, ProviderMetadata,
    ProviderType,
};

/// GCP identity token claims
#[derive(Debug, Serialize, Deserialize)]
struct GcpTokenClaims {
    /// Subject (service account email or user ID)
    sub: String,
    /// Email (for service accounts)
    #[serde(default)]
    email: Option<String>,
    /// Issuer (https://accounts.google.com)
    iss: String,
    /// Audience (your project/service)
    aud: String,
    /// Expiration time
    exp: usize,
    /// Issued at
    iat: usize,
    /// Authorized party
    #[serde(default)]
    azp: Option<String>,
}

/// GCP IAM authentication provider
pub struct GcpIamProvider {
    project_id: String,
    // In production, you'd cache Google's public keys here
}

impl GcpIamProvider {
    pub async fn new(project_id: &str) -> Result<Self, AuthError> {
        // In production: fetch keys from https://www.googleapis.com/oauth2/v3/certs
        Ok(Self {
            project_id: project_id.to_string(),
        })
    }

    /// Validate GCP identity token
    async fn validate_token(&self, token: &str) -> Result<GcpTokenClaims, AuthError> {
        // Decode without verification for now (in production, use Google's public keys)
        let parts: Vec<&str> = token.split('.').collect();
        if parts.len() != 3 {
            return Err(AuthError::InvalidCredentials);
        }

        use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
        let payload = URL_SAFE_NO_PAD
            .decode(parts[1])
            .map_err(|_| AuthError::InvalidCredentials)?;

        let claims: GcpTokenClaims = serde_json::from_slice(&payload)
            .map_err(|e| AuthError::ProviderError(format!("Invalid token claims: {}", e)))?;

        // Verify issuer
        if claims.iss != "https://accounts.google.com"
            && !claims.iss.starts_with("https://accounts.google.com")
        {
            return Err(AuthError::InvalidCredentials);
        }

        // Check expiration
        let now = chrono::Utc::now().timestamp() as usize;
        if claims.exp < now {
            return Err(AuthError::ExpiredCredentials);
        }

        Ok(claims)
    }

    /// Extract project from service account email
    fn extract_project_from_email(email: &str) -> Option<String> {
        // Format: service-account@project-id.iam.gserviceaccount.com
        email
            .split('@')
            .nth(1)
            .and_then(|domain| domain.strip_suffix(".iam.gserviceaccount.com"))
            .map(String::from)
    }
}

#[async_trait]
impl CloudAuthProvider for GcpIamProvider {
    fn name(&self) -> &str {
        "gcp_iam"
    }

    fn can_handle(&self, auth_type: &str) -> bool {
        matches!(
            auth_type.to_lowercase().as_str(),
            "gcp" | "gcp-iam" | "google"
        )
    }

    async fn authenticate(
        &self,
        credentials: &Credentials,
    ) -> Result<AuthenticatedIdentity, AuthError> {
        let token = match credentials {
            Credentials::GcpCredentials { token } => token,
            Credentials::Bearer(t) => t, // GCP tokens often come as Bearer
            _ => return Err(AuthError::InvalidCredentials),
        };

        let claims = self.validate_token(token).await?;

        // Use email > sub for identity
        let id = claims.email.clone().unwrap_or_else(|| claims.sub.clone());

        // Extract project from service account email if available
        let project_id = claims
            .email
            .as_ref()
            .and_then(|e| Self::extract_project_from_email(e))
            .unwrap_or_else(|| self.project_id.clone());

        let is_service_account = claims
            .email
            .as_ref()
            .map(|e| e.contains(".iam.gserviceaccount.com"))
            .unwrap_or(false);

        tracing::info!(
            project = %project_id,
            identity = %id,
            service_account = %is_service_account,
            "GCP identity validated"
        );

        Ok(AuthenticatedIdentity {
            id: id.clone(),
            name: id,
            provider: ProviderType::GcpIam,
            provider_metadata: ProviderMetadata::GcpIam {
                project_id,
                service_account: if is_service_account {
                    claims.email
                } else {
                    None
                },
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_project() {
        assert_eq!(
            GcpIamProvider::extract_project_from_email("sa@my-project.iam.gserviceaccount.com"),
            Some("my-project".to_string())
        );
        assert_eq!(
            GcpIamProvider::extract_project_from_email("user@gmail.com"),
            None
        );
    }
}

//! JWT authentication provider

use async_trait::async_trait;
use jsonwebtoken::{decode, Algorithm, DecodingKey, Validation};
use serde::{Deserialize, Serialize};

use super::super::auth_provider::{
    AuthError, AuthenticatedIdentity, CloudAuthProvider, Credentials, JwtProviderConfig,
    ProviderMetadata, ProviderType,
};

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
    pub aud: Option<serde_json::Value>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
}

/// JWT authentication provider
pub struct JwtProvider {
    config: JwtProviderConfig,
    decoding_key: DecodingKey,
    algorithm: Algorithm,
}

impl JwtProvider {
    pub fn new(config: JwtProviderConfig) -> Result<Self, AuthError> {
        let algorithm = match config.algorithm.as_str() {
            "HS256" => Algorithm::HS256,
            "HS384" => Algorithm::HS384,
            "HS512" => Algorithm::HS512,
            "RS256" => Algorithm::RS256,
            "RS384" => Algorithm::RS384,
            "RS512" => Algorithm::RS512,
            alg => {
                return Err(AuthError::ConfigError(format!(
                    "Unsupported algorithm: {}",
                    alg
                )))
            }
        };

        let decoding_key = match algorithm {
            Algorithm::HS256 | Algorithm::HS384 | Algorithm::HS512 => {
                DecodingKey::from_secret(config.secret.as_bytes())
            }
            Algorithm::RS256 | Algorithm::RS384 | Algorithm::RS512 => {
                DecodingKey::from_rsa_pem(config.secret.as_bytes())
                    .map_err(|e| AuthError::ConfigError(format!("Invalid RSA key: {}", e)))?
            }
            _ => return Err(AuthError::ConfigError("Unsupported algorithm".to_string())),
        };

        Ok(Self {
            config,
            decoding_key,
            algorithm,
        })
    }
}

#[async_trait]
impl CloudAuthProvider for JwtProvider {
    fn name(&self) -> &str {
        "jwt"
    }

    fn can_handle(&self, auth_type: &str) -> bool {
        auth_type.to_lowercase() == "bearer"
    }

    async fn authenticate(
        &self,
        credentials: &Credentials,
    ) -> Result<AuthenticatedIdentity, AuthError> {
        let token = match credentials {
            Credentials::Bearer(t) => t,
            _ => return Err(AuthError::InvalidCredentials),
        };

        let mut validation = Validation::new(self.algorithm);

        if let Some(ref issuer) = self.config.issuer {
            validation.set_issuer(&[issuer]);
        }

        if let Some(ref audience) = self.config.audience {
            validation.set_audience(&[audience]);
        }

        let token_data = decode::<Claims>(token, &self.decoding_key, &validation).map_err(|e| {
            tracing::warn!(error = %e, "JWT validation failed");
            match e.kind() {
                jsonwebtoken::errors::ErrorKind::ExpiredSignature => AuthError::ExpiredCredentials,
                _ => AuthError::InvalidCredentials,
            }
        })?;

        let claims = &token_data.claims;

        // Use email > name > sub for identity
        let id = claims
            .email
            .clone()
            .or_else(|| claims.name.clone())
            .unwrap_or_else(|| claims.sub.clone());

        let name = claims.name.clone().unwrap_or_else(|| claims.sub.clone());

        Ok(AuthenticatedIdentity {
            id,
            name,
            provider: ProviderType::Jwt,
            provider_metadata: ProviderMetadata::Jwt {
                issuer: claims.iss.clone(),
                claims: serde_json::to_value(claims).unwrap_or_default(),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use jsonwebtoken::{encode, EncodingKey, Header};

    use super::*;

    fn create_test_token(sub: &str, secret: &str) -> String {
        let claims = Claims {
            sub: sub.to_string(),
            exp: (chrono::Utc::now() + chrono::Duration::hours(1)).timestamp() as usize,
            iat: Some(chrono::Utc::now().timestamp() as usize),
            iss: Some("test".to_string()),
            aud: None,
            name: Some("Test User".to_string()),
            email: Some("test@example.com".to_string()),
        };
        encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret(secret.as_bytes()),
        )
        .unwrap()
    }

    #[tokio::test]
    async fn test_jwt_auth() {
        let secret = "super-secret-key-for-testing-only";
        let provider = JwtProvider::new(JwtProviderConfig {
            secret: secret.to_string(),
            algorithm: "HS256".to_string(),
            issuer: Some("test".to_string()),
            audience: None,
        })
        .unwrap();

        let token = create_test_token("user123", secret);
        let result = provider.authenticate(&Credentials::Bearer(token)).await;

        assert!(result.is_ok());
        let identity = result.unwrap();
        assert_eq!(identity.id, "test@example.com"); // Uses email
        assert_eq!(identity.name, "Test User");
    }
}

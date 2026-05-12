//! Middleware components for the Penguin server
//!
//! Provides authentication, authorization, TLS, metrics, and rate limiting.

pub mod auth_builder;
pub mod auth_provider;
pub mod providers;
pub mod tls;

// Re-exports for convenience
use std::sync::Arc;

pub use auth_builder::{AuthBuilder, AuthService};
pub use auth_provider::{
    ApiKeyEntry, AuthError, AuthenticatedIdentity, AuthorizationConfig, AuthorizedUser,
    Credentials, JwtProviderConfig, Permission, RoleTemplate, UserMapping,
};
use axum::{
    body::Body,
    extract::State,
    http::{header::AUTHORIZATION, Request, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;
pub use tls::TlsConfig;

/// Shared state for auth middleware
pub struct AuthMiddlewareState {
    pub auth_service: AuthService,
}

/// Extract credentials from Authorization header
fn parse_authorization(header: &str) -> Option<(String, Credentials)> {
    let parts: Vec<&str> = header.splitn(2, ' ').collect();
    if parts.len() != 2 {
        return None;
    }

    let auth_type = parts[0].to_lowercase();
    let value = parts[1];

    let credentials = match auth_type.as_str() {
        "bearer" => Credentials::Bearer(value.to_string()),
        "apikey" | "api-key" | "x-api-key" => Credentials::ApiKey(value.to_string()),
        "aws" => {
            // AWS credentials should be passed as: AWS access_key:secret_key:session_token
            let cred_parts: Vec<&str> = value.splitn(3, ':').collect();
            if cred_parts.len() < 2 {
                return None;
            }
            Credentials::AwsCredentials {
                access_key_id: cred_parts[0].to_string(),
                secret_access_key: cred_parts[1].to_string(),
                session_token: cred_parts.get(2).map(|s| s.to_string()),
            }
        }
        "azure" | "azure-ad" => Credentials::AzureToken(value.to_string()),
        "gcp" | "google" => Credentials::GcpCredentials {
            token: value.to_string(),
        },
        _ => return None,
    };

    Some((auth_type, credentials))
}

/// Authentication middleware
pub async fn auth_middleware(
    State(state): State<Arc<AuthMiddlewareState>>,
    mut request: Request<Body>,
    next: Next,
) -> Response {
    // Skip auth if disabled
    if !state.auth_service.is_enabled() {
        request
            .extensions_mut()
            .insert(state.auth_service.anonymous_user());
        return next.run(request).await;
    }

    // Allow health and metrics endpoints without auth
    let path = request.uri().path();
    if path == "/health" || path == "/metrics" || path == "/api/v1/config" {
        request
            .extensions_mut()
            .insert(state.auth_service.anonymous_user());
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
                Json(json!({
                    "error": "Missing Authorization header",
                    "hint": "Use 'Authorization: Bearer <token>' or 'Authorization: ApiKey <key>'"
                })),
            )
                .into_response();
        }
    };

    // Parse credentials
    let (auth_type, credentials) = match parse_authorization(auth_header) {
        Some(c) => c,
        None => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({
                    "error": "Invalid Authorization header format",
                    "supported": ["Bearer", "ApiKey", "AWS", "Azure", "GCP"]
                })),
            )
                .into_response();
        }
    };

    // Authenticate and authorize
    match state
        .auth_service
        .authenticate_and_authorize(&auth_type, credentials)
        .await
    {
        Ok(user) => {
            tracing::debug!(
                identity = %user.identity.id,
                provider = ?user.identity.provider,
                permissions = ?user.permissions.len(),
                "Request authenticated"
            );
            request.extensions_mut().insert(user);
            next.run(request).await
        }
        Err(e) => {
            tracing::warn!(error = %e, "Authentication failed");
            let (status, message) = match &e {
                AuthError::InvalidCredentials => (StatusCode::UNAUTHORIZED, "Invalid credentials"),
                AuthError::ExpiredCredentials => (StatusCode::UNAUTHORIZED, "Credentials expired"),
                AuthError::NotAuthorized(_) => (StatusCode::FORBIDDEN, "Not authorized"),
                AuthError::ProviderError(_) => {
                    (StatusCode::INTERNAL_SERVER_ERROR, "Auth provider error")
                }
                AuthError::ConfigError(_) => (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Auth configuration error",
                ),
            };
            (
                status,
                Json(json!({
                    "error": message,
                    "details": e.to_string()
                })),
            )
                .into_response()
        }
    }
}

/// Extractor for the current authenticated user
#[derive(Clone)]
pub struct CurrentUser(pub AuthorizedUser);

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
            .get::<AuthorizedUser>()
            .cloned()
            .map(CurrentUser)
            .ok_or((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "Authentication state not found" })),
            ))
    }
}

/// Permission check middleware factory
pub fn require_permission(
    permission: Permission,
) -> impl Fn(CurrentUser) -> Result<(), (StatusCode, Json<serde_json::Value>)> + Clone {
    move |user: CurrentUser| {
        if user.0.has_permission(&permission) {
            Ok(())
        } else {
            Err((
                StatusCode::FORBIDDEN,
                Json(json!({
                    "error": "Permission denied",
                    "required": format!("{:?}", permission)
                })),
            ))
        }
    }
}

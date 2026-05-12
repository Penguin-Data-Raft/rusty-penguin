//! Enterprise Authentication Module
//!
//! This module provides enterprise-grade authentication and authorization:
//!
//! - **OIDC**: Multi-provider OpenID Connect (Azure AD, Okta, AWS, Google)
//! - **RBAC**: Role-based access control with PostgreSQL storage
//! - **Audit**: Comprehensive audit logging for compliance
//! - **API Keys**: Managed API keys with rotation and expiry
//!
//! # Architecture
//!
//! ```text
//! ┌─────────────────────────────────────────────────────────────────────┐
//! │                         Request Flow                                 │
//! │                                                                      │
//! │  Request ──► OIDC/APIKey ──► RBAC Check ──► Audit Log ──► Handler   │
//! │              (AuthN)         (AuthZ)        (Compliance)             │
//! └─────────────────────────────────────────────────────────────────────┘
//! ```
//!
//! # Configuration
//!
//! ```yaml
//! auth:
//!   oidc:
//!     enabled: true
//!     providers:
//!       - name: azure_ad
//!         issuer: https://login.microsoftonline.com/{tenant}/v2.0
//!         client_id: your-client-id
//!   
//!   api_keys:
//!     enabled: true
//!     storage: postgresql
//!   
//!   rbac:
//!     enabled: true
//!     storage: postgresql
//!   
//!   audit:
//!     enabled: true
//!     storage: postgresql
//!     retention_days: 2555
//! ```

pub mod api_keys;
pub mod audit;
pub mod middleware;
pub mod oidc;
pub mod rbac;

// Re-exports for convenience
pub use api_keys::{
    ApiKeyError, ApiKeyManager, ApiKeySummary, CreateApiKeyRequest,
    CreateApiKeyResponse, KeyEnvironment, ValidatedApiKey,
};
pub use audit::{
    AuditAction, AuditConfig, AuditEntry, AuditError, AuditEvent,
    AuditEventBuilder, AuditLogger, AuditOutcome, AuditQuery,
};
pub use middleware::{
    auth_middleware, audit_request, require_permission,
    AuthConfig, AuthContext, AuthError, AuthMethod, AuthState,
    CacheStats, Identity, IdentityCache,
};
pub use oidc::{
    OidcAuthenticator, OidcClaims, OidcConfig, OidcError,
    OidcIdentity, OidcProviderConfig,
};
pub use rbac::{
    EffectivePermissions, Permission, RbacAuthorizer, RbacError,
    Role, RoleAssignment, RoleTemplate,
};

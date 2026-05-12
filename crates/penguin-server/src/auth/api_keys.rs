//! API Key Management Module
//!
//! Provides secure API key authentication with PostgreSQL storage:
//!
//! - **Key Generation**: Cryptographically secure key generation
//! - **Key Hashing**: Keys stored as bcrypt/argon2 hashes
//! - **Scoped Keys**: Restrict keys to specific permissions/resources
//! - **Rotation**: Support for key rotation with grace periods
//! - **Expiry**: Automatic key expiration
//!
//! # Database Schema
//!
//! ```sql
//! CREATE TABLE penguin_api_keys (
//!     id UUID PRIMARY KEY,
//!     name VARCHAR(255) NOT NULL,
//!     description TEXT,
//!     
//!     -- Key (stored as hash, prefix stored for lookup)
//!     key_prefix VARCHAR(12) NOT NULL,      -- First 8 chars for lookup
//!     key_hash VARCHAR(255) NOT NULL,       -- Argon2/bcrypt hash
//!     
//!     -- Owner
//!     owner_id VARCHAR(255) NOT NULL,       -- User who created the key
//!     service_account BOOLEAN DEFAULT false,
//!     
//!     -- Permissions (like a user, keys have roles)
//!     role_id UUID REFERENCES penguin_roles(id),
//!     scope VARCHAR(512),
//!     
//!     -- Metadata
//!     created_at TIMESTAMPTZ DEFAULT NOW(),
//!     last_used_at TIMESTAMPTZ,
//!     expires_at TIMESTAMPTZ,
//!     revoked_at TIMESTAMPTZ,
//!     revoked_by VARCHAR(255),
//!     
//!     -- Usage tracking
//!     use_count BIGINT DEFAULT 0
//! );
//! ```
//!
//! # Key Format
//!
//! Keys follow the format: `pk_live_<random>` or `pk_test_<random>`
//!
//! - `pk_` - Penguin Key prefix
//! - `live_` or `test_` - Environment indicator
//! - `<random>` - 32 bytes of cryptographically random data (base64)
//!
//! # Example
//!
//! ```rust,ignore
//! let api_keys = ApiKeyManager::new(pool).await?;
//!
//! // Create a new key
//! let (key_id, raw_key) = api_keys.create_key(CreateApiKeyRequest {
//!     name: "CI Pipeline".to_string(),
//!     owner_id: "user-123".to_string(),
//!     role_name: Some("ci_cd".to_string()),
//!     expires_in_days: Some(365),
//!     ..Default::default()
//! }).await?;
//!
//! // Validate a key
//! let key_info = api_keys.validate_key("pk_live_abc123...").await?;
//! ```

use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool};
use std::sync::Arc;
use thiserror::Error;
use tokio::sync::RwLock;
use uuid::Uuid;

// ============================================================================
// Error Types
// ============================================================================

#[derive(Debug, Error)]
pub enum ApiKeyError {
    #[error("Database error: {0}")]
    Database(#[from] sqlx::Error),

    #[error("Invalid API key")]
    InvalidKey,

    #[error("API key expired")]
    KeyExpired,

    #[error("API key revoked")]
    KeyRevoked,

    #[error("API key not found: {0}")]
    KeyNotFound(String),

    #[error("Role not found: {0}")]
    RoleNotFound(String),

    #[error("Key generation error: {0}")]
    GenerationError(String),
}

pub type ApiKeyResult<T> = Result<T, ApiKeyError>;

// ============================================================================
// Key Environment
// ============================================================================

/// API key environment
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KeyEnvironment {
    Live,
    Test,
}

impl KeyEnvironment {
    pub fn as_str(&self) -> &'static str {
        match self {
            KeyEnvironment::Live => "live",
            KeyEnvironment::Test => "test",
        }
    }

    pub fn prefix(&self) -> &'static str {
        match self {
            KeyEnvironment::Live => "pk_live_",
            KeyEnvironment::Test => "pk_test_",
        }
    }
}

// ============================================================================
// Database Models
// ============================================================================

/// API key stored in database
#[derive(Debug, Clone, FromRow, Serialize, Deserialize)]
pub struct ApiKey {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,

    /// First 8 characters for lookup
    pub key_prefix: String,
    /// Hash of the full key
    #[serde(skip_serializing)]
    pub key_hash: String,

    pub owner_id: String,
    pub service_account: bool,

    pub scope: Option<String>,

    pub created_at: chrono::DateTime<chrono::Utc>,
    pub last_used_at: Option<chrono::DateTime<chrono::Utc>>,
    pub expires_at: Option<chrono::DateTime<chrono::Utc>>,
    pub revoked_at: Option<chrono::DateTime<chrono::Utc>>,
    pub revoked_by: Option<String>,

    pub use_count: i64,
}

/// Validated API key info (returned after successful validation)
#[derive(Debug, Clone, Serialize)]
pub struct ValidatedApiKey {
    pub id: Uuid,
    pub name: String,
    pub owner_id: String,
    pub service_account: bool,
    pub role_ids: Vec<Uuid>,
    pub scope: Option<String>,
}

// ============================================================================
// Request/Response Types
// ============================================================================

/// Request to create a new API key
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateApiKeyRequest {
    /// Human-readable name for the key
    pub name: String,

    /// Optional description
    pub description: Option<String>,

    /// User ID of the key owner
    pub owner_id: String,

    /// Whether this is a service account key
    pub service_account: bool,

    /// Roles to assign to this key (can be multiple)
    #[serde(default)]
    pub role_ids: Vec<Uuid>,

    /// Optional scope restriction
    pub scope: Option<String>,

    /// Key environment (live/test)
    pub environment: KeyEnvironment,

    /// Days until expiration (None = never expires)
    pub expires_in_days: Option<u32>,
}

impl Default for CreateApiKeyRequest {
    fn default() -> Self {
        Self {
            name: String::new(),
            description: None,
            owner_id: String::new(),
            service_account: false,
            role_ids: Vec::new(),
            scope: None,
            environment: KeyEnvironment::Live,
            expires_in_days: Some(365),
        }
    }
}

/// Response from creating an API key
#[derive(Debug, Clone, Serialize)]
pub struct CreateApiKeyResponse {
    /// Key ID
    pub id: Uuid,

    /// The raw API key (only returned once!)
    pub key: String,

    /// Key prefix for display
    pub key_prefix: String,

    /// When the key expires
    pub expires_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// API key summary (for listing, without sensitive data)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiKeySummary {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub key_prefix: String,
    pub owner_id: String,
    pub service_account: bool,
    pub role_ids: Vec<Uuid>,
    pub scope: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub last_used_at: Option<chrono::DateTime<chrono::Utc>>,
    pub expires_at: Option<chrono::DateTime<chrono::Utc>>,
    pub revoked_at: Option<chrono::DateTime<chrono::Utc>>,
    pub use_count: i64,
    pub is_active: bool,
}

impl ApiKeySummary {
    pub fn from_key_with_roles(key: ApiKey, role_ids: Vec<Uuid>) -> Self {
        let is_active = key.revoked_at.is_none()
            && key.expires_at.map_or(true, |exp| exp > chrono::Utc::now());

        Self {
            id: key.id,
            name: key.name,
            description: key.description,
            key_prefix: key.key_prefix,
            owner_id: key.owner_id,
            service_account: key.service_account,
            role_ids,
            scope: key.scope,
            created_at: key.created_at,
            last_used_at: key.last_used_at,
            expires_at: key.expires_at,
            revoked_at: key.revoked_at,
            use_count: key.use_count,
            is_active,
        }
    }
}

// ============================================================================
// API Key Manager
// ============================================================================

/// Cache entry for validated keys
struct KeyCacheEntry {
    validated: ValidatedApiKey,
    key_hash: String,
    expires_at: Option<chrono::DateTime<chrono::Utc>>,
    cached_at: std::time::Instant,
}

/// API Key Manager with PostgreSQL storage
pub struct ApiKeyManager {
    pool: PgPool,
    /// Cache of validated keys by prefix
    cache: Arc<RwLock<std::collections::HashMap<String, KeyCacheEntry>>>,
    /// Cache TTL
    cache_ttl: std::time::Duration,
}

impl ApiKeyManager {
    /// Create new API key manager
    pub async fn new(pool: PgPool) -> ApiKeyResult<Self> {
        let manager = Self {
            pool,
            cache: Arc::new(RwLock::new(std::collections::HashMap::new())),
            cache_ttl: std::time::Duration::from_secs(60), // 1 minute cache
        };

        manager.init_schema().await?;

        Ok(manager)
    }

    /// Initialize database schema
    async fn init_schema(&self) -> ApiKeyResult<()> {
        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS penguin_api_keys (
                id UUID PRIMARY KEY,
                name VARCHAR(255) NOT NULL,
                description TEXT,
                
                key_prefix VARCHAR(12) NOT NULL,
                key_hash VARCHAR(255) NOT NULL,
                
                owner_id VARCHAR(255) NOT NULL,
                service_account BOOLEAN NOT NULL DEFAULT false,
                
                scope VARCHAR(512),
                
                created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
                last_used_at TIMESTAMPTZ,
                expires_at TIMESTAMPTZ,
                revoked_at TIMESTAMPTZ,
                revoked_by VARCHAR(255),
                
                use_count BIGINT NOT NULL DEFAULT 0
            )
            "#,
        )
        .execute(&self.pool)
        .await?;

        // Junction table for API key roles (many-to-many)
        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS penguin_api_key_roles (
                api_key_id UUID NOT NULL REFERENCES penguin_api_keys(id) ON DELETE CASCADE,
                role_id UUID NOT NULL REFERENCES penguin_roles(id) ON DELETE CASCADE,
                PRIMARY KEY (api_key_id, role_id)
            )
            "#,
        )
        .execute(&self.pool)
        .await?;

        // Create indexes
        sqlx::query(
            r#"
            CREATE INDEX IF NOT EXISTS idx_api_keys_prefix 
            ON penguin_api_keys(key_prefix)
            "#,
        )
        .execute(&self.pool)
        .await?;

        sqlx::query(
            r#"
            CREATE INDEX IF NOT EXISTS idx_api_keys_owner 
            ON penguin_api_keys(owner_id)
            "#,
        )
        .execute(&self.pool)
        .await?;

        sqlx::query(
            r#"
            CREATE INDEX IF NOT EXISTS idx_api_keys_expires 
            ON penguin_api_keys(expires_at) 
            WHERE expires_at IS NOT NULL AND revoked_at IS NULL
            "#,
        )
        .execute(&self.pool)
        .await?;

        sqlx::query(
            r#"
            CREATE INDEX IF NOT EXISTS idx_api_key_roles_key
            ON penguin_api_key_roles(api_key_id)
            "#,
        )
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    // ========================================================================
    // Key Generation
    // ========================================================================

    /// Generate a new API key
    fn generate_key(env: KeyEnvironment) -> String {
        use base64::Engine;

        let mut random_bytes = [0u8; 32];
        getrandom::fill(&mut random_bytes).expect("Failed to generate random bytes");

        let encoded = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(random_bytes);
        format!("{}{}", env.prefix(), encoded)
    }

    /// Hash an API key for storage using Argon2
    /// 
    /// Argon2 is the winner of the Password Hashing Competition and provides:
    /// - Memory-hard hashing (resistant to GPU/ASIC attacks)
    /// - Built-in salt generation
    /// - Configurable time/memory cost
    fn hash_key(key: &str) -> String {
        use argon2::{
            password_hash::{rand_core::OsRng, PasswordHasher, SaltString},
            Argon2,
        };

        let salt = SaltString::generate(&mut OsRng);
        
        // Use default Argon2id (hybrid of Argon2i and Argon2d)
        // This provides good resistance against both side-channel and GPU attacks
        let argon2 = Argon2::default();
        
        argon2
            .hash_password(key.as_bytes(), &salt)
            .expect("Failed to hash API key")
            .to_string()
    }

    /// Verify a key against its Argon2 hash
    fn verify_key(key: &str, hash: &str) -> bool {
        use argon2::{
            password_hash::{PasswordHash, PasswordVerifier},
            Argon2,
        };

        let parsed_hash = match PasswordHash::new(hash) {
            Ok(h) => h,
            Err(_) => return false,
        };

        Argon2::default()
            .verify_password(key.as_bytes(), &parsed_hash)
            .is_ok()
    }

    /// Extract prefix from a key
    fn extract_prefix(key: &str) -> Option<String> {
        // Format: pk_live_<base64> or pk_test_<base64>
        // Prefix is first 12 characters (pk_live_ + 4 chars of random)
        if key.len() >= 12 && (key.starts_with("pk_live_") || key.starts_with("pk_test_")) {
            Some(key[..12].to_string())
        } else {
            None
        }
    }

    // ========================================================================
    // Key Management
    // ========================================================================

    /// Create a new API key
    pub async fn create_key(
        &self,
        request: CreateApiKeyRequest,
    ) -> ApiKeyResult<CreateApiKeyResponse> {
        let id = Uuid::new_v4();
        let raw_key = Self::generate_key(request.environment);
        let key_hash = Self::hash_key(&raw_key);
        let key_prefix = Self::extract_prefix(&raw_key)
            .ok_or_else(|| ApiKeyError::GenerationError("Failed to extract prefix".to_string()))?;

        let expires_at = request
            .expires_in_days
            .map(|days| chrono::Utc::now() + chrono::Duration::days(days as i64));

        // Insert the API key
        sqlx::query(
            r#"
            INSERT INTO penguin_api_keys (
                id, name, description, key_prefix, key_hash,
                owner_id, service_account, scope, expires_at
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
            "#,
        )
        .bind(id)
        .bind(&request.name)
        .bind(&request.description)
        .bind(&key_prefix)
        .bind(&key_hash)
        .bind(&request.owner_id)
        .bind(request.service_account)
        .bind(&request.scope)
        .bind(expires_at)
        .execute(&self.pool)
        .await?;

        // Insert role assignments
        for role_id in &request.role_ids {
            sqlx::query(
                r#"
                INSERT INTO penguin_api_key_roles (api_key_id, role_id)
                VALUES ($1, $2)
                ON CONFLICT DO NOTHING
                "#,
            )
            .bind(id)
            .bind(role_id)
            .execute(&self.pool)
            .await?;
        }

        tracing::info!(
            key_id = %id,
            name = %request.name,
            owner = %request.owner_id,
            roles = ?request.role_ids,
            "API key created"
        );

        Ok(CreateApiKeyResponse {
            id,
            key: raw_key,
            key_prefix,
            expires_at,
        })
    }

    /// Validate an API key
    pub async fn validate_key(&self, raw_key: &str) -> ApiKeyResult<ValidatedApiKey> {
        let prefix = Self::extract_prefix(raw_key).ok_or(ApiKeyError::InvalidKey)?;

        // Check cache first
        {
            let cache = self.cache.read().await;
            if let Some(entry) = cache.get(&prefix) {
                if entry.cached_at.elapsed() < self.cache_ttl {
                    // Verify hash
                    if Self::verify_key(raw_key, &entry.key_hash) {
                        // Check expiry
                        if let Some(exp) = entry.expires_at {
                            if exp <= chrono::Utc::now() {
                                return Err(ApiKeyError::KeyExpired);
                            }
                        }
                        return Ok(entry.validated.clone());
                    }
                }
            }
        }

        // Fetch from database
        let key = sqlx::query_as::<_, ApiKey>(
            r#"
            SELECT * FROM penguin_api_keys 
            WHERE key_prefix = $1
            "#,
        )
        .bind(&prefix)
        .fetch_optional(&self.pool)
        .await?
        .ok_or(ApiKeyError::InvalidKey)?;

        // Verify hash
        if !Self::verify_key(raw_key, &key.key_hash) {
            return Err(ApiKeyError::InvalidKey);
        }

        // Check if revoked
        if key.revoked_at.is_some() {
            return Err(ApiKeyError::KeyRevoked);
        }

        // Check expiry
        if let Some(exp) = key.expires_at {
            if exp <= chrono::Utc::now() {
                return Err(ApiKeyError::KeyExpired);
            }
        }

        // Fetch role IDs for this key
        let role_ids: Vec<Uuid> = sqlx::query_as::<_, (Uuid,)>(
            "SELECT role_id FROM penguin_api_key_roles WHERE api_key_id = $1"
        )
        .bind(key.id)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|(id,)| id)
        .collect();

        let validated = ValidatedApiKey {
            id: key.id,
            name: key.name.clone(),
            owner_id: key.owner_id.clone(),
            service_account: key.service_account,
            role_ids: role_ids.clone(),
            scope: key.scope.clone(),
        };

        // Update cache
        {
            let mut cache = self.cache.write().await;
            cache.insert(
                prefix,
                KeyCacheEntry {
                    validated: validated.clone(),
                    key_hash: key.key_hash,
                    expires_at: key.expires_at,
                    cached_at: std::time::Instant::now(),
                },
            );
        }

        // Update last_used_at and use_count (async, don't block)
        let pool = self.pool.clone();
        let key_id = key.id;
        tokio::spawn(async move {
            let _ = sqlx::query(
                r#"
                UPDATE penguin_api_keys 
                SET last_used_at = NOW(), use_count = use_count + 1
                WHERE id = $1
                "#,
            )
            .bind(key_id)
            .execute(&pool)
            .await;
        });

        Ok(validated)
    }

    /// Revoke an API key
    pub async fn revoke_key(&self, key_id: Uuid, revoked_by: &str) -> ApiKeyResult<()> {
        let result = sqlx::query(
            r#"
            UPDATE penguin_api_keys 
            SET revoked_at = NOW(), revoked_by = $2
            WHERE id = $1 AND revoked_at IS NULL
            "#,
        )
        .bind(key_id)
        .bind(revoked_by)
        .execute(&self.pool)
        .await?;

        if result.rows_affected() == 0 {
            return Err(ApiKeyError::KeyNotFound(key_id.to_string()));
        }

        // Invalidate cache
        self.cache.write().await.clear();

        tracing::info!(
            key_id = %key_id,
            revoked_by = %revoked_by,
            "API key revoked"
        );

        Ok(())
    }

    /// Get role IDs for an API key
    async fn get_key_roles(&self, key_id: Uuid) -> ApiKeyResult<Vec<Uuid>> {
        let role_ids: Vec<Uuid> = sqlx::query_as::<_, (Uuid,)>(
            "SELECT role_id FROM penguin_api_key_roles WHERE api_key_id = $1"
        )
        .bind(key_id)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|(id,)| id)
        .collect();
        Ok(role_ids)
    }

    /// Get API key by ID
    pub async fn get_key(&self, key_id: Uuid) -> ApiKeyResult<Option<ApiKeySummary>> {
        let key = sqlx::query_as::<_, ApiKey>(
            "SELECT * FROM penguin_api_keys WHERE id = $1",
        )
        .bind(key_id)
        .fetch_optional(&self.pool)
        .await?;

        match key {
            Some(k) => {
                let role_ids = self.get_key_roles(k.id).await?;
                Ok(Some(ApiKeySummary::from_key_with_roles(k, role_ids)))
            }
            None => Ok(None),
        }
    }

    /// List keys for a user
    pub async fn list_user_keys(&self, owner_id: &str) -> ApiKeyResult<Vec<ApiKeySummary>> {
        let keys = sqlx::query_as::<_, ApiKey>(
            r#"
            SELECT * FROM penguin_api_keys 
            WHERE owner_id = $1 
            ORDER BY created_at DESC
            "#,
        )
        .bind(owner_id)
        .fetch_all(&self.pool)
        .await?;

        let mut summaries = Vec::new();
        for key in keys {
            let role_ids = self.get_key_roles(key.id).await?;
            summaries.push(ApiKeySummary::from_key_with_roles(key, role_ids));
        }
        Ok(summaries)
    }

    /// List all active keys
    pub async fn list_active_keys(&self) -> ApiKeyResult<Vec<ApiKeySummary>> {
        let keys = sqlx::query_as::<_, ApiKey>(
            r#"
            SELECT * FROM penguin_api_keys 
            WHERE revoked_at IS NULL 
            AND (expires_at IS NULL OR expires_at > NOW())
            ORDER BY created_at DESC
            "#,
        )
        .fetch_all(&self.pool)
        .await?;

        let mut summaries = Vec::new();
        for key in keys {
            let role_ids = self.get_key_roles(key.id).await?;
            summaries.push(ApiKeySummary::from_key_with_roles(key, role_ids));
        }
        Ok(summaries)
    }

    /// List all keys (including revoked/expired)
    pub async fn list_all_keys(&self) -> ApiKeyResult<Vec<ApiKeySummary>> {
        let keys = sqlx::query_as::<_, ApiKey>(
            "SELECT * FROM penguin_api_keys ORDER BY created_at DESC",
        )
        .fetch_all(&self.pool)
        .await?;

        let mut summaries = Vec::new();
        for key in keys {
            let role_ids = self.get_key_roles(key.id).await?;
            summaries.push(ApiKeySummary::from_key_with_roles(key, role_ids));
        }
        Ok(summaries)
    }

    /// Cleanup expired keys (soft delete - keep for audit)
    pub async fn cleanup_expired(&self) -> ApiKeyResult<u64> {
        // We don't actually delete, just ensure they're marked appropriately
        // This is for finding keys that expired without explicit revocation
        let result = sqlx::query(
            r#"
            UPDATE penguin_api_keys 
            SET revoked_at = expires_at, revoked_by = 'system:expiry'
            WHERE expires_at < NOW() 
            AND revoked_at IS NULL
            "#,
        )
        .execute(&self.pool)
        .await?;

        let updated = result.rows_affected();
        if updated > 0 {
            tracing::info!(count = updated, "Marked expired API keys as revoked");
        }

        Ok(updated)
    }

    /// Rotate a key (create new, optionally revoke old)
    pub async fn rotate_key(
        &self,
        old_key_id: Uuid,
        revoke_old: bool,
        rotated_by: &str,
    ) -> ApiKeyResult<CreateApiKeyResponse> {
        // Get the old key
        let old_key = sqlx::query_as::<_, ApiKey>(
            "SELECT * FROM penguin_api_keys WHERE id = $1",
        )
        .bind(old_key_id)
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| ApiKeyError::KeyNotFound(old_key_id.to_string()))?;

        // Determine environment from old key prefix
        let env = if old_key.key_prefix.contains("test") {
            KeyEnvironment::Test
        } else {
            KeyEnvironment::Live
        };

        // Calculate new expiry (same duration as old, from now)
        let expires_in_days = old_key.expires_at.map(|exp| {
            let remaining = exp - old_key.created_at;
            (remaining.num_days() as u32).max(1)
        });

        // Get role IDs for this key
        let role_ids = self.get_key_roles(old_key.id).await?;

        // Create new key with same settings
        let new_key = self
            .create_key(CreateApiKeyRequest {
                name: format!("{} (rotated)", old_key.name),
                description: old_key.description,
                owner_id: old_key.owner_id,
                service_account: old_key.service_account,
                role_ids,
                scope: old_key.scope,
                environment: env,
                expires_in_days,
            })
            .await?;

        // Optionally revoke old key
        if revoke_old {
            self.revoke_key(old_key_id, rotated_by).await?;
        }

        tracing::info!(
            old_key_id = %old_key_id,
            new_key_id = %new_key.id,
            revoked_old = revoke_old,
            "API key rotated"
        );

        Ok(new_key)
    }

    /// Clear the validation cache
    pub async fn clear_cache(&self) {
        self.cache.write().await.clear();
    }
}

// ============================================================================
// Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_key_format() {
        let live_key = ApiKeyManager::generate_key(KeyEnvironment::Live);
        assert!(live_key.starts_with("pk_live_"));
        assert!(live_key.len() > 20);

        let test_key = ApiKeyManager::generate_key(KeyEnvironment::Test);
        assert!(test_key.starts_with("pk_test_"));
    }

    #[test]
    fn test_prefix_extraction() {
        let key = "pk_live_ABC123XYZ789";
        let prefix = ApiKeyManager::extract_prefix(key);
        assert_eq!(prefix, Some("pk_live_ABC1".to_string()));

        let invalid = "invalid_key";
        assert!(ApiKeyManager::extract_prefix(invalid).is_none());
    }

    #[test]
    fn test_key_hashing() {
        let key = "pk_live_test123456789";
        let hash = ApiKeyManager::hash_key(key);

        assert!(ApiKeyManager::verify_key(key, &hash));
        assert!(!ApiKeyManager::verify_key("wrong_key", &hash));
    }

    #[test]
    fn test_api_key_summary() {
        let key = ApiKey {
            id: Uuid::new_v4(),
            name: "Test Key".to_string(),
            description: None,
            key_prefix: "pk_live_ABC1".to_string(),
            key_hash: "hash".to_string(),
            owner_id: "user-123".to_string(),
            service_account: false,
            scope: None,
            created_at: chrono::Utc::now(),
            last_used_at: None,
            expires_at: None,
            revoked_at: None,
            revoked_by: None,
            use_count: 0,
        };

        let summary = ApiKeySummary::from_key_with_roles(key, vec![]);
        assert!(summary.is_active);
    }
}

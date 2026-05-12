//! Audit Logging Module
//!
//! Provides enterprise compliance audit logging with PostgreSQL storage:
//!
//! - **Action Logging**: Record all API operations
//! - **Identity Tracking**: Who performed the action
//! - **Resource Tracking**: What was affected
//! - **Retention Policies**: Configurable retention periods
//! - **Query Support**: Search and filter audit logs
//!
//! # Database Schema
//!
//! ```sql
//! CREATE TABLE penguin_audit_log (
//!     id UUID PRIMARY KEY,
//!     timestamp TIMESTAMPTZ NOT NULL DEFAULT NOW(),
//!     
//!     -- Identity
//!     user_id VARCHAR(255),
//!     user_email VARCHAR(255),
//!     user_name VARCHAR(255),
//!     auth_method VARCHAR(50),           -- oidc, api_key, anonymous
//!     
//!     -- Action
//!     action VARCHAR(100) NOT NULL,      -- branch:create, table:write
//!     result VARCHAR(20) NOT NULL,       -- success, denied, error
//!     
//!     -- Resource
//!     resource_type VARCHAR(50),         -- namespace, table, branch
//!     resource_id VARCHAR(512),
//!     resource_name VARCHAR(512),
//!     
//!     -- Context
//!     request_id UUID,
//!     client_ip INET,
//!     user_agent TEXT,
//!     
//!     -- Details
//!     details JSONB,
//!     error_message TEXT,
//!     duration_ms INTEGER
//! );
//! ```
//!
//! # Example
//!
//! ```rust,ignore
//! let audit = AuditLogger::new(pool).await?;
//!
//! audit.log(AuditEvent {
//!     action: AuditAction::BranchCreate,
//!     user_id: Some("user-123".to_string()),
//!     resource_type: Some("branch".to_string()),
//!     resource_name: Some("feature/new-schema".to_string()),
//!     result: AuditResult::Success,
//!     ..Default::default()
//! }).await?;
//! ```

use std::{net::IpAddr, sync::Arc};

use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use sqlx::{FromRow, PgPool};
use thiserror::Error;
use tokio::sync::mpsc;
use uuid::Uuid;

// ============================================================================
// Error Types
// ============================================================================

#[derive(Debug, Error)]
pub enum AuditError {
    #[error("Database error: {0}")]
    Database(#[from] sqlx::Error),

    #[error("Channel send error")]
    ChannelClosed,

    #[error("Invalid query parameter: {0}")]
    InvalidQuery(String),
}

pub type AuditResult<T> = Result<T, AuditError>;

// ============================================================================
// Audit Actions
// ============================================================================

/// All auditable actions in Penguin
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditAction {
    // Authentication
    Login,
    Logout,
    TokenRefresh,
    ApiKeyUsed,

    // Catalog operations
    CatalogList,
    CatalogGet,
    CatalogCreate,
    CatalogUpdate,
    CatalogDelete,

    // Namespace operations
    NamespaceList,
    NamespaceGet,
    NamespaceCreate,
    NamespaceUpdate,
    NamespaceDelete,

    // Table operations
    TableList,
    TableGet,
    TableCreate,
    TableUpdate,
    TableWrite,
    TableDrop,
    TableCommit,

    // Branch operations
    BranchList,
    BranchGet,
    BranchCreate,
    BranchUpdate,
    BranchMerge,
    BranchDelete,
    BranchCheckout,

    // Tag operations
    TagList,
    TagGet,
    TagCreate,
    TagDelete,

    // View operations
    ViewList,
    ViewGet,
    ViewCreate,
    ViewDrop,

    // Query operations
    QueryExecute,
    QueryExplain,

    // Admin operations
    UserCreate,
    UserUpdate,
    UserDelete,
    RoleCreate,
    RoleUpdate,
    RoleDelete,
    RoleAssign,
    RoleRevoke,
    ApiKeyCreate,
    ApiKeyRevoke,

    // System operations
    ConfigUpdate,
    SystemHealthCheck,
}

impl AuditAction {
    pub fn as_str(&self) -> &'static str {
        match self {
            AuditAction::Login => "auth:login",
            AuditAction::Logout => "auth:logout",
            AuditAction::TokenRefresh => "auth:token_refresh",
            AuditAction::ApiKeyUsed => "auth:api_key_used",
            AuditAction::CatalogList => "catalog:list",
            AuditAction::CatalogGet => "catalog:get",
            AuditAction::CatalogCreate => "catalog:create",
            AuditAction::CatalogUpdate => "catalog:update",
            AuditAction::CatalogDelete => "catalog:delete",
            AuditAction::NamespaceList => "namespace:list",
            AuditAction::NamespaceGet => "namespace:get",
            AuditAction::NamespaceCreate => "namespace:create",
            AuditAction::NamespaceUpdate => "namespace:update",
            AuditAction::NamespaceDelete => "namespace:delete",
            AuditAction::TableList => "table:list",
            AuditAction::TableGet => "table:get",
            AuditAction::TableCreate => "table:create",
            AuditAction::TableUpdate => "table:update",
            AuditAction::TableWrite => "table:write",
            AuditAction::TableDrop => "table:drop",
            AuditAction::TableCommit => "table:commit",
            AuditAction::BranchList => "branch:list",
            AuditAction::BranchGet => "branch:get",
            AuditAction::BranchCreate => "branch:create",
            AuditAction::BranchUpdate => "branch:update",
            AuditAction::BranchMerge => "branch:merge",
            AuditAction::BranchDelete => "branch:delete",
            AuditAction::BranchCheckout => "branch:checkout",
            AuditAction::TagList => "tag:list",
            AuditAction::TagGet => "tag:get",
            AuditAction::TagCreate => "tag:create",
            AuditAction::TagDelete => "tag:delete",
            AuditAction::ViewList => "view:list",
            AuditAction::ViewGet => "view:get",
            AuditAction::ViewCreate => "view:create",
            AuditAction::ViewDrop => "view:drop",
            AuditAction::QueryExecute => "query:execute",
            AuditAction::QueryExplain => "query:explain",
            AuditAction::UserCreate => "admin:user_create",
            AuditAction::UserUpdate => "admin:user_update",
            AuditAction::UserDelete => "admin:user_delete",
            AuditAction::RoleCreate => "admin:role_create",
            AuditAction::RoleUpdate => "admin:role_update",
            AuditAction::RoleDelete => "admin:role_delete",
            AuditAction::RoleAssign => "admin:role_assign",
            AuditAction::RoleRevoke => "admin:role_revoke",
            AuditAction::ApiKeyCreate => "admin:api_key_create",
            AuditAction::ApiKeyRevoke => "admin:api_key_revoke",
            AuditAction::ConfigUpdate => "system:config_update",
            AuditAction::SystemHealthCheck => "system:health_check",
        }
    }
}

// ============================================================================
// Audit Result
// ============================================================================

/// Result of an audited action
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditOutcome {
    Success,
    Denied,
    Error,
    NotFound,
    ValidationError,
}

impl AuditOutcome {
    pub fn as_str(&self) -> &'static str {
        match self {
            AuditOutcome::Success => "success",
            AuditOutcome::Denied => "denied",
            AuditOutcome::Error => "error",
            AuditOutcome::NotFound => "not_found",
            AuditOutcome::ValidationError => "validation_error",
        }
    }
}

// ============================================================================
// Audit Event
// ============================================================================

/// Audit event to be logged
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEvent {
    /// Unique event ID (auto-generated if None)
    pub id: Option<Uuid>,

    /// Timestamp (auto-generated if None)
    pub timestamp: Option<chrono::DateTime<chrono::Utc>>,

    // Identity
    pub user_id: Option<String>,
    pub user_email: Option<String>,
    pub user_name: Option<String>,
    pub auth_method: Option<String>,

    // Action
    pub action: AuditAction,
    pub result: AuditOutcome,

    // Resource
    pub resource_type: Option<String>,
    pub resource_id: Option<String>,
    pub resource_name: Option<String>,

    // Context
    pub request_id: Option<Uuid>,
    pub client_ip: Option<IpAddr>,
    pub user_agent: Option<String>,

    // Details
    pub details: Option<JsonValue>,
    pub error_message: Option<String>,
    pub duration_ms: Option<i32>,
}

impl Default for AuditEvent {
    fn default() -> Self {
        Self {
            id: None,
            timestamp: None,
            user_id: None,
            user_email: None,
            user_name: None,
            auth_method: None,
            action: AuditAction::SystemHealthCheck,
            result: AuditOutcome::Success,
            resource_type: None,
            resource_id: None,
            resource_name: None,
            request_id: None,
            client_ip: None,
            user_agent: None,
            details: None,
            error_message: None,
            duration_ms: None,
        }
    }
}

impl AuditEvent {
    /// Create a new audit event builder
    pub fn builder(action: AuditAction) -> AuditEventBuilder {
        AuditEventBuilder::new(action)
    }
}

// ============================================================================
// Audit Event Builder
// ============================================================================

/// Builder for audit events
pub struct AuditEventBuilder {
    event: AuditEvent,
}

impl AuditEventBuilder {
    pub fn new(action: AuditAction) -> Self {
        Self {
            event: AuditEvent {
                action,
                ..Default::default()
            },
        }
    }

    pub fn user(
        mut self,
        id: impl Into<String>,
        email: Option<String>,
        name: Option<String>,
    ) -> Self {
        self.event.user_id = Some(id.into());
        self.event.user_email = email;
        self.event.user_name = name;
        self
    }

    pub fn auth_method(mut self, method: impl Into<String>) -> Self {
        self.event.auth_method = Some(method.into());
        self
    }

    pub fn result(mut self, result: AuditOutcome) -> Self {
        self.event.result = result;
        self
    }

    pub fn resource(
        mut self,
        resource_type: impl Into<String>,
        resource_id: Option<String>,
        resource_name: Option<String>,
    ) -> Self {
        self.event.resource_type = Some(resource_type.into());
        self.event.resource_id = resource_id;
        self.event.resource_name = resource_name;
        self
    }

    pub fn request_id(mut self, id: Uuid) -> Self {
        self.event.request_id = Some(id);
        self
    }

    pub fn client_ip(mut self, ip: IpAddr) -> Self {
        self.event.client_ip = Some(ip);
        self
    }

    pub fn user_agent(mut self, ua: impl Into<String>) -> Self {
        self.event.user_agent = Some(ua.into());
        self
    }

    pub fn details(mut self, details: JsonValue) -> Self {
        self.event.details = Some(details);
        self
    }

    pub fn error(mut self, message: impl Into<String>) -> Self {
        self.event.error_message = Some(message.into());
        self.event.result = AuditOutcome::Error;
        self
    }

    pub fn duration_ms(mut self, ms: i32) -> Self {
        self.event.duration_ms = Some(ms);
        self
    }

    pub fn build(self) -> AuditEvent {
        self.event
    }
}

// ============================================================================
// Stored Audit Entry
// ============================================================================

/// Audit entry as stored in database
#[derive(Debug, Clone, FromRow, Serialize, Deserialize)]
pub struct AuditEntry {
    pub id: Uuid,
    pub timestamp: chrono::DateTime<chrono::Utc>,
    pub user_id: Option<String>,
    pub user_email: Option<String>,
    pub user_name: Option<String>,
    pub auth_method: Option<String>,
    pub action: String,
    pub result: String,
    pub resource_type: Option<String>,
    pub resource_id: Option<String>,
    pub resource_name: Option<String>,
    pub request_id: Option<Uuid>,
    pub client_ip: Option<String>,
    pub user_agent: Option<String>,
    pub details: Option<JsonValue>,
    pub error_message: Option<String>,
    pub duration_ms: Option<i32>,
}

// ============================================================================
// Query Parameters
// ============================================================================

/// Query parameters for searching audit logs
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AuditQuery {
    /// Filter by user ID
    pub user_id: Option<String>,

    /// Filter by action (exact match)
    pub action: Option<String>,

    /// Filter by action prefix (e.g., "branch:" for all branch actions)
    pub action_prefix: Option<String>,

    /// Filter by result
    pub result: Option<AuditOutcome>,

    /// Filter by resource type
    pub resource_type: Option<String>,

    /// Filter by resource ID
    pub resource_id: Option<String>,

    /// Start time (inclusive)
    pub start_time: Option<chrono::DateTime<chrono::Utc>>,

    /// End time (inclusive)
    pub end_time: Option<chrono::DateTime<chrono::Utc>>,

    /// Request ID
    pub request_id: Option<Uuid>,

    /// Client IP
    pub client_ip: Option<String>,

    /// Limit results
    pub limit: Option<i64>,

    /// Offset for pagination
    pub offset: Option<i64>,
}

// ============================================================================
// Audit Logger
// ============================================================================

/// Audit logger with async batching
pub struct AuditLogger {
    pool: PgPool,
    sender: mpsc::Sender<AuditEvent>,
    config: AuditConfig,
}

/// Audit logger configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditConfig {
    /// Enable audit logging
    pub enabled: bool,

    /// Batch size for async writes
    pub batch_size: usize,

    /// Flush interval in milliseconds
    pub flush_interval_ms: u64,

    /// Retention period in days (0 = forever)
    pub retention_days: u32,

    /// Actions to exclude from logging
    pub exclude_actions: Vec<String>,
}

impl Default for AuditConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            batch_size: 100,
            flush_interval_ms: 1000,
            retention_days: 2555, // ~7 years (common compliance requirement)
            exclude_actions: vec!["system:health_check".to_string()],
        }
    }
}

impl AuditLogger {
    /// Create new audit logger
    pub async fn new(pool: PgPool, config: AuditConfig) -> AuditResult<Arc<Self>> {
        // Initialize schema
        Self::init_schema(&pool).await?;

        // Create channel for async logging
        let (sender, receiver) = mpsc::channel::<AuditEvent>(10000);

        let logger = Arc::new(Self {
            pool: pool.clone(),
            sender,
            config: config.clone(),
        });

        // Start background writer
        let writer_pool = pool;
        let writer_config = config;
        tokio::spawn(async move {
            Self::background_writer(receiver, writer_pool, writer_config).await;
        });

        Ok(logger)
    }

    /// Initialize database schema
    async fn init_schema(pool: &PgPool) -> AuditResult<()> {
        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS penguin_audit_log (
                id UUID PRIMARY KEY,
                timestamp TIMESTAMPTZ NOT NULL DEFAULT NOW(),
                
                -- Identity
                user_id VARCHAR(255),
                user_email VARCHAR(255),
                user_name VARCHAR(255),
                auth_method VARCHAR(50),
                
                -- Action
                action VARCHAR(100) NOT NULL,
                result VARCHAR(20) NOT NULL,
                
                -- Resource
                resource_type VARCHAR(50),
                resource_id VARCHAR(512),
                resource_name VARCHAR(512),
                
                -- Context
                request_id UUID,
                client_ip VARCHAR(45),
                user_agent TEXT,
                
                -- Details
                details JSONB,
                error_message TEXT,
                duration_ms INTEGER
            )
            "#,
        )
        .execute(pool)
        .await?;

        // Create indexes for common queries
        sqlx::query(
            r#"
            CREATE INDEX IF NOT EXISTS idx_audit_timestamp 
            ON penguin_audit_log(timestamp DESC)
            "#,
        )
        .execute(pool)
        .await?;

        sqlx::query(
            r#"
            CREATE INDEX IF NOT EXISTS idx_audit_user 
            ON penguin_audit_log(user_id, timestamp DESC)
            "#,
        )
        .execute(pool)
        .await?;

        sqlx::query(
            r#"
            CREATE INDEX IF NOT EXISTS idx_audit_action 
            ON penguin_audit_log(action, timestamp DESC)
            "#,
        )
        .execute(pool)
        .await?;

        sqlx::query(
            r#"
            CREATE INDEX IF NOT EXISTS idx_audit_resource 
            ON penguin_audit_log(resource_type, resource_id)
            "#,
        )
        .execute(pool)
        .await?;

        sqlx::query(
            r#"
            CREATE INDEX IF NOT EXISTS idx_audit_request 
            ON penguin_audit_log(request_id)
            WHERE request_id IS NOT NULL
            "#,
        )
        .execute(pool)
        .await?;

        Ok(())
    }

    /// Background writer task
    async fn background_writer(
        mut receiver: mpsc::Receiver<AuditEvent>,
        pool: PgPool,
        config: AuditConfig,
    ) {
        let mut batch = Vec::with_capacity(config.batch_size);
        let flush_interval = tokio::time::Duration::from_millis(config.flush_interval_ms);

        loop {
            let flush = tokio::select! {
                event = receiver.recv() => {
                    match event {
                        Some(e) => {
                            batch.push(e);
                            batch.len() >= config.batch_size
                        }
                        None => {
                            // Channel closed, flush remaining and exit
                            if !batch.is_empty() {
                                let _ = Self::write_batch(&pool, &batch).await;
                            }
                            break;
                        }
                    }
                }
                _ = tokio::time::sleep(flush_interval) => {
                    !batch.is_empty()
                }
            };

            if flush {
                if let Err(e) = Self::write_batch(&pool, &batch).await {
                    tracing::error!(error = %e, "Failed to write audit batch");
                }
                batch.clear();
            }
        }
    }

    /// Write batch of events to database
    async fn write_batch(pool: &PgPool, events: &[AuditEvent]) -> AuditResult<()> {
        for event in events {
            let id = event.id.unwrap_or_else(Uuid::new_v4);
            let timestamp = event.timestamp.unwrap_or_else(chrono::Utc::now);

            sqlx::query(
                r#"
                INSERT INTO penguin_audit_log (
                    id, timestamp, user_id, user_email, user_name, auth_method,
                    action, result, resource_type, resource_id, resource_name,
                    request_id, client_ip, user_agent, details, error_message, duration_ms
                ) VALUES (
                    $1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17
                )
                "#,
            )
            .bind(id)
            .bind(timestamp)
            .bind(&event.user_id)
            .bind(&event.user_email)
            .bind(&event.user_name)
            .bind(&event.auth_method)
            .bind(event.action.as_str())
            .bind(event.result.as_str())
            .bind(&event.resource_type)
            .bind(&event.resource_id)
            .bind(&event.resource_name)
            .bind(event.request_id)
            .bind(event.client_ip.map(|ip| ip.to_string()))
            .bind(&event.user_agent)
            .bind(&event.details)
            .bind(&event.error_message)
            .bind(event.duration_ms)
            .execute(pool)
            .await?;
        }

        tracing::debug!(count = events.len(), "Wrote audit batch");
        Ok(())
    }

    /// Log an audit event (async, non-blocking)
    pub async fn log(&self, event: AuditEvent) -> AuditResult<()> {
        if !self.config.enabled {
            return Ok(());
        }

        // Check exclusions
        if self
            .config
            .exclude_actions
            .contains(&event.action.as_str().to_string())
        {
            return Ok(());
        }

        self.sender
            .send(event)
            .await
            .map_err(|_| AuditError::ChannelClosed)?;

        Ok(())
    }

    /// Log and return immediately (fire-and-forget)
    pub fn log_fire_and_forget(&self, event: AuditEvent) {
        if !self.config.enabled {
            return;
        }

        if self
            .config
            .exclude_actions
            .contains(&event.action.as_str().to_string())
        {
            return;
        }

        let sender = self.sender.clone();
        tokio::spawn(async move {
            let _ = sender.send(event).await;
        });
    }

    /// Query audit logs
    pub async fn query(&self, params: AuditQuery) -> AuditResult<Vec<AuditEntry>> {
        let mut query = String::from("SELECT * FROM penguin_audit_log WHERE 1=1");
        let mut bind_index = 1;

        // Build dynamic query
        if params.user_id.is_some() {
            query.push_str(&format!(" AND user_id = ${}", bind_index));
            bind_index += 1;
        }
        if params.action.is_some() {
            query.push_str(&format!(" AND action = ${}", bind_index));
            bind_index += 1;
        }
        if params.action_prefix.is_some() {
            query.push_str(&format!(" AND action LIKE ${}", bind_index));
            bind_index += 1;
        }
        if params.result.is_some() {
            query.push_str(&format!(" AND result = ${}", bind_index));
            bind_index += 1;
        }
        if params.resource_type.is_some() {
            query.push_str(&format!(" AND resource_type = ${}", bind_index));
            bind_index += 1;
        }
        if params.resource_id.is_some() {
            query.push_str(&format!(" AND resource_id = ${}", bind_index));
            bind_index += 1;
        }
        if params.start_time.is_some() {
            query.push_str(&format!(" AND timestamp >= ${}", bind_index));
            bind_index += 1;
        }
        if params.end_time.is_some() {
            query.push_str(&format!(" AND timestamp <= ${}", bind_index));
            bind_index += 1;
        }
        if params.request_id.is_some() {
            query.push_str(&format!(" AND request_id = ${}", bind_index));
            bind_index += 1;
        }
        if params.client_ip.is_some() {
            query.push_str(&format!(" AND client_ip = ${}", bind_index));
            #[allow(unused_assignments)]
            {
                bind_index += 1;
            }
        }

        query.push_str(" ORDER BY timestamp DESC");

        if let Some(limit) = params.limit {
            query.push_str(&format!(" LIMIT {}", limit));
        }
        if let Some(offset) = params.offset {
            query.push_str(&format!(" OFFSET {}", offset));
        }

        // Execute with bindings
        let mut sqlx_query = sqlx::query_as::<_, AuditEntry>(&query);

        if let Some(ref v) = params.user_id {
            sqlx_query = sqlx_query.bind(v);
        }
        if let Some(ref v) = params.action {
            sqlx_query = sqlx_query.bind(v);
        }
        if let Some(ref v) = params.action_prefix {
            sqlx_query = sqlx_query.bind(format!("{}%", v));
        }
        if let Some(v) = params.result {
            sqlx_query = sqlx_query.bind(v.as_str());
        }
        if let Some(ref v) = params.resource_type {
            sqlx_query = sqlx_query.bind(v);
        }
        if let Some(ref v) = params.resource_id {
            sqlx_query = sqlx_query.bind(v);
        }
        if let Some(v) = params.start_time {
            sqlx_query = sqlx_query.bind(v);
        }
        if let Some(v) = params.end_time {
            sqlx_query = sqlx_query.bind(v);
        }
        if let Some(v) = params.request_id {
            sqlx_query = sqlx_query.bind(v);
        }
        if let Some(ref v) = params.client_ip {
            sqlx_query = sqlx_query.bind(v);
        }

        let entries = sqlx_query.fetch_all(&self.pool).await?;
        Ok(entries)
    }

    /// Get audit entry by ID
    pub async fn get(&self, id: Uuid) -> AuditResult<Option<AuditEntry>> {
        let entry =
            sqlx::query_as::<_, AuditEntry>("SELECT * FROM penguin_audit_log WHERE id = $1")
                .bind(id)
                .fetch_optional(&self.pool)
                .await?;

        Ok(entry)
    }

    /// Get recent entries for a user
    pub async fn get_user_recent(&self, user_id: &str, limit: i64) -> AuditResult<Vec<AuditEntry>> {
        let entries = sqlx::query_as::<_, AuditEntry>(
            r#"
            SELECT * FROM penguin_audit_log 
            WHERE user_id = $1 
            ORDER BY timestamp DESC 
            LIMIT $2
            "#,
        )
        .bind(user_id)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;

        Ok(entries)
    }

    /// Get entries for a specific resource
    pub async fn get_resource_history(
        &self,
        resource_type: &str,
        resource_id: &str,
        limit: i64,
    ) -> AuditResult<Vec<AuditEntry>> {
        let entries = sqlx::query_as::<_, AuditEntry>(
            r#"
            SELECT * FROM penguin_audit_log 
            WHERE resource_type = $1 AND resource_id = $2
            ORDER BY timestamp DESC 
            LIMIT $3
            "#,
        )
        .bind(resource_type)
        .bind(resource_id)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;

        Ok(entries)
    }

    /// Count entries matching query
    pub async fn count(&self, _params: AuditQuery) -> AuditResult<i64> {
        // Simplified count query (TODO: implement full filtering)
        let count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM penguin_audit_log")
            .fetch_one(&self.pool)
            .await?;

        Ok(count.0)
    }

    /// Cleanup old entries based on retention policy
    pub async fn cleanup(&self) -> AuditResult<u64> {
        if self.config.retention_days == 0 {
            return Ok(0);
        }

        let cutoff = chrono::Utc::now() - chrono::Duration::days(self.config.retention_days as i64);

        let result = sqlx::query("DELETE FROM penguin_audit_log WHERE timestamp < $1")
            .bind(cutoff)
            .execute(&self.pool)
            .await?;

        let deleted = result.rows_affected();
        if deleted > 0 {
            tracing::info!(
                deleted = deleted,
                retention_days = self.config.retention_days,
                "Cleaned up old audit entries"
            );
        }

        Ok(deleted)
    }
}

// ============================================================================
// Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_audit_action_str() {
        assert_eq!(AuditAction::BranchCreate.as_str(), "branch:create");
        assert_eq!(AuditAction::TableWrite.as_str(), "table:write");
        assert_eq!(AuditAction::Login.as_str(), "auth:login");
    }

    #[test]
    fn test_audit_event_builder() {
        let event = AuditEvent::builder(AuditAction::BranchCreate)
            .user("user-123", Some("alice@example.com".to_string()), None)
            .auth_method("oidc")
            .resource(
                "branch",
                Some("branch-456".to_string()),
                Some("feature/test".to_string()),
            )
            .result(AuditOutcome::Success)
            .duration_ms(42)
            .build();

        assert_eq!(event.action, AuditAction::BranchCreate);
        assert_eq!(event.user_id, Some("user-123".to_string()));
        assert_eq!(event.resource_type, Some("branch".to_string()));
        assert_eq!(event.duration_ms, Some(42));
    }

    #[test]
    fn test_default_config() {
        let config = AuditConfig::default();
        assert!(config.enabled);
        assert_eq!(config.retention_days, 2555);
        assert!(config
            .exclude_actions
            .contains(&"system:health_check".to_string()));
    }
}

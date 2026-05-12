//! Role-Based Access Control (RBAC) Module
//!
//! Provides enterprise-grade authorization with PostgreSQL storage:
//!
//! - **Roles**: Named permission sets (admin, developer, viewer)
//! - **Permissions**: Fine-grained actions (branch:create, table:write)
//! - **Scopes**: Resource-level restrictions (namespace:analytics/*)
//! - **Role Assignments**: User-to-role mappings with optional scope
//!
//! # Database Schema
//!
//! ```sql
//! -- Roles table
//! CREATE TABLE penguin_roles (
//!     id UUID PRIMARY KEY,
//!     name VARCHAR(255) UNIQUE NOT NULL,
//!     description TEXT,
//!     permissions TEXT[] NOT NULL,
//!     created_at TIMESTAMPTZ DEFAULT NOW(),
//!     updated_at TIMESTAMPTZ DEFAULT NOW()
//! );
//!
//! -- Role assignments (user -> role with optional scope)
//! CREATE TABLE penguin_role_assignments (
//!     id UUID PRIMARY KEY,
//!     user_id VARCHAR(255) NOT NULL,      -- from OIDC sub claim
//!     role_id UUID REFERENCES penguin_roles(id),
//!     scope VARCHAR(512),                  -- optional: namespace:analytics/*
//!     created_at TIMESTAMPTZ DEFAULT NOW(),
//!     created_by VARCHAR(255),
//!     expires_at TIMESTAMPTZ,
//!     UNIQUE(user_id, role_id, scope)
//! );
//! ```
//!
//! # Example
//!
//! ```rust,ignore
//! let rbac = RbacAuthorizer::new(pool).await?;
//!
//! // Check permission
//! let allowed = rbac.check_permission(
//!     "user-123",
//!     Permission::BranchCreate,
//!     Some("namespace:analytics/sales")
//! ).await?;
//!
//! // Get user's effective permissions
//! let perms = rbac.get_user_permissions("user-123").await?;
//! ```

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool};
use thiserror::Error;
use tokio::sync::RwLock;
use uuid::Uuid;

// ============================================================================
// Error Types
// ============================================================================

#[derive(Debug, Error)]
pub enum RbacError {
    #[error("Database error: {0}")]
    Database(#[from] sqlx::Error),

    #[error("Role not found: {0}")]
    RoleNotFound(String),

    #[error("Permission denied: {action} on {resource}")]
    PermissionDenied { action: String, resource: String },

    #[error("Invalid scope pattern: {0}")]
    InvalidScope(String),

    #[error("Role already exists: {0}")]
    RoleExists(String),
}

pub type RbacResult<T> = Result<T, RbacError>;

// ============================================================================
// Permission Definitions
// ============================================================================

/// All permissions available in Penguin
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    // Catalog permissions
    CatalogRead,
    CatalogWrite,
    CatalogAdmin,

    // Namespace permissions
    NamespaceRead,
    NamespaceCreate,
    NamespaceUpdate,
    NamespaceDelete,

    // Table permissions
    TableRead,
    TableWrite,
    TableCreate,
    TableDrop,
    TableAlter,

    // Branch permissions (core Penguin feature)
    BranchRead,
    BranchCreate,
    BranchUpdate,
    BranchMerge,
    BranchDelete,

    // Tag permissions
    TagRead,
    TagCreate,
    TagDelete,

    // View permissions
    ViewRead,
    ViewCreate,
    ViewDrop,

    // Admin permissions
    UserManage,
    RoleManage,
    AuditRead,
    SystemAdmin,
}

impl Permission {
    /// Convert to string representation
    pub fn as_str(&self) -> &'static str {
        match self {
            Permission::CatalogRead => "catalog:read",
            Permission::CatalogWrite => "catalog:write",
            Permission::CatalogAdmin => "catalog:admin",
            Permission::NamespaceRead => "namespace:read",
            Permission::NamespaceCreate => "namespace:create",
            Permission::NamespaceUpdate => "namespace:update",
            Permission::NamespaceDelete => "namespace:delete",
            Permission::TableRead => "table:read",
            Permission::TableWrite => "table:write",
            Permission::TableCreate => "table:create",
            Permission::TableDrop => "table:drop",
            Permission::TableAlter => "table:alter",
            Permission::BranchRead => "branch:read",
            Permission::BranchCreate => "branch:create",
            Permission::BranchUpdate => "branch:update",
            Permission::BranchMerge => "branch:merge",
            Permission::BranchDelete => "branch:delete",
            Permission::TagRead => "tag:read",
            Permission::TagCreate => "tag:create",
            Permission::TagDelete => "tag:delete",
            Permission::ViewRead => "view:read",
            Permission::ViewCreate => "view:create",
            Permission::ViewDrop => "view:drop",
            Permission::UserManage => "user:manage",
            Permission::RoleManage => "role:manage",
            Permission::AuditRead => "audit:read",
            Permission::SystemAdmin => "system:admin",
        }
    }

    /// Parse from string
    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "catalog:read" => Some(Permission::CatalogRead),
            "catalog:write" => Some(Permission::CatalogWrite),
            "catalog:admin" => Some(Permission::CatalogAdmin),
            "namespace:read" => Some(Permission::NamespaceRead),
            "namespace:create" => Some(Permission::NamespaceCreate),
            "namespace:update" => Some(Permission::NamespaceUpdate),
            "namespace:delete" => Some(Permission::NamespaceDelete),
            "table:read" => Some(Permission::TableRead),
            "table:write" => Some(Permission::TableWrite),
            "table:create" => Some(Permission::TableCreate),
            "table:drop" => Some(Permission::TableDrop),
            "table:alter" => Some(Permission::TableAlter),
            "branch:read" => Some(Permission::BranchRead),
            "branch:create" => Some(Permission::BranchCreate),
            "branch:update" => Some(Permission::BranchUpdate),
            "branch:merge" => Some(Permission::BranchMerge),
            "branch:delete" => Some(Permission::BranchDelete),
            "tag:read" => Some(Permission::TagRead),
            "tag:create" => Some(Permission::TagCreate),
            "tag:delete" => Some(Permission::TagDelete),
            "view:read" => Some(Permission::ViewRead),
            "view:create" => Some(Permission::ViewCreate),
            "view:drop" => Some(Permission::ViewDrop),
            "user:manage" => Some(Permission::UserManage),
            "role:manage" => Some(Permission::RoleManage),
            "audit:read" => Some(Permission::AuditRead),
            "system:admin" => Some(Permission::SystemAdmin),
            _ => None,
        }
    }

    /// Get all permissions
    pub fn all() -> Vec<Permission> {
        vec![
            Permission::CatalogRead,
            Permission::CatalogWrite,
            Permission::CatalogAdmin,
            Permission::NamespaceRead,
            Permission::NamespaceCreate,
            Permission::NamespaceUpdate,
            Permission::NamespaceDelete,
            Permission::TableRead,
            Permission::TableWrite,
            Permission::TableCreate,
            Permission::TableDrop,
            Permission::TableAlter,
            Permission::BranchRead,
            Permission::BranchCreate,
            Permission::BranchUpdate,
            Permission::BranchMerge,
            Permission::BranchDelete,
            Permission::TagRead,
            Permission::TagCreate,
            Permission::TagDelete,
            Permission::ViewRead,
            Permission::ViewCreate,
            Permission::ViewDrop,
            Permission::UserManage,
            Permission::RoleManage,
            Permission::AuditRead,
            Permission::SystemAdmin,
        ]
    }
}

// ============================================================================
// Built-in Role Templates
// ============================================================================

/// Predefined role templates for common use cases
#[derive(Debug, Clone)]
pub struct RoleTemplate {
    pub name: &'static str,
    pub description: &'static str,
    pub permissions: Vec<Permission>,
}

impl RoleTemplate {
    /// System administrator - full access
    pub fn admin() -> Self {
        Self {
            name: "admin",
            description: "Full system administrator access",
            permissions: Permission::all(),
        }
    }

    /// Data engineer - create/manage branches and tables
    pub fn data_engineer() -> Self {
        Self {
            name: "data_engineer",
            description: "Create and manage branches, tables, and namespaces",
            permissions: vec![
                Permission::CatalogRead,
                Permission::NamespaceRead,
                Permission::NamespaceCreate,
                Permission::TableRead,
                Permission::TableWrite,
                Permission::TableCreate,
                Permission::TableAlter,
                Permission::BranchRead,
                Permission::BranchCreate,
                Permission::BranchUpdate,
                Permission::BranchMerge,
                Permission::TagRead,
                Permission::TagCreate,
                Permission::ViewRead,
                Permission::ViewCreate,
            ],
        }
    }

    /// Developer - work with branches, read/write tables
    pub fn developer() -> Self {
        Self {
            name: "developer",
            description: "Work with branches and modify tables",
            permissions: vec![
                Permission::CatalogRead,
                Permission::NamespaceRead,
                Permission::TableRead,
                Permission::TableWrite,
                Permission::BranchRead,
                Permission::BranchCreate,
                Permission::BranchUpdate,
                Permission::TagRead,
                Permission::ViewRead,
            ],
        }
    }

    /// Analyst - read-only access
    pub fn analyst() -> Self {
        Self {
            name: "analyst",
            description: "Read-only access to catalogs, tables, and branches",
            permissions: vec![
                Permission::CatalogRead,
                Permission::NamespaceRead,
                Permission::TableRead,
                Permission::BranchRead,
                Permission::TagRead,
                Permission::ViewRead,
            ],
        }
    }

    /// CI/CD service account - merge branches, deploy
    pub fn ci_cd() -> Self {
        Self {
            name: "ci_cd",
            description: "CI/CD pipeline service account for automated deployments",
            permissions: vec![
                Permission::CatalogRead,
                Permission::NamespaceRead,
                Permission::TableRead,
                Permission::TableWrite,
                Permission::BranchRead,
                Permission::BranchMerge,
                Permission::TagRead,
                Permission::TagCreate,
            ],
        }
    }

    /// Branch admin - manage branches only
    pub fn branch_admin() -> Self {
        Self {
            name: "branch_admin",
            description: "Full control over branches and tags",
            permissions: vec![
                Permission::CatalogRead,
                Permission::NamespaceRead,
                Permission::TableRead,
                Permission::BranchRead,
                Permission::BranchCreate,
                Permission::BranchUpdate,
                Permission::BranchMerge,
                Permission::BranchDelete,
                Permission::TagRead,
                Permission::TagCreate,
                Permission::TagDelete,
            ],
        }
    }

    /// Get all built-in templates
    pub fn all_templates() -> Vec<RoleTemplate> {
        vec![
            Self::admin(),
            Self::data_engineer(),
            Self::developer(),
            Self::analyst(),
            Self::ci_cd(),
            Self::branch_admin(),
        ]
    }
}

// ============================================================================
// Database Models
// ============================================================================

/// Role stored in PostgreSQL
#[derive(Debug, Clone, FromRow, Serialize, Deserialize)]
pub struct Role {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub permissions: Vec<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

/// Role assignment (user -> role with optional scope)
#[derive(Debug, Clone, FromRow, Serialize, Deserialize)]
pub struct RoleAssignment {
    pub id: Uuid,
    pub user_id: String,
    pub role_id: Uuid,
    pub scope: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub created_by: Option<String>,
    pub expires_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// User's effective permissions (computed from role assignments)
#[derive(Debug, Clone, Serialize)]
pub struct EffectivePermissions {
    pub user_id: String,
    pub global_permissions: HashSet<Permission>,
    pub scoped_permissions: HashMap<String, HashSet<Permission>>,
}

// ============================================================================
// RBAC Authorizer
// ============================================================================

/// Role cache entry
struct RoleCacheEntry {
    role: Role,
    cached_at: std::time::Instant,
}

/// RBAC Authorizer with PostgreSQL storage
pub struct RbacAuthorizer {
    pool: PgPool,
    /// Cache of roles by ID
    role_cache: Arc<RwLock<HashMap<Uuid, RoleCacheEntry>>>,
    /// Cache of user permissions
    user_cache: Arc<RwLock<HashMap<String, (EffectivePermissions, std::time::Instant)>>>,
    /// Cache TTL
    cache_ttl: std::time::Duration,
}

impl RbacAuthorizer {
    /// Create new RBAC authorizer
    pub async fn new(pool: PgPool) -> RbacResult<Self> {
        let authorizer = Self {
            pool,
            role_cache: Arc::new(RwLock::new(HashMap::new())),
            user_cache: Arc::new(RwLock::new(HashMap::new())),
            cache_ttl: std::time::Duration::from_secs(300), // 5 minutes
        };

        // Initialize schema
        authorizer.init_schema().await?;

        Ok(authorizer)
    }

    /// Initialize database schema
    async fn init_schema(&self) -> RbacResult<()> {
        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS penguin_roles (
                id UUID PRIMARY KEY,
                name VARCHAR(255) UNIQUE NOT NULL,
                description TEXT,
                permissions TEXT[] NOT NULL DEFAULT '{}',
                created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
                updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
            )
            "#,
        )
        .execute(&self.pool)
        .await?;

        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS penguin_role_assignments (
                id UUID PRIMARY KEY,
                user_id VARCHAR(255) NOT NULL,
                role_id UUID NOT NULL REFERENCES penguin_roles(id) ON DELETE CASCADE,
                scope VARCHAR(512) NOT NULL DEFAULT '',
                created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
                created_by VARCHAR(255),
                expires_at TIMESTAMPTZ,
                UNIQUE(user_id, role_id, scope)
            )
            "#,
        )
        .execute(&self.pool)
        .await?;

        // Create indexes
        sqlx::query(
            r#"
            CREATE INDEX IF NOT EXISTS idx_role_assignments_user 
            ON penguin_role_assignments(user_id)
            "#,
        )
        .execute(&self.pool)
        .await?;

        sqlx::query(
            r#"
            CREATE INDEX IF NOT EXISTS idx_role_assignments_expires 
            ON penguin_role_assignments(expires_at) 
            WHERE expires_at IS NOT NULL
            "#,
        )
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    /// Seed built-in roles (idempotent)
    pub async fn seed_builtin_roles(&self) -> RbacResult<()> {
        for template in RoleTemplate::all_templates() {
            let permissions: Vec<String> = template
                .permissions
                .iter()
                .map(|p| p.as_str().to_string())
                .collect();

            sqlx::query(
                r#"
                INSERT INTO penguin_roles (id, name, description, permissions)
                VALUES ($1, $2, $3, $4)
                ON CONFLICT (name) DO UPDATE SET
                    description = EXCLUDED.description,
                    permissions = EXCLUDED.permissions,
                    updated_at = NOW()
                "#,
            )
            .bind(Uuid::new_v4())
            .bind(template.name)
            .bind(template.description)
            .bind(&permissions)
            .execute(&self.pool)
            .await?;
        }

        tracing::info!(
            "Seeded {} built-in roles",
            RoleTemplate::all_templates().len()
        );
        Ok(())
    }

    // ========================================================================
    // Role Management
    // ========================================================================

    /// Create a new role
    pub async fn create_role(
        &self,
        name: &str,
        description: Option<&str>,
        permissions: Vec<Permission>,
    ) -> RbacResult<Role> {
        let id = Uuid::new_v4();
        let perm_strings: Vec<String> =
            permissions.iter().map(|p| p.as_str().to_string()).collect();

        let role = sqlx::query_as::<_, Role>(
            r#"
            INSERT INTO penguin_roles (id, name, description, permissions)
            VALUES ($1, $2, $3, $4)
            RETURNING *
            "#,
        )
        .bind(id)
        .bind(name)
        .bind(description)
        .bind(&perm_strings)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| {
            if let sqlx::Error::Database(ref db_err) = e {
                if db_err.is_unique_violation() {
                    return RbacError::RoleExists(name.to_string());
                }
            }
            RbacError::Database(e)
        })?;

        // Invalidate cache
        self.role_cache.write().await.remove(&id);

        Ok(role)
    }

    /// Get role by name
    pub async fn get_role_by_name(&self, name: &str) -> RbacResult<Option<Role>> {
        let role = sqlx::query_as::<_, Role>(r#"SELECT * FROM penguin_roles WHERE name = $1"#)
            .bind(name)
            .fetch_optional(&self.pool)
            .await?;

        Ok(role)
    }

    /// Get role by ID (with caching)
    pub async fn get_role(&self, id: Uuid) -> RbacResult<Option<Role>> {
        // Check cache first
        {
            let cache = self.role_cache.read().await;
            if let Some(entry) = cache.get(&id) {
                if entry.cached_at.elapsed() < self.cache_ttl {
                    return Ok(Some(entry.role.clone()));
                }
            }
        }

        // Fetch from database
        let role = sqlx::query_as::<_, Role>(r#"SELECT * FROM penguin_roles WHERE id = $1"#)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;

        // Update cache
        if let Some(ref r) = role {
            let mut cache = self.role_cache.write().await;
            cache.insert(
                id,
                RoleCacheEntry {
                    role: r.clone(),
                    cached_at: std::time::Instant::now(),
                },
            );
        }

        Ok(role)
    }

    /// List all roles
    pub async fn list_roles(&self) -> RbacResult<Vec<Role>> {
        let roles = sqlx::query_as::<_, Role>(r#"SELECT * FROM penguin_roles ORDER BY name"#)
            .fetch_all(&self.pool)
            .await?;

        Ok(roles)
    }

    /// Update role permissions
    pub async fn update_role_permissions(
        &self,
        role_id: Uuid,
        permissions: Vec<Permission>,
    ) -> RbacResult<Role> {
        let perm_strings: Vec<String> =
            permissions.iter().map(|p| p.as_str().to_string()).collect();

        let role = sqlx::query_as::<_, Role>(
            r#"
            UPDATE penguin_roles 
            SET permissions = $2, updated_at = NOW()
            WHERE id = $1
            RETURNING *
            "#,
        )
        .bind(role_id)
        .bind(&perm_strings)
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| RbacError::RoleNotFound(role_id.to_string()))?;

        // Invalidate caches
        self.role_cache.write().await.remove(&role_id);
        self.user_cache.write().await.clear();

        Ok(role)
    }

    /// Delete role
    pub async fn delete_role(&self, role_id: Uuid) -> RbacResult<()> {
        let result = sqlx::query(r#"DELETE FROM penguin_roles WHERE id = $1"#)
            .bind(role_id)
            .execute(&self.pool)
            .await?;

        if result.rows_affected() == 0 {
            return Err(RbacError::RoleNotFound(role_id.to_string()));
        }

        // Invalidate caches
        self.role_cache.write().await.remove(&role_id);
        self.user_cache.write().await.clear();

        Ok(())
    }

    // ========================================================================
    // Role Assignment
    // ========================================================================

    /// Assign role to user
    pub async fn assign_role(
        &self,
        user_id: &str,
        role_name: &str,
        scope: Option<&str>,
        assigned_by: Option<&str>,
        expires_at: Option<chrono::DateTime<chrono::Utc>>,
    ) -> RbacResult<RoleAssignment> {
        // Get role ID
        let role = self
            .get_role_by_name(role_name)
            .await?
            .ok_or_else(|| RbacError::RoleNotFound(role_name.to_string()))?;

        let assignment = sqlx::query_as::<_, RoleAssignment>(
            r#"
            INSERT INTO penguin_role_assignments (id, user_id, role_id, scope, created_by, expires_at)
            VALUES ($1, $2, $3, $4, $5, $6)
            ON CONFLICT (user_id, role_id, COALESCE(scope, '')) DO UPDATE SET
                expires_at = EXCLUDED.expires_at,
                created_by = EXCLUDED.created_by
            RETURNING *
            "#,
        )
        .bind(Uuid::new_v4())
        .bind(user_id)
        .bind(role.id)
        .bind(scope)
        .bind(assigned_by)
        .bind(expires_at)
        .fetch_one(&self.pool)
        .await?;

        // Invalidate user cache
        self.user_cache.write().await.remove(user_id);

        tracing::info!(
            user_id = user_id,
            role = role_name,
            scope = ?scope,
            "Role assigned"
        );

        Ok(assignment)
    }

    /// Revoke role from user
    pub async fn revoke_role(
        &self,
        user_id: &str,
        role_name: &str,
        scope: Option<&str>,
    ) -> RbacResult<()> {
        let role = self
            .get_role_by_name(role_name)
            .await?
            .ok_or_else(|| RbacError::RoleNotFound(role_name.to_string()))?;

        let result = if let Some(s) = scope {
            sqlx::query(
                r#"
                DELETE FROM penguin_role_assignments 
                WHERE user_id = $1 AND role_id = $2 AND scope = $3
                "#,
            )
            .bind(user_id)
            .bind(role.id)
            .bind(s)
            .execute(&self.pool)
            .await?
        } else {
            sqlx::query(
                r#"
                DELETE FROM penguin_role_assignments 
                WHERE user_id = $1 AND role_id = $2 AND scope IS NULL
                "#,
            )
            .bind(user_id)
            .bind(role.id)
            .execute(&self.pool)
            .await?
        };

        if result.rows_affected() == 0 {
            tracing::warn!(
                user_id = user_id,
                role = role_name,
                "Role assignment not found for revocation"
            );
        }

        // Invalidate user cache
        self.user_cache.write().await.remove(user_id);

        Ok(())
    }

    /// Get user's role assignments
    pub async fn get_user_assignments(&self, user_id: &str) -> RbacResult<Vec<RoleAssignment>> {
        let assignments = sqlx::query_as::<_, RoleAssignment>(
            r#"
            SELECT * FROM penguin_role_assignments 
            WHERE user_id = $1 
            AND (expires_at IS NULL OR expires_at > NOW())
            "#,
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?;

        Ok(assignments)
    }

    /// List all users with their role assignments
    pub async fn list_users_with_roles(&self) -> RbacResult<Vec<(String, Vec<RoleAssignment>)>> {
        // Get all unique users
        let users: Vec<(String,)> = sqlx::query_as(
            r#"
            SELECT DISTINCT user_id FROM penguin_role_assignments
            WHERE (expires_at IS NULL OR expires_at > NOW())
            ORDER BY user_id
            "#,
        )
        .fetch_all(&self.pool)
        .await?;

        let mut result = Vec::new();
        for (user_id,) in users {
            let assignments = self.get_user_assignments(&user_id).await?;
            result.push((user_id, assignments));
        }

        Ok(result)
    }

    // ========================================================================
    // Permission Checking
    // ========================================================================

    /// Get user's effective permissions (with caching)
    pub async fn get_effective_permissions(
        &self,
        user_id: &str,
    ) -> RbacResult<EffectivePermissions> {
        // Check cache
        {
            let cache = self.user_cache.read().await;
            if let Some((perms, cached_at)) = cache.get(user_id) {
                if cached_at.elapsed() < self.cache_ttl {
                    return Ok(perms.clone());
                }
            }
        }

        // Compute from database
        let assignments = self.get_user_assignments(user_id).await?;

        let mut global_permissions = HashSet::new();
        let mut scoped_permissions: HashMap<String, HashSet<Permission>> = HashMap::new();

        for assignment in assignments {
            let role = match self.get_role(assignment.role_id).await? {
                Some(r) => r,
                None => continue,
            };

            let perms: HashSet<Permission> = role
                .permissions
                .iter()
                .filter_map(|s| Permission::from_str(s))
                .collect();

            if let Some(scope) = assignment.scope {
                scoped_permissions.entry(scope).or_default().extend(perms);
            } else {
                global_permissions.extend(perms);
            }
        }

        let effective = EffectivePermissions {
            user_id: user_id.to_string(),
            global_permissions,
            scoped_permissions,
        };

        // Update cache
        {
            let mut cache = self.user_cache.write().await;
            cache.insert(
                user_id.to_string(),
                (effective.clone(), std::time::Instant::now()),
            );
        }

        Ok(effective)
    }

    /// Check if user has permission (optionally within scope)
    pub async fn check_permission(
        &self,
        user_id: &str,
        permission: Permission,
        resource_scope: Option<&str>,
    ) -> RbacResult<bool> {
        let effective = self.get_effective_permissions(user_id).await?;

        // System admin has all permissions
        if effective
            .global_permissions
            .contains(&Permission::SystemAdmin)
        {
            return Ok(true);
        }

        // Check global permissions
        if effective.global_permissions.contains(&permission) {
            return Ok(true);
        }

        // Check scoped permissions if resource scope provided
        if let Some(resource) = resource_scope {
            for (scope_pattern, perms) in &effective.scoped_permissions {
                if scope_matches(scope_pattern, resource) && perms.contains(&permission) {
                    return Ok(true);
                }
            }
        }

        Ok(false)
    }

    /// Require permission or return error
    pub async fn require_permission(
        &self,
        user_id: &str,
        permission: Permission,
        resource_scope: Option<&str>,
    ) -> RbacResult<()> {
        if !self
            .check_permission(user_id, permission, resource_scope)
            .await?
        {
            return Err(RbacError::PermissionDenied {
                action: permission.as_str().to_string(),
                resource: resource_scope.unwrap_or("*").to_string(),
            });
        }
        Ok(())
    }

    /// Check multiple permissions (any match)
    pub async fn check_any_permission(
        &self,
        user_id: &str,
        permissions: &[Permission],
        resource_scope: Option<&str>,
    ) -> RbacResult<bool> {
        for perm in permissions {
            if self
                .check_permission(user_id, *perm, resource_scope)
                .await?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Check multiple permissions (all required)
    pub async fn check_all_permissions(
        &self,
        user_id: &str,
        permissions: &[Permission],
        resource_scope: Option<&str>,
    ) -> RbacResult<bool> {
        for perm in permissions {
            if !self
                .check_permission(user_id, *perm, resource_scope)
                .await?
            {
                return Ok(false);
            }
        }
        Ok(true)
    }

    // ========================================================================
    // Cache Management
    // ========================================================================

    /// Clear all caches
    pub async fn clear_cache(&self) {
        self.role_cache.write().await.clear();
        self.user_cache.write().await.clear();
    }

    /// Invalidate cache for specific user
    pub async fn invalidate_user_cache(&self, user_id: &str) {
        self.user_cache.write().await.remove(user_id);
    }
}

// ============================================================================
// Scope Matching
// ============================================================================

/// Check if a scope pattern matches a resource
///
/// Patterns:
/// - `*` matches everything
/// - `namespace:foo/*` matches `namespace:foo/bar`, `namespace:foo/bar/baz`
/// - `namespace:foo/bar` matches exactly `namespace:foo/bar`
fn scope_matches(pattern: &str, resource: &str) -> bool {
    if pattern == "*" {
        return true;
    }

    if pattern.ends_with("/*") {
        let prefix = &pattern[..pattern.len() - 1]; // Remove trailing *
        return resource.starts_with(prefix) || resource == &pattern[..pattern.len() - 2];
    }

    pattern == resource
}

// ============================================================================
// Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_permission_roundtrip() {
        for perm in Permission::all() {
            let s = perm.as_str();
            let parsed = Permission::from_str(s);
            assert_eq!(parsed, Some(perm), "Failed for permission: {:?}", perm);
        }
    }

    #[test]
    fn test_scope_matching() {
        // Wildcard matches everything
        assert!(scope_matches("*", "namespace:foo/bar"));
        assert!(scope_matches("*", "anything"));

        // Prefix matching
        assert!(scope_matches("namespace:foo/*", "namespace:foo/bar"));
        assert!(scope_matches("namespace:foo/*", "namespace:foo/bar/baz"));
        assert!(scope_matches("namespace:foo/*", "namespace:foo"));
        assert!(!scope_matches("namespace:foo/*", "namespace:other/bar"));

        // Exact matching
        assert!(scope_matches("namespace:foo/bar", "namespace:foo/bar"));
        assert!(!scope_matches("namespace:foo/bar", "namespace:foo/baz"));
    }

    #[test]
    fn test_role_templates() {
        let admin = RoleTemplate::admin();
        assert_eq!(admin.name, "admin");
        assert!(admin.permissions.contains(&Permission::SystemAdmin));

        let analyst = RoleTemplate::analyst();
        assert!(analyst.permissions.contains(&Permission::TableRead));
        assert!(!analyst.permissions.contains(&Permission::TableWrite));
    }
}

//! Admin API handlers for user, role, and API key management
//!
//! Provides REST endpoints for:
//! - User role assignments (list, assign, revoke)
//! - Role management (list, create, update, delete)
//! - API key management (list, create, revoke, rotate)
//!
//! All endpoints require admin privileges (user:manage or role:manage
//! permissions).

use std::sync::Arc;

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    auth::{
        api_keys::{CreateApiKeyRequest as ManagerCreateRequest, KeyEnvironment},
        rbac::Permission,
    },
    server::AppState,
};

// ============================================================================
// Request/Response Types
// ============================================================================

/// List users query parameters
#[derive(Debug, Deserialize)]
pub struct ListUsersQuery {
    /// Filter by role name
    pub role: Option<String>,
    /// Page number (1-indexed)
    pub page: Option<u32>,
    /// Page size (default 50, max 100)
    pub page_size: Option<u32>,
}

/// User with their role assignments
#[derive(Debug, Serialize)]
pub struct UserWithRoles {
    pub user_id: String,
    pub roles: Vec<UserRoleAssignment>,
}

/// A user's role assignment
#[derive(Debug, Serialize)]
pub struct UserRoleAssignment {
    pub id: Uuid,
    pub role_name: String,
    pub role_id: Uuid,
    pub scope: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub created_by: Option<String>,
    pub expires_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// Request to assign a role to a user
#[derive(Debug, Deserialize)]
pub struct AssignRoleRequest {
    pub user_id: String,
    pub role_name: String,
    pub scope: Option<String>,
    /// Days until the assignment expires
    pub expires_in_days: Option<u32>,
}

/// Request to revoke a role from a user  
#[derive(Debug, Deserialize)]
pub struct RevokeRoleRequest {
    pub user_id: String,
    pub role_name: String,
    pub scope: Option<String>,
}

/// Role definition
#[derive(Debug, Serialize, Deserialize)]
pub struct RoleResponse {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub permissions: Vec<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
    pub is_builtin: bool,
}

/// Request to create a new role
#[derive(Debug, Deserialize)]
pub struct CreateRoleRequest {
    pub name: String,
    pub description: Option<String>,
    pub permissions: Vec<String>,
}

/// Request to update a role
#[derive(Debug, Deserialize)]
pub struct UpdateRoleRequest {
    pub description: Option<String>,
    pub permissions: Option<Vec<String>>,
}

/// API key in list response (no secret)
#[derive(Debug, Serialize)]
pub struct ApiKeyListItem {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub key_prefix: String,
    pub owner_id: String,
    pub role_ids: Vec<Uuid>,
    pub role_names: Vec<String>,
    pub scope: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub last_used_at: Option<chrono::DateTime<chrono::Utc>>,
    pub expires_at: Option<chrono::DateTime<chrono::Utc>>,
    pub is_revoked: bool,
    pub use_count: i64,
}

/// Request to create an API key
#[derive(Debug, Deserialize)]
pub struct CreateApiKeyRequest {
    pub name: String,
    pub description: Option<String>,
    /// Role IDs to assign to this key (can be multiple)
    #[serde(default)]
    pub role_ids: Vec<Uuid>,
    pub scope: Option<String>,
    /// Days until expiry (default: no expiry)
    pub expires_in_days: Option<u32>,
}

/// Response after creating an API key (includes the secret)
#[derive(Debug, Serialize)]
pub struct CreateApiKeyResponse {
    pub id: Uuid,
    pub name: String,
    /// The raw API key - only shown once!
    pub key: String,
    pub key_prefix: String,
    pub expires_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// Request to rotate an API key
#[derive(Debug, Deserialize)]
pub struct RotateApiKeyRequest {
    /// Hours to keep old key valid (grace period)
    pub grace_period_hours: Option<u32>,
}

/// Response after rotating an API key
#[derive(Debug, Serialize)]
pub struct RotateApiKeyResponse {
    pub id: Uuid,
    /// The new raw API key
    pub key: String,
    pub key_prefix: String,
    /// When the old key will stop working
    pub old_key_expires_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// Stats for the admin dashboard
#[derive(Debug, Serialize)]
pub struct AdminStats {
    pub total_users: u64,
    pub total_roles: u64,
    pub total_api_keys: u64,
    pub active_api_keys: u64,
}

/// Available permissions list
#[derive(Debug, Serialize)]
pub struct PermissionInfo {
    pub name: String,
    pub category: String,
    pub description: String,
}

// ============================================================================
// Handlers
// ============================================================================

/// GET /api/v1/admin/stats
/// Get admin dashboard statistics
pub async fn get_admin_stats(State(_state): State<Arc<AppState>>) -> impl IntoResponse {
    // TODO: Implement with actual database queries once RBAC is integrated
    let stats = AdminStats {
        total_users: 0,
        total_roles: 6, // Built-in roles
        total_api_keys: 0,
        active_api_keys: 0,
    };

    Json(stats)
}

/// GET /api/v1/admin/permissions
/// List all available permissions
pub async fn list_permissions() -> impl IntoResponse {
    let permissions = vec![
        // Catalog
        PermissionInfo {
            name: "catalog:read".into(),
            category: "Catalog".into(),
            description: "Read catalog metadata".into(),
        },
        PermissionInfo {
            name: "catalog:write".into(),
            category: "Catalog".into(),
            description: "Modify catalog metadata".into(),
        },
        PermissionInfo {
            name: "catalog:admin".into(),
            category: "Catalog".into(),
            description: "Full catalog administration".into(),
        },
        // Namespace
        PermissionInfo {
            name: "namespace:read".into(),
            category: "Namespace".into(),
            description: "List and read namespaces".into(),
        },
        PermissionInfo {
            name: "namespace:create".into(),
            category: "Namespace".into(),
            description: "Create new namespaces".into(),
        },
        PermissionInfo {
            name: "namespace:update".into(),
            category: "Namespace".into(),
            description: "Update namespace properties".into(),
        },
        PermissionInfo {
            name: "namespace:delete".into(),
            category: "Namespace".into(),
            description: "Delete namespaces".into(),
        },
        // Table
        PermissionInfo {
            name: "table:read".into(),
            category: "Table".into(),
            description: "Read table data and metadata".into(),
        },
        PermissionInfo {
            name: "table:write".into(),
            category: "Table".into(),
            description: "Write data to tables".into(),
        },
        PermissionInfo {
            name: "table:create".into(),
            category: "Table".into(),
            description: "Create new tables".into(),
        },
        PermissionInfo {
            name: "table:drop".into(),
            category: "Table".into(),
            description: "Drop/delete tables".into(),
        },
        PermissionInfo {
            name: "table:alter".into(),
            category: "Table".into(),
            description: "Alter table schema".into(),
        },
        // Branch
        PermissionInfo {
            name: "branch:read".into(),
            category: "Branch".into(),
            description: "Read branch information".into(),
        },
        PermissionInfo {
            name: "branch:create".into(),
            category: "Branch".into(),
            description: "Create new branches".into(),
        },
        PermissionInfo {
            name: "branch:update".into(),
            category: "Branch".into(),
            description: "Update branches (fast-forward)".into(),
        },
        PermissionInfo {
            name: "branch:merge".into(),
            category: "Branch".into(),
            description: "Merge branches".into(),
        },
        PermissionInfo {
            name: "branch:delete".into(),
            category: "Branch".into(),
            description: "Delete branches".into(),
        },
        // Tag
        PermissionInfo {
            name: "tag:read".into(),
            category: "Tag".into(),
            description: "Read tags".into(),
        },
        PermissionInfo {
            name: "tag:create".into(),
            category: "Tag".into(),
            description: "Create tags".into(),
        },
        PermissionInfo {
            name: "tag:delete".into(),
            category: "Tag".into(),
            description: "Delete tags".into(),
        },
        // View
        PermissionInfo {
            name: "view:read".into(),
            category: "View".into(),
            description: "Read views".into(),
        },
        PermissionInfo {
            name: "view:create".into(),
            category: "View".into(),
            description: "Create views".into(),
        },
        PermissionInfo {
            name: "view:drop".into(),
            category: "View".into(),
            description: "Drop views".into(),
        },
        // Admin
        PermissionInfo {
            name: "user:manage".into(),
            category: "Admin".into(),
            description: "Manage users and role assignments".into(),
        },
        PermissionInfo {
            name: "role:manage".into(),
            category: "Admin".into(),
            description: "Manage roles and permissions".into(),
        },
        PermissionInfo {
            name: "audit:read".into(),
            category: "Admin".into(),
            description: "Read audit logs".into(),
        },
        PermissionInfo {
            name: "system:admin".into(),
            category: "Admin".into(),
            description: "Full system administration".into(),
        },
    ];

    Json(permissions)
}

// ============================================================================
// Role Handlers
// ============================================================================

/// GET /api/v1/admin/roles
/// List all roles
pub async fn list_roles(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let Some(rbac) = &state.rbac else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({
                "error": "RBAC not configured",
                "hint": "Configure auth.database_url or use a SQL state_store"
            })),
        )
            .into_response();
    };

    match rbac.list_roles().await {
        Ok(roles) => {
            let responses: Vec<RoleResponse> = roles
                .into_iter()
                .map(|r| RoleResponse {
                    id: r.id,
                    name: r.name,
                    description: r.description,
                    permissions: r.permissions,
                    created_at: r.created_at,
                    updated_at: r.updated_at,
                    is_builtin: false, // TODO: Track this in DB
                })
                .collect();
            Json(responses).into_response()
        }
        Err(e) => {
            tracing::error!("Failed to list roles: {}", e);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "error": "Failed to list roles",
                    "details": e.to_string()
                })),
            )
                .into_response()
        }
    }
}

/// POST /api/v1/admin/roles
/// Create a new custom role
pub async fn create_role(
    State(state): State<Arc<AppState>>,
    Json(request): Json<CreateRoleRequest>,
) -> impl IntoResponse {
    let Some(rbac) = &state.rbac else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({
                "error": "RBAC not configured"
            })),
        )
            .into_response();
    };

    // Parse permissions
    let permissions: Vec<Permission> = request
        .permissions
        .iter()
        .filter_map(|p| Permission::from_str(p))
        .collect();

    match rbac
        .create_role(&request.name, request.description.as_deref(), permissions)
        .await
    {
        Ok(role) => {
            let response = RoleResponse {
                id: role.id,
                name: role.name,
                description: role.description,
                permissions: role.permissions,
                created_at: role.created_at,
                updated_at: role.updated_at,
                is_builtin: false,
            };
            (StatusCode::CREATED, Json(response)).into_response()
        }
        Err(e) => {
            tracing::error!("Failed to create role: {}", e);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "error": "Failed to create role",
                    "details": e.to_string()
                })),
            )
                .into_response()
        }
    }
}

/// GET /api/v1/admin/roles/:role_id
/// Get a specific role
pub async fn get_role(
    State(state): State<Arc<AppState>>,
    Path(role_id): Path<Uuid>,
) -> impl IntoResponse {
    let Some(rbac) = &state.rbac else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({
                "error": "RBAC not configured"
            })),
        )
            .into_response();
    };

    match rbac.get_role(role_id).await {
        Ok(Some(role)) => {
            let response = RoleResponse {
                id: role.id,
                name: role.name,
                description: role.description,
                permissions: role.permissions,
                created_at: role.created_at,
                updated_at: role.updated_at,
                is_builtin: false,
            };
            Json(response).into_response()
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({
                "error": "Role not found",
                "role_id": role_id.to_string()
            })),
        )
            .into_response(),
        Err(e) => {
            tracing::error!("Failed to get role: {}", e);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "error": "Failed to get role",
                    "details": e.to_string()
                })),
            )
                .into_response()
        }
    }
}

/// PUT /api/v1/admin/roles/:role_id
/// Update a role
pub async fn update_role(
    State(state): State<Arc<AppState>>,
    Path(role_id): Path<Uuid>,
    Json(request): Json<UpdateRoleRequest>,
) -> impl IntoResponse {
    let Some(rbac) = &state.rbac else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({
                "error": "RBAC not configured"
            })),
        )
            .into_response();
    };

    if let Some(perms) = request.permissions {
        let permissions: Vec<Permission> = perms
            .iter()
            .filter_map(|p| Permission::from_str(p))
            .collect();

        match rbac.update_role_permissions(role_id, permissions).await {
            Ok(role) => {
                let response = RoleResponse {
                    id: role.id,
                    name: role.name,
                    description: role.description,
                    permissions: role.permissions,
                    created_at: role.created_at,
                    updated_at: role.updated_at,
                    is_builtin: false,
                };
                Json(response).into_response()
            }
            Err(e) => {
                tracing::error!("Failed to update role: {}", e);
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({
                        "error": "Failed to update role",
                        "details": e.to_string()
                    })),
                )
                    .into_response()
            }
        }
    } else {
        // Nothing to update
        match rbac.get_role(role_id).await {
            Ok(Some(role)) => {
                let response = RoleResponse {
                    id: role.id,
                    name: role.name,
                    description: role.description,
                    permissions: role.permissions,
                    created_at: role.created_at,
                    updated_at: role.updated_at,
                    is_builtin: false,
                };
                Json(response).into_response()
            }
            Ok(None) => (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({
                    "error": "Role not found",
                    "role_id": role_id.to_string()
                })),
            )
                .into_response(),
            Err(e) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "error": "Failed to get role",
                    "details": e.to_string()
                })),
            )
                .into_response(),
        }
    }
}

/// DELETE /api/v1/admin/roles/:role_id
/// Delete a role (cannot delete built-in roles)
pub async fn delete_role(
    State(state): State<Arc<AppState>>,
    Path(role_id): Path<Uuid>,
) -> impl IntoResponse {
    let Some(rbac) = &state.rbac else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({
                "error": "RBAC not configured"
            })),
        )
            .into_response();
    };

    match rbac.delete_role(role_id).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => {
            tracing::error!("Failed to delete role: {}", e);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "error": "Failed to delete role",
                    "details": e.to_string()
                })),
            )
                .into_response()
        }
    }
}

// ============================================================================
// User Role Assignment Handlers
// ============================================================================

/// GET /api/v1/admin/users
/// List users with their role assignments
pub async fn list_users(
    State(state): State<Arc<AppState>>,
    Query(_params): Query<ListUsersQuery>,
) -> impl IntoResponse {
    let Some(rbac) = &state.rbac else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({
                "error": "RBAC not configured"
            })),
        )
            .into_response();
    };

    match rbac.list_users_with_roles().await {
        Ok(users) => {
            let responses: Vec<UserWithRoles> = users
                .into_iter()
                .map(|(user_id, assignments)| {
                    UserWithRoles {
                        user_id,
                        roles: assignments
                            .into_iter()
                            .map(|a| UserRoleAssignment {
                                id: a.id,
                                role_name: String::new(), // Will be filled by frontend lookup
                                role_id: a.role_id,
                                scope: a.scope,
                                created_at: a.created_at,
                                created_by: a.created_by,
                                expires_at: a.expires_at,
                            })
                            .collect(),
                    }
                })
                .collect();
            Json(responses).into_response()
        }
        Err(e) => {
            tracing::error!("Failed to list users: {}", e);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "error": "Failed to list users",
                    "details": e.to_string()
                })),
            )
                .into_response()
        }
    }
}

/// GET /api/v1/admin/users/:user_id
/// Get a specific user's role assignments
pub async fn get_user(
    State(state): State<Arc<AppState>>,
    Path(user_id): Path<String>,
) -> impl IntoResponse {
    let Some(rbac) = &state.rbac else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({
                "error": "RBAC not configured"
            })),
        )
            .into_response();
    };

    match rbac.get_user_assignments(&user_id).await {
        Ok(assignments) => {
            let user = UserWithRoles {
                user_id: user_id.clone(),
                roles: assignments
                    .into_iter()
                    .map(|a| UserRoleAssignment {
                        id: a.id,
                        role_name: String::new(), // Will be filled by frontend lookup
                        role_id: a.role_id,
                        scope: a.scope,
                        created_at: a.created_at,
                        created_by: a.created_by,
                        expires_at: a.expires_at,
                    })
                    .collect(),
            };
            Json(user).into_response()
        }
        Err(e) => {
            tracing::error!("Failed to get user: {}", e);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "error": "Failed to get user",
                    "details": e.to_string()
                })),
            )
                .into_response()
        }
    }
}

/// POST /api/v1/admin/users/assign
/// Assign a role to a user
pub async fn assign_role_to_user(
    State(state): State<Arc<AppState>>,
    Json(request): Json<AssignRoleRequest>,
) -> impl IntoResponse {
    let Some(rbac) = &state.rbac else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({
                "error": "RBAC not configured"
            })),
        )
            .into_response();
    };

    // Calculate expiration if specified
    let expires_at = request
        .expires_in_days
        .map(|days| chrono::Utc::now() + chrono::Duration::days(days as i64));

    match rbac
        .assign_role(
            &request.user_id,
            &request.role_name,
            request.scope.as_deref(),
            Some("admin"), // TODO: Get from authenticated user
            expires_at,
        )
        .await
    {
        Ok(assignment) => {
            let response = UserRoleAssignment {
                id: assignment.id,
                role_name: request.role_name,
                role_id: assignment.role_id,
                scope: assignment.scope,
                created_at: assignment.created_at,
                created_by: assignment.created_by,
                expires_at: assignment.expires_at,
            };
            (StatusCode::CREATED, Json(response)).into_response()
        }
        Err(e) => {
            tracing::error!("Failed to assign role: {}", e);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "error": "Failed to assign role",
                    "details": e.to_string()
                })),
            )
                .into_response()
        }
    }
}

/// POST /api/v1/admin/users/revoke
/// Revoke a role from a user
pub async fn revoke_role_from_user(
    State(state): State<Arc<AppState>>,
    Json(request): Json<RevokeRoleRequest>,
) -> impl IntoResponse {
    let Some(rbac) = &state.rbac else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({
                "error": "RBAC not configured"
            })),
        )
            .into_response();
    };

    match rbac
        .revoke_role(
            &request.user_id,
            &request.role_name,
            request.scope.as_deref(),
        )
        .await
    {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => {
            tracing::error!("Failed to revoke role: {}", e);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "error": "Failed to revoke role",
                    "details": e.to_string()
                })),
            )
                .into_response()
        }
    }
}

// ============================================================================
// API Key Handlers
// ============================================================================

/// GET /api/v1/admin/api-keys
/// List all API keys (without secrets)
pub async fn list_api_keys(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let Some(manager) = &state.api_key_manager else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({
                "error": "API key management not configured",
                "hint": "Configure auth.database_url or use a SQL state_store"
            })),
        )
            .into_response();
    };

    // Get RBAC for role name lookups
    let rbac = state.rbac.as_ref();

    match manager.list_all_keys().await {
        Ok(keys) => {
            let mut items: Vec<ApiKeyListItem> = Vec::new();
            for k in keys {
                // Look up role names
                let role_names = if let Some(rbac) = rbac {
                    let mut names = Vec::new();
                    for role_id in &k.role_ids {
                        if let Ok(Some(role)) = rbac.get_role(*role_id).await {
                            names.push(role.name);
                        }
                    }
                    names
                } else {
                    Vec::new()
                };

                items.push(ApiKeyListItem {
                    id: k.id,
                    name: k.name,
                    description: k.description,
                    key_prefix: k.key_prefix,
                    owner_id: k.owner_id,
                    role_ids: k.role_ids,
                    role_names,
                    scope: k.scope,
                    created_at: k.created_at,
                    last_used_at: k.last_used_at,
                    expires_at: k.expires_at,
                    is_revoked: k.revoked_at.is_some(),
                    use_count: k.use_count,
                });
            }
            Json(items).into_response()
        }
        Err(e) => {
            tracing::error!("Failed to list API keys: {}", e);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "error": "Failed to list API keys",
                    "details": e.to_string()
                })),
            )
                .into_response()
        }
    }
}

/// POST /api/v1/admin/api-keys
/// Create a new API key
pub async fn create_api_key(
    State(state): State<Arc<AppState>>,
    Json(request): Json<CreateApiKeyRequest>,
) -> impl IntoResponse {
    let Some(manager) = &state.api_key_manager else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({
                "error": "API key management not configured",
                "hint": "Configure auth.database_url or use a SQL state_store"
            })),
        )
            .into_response();
    };

    let manager_request = ManagerCreateRequest {
        name: request.name.clone(),
        description: request.description.clone(),
        owner_id: "admin".to_string(), // TODO: Get from authenticated user
        service_account: false,
        role_ids: request.role_ids.clone(),
        scope: request.scope.clone(),
        expires_in_days: request.expires_in_days,
        environment: KeyEnvironment::Live,
    };

    match manager.create_key(manager_request).await {
        Ok(result) => {
            let response = CreateApiKeyResponse {
                id: result.id,
                name: request.name,
                key: result.key,
                key_prefix: result.key_prefix,
                expires_at: result.expires_at,
            };
            (StatusCode::CREATED, Json(response)).into_response()
        }
        Err(e) => {
            tracing::error!("Failed to create API key: {}", e);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "error": "Failed to create API key",
                    "details": e.to_string()
                })),
            )
                .into_response()
        }
    }
}

/// GET /api/v1/admin/api-keys/:key_id
/// Get API key details (without secret)
pub async fn get_api_key(
    State(state): State<Arc<AppState>>,
    Path(key_id): Path<Uuid>,
) -> impl IntoResponse {
    let Some(manager) = &state.api_key_manager else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({
                "error": "API key management not configured"
            })),
        )
            .into_response();
    };

    let rbac = state.rbac.as_ref();

    match manager.get_key(key_id).await {
        Ok(Some(key)) => {
            // Look up role names
            let role_names = if let Some(rbac) = rbac {
                let mut names = Vec::new();
                for role_id in &key.role_ids {
                    if let Ok(Some(role)) = rbac.get_role(*role_id).await {
                        names.push(role.name);
                    }
                }
                names
            } else {
                Vec::new()
            };

            let item = ApiKeyListItem {
                id: key.id,
                name: key.name,
                description: key.description,
                key_prefix: key.key_prefix,
                owner_id: key.owner_id,
                role_ids: key.role_ids,
                role_names,
                scope: key.scope,
                created_at: key.created_at,
                last_used_at: key.last_used_at,
                expires_at: key.expires_at,
                is_revoked: key.revoked_at.is_some(),
                use_count: key.use_count,
            };
            Json(item).into_response()
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({
                "error": "API key not found",
                "key_id": key_id.to_string()
            })),
        )
            .into_response(),
        Err(e) => {
            tracing::error!("Failed to get API key: {}", e);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "error": "Failed to get API key",
                    "details": e.to_string()
                })),
            )
                .into_response()
        }
    }
}

/// DELETE /api/v1/admin/api-keys/:key_id
/// Revoke an API key
pub async fn revoke_api_key(
    State(state): State<Arc<AppState>>,
    Path(key_id): Path<Uuid>,
) -> impl IntoResponse {
    let Some(manager) = &state.api_key_manager else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({
                "error": "API key management not configured"
            })),
        )
            .into_response();
    };

    // TODO: Get revoked_by from authenticated user
    match manager.revoke_key(key_id, "admin").await {
        Ok(()) => {
            tracing::info!(key_id = %key_id, "API key revoked");
            StatusCode::NO_CONTENT.into_response()
        }
        Err(e) => {
            tracing::error!("Failed to revoke API key: {}", e);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "error": "Failed to revoke API key",
                    "details": e.to_string()
                })),
            )
                .into_response()
        }
    }
}

/// POST /api/v1/admin/api-keys/:key_id/rotate
/// Rotate an API key (generates new key, optionally keeps old key valid for
/// grace period)
pub async fn rotate_api_key(
    State(state): State<Arc<AppState>>,
    Path(key_id): Path<Uuid>,
    Json(request): Json<RotateApiKeyRequest>,
) -> impl IntoResponse {
    let Some(manager) = &state.api_key_manager else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({
                "error": "API key management not configured"
            })),
        )
            .into_response();
    };

    // If grace_period_hours is None or 0, revoke old key immediately
    let revoke_old = request.grace_period_hours.map_or(true, |h| h == 0);

    match manager.rotate_key(key_id, revoke_old, "admin").await {
        Ok(result) => {
            let response = RotateApiKeyResponse {
                id: result.id,
                key: result.key,
                key_prefix: result.key_prefix,
                old_key_expires_at: if revoke_old {
                    Some(chrono::Utc::now())
                } else {
                    request
                        .grace_period_hours
                        .map(|h| chrono::Utc::now() + chrono::Duration::hours(h as i64))
                },
            };
            Json(response).into_response()
        }
        Err(e) => {
            tracing::error!("Failed to rotate API key: {}", e);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "error": "Failed to rotate API key",
                    "details": e.to_string()
                })),
            )
                .into_response()
        }
    }
}

//! OpenAPI documentation for Penguin REST API
//!
//! This module defines the OpenAPI specification using utoipa.
//! Access the interactive docs at `/swagger-ui/` when the server is running.

use serde::{Deserialize, Serialize};
use utoipa::{OpenApi, ToSchema};
use uuid::Uuid;

// ============================================================================
// OpenAPI Document Definition
// ============================================================================

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Penguin Iceberg Catalog API",
        version = "1.0.0",
        description = "REST API for Penguin - a high-performance Iceberg catalog with Git-like branching capabilities. \
                       Penguin provides enterprise-grade data catalog features including:\n\n\
                       - **Namespace Management**: Organize tables into hierarchical namespaces\n\
                       - **Table Management**: Create, load, and manage Iceberg tables\n\
                       - **Branching**: Git-like branching for safe data experimentation (Write-Audit-Publish)\n\
                       - **Tagging**: Create immutable snapshots for auditing and compliance\n\
                       - **Admin API**: User, role, and API key management\n\n\
                       Compatible with Apache Iceberg REST Catalog specification.",
        license(name = "MIT", url = "https://opensource.org/licenses/MIT"),
        contact(
            name = "Penguin Team",
            url = "https://github.com/penguin-iceberg-catalog/rusty-penguin"
        )
    ),
    servers(
        (url = "/", description = "Current server")
    ),
    tags(
        (name = "health", description = "Health check endpoints"),
        (name = "config", description = "Catalog configuration"),
        (name = "namespaces", description = "Namespace management"),
        (name = "tables", description = "Table management"),
        (name = "branches", description = "Branch operations (WAP)"),
        (name = "tags", description = "Tag management"),
        (name = "refs", description = "Reference management (branches & tags)"),
        (name = "merge", description = "Branch merge operations"),
        (name = "admin", description = "Administration - users, roles, API keys"),
        (name = "sql", description = "SQL query execution"),
        (name = "ai_agent", description = "AI Agent API - catalog exploration and introspection tools")
    ),
    paths(
        // Health
        crate::api::openapi::health_check,
        // Config
        crate::api::openapi::get_config,
        // Namespaces
        crate::api::openapi::list_namespaces,
        crate::api::openapi::create_namespace,
        crate::api::openapi::get_namespace,
        // Tables
        crate::api::openapi::list_tables,
        crate::api::openapi::create_table,
        crate::api::openapi::load_table,
        crate::api::openapi::register_table,
        // Refs (branches & tags)
        crate::api::openapi::list_refs,
        crate::api::openapi::get_ref,
        crate::api::openapi::delete_ref,
        // Branches
        crate::api::openapi::create_branch,
        crate::api::openapi::fast_forward_branch,
        crate::api::openapi::get_branch_lineage,
        crate::api::openapi::cleanup_branches,
        // Tags
        crate::api::openapi::create_tag,
        // Merge
        crate::api::openapi::merge_branch,
        crate::api::openapi::cherry_pick,
        crate::api::openapi::detect_conflicts,
        // Table at ref
        crate::api::openapi::load_table_at_ref,
        // Sync
        crate::api::openapi::sync_tables,
        crate::api::openapi::get_catalog_state,
        // Admin
        crate::api::openapi::get_admin_stats,
        crate::api::openapi::list_permissions,
        crate::api::openapi::list_roles,
        crate::api::openapi::create_role,
        crate::api::openapi::get_role,
        crate::api::openapi::update_role,
        crate::api::openapi::delete_role,
        crate::api::openapi::list_users,
        crate::api::openapi::get_user,
        crate::api::openapi::assign_role_to_user,
        crate::api::openapi::revoke_role_from_user,
        crate::api::openapi::list_api_keys,
        crate::api::openapi::create_api_key,
        crate::api::openapi::get_api_key,
        crate::api::openapi::revoke_api_key,
        crate::api::openapi::rotate_api_key,
        // SQL
        crate::api::openapi::execute_sql,
        // AI Agent
        crate::api::openapi::ai_list_tools,
        crate::api::openapi::ai_get_catalog_overview,
        crate::api::openapi::ai_list_tables,
        crate::api::openapi::ai_search_catalog,
        crate::api::openapi::ai_get_table_schema,
        crate::api::openapi::ai_describe_table,
        crate::api::openapi::ai_generate_sql_examples,
    ),
    components(
        schemas(
            // Health
            HealthResponse,
            // Config
            ConfigResponse,
            // Namespace
            NamespaceList,
            NamespaceResponse,
            CreateNamespaceRequest,
            // Table
            TableIdentifier,
            TableList,
            CreateTableRequest,
            RegisterTableRequest,
            SchemaField,
            Schema,
            PartitionField,
            PartitionSpec,
            // Refs
            RefList,
            RefInfo,
            BranchInfo,
            TagInfo,
            CreateBranchRequest,
            CreateTagRequest,
            FastForwardRequest,
            // Merge
            MergeBranchRequest,
            MergeStrategy,
            CherryPickRequest,
            ConflictInfo,
            // Lineage
            LineageResponse,
            LineageNode,
            // Admin
            AdminStats,
            PermissionInfo,
            RoleResponse,
            CreateRoleRequest,
            UpdateRoleRequest,
            UserWithRoles,
            UserRoleAssignment,
            AssignRoleRequest,
            RevokeRoleRequest,
            ApiKeyListItem,
            CreateApiKeyRequest,
            CreateApiKeyResponse,
            RotateApiKeyRequest,
            RotateApiKeyResponse,
            // SQL
            SqlRequest,
            SqlResponse,
            // AI Agent
            AiToolDescription,
            AiToolParameter,
            AiCatalogOverview,
            AiNamespaceSummary,
            AiTableInfo,
            AiSchemaInfo,
            AiFieldInfo,
            AiSearchResults,
            // Common
            ErrorResponse,
        )
    ),
    modifiers(&SecurityAddon)
)]
pub struct ApiDoc;

/// Security scheme modifier
struct SecurityAddon;

impl utoipa::Modify for SecurityAddon {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        if let Some(components) = openapi.components.as_mut() {
            components.add_security_scheme(
                "api_key",
                utoipa::openapi::security::SecurityScheme::ApiKey(
                    utoipa::openapi::security::ApiKey::Header(
                        utoipa::openapi::security::ApiKeyValue::new("Authorization"),
                    ),
                ),
            );
            components.add_security_scheme(
                "bearer_auth",
                utoipa::openapi::security::SecurityScheme::Http(
                    utoipa::openapi::security::HttpBuilder::new()
                        .scheme(utoipa::openapi::security::HttpAuthScheme::Bearer)
                        .bearer_format("JWT")
                        .build(),
                ),
            );
        }
    }
}

// ============================================================================
// Schema Definitions
// ============================================================================

/// Health check response
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct HealthResponse {
    /// Service health status
    #[schema(example = "healthy")]
    pub status: String,
    /// Service name
    #[schema(example = "penguin")]
    pub service: String,
    /// Service version
    #[schema(example = "0.1.0")]
    pub version: String,
}

/// Catalog configuration response
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct ConfigResponse {
    /// Default configuration values
    pub defaults: std::collections::HashMap<String, String>,
    /// Configuration overrides
    pub overrides: std::collections::HashMap<String, String>,
}

/// List of namespaces
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct NamespaceList {
    /// Array of namespace paths
    #[schema(example = json!([["analytics"], ["analytics", "sales"]]))]
    pub namespaces: Vec<Vec<String>>,
}

/// Namespace details
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct NamespaceResponse {
    /// Namespace path
    #[schema(example = json!(["analytics", "sales"]))]
    pub namespace: Vec<String>,
    /// Namespace properties
    pub properties: std::collections::HashMap<String, String>,
}

/// Create namespace request
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct CreateNamespaceRequest {
    /// Namespace path to create
    #[schema(example = json!(["analytics", "sales"]))]
    pub namespace: Vec<String>,
    /// Optional namespace properties
    #[serde(default)]
    pub properties: Option<std::collections::HashMap<String, String>>,
}

/// Table identifier
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct TableIdentifier {
    /// Namespace path
    #[schema(example = json!(["analytics"]))]
    pub namespace: Vec<String>,
    /// Table name
    #[schema(example = "orders")]
    pub name: String,
}

/// List of tables
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct TableList {
    /// Array of table identifiers
    pub identifiers: Vec<TableIdentifier>,
}

/// Schema field definition
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SchemaField {
    /// Field ID
    pub id: i32,
    /// Field name
    #[schema(example = "order_id")]
    pub name: String,
    /// Field type (e.g., "long", "string", "timestamp")
    #[schema(example = "long")]
    pub r#type: String,
    /// Whether the field is required
    pub required: bool,
}

/// Table schema
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Schema {
    /// Schema type (always "struct")
    #[schema(example = "struct")]
    pub r#type: String,
    /// Schema fields
    pub fields: Vec<SchemaField>,
}

/// Partition field
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct PartitionField {
    /// Source field ID
    pub source_id: i32,
    /// Partition field ID
    pub field_id: i32,
    /// Partition field name
    pub name: String,
    /// Transform type (identity, year, month, day, hour, bucket, truncate)
    pub transform: String,
}

/// Partition specification
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct PartitionSpec {
    /// Spec ID
    pub spec_id: i32,
    /// Partition fields
    pub fields: Vec<PartitionField>,
}

/// Create table request
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct CreateTableRequest {
    /// Table name
    #[schema(example = "orders")]
    pub name: String,
    /// Table schema
    pub schema: Schema,
    /// Optional partition spec
    pub partition_spec: Option<PartitionSpec>,
    /// Optional table properties
    pub properties: Option<std::collections::HashMap<String, String>>,
}

/// Register existing table request
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct RegisterTableRequest {
    /// Table name
    #[schema(example = "orders")]
    pub name: String,
    /// S3/GCS/Azure location of metadata.json
    #[schema(example = "s3://my-bucket/warehouse/orders/metadata/v1.metadata.json")]
    #[serde(rename = "metadata-location")]
    pub metadata_location: String,
}

/// List of refs (branches and tags)
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct RefList {
    /// Array of refs
    pub refs: Vec<RefInfo>,
}

/// Reference info (branch or tag)
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type")]
pub enum RefInfo {
    /// Branch reference
    #[serde(rename = "branch")]
    Branch(BranchInfo),
    /// Tag reference
    #[serde(rename = "tag")]
    Tag(TagInfo),
}

/// Branch information
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct BranchInfo {
    /// Branch name
    #[schema(example = "feature/add-orders")]
    pub name: String,
    /// Current snapshot ID (null if empty)
    pub snapshot_id: Option<i64>,
    /// Branch creation timestamp
    pub created_at: Option<chrono::DateTime<chrono::Utc>>,
    /// Parent branch name
    pub parent_ref: Option<String>,
}

/// Tag information
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct TagInfo {
    /// Tag name
    #[schema(example = "release-2024-01")]
    pub name: String,
    /// Tagged snapshot ID
    pub snapshot_id: i64,
    /// Tag creation timestamp
    pub created_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// Create branch request
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct CreateBranchRequest {
    /// Snapshot ID to branch from
    #[serde(rename = "snapshot-id")]
    pub snapshot_id: Option<i64>,
    /// Branch to create from (defaults to "main")
    #[serde(rename = "from-branch")]
    #[schema(example = "main")]
    pub from_branch: Option<String>,
    /// Minimum snapshots to keep
    #[serde(rename = "min-snapshots-to-keep")]
    pub min_snapshots_to_keep: Option<i32>,
    /// Maximum snapshot age in milliseconds
    #[serde(rename = "max-snapshot-age-ms")]
    pub max_snapshot_age_ms: Option<i64>,
}

/// Create tag request
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct CreateTagRequest {
    /// Snapshot ID to tag
    #[serde(rename = "snapshot-id")]
    pub snapshot_id: Option<i64>,
    /// Reference to tag from
    #[serde(rename = "from-ref")]
    #[schema(example = "main")]
    pub from_ref: Option<String>,
}

/// Fast-forward branch request
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct FastForwardRequest {
    /// Target branch to fast-forward to
    #[serde(rename = "to-branch")]
    #[schema(example = "feature/add-orders")]
    pub to_branch: Option<String>,
    /// Target snapshot ID
    #[serde(rename = "to-snapshot-id")]
    pub to_snapshot_id: Option<i64>,
}

/// Merge branch request
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct MergeBranchRequest {
    /// Source branch to merge from
    #[serde(rename = "source-branch")]
    #[schema(example = "feature/add-orders")]
    pub source_branch: String,
    /// Target branch to merge into
    #[serde(rename = "target-branch")]
    #[schema(example = "main")]
    pub target_branch: String,
    /// Merge strategy
    #[schema(example = "fast-forward")]
    pub strategy: Option<MergeStrategy>,
}

/// Merge strategy
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
pub enum MergeStrategy {
    /// Fast-forward merge (fails if diverged)
    FastForward,
    /// Create merge commit
    Merge,
    /// Squash all commits into one
    Squash,
}

/// Cherry-pick request
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct CherryPickRequest {
    /// Source snapshot ID to cherry-pick
    #[serde(rename = "from-snapshot-id")]
    pub from_snapshot_id: i64,
    /// Target branch
    #[serde(rename = "to-branch")]
    #[schema(example = "main")]
    pub to_branch: String,
}

/// Conflict detection info
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct ConflictInfo {
    /// Whether there are conflicts
    pub has_conflicts: bool,
    /// Description of conflicts
    pub conflicts: Vec<String>,
    /// Common ancestor snapshot ID
    pub common_ancestor: Option<i64>,
}

/// Branch lineage response
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct LineageResponse {
    /// Branch name
    pub branch: String,
    /// Lineage nodes (snapshots)
    pub lineage: Vec<LineageNode>,
}

/// Lineage node (snapshot in history)
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct LineageNode {
    /// Snapshot ID
    pub snapshot_id: i64,
    /// Parent snapshot ID
    pub parent_id: Option<i64>,
    /// Snapshot timestamp
    pub timestamp: chrono::DateTime<chrono::Utc>,
    /// Operation that created this snapshot
    pub operation: String,
    /// Summary of changes
    pub summary: std::collections::HashMap<String, String>,
}

// ============================================================================
// Admin Schemas
// ============================================================================

/// Admin dashboard statistics
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct AdminStats {
    /// Total number of users
    pub total_users: u64,
    /// Total number of roles
    pub total_roles: u64,
    /// Total number of API keys
    pub total_api_keys: u64,
    /// Number of active (non-revoked) API keys
    pub active_api_keys: u64,
}

/// Permission information
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct PermissionInfo {
    /// Permission name (e.g., "branch:create")
    #[schema(example = "branch:create")]
    pub name: String,
    /// Permission category
    #[schema(example = "Branch")]
    pub category: String,
    /// Human-readable description
    pub description: String,
}

/// Role definition
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct RoleResponse {
    /// Role ID
    pub id: Uuid,
    /// Role name
    #[schema(example = "data_engineer")]
    pub name: String,
    /// Role description
    pub description: Option<String>,
    /// List of permissions
    pub permissions: Vec<String>,
    /// Creation timestamp
    pub created_at: chrono::DateTime<chrono::Utc>,
    /// Last update timestamp
    pub updated_at: chrono::DateTime<chrono::Utc>,
    /// Whether this is a built-in role
    pub is_builtin: bool,
}

/// Create role request
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct CreateRoleRequest {
    /// Role name
    #[schema(example = "custom_role")]
    pub name: String,
    /// Role description
    pub description: Option<String>,
    /// List of permissions to grant
    pub permissions: Vec<String>,
}

/// Update role request
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct UpdateRoleRequest {
    /// Updated description
    pub description: Option<String>,
    /// Updated permissions
    pub permissions: Option<Vec<String>>,
}

/// User with role assignments
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct UserWithRoles {
    /// User ID (from OIDC sub claim or API key owner)
    #[schema(example = "user@example.com")]
    pub user_id: String,
    /// User's role assignments
    pub roles: Vec<UserRoleAssignment>,
}

/// User role assignment
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct UserRoleAssignment {
    /// Assignment ID
    pub id: Uuid,
    /// Role name
    #[schema(example = "data_engineer")]
    pub role_name: String,
    /// Role ID
    pub role_id: Uuid,
    /// Optional scope restriction
    #[schema(example = "namespace:analytics/*")]
    pub scope: Option<String>,
    /// Assignment timestamp
    pub created_at: chrono::DateTime<chrono::Utc>,
    /// Who created the assignment
    pub created_by: Option<String>,
    /// Expiration timestamp
    pub expires_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// Assign role request
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct AssignRoleRequest {
    /// User ID to assign role to
    #[schema(example = "user@example.com")]
    pub user_id: String,
    /// Role name to assign
    #[schema(example = "data_engineer")]
    pub role_name: String,
    /// Optional scope restriction
    pub scope: Option<String>,
    /// Days until assignment expires
    pub expires_in_days: Option<u32>,
}

/// Revoke role request
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct RevokeRoleRequest {
    /// User ID to revoke role from
    pub user_id: String,
    /// Role name to revoke
    pub role_name: String,
    /// Scope to revoke (if scoped assignment)
    pub scope: Option<String>,
}

/// API key list item (without secret)
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct ApiKeyListItem {
    /// Key ID
    pub id: Uuid,
    /// Human-readable name
    #[schema(example = "CI Pipeline Key")]
    pub name: String,
    /// Description
    pub description: Option<String>,
    /// Key prefix for identification
    #[schema(example = "pk_live_abc1")]
    pub key_prefix: String,
    /// Owner user ID
    pub owner_id: String,
    /// Associated role name
    pub role_name: Option<String>,
    /// Scope restriction
    pub scope: Option<String>,
    /// Creation timestamp
    pub created_at: chrono::DateTime<chrono::Utc>,
    /// Last usage timestamp
    pub last_used_at: Option<chrono::DateTime<chrono::Utc>>,
    /// Expiration timestamp
    pub expires_at: Option<chrono::DateTime<chrono::Utc>>,
    /// Whether the key is revoked
    pub is_revoked: bool,
    /// Number of times the key has been used
    pub use_count: i64,
}

/// Create API key request
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct CreateApiKeyRequest {
    /// Human-readable name
    #[schema(example = "CI Pipeline Key")]
    pub name: String,
    /// Description
    pub description: Option<String>,
    /// Role to associate with the key
    pub role_name: Option<String>,
    /// Scope restriction
    pub scope: Option<String>,
    /// Days until expiry
    pub expires_in_days: Option<u32>,
}

/// Create API key response (includes secret)
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct CreateApiKeyResponse {
    /// Key ID
    pub id: Uuid,
    /// Human-readable name
    pub name: String,
    /// The raw API key - ONLY SHOWN ONCE
    #[schema(example = "pk_live_abc123xyz789...")]
    pub key: String,
    /// Key prefix for identification
    pub key_prefix: String,
    /// Expiration timestamp
    pub expires_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// Rotate API key request
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct RotateApiKeyRequest {
    /// Hours to keep old key valid
    pub grace_period_hours: Option<u32>,
}

/// Rotate API key response
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct RotateApiKeyResponse {
    /// Key ID
    pub id: Uuid,
    /// The new raw API key
    pub key: String,
    /// New key prefix
    pub key_prefix: String,
    /// When the old key stops working
    pub old_key_expires_at: Option<chrono::DateTime<chrono::Utc>>,
}

// ============================================================================
// SQL Schemas
// ============================================================================

/// SQL execution request
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SqlRequest {
    /// SQL query to execute
    #[schema(example = "SELECT * FROM analytics.orders LIMIT 10")]
    pub sql: String,
    /// Optional catalog name
    pub catalog: Option<String>,
}

/// SQL execution response
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SqlResponse {
    /// Column names
    pub columns: Vec<String>,
    /// Result rows
    pub rows: Vec<Vec<serde_json::Value>>,
    /// Number of rows returned
    pub row_count: usize,
    /// Execution time in milliseconds
    pub execution_time_ms: u64,
}

// ============================================================================
// AI Agent Schemas
// ============================================================================

/// AI tool description for catalog operations
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct AiToolDescription {
    /// Tool name (used as function identifier)
    #[schema(example = "catalog_overview")]
    pub name: String,
    /// Natural language description of what the tool does
    #[schema(example = "Get a high-level overview of the entire catalog")]
    pub description: String,
    /// Parameters accepted by the tool
    pub parameters: Vec<AiToolParameter>,
    /// Description of return value
    pub returns: String,
    /// Example usage
    pub example: serde_json::Value,
}

/// AI tool parameter definition
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct AiToolParameter {
    /// Parameter name
    #[schema(example = "namespace")]
    pub name: String,
    /// Parameter type
    #[schema(example = "string")]
    pub r#type: String,
    /// Description of the parameter
    #[schema(example = "Filter tables by namespace (optional, supports glob patterns)")]
    pub description: String,
    /// Whether the parameter is required
    pub required: bool,
    /// Default value if not provided
    pub default: Option<serde_json::Value>,
}

/// Catalog overview for AI agents
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct AiCatalogOverview {
    /// Name of the catalog
    #[schema(example = "iceberg")]
    pub catalog_name: String,
    /// Total number of namespaces
    #[schema(example = 5)]
    pub total_namespaces: usize,
    /// Total number of tables across all namespaces
    #[schema(example = 25)]
    pub total_tables: usize,
    /// Summary of each namespace
    pub namespaces: Vec<AiNamespaceSummary>,
}

/// Namespace summary for AI agents
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct AiNamespaceSummary {
    /// Namespace name (dot-separated)
    #[schema(example = "analytics.sales")]
    pub name: String,
    /// Number of tables in namespace
    #[schema(example = 5)]
    pub table_count: usize,
    /// List of table names
    pub tables: Vec<String>,
}

/// Table information for AI agents
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct AiTableInfo {
    /// Namespace containing the table
    #[schema(example = "analytics")]
    pub namespace: String,
    /// Table name
    #[schema(example = "orders")]
    pub name: String,
    /// Full qualified table name
    #[schema(example = "analytics.orders")]
    pub full_name: String,
    /// Schema information (if requested)
    pub schema: Option<AiSchemaInfo>,
    /// Partition specification
    pub partition_spec: Option<serde_json::Value>,
    /// Table properties
    pub properties: serde_json::Value,
    /// Storage location
    pub location: Option<String>,
    /// Current snapshot ID
    pub current_snapshot_id: Option<i64>,
    /// Available branches
    pub branches: Vec<String>,
    /// Available tags
    pub tags: Vec<String>,
}

/// Schema information for AI agents
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct AiSchemaInfo {
    /// Schema ID
    #[schema(example = 0)]
    pub schema_id: i32,
    /// Field definitions
    pub fields: Vec<AiFieldInfo>,
    /// Natural language summary of the schema
    #[schema(example = "Table with 5 columns: id (long), name (string), created_at (timestamp)")]
    pub summary: String,
}

/// Field information for AI agents
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct AiFieldInfo {
    /// Field ID
    #[schema(example = 1)]
    pub id: i32,
    /// Field name
    #[schema(example = "customer_id")]
    pub name: String,
    /// Field type (e.g., "string", "long", "timestamp")
    #[schema(example = "long")]
    pub r#type: String,
    /// Whether the field is required
    #[schema(example = true)]
    pub required: bool,
    /// Optional field description/documentation
    pub description: Option<String>,
}

/// Search results for AI agents
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct AiSearchResults {
    /// Original search query
    #[schema(example = "customer")]
    pub query: String,
    /// Matching namespaces and tables
    pub results: AiSearchResultsInner,
    /// Total number of matches
    pub total_matches: usize,
}

/// Inner search results structure
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct AiSearchResultsInner {
    /// Matching namespaces
    pub namespaces: Vec<serde_json::Value>,
    /// Matching tables
    pub tables: Vec<serde_json::Value>,
}

// ============================================================================
// Common Schemas
// ============================================================================

/// Error response
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct ErrorResponse {
    /// Error message
    #[schema(example = "Resource not found")]
    pub error: String,
    /// Error code
    pub code: Option<String>,
    /// Additional details
    pub details: Option<std::collections::HashMap<String, String>>,
}

// ============================================================================
// Path Definitions (for utoipa)
// ============================================================================

/// Health check
#[utoipa::path(
    get,
    path = "/health",
    tag = "health",
    responses(
        (status = 200, description = "Service is healthy", body = HealthResponse)
    )
)]
pub async fn health_check() {}

/// Get catalog configuration
#[utoipa::path(
    get,
    path = "/api/v1/config",
    tag = "config",
    responses(
        (status = 200, description = "Catalog configuration", body = ConfigResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn get_config() {}

/// List all namespaces
#[utoipa::path(
    get,
    path = "/api/v1/namespaces",
    tag = "namespaces",
    responses(
        (status = 200, description = "List of namespaces", body = NamespaceList),
        (status = 401, description = "Unauthorized", body = ErrorResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn list_namespaces() {}

/// Create a namespace
#[utoipa::path(
    post,
    path = "/api/v1/namespaces",
    tag = "namespaces",
    request_body = CreateNamespaceRequest,
    responses(
        (status = 201, description = "Namespace created", body = NamespaceResponse),
        (status = 400, description = "Invalid request", body = ErrorResponse),
        (status = 409, description = "Namespace already exists", body = ErrorResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn create_namespace() {}

/// Get namespace details
#[utoipa::path(
    get,
    path = "/api/v1/namespaces/{namespace}",
    tag = "namespaces",
    params(
        ("namespace" = String, Path, description = "Namespace path (use %1F as separator for multi-level)")
    ),
    responses(
        (status = 200, description = "Namespace details", body = NamespaceResponse),
        (status = 404, description = "Namespace not found", body = ErrorResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn get_namespace() {}

/// List tables in a namespace
#[utoipa::path(
    get,
    path = "/api/v1/namespaces/{namespace}/tables",
    tag = "tables",
    params(
        ("namespace" = String, Path, description = "Namespace path")
    ),
    responses(
        (status = 200, description = "List of tables", body = TableList),
        (status = 404, description = "Namespace not found", body = ErrorResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn list_tables() {}

/// Create a table
#[utoipa::path(
    post,
    path = "/api/v1/namespaces/{namespace}/tables",
    tag = "tables",
    params(
        ("namespace" = String, Path, description = "Namespace path")
    ),
    request_body = CreateTableRequest,
    responses(
        (status = 201, description = "Table created"),
        (status = 400, description = "Invalid request", body = ErrorResponse),
        (status = 409, description = "Table already exists", body = ErrorResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn create_table() {}

/// Load table metadata
#[utoipa::path(
    get,
    path = "/api/v1/namespaces/{namespace}/tables/{table}",
    tag = "tables",
    params(
        ("namespace" = String, Path, description = "Namespace path"),
        ("table" = String, Path, description = "Table name")
    ),
    responses(
        (status = 200, description = "Table metadata"),
        (status = 404, description = "Table not found", body = ErrorResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn load_table() {}

/// Register an existing Iceberg table
#[utoipa::path(
    post,
    path = "/api/v1/namespaces/{namespace}/register",
    tag = "tables",
    params(
        ("namespace" = String, Path, description = "Namespace path")
    ),
    request_body = RegisterTableRequest,
    responses(
        (status = 201, description = "Table registered"),
        (status = 400, description = "Invalid metadata location", body = ErrorResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn register_table() {}

/// List all refs (branches and tags)
#[utoipa::path(
    get,
    path = "/api/v1/namespaces/{namespace}/tables/{table}/refs",
    tag = "refs",
    params(
        ("namespace" = String, Path, description = "Namespace path"),
        ("table" = String, Path, description = "Table name")
    ),
    responses(
        (status = 200, description = "List of refs", body = RefList),
        (status = 404, description = "Table not found", body = ErrorResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn list_refs() {}

/// Get a specific ref
#[utoipa::path(
    get,
    path = "/api/v1/namespaces/{namespace}/tables/{table}/refs/{ref}",
    tag = "refs",
    params(
        ("namespace" = String, Path, description = "Namespace path"),
        ("table" = String, Path, description = "Table name"),
        ("ref" = String, Path, description = "Ref name (branch or tag)")
    ),
    responses(
        (status = 200, description = "Ref details", body = RefInfo),
        (status = 404, description = "Ref not found", body = ErrorResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn get_ref() {}

/// Delete a ref
#[utoipa::path(
    delete,
    path = "/api/v1/namespaces/{namespace}/tables/{table}/refs/{ref}",
    tag = "refs",
    params(
        ("namespace" = String, Path, description = "Namespace path"),
        ("table" = String, Path, description = "Table name"),
        ("ref" = String, Path, description = "Ref name (branch or tag)")
    ),
    responses(
        (status = 204, description = "Ref deleted"),
        (status = 404, description = "Ref not found", body = ErrorResponse),
        (status = 400, description = "Cannot delete main branch", body = ErrorResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn delete_ref() {}

/// Create a branch
#[utoipa::path(
    post,
    path = "/api/v1/namespaces/{namespace}/tables/{table}/branches/{branch}",
    tag = "branches",
    params(
        ("namespace" = String, Path, description = "Namespace path"),
        ("table" = String, Path, description = "Table name"),
        ("branch" = String, Path, description = "Branch name to create")
    ),
    request_body = CreateBranchRequest,
    responses(
        (status = 201, description = "Branch created", body = BranchInfo),
        (status = 409, description = "Branch already exists", body = ErrorResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn create_branch() {}

/// Fast-forward a branch
#[utoipa::path(
    post,
    path = "/api/v1/namespaces/{namespace}/tables/{table}/branches/{branch}/fast-forward",
    tag = "branches",
    params(
        ("namespace" = String, Path, description = "Namespace path"),
        ("table" = String, Path, description = "Table name"),
        ("branch" = String, Path, description = "Branch name to fast-forward")
    ),
    request_body = FastForwardRequest,
    responses(
        (status = 200, description = "Branch fast-forwarded"),
        (status = 400, description = "Cannot fast-forward (diverged)", body = ErrorResponse),
        (status = 404, description = "Branch not found", body = ErrorResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn fast_forward_branch() {}

/// Get branch lineage (commit history)
#[utoipa::path(
    get,
    path = "/api/v1/namespaces/{namespace}/tables/{table}/branches/{branch}/lineage",
    tag = "branches",
    params(
        ("namespace" = String, Path, description = "Namespace path"),
        ("table" = String, Path, description = "Table name"),
        ("branch" = String, Path, description = "Branch name")
    ),
    responses(
        (status = 200, description = "Branch lineage", body = LineageResponse),
        (status = 404, description = "Branch not found", body = ErrorResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn get_branch_lineage() {}

/// Cleanup stale branches
#[utoipa::path(
    post,
    path = "/api/v1/namespaces/{namespace}/tables/{table}/branches/cleanup",
    tag = "branches",
    params(
        ("namespace" = String, Path, description = "Namespace path"),
        ("table" = String, Path, description = "Table name")
    ),
    responses(
        (status = 200, description = "Cleanup result"),
        (status = 404, description = "Table not found", body = ErrorResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn cleanup_branches() {}

/// Create a tag
#[utoipa::path(
    post,
    path = "/api/v1/namespaces/{namespace}/tables/{table}/tags/{tag}",
    tag = "tags",
    params(
        ("namespace" = String, Path, description = "Namespace path"),
        ("table" = String, Path, description = "Table name"),
        ("tag" = String, Path, description = "Tag name to create")
    ),
    request_body = CreateTagRequest,
    responses(
        (status = 201, description = "Tag created", body = TagInfo),
        (status = 409, description = "Tag already exists", body = ErrorResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn create_tag() {}

/// Merge branches
#[utoipa::path(
    post,
    path = "/api/v1/namespaces/{namespace}/tables/{table}/merge",
    tag = "merge",
    params(
        ("namespace" = String, Path, description = "Namespace path"),
        ("table" = String, Path, description = "Table name")
    ),
    request_body = MergeBranchRequest,
    responses(
        (status = 200, description = "Merge successful"),
        (status = 409, description = "Merge conflict", body = ConflictInfo)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn merge_branch() {}

/// Cherry-pick a snapshot
#[utoipa::path(
    post,
    path = "/api/v1/namespaces/{namespace}/tables/{table}/cherry-pick",
    tag = "merge",
    params(
        ("namespace" = String, Path, description = "Namespace path"),
        ("table" = String, Path, description = "Table name")
    ),
    request_body = CherryPickRequest,
    responses(
        (status = 200, description = "Cherry-pick successful"),
        (status = 404, description = "Snapshot not found", body = ErrorResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn cherry_pick() {}

/// Detect merge conflicts
#[utoipa::path(
    get,
    path = "/api/v1/namespaces/{namespace}/tables/{table}/conflicts/{branch_a}/{branch_b}",
    tag = "merge",
    params(
        ("namespace" = String, Path, description = "Namespace path"),
        ("table" = String, Path, description = "Table name"),
        ("branch_a" = String, Path, description = "First branch"),
        ("branch_b" = String, Path, description = "Second branch")
    ),
    responses(
        (status = 200, description = "Conflict analysis", body = ConflictInfo),
        (status = 404, description = "Branch not found", body = ErrorResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn detect_conflicts() {}

/// Load table at a specific ref
#[utoipa::path(
    get,
    path = "/api/v1/namespaces/{namespace}/tables/{table}/refs/{ref}/metadata",
    tag = "refs",
    params(
        ("namespace" = String, Path, description = "Namespace path"),
        ("table" = String, Path, description = "Table name"),
        ("ref" = String, Path, description = "Ref name (branch or tag)")
    ),
    responses(
        (status = 200, description = "Table metadata at ref"),
        (status = 404, description = "Ref not found", body = ErrorResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn load_table_at_ref() {}

/// Sync tables from storage
#[utoipa::path(
    post,
    path = "/api/v1/sync",
    tag = "config",
    responses(
        (status = 200, description = "Sync completed"),
        (status = 500, description = "Sync failed", body = ErrorResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn sync_tables() {}

/// Get catalog state
#[utoipa::path(
    get,
    path = "/api/v1/state",
    tag = "config",
    responses(
        (status = 200, description = "Catalog state")
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn get_catalog_state() {}

// ============================================================================
// Admin Path Definitions
// ============================================================================

/// Get admin statistics
#[utoipa::path(
    get,
    path = "/api/v1/admin/stats",
    tag = "admin",
    responses(
        (status = 200, description = "Admin statistics", body = AdminStats)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn get_admin_stats() {}

/// List all permissions
#[utoipa::path(
    get,
    path = "/api/v1/admin/permissions",
    tag = "admin",
    responses(
        (status = 200, description = "List of permissions", body = Vec<PermissionInfo>)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn list_permissions() {}

/// List all roles
#[utoipa::path(
    get,
    path = "/api/v1/admin/roles",
    tag = "admin",
    responses(
        (status = 200, description = "List of roles", body = Vec<RoleResponse>)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn list_roles() {}

/// Create a role
#[utoipa::path(
    post,
    path = "/api/v1/admin/roles",
    tag = "admin",
    request_body = CreateRoleRequest,
    responses(
        (status = 201, description = "Role created", body = RoleResponse),
        (status = 409, description = "Role already exists", body = ErrorResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn create_role() {}

/// Get a role
#[utoipa::path(
    get,
    path = "/api/v1/admin/roles/{role_id}",
    tag = "admin",
    params(
        ("role_id" = Uuid, Path, description = "Role ID")
    ),
    responses(
        (status = 200, description = "Role details", body = RoleResponse),
        (status = 404, description = "Role not found", body = ErrorResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn get_role() {}

/// Update a role
#[utoipa::path(
    put,
    path = "/api/v1/admin/roles/{role_id}",
    tag = "admin",
    params(
        ("role_id" = Uuid, Path, description = "Role ID")
    ),
    request_body = UpdateRoleRequest,
    responses(
        (status = 200, description = "Role updated", body = RoleResponse),
        (status = 404, description = "Role not found", body = ErrorResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn update_role() {}

/// Delete a role
#[utoipa::path(
    delete,
    path = "/api/v1/admin/roles/{role_id}",
    tag = "admin",
    params(
        ("role_id" = Uuid, Path, description = "Role ID")
    ),
    responses(
        (status = 204, description = "Role deleted"),
        (status = 400, description = "Cannot delete built-in role", body = ErrorResponse),
        (status = 404, description = "Role not found", body = ErrorResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn delete_role() {}

/// List users with roles
#[utoipa::path(
    get,
    path = "/api/v1/admin/users",
    tag = "admin",
    params(
        ("role" = Option<String>, Query, description = "Filter by role name"),
        ("page" = Option<u32>, Query, description = "Page number"),
        ("page_size" = Option<u32>, Query, description = "Page size (max 100)")
    ),
    responses(
        (status = 200, description = "List of users", body = Vec<UserWithRoles>)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn list_users() {}

/// Get user details
#[utoipa::path(
    get,
    path = "/api/v1/admin/users/{user_id}",
    tag = "admin",
    params(
        ("user_id" = String, Path, description = "User ID")
    ),
    responses(
        (status = 200, description = "User details", body = UserWithRoles),
        (status = 404, description = "User not found", body = ErrorResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn get_user() {}

/// Assign role to user
#[utoipa::path(
    post,
    path = "/api/v1/admin/users/assign",
    tag = "admin",
    request_body = AssignRoleRequest,
    responses(
        (status = 201, description = "Role assigned", body = UserRoleAssignment),
        (status = 404, description = "Role not found", body = ErrorResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn assign_role_to_user() {}

/// Revoke role from user
#[utoipa::path(
    post,
    path = "/api/v1/admin/users/revoke",
    tag = "admin",
    request_body = RevokeRoleRequest,
    responses(
        (status = 204, description = "Role revoked"),
        (status = 404, description = "Assignment not found", body = ErrorResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn revoke_role_from_user() {}

/// List API keys
#[utoipa::path(
    get,
    path = "/api/v1/admin/api-keys",
    tag = "admin",
    responses(
        (status = 200, description = "List of API keys", body = Vec<ApiKeyListItem>)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn list_api_keys() {}

/// Create API key
#[utoipa::path(
    post,
    path = "/api/v1/admin/api-keys",
    tag = "admin",
    request_body = CreateApiKeyRequest,
    responses(
        (status = 201, description = "API key created (secret shown once)", body = CreateApiKeyResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn create_api_key() {}

/// Get API key details
#[utoipa::path(
    get,
    path = "/api/v1/admin/api-keys/{key_id}",
    tag = "admin",
    params(
        ("key_id" = Uuid, Path, description = "API key ID")
    ),
    responses(
        (status = 200, description = "API key details", body = ApiKeyListItem),
        (status = 404, description = "Key not found", body = ErrorResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn get_api_key() {}

/// Revoke API key
#[utoipa::path(
    delete,
    path = "/api/v1/admin/api-keys/{key_id}",
    tag = "admin",
    params(
        ("key_id" = Uuid, Path, description = "API key ID")
    ),
    responses(
        (status = 204, description = "API key revoked"),
        (status = 404, description = "Key not found", body = ErrorResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn revoke_api_key() {}

/// Rotate API key
#[utoipa::path(
    post,
    path = "/api/v1/admin/api-keys/{key_id}/rotate",
    tag = "admin",
    params(
        ("key_id" = Uuid, Path, description = "API key ID")
    ),
    request_body = RotateApiKeyRequest,
    responses(
        (status = 200, description = "Key rotated (new secret shown once)", body = RotateApiKeyResponse),
        (status = 404, description = "Key not found", body = ErrorResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn rotate_api_key() {}

/// Execute SQL query
#[utoipa::path(
    post,
    path = "/api/v1/sql",
    tag = "sql",
    request_body = SqlRequest,
    responses(
        (status = 200, description = "Query results", body = SqlResponse),
        (status = 400, description = "Invalid SQL", body = ErrorResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn execute_sql() {}

// ============================================================================
// AI Agent Path Definitions
// ============================================================================

/// List available AI agent tools
///
/// Returns a list of all available tools/endpoints that AI agents can use to
/// interact with the catalog. Each tool includes a description, parameters,
/// and example usage.
#[utoipa::path(
    get,
    path = "/api/v1/ai/tools",
    tag = "ai_agent",
    responses(
        (status = 200, description = "List of available AI agent tools", body = Vec<AiToolDescription>)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn ai_list_tools() {}

/// Get catalog overview
///
/// Returns a high-level overview of the entire catalog including all namespaces
/// and the tables within each namespace. Use this to understand what data is
/// available.
#[utoipa::path(
    get,
    path = "/api/v1/ai/catalog",
    tag = "ai_agent",
    responses(
        (status = 200, description = "Catalog overview", body = AiCatalogOverview),
        (status = 500, description = "Internal error", body = ErrorResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn ai_get_catalog_overview() {}

/// List tables with optional filtering
///
/// List all tables in the catalog with optional filtering by namespace.
/// Can include schema information for each table.
#[utoipa::path(
    get,
    path = "/api/v1/ai/tables",
    tag = "ai_agent",
    params(
        ("namespace" = Option<String>, Query, description = "Filter tables by namespace (supports glob patterns)"),
        ("include_schema" = Option<bool>, Query, description = "Include schema information for each table"),
        ("limit" = Option<usize>, Query, description = "Maximum number of tables to return")
    ),
    responses(
        (status = 200, description = "List of tables", body = Vec<AiTableInfo>),
        (status = 500, description = "Internal error", body = ErrorResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn ai_list_tables() {}

/// Search the catalog
///
/// Search for tables and namespaces by name. Useful for finding relevant data
/// when you don't know the exact location.
#[utoipa::path(
    get,
    path = "/api/v1/ai/search",
    tag = "ai_agent",
    params(
        ("q" = String, Query, description = "Search query to match against names"),
        ("limit" = Option<usize>, Query, description = "Maximum number of results")
    ),
    responses(
        (status = 200, description = "Search results", body = AiSearchResults),
        (status = 500, description = "Internal error", body = ErrorResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn ai_search_catalog() {}

/// Get detailed schema for a table
///
/// Get detailed schema information for a specific table including all columns,
/// their types, and descriptions.
#[utoipa::path(
    get,
    path = "/api/v1/ai/schema/{namespace}/{table}",
    tag = "ai_agent",
    params(
        ("namespace" = String, Path, description = "Namespace containing the table"),
        ("table" = String, Path, description = "Table name")
    ),
    responses(
        (status = 200, description = "Table schema information", body = AiSchemaInfo),
        (status = 404, description = "Table not found", body = ErrorResponse),
        (status = 500, description = "Internal error", body = ErrorResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn ai_get_table_schema() {}

/// Describe a table comprehensively
///
/// Get a comprehensive description of a table including schema, partitioning,
/// properties, and available branches. Best for understanding a specific table
/// in detail.
#[utoipa::path(
    get,
    path = "/api/v1/ai/describe/{namespace}/{table}",
    tag = "ai_agent",
    params(
        ("namespace" = String, Path, description = "Namespace containing the table"),
        ("table" = String, Path, description = "Table name")
    ),
    responses(
        (status = 200, description = "Complete table information", body = AiTableInfo),
        (status = 404, description = "Table not found", body = ErrorResponse),
        (status = 500, description = "Internal error", body = ErrorResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn ai_describe_table() {}

/// Generate example SQL queries
///
/// Generate example SQL queries for a table based on its schema.
#[utoipa::path(
    get,
    path = "/api/v1/ai/sql-examples/{namespace}/{table}",
    tag = "ai_agent",
    params(
        ("namespace" = String, Path, description = "Namespace containing the table"),
        ("table" = String, Path, description = "Table name")
    ),
    responses(
        (status = 200, description = "Example SQL queries for the table"),
        (status = 404, description = "Table not found", body = ErrorResponse),
        (status = 500, description = "Internal error", body = ErrorResponse)
    ),
    security(("api_key" = []), ("bearer_auth" = []))
)]
pub async fn ai_generate_sql_examples() {}

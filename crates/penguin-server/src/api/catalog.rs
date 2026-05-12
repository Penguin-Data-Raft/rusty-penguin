//! Catalog API endpoints

use std::{collections::HashMap, sync::Arc};

use axum::{
    extract::{Path, State},
    http::StatusCode,
    Extension, Json,
};
use penguin_catalog::RefSource;
use penguin_core::types::Namespace;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{
    middleware::{AuthorizedUser, Permission},
    server::AppState,
};

/// Check if user has required permission, return error response if not
fn require_permission(
    user: &AuthorizedUser,
    permission: Permission,
) -> Result<(), (StatusCode, Json<Value>)> {
    if user.has_permission(&permission) {
        Ok(())
    } else {
        Err((
            StatusCode::FORBIDDEN,
            Json(json!({
                "error": "Permission denied",
                "required": format!("{:?}", permission),
                "user": user.identity.id,
                "hint": "Contact your administrator for access"
            })),
        ))
    }
}

/// Check if user can access a specific namespace
fn require_namespace_access(
    user: &AuthorizedUser,
    namespace: &str,
) -> Result<(), (StatusCode, Json<Value>)> {
    if user.can_access_namespace(namespace) {
        Ok(())
    } else {
        Err((
            StatusCode::FORBIDDEN,
            Json(json!({
                "error": "Namespace access denied",
                "namespace": namespace,
                "user": user.identity.id,
                "hint": "You do not have access to this namespace"
            })),
        ))
    }
}

#[derive(Debug, Deserialize)]
pub struct CreateNamespaceRequest {
    pub namespace: Vec<String>,
    #[serde(default)]
    pub properties: HashMap<String, String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateTableRequest {
    pub name: String,
    pub schema: penguin_core::schema::Schema,
    #[serde(default)]
    pub partition_spec: Option<Value>,
    #[serde(default)]
    pub write_order: Option<Value>,
    #[serde(default)]
    pub properties: HashMap<String, String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateBranchRequest {
    /// Explicit snapshot ID to branch from (optional)
    #[serde(rename = "snapshot-id")]
    pub snapshot_id: Option<i64>,
    /// Branch to create from (optional, defaults to "main" if snapshot_id not
    /// provided)
    #[serde(rename = "from-branch")]
    pub from_branch: Option<String>,
    #[serde(rename = "min-snapshots-to-keep")]
    pub min_snapshots_to_keep: Option<i32>,
    #[serde(rename = "max-snapshot-age-ms")]
    pub max_snapshot_age_ms: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct CreateTagRequest {
    /// Explicit snapshot ID to tag (optional)
    #[serde(rename = "snapshot-id")]
    pub snapshot_id: Option<i64>,
    /// Reference (branch or tag) to create tag from (optional, defaults to
    /// "main" if snapshot_id not provided)
    #[serde(rename = "from-ref")]
    pub from_ref: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct FastForwardRequest {
    /// Target branch to fast-forward to (preferred, Git-like)
    #[serde(rename = "to-branch")]
    pub to_branch: Option<String>,
    /// Target snapshot ID (alternative, low-level)
    #[serde(rename = "to-snapshot-id")]
    pub to_snapshot_id: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct CherryPickRequest {
    #[serde(rename = "from-snapshot-id")]
    pub from_snapshot_id: i64,
    #[serde(rename = "to-branch")]
    pub to_branch: String,
}

#[derive(Debug, Deserialize)]
pub struct MergeBranchRequest {
    #[serde(rename = "source-branch")]
    pub source_branch: String,
    #[serde(rename = "target-branch")]
    pub target_branch: String,
    #[serde(default = "default_merge_strategy")]
    pub strategy: penguin_catalog::MergeStrategy,
}

fn default_merge_strategy() -> penguin_catalog::MergeStrategy {
    penguin_catalog::MergeStrategy::FastForward
}

#[derive(Debug, Deserialize)]
pub struct RegisterTableRequest {
    pub name: String,
    #[serde(rename = "metadata-location")]
    pub metadata_location: String,
}

pub async fn get_config(State(_state): State<Arc<AppState>>) -> (StatusCode, Json<Value>) {
    (
        StatusCode::OK,
        Json(json!({
            "defaults": {},
            "overrides": {}
        })),
    )
}

pub async fn list_namespaces(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let namespaces = state
        .catalog
        .list_namespaces(None)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let namespace_names: Vec<Vec<String>> = namespaces.iter().map(|ns| ns.0.clone()).collect();

    Ok(Json(json!({
        "namespaces": namespace_names
    })))
}

pub async fn get_namespace(
    State(state): State<Arc<AppState>>,
    Path(namespace): Path<String>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let ns = Namespace::from_str(&namespace);
    let properties = state
        .catalog
        .get_namespace(&ns)
        .await
        .map_err(|e| (StatusCode::NOT_FOUND, e.to_string()))?;

    Ok(Json(json!({
        "namespace": ns.0,
        "properties": properties
    })))
}

pub async fn list_tables(
    State(state): State<Arc<AppState>>,
    Path(namespace): Path<String>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let ns = Namespace::from_str(&namespace);
    let tables = state
        .catalog
        .list_tables(&ns)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let table_identifiers: Vec<Value> = tables
        .iter()
        .map(|table| {
            json!({
                "namespace": table.namespace.0,
                "name": table.name
            })
        })
        .collect();

    Ok(Json(json!({
        "identifiers": table_identifiers
    })))
}

pub async fn load_table(
    State(state): State<Arc<AppState>>,
    Path((namespace, table)): Path<(String, String)>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let ns = Namespace::from_str(&namespace);
    let table_id = penguin_core::types::TableIdentifier::new(ns, table);

    let metadata = state
        .catalog
        .load_table(&table_id)
        .await
        .map_err(|e| (StatusCode::NOT_FOUND, e.to_string()))?;

    Ok(Json(serde_json::to_value(metadata).map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Serialization error: {}", e),
        )
    })?))
}

pub async fn create_table(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthorizedUser>,
    Path(namespace): Path<String>,
    Json(request): Json<CreateTableRequest>,
) -> Result<(StatusCode, Json<Value>), (StatusCode, Json<Value>)> {
    // Creating tables requires CreateTable permission
    require_permission(&user, Permission::CreateTable)?;
    require_namespace_access(&user, &namespace)?;

    let ns = Namespace::from_str(&namespace);
    let table_id = penguin_core::types::TableIdentifier::new(ns, request.name);

    // Parse partition spec if provided
    let partition_spec: Option<penguin_core::table::PartitionSpec> = request
        .partition_spec
        .and_then(|v| serde_json::from_value(v).ok());

    let metadata = state
        .catalog
        .create_table(
            &table_id,
            request.schema,
            partition_spec,
            request.properties,
        )
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
        })?;

    Ok((
        StatusCode::CREATED,
        Json(json!({
            "name": table_id.name,
            "namespace": table_id.namespace.0,
            "metadata": metadata
        })),
    ))
}

/// Register an existing Iceberg table from S3 storage
pub async fn register_table(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthorizedUser>,
    Path(namespace): Path<String>,
    Json(request): Json<RegisterTableRequest>,
) -> Result<(StatusCode, Json<Value>), (StatusCode, Json<Value>)> {
    // Registering tables requires CreateTable permission
    require_permission(&user, Permission::CreateTable)?;
    require_namespace_access(&user, &namespace)?;

    let ns = Namespace::from_str(&namespace);
    let table_id = penguin_core::types::TableIdentifier::new(ns.clone(), request.name.clone());

    // Parse the S3 URL to extract the path within the bucket
    let metadata_path = if request.metadata_location.starts_with("s3://") {
        // Parse s3://bucket/path/to/file -> path/to/file
        let url = url::Url::parse(&request.metadata_location).map_err(|e| {
            (
                StatusCode::BAD_REQUEST,
                Json(json!({"error": format!("Invalid S3 URL: {}", e)})),
            )
        })?;
        // Get the path without leading slash
        url.path().trim_start_matches('/').to_string()
    } else {
        request.metadata_location.clone()
    };

    // Read metadata from the S3 location
    let metadata_bytes = state
        .file_io
        .read(&metadata_path)
        .await
        .map_err(|e| {
            (
                StatusCode::BAD_REQUEST,
                Json(json!({"error": format!("Failed to read metadata from {}: {}", request.metadata_location, e)})),
            )
        })?;

    // Parse the raw Iceberg metadata JSON
    // We keep it as Value to support all Iceberg metadata versions
    let raw_metadata: Value = serde_json::from_slice(&metadata_bytes).map_err(|e| {
        (
            StatusCode::BAD_REQUEST,
            Json(json!({"error": format!("Failed to parse metadata JSON: {}", e)})),
        )
    })?;

    // Extract key fields from the raw metadata
    let location = raw_metadata
        .get("location")
        .and_then(|v| v.as_str())
        .ok_or_else(|| {
            (
                StatusCode::BAD_REQUEST,
                Json(json!({"error": "Missing 'location' in metadata"})),
            )
        })?
        .to_string();

    let table_uuid = raw_metadata
        .get("table-uuid")
        .and_then(|v| v.as_str())
        .ok_or_else(|| {
            (
                StatusCode::BAD_REQUEST,
                Json(json!({"error": "Missing 'table-uuid' in metadata"})),
            )
        })?;

    let format_version = raw_metadata
        .get("format-version")
        .and_then(|v| v.as_i64())
        .unwrap_or(2) as i32;

    // Store the table in the catalog with the raw metadata
    // For now, create a minimal TableMetadata that we can extend later
    let metadata = penguin_core::table::TableMetadata {
        format_version,
        table_uuid: Uuid::parse_str(table_uuid).map_err(|e| {
            (
                StatusCode::BAD_REQUEST,
                Json(json!({"error": format!("Invalid table-uuid: {}", e)})),
            )
        })?,
        location: location.clone(),
        last_sequence_number: raw_metadata
            .get("last-sequence-number")
            .and_then(|v| v.as_i64())
            .unwrap_or(0),
        last_updated_ms: raw_metadata
            .get("last-updated-ms")
            .and_then(|v| v.as_i64())
            .unwrap_or(0),
        last_column_id: raw_metadata
            .get("last-column-id")
            .and_then(|v| v.as_i64())
            .unwrap_or(0) as i32,
        schemas: vec![], // We don't parse the full schema for now
        current_schema_id: raw_metadata
            .get("current-schema-id")
            .and_then(|v| v.as_i64())
            .unwrap_or(0) as i32,
        partition_specs: vec![],
        default_spec_id: raw_metadata
            .get("default-spec-id")
            .and_then(|v| v.as_i64())
            .unwrap_or(0) as i32,
        last_partition_id: raw_metadata
            .get("last-partition-id")
            .and_then(|v| v.as_i64())
            .unwrap_or(0) as i32,
        properties: std::collections::HashMap::new(),
        current_snapshot_id: raw_metadata
            .get("current-snapshot-id")
            .and_then(|v| v.as_i64()),
        snapshots: vec![],
        snapshot_log: vec![],
        metadata_log: vec![],
        sort_orders: vec![],
        default_sort_order_id: raw_metadata
            .get("default-sort-order-id")
            .and_then(|v| v.as_i64())
            .unwrap_or(0) as i32,
        refs: std::collections::HashMap::new(),
    };

    // Register the table in the catalog
    state
        .catalog
        .register_table(&table_id, metadata)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
        })?;

    Ok((
        StatusCode::CREATED,
        Json(json!({
            "name": table_id.name,
            "namespace": ns.0,
            "metadata-location": request.metadata_location,
            "location": location
        })),
    ))
}

pub async fn create_namespace(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthorizedUser>,
    Json(request): Json<CreateNamespaceRequest>,
) -> Result<(StatusCode, Json<Value>), (StatusCode, Json<Value>)> {
    // Creating namespaces requires CreateNamespace permission
    require_permission(&user, Permission::CreateNamespace)?;

    let namespace = Namespace(request.namespace);

    state
        .catalog
        .create_namespace(&namespace, request.properties)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
        })?;

    Ok((
        StatusCode::CREATED,
        Json(json!({
            "namespace": namespace.0
        })),
    ))
}

// Branch and Tag operations for Write-Audit-Publish patterns

pub async fn create_branch(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthorizedUser>,
    Path((namespace, table, branch_name)): Path<(String, String, String)>,
    Json(request): Json<CreateBranchRequest>,
) -> Result<(StatusCode, Json<Value>), (StatusCode, Json<Value>)> {
    // Check permission: CreateBranch required
    require_permission(&user, Permission::CreateBranch)?;
    require_namespace_access(&user, &namespace)?;

    let ns = Namespace::from_str(&namespace);
    let table_id = penguin_core::types::TableIdentifier::new(ns, table.clone());

    // Resolve the source from request
    // Priority: explicit snapshot_id > from_branch > default to main
    let (source, source_desc) = if let Some(sid) = request.snapshot_id {
        (RefSource::snapshot(sid), format!("snapshot {}", sid))
    } else {
        let source_branch = request.from_branch.as_deref().unwrap_or("main");
        (
            RefSource::from_ref(source_branch),
            source_branch.to_string(),
        )
    };

    // Get the snapshot ID for the response (resolve it now)
    let snapshot_id = match &source {
        RefSource::SnapshotId(id) => *id,
        RefSource::Ref(ref_name) => {
            let refs = state.catalog.list_refs(&table_id).await.map_err(|e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({"error": format!("Failed to list refs: {}", e)})),
                )
            })?;

            refs.iter()
                .find(|(name, _)| name == ref_name)
                .map(|(_, r)| r.snapshot_id)
                .ok_or_else(|| {
                    (
                        StatusCode::NOT_FOUND,
                        Json(json!({"error": format!("Branch '{}' not found", ref_name)})),
                    )
                })?
        }
    };

    state
        .catalog
        .create_branch(
            &table_id,
            &branch_name,
            source,
            request.min_snapshots_to_keep,
            request.max_snapshot_age_ms,
        )
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
        })?;

    // Record branch ownership for access control
    state
        .record_branch_owner(&namespace, &table, &branch_name, &user.identity.id)
        .await;

    Ok((
        StatusCode::CREATED,
        Json(json!({
            "ref": branch_name,
            "snapshot-id": snapshot_id,
            "from": source_desc,
            "type": "branch",
            "created-by": user.identity.id
        })),
    ))
}

pub async fn create_tag(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthorizedUser>,
    Path((namespace, table, tag_name)): Path<(String, String, String)>,
    Json(request): Json<CreateTagRequest>,
) -> Result<(StatusCode, Json<Value>), (StatusCode, Json<Value>)> {
    // Creating tags requires CreateBranch permission (tags are similar to branches)
    require_permission(&user, Permission::CreateBranch)?;
    require_namespace_access(&user, &namespace)?;

    let ns = Namespace::from_str(&namespace);
    let table_id = penguin_core::types::TableIdentifier::new(ns, table);

    // Resolve the source from request
    // Priority: explicit snapshot_id > from_ref > default to main
    let (source, source_desc) = if let Some(sid) = request.snapshot_id {
        (RefSource::snapshot(sid), format!("snapshot {}", sid))
    } else {
        let source_ref = request.from_ref.as_deref().unwrap_or("main");
        (RefSource::from_ref(source_ref), source_ref.to_string())
    };

    // Get the snapshot ID for the response
    let snapshot_id = match &source {
        RefSource::SnapshotId(id) => *id,
        RefSource::Ref(ref_name) => {
            let refs = state.catalog.list_refs(&table_id).await.map_err(|e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({"error": format!("Failed to list refs: {}", e)})),
                )
            })?;

            refs.iter()
                .find(|(name, _)| name == ref_name)
                .map(|(_, r)| r.snapshot_id)
                .ok_or_else(|| {
                    (
                        StatusCode::NOT_FOUND,
                        Json(json!({"error": format!("Reference '{}' not found", ref_name)})),
                    )
                })?
        }
    };

    state
        .catalog
        .create_tag(&table_id, &tag_name, source)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
        })?;

    Ok((
        StatusCode::CREATED,
        Json(json!({
            "ref": tag_name,
            "snapshot-id": snapshot_id,
            "from": source_desc,
            "type": "tag"
        })),
    ))
}

pub async fn list_refs(
    State(state): State<Arc<AppState>>,
    Path((namespace, table)): Path<(String, String)>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let ns = Namespace::from_str(&namespace);
    let table_id = penguin_core::types::TableIdentifier::new(ns, table);

    let refs = state
        .catalog
        .list_refs(&table_id)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let refs_json: Vec<Value> = refs
        .into_iter()
        .map(|(name, ref_data)| {
            json!({
                "name": name,
                "snapshot-id": ref_data.snapshot_id,
                "type": if ref_data.ref_type == penguin_core::table::RefType::Branch { "branch" } else { "tag" },
                "min-snapshots-to-keep": ref_data.min_snapshots_to_keep,
                "max-snapshot-age-ms": ref_data.max_snapshot_age_ms,
                "max-ref-age-ms": ref_data.max_ref_age_ms,
            })
        })
        .collect();

    Ok(Json(json!({ "refs": refs_json })))
}

pub async fn get_ref(
    State(state): State<Arc<AppState>>,
    Path((namespace, table, ref_name)): Path<(String, String, String)>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let ns = Namespace::from_str(&namespace);
    let table_id = penguin_core::types::TableIdentifier::new(ns, table);

    let ref_data = state
        .catalog
        .get_ref(&table_id, &ref_name)
        .await
        .map_err(|e| (StatusCode::NOT_FOUND, e.to_string()))?;

    Ok(Json(json!({
        "name": ref_name,
        "snapshot-id": ref_data.snapshot_id,
        "type": if ref_data.ref_type == penguin_core::table::RefType::Branch { "branch" } else { "tag" },
        "min-snapshots-to-keep": ref_data.min_snapshots_to_keep,
        "max-snapshot-age-ms": ref_data.max_snapshot_age_ms,
        "max-ref-age-ms": ref_data.max_ref_age_ms,
    })))
}

pub async fn delete_ref(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthorizedUser>,
    Path((namespace, table, ref_name)): Path<(String, String, String)>,
) -> Result<(StatusCode, Json<Value>), (StatusCode, Json<Value>)> {
    require_namespace_access(&user, &namespace)?;

    // Cannot delete main branch without admin
    if ref_name == "main" {
        require_permission(&user, Permission::Admin)?;
    } else {
        // For other refs, require DeleteBranch permission
        require_permission(&user, Permission::DeleteBranch)?;

        // Analysts can only delete their own branches
        // Engineers and Admins can delete any branch
        if !user.has_permission(&Permission::MergeToMain)
            && !user.has_permission(&Permission::Admin)
        {
            // This is an analyst - check branch ownership
            let owner = state.get_branch_owner(&namespace, &table, &ref_name).await;
            match owner {
                Some(ref owner_id) if owner_id == &user.identity.id => {
                    // Owner can delete their own branch
                }
                Some(owner_id) => {
                    // Someone else owns this branch
                    return Err((
                        StatusCode::FORBIDDEN,
                        Json(json!({
                            "error": "Permission denied",
                            "message": "You can only delete branches you created",
                            "user": user.identity.id,
                            "branch": ref_name,
                            "owner": owner_id
                        })),
                    ));
                }
                None => {
                    // Branch not tracked (legacy/pre-existing) - deny for analysts
                    return Err((
                        StatusCode::FORBIDDEN,
                        Json(json!({
                            "error": "Permission denied",
                            "message": "Cannot delete untracked branch (created before ownership tracking)",
                            "user": user.identity.id,
                            "branch": ref_name
                        })),
                    ));
                }
            }
        }
    }

    let ns = Namespace::from_str(&namespace);
    let table_id = penguin_core::types::TableIdentifier::new(ns, table.clone());

    state
        .catalog
        .delete_ref(&table_id, &ref_name)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
        })?;

    // Remove ownership record
    state
        .remove_branch_owner(&namespace, &table, &ref_name)
        .await;

    Ok((
        StatusCode::OK,
        Json(json!({
            "message": format!("Ref '{}' deleted successfully", ref_name),
            "ref": ref_name,
            "table": format!("{}.{}", namespace, table),
            "deleted-by": user.identity.id
        })),
    ))
}

pub async fn fast_forward_branch(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthorizedUser>,
    Path((namespace, table, branch_name)): Path<(String, String, String)>,
    Json(request): Json<FastForwardRequest>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    // Fast-forward to main requires MergeToMain, other branches require FastForward
    if branch_name == "main" {
        require_permission(&user, Permission::MergeToMain)?;
    } else {
        require_permission(&user, Permission::FastForward)?;
    }
    require_namespace_access(&user, &namespace)?;

    let ns = Namespace::from_str(&namespace);
    let table_id = penguin_core::types::TableIdentifier::new(ns, table.clone());

    // Resolve target snapshot ID - either from branch or directly provided
    let target_snapshot_id = match (&request.to_branch, request.to_snapshot_id) {
        (Some(target_branch), _) => {
            // Git-like: fast-forward to another branch's HEAD
            let metadata = state
                .catalog
                .load_table(&table_id)
                .await
                .map_err(|e| (StatusCode::NOT_FOUND, Json(json!({"error": e.to_string()}))))?;

            metadata
                .refs
                .get(target_branch)
                .map(|r| r.snapshot_id)
                .ok_or_else(|| {
                    (
                        StatusCode::NOT_FOUND,
                        Json(json!({"error": format!("Branch '{}' not found", target_branch)})),
                    )
                })?
        }
        (None, Some(snapshot_id)) => snapshot_id,
        (None, None) => {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(json!({"error": "Either 'to-branch' or 'to-snapshot-id' is required"})),
            ));
        }
    };

    state
        .catalog
        .fast_forward_branch(&table_id, &branch_name, target_snapshot_id)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
        })?;

    Ok(Json(json!({
        "branch": branch_name,
        "snapshot-id": target_snapshot_id,
        "from-branch": request.to_branch,
        "message": "Branch fast-forwarded successfully"
    })))
}

pub async fn load_table_at_ref(
    State(state): State<Arc<AppState>>,
    Path((namespace, table, ref_name)): Path<(String, String, String)>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let ns = Namespace::from_str(&namespace);
    let table_id = penguin_core::types::TableIdentifier::new(ns, table);

    let metadata = state
        .catalog
        .load_table_at_ref(&table_id, &ref_name)
        .await
        .map_err(|e| (StatusCode::NOT_FOUND, e.to_string()))?;

    Ok(Json(serde_json::to_value(metadata).map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Serialization error: {}", e),
        )
    })?))
}

// Advanced branch operations

pub async fn cherry_pick(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthorizedUser>,
    Path((namespace, table)): Path<(String, String)>,
    Json(request): Json<CherryPickRequest>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    // Cherry-pick requires CherryPick permission
    require_permission(&user, Permission::CherryPick)?;
    require_namespace_access(&user, &namespace)?;

    let ns = Namespace::from_str(&namespace);
    let table_id = penguin_core::types::TableIdentifier::new(ns, table);

    let new_snapshot_id = state
        .catalog
        .cherry_pick(&table_id, request.from_snapshot_id, &request.to_branch)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
        })?;

    Ok(Json(json!({
        "new-snapshot-id": new_snapshot_id,
        "cherry-picked-from": request.from_snapshot_id,
        "to-branch": request.to_branch,
        "message": "Cherry-pick successful"
    })))
}

pub async fn merge_branch(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthorizedUser>,
    Path((namespace, table)): Path<(String, String)>,
    Json(request): Json<MergeBranchRequest>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    // Check permission: MergeToMain required for merging to main
    // For other target branches, CherryPick might suffice, but we'll require
    // MergeToMain for safety
    if request.target_branch == "main" {
        require_permission(&user, Permission::MergeToMain)?;
    } else {
        require_permission(&user, Permission::CherryPick)?;
    }
    require_namespace_access(&user, &namespace)?;

    let ns = Namespace::from_str(&namespace);
    let table_id = penguin_core::types::TableIdentifier::new(ns, table);

    let result = state
        .catalog
        .merge_branch(
            &table_id,
            &request.source_branch,
            &request.target_branch,
            request.strategy,
        )
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
        })?;

    Ok(Json(serde_json::to_value(result).map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": format!("Serialization error: {}", e)})),
        )
    })?))
}

pub async fn detect_conflicts(
    State(state): State<Arc<AppState>>,
    Path((namespace, table, branch_a, branch_b)): Path<(String, String, String, String)>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let ns = Namespace::from_str(&namespace);
    let table_id = penguin_core::types::TableIdentifier::new(ns, table);

    let conflicts = state
        .catalog
        .detect_conflicts(&table_id, &branch_a, &branch_b)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(json!({
        "branch-a": branch_a,
        "branch-b": branch_b,
        "conflicts": conflicts,
        "has-conflicts": !conflicts.is_empty()
    })))
}

pub async fn get_branch_lineage(
    State(state): State<Arc<AppState>>,
    Path((namespace, table, branch)): Path<(String, String, String)>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let ns = Namespace::from_str(&namespace);
    let table_id = penguin_core::types::TableIdentifier::new(ns, table);

    let lineage = state
        .catalog
        .get_branch_lineage(&table_id, &branch)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(json!({
        "branch": branch,
        "lineage": lineage
    })))
}

pub async fn cleanup_branches(
    State(state): State<Arc<AppState>>,
    Path((namespace, table)): Path<(String, String)>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let ns = Namespace::from_str(&namespace);
    let table_id = penguin_core::types::TableIdentifier::new(ns, table);

    let deleted = state
        .catalog
        .cleanup_branches(&table_id)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(json!({
        "deleted-branches": deleted,
        "count": deleted.len()
    })))
}

// Discovery and sync endpoints

/// Trigger a manual sync to discover and register new tables
pub async fn sync_tables(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let result = state
        .discovery_service
        .sync()
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(json!({
        "registered": result.registered,
        "updated": result.updated,
        "unchanged": result.unchanged,
        "errors": result.errors
    })))
}

/// Get the current catalog state
pub async fn get_catalog_state(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let catalog_state = state.discovery_service.state();

    Ok(Json(json!({
        "tables": catalog_state.tables,
        "last_sync_ms": catalog_state.last_sync_ms,
        "table_count": catalog_state.tables.len()
    })))
}

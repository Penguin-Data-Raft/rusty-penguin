//! Query execution endpoints

use std::sync::Arc;

use axum::{extract::State, http::StatusCode, Extension, Json};
use datafusion::arrow::{array::ArrayRef, datatypes::DataType};
use penguin_query::branch_sql::{parse_branch_sql, BranchSqlResult};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{
    middleware::{AuthorizedUser, Permission},
    server::AppState,
};

#[derive(Debug, Deserialize)]
pub struct SqlRequest {
    pub query: String,
    #[serde(default)]
    pub format: OutputFormat,
}

#[derive(Debug, Deserialize, Serialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum OutputFormat {
    #[default]
    Json,
    Table,
}

#[derive(Debug, Serialize)]
pub struct SqlResponse {
    pub status: String,
    pub data: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rows_affected: Option<usize>,
}

/// Extract a single value from an Arrow array as JSON
fn array_value_to_json(array: &ArrayRef, idx: usize) -> Value {
    use datafusion::arrow::array::*;

    if array.is_null(idx) {
        return Value::Null;
    }

    match array.data_type() {
        DataType::Boolean => {
            let arr = array.as_any().downcast_ref::<BooleanArray>().unwrap();
            json!(arr.value(idx))
        }
        DataType::Int8 => {
            let arr = array.as_any().downcast_ref::<Int8Array>().unwrap();
            json!(arr.value(idx))
        }
        DataType::Int16 => {
            let arr = array.as_any().downcast_ref::<Int16Array>().unwrap();
            json!(arr.value(idx))
        }
        DataType::Int32 => {
            let arr = array.as_any().downcast_ref::<Int32Array>().unwrap();
            json!(arr.value(idx))
        }
        DataType::Int64 => {
            let arr = array.as_any().downcast_ref::<Int64Array>().unwrap();
            json!(arr.value(idx))
        }
        DataType::UInt8 => {
            let arr = array.as_any().downcast_ref::<UInt8Array>().unwrap();
            json!(arr.value(idx))
        }
        DataType::UInt16 => {
            let arr = array.as_any().downcast_ref::<UInt16Array>().unwrap();
            json!(arr.value(idx))
        }
        DataType::UInt32 => {
            let arr = array.as_any().downcast_ref::<UInt32Array>().unwrap();
            json!(arr.value(idx))
        }
        DataType::UInt64 => {
            let arr = array.as_any().downcast_ref::<UInt64Array>().unwrap();
            json!(arr.value(idx))
        }
        DataType::Float32 => {
            let arr = array.as_any().downcast_ref::<Float32Array>().unwrap();
            json!(arr.value(idx))
        }
        DataType::Float64 => {
            let arr = array.as_any().downcast_ref::<Float64Array>().unwrap();
            json!(arr.value(idx))
        }
        DataType::Utf8 => {
            let arr = array.as_any().downcast_ref::<StringArray>().unwrap();
            json!(arr.value(idx))
        }
        DataType::LargeUtf8 => {
            let arr = array.as_any().downcast_ref::<LargeStringArray>().unwrap();
            json!(arr.value(idx))
        }
        DataType::Date32 => {
            let arr = array.as_any().downcast_ref::<Date32Array>().unwrap();
            // Convert days since Unix epoch to ISO date string
            let days = arr.value(idx);
            let date = chrono::NaiveDate::from_num_days_from_ce_opt(days + 719163)
                .map(|d: chrono::NaiveDate| d.format("%Y-%m-%d").to_string())
                .unwrap_or_else(|| format!("Invalid date: {}", days));
            json!(date)
        }
        DataType::Date64 => {
            let arr = array.as_any().downcast_ref::<Date64Array>().unwrap();
            // Convert milliseconds since Unix epoch to ISO date string
            let ms = arr.value(idx);
            let date = chrono::DateTime::from_timestamp_millis(ms)
                .map(|dt: chrono::DateTime<chrono::Utc>| dt.format("%Y-%m-%d").to_string())
                .unwrap_or_else(|| format!("Invalid date: {}", ms));
            json!(date)
        }
        DataType::Timestamp(_, _) => {
            if let Some(arr) = array.as_any().downcast_ref::<TimestampMicrosecondArray>() {
                let micros = arr.value(idx);
                let dt = chrono::DateTime::from_timestamp_micros(micros)
                    .map(|dt: chrono::DateTime<chrono::Utc>| {
                        dt.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()
                    })
                    .unwrap_or_else(|| format!("Invalid timestamp: {}", micros));
                json!(dt)
            } else if let Some(arr) = array.as_any().downcast_ref::<TimestampNanosecondArray>() {
                let nanos = arr.value(idx);
                let dt = chrono::DateTime::from_timestamp_nanos(nanos)
                    .format("%Y-%m-%dT%H:%M:%S%.9fZ")
                    .to_string();
                json!(dt)
            } else {
                // Fallback
                json!(format!("{:?}", array.slice(idx, 1)))
            }
        }
        DataType::Decimal128(_, scale) => {
            let arr = array.as_any().downcast_ref::<Decimal128Array>().unwrap();
            let value = arr.value(idx);
            let divisor = 10i128.pow(*scale as u32);
            let float_value = (value as f64) / (divisor as f64);
            json!(float_value)
        }
        _ => {
            // Fallback for other types
            json!(format!("{:?}", array.slice(idx, 1)))
        }
    }
}

/// Determine the required permission for a SQL query
fn get_required_permission(sql: &str) -> Permission {
    match parse_branch_sql(sql) {
        BranchSqlResult::RegularQuery(_) => Permission::QueryTable,
        BranchSqlResult::VersionAsOf { .. } => Permission::QueryBranch,
        BranchSqlResult::CreateBranch { .. } => Permission::CreateBranch,
        BranchSqlResult::DropBranch { .. } => Permission::DeleteBranch,
        BranchSqlResult::ShowBranches { .. } => Permission::ListBranches,
        BranchSqlResult::ShowSnapshots { .. } => Permission::ListBranches,
        BranchSqlResult::MergeBranch { .. } => Permission::MergeToMain,
        BranchSqlResult::FastForward { .. } => Permission::FastForward,
        BranchSqlResult::CherryPick { .. } => Permission::CherryPick,
    }
}

/// Extract namespace from SQL query for namespace-level access control
fn extract_namespace_from_sql(sql: &str) -> Option<String> {
    match parse_branch_sql(sql) {
        BranchSqlResult::CreateBranch { namespace, .. } => Some(namespace),
        BranchSqlResult::DropBranch { namespace, .. } => Some(namespace),
        BranchSqlResult::ShowBranches { namespace, .. } => Some(namespace),
        BranchSqlResult::ShowSnapshots { namespace, .. } => Some(namespace),
        BranchSqlResult::MergeBranch { namespace, .. } => Some(namespace),
        BranchSqlResult::FastForward { namespace, .. } => Some(namespace),
        BranchSqlResult::CherryPick { namespace, .. } => Some(namespace),
        BranchSqlResult::VersionAsOf { table, .. } => {
            // Extract namespace from table name if present
            table.split('.').next().map(|s| s.to_string())
        }
        BranchSqlResult::RegularQuery(sql) => {
            // Try to extract namespace from FROM clause (simple heuristic)
            // Look for pattern: FROM namespace.table
            let sql_upper = sql.to_uppercase();
            if let Some(from_pos) = sql_upper.find("FROM ") {
                let after_from = &sql[from_pos + 5..];
                let table_ref = after_from.split_whitespace().next()?;
                if table_ref.contains('.') {
                    return table_ref.split('.').next().map(|s| s.to_string());
                }
            }
            None
        }
    }
}

pub async fn execute_sql(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthorizedUser>,
    Json(request): Json<SqlRequest>,
) -> Result<Json<SqlResponse>, (StatusCode, String)> {
    // Parse the query once to determine type and extract info
    let parsed = parse_branch_sql(&request.query);

    // Check permission based on query type
    let required_permission = get_required_permission(&request.query);
    if !user.has_permission(&required_permission) {
        return Err((
            StatusCode::FORBIDDEN,
            format!(
                "Permission denied: {:?} required for this query. User '{}' does not have this permission.",
                required_permission, user.identity.id
            ),
        ));
    }

    // Check namespace access if we can determine the namespace
    if let Some(namespace) = extract_namespace_from_sql(&request.query) {
        if !user.can_access_namespace(&namespace) {
            return Err((
                StatusCode::FORBIDDEN,
                format!(
                    "Namespace access denied: User '{}' cannot access namespace '{}'",
                    user.identity.id, namespace
                ),
            ));
        }
    }

    // For DROP BRANCH, check ownership (same logic as REST API)
    if let BranchSqlResult::DropBranch {
        namespace,
        table,
        branch_name,
    } = &parsed
    {
        // Cannot delete main branch without admin
        if branch_name == "main" {
            if !user.has_permission(&Permission::Admin) {
                return Err((
                    StatusCode::FORBIDDEN,
                    "Only admins can delete the main branch".to_string(),
                ));
            }
        } else {
            // Analysts can only delete their own branches
            // Engineers and Admins can delete any branch
            if !user.has_permission(&Permission::MergeToMain)
                && !user.has_permission(&Permission::Admin)
            {
                // This is an analyst - check branch ownership
                let owner = state.get_branch_owner(namespace, table, branch_name).await;
                match owner {
                    Some(ref owner_id) if owner_id == &user.identity.id => {
                        // Owner can delete their own branch
                    }
                    Some(owner_id) => {
                        // Someone else owns this branch
                        return Err((
                            StatusCode::FORBIDDEN,
                            format!(
                                "Permission denied: You can only delete branches you created. Branch '{}' is owned by '{}'",
                                branch_name, owner_id
                            ),
                        ));
                    }
                    None => {
                        // Branch not tracked (legacy/pre-existing) - deny for analysts
                        return Err((
                            StatusCode::FORBIDDEN,
                            format!(
                                "Permission denied: Cannot delete untracked branch '{}' (created before ownership tracking)",
                                branch_name
                            ),
                        ));
                    }
                }
            }
        }
    }

    match request.format {
        OutputFormat::Json => {
            let batches = state
                .query_engine
                .execute_sql(&request.query)
                .await
                .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;

            // Track ownership after successful CREATE BRANCH
            if let BranchSqlResult::CreateBranch {
                namespace,
                table,
                branch_name,
                ..
            } = &parsed
            {
                state
                    .record_branch_owner(namespace, table, branch_name, &user.identity.id)
                    .await;
            }

            // Remove ownership after successful DROP BRANCH
            if let BranchSqlResult::DropBranch {
                namespace,
                table,
                branch_name,
            } = &parsed
            {
                state
                    .remove_branch_owner(namespace, table, branch_name)
                    .await;
            }

            // Convert to JSON
            let mut rows = Vec::new();
            for batch in batches {
                let num_rows = batch.num_rows();
                for row_idx in 0..num_rows {
                    let mut row = serde_json::Map::new();
                    for (col_idx, field) in batch.schema().fields().iter().enumerate() {
                        let column = batch.column(col_idx);
                        row.insert(field.name().clone(), array_value_to_json(column, row_idx));
                    }
                    rows.push(Value::Object(row));
                }
            }

            Ok(Json(SqlResponse {
                status: "success".to_string(),
                data: json!(rows),
                rows_affected: Some(rows.len()),
            }))
        }
        OutputFormat::Table => {
            let result = state
                .query_engine
                .execute_sql_to_string(&request.query)
                .await
                .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;

            // Track ownership after successful CREATE BRANCH
            if let BranchSqlResult::CreateBranch {
                namespace,
                table,
                branch_name,
                ..
            } = &parsed
            {
                state
                    .record_branch_owner(namespace, table, branch_name, &user.identity.id)
                    .await;
            }

            // Remove ownership after successful DROP BRANCH
            if let BranchSqlResult::DropBranch {
                namespace,
                table,
                branch_name,
            } = &parsed
            {
                state
                    .remove_branch_owner(namespace, table, branch_name)
                    .await;
            }

            Ok(Json(SqlResponse {
                status: "success".to_string(),
                data: json!(result),
                rows_affected: None,
            }))
        }
    }
}

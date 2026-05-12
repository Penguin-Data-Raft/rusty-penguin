//! AI Agent API endpoints
//!
//! This module provides endpoints specifically designed for AI agents to interact with
//! the Iceberg catalog. The endpoints are optimized for:
//! - Natural language tool descriptions
//! - Structured, consistent JSON responses
//! - Comprehensive schema introspection
//! - Efficient catalog exploration

use crate::server::AppState;
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Json,
};
use penguin_core::table::{RefType, TableMetadata};
use penguin_core::types::{Namespace, TableIdentifier};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Arc;

// Helper function to get the current schema from metadata
fn get_current_schema(metadata: &TableMetadata) -> Option<&penguin_core::schema::Schema> {
    metadata
        .schemas
        .iter()
        .find(|s| s.schema_id == metadata.current_schema_id)
}

/// Query parameters for listing tables
#[derive(Debug, Deserialize)]
pub struct ListTablesQuery {
    /// Optional namespace filter (supports glob patterns like "sales*")
    pub namespace: Option<String>,
    /// Maximum number of results to return
    pub limit: Option<usize>,
    /// Include schema information in the response
    pub include_schema: Option<bool>,
}

/// Query parameters for searching the catalog
#[derive(Debug, Deserialize)]
pub struct SearchQuery {
    /// Search term to match against table and namespace names
    pub q: String,
    /// Maximum number of results to return
    pub limit: Option<usize>,
}

/// AI-friendly tool description for catalog operations
#[derive(Debug, Serialize)]
pub struct ToolDescription {
    pub name: String,
    pub description: String,
    pub parameters: Vec<ToolParameter>,
    pub returns: String,
    pub example: Value,
}

#[derive(Debug, Serialize)]
pub struct ToolParameter {
    pub name: String,
    pub r#type: String,
    pub description: String,
    pub required: bool,
    pub default: Option<Value>,
}

/// Response for catalog overview
#[derive(Debug, Serialize)]
pub struct CatalogOverview {
    pub catalog_name: String,
    pub total_namespaces: usize,
    pub total_tables: usize,
    pub namespaces: Vec<NamespaceSummary>,
}

#[derive(Debug, Serialize)]
pub struct NamespaceSummary {
    pub name: String,
    pub table_count: usize,
    pub tables: Vec<String>,
}

/// Response for table information
#[derive(Debug, Serialize)]
pub struct TableInfo {
    pub namespace: String,
    pub name: String,
    pub full_name: String,
    pub schema: Option<SchemaInfo>,
    pub partition_spec: Option<Value>,
    pub properties: Value,
    pub location: Option<String>,
    pub current_snapshot_id: Option<i64>,
    pub branches: Vec<String>,
    pub tags: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct SchemaInfo {
    pub schema_id: i32,
    pub fields: Vec<FieldInfo>,
    pub summary: String,
}

#[derive(Debug, Serialize)]
pub struct FieldInfo {
    pub id: i32,
    pub name: String,
    pub r#type: String,
    pub required: bool,
    pub description: Option<String>,
}

/// Get available AI agent tools/endpoints
///
/// Returns a list of available tools that AI agents can use to interact with the catalog.
/// Each tool includes a description, parameters, and example usage.
pub async fn list_tools() -> Json<Value> {
    let tools = vec![
        ToolDescription {
            name: "catalog_overview".to_string(),
            description: "Get a high-level overview of the entire catalog including all namespaces and their tables. Use this to understand what data is available.".to_string(),
            parameters: vec![],
            returns: "Object containing catalog name, counts, and namespace summaries".to_string(),
            example: json!({
                "endpoint": "GET /api/v1/ai/catalog",
                "response": {
                    "catalog_name": "iceberg",
                    "total_namespaces": 3,
                    "total_tables": 12
                }
            }),
        },
        ToolDescription {
            name: "list_tables".to_string(),
            description: "List all tables in the catalog with optional filtering by namespace. Can include schema information for each table.".to_string(),
            parameters: vec![
                ToolParameter {
                    name: "namespace".to_string(),
                    r#type: "string".to_string(),
                    description: "Filter tables by namespace (optional, supports glob patterns)".to_string(),
                    required: false,
                    default: None,
                },
                ToolParameter {
                    name: "include_schema".to_string(),
                    r#type: "boolean".to_string(),
                    description: "Include schema information for each table".to_string(),
                    required: false,
                    default: Some(json!(false)),
                },
                ToolParameter {
                    name: "limit".to_string(),
                    r#type: "integer".to_string(),
                    description: "Maximum number of tables to return".to_string(),
                    required: false,
                    default: Some(json!(100)),
                },
            ],
            returns: "Array of table objects with namespace, name, and optional schema".to_string(),
            example: json!({
                "endpoint": "GET /api/v1/ai/tables?namespace=sales&include_schema=true",
            }),
        },
        ToolDescription {
            name: "get_table_schema".to_string(),
            description: "Get detailed schema information for a specific table including all columns, their types, and descriptions.".to_string(),
            parameters: vec![
                ToolParameter {
                    name: "namespace".to_string(),
                    r#type: "string".to_string(),
                    description: "The namespace containing the table".to_string(),
                    required: true,
                    default: None,
                },
                ToolParameter {
                    name: "table".to_string(),
                    r#type: "string".to_string(),
                    description: "The table name".to_string(),
                    required: true,
                    default: None,
                },
            ],
            returns: "Detailed schema object with fields, types, and metadata".to_string(),
            example: json!({
                "endpoint": "GET /api/v1/ai/schema/{namespace}/{table}",
            }),
        },
        ToolDescription {
            name: "search_catalog".to_string(),
            description: "Search for tables and namespaces by name. Useful for finding relevant data when you don't know the exact location.".to_string(),
            parameters: vec![
                ToolParameter {
                    name: "q".to_string(),
                    r#type: "string".to_string(),
                    description: "Search query to match against names".to_string(),
                    required: true,
                    default: None,
                },
                ToolParameter {
                    name: "limit".to_string(),
                    r#type: "integer".to_string(),
                    description: "Maximum number of results".to_string(),
                    required: false,
                    default: Some(json!(20)),
                },
            ],
            returns: "Search results with matching namespaces and tables".to_string(),
            example: json!({
                "endpoint": "GET /api/v1/ai/search?q=customer",
            }),
        },
        ToolDescription {
            name: "describe_table".to_string(),
            description: "Get a comprehensive description of a table including schema, partitioning, properties, and available branches. Best for understanding a specific table in detail.".to_string(),
            parameters: vec![
                ToolParameter {
                    name: "namespace".to_string(),
                    r#type: "string".to_string(),
                    description: "The namespace containing the table".to_string(),
                    required: true,
                    default: None,
                },
                ToolParameter {
                    name: "table".to_string(),
                    r#type: "string".to_string(),
                    description: "The table name".to_string(),
                    required: true,
                    default: None,
                },
            ],
            returns: "Complete table information including schema, partitions, and metadata".to_string(),
            example: json!({
                "endpoint": "GET /api/v1/ai/describe/{namespace}/{table}",
            }),
        },
        ToolDescription {
            name: "generate_sql".to_string(),
            description: "Generate example SQL queries for a table based on its schema.".to_string(),
            parameters: vec![
                ToolParameter {
                    name: "namespace".to_string(),
                    r#type: "string".to_string(),
                    description: "The namespace containing the table".to_string(),
                    required: true,
                    default: None,
                },
                ToolParameter {
                    name: "table".to_string(),
                    r#type: "string".to_string(),
                    description: "The table name".to_string(),
                    required: true,
                    default: None,
                },
            ],
            returns: "Example SQL queries for SELECT, filtering, and aggregation".to_string(),
            example: json!({
                "endpoint": "GET /api/v1/ai/sql-examples/{namespace}/{table}",
            }),
        },
    ];

    Json(json!({
        "version": "1.0",
        "description": "Penguin Iceberg Catalog AI Agent API",
        "tools": tools,
        "base_url": "/api/v1/ai",
        "authentication": "Bearer token or API key required"
    }))
}

/// Get catalog overview
///
/// Returns a high-level overview of the entire catalog including all namespaces
/// and the tables within each namespace.
pub async fn get_catalog_overview(
    State(state): State<Arc<AppState>>,
) -> Result<Json<CatalogOverview>, (StatusCode, Json<Value>)> {
    let namespaces = state
        .catalog
        .list_namespaces(None)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
        })?;

    let mut namespace_summaries = Vec::new();
    let mut total_tables = 0;

    for ns in &namespaces {
        let tables = state
            .catalog
            .list_tables(ns)
            .await
            .unwrap_or_default();
        
        let table_names: Vec<String> = tables.iter().map(|t| t.name.clone()).collect();
        total_tables += table_names.len();

        namespace_summaries.push(NamespaceSummary {
            name: ns.0.join("."),
            table_count: table_names.len(),
            tables: table_names,
        });
    }

    Ok(Json(CatalogOverview {
        catalog_name: "iceberg".to_string(),
        total_namespaces: namespaces.len(),
        total_tables,
        namespaces: namespace_summaries,
    }))
}

/// List tables with optional filtering
pub async fn list_tables(
    State(state): State<Arc<AppState>>,
    Query(params): Query<ListTablesQuery>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let namespaces = state
        .catalog
        .list_namespaces(None)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
        })?;

    let mut all_tables = Vec::new();
    let include_schema = params.include_schema.unwrap_or(false);
    let limit = params.limit.unwrap_or(100);

    for ns in namespaces {
        let ns_name = ns.0.join(".");
        
        // Apply namespace filter if provided
        if let Some(ref filter) = params.namespace {
            if !matches_glob(&ns_name, filter) {
                continue;
            }
        }

        let tables = state
            .catalog
            .list_tables(&ns)
            .await
            .unwrap_or_default();

        for table in tables {
            if all_tables.len() >= limit {
                break;
            }

            let mut table_info = json!({
                "namespace": ns_name.clone(),
                "name": table.name.clone(),
                "full_name": format!("{}.{}", ns_name, table.name),
            });

            if include_schema {
                if let Ok(metadata) = state.catalog.load_table(&table).await {
                    if let Some(schema) = get_current_schema(&metadata) {
                        table_info["schema"] = schema_to_ai_format(schema);
                    }
                }
            }

            all_tables.push(table_info);
        }

        if all_tables.len() >= limit {
            break;
        }
    }

    Ok(Json(json!({
        "tables": all_tables,
        "count": all_tables.len(),
        "limit": limit,
        "truncated": all_tables.len() >= limit
    })))
}

/// Get detailed schema for a specific table
pub async fn get_table_schema(
    State(state): State<Arc<AppState>>,
    Path((namespace, table)): Path<(String, String)>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let ns = Namespace::from_str(&namespace);
    let table_id = TableIdentifier::new(ns, table.clone());

    let metadata = state
        .catalog
        .load_table(&table_id)
        .await
        .map_err(|e| {
            (
                StatusCode::NOT_FOUND,
                Json(json!({
                    "error": "Table not found",
                    "details": e.to_string(),
                    "namespace": namespace,
                    "table": table
                })),
            )
        })?;

    let schema = get_current_schema(&metadata).ok_or_else(|| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": "Table has no schema"})),
        )
    })?;

    let schema_info = schema_to_ai_format(schema);
    
    // Generate a natural language summary
    let field_count = schema.fields.len();
    let field_summary: Vec<String> = schema
        .fields
        .iter()
        .take(5)
        .map(|f| format!("{} ({})", f.name, format_iceberg_type(&f.field_type)))
        .collect();
    
    let summary = if field_count <= 5 {
        format!("Table with {} columns: {}", field_count, field_summary.join(", "))
    } else {
        format!(
            "Table with {} columns including: {}, and {} more",
            field_count,
            field_summary.join(", "),
            field_count - 5
        )
    };

    Ok(Json(json!({
        "namespace": namespace,
        "table": table,
        "schema_id": schema.schema_id,
        "summary": summary,
        "fields": schema_info["fields"],
        "field_count": field_count,
        "sql_create": generate_create_table_sql(&namespace, &table, schema)
    })))
}

/// Search the catalog for tables and namespaces
pub async fn search_catalog(
    State(state): State<Arc<AppState>>,
    Query(params): Query<SearchQuery>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let search_term = params.q.to_lowercase();
    let limit = params.limit.unwrap_or(20);

    let namespaces = state
        .catalog
        .list_namespaces(None)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
        })?;

    let mut matching_namespaces = Vec::new();
    let mut matching_tables = Vec::new();

    for ns in namespaces {
        let ns_name = ns.0.join(".");
        
        // Check if namespace matches
        if ns_name.to_lowercase().contains(&search_term) {
            matching_namespaces.push(json!({
                "name": ns_name.clone(),
                "type": "namespace"
            }));
        }

        // Search tables within namespace
        let tables = state
            .catalog
            .list_tables(&ns)
            .await
            .unwrap_or_default();

        for table in tables {
            if table.name.to_lowercase().contains(&search_term) {
                matching_tables.push(json!({
                    "namespace": ns_name.clone(),
                    "name": table.name.clone(),
                    "full_name": format!("{}.{}", ns_name, table.name),
                    "type": "table"
                }));
            }

            if matching_tables.len() >= limit {
                break;
            }
        }

        if matching_tables.len() >= limit {
            break;
        }
    }

    Ok(Json(json!({
        "query": params.q,
        "results": {
            "namespaces": matching_namespaces,
            "tables": matching_tables
        },
        "total_matches": matching_namespaces.len() + matching_tables.len()
    })))
}

/// Get comprehensive table description
pub async fn describe_table(
    State(state): State<Arc<AppState>>,
    Path((namespace, table)): Path<(String, String)>,
) -> Result<Json<TableInfo>, (StatusCode, Json<Value>)> {
    let ns = Namespace::from_str(&namespace);
    let table_id = TableIdentifier::new(ns.clone(), table.clone());

    let metadata = state
        .catalog
        .load_table(&table_id)
        .await
        .map_err(|e| {
            (
                StatusCode::NOT_FOUND,
                Json(json!({
                    "error": "Table not found",
                    "details": e.to_string()
                })),
            )
        })?;

    // Get schema info
    let schema_info = get_current_schema(&metadata).map(|schema| {
        let fields: Vec<FieldInfo> = schema
            .fields
            .iter()
            .map(|f| FieldInfo {
                id: f.id,
                name: f.name.clone(),
                r#type: format_iceberg_type(&f.field_type),
                required: f.required,
                description: f.doc.clone(),
            })
            .collect();

        let summary = format!(
            "{} columns: {}",
            fields.len(),
            fields
                .iter()
                .take(3)
                .map(|f| f.name.clone())
                .collect::<Vec<_>>()
                .join(", ")
        );

        SchemaInfo {
            schema_id: schema.schema_id,
            fields,
            summary,
        }
    });

    // Get partition spec
    let partition_spec = metadata
        .partition_specs
        .first()
        .map(|spec| serde_json::to_value(spec).unwrap_or(json!(null)));

    // Get refs (branches and tags)
    let mut branches = Vec::new();
    let mut tags = Vec::new();
    
    for (name, ref_info) in &metadata.refs {
        match ref_info.ref_type {
            RefType::Branch => branches.push(name.clone()),
            RefType::Tag => tags.push(name.clone()),
        }
    }

    Ok(Json(TableInfo {
        namespace: namespace.clone(),
        name: table.clone(),
        full_name: format!("{}.{}", namespace, table),
        schema: schema_info,
        partition_spec,
        properties: json!(metadata.properties),
        location: Some(metadata.location.clone()),
        current_snapshot_id: metadata.current_snapshot_id,
        branches,
        tags,
    }))
}

/// Generate example SQL queries for a table
pub async fn generate_sql_examples(
    State(state): State<Arc<AppState>>,
    Path((namespace, table)): Path<(String, String)>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let ns = Namespace::from_str(&namespace);
    let table_id = TableIdentifier::new(ns, table.clone());

    let metadata = state
        .catalog
        .load_table(&table_id)
        .await
        .map_err(|e| {
            (
                StatusCode::NOT_FOUND,
                Json(json!({"error": e.to_string()})),
            )
        })?;

    let schema = get_current_schema(&metadata).ok_or_else(|| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": "Table has no schema"})),
        )
    })?;

    let full_table_name = format!("{}.{}", namespace, table);
    let columns: Vec<&str> = schema.fields.iter().map(|f| f.name.as_str()).collect();
    
    // Generate various SQL examples
    let select_all = format!("SELECT * FROM {} LIMIT 100;", full_table_name);
    
    let select_columns = if columns.len() > 3 {
        format!(
            "SELECT {}, {} FROM {};",
            columns[0],
            columns[1],
            full_table_name
        )
    } else {
        format!("SELECT {} FROM {};", columns.join(", "), full_table_name)
    };

    // Find a suitable column for filtering
    let filter_example = schema.fields.iter().find(|f| {
        matches!(
            format_iceberg_type(&f.field_type).as_str(),
            "string" | "int" | "long" | "date" | "timestamp"
        )
    }).map(|f| {
        let filter_value = match format_iceberg_type(&f.field_type).as_str() {
            "string" => format!("'example'"),
            "int" | "long" => "100".to_string(),
            "date" => "'2024-01-01'".to_string(),
            "timestamp" | "timestamptz" => "'2024-01-01 00:00:00'".to_string(),
            _ => "'value'".to_string(),
        };
        format!(
            "SELECT * FROM {} WHERE {} = {};",
            full_table_name, f.name, filter_value
        )
    });

    // Find numeric columns for aggregation
    let numeric_col = schema.fields.iter().find(|f| {
        matches!(
            format_iceberg_type(&f.field_type).as_str(),
            "int" | "long" | "float" | "double" | "decimal"
        )
    });

    let agg_example = numeric_col.map(|col| {
        format!(
            "SELECT COUNT(*), SUM({}), AVG({}) FROM {};",
            col.name, col.name, full_table_name
        )
    });

    // Count query
    let count_query = format!("SELECT COUNT(*) as total_rows FROM {};", full_table_name);

    Ok(Json(json!({
        "table": full_table_name,
        "examples": {
            "select_all": select_all,
            "select_columns": select_columns,
            "filter": filter_example,
            "aggregation": agg_example,
            "count": count_query
        },
        "columns": columns,
        "tips": [
            "Use LIMIT to restrict the number of rows returned",
            "Iceberg tables support time travel using AS OF syntax",
            "You can query specific branches using branch hints"
        ]
    })))
}

// Helper functions

fn matches_glob(text: &str, pattern: &str) -> bool {
    // Simple glob matching: * matches any characters
    if pattern.contains('*') {
        let parts: Vec<&str> = pattern.split('*').collect();
        if parts.len() == 2 {
            let (prefix, suffix) = (parts[0], parts[1]);
            return text.starts_with(prefix) && text.ends_with(suffix);
        }
    }
    text == pattern || text.starts_with(pattern)
}

fn schema_to_ai_format(schema: &penguin_core::schema::Schema) -> Value {
    let fields: Vec<Value> = schema
        .fields
        .iter()
        .map(|f| {
            json!({
                "name": f.name,
                "type": format_iceberg_type(&f.field_type),
                "required": f.required,
                "description": f.doc
            })
        })
        .collect();

    json!({
        "schema_id": schema.schema_id,
        "fields": fields
    })
}

fn format_iceberg_type(t: &penguin_core::schema::IcebergType) -> String {
    use penguin_core::schema::IcebergType;
    
    match t {
        IcebergType::Boolean => "boolean".to_string(),
        IcebergType::Int => "int".to_string(),
        IcebergType::Long => "long".to_string(),
        IcebergType::Float => "float".to_string(),
        IcebergType::Double => "double".to_string(),
        IcebergType::Decimal { precision, scale } => format!("decimal({},{})", precision, scale),
        IcebergType::Date => "date".to_string(),
        IcebergType::Time => "time".to_string(),
        IcebergType::Timestamp => "timestamp".to_string(),
        IcebergType::Timestamptz => "timestamptz".to_string(),
        IcebergType::String => "string".to_string(),
        IcebergType::Uuid => "uuid".to_string(),
        IcebergType::Fixed { length } => format!("fixed({})", length),
        IcebergType::Binary => "binary".to_string(),
        IcebergType::Struct { fields } => {
            let field_strs: Vec<String> = fields
                .iter()
                .map(|f| format!("{}: {}", f.name, format_iceberg_type(&f.field_type)))
                .collect();
            format!("struct<{}>", field_strs.join(", "))
        }
        IcebergType::List { element } => format!("list<{}>", format_iceberg_type(element)),
        IcebergType::Map { key, value } => {
            format!("map<{}, {}>", format_iceberg_type(key), format_iceberg_type(value))
        }
    }
}

fn generate_create_table_sql(namespace: &str, table: &str, schema: &penguin_core::schema::Schema) -> String {
    let columns: Vec<String> = schema
        .fields
        .iter()
        .map(|f| {
            let sql_type = iceberg_to_sql_type(&f.field_type);
            let nullable = if f.required { " NOT NULL" } else { "" };
            format!("    {} {}{}", f.name, sql_type, nullable)
        })
        .collect();

    format!(
        "CREATE TABLE {}.{} (\n{}\n);",
        namespace,
        table,
        columns.join(",\n")
    )
}

fn iceberg_to_sql_type(t: &penguin_core::schema::IcebergType) -> String {
    use penguin_core::schema::IcebergType;
    
    match t {
        IcebergType::Boolean => "BOOLEAN".to_string(),
        IcebergType::Int => "INTEGER".to_string(),
        IcebergType::Long => "BIGINT".to_string(),
        IcebergType::Float => "REAL".to_string(),
        IcebergType::Double => "DOUBLE PRECISION".to_string(),
        IcebergType::Decimal { precision, scale } => format!("DECIMAL({},{})", precision, scale),
        IcebergType::Date => "DATE".to_string(),
        IcebergType::Time => "TIME".to_string(),
        IcebergType::Timestamp => "TIMESTAMP".to_string(),
        IcebergType::Timestamptz => "TIMESTAMP WITH TIME ZONE".to_string(),
        IcebergType::String => "VARCHAR".to_string(),
        IcebergType::Uuid => "UUID".to_string(),
        IcebergType::Fixed { length } => format!("CHAR({})", length),
        IcebergType::Binary => "BYTEA".to_string(),
        IcebergType::Struct { .. } => "JSON".to_string(),
        IcebergType::List { .. } => "JSON".to_string(),
        IcebergType::Map { .. } => "JSON".to_string(),
    }
}

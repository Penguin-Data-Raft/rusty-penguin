//! Conversion utilities between AWS Glue and Iceberg types
//!
//! AWS Glue Data Catalog stores Iceberg tables with specific metadata:
//! - Database parameters contain namespace properties
//! - Table parameters contain Iceberg metadata location
//! - Table type is marked as "ICEBERG"

use std::collections::HashMap;

use aws_sdk_glue::types::{Column, Database, DatabaseInput, StorageDescriptor, Table, TableInput};
use penguin_core::{
    schema::{IcebergType, Schema, SchemaField},
    types::{Namespace, Properties, TableIdentifier},
};

/// Iceberg table type marker in Glue
pub const ICEBERG_TABLE_TYPE: &str = "ICEBERG";

/// Glue parameter key for Iceberg metadata location
pub const METADATA_LOCATION_KEY: &str = "metadata_location";

/// Glue parameter key for previous metadata location
pub const PREVIOUS_METADATA_LOCATION_KEY: &str = "previous_metadata_location";

/// Glue parameter key for table type
pub const TABLE_TYPE_KEY: &str = "table_type";

/// Convert Glue Database to Namespace
pub fn database_to_namespace(database: &Database) -> Namespace {
    Namespace::new(vec![database.name.clone()])
}

/// Convert Glue Database to namespace properties
pub fn database_to_properties(database: &Database) -> Properties {
    database
        .parameters
        .clone()
        .unwrap_or_default()
        .into_iter()
        .collect()
}

/// Convert Namespace to Glue database name
pub fn namespace_to_database_name(namespace: &Namespace) -> String {
    // Glue databases are flat, so we join with underscores for nested namespaces
    namespace.0.join("_")
}

/// Create DatabaseInput for creating/updating a Glue database
pub fn create_database_input(namespace: &Namespace, properties: &Properties) -> DatabaseInput {
    let name = namespace_to_database_name(namespace);

    DatabaseInput::builder()
        .name(name)
        .description(properties.get("comment").cloned().unwrap_or_default())
        .set_parameters(if properties.is_empty() {
            None
        } else {
            Some(properties.clone())
        })
        .build()
        .expect("DatabaseInput build should not fail")
}

/// Convert Glue Table to TableIdentifier
pub fn table_to_identifier(table: &Table, namespace: &Namespace) -> TableIdentifier {
    TableIdentifier::new(namespace.clone(), table.name.clone())
}

/// Check if a Glue table is an Iceberg table
pub fn is_iceberg_table(table: &Table) -> bool {
    table
        .parameters
        .as_ref()
        .and_then(|p| p.get(TABLE_TYPE_KEY))
        .map(|t| t.eq_ignore_ascii_case(ICEBERG_TABLE_TYPE))
        .unwrap_or(false)
}

/// Get metadata location from Glue table
pub fn get_metadata_location(table: &Table) -> Option<&String> {
    table
        .parameters
        .as_ref()
        .and_then(|p| p.get(METADATA_LOCATION_KEY))
}

/// Create TableInput for creating a new Iceberg table in Glue
pub fn create_table_input(
    table_name: &str,
    metadata_location: &str,
    schema: &Schema,
    properties: &Properties,
    warehouse_location: &str,
) -> TableInput {
    let columns = schema_to_glue_columns(schema);

    let mut params: HashMap<String, String> = properties.clone();
    params.insert(TABLE_TYPE_KEY.to_string(), ICEBERG_TABLE_TYPE.to_string());
    params.insert(
        METADATA_LOCATION_KEY.to_string(),
        metadata_location.to_string(),
    );

    let storage_descriptor = StorageDescriptor::builder()
        .set_columns(Some(columns))
        .location(warehouse_location)
        .build();

    TableInput::builder()
        .name(table_name)
        .table_type(ICEBERG_TABLE_TYPE)
        .set_parameters(Some(params))
        .storage_descriptor(storage_descriptor)
        .build()
        .expect("TableInput build should not fail")
}

/// Create TableInput for updating an existing Iceberg table in Glue
pub fn update_table_input(
    table_name: &str,
    new_metadata_location: &str,
    previous_metadata_location: Option<&str>,
    schema: &Schema,
    properties: &Properties,
    warehouse_location: &str,
) -> TableInput {
    let columns = schema_to_glue_columns(schema);

    let mut params: HashMap<String, String> = properties.clone();
    params.insert(TABLE_TYPE_KEY.to_string(), ICEBERG_TABLE_TYPE.to_string());
    params.insert(
        METADATA_LOCATION_KEY.to_string(),
        new_metadata_location.to_string(),
    );

    if let Some(prev) = previous_metadata_location {
        params.insert(PREVIOUS_METADATA_LOCATION_KEY.to_string(), prev.to_string());
    }

    let storage_descriptor = StorageDescriptor::builder()
        .set_columns(Some(columns))
        .location(warehouse_location)
        .build();

    TableInput::builder()
        .name(table_name)
        .table_type(ICEBERG_TABLE_TYPE)
        .set_parameters(Some(params))
        .storage_descriptor(storage_descriptor)
        .build()
        .expect("TableInput build should not fail")
}

/// Convert Iceberg schema to Glue columns
pub fn schema_to_glue_columns(schema: &Schema) -> Vec<Column> {
    schema
        .fields
        .iter()
        .map(|field| {
            Column::builder()
                .name(&field.name)
                .r#type(iceberg_type_to_glue_type(&field.field_type))
                .comment(field.doc.clone().unwrap_or_default())
                .build()
                .expect("Column build should not fail")
        })
        .collect()
}

/// Convert Iceberg type to Glue type string
pub fn iceberg_type_to_glue_type(iceberg_type: &IcebergType) -> String {
    match iceberg_type {
        IcebergType::Boolean => "boolean".to_string(),
        IcebergType::Int => "int".to_string(),
        IcebergType::Long => "bigint".to_string(),
        IcebergType::Float => "float".to_string(),
        IcebergType::Double => "double".to_string(),
        IcebergType::Decimal { precision, scale } => format!("decimal({},{})", precision, scale),
        IcebergType::Date => "date".to_string(),
        IcebergType::Time => "string".to_string(), // Glue doesn't have native time type
        IcebergType::Timestamp => "timestamp".to_string(),
        IcebergType::Timestamptz => "timestamp".to_string(),
        IcebergType::String => "string".to_string(),
        IcebergType::Uuid => "string".to_string(),
        IcebergType::Fixed { length } => format!("binary({})", length),
        IcebergType::Binary => "binary".to_string(),
        IcebergType::Struct { fields } => {
            let field_strs: Vec<String> = fields
                .iter()
                .map(|f| format!("{}:{}", f.name, iceberg_type_to_glue_type(&f.field_type)))
                .collect();
            format!("struct<{}>", field_strs.join(","))
        }
        IcebergType::List { element } => {
            format!("array<{}>", iceberg_type_to_glue_type(element))
        }
        IcebergType::Map { key, value } => {
            format!(
                "map<{},{}>",
                iceberg_type_to_glue_type(key),
                iceberg_type_to_glue_type(value)
            )
        }
    }
}

/// Parse Glue type string to Iceberg type
pub fn glue_type_to_iceberg_type(glue_type: &str) -> IcebergType {
    let lower = glue_type.to_lowercase();
    match lower.as_str() {
        "boolean" => IcebergType::Boolean,
        "tinyint" | "smallint" | "int" | "integer" => IcebergType::Int,
        "bigint" => IcebergType::Long,
        "float" => IcebergType::Float,
        "double" => IcebergType::Double,
        "date" => IcebergType::Date,
        "timestamp" => IcebergType::Timestamp,
        "string" | "varchar" | "char" => IcebergType::String,
        "binary" => IcebergType::Binary,
        s if s.starts_with("decimal") => {
            // Parse decimal(p,s)
            let parts: Vec<&str> = s
                .trim_start_matches("decimal(")
                .trim_end_matches(')')
                .split(',')
                .collect();
            if parts.len() == 2 {
                let precision = parts[0].trim().parse().unwrap_or(38);
                let scale = parts[1].trim().parse().unwrap_or(0);
                IcebergType::Decimal { precision, scale }
            } else {
                IcebergType::Decimal {
                    precision: 38,
                    scale: 0,
                }
            }
        }
        s if s.starts_with("array<") => {
            let inner = s.trim_start_matches("array<").trim_end_matches('>');
            IcebergType::List {
                element: Box::new(glue_type_to_iceberg_type(inner)),
            }
        }
        s if s.starts_with("map<") => {
            // Simple parsing - doesn't handle nested complex types well
            let inner = s.trim_start_matches("map<").trim_end_matches('>');
            let parts: Vec<&str> = inner.splitn(2, ',').collect();
            if parts.len() == 2 {
                IcebergType::Map {
                    key: Box::new(glue_type_to_iceberg_type(parts[0].trim())),
                    value: Box::new(glue_type_to_iceberg_type(parts[1].trim())),
                }
            } else {
                IcebergType::Map {
                    key: Box::new(IcebergType::String),
                    value: Box::new(IcebergType::String),
                }
            }
        }
        _ => IcebergType::String, // Default fallback
    }
}

/// Convert Glue columns to Iceberg schema
pub fn glue_columns_to_schema(columns: &[Column], schema_id: i32) -> Schema {
    let fields: Vec<SchemaField> = columns
        .iter()
        .enumerate()
        .map(|(idx, col)| SchemaField {
            id: idx as i32 + 1,
            name: col.name.clone(),
            required: false, // Glue doesn't track nullability consistently
            field_type: glue_type_to_iceberg_type(col.r#type.as_deref().unwrap_or("string")),
            doc: col.comment.clone(),
        })
        .collect();

    Schema { schema_id, fields, schema_type: None }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_iceberg_type_to_glue() {
        assert_eq!(iceberg_type_to_glue_type(&IcebergType::Boolean), "boolean");
        assert_eq!(iceberg_type_to_glue_type(&IcebergType::Long), "bigint");
        assert_eq!(
            iceberg_type_to_glue_type(&IcebergType::Decimal {
                precision: 10,
                scale: 2
            }),
            "decimal(10,2)"
        );
    }

    #[test]
    fn test_glue_type_to_iceberg() {
        assert!(matches!(
            glue_type_to_iceberg_type("boolean"),
            IcebergType::Boolean
        ));
        assert!(matches!(
            glue_type_to_iceberg_type("bigint"),
            IcebergType::Long
        ));
    }

    #[test]
    fn test_namespace_to_database_name() {
        let ns = Namespace::new(vec!["db".to_string()]);
        assert_eq!(namespace_to_database_name(&ns), "db");

        let nested_ns = Namespace::new(vec!["catalog".to_string(), "schema".to_string()]);
        assert_eq!(namespace_to_database_name(&nested_ns), "catalog_schema");
    }
}

//! Integration tests for penguin-core builder patterns
//!
//! These tests verify the public API of the builder patterns.

use penguin_core::builder::{
    PartitionSpecBuilder, SchemaBuilder, SchemaFieldBuilder, TableMetadataBuilder,
};
use penguin_core::schema::IcebergType;
use std::collections::HashMap;
use uuid::Uuid;

// ============================================================================
// SchemaBuilder Integration Tests
// ============================================================================

#[test]
fn test_schema_builder_basic() {
    let schema = SchemaBuilder::new()
        .with_schema_id(1)
        .add_required_field(1, "id", IcebergType::Long)
        .add_optional_field(2, "name", IcebergType::String)
        .add_optional_field(3, "active", IcebergType::Boolean)
        .build();

    assert_eq!(schema.schema_id, 1);
    assert_eq!(schema.fields.len(), 3);
}

#[test]
fn test_schema_builder_with_field_builder() {
    let schema = SchemaBuilder::new()
        .with_schema_id(1)
        .add_field(
            SchemaFieldBuilder::new(1, "user_id")
                .with_type(IcebergType::Long)
                .required()
                .with_doc("Primary user identifier")
                .build(),
        )
        .add_field(
            SchemaFieldBuilder::new(2, "email")
                .with_type(IcebergType::String)
                .optional()
                .with_doc("User email address")
                .build(),
        )
        .build();

    assert_eq!(schema.fields.len(), 2);
    assert_eq!(
        schema.fields[0].doc.as_deref(),
        Some("Primary user identifier")
    );
}

#[test]
fn test_schema_builder_all_primitive_types() {
    let schema = SchemaBuilder::new()
        .add_optional_field(1, "bool_col", IcebergType::Boolean)
        .add_optional_field(2, "int_col", IcebergType::Int)
        .add_optional_field(3, "long_col", IcebergType::Long)
        .add_optional_field(4, "float_col", IcebergType::Float)
        .add_optional_field(5, "double_col", IcebergType::Double)
        .add_optional_field(6, "date_col", IcebergType::Date)
        .add_optional_field(7, "time_col", IcebergType::Time)
        .add_optional_field(8, "timestamp_col", IcebergType::Timestamp)
        .add_optional_field(9, "timestamptz_col", IcebergType::Timestamptz)
        .add_optional_field(10, "string_col", IcebergType::String)
        .add_optional_field(11, "uuid_col", IcebergType::Uuid)
        .add_optional_field(12, "binary_col", IcebergType::Binary)
        .build();

    assert_eq!(schema.fields.len(), 12);
}

#[test]
fn test_schema_builder_auto_id() {
    let schema = SchemaBuilder::new()
        .add_required_field_auto_id("id", IcebergType::Long)
        .add_optional_field_auto_id("name", IcebergType::String)
        .add_optional_field_auto_id("value", IcebergType::Double)
        .build();

    assert_eq!(schema.fields.len(), 3);
    assert_eq!(schema.fields[0].id, 1);
    assert_eq!(schema.fields[1].id, 2);
    assert_eq!(schema.fields[2].id, 3);
}

// ============================================================================
// PartitionSpecBuilder Integration Tests
// ============================================================================

#[test]
fn test_partition_spec_builder_identity() {
    let spec = PartitionSpecBuilder::new()
        .with_spec_id(0)
        .add_identity(1, "date")
        .add_identity(2, "region")
        .build();

    assert_eq!(spec.spec_id, 0);
    assert_eq!(spec.fields.len(), 2);
}

#[test]
fn test_partition_spec_builder_time_transforms() {
    let spec = PartitionSpecBuilder::new()
        .with_spec_id(1)
        .add_year(1, "ts_year")
        .add_month(2, "ts_month")
        .add_day(3, "ts_day")
        .add_hour(4, "ts_hour")
        .build();

    assert_eq!(spec.fields.len(), 4);
}

#[test]
fn test_partition_spec_builder_bucket_and_truncate() {
    let spec = PartitionSpecBuilder::new()
        .add_bucket(1, "user_bucket", 16)
        .add_truncate(2, "name_prefix", 3)
        .build();

    assert_eq!(spec.fields.len(), 2);
}

#[test]
fn test_partition_spec_unpartitioned() {
    let spec = PartitionSpecBuilder::unpartitioned();

    assert_eq!(spec.spec_id, 0);
    assert!(spec.fields.is_empty());
}

// ============================================================================
// TableMetadataBuilder Integration Tests
// ============================================================================

#[test]
fn test_table_metadata_builder_minimal() {
    let schema = SchemaBuilder::new()
        .add_required_field(1, "id", IcebergType::Long)
        .build();

    let metadata = TableMetadataBuilder::new("s3://bucket/warehouse/db/table")
        .with_schema(schema)
        .build();

    assert_eq!(metadata.location, "s3://bucket/warehouse/db/table");
    assert_eq!(metadata.format_version, 2);
}

#[test]
fn test_table_metadata_builder_full() {
    let schema = SchemaBuilder::new()
        .add_required_field(1, "id", IcebergType::Long)
        .add_optional_field(2, "ts", IcebergType::Timestamp)
        .build();

    let partition_spec = PartitionSpecBuilder::new()
        .add_day(2, "ts_day")
        .build();

    let metadata = TableMetadataBuilder::new("s3://bucket/warehouse/db/events")
        .with_format_version(2)
        .with_uuid(Uuid::parse_str("550e8400-e29b-41d4-a716-446655440000").unwrap())
        .with_schema(schema)
        .with_partition_spec(partition_spec)
        .with_property("write.format.default", "parquet")
        .build();

    assert_eq!(metadata.format_version, 2);
    assert!(metadata.current_schema_id >= 0);
}

#[test]
fn test_table_metadata_builder_with_properties() {
    let schema = SchemaBuilder::new()
        .add_required_field(1, "id", IcebergType::Long)
        .build();

    let mut properties = HashMap::new();
    properties.insert("write.format.default".to_string(), "parquet".to_string());
    properties.insert("write.target-file-size-bytes".to_string(), "536870912".to_string());

    let metadata = TableMetadataBuilder::new("s3://bucket/table")
        .with_schema(schema)
        .with_properties(properties)
        .build();

    assert!(metadata.properties.contains_key("write.format.default"));
}

#[test]
fn test_schema_field_builder() {
    let field = SchemaFieldBuilder::new(1, "test_field")
        .with_type(IcebergType::String)
        .required()
        .with_doc("A test field")
        .build();

    assert_eq!(field.id, 1);
    assert_eq!(field.name, "test_field");
    assert!(field.required);
    assert_eq!(field.doc.as_deref(), Some("A test field"));
}

#[test]
fn test_schema_builder_validated() {
    let result = SchemaBuilder::new()
        .add_required_field(1, "id", IcebergType::Long)
        .build_validated();

    assert!(result.is_ok());
}

#[test]
fn test_schema_builder_validated_empty_fails() {
    let result = SchemaBuilder::new().build_validated();

    assert!(result.is_err());
}

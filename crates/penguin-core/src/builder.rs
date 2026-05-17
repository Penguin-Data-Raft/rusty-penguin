//! Builder patterns for complex Penguin types
//!
//! This module provides fluent builders for constructing complex types
//! like `TableMetadata` and `Schema` with sensible defaults and validation.
//!
//! # Examples
//!
//! ## Building a Schema
//!
//! ```rust
//! use penguin_core::{
//!     builder::{SchemaBuilder, SchemaFieldBuilder},
//!     schema::IcebergType,
//! };
//!
//! let schema = SchemaBuilder::new()
//!     .with_schema_id(1)
//!     .add_field(
//!         SchemaFieldBuilder::new(1, "id")
//!             .with_type(IcebergType::Long)
//!             .required()
//!             .build(),
//!     )
//!     .add_field(
//!         SchemaFieldBuilder::new(2, "name")
//!             .with_type(IcebergType::String)
//!             .optional()
//!             .with_doc("User's name")
//!             .build(),
//!     )
//!     .build();
//! ```
//!
//! ## Building TableMetadata
//!
//! ```rust
//! use penguin_core::{
//!     builder::{SchemaBuilder, TableMetadataBuilder},
//!     schema::IcebergType,
//! };
//!
//! let schema = SchemaBuilder::new()
//!     .with_schema_id(0)
//!     .add_required_field(1, "id", IcebergType::Long)
//!     .add_optional_field(2, "data", IcebergType::String)
//!     .build();
//!
//! let metadata = TableMetadataBuilder::new("s3://bucket/warehouse/db/table")
//!     .with_schema(schema)
//!     .with_property("write.format.default", "parquet")
//!     .build();
//! ```

use std::collections::HashMap;

use uuid::Uuid;

use crate::{
    error::{PenguinError, Result},
    schema::{IcebergType, Schema, SchemaField},
    table::{
        MetadataLogEntry, PartitionField, PartitionSpec, Snapshot, SnapshotLogEntry, SnapshotRef,
        SortOrder, TableMetadata, Transform,
    },
    types::Properties,
};

// ============================================================================
// Schema Field Builder
// ============================================================================

/// Builder for creating `SchemaField` instances.
///
/// Provides a fluent interface for constructing schema fields with
/// sensible defaults.
#[derive(Debug, Clone)]
pub struct SchemaFieldBuilder {
    id: i32,
    name: String,
    required: bool,
    field_type: IcebergType,
    doc: Option<String>,
}

impl SchemaFieldBuilder {
    /// Create a new field builder with the given id and name.
    ///
    /// By default, fields are optional and have type `String`.
    pub fn new(id: i32, name: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
            required: false,
            field_type: IcebergType::String,
            doc: None,
        }
    }

    /// Set the field type.
    pub fn with_type(mut self, field_type: IcebergType) -> Self {
        self.field_type = field_type;
        self
    }

    /// Mark the field as required.
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    /// Mark the field as optional.
    pub fn optional(mut self) -> Self {
        self.required = false;
        self
    }

    /// Set whether the field is required.
    pub fn with_required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    /// Add documentation for this field.
    pub fn with_doc(mut self, doc: impl Into<String>) -> Self {
        self.doc = Some(doc.into());
        self
    }

    /// Build the `SchemaField`.
    pub fn build(self) -> SchemaField {
        SchemaField {
            id: self.id,
            name: self.name,
            required: self.required,
            field_type: self.field_type,
            doc: self.doc,
        }
    }
}

// ============================================================================
// Schema Builder
// ============================================================================

/// Builder for creating `Schema` instances.
///
/// Provides a fluent interface for constructing Iceberg schemas with
/// automatic field ID tracking and validation.
#[derive(Debug, Clone, Default)]
pub struct SchemaBuilder {
    schema_id: i32,
    fields: Vec<SchemaField>,
    next_field_id: i32,
}

impl SchemaBuilder {
    /// Create a new schema builder.
    pub fn new() -> Self {
        Self {
            schema_id: 0,
            fields: Vec::new(),
            next_field_id: 1,
        }
    }

    /// Set the schema ID.
    pub fn with_schema_id(mut self, schema_id: i32) -> Self {
        self.schema_id = schema_id;
        self
    }

    /// Add a pre-built field to the schema.
    pub fn add_field(mut self, field: SchemaField) -> Self {
        // Track the highest field ID seen
        if field.id >= self.next_field_id {
            self.next_field_id = field.id + 1;
        }
        self.fields.push(field);
        self
    }

    /// Add a required field with auto-assigned ID.
    pub fn add_required_field(
        mut self,
        id: i32,
        name: impl Into<String>,
        field_type: IcebergType,
    ) -> Self {
        self.fields.push(SchemaField {
            id,
            name: name.into(),
            required: true,
            field_type,
            doc: None,
        });
        if id >= self.next_field_id {
            self.next_field_id = id + 1;
        }
        self
    }

    /// Add an optional field.
    pub fn add_optional_field(
        mut self,
        id: i32,
        name: impl Into<String>,
        field_type: IcebergType,
    ) -> Self {
        self.fields.push(SchemaField {
            id,
            name: name.into(),
            required: false,
            field_type,
            doc: None,
        });
        if id >= self.next_field_id {
            self.next_field_id = id + 1;
        }
        self
    }

    /// Add a required field with auto-generated ID.
    pub fn add_required_field_auto_id(
        mut self,
        name: impl Into<String>,
        field_type: IcebergType,
    ) -> Self {
        let id = self.next_field_id;
        self.next_field_id += 1;
        self.fields.push(SchemaField {
            id,
            name: name.into(),
            required: true,
            field_type,
            doc: None,
        });
        self
    }

    /// Add an optional field with auto-generated ID.
    pub fn add_optional_field_auto_id(
        mut self,
        name: impl Into<String>,
        field_type: IcebergType,
    ) -> Self {
        let id = self.next_field_id;
        self.next_field_id += 1;
        self.fields.push(SchemaField {
            id,
            name: name.into(),
            required: false,
            field_type,
            doc: None,
        });
        self
    }

    /// Build the `Schema`.
    pub fn build(self) -> Schema {
        Schema {
            schema_id: self.schema_id,
            fields: self.fields,
            schema_type: None,
        }
    }

    /// Build the `Schema` with validation.
    ///
    /// Returns an error if:
    /// - The schema has no fields
    /// - Field IDs are duplicated
    pub fn build_validated(self) -> Result<Schema> {
        if self.fields.is_empty() {
            return Err(PenguinError::Schema(
                "Schema must have at least one field".to_string(),
            ));
        }

        // Check for duplicate field IDs
        let mut seen_ids = std::collections::HashSet::new();
        for field in &self.fields {
            if !seen_ids.insert(field.id) {
                return Err(PenguinError::Schema(format!(
                    "Duplicate field ID: {}",
                    field.id
                )));
            }
        }

        Ok(Schema {
            schema_id: self.schema_id,
            fields: self.fields,
            schema_type: None,
        })
    }
}

// ============================================================================
// Partition Spec Builder
// ============================================================================

/// Builder for creating `PartitionSpec` instances.
#[derive(Debug, Clone, Default)]
pub struct PartitionSpecBuilder {
    spec_id: i32,
    fields: Vec<PartitionField>,
    next_field_id: i32,
}

impl PartitionSpecBuilder {
    /// Create a new partition spec builder.
    pub fn new() -> Self {
        Self {
            spec_id: 0,
            fields: Vec::new(),
            next_field_id: 1000, // Partition field IDs typically start at 1000
        }
    }

    /// Set the spec ID.
    pub fn with_spec_id(mut self, spec_id: i32) -> Self {
        self.spec_id = spec_id;
        self
    }

    /// Add an identity partition on a source column.
    pub fn add_identity(mut self, source_id: i32, name: impl Into<String>) -> Self {
        let field_id = self.next_field_id;
        self.next_field_id += 1;
        self.fields.push(PartitionField {
            source_id,
            field_id,
            name: name.into(),
            transform: Transform::Identity,
        });
        self
    }

    /// Add a bucket partition on a source column.
    pub fn add_bucket(mut self, source_id: i32, name: impl Into<String>, num_buckets: i32) -> Self {
        let field_id = self.next_field_id;
        self.next_field_id += 1;
        self.fields.push(PartitionField {
            source_id,
            field_id,
            name: name.into(),
            transform: Transform::Bucket { n: num_buckets },
        });
        self
    }

    /// Add a truncate partition on a source column.
    pub fn add_truncate(mut self, source_id: i32, name: impl Into<String>, width: i32) -> Self {
        let field_id = self.next_field_id;
        self.next_field_id += 1;
        self.fields.push(PartitionField {
            source_id,
            field_id,
            name: name.into(),
            transform: Transform::Truncate { width },
        });
        self
    }

    /// Add a year partition on a date/timestamp column.
    pub fn add_year(mut self, source_id: i32, name: impl Into<String>) -> Self {
        let field_id = self.next_field_id;
        self.next_field_id += 1;
        self.fields.push(PartitionField {
            source_id,
            field_id,
            name: name.into(),
            transform: Transform::Year,
        });
        self
    }

    /// Add a month partition on a date/timestamp column.
    pub fn add_month(mut self, source_id: i32, name: impl Into<String>) -> Self {
        let field_id = self.next_field_id;
        self.next_field_id += 1;
        self.fields.push(PartitionField {
            source_id,
            field_id,
            name: name.into(),
            transform: Transform::Month,
        });
        self
    }

    /// Add a day partition on a date/timestamp column.
    pub fn add_day(mut self, source_id: i32, name: impl Into<String>) -> Self {
        let field_id = self.next_field_id;
        self.next_field_id += 1;
        self.fields.push(PartitionField {
            source_id,
            field_id,
            name: name.into(),
            transform: Transform::Day,
        });
        self
    }

    /// Add an hour partition on a timestamp column.
    pub fn add_hour(mut self, source_id: i32, name: impl Into<String>) -> Self {
        let field_id = self.next_field_id;
        self.next_field_id += 1;
        self.fields.push(PartitionField {
            source_id,
            field_id,
            name: name.into(),
            transform: Transform::Hour,
        });
        self
    }

    /// Build the `PartitionSpec`.
    pub fn build(self) -> PartitionSpec {
        PartitionSpec {
            spec_id: self.spec_id,
            fields: self.fields,
        }
    }

    /// Build an unpartitioned spec (empty fields).
    pub fn unpartitioned() -> PartitionSpec {
        PartitionSpec {
            spec_id: 0,
            fields: Vec::new(),
        }
    }
}

// ============================================================================
// Table Metadata Builder
// ============================================================================

/// Builder for creating `TableMetadata` instances.
///
/// Provides a fluent interface for constructing Iceberg table metadata
/// with sensible defaults for a new table.
#[derive(Debug, Clone)]
pub struct TableMetadataBuilder {
    format_version: i32,
    table_uuid: Uuid,
    location: String,
    last_sequence_number: i64,
    last_updated_ms: i64,
    last_column_id: i32,
    schemas: Vec<Schema>,
    current_schema_id: i32,
    partition_specs: Vec<PartitionSpec>,
    default_spec_id: i32,
    last_partition_id: i32,
    properties: Properties,
    current_snapshot_id: Option<i64>,
    snapshots: Vec<Snapshot>,
    snapshot_log: Vec<SnapshotLogEntry>,
    metadata_log: Vec<MetadataLogEntry>,
    sort_orders: Vec<SortOrder>,
    default_sort_order_id: i32,
    refs: HashMap<String, SnapshotRef>,
}

impl TableMetadataBuilder {
    /// Create a new table metadata builder with the given location.
    ///
    /// Initializes with sensible defaults for a new Iceberg table:
    /// - Format version 2
    /// - New random UUID
    /// - Current timestamp
    /// - Empty schema (must be added)
    /// - Unpartitioned spec
    /// - Unsorted
    pub fn new(location: impl Into<String>) -> Self {
        let now_ms = chrono::Utc::now().timestamp_millis();

        Self {
            format_version: 2,
            table_uuid: Uuid::new_v4(),
            location: location.into(),
            last_sequence_number: 0,
            last_updated_ms: now_ms,
            last_column_id: 0,
            schemas: Vec::new(),
            current_schema_id: 0,
            partition_specs: vec![PartitionSpecBuilder::unpartitioned()],
            default_spec_id: 0,
            last_partition_id: 0,
            properties: HashMap::new(),
            current_snapshot_id: None,
            snapshots: Vec::new(),
            snapshot_log: Vec::new(),
            metadata_log: Vec::new(),
            sort_orders: vec![SortOrder {
                order_id: 0,
                fields: Vec::new(),
            }],
            default_sort_order_id: 0,
            refs: HashMap::new(),
        }
    }

    /// Set the format version (1 or 2).
    pub fn with_format_version(mut self, version: i32) -> Self {
        self.format_version = version;
        self
    }

    /// Set a specific table UUID.
    pub fn with_uuid(mut self, uuid: Uuid) -> Self {
        self.table_uuid = uuid;
        self
    }

    /// Set the table location.
    pub fn with_location(mut self, location: impl Into<String>) -> Self {
        self.location = location.into();
        self
    }

    /// Set the current schema for the table.
    ///
    /// This adds the schema to the schemas list and sets it as current.
    pub fn with_schema(mut self, schema: Schema) -> Self {
        // Track the highest column ID from the schema
        for field in &schema.fields {
            if field.id > self.last_column_id {
                self.last_column_id = field.id;
            }
        }
        self.current_schema_id = schema.schema_id;
        self.schemas.push(schema);
        self
    }

    /// Add an additional schema (for schema evolution).
    pub fn add_schema(mut self, schema: Schema) -> Self {
        for field in &schema.fields {
            if field.id > self.last_column_id {
                self.last_column_id = field.id;
            }
        }
        self.schemas.push(schema);
        self
    }

    /// Set the current schema ID.
    pub fn with_current_schema_id(mut self, schema_id: i32) -> Self {
        self.current_schema_id = schema_id;
        self
    }

    /// Set the partition spec for the table.
    pub fn with_partition_spec(mut self, spec: PartitionSpec) -> Self {
        // Track the highest partition field ID
        for field in &spec.fields {
            if field.field_id > self.last_partition_id {
                self.last_partition_id = field.field_id;
            }
        }
        self.default_spec_id = spec.spec_id;
        self.partition_specs = vec![spec];
        self
    }

    /// Add an additional partition spec (for partition evolution).
    pub fn add_partition_spec(mut self, spec: PartitionSpec) -> Self {
        for field in &spec.fields {
            if field.field_id > self.last_partition_id {
                self.last_partition_id = field.field_id;
            }
        }
        self.partition_specs.push(spec);
        self
    }

    /// Set a single table property.
    pub fn with_property(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.properties.insert(key.into(), value.into());
        self
    }

    /// Set multiple table properties.
    pub fn with_properties(mut self, properties: Properties) -> Self {
        self.properties.extend(properties);
        self
    }

    /// Set the sort order for the table.
    pub fn with_sort_order(mut self, sort_order: SortOrder) -> Self {
        self.default_sort_order_id = sort_order.order_id;
        self.sort_orders = vec![sort_order];
        self
    }

    /// Add a snapshot to the table.
    pub fn add_snapshot(mut self, snapshot: Snapshot) -> Self {
        self.snapshots.push(snapshot);
        self
    }

    /// Set the current snapshot ID.
    pub fn with_current_snapshot_id(mut self, snapshot_id: i64) -> Self {
        self.current_snapshot_id = Some(snapshot_id);
        self
    }

    /// Add a branch reference.
    pub fn add_branch(mut self, name: impl Into<String>, snapshot_id: i64) -> Self {
        self.refs
            .insert(name.into(), SnapshotRef::branch(snapshot_id));
        self
    }

    /// Add a tag reference.
    pub fn add_tag(mut self, name: impl Into<String>, snapshot_id: i64) -> Self {
        self.refs.insert(name.into(), SnapshotRef::tag(snapshot_id));
        self
    }

    /// Set the last updated timestamp (milliseconds since epoch).
    pub fn with_last_updated_ms(mut self, timestamp_ms: i64) -> Self {
        self.last_updated_ms = timestamp_ms;
        self
    }

    /// Set the last sequence number.
    pub fn with_last_sequence_number(mut self, seq: i64) -> Self {
        self.last_sequence_number = seq;
        self
    }

    /// Build the `TableMetadata`.
    pub fn build(self) -> TableMetadata {
        TableMetadata {
            format_version: self.format_version,
            table_uuid: self.table_uuid,
            location: self.location,
            last_sequence_number: self.last_sequence_number,
            last_updated_ms: self.last_updated_ms,
            last_column_id: self.last_column_id,
            schemas: self.schemas,
            current_schema_id: self.current_schema_id,
            partition_specs: self.partition_specs,
            default_spec_id: self.default_spec_id,
            last_partition_id: self.last_partition_id,
            properties: self.properties,
            current_snapshot_id: self.current_snapshot_id,
            snapshots: self.snapshots,
            snapshot_log: self.snapshot_log,
            metadata_log: self.metadata_log,
            sort_orders: self.sort_orders,
            default_sort_order_id: self.default_sort_order_id,
            refs: self.refs,
        }
    }

    /// Build the `TableMetadata` with validation.
    ///
    /// Returns an error if:
    /// - No schemas are defined
    /// - Current schema ID doesn't match any schema
    /// - Format version is invalid
    pub fn build_validated(self) -> Result<TableMetadata> {
        // Validate format version
        if self.format_version < 1 || self.format_version > 2 {
            return Err(PenguinError::InvalidMetadata(format!(
                "Invalid format version: {}. Must be 1 or 2.",
                self.format_version
            )));
        }

        // Validate schemas
        if self.schemas.is_empty() {
            return Err(PenguinError::InvalidMetadata(
                "Table must have at least one schema".to_string(),
            ));
        }

        // Validate current schema exists
        if !self
            .schemas
            .iter()
            .any(|s| s.schema_id == self.current_schema_id)
        {
            return Err(PenguinError::InvalidMetadata(format!(
                "Current schema ID {} not found in schemas",
                self.current_schema_id
            )));
        }

        // Validate partition spec exists
        if !self
            .partition_specs
            .iter()
            .any(|p| p.spec_id == self.default_spec_id)
        {
            return Err(PenguinError::InvalidMetadata(format!(
                "Default partition spec ID {} not found in partition specs",
                self.default_spec_id
            )));
        }

        Ok(self.build())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_schema_field_builder() {
        let field = SchemaFieldBuilder::new(1, "user_id")
            .with_type(IcebergType::Long)
            .required()
            .with_doc("Primary key")
            .build();

        assert_eq!(field.id, 1);
        assert_eq!(field.name, "user_id");
        assert!(field.required);
        assert!(matches!(field.field_type, IcebergType::Long));
        assert_eq!(field.doc, Some("Primary key".to_string()));
    }

    #[test]
    fn test_schema_builder() {
        let schema = SchemaBuilder::new()
            .with_schema_id(1)
            .add_required_field(1, "id", IcebergType::Long)
            .add_optional_field(2, "name", IcebergType::String)
            .add_field(
                SchemaFieldBuilder::new(3, "email")
                    .with_type(IcebergType::String)
                    .optional()
                    .with_doc("Email address")
                    .build(),
            )
            .build();

        assert_eq!(schema.schema_id, 1);
        assert_eq!(schema.fields.len(), 3);
        assert!(schema.fields[0].required);
        assert!(!schema.fields[1].required);
    }

    #[test]
    fn test_schema_builder_auto_id() {
        let schema = SchemaBuilder::new()
            .add_required_field_auto_id("id", IcebergType::Long)
            .add_optional_field_auto_id("name", IcebergType::String)
            .build();

        assert_eq!(schema.fields[0].id, 1);
        assert_eq!(schema.fields[1].id, 2);
    }

    #[test]
    fn test_schema_builder_validation() {
        let result = SchemaBuilder::new().build_validated();
        assert!(result.is_err());

        let result = SchemaBuilder::new()
            .add_required_field(1, "id", IcebergType::Long)
            .add_required_field(1, "duplicate", IcebergType::String) // Duplicate ID
            .build_validated();
        assert!(result.is_err());
    }

    #[test]
    fn test_partition_spec_builder() {
        let spec = PartitionSpecBuilder::new()
            .with_spec_id(1)
            .add_day(3, "event_date_day")
            .add_bucket(1, "user_bucket", 16)
            .build();

        assert_eq!(spec.spec_id, 1);
        assert_eq!(spec.fields.len(), 2);
        assert!(matches!(spec.fields[0].transform, Transform::Day));
        assert!(matches!(
            spec.fields[1].transform,
            Transform::Bucket { n: 16 }
        ));
    }

    #[test]
    fn test_table_metadata_builder() {
        let schema = SchemaBuilder::new()
            .with_schema_id(0)
            .add_required_field(1, "id", IcebergType::Long)
            .add_optional_field(2, "data", IcebergType::String)
            .build();

        let partition_spec = PartitionSpecBuilder::new()
            .add_bucket(1, "id_bucket", 16)
            .build();

        let metadata = TableMetadataBuilder::new("s3://bucket/warehouse/db/test_table")
            .with_format_version(2)
            .with_schema(schema)
            .with_partition_spec(partition_spec)
            .with_property("write.format.default", "parquet")
            .with_property("commit.retry.num-retries", "3")
            .build();

        assert_eq!(metadata.format_version, 2);
        assert_eq!(metadata.location, "s3://bucket/warehouse/db/test_table");
        assert_eq!(metadata.schemas.len(), 1);
        assert_eq!(metadata.last_column_id, 2);
        assert_eq!(metadata.properties.len(), 2);
    }

    #[test]
    fn test_table_metadata_builder_validation() {
        // Missing schema
        let result = TableMetadataBuilder::new("s3://bucket/table").build_validated();
        assert!(result.is_err());

        // Invalid format version
        let schema = SchemaBuilder::new()
            .add_required_field(1, "id", IcebergType::Long)
            .build();

        let result = TableMetadataBuilder::new("s3://bucket/table")
            .with_format_version(3)
            .with_schema(schema)
            .build_validated();
        assert!(result.is_err());
    }

    #[test]
    fn test_table_metadata_with_refs() {
        let schema = SchemaBuilder::new()
            .add_required_field(1, "id", IcebergType::Long)
            .build();

        let metadata = TableMetadataBuilder::new("s3://bucket/table")
            .with_schema(schema)
            .add_branch("main", 123456789)
            .add_tag("v1.0", 123456789)
            .build();

        assert!(metadata.refs.contains_key("main"));
        assert!(metadata.refs.contains_key("v1.0"));
    }
}

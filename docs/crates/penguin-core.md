# penguin-core

Core types and utilities for Penguin Iceberg implementation.

## Overview

`penguin-core` provides the foundational types, traits, and utilities used across all Penguin crates. It defines the core Iceberg data structures without any I/O or network dependencies.

## Features

- **Iceberg Schema Types**: Complete schema representation with Arrow conversion
- **Table Metadata**: Snapshots, partitions, sort orders, refs
- **Builder Patterns**: Ergonomic APIs for constructing complex types
- **Error Handling**: Unified error types used throughout Penguin

## Key Types

### Schema Types

```rust
use penguin_core::schema::{Schema, SchemaField, IcebergType};

// Iceberg primitive types
IcebergType::Boolean
IcebergType::Int
IcebergType::Long
IcebergType::Float
IcebergType::Double
IcebergType::Decimal { precision, scale }
IcebergType::Date
IcebergType::Time
IcebergType::Timestamp
IcebergType::String
IcebergType::Binary
IcebergType::Uuid

// Complex types
IcebergType::List { element }
IcebergType::Map { key, value }
IcebergType::Struct { fields }
```

### Table Metadata

```rust
use penguin_core::table::{TableMetadata, Snapshot, SnapshotRef, RefType};

// Snapshot references (branches and tags)
let branch = SnapshotRef::branch(snapshot_id);
let tag = SnapshotRef::tag(snapshot_id);

// With retention policy
let branch = SnapshotRef::branch_with_retention(
    snapshot_id,
    Some(10),          // min_snapshots_to_keep
    Some(86400000),    // max_snapshot_age_ms
    Some(604800000),   // max_ref_age_ms
);
```

## Builders

### SchemaBuilder

Build Iceberg schemas with automatic field ID tracking:

```rust
use penguin_core::builder::SchemaBuilder;
use penguin_core::schema::IcebergType;

let schema = SchemaBuilder::new()
    .add_required_field(1, "id", IcebergType::Long)
    .add_optional_field(2, "name", IcebergType::String)
    .add_required_field(3, "created_at", IcebergType::Timestamp)
    .build();
```

### TableMetadataBuilder

Build complete table metadata:

```rust
use penguin_core::builder::{TableMetadataBuilder, SchemaBuilder};
use penguin_core::schema::IcebergType;

let schema = SchemaBuilder::new()
    .add_required_field(1, "id", IcebergType::Long)
    .add_optional_field(2, "name", IcebergType::String)
    .build();

let metadata = TableMetadataBuilder::new("s3://bucket/warehouse/db/table")
    .with_schema(schema)
    .with_format_version(2)
    .build();
```

### PartitionSpecBuilder

Build partition specifications:

```rust
use penguin_core::builder::PartitionSpecBuilder;

let partition_spec = PartitionSpecBuilder::new()
    .add_identity_partition(1, "region")
    .add_year_partition(2, "created_at")
    .add_month_partition(3, "created_at")
    .add_bucket_partition(4, "id", 16)
    .build();
```

## Error Handling

```rust
use penguin_core::{PenguinError, Result};

fn process_table() -> Result<()> {
    // Operations that may fail return Result<T, PenguinError>
    Ok(())
}
```

## Arrow Conversion

Schemas can be converted to/from Apache Arrow format:

```rust
use penguin_core::schema::Schema;
use arrow::datatypes::Schema as ArrowSchema;

// Convert Iceberg schema to Arrow
let arrow_schema: ArrowSchema = iceberg_schema.into();

// Convert Arrow schema to Iceberg
let iceberg_schema: Schema = arrow_schema.into();
```

## Usage

Add to your `Cargo.toml`:

```toml
[dependencies]
penguin-core = { path = "../penguin-core" }
```

## Design Philosophy

- **Zero I/O**: No network or filesystem operations
- **Type Safety**: Leverage Rust's type system for correctness
- **Ergonomic APIs**: Builder patterns for complex construction
- **Iceberg Compliant**: Follow Apache Iceberg specification

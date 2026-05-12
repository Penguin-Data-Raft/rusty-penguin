# penguin-catalog

Iceberg catalog implementation with pluggable backends.

## Overview

`penguin-catalog` provides the catalog interface and implementations for managing Iceberg tables, namespaces, and metadata. It supports multiple catalog backends and state store options for branch/tag persistence.

## Architecture

```
┌─────────────────────────────────────────────────────────────────┐
│                    IcebergCatalog (trait)                       │
│  NamespaceCatalog + TableCatalog + RefCatalog + MergeCatalog   │
└─────────────────────────────────────────────────────────────────┘
                               │
        ┌──────────────────────┼──────────────────────┐
        │                      │                      │
        ▼                      ▼                      ▼
┌───────────────┐    ┌─────────────────┐    ┌───────────────┐
│ MemoryCatalog │    │   GlueCatalog   │    │  RESTCatalog  │
│ (Development) │    │   (AWS Prod)    │    │  (External)   │
└───────────────┘    └─────────────────┘    └───────────────┘
                               │
                               ▼
              ┌────────────────────────────────────────┐
              │            StateStore (trait)          │
              │  Memory | SQL | DynamoDB | CosmosDB   │
              │         | ObjectStorage | Iceberg     │
              └────────────────────────────────────────┘
```

## Catalog Traits

The catalog interface is split into focused traits:

### NamespaceCatalog

```rust
#[async_trait]
pub trait NamespaceCatalog {
    async fn create_namespace(&self, namespace: &str, properties: HashMap<String, String>) -> Result<()>;
    async fn list_namespaces(&self) -> Result<Vec<String>>;
    async fn namespace_exists(&self, namespace: &str) -> Result<bool>;
    async fn drop_namespace(&self, namespace: &str) -> Result<()>;
    async fn get_namespace_properties(&self, namespace: &str) -> Result<HashMap<String, String>>;
}
```

### TableCatalog

```rust
#[async_trait]
pub trait TableCatalog {
    async fn create_table(&self, namespace: &str, name: &str, metadata: TableMetadata) -> Result<()>;
    async fn load_table(&self, namespace: &str, name: &str) -> Result<TableMetadata>;
    async fn table_exists(&self, namespace: &str, name: &str) -> Result<bool>;
    async fn list_tables(&self, namespace: &str) -> Result<Vec<String>>;
    async fn drop_table(&self, namespace: &str, name: &str) -> Result<()>;
    async fn rename_table(&self, from: TableIdentifier, to: TableIdentifier) -> Result<()>;
}
```

### RefCatalog

```rust
#[async_trait]
pub trait RefCatalog {
    async fn create_branch(&self, table: &TableIdentifier, branch: &str, snapshot_id: i64) -> Result<SnapshotRef>;
    async fn create_tag(&self, table: &TableIdentifier, tag: &str, snapshot_id: i64) -> Result<SnapshotRef>;
    async fn list_refs(&self, table: &TableIdentifier) -> Result<HashMap<String, SnapshotRef>>;
    async fn get_ref(&self, table: &TableIdentifier, ref_name: &str) -> Result<SnapshotRef>;
    async fn delete_ref(&self, table: &TableIdentifier, ref_name: &str) -> Result<()>;
    async fn fast_forward_branch(&self, table: &TableIdentifier, branch: &str, to_snapshot: i64) -> Result<()>;
}
```

### MergeCatalog

```rust
#[async_trait]
pub trait MergeCatalog {
    async fn merge_branch(&self, table: &TableIdentifier, source: &str, target: &str, strategy: MergeStrategy) -> Result<MergeResult>;
    async fn cherry_pick(&self, table: &TableIdentifier, branch: &str, snapshot_id: i64) -> Result<()>;
}
```

## Catalog Implementations

### MemoryCatalog

In-memory catalog for development and testing:

```rust
use penguin_catalog::memory::MemoryCatalog;

let catalog = MemoryCatalog::new();

// Create namespace
catalog.create_namespace("analytics", HashMap::new()).await?;

// Create table
catalog.create_table("analytics", "events", metadata).await?;
```

### GlueCatalog

AWS Glue Data Catalog integration:

```rust
use penguin_catalog::glue::GlueCatalog;

let catalog = GlueCatalog::new(
    "us-east-1",
    "s3://bucket/warehouse",
    state_store,
).await?;
```

### RESTCatalog

Connect to external Iceberg REST catalogs:

```rust
use penguin_catalog::rest::RestCatalog;

let catalog = RestCatalog::new(
    "https://catalog.example.com",
    Some("bearer-token"),
).await?;
```

## State Store

The StateStore abstracts persistence for branch/tag metadata:

### Configuration

```rust
use penguin_catalog::state::{StateStoreConfig, StateStoreFactory};

// From configuration
let config = StateStoreConfig::DynamoDB {
    region: "us-east-1".to_string(),
    table_name: Some("penguin-refs".to_string()),
};

let store = StateStoreFactory::create(config).await?;
```

### Available Backends

| Backend | Use Case | Persistence |
|---------|----------|-------------|
| `Memory` | Development/testing | ❌ |
| `SQL` | Self-hosted (PostgreSQL, MySQL) | ✅ |
| `DynamoDB` | AWS production | ✅ |
| `CosmosDB` | Azure production | ✅ |
| `ObjectStorage` | Serverless (S3/GCS/Azure) | ✅ |
| `Iceberg` | Iceberg-native state | ✅ |

### StateStore Trait

```rust
#[async_trait]
pub trait StateStore: Send + Sync {
    async fn get_table_state(&self, namespace: &str, table: &str) -> Result<Option<TableState>>;
    async fn save_table_state(&self, state: &TableState) -> Result<()>;
    async fn get_namespace_state(&self, namespace: &str) -> Result<Option<NamespaceState>>;
    async fn save_namespace_state(&self, state: &NamespaceState) -> Result<()>;
    async fn list_namespaces(&self) -> Result<Vec<String>>;
    async fn list_tables(&self, namespace: &str) -> Result<Vec<String>>;
    fn store_type(&self) -> &str;
}
```

## Table Discovery

Automatically discover Iceberg tables from storage:

```rust
use penguin_catalog::discovery::TableDiscoveryService;

let discovery = TableDiscoveryService::new(file_io, "s3://bucket/warehouse");

// Discover all tables
let tables = discovery.discover_tables().await?;

// Sync with catalog
let result = discovery.sync_catalog(&catalog).await?;
println!("Found {} new tables", result.new_tables.len());
```

## Garbage Collection

Clean up soft-deleted tables and orphaned files:

```rust
use penguin_catalog::gc::{GarbageCollector, GarbageCollectionConfig};

let config = GarbageCollectionConfig {
    retention_days: 7,
    dry_run: false,
};

let gc = GarbageCollector::new(catalog, file_io, config);
let result = gc.run().await?;

println!("Purged {} tables, cleaned {} files", 
    result.purged_tables, result.cleaned_files);
```

## Operations Modules

High-level operation helpers:

```rust
use penguin_catalog::operations::{
    BranchOperations,
    MergeOperations,
    NamespaceOperations,
    TableOperations,
};

// Branch operations with validation
BranchOperations::create_branch_from_main(&catalog, table, "feature").await?;

// Safe merge with conflict detection
MergeOperations::merge_with_validation(&catalog, table, "feature", "main").await?;
```

## Usage

Add to your `Cargo.toml`:

```toml
[dependencies]
penguin-catalog = { path = "../penguin-catalog" }
```

## Related Documentation

- [Catalog Configuration](../configuration/CATALOGS.md)
- [State Store Options](../configuration/STATE_STORE.md)
- [Branching & Tagging](../features/BRANCHING.md)

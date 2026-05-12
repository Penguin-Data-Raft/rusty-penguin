# penguin-storage

Storage layer for Iceberg data files.

## Overview

`penguin-storage` handles reading and writing Iceberg data files, including Parquet files, manifest files, and metadata files. It provides a unified interface across local filesystem, S3, GCS, and Azure Blob Storage.

## Features

- **Multi-Cloud Support**: S3, GCS, Azure Blob, local filesystem
- **Parquet I/O**: Read and write Parquet files with compression
- **Manifest Handling**: Parse and create Iceberg manifest files
- **Builder Patterns**: Ergonomic configuration APIs

## FileIO

The `FileIO` abstraction provides unified storage access:

```rust
use penguin_storage::{FileIO, FileIOConfig};

// From URL (auto-detects backend)
let file_io = FileIO::from_url("s3://my-bucket/warehouse")?;

// Read a file
let bytes = file_io.read("s3://my-bucket/warehouse/table/metadata/v1.metadata.json").await?;

// Write a file
file_io.write("s3://my-bucket/warehouse/table/data/file.parquet", data).await?;

// List files
let files = file_io.list("s3://my-bucket/warehouse/table/data/").await?;

// Check existence
let exists = file_io.exists("s3://my-bucket/warehouse/table/metadata/v1.metadata.json").await?;
```

## FileIOBuilder

Configure storage with fine-grained control:

### S3

```rust
use penguin_storage::FileIOBuilder;

let file_io = FileIOBuilder::s3("my-bucket", "us-east-1")
    .with_access_key("AKIA...")
    .with_secret_key("...")
    .build()?;

// For MinIO or S3-compatible
let file_io = FileIOBuilder::s3("my-bucket", "us-east-1")
    .with_endpoint("http://localhost:9000")
    .with_path_style_access(true)
    .with_access_key("minioadmin")
    .with_secret_key("minioadmin")
    .build()?;
```

### GCS

```rust
let file_io = FileIOBuilder::gcs("my-bucket")
    .with_service_account_key("/path/to/key.json")
    .build()?;
```

### Azure Blob

```rust
let file_io = FileIOBuilder::azure("my-account", "my-container")
    .with_access_key("...")
    .build()?;

// ADLS Gen2
let file_io = FileIOBuilder::azure("my-account", "my-container")
    .with_adls_gen2(true)
    .build()?;
```

### Local Filesystem

```rust
let file_io = FileIOBuilder::local("/var/lib/penguin/warehouse")
    .build()?;
```

## Parquet Reading

Read Parquet files with projection and filtering:

```rust
use penguin_storage::ParquetReaderBuilder;

let reader = ParquetReaderBuilder::new(file_io, "s3://bucket/data/file.parquet")
    .with_columns(vec!["id", "name", "created_at"])
    .with_batch_size(8192)
    .build()
    .await?;

// Read as Arrow RecordBatches
while let Some(batch) = reader.next().await? {
    println!("Read {} rows", batch.num_rows());
}
```

## Parquet Writing

Write Parquet files with compression:

```rust
use penguin_storage::ParquetWriterBuilder;
use parquet::basic::Compression;

let writer = ParquetWriterBuilder::new(file_io, "s3://bucket/data/file.parquet", schema)
    .with_compression(Compression::ZSTD(Default::default()))
    .with_row_group_size(1_000_000)
    .with_data_page_size(1024 * 1024)
    .build()?;

// Write RecordBatches
writer.write(&batch).await?;
writer.close().await?;
```

## Manifest Files

Parse Iceberg manifest files:

```rust
use penguin_storage::manifest::{ManifestFile, ManifestEntry};

// Read manifest list
let manifest_list = file_io.read_manifest_list(manifest_list_path).await?;

// Read individual manifest
let manifest = file_io.read_manifest(manifest_path).await?;

for entry in manifest.entries() {
    println!("Data file: {} ({} records)", 
        entry.data_file.file_path, 
        entry.data_file.record_count);
}
```

## Metadata Files

Read and write Iceberg metadata:

```rust
use penguin_storage::io::MetadataIO;

// Read table metadata
let metadata = file_io.read_table_metadata(metadata_path).await?;

// Write table metadata
file_io.write_table_metadata(metadata_path, &metadata).await?;
```

## Supported URL Schemes

| Scheme | Backend | Example |
|--------|---------|---------|
| `file://` | Local | `file:///var/lib/warehouse` |
| `/path` | Local | `/var/lib/warehouse` |
| `s3://` | AWS S3 | `s3://bucket/warehouse` |
| `s3a://` | AWS S3 (Hadoop) | `s3a://bucket/warehouse` |
| `gs://` | Google Cloud Storage | `gs://bucket/warehouse` |
| `az://` | Azure Blob | `az://container/warehouse` |
| `abfs://` | Azure ADLS Gen2 | `abfs://container@account.dfs.core.windows.net/` |
| `abfss://` | Azure ADLS Gen2 (SSL) | `abfss://container@account.dfs.core.windows.net/` |

## Credential Chain

### AWS S3

1. Explicit credentials in config
2. Environment variables (`AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`)
3. AWS credentials file (`~/.aws/credentials`)
4. IAM instance role (EC2, ECS, EKS)
5. Web identity token (EKS IRSA)

### GCS

1. Explicit service account key in config
2. `GOOGLE_APPLICATION_CREDENTIALS` environment variable
3. Default application credentials
4. Compute Engine metadata service

### Azure

1. Explicit access key in config
2. Environment variables (`AZURE_STORAGE_ACCOUNT`, `AZURE_STORAGE_KEY`)
3. Managed Identity (Azure VMs, AKS)
4. Azure CLI credentials

## Usage

Add to your `Cargo.toml`:

```toml
[dependencies]
penguin-storage = { path = "../penguin-storage" }
```

## Related Documentation

- [Storage Configuration](../configuration/STORAGE.md)

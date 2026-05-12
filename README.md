# Penguin 🐧

[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-1.75%2B-orange.svg)](https://www.rust-lang.org/)

A high-performance Apache Iceberg catalog and query engine written in Rust.

## Features

- **🚀 High Performance** — Native Rust with async I/O
- **☁️ Multi-Cloud** — S3, GCS, Azure Blob Storage
- **🌿 Git-like Branching** — Native Write-Audit-Publish workflows
- **🔐 Enterprise Security** — API Keys, JWT, AWS IAM, Azure AD, GCP IAM
- **📊 Built-in SQL** — Query tables via DataFusion
- **🔌 Pluggable Architecture** — Swap catalogs, storage, state stores

## Quick Start

```bash
# Clone and build
git clone https://github.com/Penguin-Data-Raft/rusty-penguin.git
cd rusty-penguin
cargo build --release

# Run with default configuration
cargo run -p penguin-server -- --config config.yaml
```

### Minimal Configuration

```yaml
# config.yaml
catalog:
  type: memory

storage:
  type: local
  root: /tmp/penguin-warehouse

server:
  warehouse_path: /tmp/penguin-warehouse
  enable_sql_endpoint: true
  enable_rest_catalog: true

auth:
  enabled: false
```

### Test the API

```bash
# Health check
curl http://localhost:8080/health

# List namespaces
curl http://localhost:8080/api/v1/namespaces

# Execute SQL
curl -X POST http://localhost:8080/api/v1/sql \
  -H "Content-Type: application/json" \
  -d '{"query": "SHOW TABLES"}'
```

## Architecture

```
penguin/
├── crates/
│   ├── penguin-core/       # Core types, schemas, builders
│   ├── penguin-catalog/    # Catalog implementations (Memory, Glue, REST)
│   ├── penguin-storage/    # Storage layer (S3, GCS, Azure, local)
│   ├── penguin-query/      # SQL engine (DataFusion)
│   └── penguin-server/     # HTTP server, REST API, auth
└── docs/                   # Documentation
```

## Configuration Examples

### AWS Production (Glue + S3)

```yaml
catalog:
  type: glue
  region: us-east-1
  warehouse: s3://your-bucket/warehouse
  state_store:
    type: dynamodb
    region: us-east-1

storage:
  type: s3
  region: us-east-1
  bucket: your-bucket

server:
  warehouse_path: s3://your-bucket/warehouse
  enable_sql_endpoint: true
  enable_rest_catalog: true
  auto_discover_tables: true

auth:
  enabled: true
  api_keys:
    - key: "your-api-key"
      name: "admin"
  users:
    - pattern: "admin"
      role: admin
```

### Azure Production

```yaml
catalog:
  type: memory
  state_store:
    type: cosmosdb
    endpoint: https://your-account.documents.azure.com
    database: penguin

storage:
  type: azure
  account: your-storage-account
  container: your-container
```

## Documentation

📚 **[Full Documentation](docs/README.md)**

| Topic | Link |
|-------|------|
| Getting Started | [Quick Start](docs/getting-started/QUICKSTART.md) |
| Configuration | [Configuration Guide](docs/configuration/CONFIGURATION.md) |
| Storage | [Storage Backends](docs/configuration/STORAGE.md) |
| Catalogs | [Catalog Types](docs/configuration/CATALOGS.md) |
| Authentication | [Auth Guide](docs/security/AUTHENTICATION.md) |
| Authorization | [RBAC](docs/security/AUTHORIZATION.md) |
| Branching | [Branching & Tags](docs/features/BRANCHING.md) |
| WAP Workflows | [Write-Audit-Publish](docs/features/WAP_GUIDE.md) |
| SQL Engine | [SQL Reference](docs/features/SQL.md) |
| Integration | [Spark, Flink, PyIceberg](docs/integration/INTEGRATION.md) |
| REST API | [API Reference](docs/integration/API_REFERENCE.md) |
| Deployment | [Deployment Guide](docs/deployment/DEPLOYMENT.md) |
| Crate Docs | [Crate Documentation](docs/crates/) |

## Branching & WAP

Penguin supports Git-like branching for safe data pipelines:

```bash
# Create a branch
curl -X POST "http://localhost:8080/api/v1/namespaces/prod/tables/orders/branches/staging" \
  -H "Content-Type: application/json" \
  -d '{"snapshot-id": 1234567890}'

# Query the branch
curl -X POST http://localhost:8080/api/v1/sql \
  -d '{"query": "SELECT * FROM orders VERSION AS OF '\''staging'\''"}'

# Fast-forward main after validation
curl -X POST "http://localhost:8080/api/v1/namespaces/prod/tables/orders/branches/main/fast-forward" \
  -d '{"to-branch": "staging"}'
```

## Integrating with Spark

```python
spark = SparkSession.builder \
    .config("spark.sql.catalog.penguin", "org.apache.iceberg.spark.SparkCatalog") \
    .config("spark.sql.catalog.penguin.type", "rest") \
    .config("spark.sql.catalog.penguin.uri", "http://localhost:8080") \
    .config("spark.sql.catalog.penguin.credential", "your-api-key") \
    .getOrCreate()

# Query tables
spark.sql("SELECT * FROM penguin.namespace.table").show()

# Write to a branch
spark.sql("INSERT INTO penguin.namespace.table.branch_staging SELECT * FROM source")
```

## Development

```bash
# Build
cargo build

# Test
cargo test

# Format
cargo fmt

# Lint
cargo clippy
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for contribution guidelines.

## Roadmap

- [x] Core Iceberg types and schemas
- [x] Memory, Glue, REST catalogs
- [x] S3, GCS, Azure storage
- [x] DataFusion SQL engine
- [x] Branching & WAP workflows
- [x] Multi-provider authentication
- [x] Role-based access control
- [ ] Manifest file reading for precise file lists
- [ ] Partition pruning
- [ ] Schema evolution
- [ ] Compaction and optimization

## License

This project is licensed under the MIT License - see [LICENSE](LICENSE) for details.

## Acknowledgments

Built with:
- [Apache Iceberg](https://iceberg.apache.org/)
- [Apache Arrow](https://arrow.apache.org/)
- [Apache DataFusion](https://arrow.apache.org/datafusion/)
- [Axum](https://github.com/tokio-rs/axum)
- [object_store](https://github.com/apache/arrow-rs/tree/master/object_store)

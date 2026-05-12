# penguin-server

HTTP server for Penguin Iceberg catalog.

## Overview

`penguin-server` provides the HTTP server implementing the Iceberg REST Catalog specification, plus SQL query endpoints and management APIs. It ties together all Penguin components into a deployable service.

## Features

- **Iceberg REST Catalog**: Full compliance with Apache Iceberg REST spec
- **SQL Endpoint**: Execute SQL queries via HTTP
- **Multi-Provider Auth**: API keys, JWT, AWS IAM, Azure AD, GCP IAM
- **Role-Based Access Control**: Viewer, Analyst, Engineer, Admin roles
- **Auto-Discovery**: Discover existing Iceberg tables from storage
- **Health & Metrics**: Kubernetes-ready health checks and Prometheus metrics

## Quick Start

### From Configuration File

```rust
use penguin_server::ServerFactory;

let server = ServerFactory::from_config_file("config.yaml").await?;
server.run().await?;
```

### Using Builder

```rust
use penguin_server::ServerFactoryBuilder;

let server = ServerFactoryBuilder::new()
    .with_memory_catalog()
    .with_s3_storage("my-bucket", "us-east-1")
    .with_rest_catalog_enabled(true)
    .with_sql_endpoint_enabled(true)
    .build()
    .await?;

server.run().await?;
```

## Configuration

```yaml
catalog:
  type: glue  # memory | glue | rest
  region: us-east-1
  warehouse: s3://bucket/warehouse
  state_store:
    type: dynamodb
    region: us-east-1
    table_name: penguin-refs

storage:
  type: s3
  region: us-east-1
  bucket: my-bucket

server:
  warehouse_path: s3://bucket/warehouse
  enable_sql_endpoint: true
  enable_rest_catalog: true
  auto_discover_tables: true

auth:
  enabled: true
  api_keys:
    - key: "admin-key"
      name: "admin"
  users:
    - pattern: "admin"
      role: admin
```

## Authentication

### AuthBuilder

Configure multi-provider authentication:

```rust
use penguin_server::middleware::AuthBuilder;

let auth = AuthBuilder::new()
    // API Key authentication
    .with_api_key("secret-key-123", Some("admin"))
    .with_api_key("viewer-key-456", Some("viewer"))
    
    // JWT authentication
    .with_jwt_secret("jwt-secret")?
    
    // Cloud provider authentication
    .with_aws_iam("us-east-1").await?
    .with_azure_ad("tenant-id").await?
    .with_gcp_iam("project-id").await?
    
    // Role mappings
    .with_admin("admin")
    .with_engineer("data-engineering-*")
    .with_analyst("*@analytics.company.com")
    .with_viewer("*@company.com", vec!["public".to_string()])
    
    .build();
```

### Role Templates

| Role | Permissions |
|------|-------------|
| **Viewer** | List, query, show branches |
| **Analyst** | Viewer + create/delete own branches |
| **Engineer** | Analyst + merge, fast-forward, delete any branch |
| **Admin** | Full access including create/drop tables |

## REST API Endpoints

### Namespace Operations

| Method | Endpoint | Description |
|--------|----------|-------------|
| GET | `/api/v1/namespaces` | List namespaces |
| POST | `/api/v1/namespaces` | Create namespace |
| GET | `/api/v1/namespaces/{ns}` | Get namespace |
| DELETE | `/api/v1/namespaces/{ns}` | Drop namespace |

### Table Operations

| Method | Endpoint | Description |
|--------|----------|-------------|
| GET | `/api/v1/namespaces/{ns}/tables` | List tables |
| POST | `/api/v1/namespaces/{ns}/tables` | Create table |
| GET | `/api/v1/namespaces/{ns}/tables/{table}` | Get table |
| DELETE | `/api/v1/namespaces/{ns}/tables/{table}` | Drop table |
| POST | `/api/v1/namespaces/{ns}/register` | Register existing table |

### Branch Operations

| Method | Endpoint | Description |
|--------|----------|-------------|
| GET | `/api/v1/namespaces/{ns}/tables/{table}/refs` | List refs |
| POST | `/api/v1/namespaces/{ns}/tables/{table}/branches/{branch}` | Create branch |
| POST | `/api/v1/namespaces/{ns}/tables/{table}/tags/{tag}` | Create tag |
| DELETE | `/api/v1/namespaces/{ns}/tables/{table}/refs/{ref}` | Delete ref |
| POST | `/api/v1/namespaces/{ns}/tables/{table}/branches/{branch}/fast-forward` | Fast-forward |
| POST | `/api/v1/namespaces/{ns}/tables/{table}/merge` | Merge branches |
| POST | `/api/v1/namespaces/{ns}/tables/{table}/cherry-pick` | Cherry-pick |

### SQL Endpoint

| Method | Endpoint | Description |
|--------|----------|-------------|
| POST | `/api/v1/sql` | Execute SQL query |

```bash
curl -X POST http://localhost:8080/api/v1/sql \
  -H "Content-Type: application/json" \
  -H "Authorization: ApiKey your-api-key" \
  -d '{"query": "SELECT * FROM namespace.table LIMIT 10"}'
```

### Management

| Method | Endpoint | Description |
|--------|----------|-------------|
| GET | `/health` | Health check |
| GET | `/metrics` | Prometheus metrics |
| GET | `/api/v1/state` | Catalog state |
| POST | `/api/v1/sync` | Trigger table discovery |

## Request/Response Examples

### Create Branch

```bash
curl -X POST "http://localhost:8080/api/v1/namespaces/prod/tables/orders/branches/staging" \
  -H "Authorization: ApiKey admin-key" \
  -H "Content-Type: application/json" \
  -d '{"snapshot-id": 1234567890}'
```

Response:
```json
{
  "ref": "staging",
  "type": "branch",
  "snapshot-id": 1234567890,
  "created-by": "admin"
}
```

### Execute SQL

```bash
curl -X POST "http://localhost:8080/api/v1/sql" \
  -H "Authorization: ApiKey admin-key" \
  -H "Content-Type: application/json" \
  -d '{"query": "SELECT COUNT(*) FROM prod.orders", "format": "json"}'
```

Response:
```json
{
  "status": "success",
  "data": [{"count": 1000}],
  "rows_affected": 1
}
```

## Database Migrations

For SQL-backed catalogs:

```rust
use penguin_server::{ensure_database, run_migrations, check_migrations};

// Check if migrations are needed
let pending = check_migrations(&pool).await?;

// Run migrations
run_migrations(&pool).await?;

// Ensure database exists and run migrations
ensure_database("postgresql://localhost/penguin").await?;
```

## Usage

Add to your `Cargo.toml`:

```toml
[dependencies]
penguin-server = { path = "../penguin-server" }
```

## Running the Server

### Development

```bash
cargo run -p penguin-server -- --config config.yaml
```

### Production

```bash
./target/release/penguin --config config.yaml
```

### Docker

```bash
docker run -v ./config.yaml:/app/config/config.yaml penguin:latest
```

## Related Documentation

- [Configuration Guide](../configuration/CONFIGURATION.md)
- [Authentication](../security/AUTHENTICATION.md)
- [Authorization](../security/AUTHORIZATION.md)
- [Deployment](../deployment/DEPLOYMENT.md)
- [API Reference](../integration/API_REFERENCE.md)

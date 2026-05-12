# Catalog Types 📂

Penguin supports multiple catalog backends for storing Iceberg table metadata.

## Overview

| Catalog Type | Use Case | Persistence | Cloud Integration |
|-------------|----------|-------------|-------------------|
| **Memory** | Development, testing | ❌ In-memory only | None |
| **Glue** | AWS production | ✅ AWS Glue Data Catalog | AWS native |
| **REST** | External catalogs | ✅ Remote catalog | Any |
| **SQL** | Self-hosted production | ✅ PostgreSQL/MySQL | Any |

## Memory Catalog

In-memory catalog for development and testing. Data is lost on server restart.

```yaml
catalog:
  type: memory
```

### Features
- ✅ Full branch/tag support
- ✅ All catalog operations
- ❌ No persistence (data lost on restart)
- ❌ No external visibility

### Use Cases
- Local development
- Unit testing
- Quick prototyping

---

## AWS Glue Catalog

Production-ready catalog using AWS Glue Data Catalog as the metadata store.

```yaml
catalog:
  type: glue
  region: us-east-1
  catalog_id: "123456789012"  # optional, defaults to account ID
  warehouse: s3://your-bucket/warehouse
  profile: default  # optional AWS profile
  auto_discover: true
  state_store:
    type: memory  # or: dynamodb, sql
```

### Configuration Options

| Option | Required | Description |
|--------|----------|-------------|
| `region` | Yes | AWS region (e.g., `us-east-1`) |
| `catalog_id` | No | AWS account ID (defaults to caller's account) |
| `warehouse` | Yes | S3 location for table data |
| `profile` | No | AWS credentials profile |
| `auto_discover` | No | Auto-discover existing tables (default: false) |
| `state_store` | No | Backend for branch/ref persistence |

### AWS Permissions Required

```json
{
  "Version": "2012-10-17",
  "Statement": [
    {
      "Effect": "Allow",
      "Action": [
        "glue:GetDatabase",
        "glue:GetDatabases",
        "glue:CreateDatabase",
        "glue:DeleteDatabase",
        "glue:GetTable",
        "glue:GetTables",
        "glue:CreateTable",
        "glue:UpdateTable",
        "glue:DeleteTable"
      ],
      "Resource": "*"
    },
    {
      "Effect": "Allow",
      "Action": [
        "s3:GetObject",
        "s3:PutObject",
        "s3:DeleteObject",
        "s3:ListBucket"
      ],
      "Resource": [
        "arn:aws:s3:::your-bucket",
        "arn:aws:s3:::your-bucket/*"
      ]
    }
  ]
}
```

### How It Works

1. **Namespaces** → Glue Databases
2. **Tables** → Glue Tables with Iceberg metadata
3. **Table Data** → S3 (Parquet files, manifests, metadata)
4. **Branches/Tags** → StateStore (not in Glue natively)

### Branch Persistence with StateStore

Glue doesn't natively support Iceberg branches. Penguin uses a pluggable StateStore to persist branch state:

```yaml
catalog:
  type: glue
  region: us-east-1
  warehouse: s3://bucket/warehouse
  state_store:
    type: dynamodb
    region: us-east-1
    table_name: penguin-refs
```

See **[State Store](./STATE_STORE.md)** for all backend options.

---

## REST Catalog

Connect to an external Iceberg REST catalog (e.g., Polaris, Tabular, Nessie).

```yaml
catalog:
  type: rest
  uri: https://catalog.example.com
  credential: "your-oauth-token"
  warehouse: s3://bucket/warehouse  # optional
```

### Configuration Options

| Option | Required | Description |
|--------|----------|-------------|
| `uri` | Yes | REST catalog URL |
| `credential` | No | Bearer token or OAuth credential |
| `warehouse` | No | Override warehouse location |

### Authentication Types

```yaml
# Static token
catalog:
  type: rest
  uri: https://catalog.example.com
  credential: "static-bearer-token"

# OAuth2 (client credentials)
catalog:
  type: rest
  uri: https://catalog.example.com
  oauth2:
    token_endpoint: https://auth.example.com/token
    client_id: "your-client-id"
    client_secret: "your-client-secret"
    scope: "catalog:read catalog:write"
```

### Use Cases
- Connecting to managed Iceberg services (Tabular, Snowflake, etc.)
- Federating multiple catalogs
- Using Nessie or Polaris as backend

---

## SQL Catalog

Self-hosted catalog using PostgreSQL, MySQL, or SQLite.

```yaml
catalog:
  type: sql
  uri: postgresql://user:password@localhost:5432/penguin
  warehouse: s3://bucket/warehouse
```

### Configuration Options

| Option | Required | Description |
|--------|----------|-------------|
| `uri` | Yes | Database connection string |
| `warehouse` | Yes | Storage location for table data |

### Supported Databases

| Database | Connection String |
|----------|-------------------|
| PostgreSQL | `postgresql://user:pass@host:5432/db` |
| MySQL | `mysql://user:pass@host:3306/db` |
| SQLite | `sqlite:///path/to/catalog.db` |

### Schema

Penguin automatically creates required tables:

```sql
-- Namespaces
CREATE TABLE iceberg_namespaces (
  catalog_name VARCHAR(255),
  namespace VARCHAR(255),
  properties JSONB,
  PRIMARY KEY (catalog_name, namespace)
);

-- Tables
CREATE TABLE iceberg_tables (
  catalog_name VARCHAR(255),
  namespace VARCHAR(255),
  table_name VARCHAR(255),
  metadata_location VARCHAR(1024),
  previous_metadata_location VARCHAR(1024),
  PRIMARY KEY (catalog_name, namespace, table_name)
);
```

---

## Choosing a Catalog

| Requirement | Recommended Catalog |
|-------------|---------------------|
| Local development | Memory |
| AWS production | Glue |
| Self-hosted production | SQL (PostgreSQL) |
| Multi-cloud | SQL or REST |
| Existing Iceberg catalog | REST |

## See Also

- **[State Store](./STATE_STORE.md)** - Persistent branch/ref storage
- **[Storage Backends](./STORAGE.md)** - S3, GCS, Azure configuration
- **[Configuration](./CONFIGURATION.md)** - Full configuration reference

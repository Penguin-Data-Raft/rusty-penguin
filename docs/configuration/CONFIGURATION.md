# Configuration Guide 📝

Complete reference for configuring Penguin.

## Configuration File

Penguin uses YAML configuration files. Pass the config file path when starting:

```bash
penguin --config config.yaml
```

## Full Configuration Reference

```yaml
# =============================================================================
# CATALOG CONFIGURATION
# =============================================================================
catalog:
  # Catalog type: memory | sql | rest | glue
  type: glue
  
  # For SQL catalog
  # uri: "postgresql://user:pass@host:5432/db"
  # warehouse: "s3://bucket/warehouse"
  
  # For REST catalog (connecting to external catalog)
  # uri: "https://catalog.example.com"
  # credential: "your-token"
  # warehouse: "s3://bucket/warehouse"  # optional
  
  # For Glue catalog
  region: us-east-1
  catalog_id: "123456789012"  # optional, defaults to account ID
  warehouse: s3://your-bucket/warehouse
  profile: default  # optional AWS profile
  auto_discover: true  # auto-discover tables from S3
  
  # State store for persistent branch/ref state
  state_store:
    type: memory  # memory | sql | dynamodb | cosmosdb | objectstorage
    # See STATE_STORE.md for backend-specific options

# =============================================================================
# STORAGE CONFIGURATION  
# =============================================================================
storage:
  # Storage type: local | s3 | gcs | azure
  type: s3
  
  # For local storage
  # root: /path/to/warehouse
  
  # For S3
  region: us-east-1
  bucket: your-bucket
  # access_key_id: "AKIA..."        # optional, uses credential chain
  # secret_access_key: "..."         # optional
  # profile: default                 # optional AWS profile
  
  # For GCS
  # bucket: your-gcs-bucket
  # service_account_key: /path/to/key.json  # optional
  
  # For Azure
  # account: your-storage-account
  # container: your-container
  # access_key: "..."  # optional, uses managed identity

# =============================================================================
# SERVER CONFIGURATION
# =============================================================================
server:
  # Warehouse path (used for table locations)
  warehouse_path: s3://your-bucket/warehouse
  
  # Enable/disable endpoints
  enable_sql_endpoint: true      # POST /api/v1/sql
  enable_rest_catalog: true      # Iceberg REST catalog endpoints
  
  # Table discovery
  auto_discover_tables: true     # Discover tables on startup
  sync_interval_secs: 300        # Periodic sync (optional, 0 = disabled)
  
  # State persistence (deprecated, use catalog.state_store instead)
  # state_file: /path/to/state.json

# =============================================================================
# AUTHENTICATION CONFIGURATION
# =============================================================================
auth:
  # Enable/disable authentication
  enabled: true
  
  # API Key authentication
  api_keys:
    - key: "admin-key-12345"
      name: "admin-user"
    - key: "engineer-key-67890"
      name: "engineer-user"
    - key: "analyst-key-abcde"
      name: "analyst-user"
  
  # JWT authentication (optional)
  jwt:
    secret: "your-jwt-secret"           # for HS256/384/512
    # public_key: /path/to/public.pem   # for RS256/384/512
    algorithm: HS256  # HS256 | HS384 | HS512 | RS256 | RS384 | RS512
    issuer: "https://auth.example.com"  # optional
    audience: "penguin-api"             # optional
  
  # AWS IAM authentication (optional)
  # aws_iam:
  #   region: us-east-1
  #   allowed_accounts: ["123456789012"]  # optional whitelist
  
  # Azure AD authentication (optional)
  # azure_ad:
  #   tenant_id: "your-tenant-id"
  #   allowed_app_ids: ["app-id-1"]  # optional whitelist
  
  # GCP IAM authentication (optional)
  # gcp_iam:
  #   project_id: "your-project-id"
  #   allowed_service_accounts: ["sa@project.iam.gserviceaccount.com"]
  
  # User role mappings
  users:
    - pattern: "admin-user"
      role: admin
    - pattern: "engineer-user"
      role: engineer
    - pattern: "analyst-user"
      role: analyst
    - pattern: "*@yourcompany.com"
      role: viewer
      namespaces:  # optional namespace restrictions
        - public
        - shared
  
  # Default role for authenticated but unmapped users
  default_role: viewer
  
  # Deny access to unmapped users (default: true)
  deny_unmapped: true
```

## Environment Variables

Configuration values can be overridden with environment variables:

| Variable | Description |
|----------|-------------|
| `PENGUIN_PORT` | Server port (default: 8080) |
| `PENGUIN_HOST` | Server host (default: 127.0.0.1) |
| `AWS_REGION` | AWS region override |
| `AWS_ACCESS_KEY_ID` | AWS access key |
| `AWS_SECRET_ACCESS_KEY` | AWS secret key |
| `AWS_PROFILE` | AWS profile name |
| `RUST_LOG` | Log level (info, debug, trace) |

## Configuration Examples

### Development (Local)

```yaml
catalog:
  type: memory

storage:
  type: local
  root: /tmp/penguin

server:
  warehouse_path: /tmp/penguin
  enable_sql_endpoint: true
  enable_rest_catalog: true

auth:
  enabled: false
```

### Production (AWS)

```yaml
catalog:
  type: glue
  region: us-east-1
  warehouse: s3://prod-lakehouse/iceberg
  state_store:
    type: dynamodb
    region: us-east-1
    table_name: penguin-catalog-state

storage:
  type: s3
  region: us-east-1
  bucket: prod-lakehouse

server:
  warehouse_path: s3://prod-lakehouse/iceberg
  enable_sql_endpoint: true
  enable_rest_catalog: true
  auto_discover_tables: true

auth:
  enabled: true
  api_keys:
    - key: "${API_KEY_ADMIN}"
      name: "admin-service"
  jwt:
    secret: "${JWT_SECRET}"
    algorithm: HS256
  users:
    - pattern: "admin-service"
      role: admin
    - pattern: "*"
      role: viewer
  deny_unmapped: false
  default_role: viewer
```

### Multi-Cloud (Azure)

```yaml
catalog:
  type: memory
  state_store:
    type: cosmosdb
    endpoint: https://your-cosmos.documents.azure.com:443/
    database: penguin

storage:
  type: azure
  account: yourstorageaccount
  container: lakehouse

server:
  warehouse_path: https://yourstorageaccount.blob.core.windows.net/lakehouse
  enable_sql_endpoint: true
  enable_rest_catalog: true

auth:
  enabled: true
  azure_ad:
    tenant_id: "your-tenant-id"
  users:
    - pattern: "*@yourcompany.onmicrosoft.com"
      role: analyst
```

## See Also

- **[Catalog Types](./CATALOGS.md)** - Detailed catalog configuration
- **[Storage Backends](./STORAGE.md)** - Storage configuration details
- **[State Store](./STATE_STORE.md)** - Persistent state configuration
- **[Authentication](./AUTHENTICATION.md)** - Auth provider details
- **[Authorization](./AUTHORIZATION.md)** - RBAC configuration

# Quick Start Guide 🚀

Get Penguin running in under 5 minutes.

## Prerequisites

- **Rust 1.75+** (install via [rustup](https://rustup.rs/))
- **AWS credentials** (if using S3/Glue) - via `~/.aws/credentials` or environment variables

## 1. Clone and Build

```bash
git clone https://github.com/penguin-iceberg-catalog/rusty-penguin.git
cd rusty-penguin
cargo build --release
```

## 2. Create Configuration

Create a `config.yaml` file:

### Option A: Local Development (In-Memory)

```yaml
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

### Option B: Production (AWS Glue + S3)

```yaml
catalog:
  type: glue
  region: us-east-1
  warehouse: s3://your-bucket/warehouse
  state_store:
    type: memory  # or: dynamodb, sql

storage:
  type: s3
  region: us-east-1
  bucket: your-bucket

server:
  warehouse_path: s3://your-bucket/warehouse
  enable_sql_endpoint: true
  enable_rest_catalog: true

auth:
  enabled: true
  api_keys:
    - key: "your-secret-api-key"
      name: "admin"
  users:
    - pattern: "admin"
      role: admin
```

## 3. Start the Server

```bash
# Development
cargo run -- --config config.yaml

# Production
./target/release/penguin --config config.yaml
```

You should see:
```
INFO  Server listening on 127.0.0.1:8080
```

## 4. Test the API

```bash
# Health check
curl http://localhost:8080/health

# List namespaces (with auth)
curl -H "Authorization: ApiKey your-secret-api-key" \
  http://localhost:8080/api/v1/namespaces

# Execute SQL
curl -X POST http://localhost:8080/api/v1/sql \
  -H "Authorization: ApiKey your-secret-api-key" \
  -H "Content-Type: application/json" \
  -d '{"query": "SHOW TABLES"}'
```

## 5. Connect from Spark

```python
spark = SparkSession.builder \
    .config("spark.sql.catalog.penguin", "org.apache.iceberg.spark.SparkCatalog") \
    .config("spark.sql.catalog.penguin.type", "rest") \
    .config("spark.sql.catalog.penguin.uri", "http://localhost:8080") \
    .config("spark.sql.catalog.penguin.credential", "your-secret-api-key") \
    .getOrCreate()

# Query tables
spark.sql("SELECT * FROM penguin.my_namespace.my_table LIMIT 10").show()
```

## Next Steps

- **[Configuration Guide](./CONFIGURATION.md)** - Full configuration options
- **[Storage Backends](./STORAGE.md)** - Configure S3, GCS, Azure
- **[Authentication](./AUTHENTICATION.md)** - Set up secure access
- **[Branching](./BRANCHING.md)** - Learn about WAP workflows
- **[Integration](./INTEGRATION.md)** - Connect Spark, Flink, Trino

## Troubleshooting

### Server won't start
- Check port availability: `lsof -i :8080`
- Verify YAML syntax in config file
- Check AWS credentials: `aws sts get-caller-identity`

### Can't connect to S3
- Verify bucket exists and is accessible
- Check IAM permissions for S3 and Glue
- Ensure region is correct

### Authentication errors
- Verify API key matches config exactly
- Check `Authorization` header format: `ApiKey <key>` or `Bearer <token>`

# Integrating with Compute Engines

Penguin serves as the **metadata catalog** for your Iceberg tables. The actual data writing and reading happens in compute engines like Spark, Flink, Trino, or PyIceberg. Penguin's responsibilities are:

- **Schema Management** - Track table schemas and their evolution
- **Snapshot Tracking** - Manage table snapshots for time travel
- **Branch/Tag Management** - Support Write-Audit-Publish workflows
- **Access Control** - Authenticate and authorize operations
- **Commit Coordination** - Accept or reject atomic commits

## Data Flow Architecture

```
┌─────────────────────────────────────────────────────────────────────┐
│                         COMPUTE ENGINE                               │
│                    (Spark / Flink / Trino / PyIceberg)              │
└─────────────────────────────────────────────────────────────────────┘
                                   │
        ┌──────────────────────────┼──────────────────────────┐
        │                          │                          │
        ▼                          ▼                          ▼
┌───────────────┐      ┌────────────────────┐      ┌──────────────────┐
│  1. PLAN      │      │  2. WRITE DATA     │      │  3. COMMIT       │
│               │      │                    │      │                  │
│ GET /tables/  │      │ PUT s3://bucket/   │      │ POST /tables/    │
│   {table}     │      │   data/file.parq   │      │   {table}/commit │
│               │      │                    │      │                  │
│ ← metadata    │      │ (direct to S3)     │      │ → new snapshot   │
└───────────────┘      └────────────────────┘      └──────────────────┘
        │                          │                          │
        ▼                          ▼                          ▼
┌───────────────┐      ┌────────────────────┐      ┌──────────────────┐
│   PENGUIN     │      │     S3 / GCS /     │      │     PENGUIN      │
│   CATALOG     │      │     Azure Blob     │      │     CATALOG      │
│               │      │                    │      │                  │
│ - Schema      │      │ - Parquet files    │      │ - New snapshot   │
│ - Location    │      │ - Manifest files   │      │ - Update refs    │
│ - Partitions  │      │                    │      │ - Auth check     │
└───────────────┘      └────────────────────┘      └──────────────────┘
```

**Key Insight**: Penguin never touches the actual Parquet data files. The heavy lifting (serialization, compression, S3 uploads) happens in the compute engine. Penguin only manages the metadata.

## Apache Spark

Configure Spark to use Penguin as an Iceberg REST catalog:

```python
from pyspark.sql import SparkSession

spark = SparkSession.builder \
    .appName("Penguin Demo") \
    .config("spark.sql.catalog.penguin", "org.apache.iceberg.spark.SparkCatalog") \
    .config("spark.sql.catalog.penguin.type", "rest") \
    .config("spark.sql.catalog.penguin.uri", "http://localhost:8080") \
    .config("spark.sql.catalog.penguin.credential", "my-api-key") \
    .config("spark.sql.catalog.penguin.warehouse", "s3://your-bucket/warehouse") \
    .config("spark.sql.catalog.penguin.io-impl", "org.apache.iceberg.aws.s3.S3FileIO") \
    .getOrCreate()

# List tables
spark.sql("SHOW TABLES IN penguin.iceberg_catalog_dev").show()

# Query a table
spark.sql("SELECT * FROM penguin.iceberg_catalog_dev.invoices LIMIT 10").show()

# Write data - Spark writes to S3, then calls Penguin to commit
spark.sql("""
    INSERT INTO penguin.iceberg_catalog_dev.invoices 
    SELECT * FROM source_data
""")

# Write to a branch (WAP pattern)
spark.sql("""
    INSERT INTO penguin.iceberg_catalog_dev.invoices.branch_staging 
    SELECT * FROM source_data
""")

# Time travel to a specific tag
spark.sql("""
    SELECT * FROM penguin.iceberg_catalog_dev.invoices VERSION AS OF 'v1.0'
""").show()
```

### JWT Authentication

For JWT authentication instead of API key:

```python
spark = SparkSession.builder \
    .config("spark.sql.catalog.penguin.token", "eyJhbGciOiJIUzI1NiIs...") \
    # ... other configs
    .getOrCreate()
```

### Required JARs

Add these to your Spark classpath:

```bash
# For Spark 3.5 with Iceberg 1.5
--packages org.apache.iceberg:iceberg-spark-runtime-3.5_2.12:1.5.0,\
           org.apache.iceberg:iceberg-aws-bundle:1.5.0
```

## PyIceberg

PyIceberg provides a Python-native way to interact with Iceberg tables:

```python
from pyiceberg.catalog import load_catalog

# Connect using API key
catalog = load_catalog("penguin", **{
    "type": "rest",
    "uri": "http://localhost:8080",
    "credential": "my-api-key",
})

# Or connect using JWT token
catalog = load_catalog("penguin", **{
    "type": "rest",
    "uri": "http://localhost:8080",
    "token": "eyJhbGciOiJIUzI1NiIs...",
})

# List namespaces and tables
print(catalog.list_namespaces())
print(catalog.list_tables("iceberg_catalog_dev"))

# Load a table
table = catalog.load_table("iceberg_catalog_dev.invoices")
print(table.schema())
print(table.current_snapshot())

# Read data using Arrow
arrow_table = table.scan().to_arrow()
print(arrow_table.to_pandas())

# Write data - PyIceberg writes Parquet to S3, commits via Penguin
import pyarrow as pa

new_data = pa.table({
    "id": [1, 2, 3],
    "amount": [100.0, 200.0, 300.0],
    "customer": ["Alice", "Bob", "Charlie"]
})

# Append data (creates new snapshot)
table.append(new_data)

# Or use a transaction for multiple operations
with table.transaction() as tx:
    tx.append(new_data)
```

### Installation

```bash
pip install pyiceberg[s3]
```

## Apache Flink

### Flink SQL

```sql
-- Create Penguin catalog in Flink SQL
CREATE CATALOG penguin WITH (
    'type' = 'iceberg',
    'catalog-type' = 'rest',
    'uri' = 'http://localhost:8080',
    'warehouse' = 's3://your-bucket/warehouse'
);

USE CATALOG penguin;

-- List tables
SHOW TABLES IN iceberg_catalog_dev;

-- Query data
SELECT * FROM iceberg_catalog_dev.invoices LIMIT 10;

-- Streaming insert from Kafka
INSERT INTO iceberg_catalog_dev.events
SELECT * FROM kafka_source;
```

### Flink Java/Scala

```java
import org.apache.flink.table.api.EnvironmentSettings;
import org.apache.flink.table.api.TableEnvironment;

TableEnvironment tableEnv = TableEnvironment.create(
    EnvironmentSettings.newInstance().inStreamingMode().build()
);

tableEnv.executeSql("""
    CREATE CATALOG penguin WITH (
        'type' = 'iceberg',
        'catalog-type' = 'rest',
        'uri' = 'http://localhost:8080',
        'warehouse' = 's3://your-bucket/warehouse'
    )
""");
```

## Trino / Presto

### Catalog Configuration

Create `etc/catalog/penguin.properties`:

```properties
connector.name=iceberg
iceberg.catalog.type=rest
iceberg.rest-catalog.uri=http://localhost:8080
iceberg.rest-catalog.security=OAUTH2
iceberg.rest-catalog.oauth2.token=eyJhbGciOiJIUzI1NiIs...
```

### Queries

```sql
-- Query data
SELECT * FROM penguin.iceberg_catalog_dev.invoices LIMIT 10;

-- Time travel by snapshot ID
SELECT * FROM penguin.iceberg_catalog_dev.invoices 
FOR VERSION AS OF 1234567890;

-- Time travel by timestamp
SELECT * FROM penguin.iceberg_catalog_dev.invoices 
FOR TIMESTAMP AS OF TIMESTAMP '2024-01-01 00:00:00';
```

## Dremio

Configure Penguin as a REST catalog source in Dremio:

1. Go to **Sources** → **Add Source** → **Iceberg**
2. Select **REST Catalog**
3. Configure:
   - **URI**: `http://localhost:8080`
   - **Authentication**: OAuth2 Token or Custom Header
   - **Warehouse**: `s3://your-bucket/warehouse`

## The Commit Protocol

When a compute engine writes data, it follows this protocol:

### 1. Load Table Metadata

```http
GET /api/v1/namespaces/{ns}/tables/{table}
Authorization: Bearer <token>
```

Response includes schema, partition spec, current snapshot, and table location.

### 2. Write Data Files

The compute engine writes Parquet files directly to object storage:

```
s3://bucket/warehouse/db/table/data/
  ├── 00000-0-abc123.parquet
  ├── 00001-0-def456.parquet
  └── 00002-0-ghi789.parquet
```

### 3. Write Manifest Files

The engine creates Avro manifest files listing the new data files:

```
s3://bucket/warehouse/db/table/metadata/
  ├── snap-789012-0-manifest.avro
  └── snap-789012.avro  (manifest list)
```

### 4. Commit

```http
POST /api/v1/namespaces/{ns}/tables/{table}/commit
Authorization: Bearer <token>
Content-Type: application/json

{
  "requirements": [
    {"type": "assert-current-snapshot-id", "snapshot-id": 123456}
  ],
  "updates": [
    {
      "action": "add-snapshot",
      "snapshot": {
        "snapshot-id": 789012,
        "parent-snapshot-id": 123456,
        "manifest-list": "s3://bucket/.../snap-789012.avro",
        "summary": {
          "operation": "append",
          "added-files": "5",
          "added-records": "10000"
        }
      }
    },
    {
      "action": "set-current-snapshot-id", 
      "snapshot-id": 789012
    }
  ]
}
```

### Penguin's Commit Processing

1. ✅ **Authenticate** - Verify API key/JWT/IAM credentials
2. ✅ **Authorize** - Check user has write permission on table
3. ✅ **Validate Requirements** - Current snapshot matches expected (optimistic locking)
4. ✅ **Apply Updates** - Add snapshot, update refs
5. ✅ **Persist** - Write new metadata.json to storage
6. ✅ **Track** - Log in snapshot_log for auditing

### Conflict Resolution

If another writer committed between load and commit:

```json
{
  "error": {
    "message": "Commit conflict: current snapshot is 999999, expected 123456",
    "type": "CommitConflictException"
  }
}
```

The compute engine should reload metadata and retry.

## Branch-Aware Writes (WAP Pattern)

The Write-Audit-Publish pattern isolates changes until they're validated:

### 1. Create Staging Branch

```bash
curl -X POST http://localhost:8080/api/v1/namespaces/sales/tables/orders/branches \
  -H "Authorization: Bearer <token>" \
  -H "Content-Type: application/json" \
  -d '{"name": "staging", "snapshot_id": 123456}'
```

### 2. Write to Branch

```python
# Spark writes to the staging branch
spark.sql("""
    INSERT INTO penguin.sales.orders.branch_staging 
    SELECT * FROM new_data
""")
```

### 3. Validate Data

```python
# Run validation queries on staging
validation_df = spark.sql("""
    SELECT 
        COUNT(*) as row_count,
        COUNT(DISTINCT customer_id) as unique_customers,
        SUM(amount) as total_amount
    FROM penguin.sales.orders.branch_staging
""")

# Check data quality
assert validation_df.first().row_count > 0
assert validation_df.first().total_amount > 0
```

### 4. Publish (Fast-Forward Main)

```bash
curl -X POST http://localhost:8080/api/v1/namespaces/sales/tables/orders/branches/main/fast-forward \
  -H "Authorization: Bearer <token>" \
  -H "Content-Type: application/json" \
  -d '{"to_snapshot_id": 789012}'
```

### 5. Cleanup (Optional)

```bash
curl -X DELETE http://localhost:8080/api/v1/namespaces/sales/tables/orders/branches/staging \
  -H "Authorization: Bearer <token>"
```

## Authentication Methods

### API Key

```python
# Spark
.config("spark.sql.catalog.penguin.credential", "my-api-key")

# PyIceberg
catalog = load_catalog("penguin", credential="my-api-key", ...)

# curl
curl -H "X-API-Key: my-api-key" ...
```

### JWT Token

```python
# Spark
.config("spark.sql.catalog.penguin.token", "eyJhbG...")

# PyIceberg
catalog = load_catalog("penguin", token="eyJhbG...", ...)

# curl
curl -H "Authorization: Bearer eyJhbG..." ...
```

### AWS IAM (SigV4)

Configure Spark/PyIceberg to use AWS credentials, and Penguin will validate via STS.

## Troubleshooting

### "Table not found"

1. Check the table exists: `GET /api/v1/namespaces/{ns}/tables`
2. Verify namespace is correct
3. Check user has read permission

### "Commit conflict"

Multiple writers tried to commit simultaneously. The engine should retry with fresh metadata.

### "Unauthorized"

1. Check API key/JWT is valid
2. Verify user has required permissions
3. Check token hasn't expired

### "Schema mismatch"

The data being written doesn't match the table schema. Check column names and types.

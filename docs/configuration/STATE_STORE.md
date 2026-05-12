# State Store 🗄️

The State Store provides persistent storage for catalog state that isn't natively supported by some backends (like AWS Glue). This includes branches, tags, and ref ownership tracking.

## Why State Store?

Some catalog backends (like AWS Glue) don't natively support Iceberg branches and tags. The State Store abstracts this persistence, allowing:

- ✅ Branches/tags survive server restarts
- ✅ Multiple Penguin instances share state
- ✅ Branch ownership tracking persists
- ✅ Pluggable backends for different environments

## Supported Backends

| Backend | Config Type | Best For | Persistence |
|---------|-------------|----------|-------------|
| **Memory** | `memory` | Development, testing | ❌ Lost on restart |
| **SQL** | `sql` | Self-hosted production | ✅ Database |
| **DynamoDB** | `dynamodb` | AWS production | ✅ Serverless |
| **CosmosDB** | `cosmosdb` | Azure production | ✅ Serverless |
| **Object Storage** | `objectstorage` | Multi-cloud | ✅ S3/GCS/Azure |

---

## Memory State Store

In-memory storage for development and testing. State is lost on server restart.

```yaml
catalog:
  type: glue
  region: us-east-1
  warehouse: s3://bucket/warehouse
  state_store:
    type: memory
```

### Use Cases
- Local development
- Unit testing
- Single-session demos

---

## SQL State Store

Persistent storage using PostgreSQL, MySQL, or SQLite.

```yaml
catalog:
  type: glue
  region: us-east-1
  warehouse: s3://bucket/warehouse
  state_store:
    type: sql
    uri: postgresql://user:password@localhost:5432/penguin
    pool_size: 10  # optional, default: 5
```

### Options

| Option | Required | Description |
|--------|----------|-------------|
| `uri` | Yes | Database connection string |
| `pool_size` | No | Connection pool size (default: 5) |

### Supported Databases

| Database | Connection String |
|----------|-------------------|
| PostgreSQL | `postgresql://user:pass@host:5432/db` |
| MySQL | `mysql://user:pass@host:3306/db` |
| SQLite | `sqlite:///path/to/state.db` |

### Schema

Penguin automatically creates required tables:

```sql
-- Table state
CREATE TABLE penguin_table_state (
  namespace VARCHAR(255),
  table_name VARCHAR(255),
  metadata_location VARCHAR(1024),
  current_snapshot_id BIGINT,
  last_updated TIMESTAMP,
  PRIMARY KEY (namespace, table_name)
);

-- Refs (branches/tags)
CREATE TABLE penguin_refs (
  namespace VARCHAR(255),
  table_name VARCHAR(255),
  ref_name VARCHAR(255),
  ref_type VARCHAR(50),
  snapshot_id BIGINT,
  created_by VARCHAR(255),
  created_at TIMESTAMP,
  PRIMARY KEY (namespace, table_name, ref_name)
);

-- Snapshots
CREATE TABLE penguin_snapshots (
  namespace VARCHAR(255),
  table_name VARCHAR(255),
  snapshot_id BIGINT,
  parent_id BIGINT,
  operation VARCHAR(100),
  summary JSONB,
  created_at TIMESTAMP,
  PRIMARY KEY (namespace, table_name, snapshot_id)
);
```

---

## DynamoDB State Store

Serverless persistent storage using AWS DynamoDB.

```yaml
catalog:
  type: glue
  region: us-east-1
  warehouse: s3://bucket/warehouse
  state_store:
    type: dynamodb
    region: us-east-1
    table_name: penguin-catalog-state  # optional
    table_prefix: penguin_  # optional, alternative to table_name
```

### Options

| Option | Required | Description |
|--------|----------|-------------|
| `region` | Yes | AWS region |
| `table_name` | No | DynamoDB table name (default: `penguin_state`) |
| `table_prefix` | No | Prefix for auto-created tables |

### DynamoDB Tables

Penguin creates these tables automatically:

| Table | Partition Key | Sort Key | Purpose |
|-------|--------------|----------|---------|
| `{prefix}table_state` | `namespace#table` | - | Table metadata |
| `{prefix}refs` | `namespace#table` | `ref_name` | Branches/tags |
| `{prefix}snapshots` | `namespace#table` | `snapshot_id` | Snapshot history |

### Required IAM Permissions

```json
{
  "Version": "2012-10-17",
  "Statement": [
    {
      "Effect": "Allow",
      "Action": [
        "dynamodb:CreateTable",
        "dynamodb:DescribeTable",
        "dynamodb:GetItem",
        "dynamodb:PutItem",
        "dynamodb:UpdateItem",
        "dynamodb:DeleteItem",
        "dynamodb:Query",
        "dynamodb:Scan"
      ],
      "Resource": "arn:aws:dynamodb:*:*:table/penguin_*"
    }
  ]
}
```

### Capacity Planning

- **On-Demand**: Recommended for variable workloads
- **Provisioned**: For predictable, cost-optimized workloads

```yaml
state_store:
  type: dynamodb
  region: us-east-1
  billing_mode: PAY_PER_REQUEST  # or PROVISIONED
  # read_capacity: 5   # if PROVISIONED
  # write_capacity: 5  # if PROVISIONED
```

---

## CosmosDB State Store

Serverless persistent storage using Azure Cosmos DB.

```yaml
catalog:
  type: glue  # or memory
  state_store:
    type: cosmosdb
    endpoint: https://your-cosmos.documents.azure.com:443/
    database: penguin
    # key: "your-key"  # optional, uses managed identity
```

### Options

| Option | Required | Description |
|--------|----------|-------------|
| `endpoint` | Yes | Cosmos DB account endpoint |
| `database` | Yes | Database name |
| `key` | No | Account key (uses managed identity if not set) |

### Containers

Penguin creates these containers:

| Container | Partition Key | Purpose |
|-----------|--------------|---------|
| `tableState` | `/tableId` | Table metadata |
| `refs` | `/tableId` | Branches/tags |
| `snapshots` | `/tableId` | Snapshot history |

### Required Permissions

Assign the `Cosmos DB Data Contributor` role to the managed identity.

---

## Object Storage State Store

Store state as JSON files in S3, GCS, or Azure Blob Storage. Good for multi-cloud deployments.

```yaml
catalog:
  type: glue
  region: us-east-1
  warehouse: s3://bucket/warehouse
  state_store:
    type: objectstorage
    location: s3://bucket/penguin-state/
    # Or GCS:
    # location: gs://bucket/penguin-state/
    # Or Azure:
    # location: https://account.blob.core.windows.net/container/penguin-state/
```

### Options

| Option | Required | Description |
|--------|----------|-------------|
| `location` | Yes | Storage path for state files |

### File Layout

```
penguin-state/
├── tables/
│   ├── namespace1/
│   │   └── table1.json
│   └── namespace2/
│       └── table2.json
├── refs/
│   ├── namespace1/
│   │   └── table1/
│   │       ├── main.json
│   │       └── feature-branch.json
│   └── namespace2/
└── snapshots/
    └── ...
```

### Consistency Considerations

Object storage provides eventual consistency. For strong consistency:
- Use DynamoDB or SQL for production
- Object storage is best for disaster recovery or cold backups

---

## State Store Operations

The State Store tracks:

### Table State
- Metadata location
- Current snapshot ID
- Snapshot count
- Last updated timestamp

### Refs (Branches/Tags)
- Ref name and type (branch/tag)
- Snapshot ID
- Retention policies
- Created by (ownership)
- Created timestamp

### Snapshots
- Snapshot ID
- Parent snapshot
- Operation type
- Summary (added files, records, etc.)
- Timestamp

---

## High Availability

### SQL
- Use PostgreSQL with streaming replication
- Consider managed services (RDS, Cloud SQL, Azure Database)

### DynamoDB
- Automatically replicated across AZs
- Enable global tables for multi-region

### CosmosDB
- Configure multi-region writes
- Set appropriate consistency level

### Object Storage
- Use cross-region replication
- Enable versioning for recovery

---

## Migration Between Backends

Export state from one backend and import to another:

```bash
# Export current state
curl http://localhost:8080/api/v1/state > state-backup.json

# After switching backend, import
# (Manual process - copy data to new backend)
```

---

## See Also

- **[Catalog Types](./CATALOGS.md)** - Catalog configuration
- **[Configuration](./CONFIGURATION.md)** - Full configuration reference
- **[Branching](./BRANCHING.md)** - How branches use state store

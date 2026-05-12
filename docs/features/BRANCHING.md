# Branching & Tagging in Penguin 🌿

This document explains how Penguin handles Iceberg branches and tags, including important details about persistence, isolation, and current limitations.

## Overview

Apache Iceberg supports **branches** and **tags** as named references to snapshots:

- **Branch**: A mutable pointer to a snapshot, used for isolated writes (like git branches)
- **Tag**: An immutable pointer to a snapshot, used for marking releases or checkpoints

Penguin provides full API support for creating, listing, and managing these refs.

## How Iceberg Branching Works

```
┌─────────────────────────────────────────────────────────────┐
│                 ICEBERG SNAPSHOT MODEL                       │
├─────────────────────────────────────────────────────────────┤
│                                                             │
│  Snapshots are IMMUTABLE:                                   │
│  ┌──────────┐    ┌──────────┐    ┌──────────┐              │
│  │ Snap 001 │───▶│ Snap 002 │───▶│ Snap 003 │              │
│  │ 10 rows  │    │ 15 rows  │    │ 20 rows  │              │
│  └──────────┘    └──────────┘    └──────────┘              │
│       ▲                               ▲                     │
│       │                               │                     │
│  ┌────┴────┐                    ┌────┴────┐                │
│  │  tag:   │                    │ branch: │                │
│  │  v1.0   │                    │  main   │                │
│  └─────────┘                    └─────────┘                │
│                                                             │
│  Branches point to snapshots, not to data directly.        │
│  Writing creates NEW snapshots, never modifies existing.   │
│                                                             │
└─────────────────────────────────────────────────────────────┘
```

### Branch Isolation

When you create a branch and write data to it:

1. A **new snapshot** is created containing the new data
2. The **branch ref** is updated to point to the new snapshot
3. The **main branch** still points to its original snapshot
4. Reading from main sees the original data (unchanged!)

```
Before writing to staging:
┌─────────┐
│  main   │──────┬──────▶ Snapshot 001 (10 rows)
└─────────┘      │
                 │
┌─────────┐      │
│ staging │──────┘
└─────────┘

After writing 5 rows to staging:
┌─────────┐
│  main   │────────────▶ Snapshot 001 (10 rows) ← unchanged!
└─────────┘

┌─────────┐
│ staging │────────────▶ Snapshot 002 (15 rows) ← new snapshot
└─────────┘
```

This is the foundation of the **Write-Audit-Publish (WAP)** pattern.

## Storage-Level Isolation

Iceberg's branch isolation is **guaranteed at the object store level**. When you write to a branch, the isolation is real and durable:

### How Data Is Organized in S3

```
s3://bucket/warehouse/db.orders/
├── data/
│   ├── 00001-file-abc.parquet   ← Original data (both branches see this)
│   ├── 00002-file-def.parquet   ← Original data (both branches see this)  
│   └── 00003-file-xyz.parquet   ← NEW: Written to staging branch only
│
└── metadata/
    ├── 00001-initial.metadata.json     ← Initial table state
    ├── 00002-after-write.metadata.json ← After staging write
    │
    ├── snap-1001-main.avro             ← Main's manifest list
    ├── snap-1002-staging.avro          ← Staging's manifest list (includes new file)
    │
    └── manifests/
        ├── m1-original.avro            ← References files 1, 2
        └── m2-staging.avro             ← References files 1, 2, 3
```

### What Each Branch Sees

| Branch | Snapshot | Manifest List | Data Files | Rows |
|--------|----------|---------------|------------|------|
| main | 1001 | snap-1001 | file-abc, file-def | 10 |
| staging | 1002 | snap-1002 | file-abc, file-def, file-xyz | 15 |

The key insight: **Data files are shared where possible** (copy-on-write), but each branch's manifest list determines which files are visible.

### Isolation Is Guaranteed By

1. **Immutable snapshots**: Once created, a snapshot never changes
2. **Immutable data files**: Parquet files are never modified, only appended
3. **Manifest lists**: Each snapshot has its own manifest list pointing to specific files
4. **Atomic ref updates**: Branch pointers are updated atomically

This is the same isolation model as git - branches point to commits (snapshots), and commits point to file trees (manifests).

## Penguin's Role: Catalog vs Compute

Understanding the difference between catalog operations and compute operations is crucial:

### Catalog Operations (Penguin)

Penguin manages **metadata** - it reads, caches, and serves table information:

| Operation | What Penguin Does | Persisted to S3? |
|-----------|-------------------|------------------|
| Create branch | Adds ref to in-memory metadata | ❌ No |
| List branches | Returns refs from metadata | N/A (read-only) |
| Delete branch | Removes ref from in-memory metadata | ❌ No |
| Fast-forward | Updates ref's snapshot-id in memory | ❌ No |
| Query table | Reads via DataFusion from S3 | N/A (read-only) |

### SQL Endpoint Branch Operations

**Penguin's SQL endpoint now supports branch operations via custom SQL syntax:**

| SQL Syntax | Supported? | Notes |
|------------|------------|-------|
| `SELECT * FROM table` | ✅ | Queries current snapshot (main) |
| `SELECT * FROM table VERSION AS OF 'branch'` | ✅ | Query specific branch |
| `SELECT * FROM table VERSION AS OF snapshot_id` | ✅ | Query specific snapshot |
| `SHOW BRANCHES FOR namespace.table` | ✅ | List all branches |
| `SHOW SNAPSHOTS FOR namespace.table` | ✅ | List all snapshots |
| `CREATE BRANCH name ON namespace.table` | ✅ | Create from main |
| `CREATE BRANCH name ON namespace.table FROM branch` | ✅ | Create from another branch |
| `CREATE BRANCH name ON namespace.table AS OF snapshot_id` | ✅ | Create from specific snapshot |
| `DROP BRANCH name ON namespace.table` | ✅ | Delete a branch |

#### SQL Branch Examples

```bash
# List all branches
curl -X POST http://localhost:8080/api/v1/sql \
  -H "Content-Type: application/json" \
  -d '{"query": "SHOW BRANCHES FOR iceberg_catalog_dev.invoices"}'

# Create a branch from main (default)
curl -X POST http://localhost:8080/api/v1/sql \
  -H "Content-Type: application/json" \
  -H "Authorization: ApiKey your-api-key" \
  -d '{"query": "CREATE BRANCH my_feature ON iceberg_catalog_dev.invoices"}'

# Create a branch from another branch
curl -X POST http://localhost:8080/api/v1/sql \
  -H "Content-Type: application/json" \
  -H "Authorization: ApiKey your-api-key" \
  -d '{"query": "CREATE BRANCH child_feature ON iceberg_catalog_dev.invoices FROM my_feature"}'

# Query a specific branch
curl -X POST http://localhost:8080/api/v1/sql \
  -H "Content-Type: application/json" \
  -d '{"query": "SELECT * FROM invoices VERSION AS OF '\''my_feature'\'' LIMIT 10"}'

# Delete a branch
curl -X POST http://localhost:8080/api/v1/sql \
  -H "Content-Type: application/json" \
  -H "Authorization: ApiKey your-api-key" \
  -d '{"query": "DROP BRANCH my_feature ON iceberg_catalog_dev.invoices"}'
```

#### SQL vs REST API

Both the SQL endpoint and REST API share the same underlying catalog state:
- Branches created via SQL are visible in the REST API
- Branches created via REST API are visible in SQL queries
- Branch ownership is tracked consistently across both interfaces
- Authorization rules apply equally to both endpoints

### Compute Operations (Spark/Flink/PyIceberg)

Compute engines perform **data operations** - they write files and create snapshots:

| Operation | What Spark Does | Persisted to S3? |
|-----------|-----------------|------------------|
| Create branch | Writes new metadata.json with ref | ✅ Yes |
| INSERT INTO branch | Writes Parquet + manifests + snapshot | ✅ Yes |
| MERGE INTO branch | Writes Parquet + manifests + snapshot | ✅ Yes |
| DELETE FROM branch | Writes position deletes + new snapshot | ✅ Yes |

### The Key Limitation

**Penguin cannot write data to branches** because it doesn't:
- Write Parquet data files
- Create new manifest files
- Generate new snapshots
- Write new metadata.json files

To write data with branch isolation, you need a compute engine:

```python
# PySpark - writes are isolated to the staging branch
spark.sql("""
    INSERT INTO catalog.db.orders.branch_staging
    VALUES (1001, 'New Order', 99.99)
""")

# Main branch is unchanged
main_count = spark.sql("SELECT COUNT(*) FROM catalog.db.orders").first()[0]
# Still 10 rows

# Staging has the new data
staging_count = spark.sql("""
    SELECT COUNT(*) FROM catalog.db.orders VERSION AS OF 'staging'
""").first()[0]
# Now 11 rows
```

## API Reference

### Create a Branch

```bash
curl -X POST "http://localhost:8080/api/v1/namespaces/{namespace}/tables/{table}/branches/{branch}" \
  -H "Content-Type: application/json" \
  -d '{"snapshot-id": 1234567890}'
```

**Response:**
```json
{
  "ref": "staging",
  "snapshot-id": 1234567890,
  "type": "branch",
  "created-by": "analyst"
}
```

### Create a Tag

```bash
curl -X POST "http://localhost:8080/api/v1/namespaces/{namespace}/tables/{table}/tags/{tag}" \
  -H "Content-Type: application/json" \
  -d '{"snapshot-id": 1234567890}'
```

### List All Refs

```bash
curl "http://localhost:8080/api/v1/namespaces/{namespace}/tables/{table}/refs"
```

**Response:**
```json
{
  "refs": {
    "main": {"type": "branch", "snapshot-id": 1234567890},
    "staging": {"type": "branch", "snapshot-id": 1234567890},
    "v1.0": {"type": "tag", "snapshot-id": 1234567890}
  }
}
```

### Delete a Ref

```bash
curl -X DELETE "http://localhost:8080/api/v1/namespaces/{namespace}/tables/{table}/refs/{ref}"
```

### Fast-Forward a Branch

Move a branch forward to a newer snapshot:

```bash
curl -X POST "http://localhost:8080/api/v1/namespaces/{namespace}/tables/{table}/branches/{branch}/fast-forward" \
  -H "Content-Type: application/json" \
  -d '{"to-snapshot-id": 1234567891}'
```

### Cherry-Pick a Snapshot

Apply a specific snapshot to a branch:

```bash
curl -X POST "http://localhost:8080/api/v1/namespaces/{namespace}/tables/{table}/cherry-pick" \
  -H "Content-Type: application/json" \
  -d '{"branch": "main", "snapshot-id": 1234567891}'
```

## Persistence Behavior

### StateStore (Recommended)

**With StateStore configured, branches and tags persist across server restarts.** Penguin supports multiple StateStore backends:

| Backend | Use Case | Persistence |
|---------|----------|-------------|
| **DynamoDB** | AWS production deployments | ✅ Durable |
| **SQL** (PostgreSQL/MySQL) | Self-hosted deployments | ✅ Durable |
| **CosmosDB** | Azure production deployments | ✅ Durable |
| **ObjectStorage** (S3/GCS/Azure) | Serverless deployments | ✅ Durable |
| **Memory** | Development/testing only | ❌ Lost on restart |

### How StateStore Works

When you configure a StateStore:

1. **Reads** table metadata from storage (S3/GCS/Azure) on startup
2. **Reads** branch/tag refs from StateStore
3. **Writes** new refs to StateStore when created via API
4. **Merges** StateStore refs with auto-discovered refs from metadata files

```yaml
# Example: DynamoDB StateStore
catalog:
  type: glue
  state_store:
    type: dynamodb
    region: us-east-1
    table_name: penguin-refs
```

See **[STATE_STORE.md](STATE_STORE.md)** for complete configuration options.

### Without StateStore

If no StateStore is configured (or `type: memory`), branches are stored in-memory only:

| Scenario | Behavior |
|----------|----------|
| Server restart | Branches created via API are lost |
| External tools (Spark/Flink) | Won't see branches created by Penguin |
| Penguin reads external branches | ✅ Works - auto-discovery reads from metadata |

### Branches That DO Persist

Branches created by **compute engines** (Spark, Flink, Trino) that write directly to storage ARE persisted:

```python
# PySpark - this branch WILL persist to S3
spark.sql("""
    ALTER TABLE catalog.db.table 
    CREATE BRANCH staging 
    AS OF VERSION 1234567890
""")
```

### Branches from Auto-Discovery

When Penguin starts with `auto_discover_tables: true`, it reads the `refs` section from the metadata files. Any branches that exist in those files (created by Spark/Flink) will be visible:

```json
// In S3: metadata/00001-xxx.metadata.json
{
  "refs": {
    "main": {"snapshot-id": 123, "type": "branch"},
    "prod-release": {"snapshot-id": 123, "type": "branch"}  // Created by Spark
  }
}
```

## Write-Audit-Publish (WAP) Workflow

Despite the persistence limitation, Penguin fully supports WAP workflows when combined with a compute engine:

### Recommended Pattern

```
┌─────────────────────────────────────────────────────────────┐
│                    WAP WITH PENGUIN                          │
├─────────────────────────────────────────────────────────────┤
│                                                             │
│  1. CREATE BRANCH (via Spark - persists to S3)              │
│     spark.sql("ALTER TABLE t CREATE BRANCH audit_dec_24")   │
│                                                             │
│  2. WRITE DATA TO BRANCH (via Spark)                        │
│     spark.sql("INSERT INTO t.branch_audit_dec_24 ...")      │
│                                                             │
│  3. AUDIT DATA (via Penguin SQL endpoint)                   │
│     SELECT COUNT(*) FROM t VERSION AS OF 'audit_dec_24'     │
│                                                             │
│  4. PUBLISH (via Penguin API)                               │
│     POST /tables/t/branches/main/fast-forward               │
│     {"to-snapshot-id": <new_snapshot>}                      │
│                                                             │
│  5. TAG RELEASE (via Penguin API or Spark)                  │
│     POST /tables/t/tags/release_dec_24                      │
│                                                             │
└─────────────────────────────────────────────────────────────┘
```

### Pure Penguin Workflow (Non-Persistent)

For development, testing, or short-lived branches where persistence isn't needed:

```bash
# 1. Create a branch (in-memory only)
curl -X POST ".../tables/orders/branches/test-branch" \
  -d '{"snapshot-id": 123}'

# 2. Query the branch
curl -X POST ".../query" \
  -d '{"query": "SELECT * FROM orders VERSION AS OF '\''test-branch'\''"}'

# 3. Delete when done
curl -X DELETE ".../tables/orders/refs/test-branch"
```

## Branch Ownership & Access Control

Penguin tracks who creates each branch and enforces ownership rules:

| Role | Can Create | Can Delete Own | Can Delete Others |
|------|------------|----------------|-------------------|
| Viewer | ❌ | - | - |
| Analyst | ✅ | ✅ | ❌ |
| Engineer | ✅ | ✅ | ✅ |
| Admin | ✅ | ✅ | ✅ |

### Ownership Tracking

```bash
# Analyst creates a branch
curl -X POST ".../branches/my-feature" \
  -H "Authorization: ApiKey analyst-key" \
  -d '{"snapshot-id": 123}'

# Response shows owner
{"ref": "my-feature", "created-by": "analyst", ...}

# Analyst can delete their own branch
curl -X DELETE ".../refs/my-feature" -H "Authorization: ApiKey analyst-key"
# ✅ 204 No Content

# Analyst cannot delete someone else's branch
curl -X DELETE ".../refs/admin-branch" -H "Authorization: ApiKey analyst-key"
# ❌ 403 Forbidden
```

### Untracked Branches

Branches from auto-discovery or created before the server started are "untracked" - only Engineers/Admins can delete them:

```bash
# Analyst tries to delete a branch from S3 metadata
curl -X DELETE ".../refs/spark-created-branch" -H "Authorization: ApiKey analyst-key"
# ❌ 403 Forbidden: "Cannot delete untracked branch"
```

## Future Improvements

The following enhancements are planned:

1. **Metadata Write-Back**: Persist branch/tag changes directly to Iceberg metadata files
2. **Conflict Resolution UI**: Visual interface for handling merge conflicts
3. **Branch Lineage Visualization**: Graph view of branch relationships

## Summary

| Feature | Status | Notes |
|---------|--------|-------|
| Create branches via API | ✅ | Persists with StateStore |
| Create tags via API | ✅ | Persists with StateStore |
| List refs | ✅ | Combines StateStore + auto-discovered |
| Delete refs | ✅ | With ownership enforcement |
| Fast-forward | ✅ | Persists with StateStore |
| Cherry-pick | ✅ | Persists with StateStore |
| Merge branches | ✅ | Persists with StateStore |
| Auto-discover refs from S3 | ✅ | Reads from metadata files |
| StateStore persistence | ✅ | DynamoDB, SQL, CosmosDB, ObjectStorage |
| Query specific branch | ✅ | Via `VERSION AS OF` |
| Write to branch | ⚠️ | Requires Spark/Flink |

### StateStore Configuration

To persist branches across server restarts, configure a StateStore:

```yaml
catalog:
  type: glue
  region: us-east-1
  warehouse: s3://bucket/warehouse
  state_store:
    type: dynamodb  # or: sql, cosmosdb, objectstorage, memory
    region: us-east-1
    table_name: penguin-refs
```

See **[STATE_STORE.md](STATE_STORE.md)** for all backend options.

For production WAP workflows, use Spark/Flink to create branches and write data, then use Penguin for auditing and publishing.

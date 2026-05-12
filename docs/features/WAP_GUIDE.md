# Write-Audit-Publish (WAP) Pattern with Penguin

Penguin natively supports Apache Iceberg's branching and tagging features, enabling safe Write-Audit-Publish workflows for data teams.

## Overview

The Write-Audit-Publish (WAP) pattern allows you to:
1. **Write** data to an isolated branch
2. **Audit** the data for quality, completeness, and correctness
3. **Publish** the validated data to production by fast-forwarding the main branch

This ensures bad data never reaches production tables.

## Quick Start

### 1. Create a Namespace and Table

```bash
# Create namespace
curl -X POST http://localhost:8080/api/v1/namespaces \
  -H 'Content-Type: application/json' \
  -d '{"namespace": ["production"]}'

# Note: Table creation will be done via Spark/PyIceberg
# The table will automatically have a 'main' branch
```

### 2. Create an Audit Branch

```bash
# Create a branch for today's data load
curl -X POST http://localhost:8080/api/v1/namespaces/production/tables/sales/branches/audit_2024_12_16 \
  -H 'Content-Type: application/json' \
  -d '{
    "snapshot-id": 1234567890,
    "min-snapshots-to-keep": 3,
    "max-snapshot-age-ms": 86400000
  }'
```

### 3. Write Data to the Audit Branch

Using **Apache Spark**:

```python
from pyspark.sql import SparkSession

spark = SparkSession.builder \
    .appName("WAP-Example") \
    .config("spark.sql.catalog.penguin", "org.apache.iceberg.spark.SparkCatalog") \
    .config("spark.sql.catalog.penguin.type", "rest") \
    .config("spark.sql.catalog.penguin.uri", "http://localhost:8080") \
    .getOrCreate()

# Write to the audit branch
spark.sql("""
    INSERT INTO penguin.production.sales 
    BRANCH audit_2024_12_16
    SELECT * FROM staging.sales_raw
""")
```

Using **PyIceberg**:

```python
from pyiceberg.catalog import load_catalog

catalog = load_catalog("penguin", uri="http://localhost:8080")
table = catalog.load_table("production.sales")

# Write to branch
table.write.branch("audit_2024_12_16").append(df)
```

### 4. Audit the Data

```python
# Read from the audit branch
audit_df = spark.sql("""
    SELECT * FROM penguin.production.sales 
    VERSION AS OF 'audit_2024_12_16'
""")

# Run data quality checks
row_count = audit_df.count()
assert row_count > 0, "No data in audit branch"

null_check = audit_df.filter("amount IS NULL OR amount < 0").count()
assert null_check == 0, "Found invalid amounts"

duplicate_check = audit_df.groupBy("transaction_id").count().filter("count > 1").count()
assert duplicate_check == 0, "Found duplicate transactions"

print(f"✅ Audit passed: {row_count} rows validated")
```

### 5. Publish to Production

Once audits pass, fast-forward the main branch:

```bash
# Fast-forward main to the audited snapshot
curl -X POST http://localhost:8080/api/v1/namespaces/production/tables/sales/branches/main/fast-forward \
  -H 'Content-Type: application/json' \
  -d '{
    "to-snapshot-id": 1234567891
  }'
```

Or via Spark:

```python
spark.sql("""
    CALL penguin.system.fast_forward(
        'production.sales',
        'main',
        'audit_2024_12_16'
    )
""")
```

### 6. Clean Up

```bash
# Delete the audit branch after publishing
curl -X DELETE http://localhost:8080/api/v1/namespaces/production/tables/sales/refs/audit_2024_12_16
```

## REST API Reference

### Branch Operations

#### Create Branch
```bash
POST /api/v1/namespaces/{namespace}/tables/{table}/branches/{branch}
```

**Request Body:**
```json
{
  "snapshot-id": 1234567890,
  "min-snapshots-to-keep": 3,
  "max-snapshot-age-ms": 86400000
}
```

#### List Branches and Tags
```bash
GET /api/v1/namespaces/{namespace}/tables/{table}/refs
```

**Response:**
```json
{
  "refs": [
    {
      "name": "main",
      "snapshot-id": 1234567890,
      "type": "branch"
    },
    {
      "name": "audit_2024_12_16",
      "snapshot-id": 1234567891,
      "type": "branch"
    }
  ]
}
```

#### Get Branch/Tag
```bash
GET /api/v1/namespaces/{namespace}/tables/{table}/refs/{ref}
```

#### Delete Branch/Tag
```bash
DELETE /api/v1/namespaces/{namespace}/tables/{table}/refs/{ref}
```

#### Fast-Forward Branch
```bash
POST /api/v1/namespaces/{namespace}/tables/{table}/branches/{branch}/fast-forward
```

**Request Body:**
```json
{
  "to-snapshot-id": 1234567891
}
```

### Tag Operations

#### Create Tag
```bash
POST /api/v1/namespaces/{namespace}/tables/{table}/tags/{tag}
```

**Request Body:**
```json
{
  "snapshot-id": 1234567890
}
```

Tags are immutable references useful for marking release points or checkpoints.

## Advanced Patterns

### Daily WAP Pipeline

```python
from datetime import datetime

def daily_wap_pipeline(date: str):
    branch_name = f"audit_{date}"
    
    # 1. Create audit branch
    create_branch(table, branch_name, latest_snapshot_id)
    
    # 2. Write data
    write_to_branch(table, branch_name, data)
    
    # 3. Run audits
    if run_audits(table, branch_name):
        # 4. Publish
        fast_forward("main", branch_name)
        
        # 5. Tag the release
        create_tag(table, f"release_{date}", snapshot_id)
    else:
        # Audit failed - investigate
        raise Exception("Data quality check failed")
    
    # 6. Cleanup
    delete_branch(table, branch_name)

# Run daily
daily_wap_pipeline(datetime.now().strftime("%Y_%m_%d"))
```

### Multi-Stage Approval

```python
# Stage 1: Write to dev branch
write_to_branch("sales", "dev_etl", data)

# Stage 2: Data engineer reviews -> promote to staging
if engineer_approves():
    fast_forward("staging", "dev_etl")
    
# Stage 3: Data quality checks on staging
if quality_checks_pass("staging"):
    # Stage 4: Business review
    if business_approves("staging"):
        # Publish to production
        fast_forward("main", "staging")
        create_tag("sales", f"prod_release_{date}", snapshot_id)
```

### Rollback Strategy

```python
# Tag before risky changes
create_tag("sales", "before_migration", current_snapshot_id)

# Perform migration
apply_schema_changes()

# If issues found, rollback by fast-forwarding to tag
fast_forward("main", "before_migration")
```

## Integration Examples

### Airflow DAG

```python
from airflow import DAG
from airflow.operators.python import PythonOperator
from datetime import datetime, timedelta

def write_to_audit_branch(**context):
    branch = f"audit_{context['ds_nodash']}"
    # Write data to audit branch
    ...

def run_data_quality_checks(**context):
    branch = f"audit_{context['ds_nodash']}"
    # Run checks
    ...

def publish_to_main(**context):
    branch = f"audit_{context['ds_nodash']}"
    # Fast-forward main
    ...

with DAG('sales_wap_pipeline', 
         schedule_interval='@daily',
         start_date=datetime(2024, 12, 1)) as dag:
    
    write = PythonOperator(task_id='write_audit', python_callable=write_to_audit_branch)
    audit = PythonOperator(task_id='audit_data', python_callable=run_data_quality_checks)
    publish = PythonOperator(task_id='publish_main', python_callable=publish_to_main)
    
    write >> audit >> publish
```

### dbt Integration

```sql
-- models/staging/stg_sales.sql
{{ config(
    materialized='incremental',
    iceberg_branch='audit_{{ run_started_at.strftime("%Y_%m_%d") }}'
) }}

SELECT * FROM {{ source('raw', 'sales') }}
WHERE date = '{{ ds }}'
```

## Best Practices

1. **Always use branches for new data loads**: Never write directly to main in production
2. **Implement automated audits**: Use CI/CD pipelines to run quality checks
3. **Tag releases**: Create tags for every production release for easy rollback
4. **Set retention policies**: Configure `min-snapshots-to-keep` and `max-snapshot-age-ms` on branches
5. **Clean up old branches**: Delete audit branches after publishing to reduce metadata overhead
6. **Monitor branch lifecycle**: Alert if audit branches exist for too long (may indicate stalled pipelines)
7. **Configure StateStore**: For production WAP workflows, use a persistent StateStore backend

## StateStore Configuration

For production WAP workflows, configure a StateStore to persist branches across server restarts:

```yaml
catalog:
  type: glue  # or rest
  region: us-east-1
  state_store:
    type: dynamodb  # or: sql, cosmosdb, objectstorage
    region: us-east-1
    table_name: penguin-refs
```

### Supported Backends

| Backend | Configuration | Best For |
|---------|---------------|----------|
| **DynamoDB** | `type: dynamodb` | AWS deployments |
| **SQL** | `type: sql` | Self-hosted with PostgreSQL/MySQL |
| **CosmosDB** | `type: cosmosdb` | Azure deployments |
| **ObjectStorage** | `type: objectstorage` | Serverless deployments |

See **[STATE_STORE.md](STATE_STORE.md)** for complete configuration options.

## Benefits

- ✅ **Data Quality**: Catch errors before they reach production
- ✅ **Audit Trail**: Complete history of all data changes
- ✅ **Easy Rollback**: Fast-forward to previous snapshots/tags
- ✅ **Zero Downtime**: Readers on main are unaffected during audits
- ✅ **Compliance**: Meet regulatory requirements with audit branches
- ✅ **Collaboration**: Multiple teams can work on different branches

## Troubleshooting

### Branch already exists
```bash
# Error: Branch audit_2024_12_16 already exists
# Solution: Use a different branch name or delete the existing one
curl -X DELETE http://localhost:8080/api/v1/namespaces/production/tables/sales/refs/audit_2024_12_16
```

### Snapshot not found
```bash
# Error: Snapshot 1234567890 not found
# Solution: Verify the snapshot ID exists
curl http://localhost:8080/api/v1/namespaces/production/tables/sales | jq '.snapshots'
```

### Cannot delete main branch
The main branch is protected and cannot be deleted. Use fast-forward to update it.

## Learn More

- [Apache Iceberg Branching](https://iceberg.apache.org/docs/latest/branching/)
- [Iceberg REST Catalog Spec](https://github.com/apache/iceberg/blob/main/open-api/rest-catalog-open-api.yaml)
- [Write-Audit-Publish Pattern](https://iceberg.apache.org/docs/latest/spark-writes/#write-audit-publish)

## Auto-Discovery Integration

When using Penguin's auto-discovery feature, tables discovered from S3/GCS/Azure automatically have their branch and tag information loaded from the Iceberg metadata. This means:

1. **Existing WAP branches are preserved**: If tables created by Spark have branches, they're available in Penguin
2. **Tags are loaded**: Any release tags created externally are accessible
3. **Snapshot tracking**: Current snapshot ID and count are tracked for each table

### Check Discovery Status

```bash
# See all discovered tables with their snapshot and ref information
curl http://localhost:8080/api/v1/state | jq

# Response includes:
# - current_snapshot_id: The latest snapshot
# - snapshot_count: Total number of snapshots
# - metadata_location: Path to the metadata file
```

### Sync to Pick Up External Changes

If WAP operations are performed by external tools (Spark, Flink), trigger a sync to update Penguin's state:

```bash
curl -X POST http://localhost:8080/api/v1/sync
```

This ensures Penguin reflects the latest branches, tags, and snapshots from the Iceberg metadata files.

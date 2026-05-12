# penguin-query

SQL query engine built on Apache DataFusion.

## Overview

`penguin-query` provides SQL query execution for Iceberg tables, enabling analytical queries directly against data stored in S3, GCS, Azure, or local filesystem. It's built on [Apache DataFusion](https://arrow.apache.org/datafusion/) for high performance.

## Features

- **Full SQL Support**: SELECT, WHERE, GROUP BY, ORDER BY, LIMIT, JOINs
- **Aggregations**: COUNT, SUM, AVG, MIN, MAX, and more
- **Direct Cloud Storage Access**: Query Parquet files from S3/GCS/Azure
- **Arrow Integration**: Results returned as Arrow RecordBatches
- **Branch Queries**: Query specific branches with `VERSION AS OF`
- **Configurable Parallelism**: Control CPU and memory usage

## Quick Start

```rust
use penguin_query::QueryEngine;
use penguin_catalog::memory::MemoryCatalog;
use penguin_storage::FileIO;
use std::sync::Arc;

// Create catalog and storage
let catalog = Arc::new(MemoryCatalog::new());
let file_io = Arc::new(FileIO::from_url("s3://my-bucket")?);

// Create query engine
let engine = QueryEngine::new(catalog, file_io);

// Execute SQL
let results = engine.execute_sql("SELECT * FROM my_namespace.my_table LIMIT 10").await?;

// Results are Arrow RecordBatches
for batch in results {
    println!("Got {} rows", batch.num_rows());
}
```

## QueryEngineBuilder

For fine-grained configuration:

```rust
use penguin_query::QueryEngineBuilder;

let engine = QueryEngineBuilder::new()
    .with_catalog(catalog)
    .with_file_io(file_io)
    .with_parallelism(8)              // Use 8 CPU cores
    .with_batch_size(8192)            // 8K rows per batch
    .with_memory_limit_gb(4)          // 4GB memory limit
    .enable_information_schema(true)  // Enable SHOW TABLES, etc.
    .build()?;
```

## SQL Examples

### Basic Queries

```sql
-- Select all columns
SELECT * FROM my_db.orders LIMIT 10

-- Select specific columns with filter
SELECT order_id, customer, amount 
FROM my_db.orders 
WHERE status = 'pending'

-- Order by column
SELECT * FROM my_db.sales 
ORDER BY order_date DESC 
LIMIT 5
```

### Aggregations

```sql
-- Count records
SELECT COUNT(*) as total FROM my_db.orders

-- Sum and average
SELECT 
    region, 
    SUM(amount) as total_sales, 
    AVG(amount) as avg_sale
FROM my_db.sales 
GROUP BY region 
ORDER BY total_sales DESC

-- Multiple grouping columns
SELECT product, region, SUM(quantity) as qty 
FROM my_db.sales 
GROUP BY product, region
```

### Joins

```sql
SELECT 
    o.order_id,
    c.customer_name,
    o.amount
FROM my_db.orders o
JOIN my_db.customers c ON o.customer_id = c.id
WHERE o.status = 'completed'
```

### Time Travel (Branch Queries)

```sql
-- Query specific branch
SELECT * FROM orders VERSION AS OF 'staging'

-- Query specific snapshot
SELECT * FROM orders VERSION AS OF 1234567890
```

## Branch SQL Commands

Penguin extends standard SQL with Iceberg-specific commands:

```sql
-- List all branches
SHOW BRANCHES FOR namespace.table

-- List all snapshots
SHOW SNAPSHOTS FOR namespace.table

-- Create branch from main
CREATE BRANCH feature ON namespace.table

-- Create branch from another branch
CREATE BRANCH child ON namespace.table FROM feature

-- Create branch from specific snapshot
CREATE BRANCH hotfix ON namespace.table AS OF 1234567890

-- Delete a branch
DROP BRANCH feature ON namespace.table

-- Merge branches
MERGE BRANCH feature INTO main FOR namespace.table

-- Fast-forward
FAST-FORWARD main TO feature FOR namespace.table

-- Cherry-pick
CHERRY-PICK 1234567890 TO main FOR namespace.table
```

## Output Formats

### Arrow RecordBatches (Programmatic)

```rust
let batches = engine.execute_sql("SELECT * FROM orders").await?;
for batch in batches {
    // Process Arrow RecordBatch
    let ids: &Int64Array = batch.column(0).as_any().downcast_ref().unwrap();
}
```

### JSON (REST API)

```json
{
  "status": "success",
  "data": [
    {"order_id": 1001, "customer": "Alice", "amount": 99.99}
  ],
  "rows_affected": 1
}
```

### Table Format (Human Readable)

```
+----------+----------+--------+
| order_id | customer | amount |
+----------+----------+--------+
| 1001     | Alice    | 99.99  |
| 1002     | Bob      | 149.50 |
+----------+----------+--------+
```

## Architecture

```
┌─────────────────────────────────────────────────────────────┐
│                      QueryEngine                             │
│  - SQL parsing and planning                                  │
│  - Branch SQL command handling                               │
└─────────────────────────────────────────────────────────────┘
                              │
                              ▼
┌─────────────────────────────────────────────────────────────┐
│               PenguinCatalogProvider                         │
│  - Bridges Penguin catalog to DataFusion                     │
│  - Namespace/table resolution                                │
└─────────────────────────────────────────────────────────────┘
                              │
                              ▼
┌─────────────────────────────────────────────────────────────┐
│               IcebergTableProvider                           │
│  - Provides table schema to DataFusion                       │
│  - Executes Parquet scans from cloud storage                 │
└─────────────────────────────────────────────────────────────┘
                              │
                              ▼
┌─────────────────────────────────────────────────────────────┐
│                  Apache DataFusion                           │
│  - Query optimization                                        │
│  - Parallel execution                                        │
│  - Aggregation and joining                                   │
└─────────────────────────────────────────────────────────────┘
```

## Supported Data Types

| Iceberg Type | SQL Type | Notes |
|--------------|----------|-------|
| `boolean` | BOOLEAN | |
| `int` | INTEGER | 32-bit |
| `long` | BIGINT | 64-bit |
| `float` | REAL | 32-bit |
| `double` | DOUBLE | 64-bit |
| `decimal` | DECIMAL | Configurable precision |
| `string` | VARCHAR | |
| `date` | DATE | |
| `time` | TIME | |
| `timestamp` | TIMESTAMP | |
| `binary` | VARBINARY | |
| `uuid` | VARCHAR | Stored as string |

## Performance Tips

1. **Use LIMIT**: Avoid scanning entire tables for exploration
2. **Filter Early**: Put filters in WHERE clause for predicate pushdown
3. **Select Columns**: Only select needed columns to minimize I/O
4. **Tune Parallelism**: Set based on available CPU cores
5. **Memory Limits**: Configure for your workload to prevent OOM

## Usage

Add to your `Cargo.toml`:

```toml
[dependencies]
penguin-query = { path = "../penguin-query" }
```

## Related Documentation

- [SQL Features](../features/SQL.md)
- [Branching & Time Travel](../features/BRANCHING.md)

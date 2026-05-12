# SQL Query Engine

Penguin includes a powerful SQL query engine built on [Apache DataFusion](https://arrow.apache.org/datafusion/), enabling analytical SQL queries directly against Iceberg tables.

## Overview

Query your Iceberg tables via HTTP without external tools like Spark or Trino:

```bash
curl -X POST http://localhost:8080/api/v1/sql \
  -H "Content-Type: application/json" \
  -d '{"query": "SELECT * FROM namespace.table LIMIT 10"}'
```

## Features

- **Full SQL Support**: SELECT, WHERE, GROUP BY, ORDER BY, LIMIT, JOINs
- **Aggregations**: COUNT, SUM, AVG, MIN, MAX, STDDEV, and more
- **Direct Cloud Storage Access**: Query Parquet files from S3/GCS/Azure
- **Time Travel**: Query specific branches or snapshots
- **Branch Management**: Create/delete branches via SQL

---

## SQL Syntax

### Basic Queries

```sql
-- Select all columns
SELECT * FROM namespace.table LIMIT 10

-- Select specific columns with filter
SELECT order_id, customer, amount 
FROM namespace.orders 
WHERE status = 'pending'

-- Ordering
SELECT * FROM namespace.sales 
ORDER BY order_date DESC 
LIMIT 5
```

### Aggregations

```sql
-- Count
SELECT COUNT(*) as total FROM namespace.orders

-- Multiple aggregations
SELECT 
    region, 
    COUNT(*) as orders,
    SUM(amount) as total_sales, 
    AVG(amount) as avg_order
FROM namespace.sales 
GROUP BY region 
ORDER BY total_sales DESC

-- Having clause
SELECT product, SUM(quantity) as qty 
FROM namespace.sales 
GROUP BY product 
HAVING SUM(quantity) > 100
```

### Joins

```sql
SELECT 
    o.order_id,
    c.customer_name,
    o.amount
FROM namespace.orders o
JOIN namespace.customers c ON o.customer_id = c.id
WHERE o.status = 'completed'
```

### Subqueries

```sql
SELECT * FROM namespace.orders
WHERE customer_id IN (
    SELECT id FROM namespace.customers WHERE region = 'West'
)
```

---

## Time Travel Queries

Query data at specific branches or snapshots:

```sql
-- Query a branch
SELECT * FROM orders VERSION AS OF 'staging'

-- Query a specific snapshot
SELECT * FROM orders VERSION AS OF 1234567890

-- Compare branches
SELECT 
    'main' as branch, COUNT(*) as cnt 
FROM orders VERSION AS OF 'main'
UNION ALL
SELECT 
    'staging' as branch, COUNT(*) as cnt 
FROM orders VERSION AS OF 'staging'
```

---

## Branch SQL Commands

Penguin extends standard SQL with Iceberg-specific commands:

### Show Branches

```sql
SHOW BRANCHES FOR namespace.table
```

Response:
```json
{
  "status": "success",
  "data": [
    {"name": "main", "type": "branch", "snapshot_id": 123},
    {"name": "staging", "type": "branch", "snapshot_id": 124}
  ]
}
```

### Show Snapshots

```sql
SHOW SNAPSHOTS FOR namespace.table
```

### Create Branch

```sql
-- From main (default)
CREATE BRANCH staging ON namespace.table

-- From another branch
CREATE BRANCH feature ON namespace.table FROM staging

-- From specific snapshot
CREATE BRANCH hotfix ON namespace.table AS OF 1234567890
```

### Drop Branch

```sql
DROP BRANCH staging ON namespace.table
```

### Merge Branches

```sql
MERGE BRANCH feature INTO main FOR namespace.table
```

### Fast-Forward

```sql
FAST-FORWARD main TO staging FOR namespace.table
```

### Cherry-Pick

```sql
CHERRY-PICK 1234567890 TO main FOR namespace.table
```

---

## Output Formats

### JSON Format (Default)

```bash
curl -X POST http://localhost:8080/api/v1/sql \
  -H "Content-Type: application/json" \
  -d '{"query": "SELECT * FROM ns.table LIMIT 2", "format": "json"}'
```

```json
{
  "status": "success",
  "data": [
    {"order_id": 1001, "customer": "Alice", "amount": 99.99},
    {"order_id": 1002, "customer": "Bob", "amount": 149.50}
  ],
  "rows_affected": 2
}
```

### Table Format

```bash
curl -X POST http://localhost:8080/api/v1/sql \
  -H "Content-Type: application/json" \
  -d '{"query": "SELECT * FROM ns.table LIMIT 2", "format": "table"}'
```

```json
{
  "status": "success",
  "data": "+----------+----------+--------+\n| order_id | customer | amount |\n+----------+----------+--------+\n| 1001     | Alice    | 99.99  |\n| 1002     | Bob      | 149.50 |\n+----------+----------+--------+"
}
```

---

## Metadata Queries

### Show Tables

```sql
SHOW TABLES
```

### Describe Schema

```sql
SELECT column_name, data_type 
FROM information_schema.columns 
WHERE table_name = 'orders'
```

---

## Supported Data Types

| Iceberg Type | SQL Type | JSON Output |
|--------------|----------|-------------|
| `boolean` | BOOLEAN | `true`/`false` |
| `int` | INTEGER | `123` |
| `long` | BIGINT | `1234567890` |
| `float` | REAL | `3.14` |
| `double` | DOUBLE | `3.14159265359` |
| `decimal` | DECIMAL | `"123.45"` |
| `string` | VARCHAR | `"hello"` |
| `date` | DATE | `"2024-01-15"` |
| `timestamp` | TIMESTAMP | `"2024-01-15T10:30:00Z"` |
| `binary` | VARBINARY | Base64 |
| `uuid` | VARCHAR | `"550e8400-..."` |

---

## Table Naming

Tables are referenced as `{namespace}.{table_name}`:

```sql
-- Single namespace
SELECT * FROM production.orders

-- Works from any namespace
SELECT * FROM analytics.events
JOIN production.customers ON ...
```

---

## Performance Tips

1. **Use LIMIT** — Avoid scanning entire tables
2. **Filter Early** — WHERE clauses enable predicate pushdown
3. **Select Columns** — Only select needed columns to minimize I/O
4. **Use Aggregations** — Push computation to the engine

### Query Optimization

DataFusion automatically optimizes queries:
- **Predicate Pushdown** — Filters applied at scan level
- **Projection Pruning** — Only requested columns are read
- **Parallel Execution** — Queries run across CPU cores

---

## Error Handling

```json
{
  "status": "error",
  "message": "Table not found: namespace.nonexistent"
}
```

Common errors:
- **Table not found** — Check namespace and table name
- **Column not found** — Verify column exists in schema
- **Syntax error** — Check SQL syntax
- **Permission denied** — Check authentication

---

## Examples

### Analytics Query

```bash
curl -X POST http://localhost:8080/api/v1/sql \
  -H "Authorization: ApiKey your-key" \
  -H "Content-Type: application/json" \
  -d '{
    "query": "SELECT product, region, SUM(amount) as revenue FROM sales.orders WHERE order_date >= '\''2024-01-01'\'' GROUP BY product, region ORDER BY revenue DESC LIMIT 10"
  }'
```

### Branch Comparison

```bash
curl -X POST http://localhost:8080/api/v1/sql \
  -H "Authorization: ApiKey your-key" \
  -H "Content-Type: application/json" \
  -d '{
    "query": "SELECT '\''main'\'' as branch, COUNT(*) FROM orders VERSION AS OF '\''main'\'' UNION ALL SELECT '\''staging'\'', COUNT(*) FROM orders VERSION AS OF '\''staging'\''"
  }'
```

### Create and Query Branch

```bash
# Create branch
curl -X POST http://localhost:8080/api/v1/sql \
  -H "Authorization: ApiKey your-key" \
  -H "Content-Type: application/json" \
  -d '{"query": "CREATE BRANCH feature ON prod.orders"}'

# Query branch
curl -X POST http://localhost:8080/api/v1/sql \
  -H "Content-Type: application/json" \
  -d '{"query": "SELECT COUNT(*) FROM orders VERSION AS OF '\''feature'\''"}'
```

---

## Related Documentation

- [Query Engine Crate](../crates/penguin-query.md)
- [Branching & Time Travel](BRANCHING.md)
- [API Reference](../integration/API_REFERENCE.md)

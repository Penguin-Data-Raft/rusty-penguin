# REST API Reference

Complete reference for Penguin's REST API endpoints.

## Base URL

```
http://localhost:8080
```

## Authentication

Most endpoints require authentication. Pass credentials via headers:

```bash
# API Key
curl -H "Authorization: ApiKey your-api-key" ...

# JWT Token
curl -H "Authorization: Bearer your-jwt-token" ...
```

**Unauthenticated endpoints:** `/health`, `/metrics`, `/api/v1/config`

---

## Namespace Operations

### List Namespaces

```http
GET /api/v1/namespaces
```

**Response:**
```json
{
  "namespaces": [["production"], ["staging"], ["analytics"]]
}
```

### Create Namespace

```http
POST /api/v1/namespaces
Content-Type: application/json

{
  "namespace": ["production"],
  "properties": {
    "owner": "data-team",
    "description": "Production tables"
  }
}
```

### Get Namespace

```http
GET /api/v1/namespaces/{namespace}
```

**Response:**
```json
{
  "namespace": ["production"],
  "properties": {
    "owner": "data-team"
  }
}
```

### Drop Namespace

```http
DELETE /api/v1/namespaces/{namespace}
```

---

## Table Operations

### List Tables

```http
GET /api/v1/namespaces/{namespace}/tables
```

**Response:**
```json
{
  "identifiers": [
    {"namespace": ["production"], "name": "orders"},
    {"namespace": ["production"], "name": "customers"}
  ]
}
```

### Create Table

```http
POST /api/v1/namespaces/{namespace}/tables
Content-Type: application/json

{
  "name": "orders",
  "schema": {
    "schema-id": 0,
    "fields": [
      {"id": 1, "name": "order_id", "required": true, "type": "long"},
      {"id": 2, "name": "customer", "required": true, "type": "string"},
      {"id": 3, "name": "amount", "required": true, "type": "double"}
    ]
  }
}
```

### Get Table Metadata

```http
GET /api/v1/namespaces/{namespace}/tables/{table}
```

**Response:**
```json
{
  "metadata-location": "s3://bucket/warehouse/production/orders/metadata/v1.metadata.json",
  "metadata": {
    "format-version": 2,
    "table-uuid": "550e8400-e29b-41d4-a716-446655440000",
    "location": "s3://bucket/warehouse/production/orders",
    "current-snapshot-id": 1234567890,
    "schemas": [...],
    "snapshots": [...]
  }
}
```

### Drop Table

```http
DELETE /api/v1/namespaces/{namespace}/tables/{table}
```

**Query Parameters:**
- `purgeRequested=true` — Permanently delete table data

### Register Existing Table

```http
POST /api/v1/namespaces/{namespace}/register
Content-Type: application/json

{
  "name": "existing_table",
  "metadata-location": "s3://bucket/warehouse/db/table/metadata/v1.metadata.json"
}
```

---

## Branch Operations

### List All Refs

```http
GET /api/v1/namespaces/{namespace}/tables/{table}/refs
```

**Response:**
```json
{
  "refs": {
    "main": {
      "type": "branch",
      "snapshot-id": 1234567890
    },
    "staging": {
      "type": "branch",
      "snapshot-id": 1234567890
    },
    "v1.0": {
      "type": "tag",
      "snapshot-id": 1234567890
    }
  }
}
```

### Create Branch

```http
POST /api/v1/namespaces/{namespace}/tables/{table}/branches/{branch}
Content-Type: application/json

{
  "snapshot-id": 1234567890,
  "min-snapshots-to-keep": 10,
  "max-snapshot-age-ms": 86400000
}
```

**Alternative — Create from another branch:**
```json
{
  "from-branch": "main"
}
```

**Response:**
```json
{
  "ref": "staging",
  "type": "branch",
  "snapshot-id": 1234567890,
  "created-by": "admin"
}
```

### Get Ref Details

```http
GET /api/v1/namespaces/{namespace}/tables/{table}/refs/{ref}
```

### Delete Ref

```http
DELETE /api/v1/namespaces/{namespace}/tables/{table}/refs/{ref}
```

**Permissions:**
- Viewers: ❌
- Analysts: Own branches only
- Engineers/Admins: Any branch (except `main` for Engineers)

### Fast-Forward Branch

Move a branch forward to a newer snapshot:

```http
POST /api/v1/namespaces/{namespace}/tables/{table}/branches/{branch}/fast-forward
Content-Type: application/json

{
  "to-snapshot-id": 1234567891
}
```

**Or fast-forward to another branch:**
```json
{
  "to-branch": "staging"
}
```

### Cherry-Pick Snapshot

Apply a specific snapshot to a branch:

```http
POST /api/v1/namespaces/{namespace}/tables/{table}/cherry-pick
Content-Type: application/json

{
  "branch": "main",
  "snapshot-id": 1234567891
}
```

---

## Tag Operations

### Create Tag

```http
POST /api/v1/namespaces/{namespace}/tables/{table}/tags/{tag}
Content-Type: application/json

{
  "snapshot-id": 1234567890
}
```

**Response:**
```json
{
  "ref": "v1.0",
  "type": "tag",
  "snapshot-id": 1234567890
}
```

### Delete Tag

```http
DELETE /api/v1/namespaces/{namespace}/tables/{table}/refs/{tag}
```

---

## Merge Operations

### Merge Branches

```http
POST /api/v1/namespaces/{namespace}/tables/{table}/merge
Content-Type: application/json

{
  "source-branch": "feature",
  "target-branch": "main"
}
```

**Response:**
```json
{
  "source-branch": "feature",
  "target-branch": "main",
  "source-snapshot-id": 1234567891,
  "result-snapshot-id": 1234567892,
  "status": "success"
}
```

---

## SQL Endpoint

### Execute SQL

```http
POST /api/v1/sql
Content-Type: application/json

{
  "query": "SELECT * FROM namespace.table LIMIT 10",
  "format": "json"
}
```

**Format options:** `json` (default), `table`

**Response (JSON format):**
```json
{
  "status": "success",
  "data": [
    {"order_id": 1001, "customer": "Alice", "amount": 99.99}
  ],
  "rows_affected": 1
}
```

**Response (Table format):**
```json
{
  "status": "success",
  "data": "+----------+----------+--------+\n| order_id | customer | amount |\n..."
}
```

### SQL Branch Commands

```bash
# Show branches
{"query": "SHOW BRANCHES FOR namespace.table"}

# Create branch
{"query": "CREATE BRANCH staging ON namespace.table"}

# Query branch
{"query": "SELECT * FROM table VERSION AS OF 'staging'"}

# Drop branch
{"query": "DROP BRANCH staging ON namespace.table"}
```

---

## Discovery & State

### Get Catalog State

```http
GET /api/v1/state
```

**Response:**
```json
{
  "tables": {
    "production.orders": {
      "namespace": "production",
      "table_name": "orders",
      "metadata_location": "s3://...",
      "current_snapshot_id": 1234567890,
      "snapshot_count": 5
    }
  }
}
```

### Trigger Sync

Force re-discovery of tables from storage:

```http
POST /api/v1/sync
```

**Response:**
```json
{
  "new_tables": ["production.new_table"],
  "updated_tables": ["production.orders"],
  "errors": [],
  "total_tables": 10
}
```

---

## Health & Metrics

### Health Check

```http
GET /health
```

**Response:**
```json
{
  "status": "healthy",
  "version": "0.1.0"
}
```

### Prometheus Metrics

```http
GET /metrics
```

---

## Error Responses

All errors follow this format:

```json
{
  "error": {
    "message": "Table not found: production.nonexistent",
    "type": "NoSuchTableException",
    "code": 404
  }
}
```

### Common Error Codes

| Code | Type | Description |
|------|------|-------------|
| 400 | BadRequest | Invalid request body |
| 401 | Unauthorized | Missing or invalid credentials |
| 403 | Forbidden | Insufficient permissions |
| 404 | NotFound | Namespace/table/ref not found |
| 409 | Conflict | Resource already exists |
| 500 | InternalError | Server error |

---

## Rate Limiting

No rate limiting is applied by default. For production, consider adding rate limiting via a reverse proxy (nginx, envoy).

## Pagination

List endpoints return all results by default. For large catalogs, consider filtering or implementing pagination at the proxy level.

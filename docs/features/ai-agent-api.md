# AI Agent API

The Penguin Iceberg Catalog includes a dedicated API for AI agents, designed to make it easy for LLMs and AI assistants to explore and interact with your data catalog.

## Overview

The AI Agent API provides:
- **Tool Discovery**: List available tools and their parameters
- **Catalog Exploration**: Browse namespaces and tables
- **Schema Introspection**: Understand table structures
- **SQL Generation**: Get example queries for tables

## Endpoints

### List Available Tools
```
GET /api/v1/ai/tools
```

Returns a list of all available AI agent tools with descriptions, parameters, and examples. This is the starting point for AI agents to understand what operations are available.

**Response:**
```json
{
  "version": "1.0",
  "description": "Penguin Iceberg Catalog AI Agent API",
  "tools": [
    {
      "name": "catalog_overview",
      "description": "Get a high-level overview of the entire catalog...",
      "parameters": [],
      "returns": "Object containing catalog name, counts, and namespace summaries",
      "example": {...}
    }
  ]
}
```

### Catalog Overview
```
GET /api/v1/ai/catalog
```

Returns a high-level overview of the entire catalog including all namespaces and the tables within each namespace.

**Response:**
```json
{
  "catalog_name": "iceberg",
  "total_namespaces": 3,
  "total_tables": 12,
  "namespaces": [
    {
      "name": "analytics",
      "table_count": 5,
      "tables": ["customers", "orders", "products", "events", "sessions"]
    }
  ]
}
```

### List Tables
```
GET /api/v1/ai/tables?namespace=analytics&include_schema=true&limit=100
```

List all tables with optional filtering by namespace. Can include schema information for each table.

**Query Parameters:**
- `namespace` (optional): Filter by namespace (supports glob patterns like `sales*`)
- `include_schema` (optional): Include schema information (default: false)
- `limit` (optional): Maximum number of results (default: 100)

**Response:**
```json
{
  "tables": [
    {
      "namespace": "analytics",
      "name": "customers",
      "full_name": "analytics.customers",
      "schema": {...}
    }
  ],
  "count": 5,
  "limit": 100,
  "truncated": false
}
```

### Search Catalog
```
GET /api/v1/ai/search?q=customer&limit=20
```

Search for tables and namespaces by name.

**Query Parameters:**
- `q` (required): Search query
- `limit` (optional): Maximum results (default: 20)

**Response:**
```json
{
  "query": "customer",
  "results": {
    "namespaces": [],
    "tables": [
      {
        "namespace": "analytics",
        "name": "customers",
        "full_name": "analytics.customers",
        "type": "table"
      }
    ]
  },
  "total_matches": 1
}
```

### Get Table Schema
```
GET /api/v1/ai/schema/{namespace}/{table}
```

Get detailed schema information for a specific table.

**Response:**
```json
{
  "namespace": "analytics",
  "table": "customers",
  "schema_id": 0,
  "summary": "Table with 5 columns: id (long), name (string), email (string), created_at (timestamp), status (string)",
  "fields": [
    {
      "name": "id",
      "type": "long",
      "required": true,
      "description": "Primary key"
    }
  ],
  "field_count": 5,
  "sql_create": "CREATE TABLE analytics.customers (...)"
}
```

### Describe Table
```
GET /api/v1/ai/describe/{namespace}/{table}
```

Get comprehensive table information including schema, partitioning, properties, and branches.

**Response:**
```json
{
  "namespace": "analytics",
  "name": "customers",
  "full_name": "analytics.customers",
  "schema": {
    "schema_id": 0,
    "fields": [...],
    "summary": "5 columns: id, name, email"
  },
  "partition_spec": {...},
  "properties": {...},
  "location": "s3://bucket/warehouse/analytics/customers",
  "current_snapshot_id": 1234567890,
  "branches": ["main", "feature/update-schema"],
  "tags": ["release-2024-01"]
}
```

### Generate SQL Examples
```
GET /api/v1/ai/sql-examples/{namespace}/{table}
```

Generate example SQL queries for a table based on its schema.

**Response:**
```json
{
  "table": "analytics.customers",
  "examples": {
    "select_all": "SELECT * FROM analytics.customers LIMIT 100;",
    "select_columns": "SELECT id, name FROM analytics.customers;",
    "filter": "SELECT * FROM analytics.customers WHERE status = 'active';",
    "aggregation": "SELECT COUNT(*), SUM(total), AVG(total) FROM analytics.orders;",
    "count": "SELECT COUNT(*) as total_rows FROM analytics.customers;"
  },
  "columns": ["id", "name", "email", "created_at", "status"],
  "tips": [
    "Use LIMIT to restrict the number of rows returned",
    "Iceberg tables support time travel using AS OF syntax",
    "You can query specific branches using branch hints"
  ]
}
```

## Authentication

All AI Agent API endpoints require authentication. You can use:
- **API Key**: Include in the `Authorization` header
- **Bearer Token**: JWT token in the `Authorization` header

Example:
```bash
curl -H "Authorization: Bearer your-token" \
  https://your-catalog/api/v1/ai/catalog
```

## Usage with AI Assistants

### MCP (Model Context Protocol)

The AI Agent API is designed to work well with MCP-compatible AI assistants. The `/api/v1/ai/tools` endpoint provides tool descriptions that can be used to configure MCP tools.

### LangChain / LlamaIndex

You can easily integrate these endpoints as custom tools:

```python
from langchain.tools import Tool

catalog_tool = Tool(
    name="catalog_overview",
    description="Get a high-level overview of the data catalog",
    func=lambda _: requests.get(
        "https://your-catalog/api/v1/ai/catalog",
        headers={"Authorization": f"Bearer {token}"}
    ).json()
)
```

### OpenAI Function Calling

The tool descriptions from `/api/v1/ai/tools` can be converted to OpenAI function schemas:

```python
# Fetch tools from the API
tools_response = requests.get("https://your-catalog/api/v1/ai/tools", headers=headers)
tools = tools_response.json()["tools"]

# Convert to OpenAI format
openai_functions = [
    {
        "name": tool["name"],
        "description": tool["description"],
        "parameters": {
            "type": "object",
            "properties": {
                p["name"]: {"type": p["type"], "description": p["description"]}
                for p in tool["parameters"]
            },
            "required": [p["name"] for p in tool["parameters"] if p["required"]]
        }
    }
    for tool in tools
]
```

## Best Practices

1. **Start with catalog overview**: Use `/api/v1/ai/catalog` first to understand what data is available
2. **Use search for discovery**: When looking for specific data, use `/api/v1/ai/search`
3. **Check schemas before querying**: Use `/api/v1/ai/schema/{namespace}/{table}` to understand column types
4. **Leverage SQL examples**: Use `/api/v1/ai/sql-examples/{namespace}/{table}` to generate correct queries
5. **Cache results appropriately**: Catalog structure doesn't change frequently, so caching is safe

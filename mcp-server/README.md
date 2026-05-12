# Penguin Catalog MCP Server

A high-performance MCP (Model Context Protocol) server that connects AI assistants like Claude Desktop to your Penguin Iceberg Catalog.

## Features

- **Catalog Exploration**: Browse namespaces and tables
- **Schema Introspection**: Understand table structures and columns
- **SQL Generation**: Get example queries for any table
- **Query Execution**: Run SQL queries directly from your AI assistant

## Installation

```bash
cd mcp-server
npm install
npm run build
```

## Configuration

### Claude Desktop

Add to your Claude Desktop config:

**macOS**: `~/Library/Application Support/Claude/claude_desktop_config.json`  
**Linux**: `~/.config/claude/claude_desktop_config.json`  
**Windows**: `%APPDATA%\Claude\claude_desktop_config.json`

```json
{
  "mcpServers": {
    "penguin-catalog": {
      "command": "node",
      "args": ["/path/to/rusty-penguin/mcp-server/dist/index.js"],
      "env": {
        "PENGUIN_URL": "http://localhost:8080",
        "PENGUIN_API_KEY": "your-api-key-here"
      }
    }
  }
}
```

### Environment Variables

| Variable | Description | Default |
|----------|-------------|---------|
| `PENGUIN_URL` | URL of your Penguin catalog | `http://localhost:8080` |
| `PENGUIN_API_KEY` | API key for authentication | (none) |

## Available Tools

Once connected, Claude will have access to these tools:

| Tool | Description |
|------|-------------|
| `catalog_overview` | Get overview of all namespaces and tables |
| `list_tables` | List tables with optional namespace filtering |
| `search_catalog` | Search for tables by name |
| `get_table_schema` | Get detailed schema for a table |
| `describe_table` | Get comprehensive table information |
| `generate_sql` | Generate example SQL queries |
| `execute_sql` | Run SQL queries against the catalog |

## Usage Example

After configuring Claude Desktop, you can have conversations like:

> **You**: What data do we have in the catalog?
> 
> **Claude**: *[uses catalog_overview]* I can see you have 3 namespaces with 12 tables total:
> - `analytics` (5 tables): customers, orders, products, events, sessions
> - `finance` (4 tables): transactions, accounts, invoices, payments
> - `marketing` (3 tables): campaigns, leads, conversions

> **You**: Show me the schema for the orders table
>
> **Claude**: *[uses get_table_schema]* The `analytics.orders` table has these columns:
> - `order_id` (long) - Primary key
> - `customer_id` (long) - Reference to customers table
> - `order_date` (timestamp) - When the order was placed
> - `total` (decimal) - Order total amount
> - `status` (string) - Order status

> **You**: How many orders did we have last month?
>
> **Claude**: *[uses execute_sql]* 
> ```sql
> SELECT COUNT(*) FROM analytics.orders 
> WHERE order_date >= '2026-02-01' AND order_date < '2026-03-01'
> ```
> Result: 15,432 orders

## Development

```bash
# Run in development mode
npm run dev

# Build for production
npm run build

# Watch mode for development
npm run watch
```

## Troubleshooting

### "Cannot connect to server"
- Ensure your Penguin catalog is running at the configured URL
- Check that the API key is correct

### "Permission denied"
- Verify your API key has the necessary permissions
- Check the catalog's auth configuration

### Claude doesn't see the tools
- Restart Claude Desktop after config changes
- Check the Claude Desktop logs for MCP errors
- Verify the path to `dist/index.js` is correct

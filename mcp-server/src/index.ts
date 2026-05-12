#!/usr/bin/env node
/**
 * Penguin Catalog MCP Server
 *
 * A high-performance MCP server that connects AI assistants (Claude Desktop, etc.)
 * to your Penguin Iceberg Catalog for data exploration and querying.
 *
 * Uses the latest McpServer high-level API from @modelcontextprotocol/sdk v1.27+
 *
 * Environment Variables:
 *   PENGUIN_URL     - Catalog URL (default: http://localhost:8080)
 *   PENGUIN_API_KEY - API key for authentication
 */

import { McpServer } from "@modelcontextprotocol/sdk/server/mcp.js";
import { StdioServerTransport } from "@modelcontextprotocol/sdk/server/stdio.js";
import { z } from "zod";

// Configuration
const PENGUIN_URL = process.env.PENGUIN_URL || "http://localhost:8080";
const PENGUIN_API_KEY = process.env.PENGUIN_API_KEY || "";

// HTTP client for API calls
async function apiCall<T>(
  endpoint: string,
  options: {
    method?: "GET" | "POST";
    params?: Record<string, string | number | boolean>;
    body?: unknown;
  } = {}
): Promise<T> {
  const { method = "GET", params, body } = options;

  let url = `${PENGUIN_URL}${endpoint}`;
  if (params) {
    const searchParams = new URLSearchParams();
    for (const [key, value] of Object.entries(params)) {
      if (value !== undefined && value !== null) {
        searchParams.set(key, String(value));
      }
    }
    const queryString = searchParams.toString();
    if (queryString) {
      url += `?${queryString}`;
    }
  }

  const headers: Record<string, string> = {
    "Content-Type": "application/json",
  };
  if (PENGUIN_API_KEY) {
    headers["Authorization"] = `Bearer ${PENGUIN_API_KEY}`;
  }

  const response = await fetch(url, {
    method,
    headers,
    body: body ? JSON.stringify(body) : undefined,
  });

  if (!response.ok) {
    const error = await response.text();
    throw new Error(`API error (${response.status}): ${error}`);
  }

  return response.json() as Promise<T>;
}

// Create server using the new high-level McpServer API
const server = new McpServer({
  name: "penguin-catalog",
  version: "1.0.0",
});

// Register tools using the new registerTool API

server.registerTool(
  "catalog_overview",
  {
    description:
      "Get a high-level overview of the entire data catalog including all namespaces and their tables. Use this first to understand what data is available.",
  },
  async () => {
    const result = await apiCall("/api/v1/ai/catalog");
    return {
      content: [{ type: "text" as const, text: JSON.stringify(result, null, 2) }],
    };
  }
);

server.registerTool(
  "list_tables",
  {
    description:
      "List all tables in the catalog with optional filtering by namespace. Can include schema information for each table.",
    inputSchema: {
      namespace: z
        .string()
        .optional()
        .describe(
          "Filter tables by namespace (optional, supports glob patterns like 'sales*')"
        ),
      include_schema: z
        .boolean()
        .optional()
        .default(false)
        .describe("Include schema information for each table"),
      limit: z
        .number()
        .optional()
        .default(100)
        .describe("Maximum number of tables to return"),
    },
  },
  async (args) => {
    const params: Record<string, string | number | boolean> = {};
    if (args.namespace) params.namespace = args.namespace;
    if (args.include_schema) params.include_schema = true;
    if (args.limit) params.limit = args.limit;

    const result = await apiCall("/api/v1/ai/tables", { params });
    return {
      content: [{ type: "text" as const, text: JSON.stringify(result, null, 2) }],
    };
  }
);

server.registerTool(
  "search_catalog",
  {
    description:
      "Search for tables and namespaces by name. Useful for finding relevant data when you don't know the exact location.",
    inputSchema: {
      query: z
        .string()
        .describe("Search query to match against table and namespace names"),
      limit: z
        .number()
        .optional()
        .default(20)
        .describe("Maximum number of results"),
    },
  },
  async (args) => {
    const params: Record<string, string | number> = { q: args.query };
    if (args.limit) params.limit = args.limit;

    const result = await apiCall("/api/v1/ai/search", { params });
    return {
      content: [{ type: "text" as const, text: JSON.stringify(result, null, 2) }],
    };
  }
);

server.registerTool(
  "get_table_schema",
  {
    description:
      "Get detailed schema information for a specific table including all columns, their types, and descriptions. Use this to understand what data a table contains.",
    inputSchema: {
      namespace: z.string().describe("The namespace containing the table"),
      table: z.string().describe("The table name"),
    },
  },
  async (args) => {
    const result = await apiCall(
      `/api/v1/ai/schema/${args.namespace}/${args.table}`
    );
    return {
      content: [{ type: "text" as const, text: JSON.stringify(result, null, 2) }],
    };
  }
);

server.registerTool(
  "describe_table",
  {
    description:
      "Get comprehensive description of a table including schema, partitioning, properties, and available branches. Best for understanding a specific table in detail.",
    inputSchema: {
      namespace: z.string().describe("The namespace containing the table"),
      table: z.string().describe("The table name"),
    },
  },
  async (args) => {
    const result = await apiCall(
      `/api/v1/ai/describe/${args.namespace}/${args.table}`
    );
    return {
      content: [{ type: "text" as const, text: JSON.stringify(result, null, 2) }],
    };
  }
);

server.registerTool(
  "generate_sql",
  {
    description:
      "Generate example SQL queries for a table based on its schema. Helps create correct queries for SELECT, filtering, and aggregation.",
    inputSchema: {
      namespace: z.string().describe("The namespace containing the table"),
      table: z.string().describe("The table name"),
    },
  },
  async (args) => {
    const result = await apiCall(
      `/api/v1/ai/sql-examples/${args.namespace}/${args.table}`
    );
    return {
      content: [{ type: "text" as const, text: JSON.stringify(result, null, 2) }],
    };
  }
);

server.registerTool(
  "execute_sql",
  {
    description:
      "Execute a SQL query against the catalog and return results. Use this to actually query data after understanding the schema.",
    inputSchema: {
      sql: z.string().describe("The SQL query to execute"),
    },
  },
  async (args) => {
    const result = await apiCall("/api/v1/sql", {
      method: "POST",
      body: { sql: args.sql },
    });
    return {
      content: [{ type: "text" as const, text: JSON.stringify(result, null, 2) }],
    };
  }
);

// Start server
async function main() {
  const transport = new StdioServerTransport();
  await server.connect(transport);
  console.error("Penguin MCP server running (McpServer API v1.27+)");
}

main().catch((error) => {
  console.error("Fatal error:", error);
  process.exit(1);
});

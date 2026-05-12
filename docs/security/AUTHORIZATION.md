# Authorization (RBAC) 🛡️

Role-Based Access Control for fine-grained permissions.

## Overview

Penguin uses a role-based access control (RBAC) system with four predefined roles:

| Role | Description |
|------|-------------|
| **Viewer** | Read-only access to tables and branches |
| **Analyst** | Viewer + create/delete own branches |
| **Engineer** | Analyst + merge, fast-forward, delete any branch |
| **Admin** | Full access including create/drop tables and namespaces |

---

## Role Permissions

### Viewer

Read-only access for dashboards and reporting.

| Permission | Allowed |
|------------|---------|
| List namespaces | ✅ |
| List tables | ✅ |
| Get table metadata | ✅ |
| Query tables (SQL) | ✅ |
| List branches/tags | ✅ |
| Query specific branch | ✅ |
| Create branch | ❌ |
| Delete branch | ❌ |
| Merge/fast-forward | ❌ |
| Create/drop tables | ❌ |

### Analyst

Data analysts who need to work with branches for exploration.

| Permission | Allowed |
|------------|---------|
| All Viewer permissions | ✅ |
| Create branches | ✅ |
| Delete **own** branches | ✅ |
| Delete others' branches | ❌ |
| Merge to main | ❌ |
| Fast-forward | ❌ |
| Cherry-pick | ❌ |

### Engineer

Data engineers who manage production data flows.

| Permission | Allowed |
|------------|---------|
| All Analyst permissions | ✅ |
| Delete **any** branch | ✅ |
| Merge branches | ✅ |
| Fast-forward branches | ✅ |
| Cherry-pick snapshots | ✅ |
| Create/drop tables | ❌ |
| Create/drop namespaces | ❌ |

### Admin

Full access for platform administrators.

| Permission | Allowed |
|------------|---------|
| All Engineer permissions | ✅ |
| Create tables | ✅ |
| Drop tables | ✅ |
| Create namespaces | ✅ |
| Drop namespaces | ✅ |
| Manage users | ✅ |

---

## Configuration

### Basic Role Assignment

```yaml
auth:
  enabled: true
  api_keys:
    - key: "admin-key"
      name: "admin-user"
    - key: "engineer-key"
      name: "engineer-user"
    - key: "analyst-key"
      name: "analyst-user"
    - key: "viewer-key"
      name: "viewer-user"
  users:
    - pattern: "admin-user"
      role: admin
    - pattern: "engineer-user"
      role: engineer
    - pattern: "analyst-user"
      role: analyst
    - pattern: "viewer-user"
      role: viewer
```

### Pattern Matching

User patterns support wildcards:

```yaml
users:
  # Exact match
  - pattern: "admin-service"
    role: admin
  
  # Suffix wildcard
  - pattern: "engineer-*"
    role: engineer
  
  # Email domain
  - pattern: "*@yourcompany.com"
    role: analyst
  
  # AWS ARN pattern
  - pattern: "arn:aws:iam::*:role/DataEngineer*"
    role: engineer
```

### Namespace Restrictions

Limit users to specific namespaces:

```yaml
users:
  - pattern: "external-partner"
    role: viewer
    namespaces:
      - shared_data
      - public
  
  - pattern: "*@analytics.yourcompany.com"
    role: analyst
    namespaces:
      - analytics
      - staging
```

Users with namespace restrictions:
- Can only see tables in allowed namespaces
- Cannot access other namespaces (404 response)
- Admin role ignores namespace restrictions

### Default Role

Assign a default role to authenticated but unmapped users:

```yaml
auth:
  enabled: true
  deny_unmapped: false  # Allow unmapped users
  default_role: viewer  # Give them viewer access
```

### Deny Unmapped Users

Reject users that don't match any pattern:

```yaml
auth:
  enabled: true
  deny_unmapped: true  # Default behavior
```

---

## Branch Ownership

Penguin tracks who creates each branch for ownership enforcement.

### How It Works

1. When a user creates a branch, their identity is recorded
2. Analysts can only delete branches they created
3. Engineers and Admins can delete any branch
4. Pre-existing branches (from auto-discovery) are "untracked"

### Example

```bash
# Analyst creates a branch
curl -X POST "http://localhost:8080/api/v1/namespaces/ns/tables/t/branches/my-branch" \
  -H "Authorization: ApiKey analyst-key" \
  -H "Content-Type: application/json" \
  -d '{}'

# Response includes owner
{"ref": "my-branch", "type": "branch", "snapshot-id": 123, "created-by": "analyst-user"}

# Analyst deletes their own branch - SUCCESS
curl -X DELETE "http://localhost:8080/api/v1/namespaces/ns/tables/t/refs/my-branch" \
  -H "Authorization: ApiKey analyst-key"
# 204 No Content

# Analyst tries to delete someone else's branch - DENIED
curl -X DELETE "http://localhost:8080/api/v1/namespaces/ns/tables/t/refs/other-branch" \
  -H "Authorization: ApiKey analyst-key"
# 403 Forbidden: "You can only delete branches you created"
```

### Untracked Branches

Branches discovered from Iceberg metadata (not created via API) are untracked:

```bash
# Analyst tries to delete auto-discovered branch - DENIED
curl -X DELETE "http://localhost:8080/api/v1/namespaces/ns/tables/t/refs/legacy-branch" \
  -H "Authorization: ApiKey analyst-key"
# 403 Forbidden: "Cannot delete untracked branch (created before ownership tracking)"

# Engineer can delete it
curl -X DELETE "http://localhost:8080/api/v1/namespaces/ns/tables/t/refs/legacy-branch" \
  -H "Authorization: ApiKey engineer-key"
# 204 No Content
```

---

## Permission Reference

All available permissions:

| Permission | Viewer | Analyst | Engineer | Admin |
|------------|--------|---------|----------|-------|
| `ListNamespaces` | ✅ | ✅ | ✅ | ✅ |
| `ListTables` | ✅ | ✅ | ✅ | ✅ |
| `GetTableMetadata` | ✅ | ✅ | ✅ | ✅ |
| `QueryTable` | ✅ | ✅ | ✅ | ✅ |
| `ListBranches` | ✅ | ✅ | ✅ | ✅ |
| `QueryBranch` | ✅ | ✅ | ✅ | ✅ |
| `CreateBranch` | ❌ | ✅ | ✅ | ✅ |
| `DeleteBranch` | ❌ | ✅* | ✅ | ✅ |
| `MergeToMain` | ❌ | ❌ | ✅ | ✅ |
| `FastForward` | ❌ | ❌ | ✅ | ✅ |
| `CherryPick` | ❌ | ❌ | ✅ | ✅ |
| `CreateTable` | ❌ | ❌ | ❌ | ✅ |
| `DropTable` | ❌ | ❌ | ❌ | ✅ |
| `CreateNamespace` | ❌ | ❌ | ❌ | ✅ |
| `DropNamespace` | ❌ | ❌ | ❌ | ✅ |
| `ManageUsers` | ❌ | ❌ | ❌ | ✅ |

*Analysts can only delete branches they created

---

## API Responses

### Successful Authorization

Normal response for the endpoint.

### Unauthorized (401)

No valid authentication provided:

```json
{
  "error": "Missing Authorization header",
  "hint": "Use 'Authorization: Bearer <token>' or 'Authorization: ApiKey <key>'"
}
```

### Forbidden (403)

Authenticated but not authorized:

```json
{
  "error": "Permission denied",
  "message": "Role 'analyst' does not have permission 'MergeToMain'",
  "required_role": "engineer"
}
```

---

## SQL Endpoint Authorization

SQL commands are authorized based on the operation:

| SQL Command | Required Role |
|-------------|---------------|
| `SELECT * FROM table` | Viewer |
| `SHOW TABLES` | Viewer |
| `SHOW BRANCHES FOR table` | Viewer |
| `CREATE BRANCH name ON table` | Analyst |
| `DROP BRANCH name ON table` | Analyst* |
| `MERGE BRANCH x INTO y FOR table` | Engineer |
| `FAST-FORWARD x TO y FOR table` | Engineer |
| `CHERRY-PICK snapshot TO branch FOR table` | Engineer |

*Analysts can only drop their own branches

---

## Best Practices

### Principle of Least Privilege

- Start with Viewer role
- Promote to Analyst for branch work
- Promote to Engineer for production merges
- Reserve Admin for platform team

### Service Accounts

Create separate API keys for different services:

```yaml
api_keys:
  - key: "airflow-prod-key"
    name: "airflow-production"
  - key: "dbt-key"
    name: "dbt-runner"
  - key: "spark-key"
    name: "spark-jobs"

users:
  - pattern: "airflow-production"
    role: engineer
  - pattern: "dbt-runner"
    role: analyst
  - pattern: "spark-jobs"
    role: engineer
```

### Audit Trail

Track who does what by examining branch ownership:

```bash
# List refs with ownership info
curl -H "Authorization: ApiKey admin-key" \
  "http://localhost:8080/api/v1/namespaces/ns/tables/t/refs"
```

---

## See Also

- **[Authentication](./AUTHENTICATION.md)** - Authentication methods
- **[Branching](./BRANCHING.md)** - Branch operations
- **[Configuration](./CONFIGURATION.md)** - Full configuration reference

# Authentication 🔐

Penguin supports multiple authentication methods for enterprise security.

## Overview

| Auth Method | Use Case | Header Format |
|-------------|----------|---------------|
| **API Keys** | Services, scripts | `Authorization: ApiKey <key>` |
| **JWT** | Web apps, SSO | `Authorization: Bearer <token>` |
| **AWS IAM** | AWS services | `Authorization: AWS4-HMAC-SHA256 ...` |
| **Azure AD** | Azure services | `Authorization: Bearer <token>` |
| **GCP IAM** | GCP services | `Authorization: Bearer <token>` |

---

## Disabling Authentication

For local development, disable auth entirely:

```yaml
auth:
  enabled: false
```

---

## API Key Authentication

Simple static key authentication for services and scripts.

### Configuration

```yaml
auth:
  enabled: true
  api_keys:
    - key: "admin-key-12345"
      name: "admin-service"
    - key: "engineer-key-67890"
      name: "data-engineering"
    - key: "analyst-key-abcde"
      name: "analytics-team"
  users:
    - pattern: "admin-service"
      role: admin
    - pattern: "data-engineering"
      role: engineer
    - pattern: "analytics-team"
      role: analyst
```

### Usage

```bash
# Recommended format
curl -H "Authorization: ApiKey admin-key-12345" \
  http://localhost:8080/api/v1/namespaces

# Alternative formats (also supported)
curl -H "X-API-Key: admin-key-12345" \
  http://localhost:8080/api/v1/namespaces

curl -H "Api-Key: admin-key-12345" \
  http://localhost:8080/api/v1/namespaces
```

### Security Best Practices

- Use long, random keys (32+ characters)
- Rotate keys periodically
- Use different keys for different services
- Store keys in secrets management (AWS Secrets Manager, Vault)

---

## JWT Authentication

Token-based authentication for web applications and SSO.

### Configuration (Symmetric - HS256)

```yaml
auth:
  enabled: true
  jwt:
    secret: "your-256-bit-secret-key-here"
    algorithm: HS256
    issuer: "https://auth.yourcompany.com"  # optional
    audience: "penguin-api"  # optional
  users:
    - pattern: "*@yourcompany.com"
      role: analyst
```

### Configuration (Asymmetric - RS256)

```yaml
auth:
  enabled: true
  jwt:
    public_key: /etc/penguin/jwt-public.pem
    algorithm: RS256
    issuer: "https://auth.yourcompany.com"
    audience: "penguin-api"
```

### Supported Algorithms

| Algorithm | Type | Key Size |
|-----------|------|----------|
| HS256 | Symmetric | 256-bit secret |
| HS384 | Symmetric | 384-bit secret |
| HS512 | Symmetric | 512-bit secret |
| RS256 | Asymmetric | 2048-bit RSA |
| RS384 | Asymmetric | 2048-bit RSA |
| RS512 | Asymmetric | 2048-bit RSA |

### Usage

```bash
curl -H "Authorization: Bearer eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9..." \
  http://localhost:8080/api/v1/namespaces
```

### JWT Claims

Penguin extracts identity from these claims (in order):

1. `sub` (subject)
2. `email`
3. `preferred_username`
4. `name`

### Integration with Auth Providers

#### Auth0

```yaml
auth:
  jwt:
    public_key: https://your-tenant.auth0.com/.well-known/jwks.json
    algorithm: RS256
    issuer: "https://your-tenant.auth0.com/"
    audience: "penguin-api"
```

#### Okta

```yaml
auth:
  jwt:
    public_key: https://your-org.okta.com/oauth2/default/v1/keys
    algorithm: RS256
    issuer: "https://your-org.okta.com/oauth2/default"
    audience: "penguin-api"
```

#### Keycloak

```yaml
auth:
  jwt:
    public_key: https://keycloak.example.com/realms/master/protocol/openid-connect/certs
    algorithm: RS256
    issuer: "https://keycloak.example.com/realms/master"
```

---

## AWS IAM Authentication

Authenticate using AWS credentials via STS GetCallerIdentity.

### Configuration

```yaml
auth:
  enabled: true
  aws_iam:
    region: us-east-1
    allowed_accounts:  # optional whitelist
      - "123456789012"
      - "987654321098"
  users:
    - pattern: "arn:aws:iam::*:role/DataEngineer*"
      role: engineer
    - pattern: "arn:aws:iam::*:role/DataAnalyst*"
      role: analyst
```

### How It Works

1. Client signs request with AWS Signature V4
2. Penguin calls STS GetCallerIdentity to validate
3. Returns caller's ARN as identity
4. ARN is matched against user patterns

### Usage

```python
import boto3
from botocore.auth import SigV4Auth
from botocore.awsrequest import AWSRequest

# Create signed request
session = boto3.Session()
credentials = session.get_credentials()
request = AWSRequest(method='GET', url='http://localhost:8080/api/v1/namespaces')
SigV4Auth(credentials, 'execute-api', 'us-east-1').add_auth(request)

# Make request with signed headers
import requests
response = requests.get(
    'http://localhost:8080/api/v1/namespaces',
    headers=dict(request.headers)
)
```

### Spark Configuration

```python
spark = SparkSession.builder \
    .config("spark.sql.catalog.penguin.auth", "sigv4") \
    .config("spark.sql.catalog.penguin.auth.region", "us-east-1") \
    .getOrCreate()
```

---

## Azure AD Authentication

Authenticate using Azure Active Directory tokens.

### Configuration

```yaml
auth:
  enabled: true
  azure_ad:
    tenant_id: "your-tenant-id"
    allowed_app_ids:  # optional whitelist
      - "app-id-1"
      - "app-id-2"
  users:
    - pattern: "*@yourcompany.onmicrosoft.com"
      role: analyst
    - pattern: "service-principal-id"
      role: engineer
```

### How It Works

1. Client obtains token from Azure AD
2. Penguin validates token with Azure AD
3. Extracts identity from token claims
4. Matches against user patterns

### Usage

```python
from azure.identity import DefaultAzureCredential

credential = DefaultAzureCredential()
token = credential.get_token("https://your-api/.default")

import requests
response = requests.get(
    'http://localhost:8080/api/v1/namespaces',
    headers={'Authorization': f'Bearer {token.token}'}
)
```

---

## GCP IAM Authentication

Authenticate using Google Cloud identity tokens.

### Configuration

```yaml
auth:
  enabled: true
  gcp_iam:
    project_id: "your-project-id"
    allowed_service_accounts:  # optional whitelist
      - "sa1@project.iam.gserviceaccount.com"
      - "sa2@project.iam.gserviceaccount.com"
  users:
    - pattern: "*@your-project.iam.gserviceaccount.com"
      role: engineer
```

### How It Works

1. Client obtains identity token from GCP
2. Penguin validates token with Google
3. Extracts service account email
4. Matches against user patterns

### Usage

```python
from google.auth import default
from google.auth.transport.requests import Request

credentials, project = default()
credentials.refresh(Request())

import requests
response = requests.get(
    'http://localhost:8080/api/v1/namespaces',
    headers={'Authorization': f'Bearer {credentials.token}'}
)
```

---

## Unauthenticated Endpoints

These endpoints bypass authentication:

| Endpoint | Purpose |
|----------|---------|
| `GET /health` | Health check |
| `GET /metrics` | Prometheus metrics |
| `GET /api/v1/config` | Server configuration |

---

## Troubleshooting

### "Missing Authorization header"

```json
{
  "error": "Missing Authorization header",
  "hint": "Use 'Authorization: Bearer <token>' or 'Authorization: ApiKey <key>'"
}
```

**Solution**: Add the appropriate Authorization header.

### "Invalid API key"

**Solution**: Verify the key matches exactly what's in config (case-sensitive).

### "Invalid JWT"

**Solution**: 
- Check token hasn't expired
- Verify issuer/audience match config
- Ensure algorithm matches

### "User not mapped to role"

**Solution**: Add a user pattern that matches the identity, or set `deny_unmapped: false` with a `default_role`.

---

## See Also

- **[Authorization](./AUTHORIZATION.md)** - Roles and permissions
- **[Configuration](./CONFIGURATION.md)** - Full configuration reference

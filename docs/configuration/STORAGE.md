# Storage Backends 💾

Penguin supports multiple cloud storage backends for Iceberg table data.

## Overview

| Backend | Config Type | Best For |
|---------|-------------|----------|
| **Local** | `local` | Development, testing |
| **AWS S3** | `s3` | AWS production |
| **Google Cloud Storage** | `gcs` | GCP production |
| **Azure Blob Storage** | `azure` | Azure production |

---

## Local Storage

File system storage for development and testing.

```yaml
storage:
  type: local
  root: /tmp/penguin-warehouse
```

### Options

| Option | Required | Description |
|--------|----------|-------------|
| `root` | Yes | Absolute path to warehouse directory |

### Example

```yaml
storage:
  type: local
  root: /var/lib/penguin/warehouse

server:
  warehouse_path: /var/lib/penguin/warehouse
```

---

## AWS S3

Production storage using Amazon S3.

```yaml
storage:
  type: s3
  region: us-east-1
  bucket: your-iceberg-bucket
```

### Options

| Option | Required | Description |
|--------|----------|-------------|
| `region` | Yes | AWS region (e.g., `us-east-1`) |
| `bucket` | Yes | S3 bucket name |
| `access_key_id` | No | AWS access key (uses credential chain if not set) |
| `secret_access_key` | No | AWS secret key |
| `profile` | No | AWS credentials profile name |

### Credential Chain

If `access_key_id` is not specified, Penguin uses the AWS credential chain:

1. Environment variables (`AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`)
2. AWS credentials file (`~/.aws/credentials`)
3. IAM instance role (EC2, ECS, EKS)
4. Web identity token (EKS IRSA)

### Examples

#### Using Environment Variables

```bash
export AWS_ACCESS_KEY_ID=AKIA...
export AWS_SECRET_ACCESS_KEY=...
export AWS_REGION=us-east-1
```

```yaml
storage:
  type: s3
  region: us-east-1
  bucket: my-lakehouse
```

#### Using AWS Profile

```yaml
storage:
  type: s3
  region: us-east-1
  bucket: my-lakehouse
  profile: production
```

#### Explicit Credentials (Not Recommended)

```yaml
storage:
  type: s3
  region: us-east-1
  bucket: my-lakehouse
  access_key_id: AKIA...
  secret_access_key: wJalrXUtn...
```

### Required IAM Permissions

```json
{
  "Version": "2012-10-17",
  "Statement": [
    {
      "Effect": "Allow",
      "Action": [
        "s3:GetObject",
        "s3:PutObject",
        "s3:DeleteObject",
        "s3:ListBucket",
        "s3:GetBucketLocation"
      ],
      "Resource": [
        "arn:aws:s3:::your-bucket",
        "arn:aws:s3:::your-bucket/*"
      ]
    }
  ]
}
```

### S3-Compatible Storage (MinIO, LocalStack)

```yaml
storage:
  type: s3
  region: us-east-1
  bucket: test-bucket
  endpoint: http://localhost:9000
  access_key_id: minioadmin
  secret_access_key: minioadmin
  path_style_access: true  # Required for MinIO
```

---

## Google Cloud Storage

Production storage using GCS.

```yaml
storage:
  type: gcs
  bucket: your-gcs-bucket
```

### Options

| Option | Required | Description |
|--------|----------|-------------|
| `bucket` | Yes | GCS bucket name |
| `service_account_key` | No | Path to service account JSON key file |

### Authentication

GCS uses the Application Default Credentials (ADC) chain:

1. `GOOGLE_APPLICATION_CREDENTIALS` environment variable
2. Service account key file (specified in config)
3. Compute Engine/GKE metadata service
4. User credentials from `gcloud auth`

### Examples

#### Using Application Default Credentials

```bash
export GOOGLE_APPLICATION_CREDENTIALS=/path/to/service-account.json
```

```yaml
storage:
  type: gcs
  bucket: my-lakehouse
```

#### Explicit Service Account Key

```yaml
storage:
  type: gcs
  bucket: my-lakehouse
  service_account_key: /etc/penguin/gcp-key.json
```

### Required IAM Permissions

Grant the service account the `Storage Object Admin` role on the bucket, or these specific permissions:

- `storage.objects.create`
- `storage.objects.delete`
- `storage.objects.get`
- `storage.objects.list`

---

## Azure Blob Storage

Production storage using Azure Blob Storage.

```yaml
storage:
  type: azure
  account: yourstorageaccount
  container: lakehouse
```

### Options

| Option | Required | Description |
|--------|----------|-------------|
| `account` | Yes | Azure storage account name |
| `container` | Yes | Blob container name |
| `access_key` | No | Storage account access key |

### Authentication

Azure uses the following credential chain:

1. Storage account access key (specified in config)
2. `AZURE_STORAGE_ACCOUNT_KEY` environment variable
3. Managed Identity (on Azure VMs, AKS, App Service)
4. Azure CLI credentials

### Examples

#### Using Managed Identity (Recommended for Azure)

```yaml
storage:
  type: azure
  account: mycompanylake
  container: iceberg-tables
```

#### Using Access Key

```yaml
storage:
  type: azure
  account: mycompanylake
  container: iceberg-tables
  access_key: "abc123..."
```

### Required Permissions

Assign the `Storage Blob Data Contributor` role to the managed identity or service principal.

---

## Warehouse Path Configuration

The `warehouse_path` in server config should match your storage:

```yaml
# Local
storage:
  type: local
  root: /var/lib/penguin
server:
  warehouse_path: /var/lib/penguin

# S3
storage:
  type: s3
  bucket: my-bucket
  region: us-east-1
server:
  warehouse_path: s3://my-bucket/warehouse

# GCS
storage:
  type: gcs
  bucket: my-bucket
server:
  warehouse_path: gs://my-bucket/warehouse

# Azure
storage:
  type: azure
  account: myaccount
  container: lakehouse
server:
  warehouse_path: https://myaccount.blob.core.windows.net/lakehouse
```

---

## Data Layout

Penguin stores Iceberg tables in the standard layout:

```
warehouse/
├── namespace1/
│   └── table1/
│       ├── data/
│       │   ├── 00000-0-abc.parquet
│       │   └── 00001-0-def.parquet
│       └── metadata/
│           ├── v1.metadata.json
│           ├── v2.metadata.json
│           ├── snap-123.avro
│           └── m0.avro
└── namespace2/
    └── table2/
        ├── data/
        └── metadata/
```

---

## Performance Considerations

### S3
- Use regional buckets (same region as compute)
- Enable S3 Transfer Acceleration for cross-region access
- Consider S3 Express One Zone for low-latency workloads

### GCS
- Use regional buckets for best performance
- Consider Dual-region for higher availability

### Azure
- Use Premium Blob Storage for high-throughput workloads
- Enable hierarchical namespace (ADLS Gen2) for better performance

---

## See Also

- **[Configuration](./CONFIGURATION.md)** - Full configuration reference
- **[Catalog Types](./CATALOGS.md)** - Catalog configuration
- **[Quick Start](./QUICKSTART.md)** - Getting started

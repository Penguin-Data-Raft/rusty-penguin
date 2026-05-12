# Deploying Penguin

This guide covers deploying Penguin to production environments using Docker.

## Quick Start (Local Development)

```bash
# Start Penguin with MinIO and DynamoDB Local
docker-compose up -d

# Check logs
docker-compose logs -f penguin

# Test the API
curl http://localhost:8080/health

# Stop
docker-compose down
```

## Building the Docker Image

```bash
# Build locally
docker build -t penguin:latest .

# Build with specific tag
docker build -t penguin:v1.0.0 .

# Build for multiple platforms (for cloud deployment)
docker buildx build --platform linux/amd64,linux/arm64 -t penguin:latest .
```

## Configuration

### Environment Variables

Penguin can be configured via environment variables (override config.yaml):

| Variable | Description | Default |
|----------|-------------|---------|
| `PENGUIN_HOST` | Bind address | `127.0.0.1` |
| `PENGUIN_PORT` | Port | `8080` |
| `AWS_ACCESS_KEY_ID` | AWS access key | (from credential chain) |
| `AWS_SECRET_ACCESS_KEY` | AWS secret key | (from credential chain) |
| `AWS_REGION` | AWS region | `us-east-1` |
| `AWS_ENDPOINT_URL` | Custom S3 endpoint (MinIO) | - |
| `AZURE_STORAGE_ACCOUNT` | Azure storage account | - |
| `AZURE_STORAGE_KEY` | Azure storage key | - |
| `GOOGLE_APPLICATION_CREDENTIALS` | Path to GCP service account JSON | - |

### Config File

Mount your config at `/app/config/config.yaml`:

```bash
docker run -v $(pwd)/my-config.yaml:/app/config/config.yaml penguin:latest
```

## Cloud Deployments

### AWS ECS Fargate

1. **Push to ECR:**
   ```bash
   aws ecr get-login-password --region us-east-1 | docker login --username AWS --password-stdin <account>.dkr.ecr.us-east-1.amazonaws.com
   
   docker tag penguin:latest <account>.dkr.ecr.us-east-1.amazonaws.com/penguin:latest
   docker push <account>.dkr.ecr.us-east-1.amazonaws.com/penguin:latest
   ```

2. **Create Task Definition:**
   ```json
   {
     "family": "penguin",
     "networkMode": "awsvpc",
     "requiresCompatibilities": ["FARGATE"],
     "cpu": "512",
     "memory": "1024",
     "executionRoleArn": "arn:aws:iam::<account>:role/ecsTaskExecutionRole",
     "taskRoleArn": "arn:aws:iam::<account>:role/penguin-task-role",
     "containerDefinitions": [{
       "name": "penguin",
       "image": "<account>.dkr.ecr.us-east-1.amazonaws.com/penguin:latest",
       "portMappings": [{"containerPort": 8080}],
       "environment": [
         {"name": "AWS_REGION", "value": "us-east-1"}
       ],
       "logConfiguration": {
         "logDriver": "awslogs",
         "options": {
           "awslogs-group": "/ecs/penguin",
           "awslogs-region": "us-east-1",
           "awslogs-stream-prefix": "ecs"
         }
       },
       "healthCheck": {
         "command": ["CMD-SHELL", "curl -f http://localhost:8080/health || exit 1"],
         "interval": 30,
         "timeout": 5,
         "retries": 3
       }
     }]
   }
   ```

3. **IAM Role Permissions:**
   ```json
   {
     "Version": "2012-10-17",
     "Statement": [
       {
         "Effect": "Allow",
         "Action": [
           "s3:GetObject",
           "s3:PutObject",
           "s3:ListBucket",
           "s3:DeleteObject"
         ],
         "Resource": [
           "arn:aws:s3:::your-iceberg-bucket",
           "arn:aws:s3:::your-iceberg-bucket/*"
         ]
       },
       {
         "Effect": "Allow",
         "Action": [
           "glue:GetDatabase",
           "glue:GetDatabases",
           "glue:GetTable",
           "glue:GetTables",
           "glue:CreateTable",
           "glue:UpdateTable",
           "glue:DeleteTable"
         ],
         "Resource": "*"
       },
       {
         "Effect": "Allow",
         "Action": [
           "dynamodb:GetItem",
           "dynamodb:PutItem",
           "dynamodb:DeleteItem",
           "dynamodb:Query",
           "dynamodb:Scan",
           "dynamodb:CreateTable",
           "dynamodb:DescribeTable"
         ],
         "Resource": "arn:aws:dynamodb:*:*:table/penguin-refs"
       }
     ]
   }
   ```

### Azure Container Apps

1. **Push to ACR:**
   ```bash
   az acr login --name <acr-name>
   docker tag penguin:latest <acr-name>.azurecr.io/penguin:latest
   docker push <acr-name>.azurecr.io/penguin:latest
   ```

2. **Deploy:**
   ```bash
   az containerapp create \
     --name penguin \
     --resource-group <rg> \
     --environment <env> \
     --image <acr-name>.azurecr.io/penguin:latest \
     --target-port 8080 \
     --ingress external \
     --min-replicas 1 \
     --max-replicas 10 \
     --env-vars \
       AZURE_STORAGE_ACCOUNT=<account> \
       AZURE_STORAGE_KEY=secretref:storage-key
   ```

3. **Use Managed Identity (recommended):**
   ```bash
   az containerapp identity assign --name penguin --resource-group <rg> --system-assigned
   ```

### GCP Cloud Run

1. **Push to GCR:**
   ```bash
   gcloud auth configure-docker
   docker tag penguin:latest gcr.io/<project>/penguin:latest
   docker push gcr.io/<project>/penguin:latest
   ```

2. **Deploy:**
   ```bash
   gcloud run deploy penguin \
     --image gcr.io/<project>/penguin:latest \
     --platform managed \
     --region us-central1 \
     --port 8080 \
     --memory 1Gi \
     --cpu 1 \
     --min-instances 1 \
     --max-instances 10 \
     --allow-unauthenticated \
     --set-env-vars "GOOGLE_CLOUD_PROJECT=<project>"
   ```

3. **Grant GCS access to service account:**
   ```bash
   gcloud projects add-iam-policy-binding <project> \
     --member="serviceAccount:<sa>@<project>.iam.gserviceaccount.com" \
     --role="roles/storage.objectAdmin"
   ```

## Kubernetes Deployment

### Basic Deployment

```yaml
apiVersion: apps/v1
kind: Deployment
metadata:
  name: penguin
spec:
  replicas: 2
  selector:
    matchLabels:
      app: penguin
  template:
    metadata:
      labels:
        app: penguin
    spec:
      containers:
      - name: penguin
        image: penguin:latest
        ports:
        - containerPort: 8080
        env:
        - name: AWS_REGION
          value: "us-east-1"
        resources:
          requests:
            memory: "512Mi"
            cpu: "250m"
          limits:
            memory: "1Gi"
            cpu: "1000m"
        livenessProbe:
          httpGet:
            path: /health
            port: 8080
          initialDelaySeconds: 10
          periodSeconds: 30
        readinessProbe:
          httpGet:
            path: /health
            port: 8080
          initialDelaySeconds: 5
          periodSeconds: 10
        volumeMounts:
        - name: config
          mountPath: /app/config
          readOnly: true
      volumes:
      - name: config
        configMap:
          name: penguin-config
---
apiVersion: v1
kind: Service
metadata:
  name: penguin
spec:
  selector:
    app: penguin
  ports:
  - port: 80
    targetPort: 8080
  type: LoadBalancer
```

### ConfigMap

```yaml
apiVersion: v1
kind: ConfigMap
metadata:
  name: penguin-config
data:
  config.yaml: |
    catalog:
      type: glue
      region: us-east-1
      state_store:
        type: dynamodb
        region: us-east-1
        table_name: penguin-refs
    
    storage:
      type: s3
      region: us-east-1
      bucket: your-iceberg-bucket
    
    server:
      host: 0.0.0.0
      port: 8080
      warehouse_path: s3://your-iceberg-bucket/warehouse
      enable_sql_endpoint: true
      enable_rest_catalog: true
      auto_discover_tables: true
    
    auth:
      enabled: true
      api_keys:
        - key: "${API_KEY_ADMIN}"
          name: "admin"
      users:
        - pattern: "admin"
          role: admin
```

## Production Checklist

- [ ] **TLS/HTTPS**: Use a load balancer or ingress with TLS termination
- [ ] **Authentication**: Enable auth and use strong API keys or JWT
- [ ] **Secrets**: Store API keys and credentials in a secrets manager
- [ ] **Logging**: Configure structured logging and ship to observability platform
- [ ] **Monitoring**: Set up health checks and alerting
- [ ] **Scaling**: Configure horizontal pod autoscaling based on CPU/memory
- [ ] **Backup**: Ensure StateStore (DynamoDB/SQL) has backups enabled
- [ ] **Network**: Use private subnets with VPC peering to data sources

## Troubleshooting

### Container won't start

```bash
# Check logs
docker logs penguin

# Common issues:
# - Config file not found: Mount config correctly
# - Can't connect to S3: Check credentials and endpoint
# - Port already in use: Change PENGUIN_PORT
```

### Can't connect to S3/DynamoDB

```bash
# Test AWS credentials inside container
docker exec -it penguin aws sts get-caller-identity

# For local MinIO, ensure AWS_ENDPOINT_URL is set
```

### Health check failing

```bash
# Check if server is binding correctly
docker exec -it penguin curl http://localhost:8080/health
```

# Penguin Documentation 📚

Welcome to the Penguin documentation. Penguin is a high-performance Apache Iceberg catalog and query engine written in Rust.

## Quick Navigation

| I want to... | Go to... |
|-------------|----------|
| Get started quickly | [Quick Start](getting-started/QUICKSTART.md) |
| Configure the server | [Configuration Guide](configuration/CONFIGURATION.md) |
| Set up S3/GCS/Azure storage | [Storage Backends](configuration/STORAGE.md) |
| Enable authentication | [Authentication](security/AUTHENTICATION.md) |
| Use branching & WAP | [Branching](features/BRANCHING.md) |
| Connect Spark/Flink | [Integration Guide](integration/INTEGRATION.md) |
| Deploy to production | [Deployment](deployment/DEPLOYMENT.md) |
| Understand a crate | [Crate Documentation](crates/) |

---

## Documentation Structure

### 🚀 Getting Started
- **[Quick Start](getting-started/QUICKSTART.md)** — Get Penguin running in 5 minutes

### ⚙️ Configuration
- **[Configuration Guide](configuration/CONFIGURATION.md)** — Complete YAML configuration reference
- **[Catalogs](configuration/CATALOGS.md)** — Memory, Glue, REST catalog setup
- **[Storage Backends](configuration/STORAGE.md)** — S3, GCS, Azure, local filesystem
- **[State Store](configuration/STATE_STORE.md)** — Persistent branch/tag state (DynamoDB, SQL, etc.)

### ✨ Features
- **[Branching & Tagging](features/BRANCHING.md)** — Git-like version control for tables
- **[Write-Audit-Publish](features/WAP_GUIDE.md)** — Safe data pipeline patterns
- **[SQL Query Engine](features/SQL.md)** — DataFusion-powered SQL queries

### 🔐 Security
- **[Authentication](security/AUTHENTICATION.md)** — API Keys, JWT, AWS IAM, Azure AD, GCP IAM
- **[Authorization (RBAC)](security/AUTHORIZATION.md)** — Roles and permissions

### 🔌 Integration
- **[Compute Engines](integration/INTEGRATION.md)** — Spark, Flink, Trino, PyIceberg
- **[REST API Reference](integration/API_REFERENCE.md)** — Complete API documentation

### 🚢 Deployment
- **[Deployment Guide](deployment/DEPLOYMENT.md)** — Docker, Kubernetes, cloud platforms

### 📦 Crate Documentation
- **[penguin-core](crates/penguin-core.md)** — Core types, schemas, builders
- **[penguin-catalog](crates/penguin-catalog.md)** — Catalog implementations
- **[penguin-storage](crates/penguin-storage.md)** — Storage layer (FileIO, Parquet)
- **[penguin-query](crates/penguin-query.md)** — SQL query engine
- **[penguin-server](crates/penguin-server.md)** — HTTP server and APIs

### 👩‍💻 Development
- **[Contributing](development/CONTRIBUTING.md)** — How to contribute to Penguin

---

## Architecture Overview

```
┌─────────────────────────────────────────────────────────────────┐
│                      penguin-server                              │
│              HTTP Server, REST API, Auth Middleware              │
└─────────────────────────────────────────────────────────────────┘
                               │
        ┌──────────────────────┼──────────────────────┐
        │                      │                      │
        ▼                      ▼                      ▼
┌───────────────┐    ┌─────────────────┐    ┌───────────────┐
│ penguin-query │    │ penguin-catalog │    │penguin-storage│
│  SQL Engine   │    │ Table Metadata  │    │   File I/O    │
│  (DataFusion) │    │  Namespaces     │    │   Parquet     │
└───────────────┘    └─────────────────┘    └───────────────┘
        │                      │                      │
        └──────────────────────┼──────────────────────┘
                               │
                               ▼
                    ┌─────────────────┐
                    │  penguin-core   │
                    │  Types/Schemas  │
                    └─────────────────┘
```

## Key Features

- **🚀 High Performance** — Native Rust with async I/O
- **☁️ Multi-Cloud** — S3, GCS, Azure Blob support
- **🌿 Git-like Branching** — Native WAP workflows
- **🔐 Enterprise Security** — Multi-provider auth, RBAC
- **📊 Built-in SQL** — Query tables via DataFusion
- **🔌 Pluggable Architecture** — Swap catalogs, storage, state stores

## Getting Help

- **GitHub Issues** — Bug reports and feature requests
- **GitHub Discussions** — Questions and community help
- **[Contributing](development/CONTRIBUTING.md)** — How to contribute

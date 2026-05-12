# Penguin Development Guide

## Quick Start

```bash
# Install Rust (if not already installed)
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

# Clone the repository
git clone https://github.com/penguin-iceberg-catalog/rusty-penguin.git
cd penguin

# Build the project
cargo build

# Run tests
cargo test

# Start the server
cargo run -p penguin-server
```

## Development Workflow

### Building Individual Crates

```bash
# Build core library
cargo build -p penguin-core

# Build with optimizations
cargo build -p penguin-server --release
```

### Running Tests

```bash
# Run all tests
cargo test

# Run tests for specific crate
cargo test -p penguin-catalog

# Run specific test
cargo test test_namespace_operations

# Run with output
cargo test -- --nocapture
```

### Code Quality

```bash
# Format code
cargo fmt

# Check formatting without making changes
cargo fmt -- --check

# Run linter
cargo clippy

# Run linter on all targets
cargo clippy --all-targets --all-features
```

### Documentation

```bash
# Build documentation
cargo doc --no-deps --open

# Build documentation for all crates
cargo doc --workspace --no-deps
```

## Architecture Deep Dive

### Data Flow

1. **Client Request** → Server API endpoint
2. **API Handler** → Catalog/Query Engine
3. **Catalog** → Metadata operations
4. **Query Engine** → SQL parsing and execution
5. **Storage Layer** → File I/O (Parquet, manifests)
6. **Response** → Client

### Key Abstractions

#### Catalog Trait
Defines the interface for catalog operations:
- Namespace management (create, list, drop)
- Table management (create, load, update, drop)
- Metadata operations

#### FileIO
Abstract storage interface supporting:
- Local filesystem
- S3 (via `object_store` crate)
- GCS
- Azure Blob Storage

#### Query Engine
Built on Apache DataFusion:
- SQL parsing and execution
- Logical and physical plan generation
- Parquet file scanning from S3/GCS/Azure
- Integration with Iceberg table metadata
- Configurable parallelism and memory limits

### Design Patterns

Penguin uses consistent patterns across all crates:

#### Factory Pattern
Used for creating complex objects from configuration:

```rust
// Create server from config file
let factory = ServerFactory::from_config_file("config.yaml").await?;
let server = factory.build().await?;

// Or use the builder for programmatic configuration
let server = ServerFactoryBuilder::new()
    .with_catalog(catalog)
    .with_storage(storage_config)
    .with_query_engine(query_engine)
    .build()
    .await?;
```

#### Builder Pattern
Used for configuring individual components:

```rust
// QueryEngine with builder
let engine = QueryEngineBuilder::new()
    .with_catalog(catalog)
    .with_file_io(file_io)
    .with_parallelism(8)
    .with_batch_size(8192)
    .with_memory_limit_gb(4)
    .enable_information_schema(true)
    .build()?;

// FileIO with builder
let file_io = FileIOBuilder::new()
    .with_s3_config(region, bucket)
    .build()?;
```

#### Key Component Dependencies

```
ServerFactory
├── Catalog (MemoryCatalog, RestCatalog, etc.)
├── FileIO (S3, GCS, Azure, Local)
├── QueryEngine
│   ├── Catalog (shared)
│   ├── FileIO (shared)
│   └── PenguinCatalogProvider → IcebergTableProvider
└── TableDiscoveryService (optional)
```

## Working with Dependencies

### Adding a New Dependency

1. Add to workspace dependencies in root `Cargo.toml`:
```toml
[workspace.dependencies]
new-crate = "1.0"
```

2. Reference in crate's `Cargo.toml`:
```toml
[dependencies]
new-crate = { workspace = true }
```

### Updating Dependencies

```bash
# Check for outdated dependencies
cargo outdated

# Update dependencies
cargo update

# Update specific dependency
cargo update -p arrow
```

## Debugging

### Enable Logging

```bash
# Set log level
RUST_LOG=debug cargo run -p penguin-server

# Enable specific module logging
RUST_LOG=penguin_catalog=trace cargo run -p penguin-server

# Debug SQL queries and table scanning
RUST_LOG=penguin_query=debug,penguin_storage=debug cargo run -p penguin-server
```

### Debugging SQL Queries

```bash
# Test SQL endpoint directly
curl -X POST http://localhost:8080/v1/sql \
  -H "Content-Type: application/json" \
  -d '{"query": "SELECT * FROM my_namespace.my_table LIMIT 5"}'

# Check table registration
curl http://localhost:8080/v1/state | jq '.tables'

# Verify schema was parsed correctly
curl http://localhost:8080/v1/namespaces/my_namespace/tables/my_table | jq '.schemas'
```

### Using rust-gdb or rust-lldb

```bash
# Build with debug symbols
cargo build

# Debug with gdb
rust-gdb target/debug/penguin

# Debug with lldb (macOS)
rust-lldb target/debug/penguin
```

## Performance

### Profiling

```bash
# Build with profiling info
cargo build --release

# Use perf (Linux)
perf record ./target/release/penguin
perf report

# Use Instruments (macOS)
# Open Instruments app and attach to process
```

### Benchmarking

```bash
# Run benchmarks
cargo bench

# Benchmark specific crate
cargo bench -p penguin-query
```

## Common Tasks

### Adding a New API Endpoint

1. Define handler in `crates/penguin-server/src/api/`
2. Register route in `server.rs`
3. Add tests
4. Update API documentation

### Implementing a New Catalog Backend

1. Create module in `penguin-catalog/src/`
2. Implement `Catalog` trait
3. Add configuration in `CatalogConfig` enum
4. Add tests
5. Update documentation

### Adding Storage Backend Support

1. Update `FileIOConfig` enum in `penguin-storage/src/io.rs`
2. Implement builder in `FileIO::from_config`
3. Add integration tests
4. Update configuration documentation

### Working with Table Discovery

The auto-discovery system (`penguin-catalog/src/discovery.rs`) scans storage for Iceberg tables:

**Key Components:**
- `CatalogState`: Thread-safe state tracking all registered tables
- `TableEntry`: Metadata about a single table (location, snapshots, refs)
- `TableDiscoveryService`: Service that scans warehouse for tables

**How it works:**
1. On startup, `TableDiscoveryService::sync()` is called
2. It lists all directories in `warehouse_path`
3. For each directory with `metadata/*.metadata.json`, it registers the table
4. Parses refs (branches/tags) and snapshots from the metadata
5. Updates `CatalogState` with the discovered tables

**Adding new discovery sources:**
1. Implement scanning logic in `discover_tables()`
2. Parse metadata format in `register_from_metadata()`
3. Update `parse_refs()` and `parse_snapshots()` for new formats

**Testing discovery:**
```bash
# Enable debug logging
RUST_LOG=penguin_catalog::discovery=debug cargo run -p penguin-server -- --config config-s3.yaml

# Trigger manual sync
curl -X POST http://localhost:8080/v1/sync

# Check state
curl http://localhost:8080/v1/state
```

## Troubleshooting

### Common Build Errors

**Error: `could not find Cargo.toml`**
- Ensure you're in the project root directory

**Error: `failed to compile arrow`**
- Update Rust: `rustup update`
- Clear cache: `cargo clean`

**Error: `linker 'cc' not found`**
- Install build essentials (Linux): `sudo apt install build-essential`
- Install Xcode Command Line Tools (macOS): `xcode-select --install`

### Runtime Issues

**Server won't start**
- Check port availability: `lsof -i :8080`
- Verify configuration file is valid YAML
- Check log output for errors

**Tests failing**
- Run tests individually to isolate issues
- Check for file permission issues
- Verify test dependencies are installed

## Resources

- [Rust Book](https://doc.rust-lang.org/book/)
- [Cargo Book](https://doc.rust-lang.org/cargo/)
- [Apache Iceberg Spec](https://iceberg.apache.org/spec/)
- [DataFusion Docs](https://arrow.apache.org/datafusion/)
- [Tokio Tutorial](https://tokio.rs/tokio/tutorial)

# Contributing to Penguin

Thank you for your interest in contributing to Penguin! This document provides guidelines and instructions for contributing.

## Branching Strategy

- **`development`** - Default branch for all new features and bug fixes. PRs should target this branch.
- **`main`** - Stable release branch. Only updated when cutting a new version release.

## Getting Started

1. Fork the repository
2. Clone your fork: `git clone https://github.com/YOUR_USERNAME/rusty-penguin.git`
3. Add upstream remote: `git remote add upstream https://github.com/penguin-iceberg-catalog/rusty-penguin.git`
4. Create a feature branch from `development`: `git checkout -b feature/your-feature-name development`
5. Make your changes
6. Run tests: `cargo test`
7. Commit your changes: `git commit -am 'Add some feature'`
8. Push to the branch: `git push origin feature/your-feature-name`
9. Create a Pull Request **targeting the `development` branch**

## Development Guidelines

### Code Style

- Follow Rust standard style guidelines
- Run `cargo fmt` before committing
- Run `cargo clippy` and fix any warnings
- Use meaningful variable and function names
- Add comments for complex logic

### Testing

- Write unit tests for new functionality
- Write integration tests for API endpoints
- Ensure all tests pass before submitting PR: `cargo test`
- Aim for high test coverage

### Documentation

- Add doc comments (///) for public APIs
- Update README.md if adding new features
- Include examples in documentation where helpful
- Keep documentation up to date with code changes

### Commit Messages

- Use clear and descriptive commit messages
- Start with a verb (Add, Fix, Update, Remove, etc.)
- Keep first line under 50 characters
- Add detailed description if needed

Examples:
```
Add partition pruning support
Fix manifest file parsing bug
Update DataFusion to version 42.0
```

## Project Structure

Understanding the project layout:
- `penguin-core`: Core types, schemas, errors, and builder traits
- `penguin-catalog`: Catalog implementations (memory, REST client, discovery)
- `penguin-storage`: Storage layer (FileIO, Parquet, S3/GCS/Azure)
- `penguin-query`: Query engine (DataFusion integration, table providers)
- `penguin-server`: HTTP server, API endpoints, and server factory

### Design Patterns

Penguin uses consistent patterns across the codebase:

**Factory Pattern** - For creating complex objects from configuration:
```rust
let factory = ServerFactory::from_config_file("config.yaml").await?;
let server = factory.build().await?;
```

**Builder Pattern** - For configuring individual components:
```rust
let engine = QueryEngineBuilder::new()
    .with_catalog(catalog)
    .with_file_io(file_io)
    .with_parallelism(8)
    .build()?;
```

When adding new components, follow these patterns for consistency.

## Areas for Contribution

### High Priority
- Manifest file reading for precise data file lists
- Partition pruning in query engine
- SQL catalog implementation (PostgreSQL)
- Schema evolution support

### Medium Priority
- REST catalog client improvements
- Query performance optimizations
- Snapshot management APIs
- Time travel query syntax

### Recently Completed ✅
- DataFusion SQL query engine integration
- S3/GCS/Azure storage backends
- Auto-discovery of Iceberg tables
- Write-Audit-Publish (WAP) workflow
- Branch and tag management

### Documentation
- API documentation
- Usage examples
- Architecture diagrams
- Tutorial content

### Testing
- Unit test coverage
- Integration tests
- Performance benchmarks
- Fuzzing tests

## Questions?

Feel free to open an issue for:
- Bug reports
- Feature requests
- Questions about the codebase
- Discussion of design decisions

## Code of Conduct

- Be respectful and inclusive
- Welcome newcomers and help them learn
- Focus on constructive feedback
- Assume good intentions

Thank you for contributing to Penguin!

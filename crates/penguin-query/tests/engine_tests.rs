//! Integration tests for penguin-query engine and builder
//!
//! These tests verify the public API of QueryEngine and QueryEngineBuilder.

use std::sync::Arc;

use object_store::memory::InMemory;
use penguin_catalog::memory::MemoryCatalog;
use penguin_query::{QueryEngine, QueryEngineBuilder, QueryEngineConfig};
use penguin_storage::FileIO;

/// Create a memory-based FileIO for testing
fn test_file_io() -> Arc<FileIO> {
    Arc::new(FileIO::from_store(Arc::new(InMemory::new())))
}

// ============================================================================
// QueryEngineBuilder Integration Tests
// ============================================================================

#[test]
fn test_query_engine_builder_defaults() {
    let catalog = Arc::new(MemoryCatalog::new());
    let file_io = test_file_io();
    let engine = QueryEngineBuilder::new()
        .with_catalog(catalog)
        .with_file_io(file_io)
        .build()
        .expect("Should build with defaults");

    // Engine should be created with default configuration
    let config = engine.config();
    assert!(config.target_partitions > 0);
    assert!(config.batch_size > 0);
}

#[test]
fn test_query_engine_builder_custom_parallelism() {
    let catalog = Arc::new(MemoryCatalog::new());
    let file_io = test_file_io();
    let engine = QueryEngineBuilder::new()
        .with_catalog(catalog)
        .with_file_io(file_io)
        .with_parallelism(4)
        .build()
        .expect("Should build");

    assert_eq!(engine.config().target_partitions, 4);
}

#[test]
fn test_query_engine_builder_custom_batch_size() {
    let catalog = Arc::new(MemoryCatalog::new());
    let file_io = test_file_io();
    let engine = QueryEngineBuilder::new()
        .with_catalog(catalog)
        .with_file_io(file_io)
        .with_batch_size(4096)
        .build()
        .expect("Should build");

    assert_eq!(engine.config().batch_size, 4096);
}

#[test]
fn test_query_engine_builder_memory_limit() {
    let catalog = Arc::new(MemoryCatalog::new());
    let file_io = test_file_io();
    let engine = QueryEngineBuilder::new()
        .with_catalog(catalog)
        .with_file_io(file_io)
        .with_memory_limit(1024 * 1024 * 1024) // 1GB
        .build()
        .expect("Should build");

    assert_eq!(engine.config().memory_limit, Some(1024 * 1024 * 1024));
}

#[test]
fn test_query_engine_builder_memory_limit_gb() {
    let catalog = Arc::new(MemoryCatalog::new());
    let file_io = test_file_io();
    let engine = QueryEngineBuilder::new()
        .with_catalog(catalog)
        .with_file_io(file_io)
        .with_memory_limit_gb(2)
        .build()
        .expect("Should build");

    assert_eq!(engine.config().memory_limit, Some(2 * 1024 * 1024 * 1024));
}

#[test]
fn test_query_engine_builder_info_schema() {
    let catalog = Arc::new(MemoryCatalog::new());
    let file_io = test_file_io();
    let engine = QueryEngineBuilder::new()
        .with_catalog(catalog)
        .with_file_io(file_io)
        .enable_information_schema(true)
        .build()
        .expect("Should build");

    assert!(engine.config().information_schema);
}

#[test]
fn test_query_engine_builder_statistics() {
    let catalog = Arc::new(MemoryCatalog::new());
    let file_io = test_file_io();
    let engine = QueryEngineBuilder::new()
        .with_catalog(catalog)
        .with_file_io(file_io)
        .collect_statistics(true)
        .build()
        .expect("Should build");

    assert!(engine.config().collect_statistics);
}

#[test]
fn test_query_engine_builder_full_config() {
    let catalog = Arc::new(MemoryCatalog::new());
    let file_io = test_file_io();
    let engine = QueryEngineBuilder::new()
        .with_catalog(catalog)
        .with_file_io(file_io)
        .with_parallelism(8)
        .with_batch_size(2048)
        .with_memory_limit_gb(2)
        .enable_information_schema(true)
        .collect_statistics(true)
        .with_default_catalog_name("my_catalog")
        .with_default_schema_name("my_schema")
        .build()
        .expect("Should build");

    let config = engine.config();
    assert_eq!(config.target_partitions, 8);
    assert_eq!(config.batch_size, 2048);
    assert_eq!(config.memory_limit, Some(2 * 1024 * 1024 * 1024));
    assert!(config.information_schema);
    assert!(config.collect_statistics);
    assert_eq!(config.default_catalog, "my_catalog");
    assert_eq!(config.default_schema, "my_schema");
}

#[test]
fn test_query_engine_builder_requires_catalog() {
    let file_io = test_file_io();
    let result = QueryEngineBuilder::new().with_file_io(file_io).build();
    assert!(result.is_err());
}

// ============================================================================
// QueryEngine Direct Construction Tests
// ============================================================================

#[test]
fn test_query_engine_new() {
    let catalog = Arc::new(MemoryCatalog::new());
    let file_io = test_file_io();
    let engine = QueryEngine::new(catalog, file_io);

    // Should have default config
    let config = engine.config();
    assert!(config.target_partitions > 0);
}

#[test]
fn test_query_engine_with_config() {
    let catalog = Arc::new(MemoryCatalog::new());
    let file_io = test_file_io();
    let config = QueryEngineConfig::default();
    let engine = QueryEngine::with_config(catalog, file_io, config);

    assert!(engine.config().target_partitions > 0);
}

#[test]
fn test_query_engine_session_context_accessible() {
    let catalog = Arc::new(MemoryCatalog::new());
    let file_io = test_file_io();
    let engine = QueryEngine::new(catalog, file_io);

    // Should be able to access the session context
    let _ctx = engine.context();
}

#[test]
fn test_query_engine_config_default() {
    let config = QueryEngineConfig::default();

    assert_eq!(config.default_catalog, "penguin");
    assert_eq!(config.default_schema, "default");
    assert!(config.target_partitions > 0);
    assert!(config.batch_size > 0);
}

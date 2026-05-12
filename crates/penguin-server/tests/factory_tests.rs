//! Integration tests for penguin-server factory pattern
//!
//! These tests verify the public API of ServerFactory and ServerFactoryBuilder.

use penguin_catalog::CatalogConfig;
use penguin_server::ServerFactoryBuilder;
use penguin_storage::FileIOConfig;

// ============================================================================
// ServerFactoryBuilder Integration Tests
// ============================================================================

#[test]
fn test_server_factory_builder_defaults() {
    let config = ServerFactoryBuilder::new().build_config();

    // Verify defaults
    assert!(matches!(config.catalog, CatalogConfig::Memory));
    assert!(config.server.enable_rest_catalog);
    assert!(config.server.enable_sql_endpoint);
    assert!(config.server.auto_discover_tables);
}

#[test]
fn test_server_factory_builder_memory_catalog() {
    let config = ServerFactoryBuilder::new()
        .with_memory_catalog()
        .build_config();

    assert!(matches!(config.catalog, CatalogConfig::Memory));
}

#[test]
fn test_server_factory_builder_rest_catalog() {
    let config = ServerFactoryBuilder::new()
        .with_rest_catalog("http://catalog.example.com")
        .build_config();

    match config.catalog {
        CatalogConfig::Rest { uri, .. } => {
            assert_eq!(uri, "http://catalog.example.com");
        }
        _ => panic!("Expected REST catalog"),
    }
}

#[test]
fn test_server_factory_builder_local_storage() {
    let config = ServerFactoryBuilder::new()
        .with_local_storage("/data/warehouse")
        .build_config();

    match config.storage {
        FileIOConfig::Local { root } => {
            assert_eq!(root, "/data/warehouse");
        }
        _ => panic!("Expected local storage"),
    }
}

#[test]
fn test_server_factory_builder_s3_storage() {
    let config = ServerFactoryBuilder::new()
        .with_s3_storage("my-iceberg-bucket", "us-west-2")
        .build_config();

    match config.storage {
        FileIOConfig::S3 { bucket, region, .. } => {
            assert_eq!(bucket, "my-iceberg-bucket");
            assert_eq!(region, "us-west-2");
        }
        _ => panic!("Expected S3 storage"),
    }
}

#[test]
fn test_server_factory_builder_warehouse_path() {
    let config = ServerFactoryBuilder::new()
        .with_warehouse_path("/data/iceberg/warehouse")
        .build_config();

    assert_eq!(config.server.warehouse_path, "/data/iceberg/warehouse");
}

#[test]
fn test_server_factory_builder_rest_catalog_enabled() {
    let config = ServerFactoryBuilder::new()
        .with_rest_catalog_enabled(false)
        .build_config();

    assert!(!config.server.enable_rest_catalog);
}

#[test]
fn test_server_factory_builder_sql_endpoint_enabled() {
    let config = ServerFactoryBuilder::new()
        .with_sql_endpoint_enabled(false)
        .build_config();

    assert!(!config.server.enable_sql_endpoint);
}

#[test]
fn test_server_factory_builder_auto_discover() {
    let config = ServerFactoryBuilder::new()
        .with_auto_discover(false)
        .build_config();

    assert!(!config.server.auto_discover_tables);
}

#[test]
fn test_server_factory_builder_sync_interval() {
    let config = ServerFactoryBuilder::new()
        .with_sync_interval(300)
        .build_config();

    assert_eq!(config.server.sync_interval_secs, Some(300));
}

#[test]
fn test_server_factory_builder_without_sync() {
    let config = ServerFactoryBuilder::new()
        .with_sync_interval(300)
        .without_sync()
        .build_config();

    assert!(config.server.sync_interval_secs.is_none());
}

#[test]
fn test_server_factory_builder_state_file() {
    let config = ServerFactoryBuilder::new()
        .with_state_file("/var/lib/penguin/state.json")
        .build_config();

    assert_eq!(
        config.server.state_file,
        Some("/var/lib/penguin/state.json".to_string())
    );
}

#[test]
fn test_server_factory_builder_full_configuration() {
    let config = ServerFactoryBuilder::new()
        .with_memory_catalog()
        .with_local_storage("/data/warehouse")
        .with_warehouse_path("/data/warehouse")
        .with_rest_catalog_enabled(true)
        .with_sql_endpoint_enabled(true)
        .with_auto_discover(true)
        .with_sync_interval(600)
        .with_state_file("/var/lib/penguin/state.json")
        .build_config();

    assert!(matches!(config.catalog, CatalogConfig::Memory));
    match config.storage {
        FileIOConfig::Local { root } => assert_eq!(root, "/data/warehouse"),
        _ => panic!("Expected local storage"),
    }
    assert_eq!(config.server.warehouse_path, "/data/warehouse");
    assert!(config.server.enable_rest_catalog);
    assert!(config.server.enable_sql_endpoint);
    assert!(config.server.auto_discover_tables);
    assert_eq!(config.server.sync_interval_secs, Some(600));
}

// ============================================================================
// ServerFactory Integration Tests
// ============================================================================

#[tokio::test]
async fn test_server_factory_from_builder() {
    let temp_dir = std::env::temp_dir().to_string_lossy().to_string();
    let result = ServerFactoryBuilder::new()
        .with_memory_catalog()
        .with_local_storage(&temp_dir)
        .with_warehouse_path(&temp_dir)
        .with_auto_discover(false) // Disable to avoid file system scanning
        .build()
        .await;

    assert!(result.is_ok());
}

//! Configuration for AWS Glue Catalog
//!
//! Provides a builder pattern for constructing Glue catalog configurations
//! with validation and sensible defaults.

use serde::{Deserialize, Serialize};

/// Configuration for connecting to AWS Glue Data Catalog
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlueCatalogConfig {
    /// AWS region (e.g., "us-east-1")
    pub region: String,

    /// Glue Catalog ID (defaults to AWS account ID if not specified)
    pub catalog_id: Option<String>,

    /// S3 warehouse location for table data (e.g., "s3://bucket/warehouse")
    pub warehouse: String,

    /// AWS profile name to use for credentials
    pub profile: Option<String>,

    /// Optional endpoint URL for Glue (useful for LocalStack testing)
    pub endpoint_url: Option<String>,

    /// Whether to skip metadata location validation
    #[serde(default)]
    pub skip_metadata_location_validation: bool,
}

impl GlueCatalogConfig {
    /// Create a new builder for GlueCatalogConfig
    pub fn builder() -> GlueCatalogConfigBuilder {
        GlueCatalogConfigBuilder::default()
    }
}

/// Builder for GlueCatalogConfig
#[derive(Debug, Default)]
pub struct GlueCatalogConfigBuilder {
    region: Option<String>,
    catalog_id: Option<String>,
    warehouse: Option<String>,
    profile: Option<String>,
    endpoint_url: Option<String>,
    skip_metadata_location_validation: bool,
}

impl GlueCatalogConfigBuilder {
    /// Set the AWS region
    pub fn region(mut self, region: impl Into<String>) -> Self {
        self.region = Some(region.into());
        self
    }

    /// Set the Glue catalog ID (defaults to account ID)
    pub fn catalog_id(mut self, catalog_id: impl Into<String>) -> Self {
        self.catalog_id = Some(catalog_id.into());
        self
    }

    /// Set the S3 warehouse location
    pub fn warehouse(mut self, warehouse: impl Into<String>) -> Self {
        self.warehouse = Some(warehouse.into());
        self
    }

    /// Set the AWS profile to use for credentials
    pub fn profile(mut self, profile: impl Into<String>) -> Self {
        self.profile = Some(profile.into());
        self
    }

    /// Set a custom endpoint URL (for LocalStack or other testing)
    pub fn endpoint_url(mut self, endpoint_url: impl Into<String>) -> Self {
        self.endpoint_url = Some(endpoint_url.into());
        self
    }

    /// Skip metadata location validation
    pub fn skip_metadata_location_validation(mut self, skip: bool) -> Self {
        self.skip_metadata_location_validation = skip;
        self
    }

    /// Build the configuration
    pub fn build(self) -> Result<GlueCatalogConfig, ConfigError> {
        let region = self.region.ok_or(ConfigError::MissingField("region"))?;
        let warehouse = self
            .warehouse
            .ok_or(ConfigError::MissingField("warehouse"))?;

        // Validate warehouse is an S3 path
        if !warehouse.starts_with("s3://") && !warehouse.starts_with("s3a://") {
            return Err(ConfigError::InvalidWarehouse(
                "Warehouse must be an S3 path (s3:// or s3a://)".to_string(),
            ));
        }

        Ok(GlueCatalogConfig {
            region,
            catalog_id: self.catalog_id,
            warehouse,
            profile: self.profile,
            endpoint_url: self.endpoint_url,
            skip_metadata_location_validation: self.skip_metadata_location_validation,
        })
    }
}

/// Configuration errors
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("Missing required field: {0}")]
    MissingField(&'static str),

    #[error("Invalid warehouse location: {0}")]
    InvalidWarehouse(String),

    #[error("Invalid region: {0}")]
    InvalidRegion(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_builder_basic() {
        let config = GlueCatalogConfig::builder()
            .region("us-east-1")
            .warehouse("s3://my-bucket/warehouse")
            .build()
            .unwrap();

        assert_eq!(config.region, "us-east-1");
        assert_eq!(config.warehouse, "s3://my-bucket/warehouse");
        assert!(config.catalog_id.is_none());
        assert!(config.profile.is_none());
        assert!(config.endpoint_url.is_none());
        assert!(!config.skip_metadata_location_validation);
    }

    #[test]
    fn test_builder_with_all_options() {
        let config = GlueCatalogConfig::builder()
            .region("eu-west-1")
            .warehouse("s3a://data-lake/iceberg")
            .catalog_id("123456789012")
            .profile("production")
            .endpoint_url("http://localhost:4566")
            .skip_metadata_location_validation(true)
            .build()
            .unwrap();

        assert_eq!(config.region, "eu-west-1");
        assert_eq!(config.warehouse, "s3a://data-lake/iceberg");
        assert_eq!(config.catalog_id, Some("123456789012".to_string()));
        assert_eq!(config.profile, Some("production".to_string()));
        assert_eq!(
            config.endpoint_url,
            Some("http://localhost:4566".to_string())
        );
        assert!(config.skip_metadata_location_validation);
    }

    #[test]
    fn test_builder_missing_region() {
        let result = GlueCatalogConfig::builder()
            .warehouse("s3://bucket/warehouse")
            .build();

        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(matches!(err, ConfigError::MissingField("region")));
    }

    #[test]
    fn test_builder_missing_warehouse() {
        let result = GlueCatalogConfig::builder().region("us-east-1").build();

        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(matches!(err, ConfigError::MissingField("warehouse")));
    }

    #[test]
    fn test_builder_invalid_warehouse_path() {
        let result = GlueCatalogConfig::builder()
            .region("us-east-1")
            .warehouse("/local/path/warehouse")
            .build();

        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(matches!(err, ConfigError::InvalidWarehouse(_)));
    }

    #[test]
    fn test_builder_accepts_s3a_scheme() {
        let config = GlueCatalogConfig::builder()
            .region("us-west-2")
            .warehouse("s3a://bucket/path")
            .build()
            .unwrap();

        assert_eq!(config.warehouse, "s3a://bucket/path");
    }

    #[test]
    fn test_config_serialization() {
        let config = GlueCatalogConfig::builder()
            .region("us-east-1")
            .warehouse("s3://bucket/warehouse")
            .catalog_id("123456789012")
            .build()
            .unwrap();

        let json = serde_json::to_string(&config).unwrap();
        assert!(json.contains("us-east-1"));
        assert!(json.contains("s3://bucket/warehouse"));
        assert!(json.contains("123456789012"));
    }

    #[test]
    fn test_config_deserialization() {
        let json = r#"{
            "region": "ap-northeast-1",
            "warehouse": "s3://tokyo-bucket/data",
            "catalog_id": null,
            "profile": "dev",
            "endpoint_url": null,
            "skip_metadata_location_validation": false
        }"#;

        let config: GlueCatalogConfig = serde_json::from_str(json).unwrap();
        assert_eq!(config.region, "ap-northeast-1");
        assert_eq!(config.warehouse, "s3://tokyo-bucket/data");
        assert!(config.catalog_id.is_none());
        assert_eq!(config.profile, Some("dev".to_string()));
        assert!(!config.skip_metadata_location_validation);
    }

    #[test]
    fn test_config_error_display() {
        let err = ConfigError::MissingField("region");
        assert_eq!(format!("{}", err), "Missing required field: region");

        let err = ConfigError::InvalidWarehouse("Must be S3".to_string());
        assert_eq!(format!("{}", err), "Invalid warehouse location: Must be S3");

        let err = ConfigError::InvalidRegion("xyz".to_string());
        assert_eq!(format!("{}", err), "Invalid region: xyz");
    }
}

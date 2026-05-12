//! Glue Catalog Factory
//!
//! Factory pattern implementation for creating GlueCatalog instances.
//! This module handles the complexity of configuring AWS SDK clients
//! and catalog instances.

use std::sync::Arc;

use aws_config::{BehaviorVersion, SdkConfig};
use aws_sdk_glue::{config::Builder, Client as GlueClient};
use penguin_storage::FileIO;

use super::{catalog::GlueCatalog, config::GlueCatalogConfig, error::GlueResult};
use crate::state::StateStore;

/// Factory for creating Glue Catalog instances
///
/// The factory pattern encapsulates the complexity of:
/// - Configuring AWS SDK with appropriate credentials and region
/// - Creating properly initialized catalog instances
///
/// # Example
///
/// ```rust,ignore
/// use penguin_catalog::glue::{GlueCatalogFactory, GlueCatalogConfig};
///
/// let factory = GlueCatalogFactory::new();
///
/// let config = GlueCatalogConfig::builder()
///     .region("us-east-1")
///     .warehouse("s3://my-bucket/warehouse")
///     .build()?;
///
/// let catalog = factory.create(config).await?;
/// ```
#[derive(Debug, Default)]
pub struct GlueCatalogFactory;

impl GlueCatalogFactory {
    /// Create a new factory
    pub fn new() -> Self {
        Self
    }

    /// Create a Glue catalog from configuration
    ///
    /// This is the main entry point for creating catalog instances.
    /// The factory will:
    /// 1. Load AWS configuration (credentials, region)
    /// 2. Create the Glue SDK client
    /// 3. Return a ready-to-use catalog instance
    pub async fn create(&self, config: GlueCatalogConfig) -> GlueResult<GlueCatalog> {
        let client = self.create_client(&config).await?;
        Ok(GlueCatalog::new(config, client))
    }

    /// Create a Glue catalog with a custom client
    ///
    /// Use this when you need to inject a custom Glue client,
    /// for example when using LocalStack for testing.
    pub fn create_with_client(&self, config: GlueCatalogConfig, client: GlueClient) -> GlueCatalog {
        GlueCatalog::new(config, client)
    }

    /// Create a Glue catalog with FileIO for S3 metadata access
    ///
    /// This is the preferred method when you need to load table metadata
    /// from S3. The FileIO is used to read Iceberg metadata JSON files.
    pub async fn create_with_file_io(
        &self,
        config: GlueCatalogConfig,
        file_io: Arc<FileIO>,
    ) -> GlueResult<GlueCatalog> {
        let client = self.create_client(&config).await?;
        Ok(GlueCatalog::with_file_io(config, client, file_io))
    }

    /// Create a Glue catalog with FileIO and StateStore
    ///
    /// This is the full-featured method that enables:
    /// - Loading table metadata from S3 (via FileIO)
    /// - Persisting branch/ref state to a pluggable store (Postgres, DynamoDB,
    ///   etc.)
    ///
    /// For Glue-governed catalogs, the StateStore is critical because:
    /// - Glue is the source of truth for table schema, partitions, snapshots
    /// - Penguin adds a branching layer WITHOUT modifying S3 metadata
    /// - Branch state must be stored somewhere persistent across restarts
    pub async fn create_with_file_io_and_state_store(
        &self,
        config: GlueCatalogConfig,
        file_io: Arc<FileIO>,
        state_store: Arc<dyn StateStore>,
    ) -> GlueResult<GlueCatalog> {
        let client = self.create_client(&config).await?;
        Ok(GlueCatalog::with_state_store(
            config,
            client,
            file_io,
            state_store,
        ))
    }

    /// Create the AWS Glue client based on configuration
    async fn create_client(&self, config: &GlueCatalogConfig) -> GlueResult<GlueClient> {
        // Build AWS config
        let mut aws_config_loader = aws_config::defaults(BehaviorVersion::latest())
            .region(aws_config::Region::new(config.region.clone()));

        // Use profile if specified (otherwise uses default credential chain)
        if let Some(profile) = &config.profile {
            aws_config_loader = aws_config_loader.profile_name(profile);
        }

        let aws_config: SdkConfig = aws_config_loader.load().await;

        // Build Glue client config
        let mut glue_config_builder: Builder = Builder::from(&aws_config);

        // Set custom endpoint if specified (for LocalStack)
        if let Some(endpoint_url) = &config.endpoint_url {
            glue_config_builder = glue_config_builder.endpoint_url(endpoint_url);
        }

        let client = GlueClient::from_conf(glue_config_builder.build());

        // Verify connectivity by attempting to get databases (optional)
        // This helps catch configuration issues early
        tracing::debug!(
            "Created Glue client for region {} with warehouse {}",
            config.region,
            config.warehouse
        );

        Ok(client)
    }
}

/// Builder for GlueCatalogFactory with additional options
#[derive(Debug, Default)]
pub struct GlueCatalogFactoryBuilder {
    verify_connectivity: bool,
}

impl GlueCatalogFactoryBuilder {
    /// Create a new builder
    pub fn new() -> Self {
        Self::default()
    }

    /// Verify connectivity when creating catalogs
    pub fn verify_connectivity(mut self, verify: bool) -> Self {
        self.verify_connectivity = verify;
        self
    }

    /// Build the factory
    pub fn build(self) -> GlueCatalogFactory {
        // For now, we just return the default factory
        // The verify_connectivity option could be used in the future
        GlueCatalogFactory::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_factory_builder() {
        let factory = GlueCatalogFactoryBuilder::new()
            .verify_connectivity(true)
            .build();

        // Just verify it builds without panicking - use drop to consume the value
        drop(factory);
    }
}

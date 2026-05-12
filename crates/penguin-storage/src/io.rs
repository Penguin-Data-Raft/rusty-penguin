//! File I/O abstraction layer

use object_store::{
    aws::AmazonS3Builder, azure::MicrosoftAzureBuilder, gcp::GoogleCloudStorageBuilder,
    local::LocalFileSystem, ObjectStore,
};
use penguin_core::{PenguinError, Result};
use serde::{Deserialize, Serialize};
use std::{path::Path, sync::Arc};
use url::Url;

/// Configuration for file I/O
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum FileIOConfig {
    Local {
        root: String,
    },
    S3 {
        region: String,
        bucket: String,
        access_key_id: Option<String>,
        secret_access_key: Option<String>,
        /// AWS profile to use from ~/.aws/credentials (default: "default")
        #[serde(default)]
        profile: Option<String>,
    },
    Gcs {
        bucket: String,
        service_account_key: Option<String>,
    },
    Azure {
        account: String,
        container: String,
        access_key: Option<String>,
    },
}

/// Read AWS credentials from ~/.aws/credentials file
fn read_aws_credentials(profile: &str) -> Option<(String, String)> {
    let credentials_path = dirs::home_dir()?.join(".aws").join("credentials");
    let content = std::fs::read_to_string(&credentials_path).ok()?;
    
    let mut in_profile = false;
    let mut access_key = None;
    let mut secret_key = None;
    
    for line in content.lines() {
        let line = line.trim();
        if line.starts_with('[') && line.ends_with(']') {
            let section = &line[1..line.len()-1];
            in_profile = section == profile;
            continue;
        }
        
        if in_profile {
            if let Some((key, value)) = line.split_once('=') {
                let key = key.trim();
                let value = value.trim();
                match key {
                    "aws_access_key_id" => access_key = Some(value.to_string()),
                    "aws_secret_access_key" => secret_key = Some(value.to_string()),
                    _ => {}
                }
            }
        }
    }
    
    access_key.zip(secret_key)
}

/// File I/O handler for reading and writing files
pub struct FileIO {
    store: Arc<dyn ObjectStore>,
}

impl FileIO {
    /// Create a FileIO from an existing ObjectStore.
    ///
    /// This is primarily used by `FileIOBuilder` but can also be used
    /// directly when you have a pre-configured ObjectStore.
    pub fn from_store(store: Arc<dyn ObjectStore>) -> Self {
        Self { store }
    }

    /// Create a new FileIO instance from configuration
    pub fn from_config(config: FileIOConfig) -> Result<Self> {
        let store: Arc<dyn ObjectStore> = match config {
            FileIOConfig::Local { root } => {
                Arc::new(LocalFileSystem::new_with_prefix(Path::new(&root)).map_err(|e| {
                    PenguinError::Storage(format!("Failed to create local filesystem: {}", e))
                })?)
            }
            FileIOConfig::S3 {
                region,
                bucket,
                access_key_id,
                secret_access_key,
                profile,
            } => {
                let mut builder = AmazonS3Builder::new()
                    .with_region(&region)
                    .with_bucket_name(&bucket);
                
                // Priority: 1. Explicit config, 2. Environment vars, 3. ~/.aws/credentials
                let (key, secret) = match (access_key_id, secret_access_key) {
                    (Some(key), Some(secret)) => (Some(key), Some(secret)),
                    _ => {
                        // Try environment variables
                        match (std::env::var("AWS_ACCESS_KEY_ID"), std::env::var("AWS_SECRET_ACCESS_KEY")) {
                            (Ok(key), Ok(secret)) => (Some(key), Some(secret)),
                            _ => {
                                // Fall back to ~/.aws/credentials
                                let profile_name = profile.as_deref().unwrap_or("default");
                                if let Some((key, secret)) = read_aws_credentials(profile_name) {
                                    (Some(key), Some(secret))
                                } else {
                                    (None, None)
                                }
                            }
                        }
                    }
                };
                
                if let (Some(key), Some(secret)) = (key, secret) {
                    builder = builder.with_access_key_id(&key).with_secret_access_key(&secret);
                } else if let Ok(uri) = std::env::var("AWS_CONTAINER_CREDENTIALS_RELATIVE_URI") {
                    // ECS/Fargate: use container credential provider 
                    // This MUST be set before building to avoid IMDS fallback
                    builder = builder.with_config(
                        object_store::aws::AmazonS3ConfigKey::ContainerCredentialsRelativeUri,
                        uri
                    );
                }
                // Otherwise: let object_store try IMDS (EC2) or other providers
                
                Arc::new(builder.build().map_err(|e| {
                    PenguinError::Storage(format!("Failed to create S3 store: {}", e))
                })?)
            }
            FileIOConfig::Gcs {
                bucket,
                service_account_key,
            } => {
                let mut builder = GoogleCloudStorageBuilder::new().with_bucket_name(&bucket);
                
                if let Some(key) = service_account_key {
                    builder = builder.with_service_account_key(&key);
                }
                // If no explicit credentials, object_store uses Application Default Credentials
                // This works with: GKE Workload Identity, Compute Engine default service account,
                // GOOGLE_APPLICATION_CREDENTIALS env var, or gcloud auth
                
                Arc::new(builder.build().map_err(|e| {
                    PenguinError::Storage(format!("Failed to create GCS store: {}", e))
                })?)
            }
            FileIOConfig::Azure {
                account,
                container,
                access_key,
            } => {
                let mut builder = MicrosoftAzureBuilder::new()
                    .with_account(&account)
                    .with_container_name(&container);
                
                if let Some(key) = access_key {
                    builder = builder.with_access_key(&key);
                }
                // If no explicit credentials, object_store uses Azure Default Credential chain:
                // - Azure Managed Identity (VM, AKS, App Service, Azure Functions)
                // - Azure CLI credentials
                // - Environment variables (AZURE_CLIENT_ID, AZURE_TENANT_ID, AZURE_CLIENT_SECRET)
                // Note: Key Vault is NOT directly supported - use Managed Identity to access Key Vault,
                // then fetch secrets at application startup if needed
                
                Arc::new(builder.build().map_err(|e| {
                    PenguinError::Storage(format!("Failed to create Azure store: {}", e))
                })?)
            }
        };

        Ok(Self { store })
    }

    /// Create a FileIO from a URL
    pub fn from_url(url: &str) -> Result<Self> {
        let parsed = Url::parse(url)
            .map_err(|e| PenguinError::Storage(format!("Invalid URL: {}", e)))?;

        match parsed.scheme() {
            "file" => {
                let path = parsed.path();
                Self::from_config(FileIOConfig::Local {
                    root: path.to_string(),
                })
            }
            "s3" | "s3a" => {
                let bucket = parsed
                    .host_str()
                    .ok_or_else(|| PenguinError::Storage("Missing bucket in S3 URL".to_string()))?;
                Self::from_config(FileIOConfig::S3 {
                    region: "us-east-1".to_string(), // Default region
                    bucket: bucket.to_string(),
                    access_key_id: None,
                    secret_access_key: None,
                    profile: None,
                })
            }
            scheme => Err(PenguinError::Storage(format!(
                "Unsupported URL scheme: {}",
                scheme
            ))),
        }
    }

    /// Get the underlying object store
    pub fn store(&self) -> &Arc<dyn ObjectStore> {
        &self.store
    }

    /// Get the underlying object store (alias for DataFusion integration)
    pub fn object_store(&self) -> Arc<dyn ObjectStore> {
        self.store.clone()
    }

    /// Get the size of a file in bytes
    pub async fn file_size(&self, path: &str) -> Result<usize> {
        let location = object_store::path::Path::from(path);
        let meta = self
            .store
            .head(&location)
            .await
            .map_err(|e| PenguinError::Storage(format!("Failed to get file size for {}: {}", path, e)))?;
        Ok(meta.size)
    }

    /// Read a file as bytes
    pub async fn read(&self, path: &str) -> Result<bytes::Bytes> {
        let location = object_store::path::Path::from(path);
        let result = self
            .store
            .get(&location)
            .await
            .map_err(|e| PenguinError::Storage(format!("Failed to read file {}: {}", path, e)))?;
        
        result
            .bytes()
            .await
            .map_err(|e| PenguinError::Storage(format!("Failed to read bytes from {}: {}", path, e)))
    }

    /// Write bytes to a file
    pub async fn write(&self, path: &str, data: bytes::Bytes) -> Result<()> {
        let location = object_store::path::Path::from(path);
        self.store
            .put(&location, data.into())
            .await
            .map_err(|e| PenguinError::Storage(format!("Failed to write file {}: {}", path, e)))?;
        Ok(())
    }

    /// Check if a file exists
    pub async fn exists(&self, path: &str) -> Result<bool> {
        let location = object_store::path::Path::from(path);
        match self.store.head(&location).await {
            Ok(_) => Ok(true),
            Err(object_store::Error::NotFound { .. }) => Ok(false),
            Err(e) => Err(PenguinError::Storage(format!(
                "Failed to check if file exists {}: {}",
                path, e
            ))),
        }
    }

    /// Delete a file
    pub async fn delete(&self, path: &str) -> Result<()> {
        let location = object_store::path::Path::from(path);
        self.store
            .delete(&location)
            .await
            .map_err(|e| PenguinError::Storage(format!("Failed to delete file {}: {}", path, e)))?;
        Ok(())
    }

    /// List files in a directory
    pub async fn list(&self, prefix: &str) -> Result<Vec<String>> {
        let location = object_store::path::Path::from(prefix);
        let list_result = self.store.list(Some(&location));
        
        let mut paths = Vec::new();
        use futures::StreamExt;
        let mut stream = list_result;
        
        while let Some(result) = stream.next().await {
            let meta = result.map_err(|e| {
                PenguinError::Storage(format!("Failed to list files in {}: {}", prefix, e))
            })?;
            paths.push(meta.location.to_string());
        }
        
        Ok(paths)
    }

    // Branch-aware operations for Write-Audit-Publish workflows

    /// Write table metadata JSON file for a specific branch/snapshot
    /// Path format: {table_location}/metadata/v{version}.metadata.json
    pub async fn write_metadata_file(
        &self,
        table_location: &str,
        version: i64,
        metadata_json: &str,
    ) -> Result<String> {
        let path = format!("{}/metadata/v{}.metadata.json", table_location, version);
        self.write(&path, bytes::Bytes::from(metadata_json.to_string()))
            .await?;
        Ok(path)
    }

    /// Read table metadata JSON file
    pub async fn read_metadata_file(&self, metadata_path: &str) -> Result<String> {
        let bytes = self.read(metadata_path).await?;
        String::from_utf8(bytes.to_vec())
            .map_err(|e| PenguinError::Storage(format!("Invalid UTF-8 in metadata file: {}", e)))
    }

    /// Write manifest list file for a snapshot
    /// Path format: {table_location}/metadata/snap-{snapshot_id}-{random}.avro
    pub async fn write_manifest_list(
        &self,
        table_location: &str,
        snapshot_id: i64,
        manifest_list_data: bytes::Bytes,
    ) -> Result<String> {
        let random_suffix = uuid::Uuid::new_v4();
        let path = format!(
            "{}/metadata/snap-{}-{}.avro",
            table_location, snapshot_id, random_suffix
        );
        self.write(&path, manifest_list_data).await?;
        Ok(path)
    }

    /// Write manifest file
    /// Path format: {table_location}/metadata/{random}-m{manifest_number}.avro
    pub async fn write_manifest(
        &self,
        table_location: &str,
        manifest_number: i32,
        manifest_data: bytes::Bytes,
    ) -> Result<String> {
        let random_prefix = uuid::Uuid::new_v4();
        let path = format!(
            "{}/metadata/{}-m{}.avro",
            table_location, random_prefix, manifest_number
        );
        self.write(&path, manifest_data).await?;
        Ok(path)
    }

    /// Write data file (Parquet) - branch-aware path
    /// Path format: {table_location}/data/{partition_path}/{filename}.parquet
    pub async fn write_data_file(
        &self,
        table_location: &str,
        partition_path: Option<&str>,
        filename: &str,
        data: bytes::Bytes,
    ) -> Result<String> {
        let path = if let Some(partition) = partition_path {
            format!("{}/data/{}/{}.parquet", table_location, partition, filename)
        } else {
            format!("{}/data/{}.parquet", table_location, filename)
        };
        self.write(&path, data).await?;
        Ok(path)
    }

    /// List all metadata files for a table (useful for branch lineage)
    pub async fn list_metadata_files(&self, table_location: &str) -> Result<Vec<String>> {
        let prefix = format!("{}/metadata/", table_location);
        let files = self.list(&prefix).await?;
        Ok(files
            .into_iter()
            .filter(|f| f.ends_with(".metadata.json"))
            .collect())
    }

    /// List all manifest lists for a table
    pub async fn list_manifest_lists(&self, table_location: &str) -> Result<Vec<String>> {
        let prefix = format!("{}/metadata/", table_location);
        let files = self.list(&prefix).await?;
        Ok(files
            .into_iter()
            .filter(|f| f.contains("snap-") && f.ends_with(".avro"))
            .collect())
    }

    /// Copy data files for cherry-pick operations
    /// Creates a new reference without duplicating actual data
    pub async fn copy_metadata_file(
        &self,
        source_path: &str,
        dest_path: &str,
    ) -> Result<()> {
        let data = self.read(source_path).await?;
        self.write(dest_path, data).await
    }

    /// Cleanup old metadata files based on retention policy
    pub async fn cleanup_metadata(
        &self,
        table_location: &str,
        keep_versions: usize,
    ) -> Result<Vec<String>> {
        let mut metadata_files = self.list_metadata_files(table_location).await?;
        
        // Sort by version number (extract from filename)
        metadata_files.sort_by(|a, b| {
            let a_version = extract_version(a).unwrap_or(0);
            let b_version = extract_version(b).unwrap_or(0);
            b_version.cmp(&a_version) // Descending order
        });

        let mut deleted = Vec::new();
        if metadata_files.len() > keep_versions {
            for file in metadata_files.iter().skip(keep_versions) {
                self.delete(file).await?;
                deleted.push(file.clone());
            }
        }

        Ok(deleted)
    }
}

/// Extract version number from metadata filename
fn extract_version(path: &str) -> Option<i64> {
    path.split('/')
        .last()?
        .strip_prefix("v")?
        .strip_suffix(".metadata.json")?
        .parse()
        .ok()
}

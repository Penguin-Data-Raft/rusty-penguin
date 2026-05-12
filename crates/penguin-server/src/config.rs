//! Server configuration

use penguin_catalog::CatalogConfig;
use penguin_storage::FileIOConfig;
use serde::{Deserialize, Serialize};
use std::fs;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub catalog: CatalogConfig,
    pub storage: FileIOConfig,
    pub server: ServerConfig,
    #[serde(default)]
    pub auth: AuthConfig,
}

/// Authentication configuration
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AuthConfig {
    /// Enable authentication (default: false for local dev)
    #[serde(default)]
    pub enabled: bool,
    
    /// API keys for authentication
    #[serde(default)]
    pub api_keys: Vec<ApiKeyConfig>,
    
    /// JWT configuration
    #[serde(default)]
    pub jwt: Option<JwtConfig>,
    
    /// User role mappings
    #[serde(default)]
    pub users: Vec<UserConfig>,
    
    /// Default role for authenticated but unmapped users
    #[serde(default)]
    pub default_role: Option<String>,
    
    /// Deny access to unmapped users (default: true)
    #[serde(default = "default_true")]
    pub deny_unmapped: bool,
    
    /// Database URL for storing API keys and RBAC data
    /// If not set, will try to use the catalog's state_store database
    #[serde(default)]
    pub database_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiKeyConfig {
    /// The API key value
    pub key: String,
    /// Optional name/identifier for the key
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JwtConfig {
    /// JWT secret (for HMAC) or public key (for RSA)
    pub secret: String,
    /// Algorithm (HS256, HS384, HS512, RS256, RS384, RS512)
    #[serde(default = "default_algorithm")]
    pub algorithm: String,
    /// Expected issuer
    pub issuer: Option<String>,
    /// Expected audience
    pub audience: Option<String>,
}

fn default_algorithm() -> String {
    "HS256".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserConfig {
    /// Identity pattern (exact or wildcard like "*@example.com")
    pub pattern: String,
    /// Role: admin, engineer, analyst, viewer
    pub role: String,
    /// Allowed namespaces (empty = all)
    #[serde(default)]
    pub namespaces: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerConfig {
    #[serde(default = "default_warehouse_path")]
    pub warehouse_path: String,
    #[serde(default)]
    pub enable_sql_endpoint: bool,
    #[serde(default)]
    pub enable_rest_catalog: bool,
    #[serde(default = "default_true")]
    pub auto_discover_tables: bool,
    /// Namespaces to discover tables from. If empty, discovers from all namespaces.
    #[serde(default)]
    pub auto_discover_namespaces: Vec<String>,
    #[serde(default)]
    pub sync_interval_secs: Option<u64>,
    #[serde(default)]
    pub state_file: Option<String>,
}

fn default_warehouse_path() -> String {
    "/tmp/penguin-warehouse".to_string()
}

fn default_true() -> bool {
    true
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            warehouse_path: default_warehouse_path(),
            enable_sql_endpoint: true,
            enable_rest_catalog: true,
            auto_discover_tables: true,
            auto_discover_namespaces: Vec::new(),
            sync_interval_secs: None,
            state_file: None,
        }
    }
}

impl Config {
    pub fn from_file(path: &str) -> anyhow::Result<Self> {
        let contents = fs::read_to_string(path)?;
        let config: Config = serde_yaml::from_str(&contents)?;
        Ok(config)
    }

    pub fn default_config() -> Self {
        Self {
            catalog: CatalogConfig::Memory,
            storage: FileIOConfig::Local {
                root: "/tmp/penguin-warehouse".to_string(),
            },
            server: ServerConfig::default(),
            auth: AuthConfig::default(),
        }
    }
}

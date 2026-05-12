//! Penguin Server Library
//!
//! This crate provides the HTTP server for the Penguin Iceberg catalog.
//! It includes REST API endpoints for catalog operations and SQL query
//! execution.
//!
//! # Factory Pattern
//!
//! Use `ServerFactory` or `ServerFactoryBuilder` to create server instances:
//!
//! ```rust,ignore
//! use penguin_server::{ServerFactory, ServerFactoryBuilder};
//!
//! // From configuration file
//! let server = ServerFactory::from_config_file("config.yaml").await?;
//!
//! // Using builder
//! let server = ServerFactoryBuilder::new()
//!     .with_memory_catalog()
//!     .with_local_storage("/data/warehouse")
//!     .with_rest_catalog_enabled(true)
//!     .build()
//!     .await?;
//! ```
//!
//! # Authentication
//!
//! Use `AuthBuilder` to configure multi-provider authentication:
//!
//! ```rust,ignore
//! use penguin_server::middleware::{AuthBuilder, RoleTemplate};
//!
//! let auth = AuthBuilder::new()
//!     .with_api_key("secret-key", Some("admin"))
//!     .with_jwt_secret("jwt-secret")?
//!     .with_aws_iam("us-east-1").await?
//!     .with_admin("admin")
//!     .with_viewer("*@partner.com", vec!["shared".to_string()])
//!     .build();
//! ```

pub mod api;
pub mod auth;
pub mod config;
pub mod db;
pub mod factory;
pub mod middleware;
pub mod server;

pub use config::{Config, ServerConfig};
pub use db::{check_migrations, ensure_database, run_migrations};
pub use factory::{ServerFactory, ServerFactoryBuilder};
// Re-export middleware types
pub use middleware::{AuthBuilder, AuthService, Permission, RoleTemplate};
pub use server::PenguinServer;

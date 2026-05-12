//! REST Catalog Client Module
//!
//! This module provides a client implementation for connecting to remote
//! Iceberg REST catalogs (Polaris, Tabular, Nessie, etc.).
//!
//! # Architecture
//!
//! The module follows the Factory pattern for creating catalog instances:
//!
//! ```text
//! ┌─────────────────────────────────────────────────────────────┐
//! │                    RestCatalogFactory                        │
//! │  - Creates RestCatalog instances from configuration          │
//! │  - Manages authentication providers                          │
//! │  - Configures HTTP clients with retry/timeout policies       │
//! └─────────────────────────────────────────────────────────────┘
//!                              │
//!                              ▼
//! ┌─────────────────────────────────────────────────────────────┐
//! │                      RestCatalog                             │
//! │  - Implements Catalog trait                                  │
//! │  - Delegates HTTP calls to RestHttpClient                    │
//! │  - Handles response parsing and error mapping                │
//! └─────────────────────────────────────────────────────────────┘
//!                              │
//!                              ▼
//! ┌─────────────────────────────────────────────────────────────┐
//! │                    RestHttpClient                            │
//! │  - Low-level HTTP operations                                 │
//! │  - Request/response serialization                            │
//! │  - Retry logic and error handling                            │
//! └─────────────────────────────────────────────────────────────┘
//!                              │
//!                              ▼
//! ┌─────────────────────────────────────────────────────────────┐
//! │                    AuthProvider (trait)                      │
//! │  - OAuth2TokenProvider                                       │
//! │  - BearerTokenProvider                                       │
//! │  - NoAuthProvider                                            │
//! │  - SigV4Provider (AWS) [planned]                             │
//! └─────────────────────────────────────────────────────────────┘
//! ```
//!
//! # Usage
//!
//! ```rust,ignore
//! use penguin_catalog::rest::{RestCatalogFactory, RestConfig};
//!
//! let config = RestConfig::builder()
//!     .uri("https://catalog.example.com")
//!     .warehouse("s3://my-bucket/warehouse")
//!     .bearer_token("my-token")
//!     .build()?;
//!
//! let factory = RestCatalogFactory::new();
//! let catalog = factory.create(config).await?;
//!
//! // Use catalog...
//! let namespaces = catalog.list_namespaces(None).await?;
//! ```

// Submodules
pub mod auth;
pub mod catalog;
pub mod client;
pub mod config;
pub mod error;
pub mod factory;
pub mod types;

// Re-export public API for convenience
pub use auth::{AuthProvider, BearerTokenProvider, NoAuthProvider, OAuth2TokenProvider};
pub use catalog::RestCatalog;
pub use client::{RestHttpClient, RestHttpClientBuilder, RetryConfig};
pub use config::{
    AuthConfig, ConfigError, HttpConfig, RestCatalogConfig, RestCatalogConfigBuilder,
};
pub use error::{RestError, RestResult};
pub use factory::{RestCatalogFactory, RestCatalogFactoryBuilder};
pub use types::*;

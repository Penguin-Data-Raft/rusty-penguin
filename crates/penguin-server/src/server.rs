//! HTTP server implementation

use crate::{api, config::Config, middleware::{AuthBuilder, AuthMiddlewareState, auth_middleware}};
use crate::auth::api_keys::ApiKeyManager;
use crate::auth::rbac::RbacAuthorizer;
use anyhow::Result;
use axum::{routing::get, Router, middleware as axum_middleware};
use penguin_catalog::{Catalog, TableDiscoveryService};
use penguin_query::QueryEngine;
use penguin_storage::FileIO;
use std::{collections::HashMap, net::SocketAddr, sync::Arc};
use tokio::sync::RwLock;
use tower_http::{cors::CorsLayer, trace::TraceLayer};
use utoipa::OpenApi;
use utoipa_swagger_ui::SwaggerUi;

/// The main Penguin server.
///
/// Use `ServerFactory` to create instances of this struct.
pub struct PenguinServer {
    pub(crate) catalog: Arc<dyn Catalog>,
    pub(crate) query_engine: Arc<QueryEngine>,
    pub(crate) file_io: Arc<FileIO>,
    pub(crate) discovery_service: Arc<TableDiscoveryService>,
    pub(crate) config: Config,
}

impl PenguinServer {
    /// Get a reference to the catalog.
    pub fn catalog(&self) -> &Arc<dyn Catalog> {
        &self.catalog
    }

    /// Get a reference to the query engine.
    pub fn query_engine(&self) -> &Arc<QueryEngine> {
        &self.query_engine
    }

    /// Get a reference to the file I/O handler.
    pub fn file_io(&self) -> &Arc<FileIO> {
        &self.file_io
    }

    /// Get a reference to the discovery service.
    pub fn discovery_service(&self) -> &Arc<TableDiscoveryService> {
        &self.discovery_service
    }

    /// Get a reference to the configuration.
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Start serving HTTP requests.
    pub async fn serve(self, addr: SocketAddr) -> Result<()> {
        // Initialize API key manager and RBAC if database is configured
        let (api_key_manager, rbac) = self.init_auth_managers().await;
        
        // Start periodic sync if configured
        if let Some(interval_secs) = self.config.server.sync_interval_secs {
            let discovery = self.discovery_service.clone();
            let state_file = self.config.server.state_file.clone();
            tokio::spawn(async move {
                let mut interval = tokio::time::interval(std::time::Duration::from_secs(interval_secs));
                loop {
                    interval.tick().await;
                    tracing::info!("Running periodic table sync...");
                    match discovery.sync().await {
                        Ok(result) => {
                            tracing::info!("Periodic sync: {}", result);
                        }
                        Err(e) => {
                            tracing::error!("Periodic sync failed: {}", e);
                        }
                    }
                    // Save state after sync
                    if let Some(ref state_file) = state_file {
                        if let Err(e) = discovery.save_state(state_file).await {
                            tracing::warn!("Failed to save catalog state: {}", e);
                        }
                    }
                }
            });
        }

        let app = self.create_router(api_key_manager, rbac);

        let listener = tokio::net::TcpListener::bind(addr).await?;
        tracing::info!("Server listening on {}", addr);
        axum::serve(listener, app).await?;

        Ok(())
    }
    
    /// Initialize the API key manager and RBAC authorizer from configuration
    async fn init_auth_managers(&self) -> (Option<Arc<ApiKeyManager>>, Option<Arc<RbacAuthorizer>>) {
        // First, try explicit database_url in auth config
        let db_url = if let Some(url) = &self.config.auth.database_url {
            Some(url.clone())
        } else {
            // Fall back to catalog's state_store database if it's SQL
            self.get_state_store_db_url()
        };
        
        let Some(url) = db_url else {
            tracing::info!("No database configured for auth - using config-file keys only");
            return (None, None);
        };
        
        // Create a shared connection pool
        let pool = match sqlx::postgres::PgPoolOptions::new()
            .max_connections(10)
            .connect(&url)
            .await
        {
            Ok(pool) => pool,
            Err(e) => {
                tracing::warn!("Failed to connect to database for auth: {}", e);
                return (None, None);
            }
        };
        
        // Initialize API key manager
        let api_key_manager = match ApiKeyManager::new(pool.clone()).await {
            Ok(manager) => {
                tracing::info!("API key manager initialized");
                Some(Arc::new(manager))
            }
            Err(e) => {
                tracing::warn!("Failed to initialize API key manager: {}", e);
                None
            }
        };
        
        // Initialize RBAC authorizer
        let rbac = match RbacAuthorizer::new(pool).await {
            Ok(authorizer) => {
                tracing::info!("RBAC authorizer initialized with built-in roles");
                Some(Arc::new(authorizer))
            }
            Err(e) => {
                tracing::warn!("Failed to initialize RBAC authorizer: {}", e);
                None
            }
        };
        
        (api_key_manager, rbac)
    }
    
    /// Try to get database URL from catalog's state_store config
    fn get_state_store_db_url(&self) -> Option<String> {
        use penguin_catalog::CatalogConfig;
        
        match &self.config.catalog {
            CatalogConfig::Glue { state_store, .. } => {
                if let Some(store_config) = state_store {
                    if let penguin_catalog::StateStoreConfig::Sql { uri, .. } = store_config {
                        return Some(uri.clone());
                    }
                }
            }
            _ => {}
        }
        None
    }

    fn create_router(self, api_key_manager: Option<Arc<ApiKeyManager>>, rbac: Option<Arc<RbacAuthorizer>>) -> Router {
        // Clone config before moving it into state
        let auth_config = self.config.auth.clone();
        
        let state = Arc::new(AppState {
            catalog: self.catalog,
            query_engine: self.query_engine,
            file_io: self.file_io,
            discovery_service: self.discovery_service,
            config: self.config,
            branch_owners: Arc::new(RwLock::new(HashMap::new())),
            api_key_manager,
            rbac,
        });

        // OpenAPI/Swagger UI
        let openapi = api::openapi::ApiDoc::openapi();

        let mut app = Router::new()
            .route("/health", get(api::health::health_check))
            .route("/api/v1/config", get(api::catalog::get_config))
            // Swagger UI (serves both /swagger-ui and /api-docs/openapi.json)
            .merge(SwaggerUi::new("/swagger-ui").url("/api-docs/openapi.json", openapi));

        // Add catalog endpoints if enabled
        if state.config.server.enable_rest_catalog {
            app = app
                .route(
                    "/api/v1/namespaces",
                    get(api::catalog::list_namespaces).post(api::catalog::create_namespace),
                )
                .route(
                    "/api/v1/namespaces/:namespace",
                    get(api::catalog::get_namespace),
                )
                .route(
                    "/api/v1/namespaces/:namespace/tables",
                    get(api::catalog::list_tables).post(api::catalog::create_table),
                )
                .route(
                    "/api/v1/namespaces/:namespace/register",
                    axum::routing::post(api::catalog::register_table),
                )
                .route(
                    "/api/v1/namespaces/:namespace/tables/:table",
                    get(api::catalog::load_table),
                )
                // Branch and Tag endpoints for Write-Audit-Publish
                .route(
                    "/api/v1/namespaces/:namespace/tables/:table/refs",
                    get(api::catalog::list_refs),
                )
                .route(
                    "/api/v1/namespaces/:namespace/tables/:table/refs/:ref",
                    get(api::catalog::get_ref).delete(api::catalog::delete_ref),
                )
                .route(
                    "/api/v1/namespaces/:namespace/tables/:table/branches/:branch",
                    axum::routing::post(api::catalog::create_branch),
                )
                .route(
                    "/api/v1/namespaces/:namespace/tables/:table/tags/:tag",
                    axum::routing::post(api::catalog::create_tag),
                )
                .route(
                    "/api/v1/namespaces/:namespace/tables/:table/branches/:branch/fast-forward",
                    axum::routing::post(api::catalog::fast_forward_branch),
                )
                .route(
                    "/api/v1/namespaces/:namespace/tables/:table/refs/:ref/metadata",
                    get(api::catalog::load_table_at_ref),
                )
                // Advanced branch operations
                .route(
                    "/api/v1/namespaces/:namespace/tables/:table/cherry-pick",
                    axum::routing::post(api::catalog::cherry_pick),
                )
                .route(
                    "/api/v1/namespaces/:namespace/tables/:table/merge",
                    axum::routing::post(api::catalog::merge_branch),
                )
                .route(
                    "/api/v1/namespaces/:namespace/tables/:table/conflicts/:branch_a/:branch_b",
                    get(api::catalog::detect_conflicts),
                )
                .route(
                    "/api/v1/namespaces/:namespace/tables/:table/branches/:branch/lineage",
                    get(api::catalog::get_branch_lineage),
                )
                .route(
                    "/api/v1/namespaces/:namespace/tables/:table/branches/cleanup",
                    axum::routing::post(api::catalog::cleanup_branches),
                )
                // Discovery and sync endpoints
                .route("/api/v1/sync", axum::routing::post(api::catalog::sync_tables))
                .route("/api/v1/state", get(api::catalog::get_catalog_state))
                // Admin endpoints for user/role/API key management
                .route("/api/v1/admin/stats", get(api::admin::get_admin_stats))
                .route("/api/v1/admin/permissions", get(api::admin::list_permissions))
                .route(
                    "/api/v1/admin/roles",
                    get(api::admin::list_roles).post(api::admin::create_role),
                )
                .route(
                    "/api/v1/admin/roles/:role_id",
                    get(api::admin::get_role)
                        .put(api::admin::update_role)
                        .delete(api::admin::delete_role),
                )
                .route("/api/v1/admin/users", get(api::admin::list_users))
                .route("/api/v1/admin/users/:user_id", get(api::admin::get_user))
                .route("/api/v1/admin/users/assign", axum::routing::post(api::admin::assign_role_to_user))
                .route("/api/v1/admin/users/revoke", axum::routing::post(api::admin::revoke_role_from_user))
                .route(
                    "/api/v1/admin/api-keys",
                    get(api::admin::list_api_keys).post(api::admin::create_api_key),
                )
                .route(
                    "/api/v1/admin/api-keys/:key_id",
                    get(api::admin::get_api_key).delete(api::admin::revoke_api_key),
                )
                .route(
                    "/api/v1/admin/api-keys/:key_id/rotate",
                    axum::routing::post(api::admin::rotate_api_key),
                )
                // AI Agent endpoints for catalog exploration and introspection
                .route("/api/v1/ai/tools", get(api::ai_agent::list_tools))
                .route("/api/v1/ai/catalog", get(api::ai_agent::get_catalog_overview))
                .route("/api/v1/ai/tables", get(api::ai_agent::list_tables))
                .route("/api/v1/ai/search", get(api::ai_agent::search_catalog))
                .route(
                    "/api/v1/ai/schema/:namespace/:table",
                    get(api::ai_agent::get_table_schema),
                )
                .route(
                    "/api/v1/ai/describe/:namespace/:table",
                    get(api::ai_agent::describe_table),
                )
                .route(
                    "/api/v1/ai/sql-examples/:namespace/:table",
                    get(api::ai_agent::generate_sql_examples),
                );
        }

        // Add SQL endpoint if enabled
        if state.config.server.enable_sql_endpoint {
            app = app.route("/api/v1/sql", axum::routing::post(api::query::execute_sql));
        }

        // Build auth service from config
        let auth_service = build_auth_service(&auth_config);
        let auth_state = Arc::new(AuthMiddlewareState { auth_service });

        app.with_state(state)
            .layer(axum_middleware::from_fn_with_state(auth_state, auth_middleware))
            .layer(CorsLayer::permissive())
            .layer(TraceLayer::new_for_http())
    }
}

fn build_auth_service(auth_config: &crate::config::AuthConfig) -> crate::middleware::AuthService {
    use crate::middleware::{RoleTemplate, ApiKeyEntry, JwtProviderConfig};
    
    let mut builder = AuthBuilder::new().enabled(auth_config.enabled);

        // Add API keys
        if !auth_config.api_keys.is_empty() {
            let keys: Vec<ApiKeyEntry> = auth_config.api_keys
                .iter()
                .map(|k| ApiKeyEntry {
                    key: k.key.clone(),
                    name: k.name.clone(),
                })
                .collect();
            builder = builder.with_api_keys(keys);
        }

        // Add JWT if configured
        if let Some(jwt) = &auth_config.jwt {
            let jwt_config = JwtProviderConfig {
                secret: jwt.secret.clone(),
                algorithm: jwt.algorithm.clone(),
                issuer: jwt.issuer.clone(),
                audience: jwt.audience.clone(),
            };
            match builder.with_jwt(jwt_config) {
                Ok(b) => builder = b,
                Err(e) => {
                    tracing::warn!("Failed to configure JWT auth: {}", e);
                    // Re-create builder since it was consumed
                    builder = AuthBuilder::new().enabled(auth_config.enabled);
                    // Re-add API keys if we had them
                    if !auth_config.api_keys.is_empty() {
                        let keys: Vec<ApiKeyEntry> = auth_config.api_keys
                            .iter()
                            .map(|k| ApiKeyEntry {
                                key: k.key.clone(),
                                name: k.name.clone(),
                            })
                            .collect();
                        builder = builder.with_api_keys(keys);
                    }
                }
            }
        }

        // Add user mappings
        for user in &auth_config.users {
            let role = match user.role.to_lowercase().as_str() {
                "admin" => RoleTemplate::Admin,
                "engineer" => RoleTemplate::Engineer,
                "analyst" => RoleTemplate::Analyst,
                _ => RoleTemplate::Viewer,
            };
            builder = match role {
                RoleTemplate::Admin => builder.with_admin(&user.pattern),
                RoleTemplate::Engineer => builder.with_engineer(&user.pattern, user.namespaces.clone()),
                RoleTemplate::Analyst => builder.with_analyst(&user.pattern, user.namespaces.clone()),
                _ => builder.with_viewer(&user.pattern, user.namespaces.clone()),
            };
        }

        // Set default role
        if let Some(ref default_role) = auth_config.default_role {
            let role = match default_role.to_lowercase().as_str() {
                "admin" => RoleTemplate::Admin,
                "engineer" => RoleTemplate::Engineer,
                "analyst" => RoleTemplate::Analyst,
                _ => RoleTemplate::Viewer,
            };
            builder = builder.with_default_role(role);
        }

        builder.deny_unmapped(auth_config.deny_unmapped).build()
}

#[derive(Clone)]
pub struct AppState {
    pub catalog: Arc<dyn Catalog>,
    pub query_engine: Arc<QueryEngine>,
    pub file_io: Arc<FileIO>,
    pub discovery_service: Arc<TableDiscoveryService>,
    pub config: Config,
    /// Tracks branch ownership: key = "namespace.table.branch", value = creator user_id
    pub branch_owners: Arc<RwLock<HashMap<String, String>>>,
    /// API key manager for database-backed API keys
    pub api_key_manager: Option<Arc<ApiKeyManager>>,
    /// RBAC authorizer for role-based access control
    pub rbac: Option<Arc<RbacAuthorizer>>,
}

impl AppState {
    /// Record a branch creation with owner
    pub async fn record_branch_owner(&self, namespace: &str, table: &str, branch: &str, owner: &str) {
        let key = format!("{}.{}.{}", namespace, table, branch);
        let mut owners = self.branch_owners.write().await;
        owners.insert(key, owner.to_string());
    }

    /// Get the owner of a branch
    pub async fn get_branch_owner(&self, namespace: &str, table: &str, branch: &str) -> Option<String> {
        let key = format!("{}.{}.{}", namespace, table, branch);
        let owners = self.branch_owners.read().await;
        owners.get(&key).cloned()
    }

    /// Remove branch ownership record
    pub async fn remove_branch_owner(&self, namespace: &str, table: &str, branch: &str) {
        let key = format!("{}.{}.{}", namespace, table, branch);
        let mut owners = self.branch_owners.write().await;
        owners.remove(&key);
    }
}

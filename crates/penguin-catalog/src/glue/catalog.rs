//! AWS Glue Catalog implementation
//!
//! This module provides the GlueCatalog struct which implements
//! the Catalog traits for AWS Glue Data Catalog.

use std::{collections::HashMap, sync::Arc};

use aws_sdk_glue::{operation::get_databases::GetDatabasesOutput, Client as GlueClient};
use penguin_core::{
    schema::{IcebergType, Schema},
    table::{PartitionSpec, RefType, Snapshot, SnapshotRef, SnapshotSummary, TableMetadata},
    types::{Namespace, Properties, TableIdentifier},
    PenguinError, Result,
};
use penguin_storage::FileIO;
use serde_json::Value;
use tokio::sync::RwLock;
use uuid::Uuid;

use super::{
    config::GlueCatalogConfig,
    convert::{
        create_database_input, create_table_input, database_to_namespace, database_to_properties,
        get_metadata_location, is_iceberg_table, namespace_to_database_name, table_to_identifier,
        METADATA_LOCATION_KEY,
    },
    error::{AlreadyExistsError, GlueError, GlueResult, NotFoundError, ResourceType, SdkError},
};
use crate::{
    operations::{BranchOperations, MergeOperations},
    traits::{
        Conflict, MergeCatalog, MergeResult, MergeStrategy, NamespaceCatalog, RefCatalog,
        SnapshotInfo, TableCatalog,
    },
};

/// AWS Glue Catalog implementation
///
/// Provides access to AWS Glue Data Catalog for managing Iceberg tables.
/// Tables are stored as Glue tables with Iceberg metadata stored in S3.
///
/// # Example
///
/// ```rust,ignore
/// use penguin_catalog::glue::{GlueCatalogFactory, GlueCatalogConfig};
///
/// let config = GlueCatalogConfig::builder()
///     .region("us-east-1")
///     .warehouse("s3://my-bucket/warehouse")
///     .build()?;
///
/// let catalog = GlueCatalogFactory::new().create(config).await?;
///
/// // List namespaces (databases)
/// let namespaces = catalog.list_namespaces(None).await?;
/// ```
pub struct GlueCatalog {
    /// Configuration
    config: GlueCatalogConfig,

    /// AWS Glue client
    client: GlueClient,

    /// File I/O for reading/writing metadata from S3
    file_io: Option<Arc<FileIO>>,

    /// Optional state store for persisting branch/ref state
    ///
    /// When set, branch operations are persisted to this store.
    /// When None, branch state is kept in memory only (ephemeral).
    ///
    /// Supported backends:
    /// - Memory (default, for testing)
    /// - PostgreSQL/SQLite
    /// - DynamoDB
    /// - Object Storage (S3)
    state_store: Option<Arc<dyn crate::state::StateStore>>,

    /// In-memory cache of loaded table metadata (includes branch refs)
    /// Used when state_store is None, or as a cache layer when state_store is
    /// set.
    metadata_cache: Arc<RwLock<HashMap<TableIdentifier, TableMetadata>>>,
}

impl std::fmt::Debug for GlueCatalog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GlueCatalog")
            .field("config", &self.config)
            .field("file_io", &self.file_io.as_ref().map(|_| "FileIO(...)"))
            .field(
                "state_store",
                &self.state_store.as_ref().map(|s| s.store_type()),
            )
            .finish()
    }
}

impl GlueCatalog {
    /// Create a new Glue catalog instance (in-memory branch state)
    pub(crate) fn new(config: GlueCatalogConfig, client: GlueClient) -> Self {
        Self {
            config,
            client,
            file_io: None,
            state_store: None,
            metadata_cache: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Create a new Glue catalog instance with FileIO for S3 metadata access
    pub(crate) fn with_file_io(
        config: GlueCatalogConfig,
        client: GlueClient,
        file_io: Arc<FileIO>,
    ) -> Self {
        Self {
            config,
            client,
            file_io: Some(file_io),
            state_store: None,
            metadata_cache: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Create a Glue catalog with FileIO and a state store for persistent
    /// branch state
    pub(crate) fn with_state_store(
        config: GlueCatalogConfig,
        client: GlueClient,
        file_io: Arc<FileIO>,
        state_store: Arc<dyn crate::state::StateStore>,
    ) -> Self {
        Self {
            config,
            client,
            file_io: Some(file_io),
            state_store: Some(state_store),
            metadata_cache: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Set the FileIO for S3 metadata access
    pub fn set_file_io(&mut self, file_io: Arc<FileIO>) {
        self.file_io = Some(file_io);
    }

    /// Set the state store for persistent branch state
    pub fn set_state_store(&mut self, state_store: Arc<dyn crate::state::StateStore>) {
        self.state_store = Some(state_store);
    }

    /// Get the warehouse location
    pub fn warehouse(&self) -> &str {
        &self.config.warehouse
    }

    /// Get the region
    pub fn region(&self) -> &str {
        &self.config.region
    }

    /// Get the catalog ID
    pub fn catalog_id(&self) -> Option<&str> {
        self.config.catalog_id.as_deref()
    }

    /// Generate a table location in the warehouse
    fn table_location(&self, identifier: &TableIdentifier) -> String {
        format!(
            "{}/{}/{}",
            self.config.warehouse.trim_end_matches('/'),
            namespace_to_database_name(&identifier.namespace),
            identifier.name
        )
    }

    /// Generate metadata file location
    fn metadata_location(&self, identifier: &TableIdentifier, version: i64) -> String {
        format!(
            "{}/metadata/v{}.metadata.json",
            self.table_location(identifier),
            version
        )
    }

    /// Load table metadata from S3
    ///
    /// Uses FileIO to read metadata JSON from S3 and parse it into
    /// TableMetadata.
    async fn load_metadata_from_location(&self, location: &str) -> GlueResult<TableMetadata> {
        let file_io = self.file_io.as_ref().ok_or_else(|| {
            GlueError::MetadataParsing(
                "FileIO not configured - cannot read metadata from S3".to_string(),
            )
        })?;

        // Convert S3 URI to path for FileIO
        let metadata_path = if location.starts_with("s3://") {
            let url = url::Url::parse(location)
                .map_err(|e| GlueError::MetadataParsing(format!("Invalid metadata URL: {}", e)))?;
            url.path().trim_start_matches('/').to_string()
        } else {
            location.to_string()
        };

        // Read metadata from S3
        let metadata_bytes = file_io
            .read(&metadata_path)
            .await
            .map_err(|e| GlueError::MetadataParsing(format!("Failed to read metadata: {}", e)))?;

        // Parse the raw Iceberg metadata
        let raw_metadata: Value = serde_json::from_slice(&metadata_bytes).map_err(|e| {
            GlueError::MetadataParsing(format!("Failed to parse metadata JSON: {}", e))
        })?;

        // Parse into TableMetadata using shared parsing logic
        self.parse_metadata_json(&raw_metadata)
    }

    /// Parse Iceberg metadata JSON into TableMetadata
    fn parse_metadata_json(&self, raw_metadata: &Value) -> GlueResult<TableMetadata> {
        // Extract key fields
        let location = raw_metadata
            .get("location")
            .and_then(|v| v.as_str())
            .ok_or_else(|| {
                GlueError::MetadataParsing("Missing 'location' in metadata".to_string())
            })?
            .to_string();

        let table_uuid_str = raw_metadata
            .get("table-uuid")
            .and_then(|v| v.as_str())
            .ok_or_else(|| {
                GlueError::MetadataParsing("Missing 'table-uuid' in metadata".to_string())
            })?;

        let table_uuid = Uuid::parse_str(table_uuid_str)
            .map_err(|e| GlueError::MetadataParsing(format!("Invalid table-uuid: {}", e)))?;

        let format_version = raw_metadata
            .get("format-version")
            .and_then(|v| v.as_i64())
            .unwrap_or(2) as i32;

        // Helper to extract i64 values
        let get_i64 =
            |key: &str| -> i64 { raw_metadata.get(key).and_then(|v| v.as_i64()).unwrap_or(0) };

        Ok(TableMetadata {
            format_version,
            table_uuid,
            location,
            last_sequence_number: get_i64("last-sequence-number"),
            last_updated_ms: get_i64("last-updated-ms"),
            last_column_id: get_i64("last-column-id") as i32,
            schemas: self.parse_schemas(raw_metadata),
            current_schema_id: get_i64("current-schema-id") as i32,
            partition_specs: self.parse_partition_specs(raw_metadata),
            default_spec_id: get_i64("default-spec-id") as i32,
            last_partition_id: get_i64("last-partition-id") as i32,
            properties: self.parse_properties(raw_metadata),
            current_snapshot_id: raw_metadata
                .get("current-snapshot-id")
                .and_then(|v| v.as_i64()),
            snapshots: self.parse_snapshots(raw_metadata),
            snapshot_log: vec![],
            metadata_log: vec![],
            sort_orders: vec![],
            default_sort_order_id: get_i64("default-sort-order-id") as i32,
            refs: self.parse_refs(raw_metadata),
        })
    }

    /// Parse schemas from raw metadata
    fn parse_schemas(&self, raw_metadata: &Value) -> Vec<Schema> {
        let mut schemas = Vec::new();

        if let Some(schemas_arr) = raw_metadata.get("schemas").and_then(|v| v.as_array()) {
            for schema_val in schemas_arr {
                let schema_id = schema_val
                    .get("schema-id")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0) as i32;

                let fields = self.parse_schema_fields(schema_val);

                schemas.push(Schema { schema_id, fields, schema_type: None });
            }
        }

        schemas
    }

    /// Parse schema fields from a schema JSON object
    fn parse_schema_fields(&self, schema_val: &Value) -> Vec<penguin_core::schema::SchemaField> {
        let mut fields = Vec::new();

        if let Some(fields_arr) = schema_val.get("fields").and_then(|v| v.as_array()) {
            for field in fields_arr {
                if let Some(parsed_field) = self.parse_schema_field(field) {
                    fields.push(parsed_field);
                }
            }
        }

        fields
    }

    /// Parse a single schema field
    fn parse_schema_field(&self, field: &Value) -> Option<penguin_core::schema::SchemaField> {
        use penguin_core::schema::SchemaField;

        let id: i32 = field.get("id")?.as_i64()? as i32;
        let name: String = field.get("name")?.as_str()?.to_string();
        let required: bool = field
            .get("required")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let doc: Option<String> = field
            .get("doc")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        let field_type: IcebergType = self.parse_iceberg_type(field.get("type")?)?;

        Some(SchemaField {
            id,
            name,
            required,
            field_type,
            doc,
        })
    }

    /// Parse Iceberg type from JSON
    fn parse_iceberg_type(&self, type_val: &Value) -> Option<IcebergType> {
        use penguin_core::schema::IcebergType;

        match type_val {
            Value::String(s) => {
                // Primitive types
                let ft: IcebergType = match s.as_str() {
                    "boolean" => IcebergType::Boolean,
                    "int" | "integer" => IcebergType::Int,
                    "long" => IcebergType::Long,
                    "float" => IcebergType::Float,
                    "double" => IcebergType::Double,
                    "date" => IcebergType::Date,
                    "time" => IcebergType::Time,
                    "timestamp" => IcebergType::Timestamp,
                    "timestamptz" => IcebergType::Timestamptz,
                    "string" => IcebergType::String,
                    "uuid" => IcebergType::Uuid,
                    "binary" => IcebergType::Binary,
                    s if s.starts_with("decimal") => {
                        // Parse decimal(precision, scale)
                        let parts: Vec<&str> = s
                            .trim_start_matches("decimal(")
                            .trim_end_matches(")")
                            .split(',')
                            .collect();
                        if parts.len() == 2 {
                            let precision = parts[0].trim().parse::<u8>().unwrap_or(38);
                            let scale = parts[1].trim().parse::<u8>().unwrap_or(0);
                            IcebergType::Decimal { precision, scale }
                        } else {
                            IcebergType::Decimal {
                                precision: 38,
                                scale: 0,
                            }
                        }
                    }
                    s if s.starts_with("fixed[") => {
                        let length = s
                            .trim_start_matches("fixed[")
                            .trim_end_matches("]")
                            .parse::<usize>()
                            .unwrap_or(16);
                        IcebergType::Fixed { length }
                    }
                    _ => IcebergType::String,
                };
                Some(ft)
            }
            Value::Object(_) => {
                // Complex types (list, map, struct) - simplified for now
                Some(IcebergType::String)
            }
            _ => None,
        }
    }

    /// Parse partition specs from raw metadata
    fn parse_partition_specs(&self, raw_metadata: &Value) -> Vec<PartitionSpec> {
        let mut specs = Vec::new();

        if let Some(specs_arr) = raw_metadata
            .get("partition-specs")
            .and_then(|v| v.as_array())
        {
            for spec_val in specs_arr {
                let spec_id = spec_val
                    .get("spec-id")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0) as i32;

                specs.push(PartitionSpec {
                    spec_id,
                    fields: vec![], // TODO: Parse partition fields
                });
            }
        }

        specs
    }

    /// Parse properties from raw metadata
    fn parse_properties(&self, raw_metadata: &Value) -> HashMap<String, String> {
        let mut props = HashMap::new();

        if let Some(props_obj) = raw_metadata.get("properties").and_then(|v| v.as_object()) {
            for (k, v) in props_obj {
                if let Some(s) = v.as_str() {
                    props.insert(k.clone(), s.to_string());
                }
            }
        }

        props
    }

    /// Parse snapshots from raw metadata
    fn parse_snapshots(&self, raw_metadata: &Value) -> Vec<Snapshot> {
        let mut snapshots = Vec::new();

        if let Some(snaps_arr) = raw_metadata.get("snapshots").and_then(|v| v.as_array()) {
            for snap_val in snaps_arr {
                let snapshot_id = snap_val
                    .get("snapshot-id")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0);

                let parent_snapshot_id =
                    snap_val.get("parent-snapshot-id").and_then(|v| v.as_i64());

                let sequence_number = snap_val
                    .get("sequence-number")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0);

                let timestamp_ms = snap_val
                    .get("timestamp-ms")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0);

                let manifest_list = snap_val
                    .get("manifest-list")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();

                let mut summary_props = HashMap::new();
                let operation =
                    if let Some(summary) = snap_val.get("summary").and_then(|v| v.as_object()) {
                        let op = summary
                            .get("operation")
                            .and_then(|v| v.as_str())
                            .unwrap_or("append")
                            .to_string();
                        for (k, v) in summary {
                            if k != "operation" {
                                if let Some(s) = v.as_str() {
                                    summary_props.insert(k.clone(), s.to_string());
                                }
                            }
                        }
                        op
                    } else {
                        "append".to_string()
                    };

                snapshots.push(Snapshot {
                    snapshot_id,
                    parent_snapshot_id,
                    sequence_number,
                    timestamp_ms,
                    manifest_list,
                    summary: SnapshotSummary {
                        operation,
                        additional_properties: summary_props,
                    },
                    schema_id: snap_val
                        .get("schema-id")
                        .and_then(|v| v.as_i64())
                        .map(|v| v as i32),
                });
            }
        }

        snapshots
    }

    /// Parse refs (branches/tags) from raw metadata
    fn parse_refs(&self, raw_metadata: &Value) -> HashMap<String, SnapshotRef> {
        let mut refs = HashMap::new();

        if let Some(refs_obj) = raw_metadata.get("refs").and_then(|v| v.as_object()) {
            for (name, ref_data) in refs_obj {
                let snapshot_id = ref_data
                    .get("snapshot-id")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0);

                let ref_type_str = ref_data
                    .get("type")
                    .and_then(|v| v.as_str())
                    .unwrap_or("branch");

                let ref_type = match ref_type_str {
                    "tag" => RefType::Tag,
                    _ => RefType::Branch,
                };

                refs.insert(
                    name.clone(),
                    SnapshotRef {
                        snapshot_id,
                        ref_type,
                        min_snapshots_to_keep: ref_data
                            .get("min-snapshots-to-keep")
                            .and_then(|v| v.as_i64())
                            .map(|v| v as i32),
                        max_snapshot_age_ms: ref_data
                            .get("max-snapshot-age-ms")
                            .and_then(|v| v.as_i64()),
                        max_ref_age_ms: ref_data.get("max-ref-age-ms").and_then(|v| v.as_i64()),
                    },
                );
            }
        }

        refs
    }

    /// Write table metadata to S3
    ///
    /// # Architecture Note
    ///
    /// For Glue-governed catalogs, Penguin should NOT write directly to S3.
    /// Glue is the source of truth, and writes should go through
    /// Glue/Spark/Athena.
    ///
    /// Penguin's branch/ref state should be stored separately in:
    /// - Memory (for testing)
    /// - PostgreSQL/SQLite (for persistent local deployments)
    /// - DynamoDB (for AWS-native deployments)
    ///
    /// TODO: Implement pluggable state store for branch tracking:
    /// - [ ] MemoryBranchStore (current - ephemeral)
    /// - [ ] PostgresBranchStore
    /// - [ ] DynamoDBBranchStore
    /// - [ ] Allow users to configure which store to use
    ///
    /// For now, this is a no-op and branches are tracked in memory cache only.
    async fn write_metadata_to_location(
        &self,
        location: &str,
        _metadata: &TableMetadata,
    ) -> GlueResult<()> {
        // No-op for Glue catalogs - we don't write to S3
        // Branch state is tracked in memory cache only
        tracing::debug!(
            "GlueCatalog: Skipping S3 write for {} (branch state tracked in memory)",
            location
        );
        Ok(())
    }

    /// Convert AWS SDK errors to GlueError
    fn map_sdk_error<E: std::fmt::Display>(err: E) -> GlueError {
        GlueError::Sdk(SdkError {
            message: err.to_string(),
            code: None,
            request_id: None,
        })
    }
}

// ============================================================================
// NamespaceCatalog Implementation
// ============================================================================

#[async_trait::async_trait]
impl NamespaceCatalog for GlueCatalog {
    async fn list_namespaces(&self, parent: Option<&Namespace>) -> Result<Vec<Namespace>> {
        // AWS Glue databases are flat (no nesting), so parent is not really applicable
        // If parent is specified and non-empty, return empty list
        if let Some(p) = parent {
            if !p.0.is_empty() {
                return Ok(vec![]);
            }
        }

        let mut databases = Vec::new();
        let mut next_token: Option<String> = None;

        loop {
            let mut request = self.client.get_databases();

            if let Some(catalog_id) = &self.config.catalog_id {
                request = request.catalog_id(catalog_id);
            }

            if let Some(token) = next_token {
                request = request.next_token(token);
            }

            let response: GetDatabasesOutput = request
                .send()
                .await
                .map_err(|e| GlueError::from(Self::map_sdk_error(e)))?;

            for db in response.database_list {
                databases.push(database_to_namespace(&db));
            }

            next_token = response.next_token;
            if next_token.is_none() {
                break;
            }
        }

        Ok(databases)
    }

    async fn create_namespace(
        &self,
        namespace: &Namespace,
        properties: Properties,
    ) -> Result<Namespace> {
        let input = create_database_input(namespace, &properties);

        let mut request = self.client.create_database().database_input(input);

        if let Some(catalog_id) = &self.config.catalog_id {
            request = request.catalog_id(catalog_id);
        }

        request.send().await.map_err(|e| {
            let err_str = e.to_string();
            if err_str.contains("AlreadyExistsException") {
                GlueError::AlreadyExists(AlreadyExistsError {
                    resource_type: ResourceType::Database,
                    resource_name: namespace.to_string(),
                })
            } else {
                Self::map_sdk_error(e)
            }
        })?;

        Ok(namespace.clone())
    }

    async fn get_namespace(&self, namespace: &Namespace) -> Result<Properties> {
        let db_name = namespace_to_database_name(namespace);

        let mut request = self.client.get_database().name(&db_name);

        if let Some(catalog_id) = &self.config.catalog_id {
            request = request.catalog_id(catalog_id);
        }

        let response = request.send().await.map_err(|e| {
            let err_str = e.to_string();
            if err_str.contains("EntityNotFoundException") {
                GlueError::NotFound(NotFoundError {
                    resource_type: ResourceType::Database,
                    resource_name: db_name.clone(),
                })
            } else {
                Self::map_sdk_error(e)
            }
        })?;

        let database = response.database.ok_or_else(|| {
            GlueError::NotFound(NotFoundError {
                resource_type: ResourceType::Database,
                resource_name: db_name,
            })
        })?;

        Ok(database_to_properties(&database))
    }

    async fn namespace_exists(&self, namespace: &Namespace) -> Result<bool> {
        match self.get_namespace(namespace).await {
            Ok(_) => Ok(true),
            Err(e) => {
                if matches!(&e, PenguinError::NamespaceNotFound(_)) {
                    Ok(false)
                } else {
                    Err(e)
                }
            }
        }
    }

    async fn update_namespace(
        &self,
        namespace: &Namespace,
        updates: Properties,
    ) -> Result<Properties> {
        // First get existing properties
        let mut properties = self.get_namespace(namespace).await?;
        properties.extend(updates);

        let input = create_database_input(namespace, &properties);
        let db_name = namespace_to_database_name(namespace);

        let mut request = self
            .client
            .update_database()
            .name(&db_name)
            .database_input(input);

        if let Some(catalog_id) = &self.config.catalog_id {
            request = request.catalog_id(catalog_id);
        }

        request.send().await.map_err(Self::map_sdk_error)?;

        Ok(properties)
    }

    async fn drop_namespace(&self, namespace: &Namespace) -> Result<()> {
        let db_name = namespace_to_database_name(namespace);

        // Check if namespace has tables
        let tables = self.list_tables(namespace).await?;
        if !tables.is_empty() {
            return Err(PenguinError::Internal(format!(
                "Cannot drop namespace '{}': contains {} tables",
                namespace.to_string(),
                tables.len()
            )));
        }

        let mut request = self.client.delete_database().name(&db_name);

        if let Some(catalog_id) = &self.config.catalog_id {
            request = request.catalog_id(catalog_id);
        }

        request.send().await.map_err(|e| {
            let err_str = e.to_string();
            if err_str.contains("EntityNotFoundException") {
                GlueError::NotFound(NotFoundError {
                    resource_type: ResourceType::Database,
                    resource_name: db_name,
                })
            } else {
                Self::map_sdk_error(e)
            }
        })?;

        Ok(())
    }
}

// ============================================================================
// TableCatalog Implementation
// ============================================================================

#[async_trait::async_trait]
impl TableCatalog for GlueCatalog {
    async fn list_tables(&self, namespace: &Namespace) -> Result<Vec<TableIdentifier>> {
        let db_name = namespace_to_database_name(namespace);
        let mut tables = Vec::new();
        let mut next_token: Option<String> = None;

        loop {
            let mut request = self.client.get_tables().database_name(&db_name);

            if let Some(catalog_id) = &self.config.catalog_id {
                request = request.catalog_id(catalog_id);
            }

            if let Some(token) = next_token {
                request = request.next_token(token);
            }

            let response = request.send().await.map_err(|e| {
                let err_str = e.to_string();
                if err_str.contains("EntityNotFoundException") {
                    GlueError::NotFound(NotFoundError {
                        resource_type: ResourceType::Database,
                        resource_name: db_name.clone(),
                    })
                } else {
                    Self::map_sdk_error(e)
                }
            })?;

            if let Some(table_list) = response.table_list {
                for table in table_list {
                    // Only include Iceberg tables
                    if is_iceberg_table(&table) {
                        tables.push(table_to_identifier(&table, namespace));
                    }
                }
            }

            next_token = response.next_token;
            if next_token.is_none() {
                break;
            }
        }

        Ok(tables)
    }

    async fn create_table(
        &self,
        identifier: &TableIdentifier,
        schema: Schema,
        partition_spec: Option<PartitionSpec>,
        properties: Properties,
    ) -> Result<TableMetadata> {
        let db_name = namespace_to_database_name(&identifier.namespace);
        let table_location = self.table_location(identifier);

        // Create initial metadata
        let timestamp = chrono::Utc::now().timestamp_millis();
        let snapshot_id = 1i64;

        let initial_snapshot = Snapshot {
            snapshot_id,
            parent_snapshot_id: None,
            sequence_number: 0,
            timestamp_ms: timestamp,
            manifest_list: format!("{}/metadata/snap-{}-1.avro", table_location, snapshot_id),
            summary: SnapshotSummary {
                operation: "append".to_string(),
                additional_properties: HashMap::new(),
            },
            schema_id: Some(0),
        };

        let mut refs = HashMap::new();
        refs.insert(
            "main".to_string(),
            SnapshotRef {
                snapshot_id,
                ref_type: RefType::Branch,
                min_snapshots_to_keep: None,
                max_ref_age_ms: None,
                max_snapshot_age_ms: None,
            },
        );

        let metadata = TableMetadata {
            format_version: 2,
            table_uuid: Uuid::new_v4(),
            location: table_location.clone(),
            last_sequence_number: 0,
            last_updated_ms: timestamp,
            last_column_id: schema.fields.iter().map(|f| f.id).max().unwrap_or(0),
            schemas: vec![schema.clone()],
            current_schema_id: 0,
            partition_specs: partition_spec.map(|spec| vec![spec]).unwrap_or_default(),
            default_spec_id: 0,
            last_partition_id: 0,
            properties: properties.clone(),
            current_snapshot_id: Some(snapshot_id),
            snapshots: vec![initial_snapshot],
            snapshot_log: vec![],
            metadata_log: vec![],
            sort_orders: vec![],
            default_sort_order_id: 0,
            refs,
        };

        // Generate metadata location
        let metadata_location = self.metadata_location(identifier, 0);

        // Write metadata to S3 (placeholder - would use object_store)
        self.write_metadata_to_location(&metadata_location, &metadata)
            .await
            .map_err(|e| PenguinError::Storage(e.to_string()))?;

        // Create table in Glue
        let table_input = create_table_input(
            &identifier.name,
            &metadata_location,
            &schema,
            &properties,
            &table_location,
        );

        let mut request = self
            .client
            .create_table()
            .database_name(&db_name)
            .table_input(table_input);

        if let Some(catalog_id) = &self.config.catalog_id {
            request = request.catalog_id(catalog_id);
        }

        request.send().await.map_err(|e| {
            let err_str = e.to_string();
            if err_str.contains("AlreadyExistsException") {
                GlueError::AlreadyExists(AlreadyExistsError {
                    resource_type: ResourceType::Table,
                    resource_name: identifier.fully_qualified_name(),
                })
            } else {
                Self::map_sdk_error(e)
            }
        })?;

        // Cache the metadata
        {
            let mut cache = self.metadata_cache.write().await;
            cache.insert(identifier.clone(), metadata.clone());
        }

        Ok(metadata)
    }

    async fn load_table(&self, identifier: &TableIdentifier) -> Result<TableMetadata> {
        // Check cache first
        {
            let cache = self.metadata_cache.read().await;
            if let Some(metadata) = cache.get(identifier) {
                return Ok(metadata.clone());
            }
        }

        let db_name = namespace_to_database_name(&identifier.namespace);

        let mut request = self
            .client
            .get_table()
            .database_name(&db_name)
            .name(&identifier.name);

        if let Some(catalog_id) = &self.config.catalog_id {
            request = request.catalog_id(catalog_id);
        }

        let response = request.send().await.map_err(|e| {
            let err_str = e.to_string();
            if err_str.contains("EntityNotFoundException") {
                GlueError::NotFound(NotFoundError {
                    resource_type: ResourceType::Table,
                    resource_name: identifier.fully_qualified_name(),
                })
            } else {
                Self::map_sdk_error(e)
            }
        })?;

        let table = response.table.ok_or_else(|| {
            GlueError::NotFound(NotFoundError {
                resource_type: ResourceType::Table,
                resource_name: identifier.fully_qualified_name(),
            })
        })?;

        // Verify it's an Iceberg table
        if !is_iceberg_table(&table) {
            return Err(PenguinError::Internal(format!(
                "Table '{}' is not an Iceberg table",
                identifier.fully_qualified_name()
            )));
        }

        // Get metadata location
        let metadata_location = get_metadata_location(&table).ok_or_else(|| {
            GlueError::MetadataParsing(format!(
                "Table '{}' missing {} parameter",
                identifier.fully_qualified_name(),
                METADATA_LOCATION_KEY
            ))
        })?;

        // Load base metadata from S3 (source of truth for schema, partitions,
        // snapshots)
        let mut metadata = self
            .load_metadata_from_location(metadata_location)
            .await
            .map_err(|e| PenguinError::Storage(e.to_string()))?;

        // If a StateStore is configured, merge in refs/branches from there
        // This allows Penguin to track branches without modifying S3 metadata
        if let Some(ref state_store) = self.state_store {
            if let Ok(Some(table_state)) = state_store.get_table(identifier).await {
                // Merge refs from the state store into the base metadata
                for (ref_name, ref_entry) in table_state.metadata.refs {
                    if !metadata.refs.contains_key(&ref_name) {
                        tracing::debug!(
                            "GlueCatalog: Restoring ref '{}' from state store for {}",
                            ref_name,
                            identifier.fully_qualified_name()
                        );
                        metadata.refs.insert(ref_name, ref_entry);
                    }
                }
            }
        }

        // Cache it
        {
            let mut cache = self.metadata_cache.write().await;
            cache.insert(identifier.clone(), metadata.clone());
        }

        Ok(metadata)
    }

    async fn table_exists(&self, identifier: &TableIdentifier) -> Result<bool> {
        match self.load_table(identifier).await {
            Ok(_) => Ok(true),
            Err(e) => {
                if matches!(&e, PenguinError::TableNotFound(_)) {
                    Ok(false)
                } else {
                    Err(e)
                }
            }
        }
    }

    async fn drop_table(&self, identifier: &TableIdentifier) -> Result<()> {
        let db_name = namespace_to_database_name(&identifier.namespace);

        let mut request = self
            .client
            .delete_table()
            .database_name(&db_name)
            .name(&identifier.name);

        if let Some(catalog_id) = &self.config.catalog_id {
            request = request.catalog_id(catalog_id);
        }

        request.send().await.map_err(|e| {
            let err_str = e.to_string();
            if err_str.contains("EntityNotFoundException") {
                GlueError::NotFound(NotFoundError {
                    resource_type: ResourceType::Table,
                    resource_name: identifier.fully_qualified_name(),
                })
            } else {
                Self::map_sdk_error(e)
            }
        })?;

        // Remove from cache
        {
            let mut cache = self.metadata_cache.write().await;
            cache.remove(identifier);
        }

        Ok(())
    }

    async fn register_table(
        &self,
        identifier: &TableIdentifier,
        metadata: TableMetadata,
    ) -> Result<TableMetadata> {
        let db_name = namespace_to_database_name(&identifier.namespace);
        let table_location = &metadata.location;

        // Ensure namespace exists
        if !self.namespace_exists(&identifier.namespace).await? {
            self.create_namespace(&identifier.namespace, HashMap::new())
                .await?;
        }

        // Get the current schema
        let schema = metadata
            .schemas
            .iter()
            .find(|s| s.schema_id == metadata.current_schema_id)
            .cloned()
            .unwrap_or_else(|| Schema {
                schema_id: 0,
                fields: vec![],
                schema_type: None,
            });

        // Generate metadata location
        let metadata_location = format!(
            "{}/metadata/v{}.metadata.json",
            table_location, metadata.last_sequence_number
        );

        // Write metadata to S3
        self.write_metadata_to_location(&metadata_location, &metadata)
            .await
            .map_err(|e| PenguinError::Storage(e.to_string()))?;

        // Create table in Glue
        let table_input = create_table_input(
            &identifier.name,
            &metadata_location,
            &schema,
            &metadata.properties,
            table_location,
        );

        let mut request = self
            .client
            .create_table()
            .database_name(&db_name)
            .table_input(table_input);

        if let Some(catalog_id) = &self.config.catalog_id {
            request = request.catalog_id(catalog_id);
        }

        request.send().await.map_err(|e| {
            let err_str = e.to_string();
            if err_str.contains("AlreadyExistsException") {
                GlueError::AlreadyExists(AlreadyExistsError {
                    resource_type: ResourceType::Table,
                    resource_name: identifier.fully_qualified_name(),
                })
            } else {
                Self::map_sdk_error(e)
            }
        })?;

        // Cache the metadata
        {
            let mut cache = self.metadata_cache.write().await;
            cache.insert(identifier.clone(), metadata.clone());
        }

        Ok(metadata)
    }

    async fn rename_table(
        &self,
        from: &TableIdentifier,
        to: &TableIdentifier,
    ) -> Result<TableMetadata> {
        // Glue doesn't support renaming tables directly
        // We need to: load metadata, create new table, delete old table

        // Load the existing table
        let metadata = self.load_table(from).await?;

        // Register with new name
        let new_metadata = self.register_table(to, metadata).await?;

        // Delete the old table
        self.drop_table(from).await?;

        Ok(new_metadata)
    }

    async fn update_table(
        &self,
        identifier: &TableIdentifier,
        metadata: TableMetadata,
    ) -> Result<TableMetadata> {
        // For Glue-governed catalogs, we DON'T write to S3 or Glue.
        // Instead, we:
        // 1. Always update the in-memory cache
        // 2. If a StateStore is configured, persist the full TableState there (this
        //    includes refs/branches which are Penguin's value-add)

        tracing::debug!(
            "GlueCatalog: Updating state for {} (refs: {:?})",
            identifier.fully_qualified_name(),
            metadata.refs.keys().collect::<Vec<_>>()
        );

        // Update cache with new metadata (including branch refs)
        {
            let mut cache = self.metadata_cache.write().await;
            cache.insert(identifier.clone(), metadata.clone());
        }

        // If a state store is configured, persist the full TableState there
        if let Some(ref state_store) = self.state_store {
            use crate::state::TableState;

            let table_state = TableState::new(metadata.clone());

            state_store
                .put_table(identifier, table_state)
                .await
                .map_err(|e| {
                    GlueError::MetadataParsing(format!(
                        "Failed to persist table state to state store: {}",
                        e
                    ))
                })?;

            tracing::info!(
                "GlueCatalog: Persisted table state for {} to state store (type: {})",
                identifier.fully_qualified_name(),
                state_store.store_type()
            );
        }

        Ok(metadata)
    }
}

// ============================================================================
// RefCatalog Implementation
// ============================================================================

use crate::traits::RefSource;

#[async_trait::async_trait]
impl RefCatalog for GlueCatalog {
    async fn create_branch(
        &self,
        identifier: &TableIdentifier,
        branch_name: &str,
        source: RefSource,
        min_snapshots_to_keep: Option<i32>,
        max_snapshot_age_ms: Option<i64>,
    ) -> Result<()> {
        let mut metadata = self.load_table(identifier).await?;

        // Resolve the source to a ref name for BranchOperations
        let source_ref_name: Option<String> = match &source {
            RefSource::SnapshotId(snapshot_id) => {
                // Find the ref that contains this snapshot_id
                metadata
                    .refs
                    .iter()
                    .find(|(_, r)| r.snapshot_id == *snapshot_id)
                    .map(|(name, _)| name.clone())
            }
            RefSource::Ref(ref_name) => Some(ref_name.clone()),
        };

        BranchOperations::create_branch(&mut metadata, branch_name, source_ref_name.as_deref())?;

        // If retention params provided, update the ref
        if min_snapshots_to_keep.is_some() || max_snapshot_age_ms.is_some() {
            if let Some(ref_entry) = metadata.refs.get_mut(branch_name) {
                ref_entry.min_snapshots_to_keep = min_snapshots_to_keep;
                ref_entry.max_snapshot_age_ms = max_snapshot_age_ms;
            }
        }

        self.update_table(identifier, metadata).await?;
        Ok(())
    }

    async fn create_tag(
        &self,
        identifier: &TableIdentifier,
        tag_name: &str,
        source: RefSource,
    ) -> Result<()> {
        let mut metadata = self.load_table(identifier).await?;

        // Resolve the source to a ref name
        let source_ref = match &source {
            RefSource::SnapshotId(snapshot_id) => {
                // Find the ref that contains this snapshot_id
                metadata
                    .refs
                    .iter()
                    .find(|(_, r)| r.snapshot_id == *snapshot_id)
                    .map(|(name, _)| name.clone())
                    .ok_or_else(|| {
                        PenguinError::Internal(format!(
                            "No ref found for snapshot_id {}",
                            snapshot_id
                        ))
                    })?
            }
            RefSource::Ref(ref_name) => ref_name.clone(),
        };

        BranchOperations::create_tag(&mut metadata, tag_name, &source_ref)?;

        self.update_table(identifier, metadata).await?;
        Ok(())
    }

    async fn list_refs(&self, identifier: &TableIdentifier) -> Result<Vec<(String, SnapshotRef)>> {
        let metadata = self.load_table(identifier).await?;
        Ok(metadata.refs.into_iter().collect())
    }

    async fn get_ref(&self, identifier: &TableIdentifier, ref_name: &str) -> Result<SnapshotRef> {
        let metadata = self.load_table(identifier).await?;

        metadata
            .refs
            .get(ref_name)
            .cloned()
            .ok_or_else(|| PenguinError::Internal(format!("Ref '{}' not found", ref_name)))
    }

    async fn delete_ref(&self, identifier: &TableIdentifier, ref_name: &str) -> Result<()> {
        if ref_name == "main" {
            return Err(PenguinError::Internal(
                "Cannot delete the 'main' branch".to_string(),
            ));
        }

        let mut metadata = self.load_table(identifier).await?;

        if metadata.refs.remove(ref_name).is_none() {
            return Err(PenguinError::Internal(format!(
                "Ref '{}' not found",
                ref_name
            )));
        }

        self.update_table(identifier, metadata).await?;
        Ok(())
    }

    async fn fast_forward_branch(
        &self,
        identifier: &TableIdentifier,
        branch_name: &str,
        to_snapshot_id: i64,
    ) -> Result<()> {
        let mut metadata = self.load_table(identifier).await?;

        // Verify the snapshot exists
        if !metadata
            .snapshots
            .iter()
            .any(|s| s.snapshot_id == to_snapshot_id)
        {
            return Err(PenguinError::Internal(format!(
                "Snapshot {} not found",
                to_snapshot_id
            )));
        }

        // Get the branch ref
        let branch_ref = metadata
            .refs
            .get_mut(branch_name)
            .ok_or_else(|| PenguinError::Internal(format!("Branch '{}' not found", branch_name)))?;

        if branch_ref.ref_type != RefType::Branch {
            return Err(PenguinError::Internal(format!(
                "'{}' is not a branch",
                branch_name
            )));
        }

        // Fast-forward: just update the snapshot ID
        branch_ref.snapshot_id = to_snapshot_id;

        self.update_table(identifier, metadata).await?;
        Ok(())
    }

    async fn load_table_at_ref(
        &self,
        identifier: &TableIdentifier,
        ref_name: &str,
    ) -> Result<TableMetadata> {
        let mut metadata = self.load_table(identifier).await?;

        let snapshot_ref = metadata
            .refs
            .get(ref_name)
            .ok_or_else(|| PenguinError::Internal(format!("Ref '{}' not found", ref_name)))?;

        metadata.current_snapshot_id = Some(snapshot_ref.snapshot_id);
        Ok(metadata)
    }
}

// ============================================================================
// MergeCatalog Implementation
// ============================================================================

#[async_trait::async_trait]
impl MergeCatalog for GlueCatalog {
    async fn cherry_pick(
        &self,
        identifier: &TableIdentifier,
        from_snapshot_id: i64,
        to_branch: &str,
    ) -> Result<i64> {
        let mut metadata = self.load_table(identifier).await?;

        let snapshot_info =
            MergeOperations::cherry_pick(&mut metadata, from_snapshot_id, to_branch)?;

        self.update_table(identifier, metadata).await?;
        Ok(snapshot_info.snapshot_id)
    }

    async fn merge_branch(
        &self,
        identifier: &TableIdentifier,
        source_branch: &str,
        target_branch: &str,
        strategy: MergeStrategy,
    ) -> Result<MergeResult> {
        let mut metadata = self.load_table(identifier).await?;

        let result =
            MergeOperations::merge(&mut metadata, source_branch, target_branch, strategy, None)?;

        if matches!(&result, MergeResult::Success { .. }) {
            self.update_table(identifier, metadata).await?;
        }

        Ok(result)
    }

    async fn detect_conflicts(
        &self,
        identifier: &TableIdentifier,
        branch_a: &str,
        branch_b: &str,
    ) -> Result<Vec<Conflict>> {
        let metadata = self.load_table(identifier).await?;
        Ok(MergeOperations::detect_conflicts(
            &metadata, branch_a, branch_b,
        )?)
    }

    async fn get_branch_lineage(
        &self,
        identifier: &TableIdentifier,
        branch_name: &str,
    ) -> Result<Vec<SnapshotInfo>> {
        let metadata = self.load_table(identifier).await?;

        // Get the lineage using BranchOperations
        let snapshot_ids = BranchOperations::get_lineage(&metadata, branch_name)?;

        // Convert to SnapshotInfo
        let mut lineage = Vec::new();
        for snapshot_id in snapshot_ids {
            if let Some(snapshot) = metadata
                .snapshots
                .iter()
                .find(|s| s.snapshot_id == snapshot_id)
            {
                lineage.push(SnapshotInfo {
                    snapshot_id: snapshot.snapshot_id,
                    parent_snapshot_id: snapshot.parent_snapshot_id,
                    timestamp_ms: snapshot.timestamp_ms,
                    operation: snapshot.summary.operation.clone(),
                    summary: snapshot.summary.additional_properties.clone(),
                });
            }
        }

        Ok(lineage)
    }

    async fn cleanup_branches(&self, identifier: &TableIdentifier) -> Result<Vec<String>> {
        let mut metadata = self.load_table(identifier).await?;

        let deleted = BranchOperations::cleanup_orphan_refs(&mut metadata);

        if !deleted.is_empty() {
            self.update_table(identifier, metadata).await?;
        }

        Ok(deleted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_table_location_generation() {
        let warehouse = "s3://my-bucket/warehouse";
        let ns = Namespace::new(vec!["mydb".to_string()]);
        let identifier = TableIdentifier::new(ns, "mytable".to_string());

        let expected = format!("{}/{}/{}", warehouse, "mydb", "mytable");
        let location = format!(
            "{}/{}/{}",
            warehouse,
            namespace_to_database_name(&identifier.namespace),
            identifier.name
        );

        assert_eq!(location, expected);
    }

    #[test]
    fn test_namespace_to_database_name() {
        // Single-level namespace
        let ns1 = Namespace::new(vec!["mydb".to_string()]);
        assert_eq!(namespace_to_database_name(&ns1), "mydb");

        // Multi-level namespace (joined with underscores)
        let ns2 = Namespace::new(vec!["catalog".to_string(), "schema".to_string()]);
        assert_eq!(namespace_to_database_name(&ns2), "catalog_schema");
    }

    #[test]
    fn test_nested_namespace_handling() {
        let ns = Namespace::new(vec![
            "level1".to_string(),
            "level2".to_string(),
            "level3".to_string(),
        ]);
        let db_name = namespace_to_database_name(&ns);
        assert_eq!(db_name, "level1_level2_level3");
    }
}

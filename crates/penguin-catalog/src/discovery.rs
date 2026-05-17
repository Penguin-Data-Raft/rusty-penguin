//! Table discovery service for auto-registering Iceberg tables from storage

use std::{
    collections::HashMap,
    sync::{Arc, RwLock},
};

use penguin_core::{
    table::TableMetadata,
    types::{Namespace, TableIdentifier},
    PenguinError, Result,
};
use penguin_storage::FileIO;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Catalog;

/// State tracking for discovered tables
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CatalogState {
    /// Map of table identifier to metadata location
    pub tables: HashMap<String, TableEntry>,
    /// Last sync timestamp
    pub last_sync_ms: i64,
}

/// Entry for a discovered table
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableEntry {
    pub namespace: Vec<String>,
    pub name: String,
    pub metadata_location: String,
    pub last_updated_ms: i64,
    pub table_uuid: String,
    /// Current snapshot ID for detecting writes
    pub current_snapshot_id: Option<i64>,
    /// Number of snapshots (for tracking writes)
    pub snapshot_count: usize,
}

impl CatalogState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Get a unique key for a table
    pub fn table_key(namespace: &[String], name: &str) -> String {
        format!("{}.{}", namespace.join("."), name)
    }

    /// Check if a table is already registered with the same metadata
    pub fn is_registered(&self, namespace: &[String], name: &str, metadata_location: &str) -> bool {
        let key = Self::table_key(namespace, name);
        self.tables
            .get(&key)
            .map_or(false, |entry| entry.metadata_location == metadata_location)
    }

    /// Check if a table needs update (metadata location changed)
    pub fn needs_update(&self, namespace: &[String], name: &str, metadata_location: &str) -> bool {
        let key = Self::table_key(namespace, name);
        self.tables
            .get(&key)
            .map_or(false, |entry| entry.metadata_location != metadata_location)
    }

    /// Add or update a table entry
    pub fn upsert(&mut self, entry: TableEntry) {
        let key = Self::table_key(&entry.namespace, &entry.name);
        self.tables.insert(key, entry);
    }
}

/// Service for discovering and auto-registering Iceberg tables
pub struct TableDiscoveryService {
    file_io: Arc<FileIO>,
    catalog: Arc<dyn Catalog>,
    state: Arc<RwLock<CatalogState>>,
    warehouse_path: String,
    /// Optional list of namespaces to filter discovery. If empty, all
    /// namespaces are discovered.
    namespace_filter: Vec<String>,
}

impl TableDiscoveryService {
    pub fn new(file_io: Arc<FileIO>, catalog: Arc<dyn Catalog>, warehouse_path: String) -> Self {
        Self::with_namespace_filter(file_io, catalog, warehouse_path, Vec::new())
    }

    /// Create a new discovery service with namespace filtering.
    /// Only tables in the specified namespaces will be discovered.
    /// If namespace_filter is empty, all namespaces are discovered.
    pub fn with_namespace_filter(
        file_io: Arc<FileIO>,
        catalog: Arc<dyn Catalog>,
        warehouse_path: String,
        namespace_filter: Vec<String>,
    ) -> Self {
        Self {
            file_io,
            catalog,
            state: Arc::new(RwLock::new(CatalogState::new())),
            warehouse_path,
            namespace_filter,
        }
    }

    /// Get current state
    pub fn state(&self) -> CatalogState {
        self.state.read().unwrap().clone()
    }

    /// Discover all Iceberg tables in the warehouse path
    /// Returns list of (namespace, table_name, metadata_location)
    /// If namespace_filter is set, only tables in those namespaces are
    /// returned.
    pub async fn discover_tables(&self) -> Result<Vec<(Vec<String>, String, String)>> {
        let mut discovered = Vec::new();

        // Strip the s3:// prefix to get the path within the bucket
        let prefix = if self.warehouse_path.starts_with("s3://") {
            let url = url::Url::parse(&self.warehouse_path)
                .map_err(|e| PenguinError::Storage(format!("Invalid warehouse URL: {}", e)))?;
            url.path().trim_start_matches('/').to_string()
        } else {
            self.warehouse_path.clone()
        };

        // Log namespace filter if set
        if !self.namespace_filter.is_empty() {
            tracing::info!("Namespace filter active: {:?}", self.namespace_filter);
        }

        // List all files in warehouse
        let files = self.file_io.list(&prefix).await?;

        // Find metadata.json files which indicate Iceberg tables
        // Pattern: warehouse/namespace/table/metadata/NNNNN-*.metadata.json
        for file in files {
            if file.ends_with(".metadata.json") && file.contains("/metadata/") {
                // Parse the path to extract namespace and table name
                if let Some((namespace, table_name, metadata_location)) =
                    self.parse_table_path(&file)
                {
                    // Apply namespace filter if set
                    if !self.namespace_filter.is_empty() {
                        // Check if any namespace component matches the filter
                        let matches_filter = namespace
                            .iter()
                            .any(|ns| self.namespace_filter.contains(ns));
                        if !matches_filter {
                            tracing::debug!(
                                "Skipping table {}.{} - namespace not in filter",
                                namespace.join("."),
                                table_name
                            );
                            continue;
                        }
                    }
                    discovered.push((namespace, table_name, metadata_location));
                }
            }
        }

        // Deduplicate by namespace+table, keeping only the latest metadata file
        let mut latest_by_table: HashMap<String, (Vec<String>, String, String)> = HashMap::new();
        for (namespace, table_name, metadata_location) in discovered {
            let key = CatalogState::table_key(&namespace, &table_name);
            // Keep the one with the highest sequence number (last in lexicographical order
            // for NNNNN prefix)
            latest_by_table
                .entry(key)
                .and_modify(|existing| {
                    if metadata_location > existing.2 {
                        *existing = (
                            namespace.clone(),
                            table_name.clone(),
                            metadata_location.clone(),
                        );
                    }
                })
                .or_insert((namespace, table_name, metadata_location));
        }

        Ok(latest_by_table.into_values().collect())
    }

    /// Parse a metadata file path to extract namespace and table name
    /// Expected pattern:
    /// prefix/namespace/table/metadata/NNNNN-uuid.metadata.json
    fn parse_table_path(&self, path: &str) -> Option<(Vec<String>, String, String)> {
        let parts: Vec<&str> = path.split('/').collect();

        // Find the "metadata" folder and work backwards
        let metadata_idx = parts.iter().position(|&p| p == "metadata")?;

        if metadata_idx < 2 {
            return None;
        }

        let table_name = parts[metadata_idx - 1].to_string();
        let namespace = parts[metadata_idx - 2].to_string();

        // Reconstruct full S3 path for metadata location
        let metadata_location = if self.warehouse_path.starts_with("s3://") {
            let url = url::Url::parse(&self.warehouse_path).ok()?;
            format!("s3://{}/{}", url.host_str()?, path)
        } else {
            path.to_string()
        };

        Some((vec![namespace], table_name, metadata_location))
    }

    /// Sync: discover tables and register any new or updated ones
    pub async fn sync(&self) -> Result<SyncResult> {
        let mut result = SyncResult::default();

        let discovered = self.discover_tables().await?;
        tracing::info!(
            "Discovered {} potential tables in warehouse",
            discovered.len()
        );

        for (namespace, table_name, metadata_location) in discovered {
            // Check state in a separate scope to release lock before await
            let (is_registered, needs_update) = {
                let state = self.state.read().unwrap();
                let registered = state.is_registered(&namespace, &table_name, &metadata_location);
                let update = state.needs_update(&namespace, &table_name, &metadata_location);
                (registered, update)
            };

            // Skip if already registered with same metadata
            if is_registered {
                result.unchanged += 1;
                continue;
            }

            // Read and parse the metadata
            let metadata_path = if metadata_location.starts_with("s3://") {
                let url = url::Url::parse(&metadata_location)
                    .map_err(|e| PenguinError::Storage(format!("Invalid metadata URL: {}", e)))?;
                url.path().trim_start_matches('/').to_string()
            } else {
                metadata_location.clone()
            };

            match self
                .register_from_metadata(&namespace, &table_name, &metadata_path, &metadata_location)
                .await
            {
                Ok(metadata) => {
                    // Update state in a separate scope
                    {
                        let mut state = self.state.write().unwrap();
                        state.upsert(TableEntry {
                            namespace: namespace.clone(),
                            name: table_name.clone(),
                            metadata_location: metadata_location.clone(),
                            last_updated_ms: metadata.last_updated_ms,
                            table_uuid: metadata.table_uuid.to_string(),
                            current_snapshot_id: metadata.current_snapshot_id,
                            snapshot_count: metadata.snapshots.len(),
                        });
                        state.last_sync_ms = chrono::Utc::now().timestamp_millis();
                    }

                    if needs_update {
                        result.updated += 1;
                        tracing::info!(
                            "Updated table {}.{} (new snapshot)",
                            namespace.join("."),
                            table_name
                        );
                    } else {
                        result.registered += 1;
                        tracing::info!(
                            "Registered new table {}.{}",
                            namespace.join("."),
                            table_name
                        );
                    }
                }
                Err(e) => {
                    result.errors.push(format!(
                        "Failed to register {}.{}: {}",
                        namespace.join("."),
                        table_name,
                        e
                    ));
                    tracing::warn!(
                        "Failed to register table {}.{}: {}",
                        namespace.join("."),
                        table_name,
                        e
                    );
                }
            }
        }

        Ok(result)
    }

    /// Register a table from its metadata file
    async fn register_from_metadata(
        &self,
        namespace: &[String],
        table_name: &str,
        metadata_path: &str,
        _metadata_location: &str,
    ) -> Result<TableMetadata> {
        // Read metadata from storage
        let metadata_bytes = self.file_io.read(metadata_path).await?;

        // Parse the raw Iceberg metadata
        let raw_metadata: Value = serde_json::from_slice(&metadata_bytes).map_err(|e| {
            PenguinError::InvalidMetadata(format!("Failed to parse metadata: {}", e))
        })?;

        // Extract key fields with explicit type annotations
        let location = raw_metadata
            .get("location")
            .and_then(|v: &Value| v.as_str())
            .ok_or_else(|| {
                PenguinError::InvalidMetadata("Missing 'location' in metadata".to_string())
            })?
            .to_string();

        let table_uuid = raw_metadata
            .get("table-uuid")
            .and_then(|v: &Value| v.as_str())
            .ok_or_else(|| {
                PenguinError::InvalidMetadata("Missing 'table-uuid' in metadata".to_string())
            })?;

        let format_version = raw_metadata
            .get("format-version")
            .and_then(|v: &Value| v.as_i64())
            .unwrap_or(2) as i32;

        // Helper to extract i64 values
        fn get_i64(val: &Value, key: &str) -> i64 {
            val.get(key).and_then(|v| v.as_i64()).unwrap_or(0)
        }

        // Create minimal TableMetadata
        let metadata = TableMetadata {
            format_version,
            table_uuid: uuid::Uuid::parse_str(table_uuid)
                .map_err(|e| PenguinError::InvalidMetadata(format!("Invalid table-uuid: {}", e)))?,
            location,
            last_sequence_number: get_i64(&raw_metadata, "last-sequence-number"),
            last_updated_ms: get_i64(&raw_metadata, "last-updated-ms"),
            last_column_id: get_i64(&raw_metadata, "last-column-id") as i32,
            schemas: parse_schemas(&raw_metadata),
            current_schema_id: get_i64(&raw_metadata, "current-schema-id") as i32,
            partition_specs: vec![],
            default_spec_id: get_i64(&raw_metadata, "default-spec-id") as i32,
            last_partition_id: get_i64(&raw_metadata, "last-partition-id") as i32,
            properties: std::collections::HashMap::new(),
            current_snapshot_id: raw_metadata
                .get("current-snapshot-id")
                .and_then(|v: &Value| v.as_i64()),
            snapshots: parse_snapshots(&raw_metadata),
            snapshot_log: vec![],
            metadata_log: vec![],
            sort_orders: vec![],
            default_sort_order_id: get_i64(&raw_metadata, "default-sort-order-id") as i32,
            refs: parse_refs(&raw_metadata),
        };

        // Ensure namespace exists
        let ns = Namespace(namespace.to_vec());
        if !self.catalog.namespace_exists(&ns).await? {
            self.catalog.create_namespace(&ns, HashMap::new()).await?;
            tracing::info!("Created namespace: {}", namespace.join("."));
        }

        // Register the table
        let table_id = TableIdentifier::new(ns, table_name.to_string());
        self.catalog
            .register_table(&table_id, metadata.clone())
            .await?;

        Ok(metadata)
    }

    /// Save state to storage for persistence
    pub async fn save_state(&self, path: &str) -> Result<()> {
        let state = self.state.read().unwrap().clone();
        let json = serde_json::to_string_pretty(&state)
            .map_err(|e| PenguinError::Storage(format!("Failed to serialize state: {}", e)))?;
        self.file_io.write(path, bytes::Bytes::from(json)).await
    }

    /// Load state from storage
    pub async fn load_state(&self, path: &str) -> Result<()> {
        if self.file_io.exists(path).await? {
            let data = self.file_io.read(path).await?;
            let state: CatalogState = serde_json::from_slice(&data)
                .map_err(|e| PenguinError::Storage(format!("Failed to parse state: {}", e)))?;
            *self.state.write().unwrap() = state;
        }
        Ok(())
    }
}

/// Result of a sync operation
#[derive(Debug, Clone, Default)]
pub struct SyncResult {
    pub registered: usize,
    pub updated: usize,
    pub unchanged: usize,
    pub errors: Vec<String>,
}

impl std::fmt::Display for SyncResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Sync complete: {} registered, {} updated, {} unchanged, {} errors",
            self.registered,
            self.updated,
            self.unchanged,
            self.errors.len()
        )
    }
}

/// Parse refs (branches/tags) from raw Iceberg metadata
fn parse_refs(raw_metadata: &Value) -> HashMap<String, penguin_core::table::SnapshotRef> {
    use penguin_core::table::{RefType, SnapshotRef};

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

/// Parse schemas from raw Iceberg metadata
fn parse_schemas(raw_metadata: &Value) -> Vec<penguin_core::schema::Schema> {
    use penguin_core::schema::Schema;

    let mut schemas = Vec::new();

    if let Some(schemas_arr) = raw_metadata.get("schemas").and_then(|v| v.as_array()) {
        for schema_val in schemas_arr {
            let schema_id = schema_val
                .get("schema-id")
                .and_then(|v| v.as_i64())
                .unwrap_or(0) as i32;

            let fields = parse_schema_fields(schema_val);

            schemas.push(Schema { schema_id, fields, schema_type: None });
        }
    }

    schemas
}

/// Parse fields from a schema JSON object
fn parse_schema_fields(schema_val: &Value) -> Vec<penguin_core::schema::SchemaField> {
    let mut fields = Vec::new();

    if let Some(fields_arr) = schema_val.get("fields").and_then(|v| v.as_array()) {
        for field in fields_arr {
            if let Some(parsed_field) = parse_schema_field(field) {
                fields.push(parsed_field);
            }
        }
    }

    fields
}

/// Parse a single schema field
fn parse_schema_field(field: &Value) -> Option<penguin_core::schema::SchemaField> {
    use penguin_core::schema::SchemaField;

    let id = field.get("id")?.as_i64()? as i32;
    let name = field.get("name")?.as_str()?.to_string();
    let required = field
        .get("required")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let doc = field
        .get("doc")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let field_type = parse_iceberg_type(field.get("type")?)?;

    Some(SchemaField {
        id,
        name,
        required,
        field_type,
        doc,
    })
}

/// Parse an Iceberg type from JSON
fn parse_iceberg_type(type_val: &Value) -> Option<penguin_core::schema::IcebergType> {
    use penguin_core::schema::IcebergType;

    // Handle primitive types (string)
    if let Some(type_str) = type_val.as_str() {
        return match type_str {
            "boolean" => Some(IcebergType::Boolean),
            "int" | "integer" => Some(IcebergType::Int),
            "long" => Some(IcebergType::Long),
            "float" => Some(IcebergType::Float),
            "double" => Some(IcebergType::Double),
            "date" => Some(IcebergType::Date),
            "time" => Some(IcebergType::Time),
            "timestamp" => Some(IcebergType::Timestamp),
            "timestamptz" => Some(IcebergType::Timestamptz),
            "string" => Some(IcebergType::String),
            "uuid" => Some(IcebergType::Uuid),
            "binary" => Some(IcebergType::Binary),
            s if s.starts_with("decimal") => {
                // Parse decimal(precision, scale)
                let parts: Vec<&str> = s
                    .trim_start_matches("decimal(")
                    .trim_end_matches(")")
                    .split(',')
                    .collect();
                if parts.len() == 2 {
                    let precision = parts[0].trim().parse::<u8>().ok()?;
                    let scale = parts[1].trim().parse::<u8>().ok()?;
                    Some(IcebergType::Decimal { precision, scale })
                } else {
                    Some(IcebergType::Decimal {
                        precision: 38,
                        scale: 0,
                    })
                }
            }
            s if s.starts_with("fixed") => {
                // Parse fixed[length]
                let length = s
                    .trim_start_matches("fixed[")
                    .trim_end_matches("]")
                    .parse::<usize>()
                    .ok()?;
                Some(IcebergType::Fixed { length })
            }
            _ => {
                tracing::warn!("Unknown Iceberg type: {}", type_str);
                Some(IcebergType::String) // Fallback to string
            }
        };
    }

    // Handle complex types (object)
    if let Some(type_obj) = type_val.as_object() {
        let type_name = type_obj.get("type")?.as_str()?;

        return match type_name {
            // Handle primitive types wrapped in objects like {"type": "long"}
            "boolean" => Some(IcebergType::Boolean),
            "int" | "integer" => Some(IcebergType::Int),
            "long" => Some(IcebergType::Long),
            "float" => Some(IcebergType::Float),
            "double" => Some(IcebergType::Double),
            "date" => Some(IcebergType::Date),
            "time" => Some(IcebergType::Time),
            "timestamp" => Some(IcebergType::Timestamp),
            "timestamptz" => Some(IcebergType::Timestamptz),
            "string" => Some(IcebergType::String),
            "uuid" => Some(IcebergType::Uuid),
            "binary" => Some(IcebergType::Binary),
            // Complex types
            "struct" => {
                let fields = parse_schema_fields(type_val);
                Some(IcebergType::Struct { fields })
            }
            "list" => {
                let element_type = type_obj.get("element")?;
                let element = parse_iceberg_type(element_type)?;
                Some(IcebergType::List {
                    element: Box::new(element),
                })
            }
            "map" => {
                let key_type = parse_iceberg_type(type_obj.get("key")?)?;
                let value_type = parse_iceberg_type(type_obj.get("value")?)?;
                Some(IcebergType::Map {
                    key: Box::new(key_type),
                    value: Box::new(value_type),
                })
            }
            s if s.starts_with("decimal") => {
                // Parse decimal(precision, scale) or just return default decimal
                let parts: Vec<&str> = s
                    .trim_start_matches("decimal(")
                    .trim_end_matches(")")
                    .split(',')
                    .collect();
                if parts.len() == 2 {
                    let precision = parts[0].trim().parse::<u8>().ok()?;
                    let scale = parts[1].trim().parse::<u8>().ok()?;
                    Some(IcebergType::Decimal { precision, scale })
                } else {
                    Some(IcebergType::Decimal {
                        precision: 38,
                        scale: 0,
                    })
                }
            }
            s if s.starts_with("fixed") => {
                let length = s
                    .trim_start_matches("fixed[")
                    .trim_end_matches("]")
                    .parse::<usize>()
                    .ok()?;
                Some(IcebergType::Fixed { length })
            }
            _ => {
                tracing::warn!("Unknown Iceberg type: {}", type_name);
                Some(IcebergType::String) // Fallback to string
            }
        };
    }

    None
}

/// Parse snapshots from raw Iceberg metadata
fn parse_snapshots(raw_metadata: &Value) -> Vec<penguin_core::table::Snapshot> {
    use penguin_core::table::{Snapshot, SnapshotSummary};

    let mut snapshots = Vec::new();

    if let Some(snapshots_arr) = raw_metadata.get("snapshots").and_then(|v| v.as_array()) {
        for snap in snapshots_arr {
            let snapshot_id = snap
                .get("snapshot-id")
                .and_then(|v| v.as_i64())
                .unwrap_or(0);

            let parent_snapshot_id = snap.get("parent-snapshot-id").and_then(|v| v.as_i64());

            let sequence_number = snap
                .get("sequence-number")
                .and_then(|v| v.as_i64())
                .unwrap_or(0);

            let timestamp_ms = snap
                .get("timestamp-ms")
                .and_then(|v| v.as_i64())
                .unwrap_or(0);

            let manifest_list = snap
                .get("manifest-list")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();

            let schema_id = snap
                .get("schema-id")
                .and_then(|v| v.as_i64())
                .map(|v| v as i32);

            // Parse summary
            let mut additional_properties = HashMap::new();
            let operation = if let Some(summary) = snap.get("summary").and_then(|v| v.as_object()) {
                let op = summary
                    .get("operation")
                    .and_then(|v| v.as_str())
                    .unwrap_or("unknown")
                    .to_string();

                for (key, val) in summary {
                    if key != "operation" {
                        if let Some(s) = val.as_str() {
                            additional_properties.insert(key.clone(), s.to_string());
                        }
                    }
                }
                op
            } else {
                "unknown".to_string()
            };

            snapshots.push(Snapshot {
                snapshot_id,
                parent_snapshot_id,
                sequence_number,
                timestamp_ms,
                manifest_list,
                summary: SnapshotSummary {
                    operation,
                    additional_properties,
                },
                schema_id,
            });
        }
    }

    snapshots
}

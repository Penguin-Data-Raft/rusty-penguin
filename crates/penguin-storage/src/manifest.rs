//! Iceberg manifest file handling

use penguin_core::Result;
use serde::{Deserialize, Serialize};

/// Manifest file structure
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub schema_id: i32,
    pub partition_spec_id: i32,
    pub format_version: i32,
    pub entries: Vec<ManifestEntry>,
}

/// Manifest entry representing a data file
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManifestEntry {
    pub status: EntryStatus,
    pub snapshot_id: Option<i64>,
    pub sequence_number: Option<i64>,
    pub file_sequence_number: Option<i64>,
    pub data_file: DataFile,
}

/// Status of a manifest entry
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum EntryStatus {
    Existing,
    Added,
    Deleted,
}

/// Data file information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DataFile {
    pub content: FileContent,
    pub file_path: String,
    pub file_format: FileFormat,
    pub partition: Vec<PartitionFieldValue>,
    pub record_count: i64,
    pub file_size_in_bytes: i64,
    pub column_sizes: Option<Vec<(i32, i64)>>,
    pub value_counts: Option<Vec<(i32, i64)>>,
    pub null_value_counts: Option<Vec<(i32, i64)>>,
    pub nan_value_counts: Option<Vec<(i32, i64)>>,
    pub lower_bounds: Option<Vec<(i32, Vec<u8>)>>,
    pub upper_bounds: Option<Vec<(i32, Vec<u8>)>>,
    pub key_metadata: Option<Vec<u8>>,
    pub split_offsets: Option<Vec<i64>>,
    pub equality_ids: Option<Vec<i32>>,
    pub sort_order_id: Option<i32>,
}

/// File content type
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum FileContent {
    Data,
    PositionDeletes,
    EqualityDeletes,
}

/// File format
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum FileFormat {
    Avro,
    Orc,
    Parquet,
}

/// Partition field value
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PartitionFieldValue {
    Null,
    Boolean(bool),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    String(String),
    Bytes(Vec<u8>),
}

impl Manifest {
    /// Parse a manifest from JSON
    pub fn from_json(data: &[u8]) -> Result<Self> {
        serde_json::from_slice(data).map_err(Into::into)
    }

    /// Serialize manifest to JSON
    pub fn to_json(&self) -> Result<Vec<u8>> {
        serde_json::to_vec(self).map_err(Into::into)
    }
}

//! Schema definitions and utilities

use arrow_schema::{DataType, Field, Schema as ArrowSchema};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::error::Result;

/// Iceberg schema representation
/// Accepts both kebab-case ("schema-id") sent by iceberg-rust clients
/// and snake_case ("schema_id") used internally.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Schema {
    #[serde(alias = "schema-id", default)]
    pub schema_id: i32,
    /// Top-level "type": "struct" field — present in iceberg-rust wire format, ignored here
    #[serde(rename = "type", skip_serializing, default)]
    pub schema_type: Option<String>,
    pub fields: Vec<SchemaField>,
}

/// Represents a field in an Iceberg schema
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SchemaField {
    pub id: i32,
    pub name: String,
    pub required: bool,
    /// Accepts both "field_type" (rusty-penguin internal) and "type" (Iceberg REST spec)
    #[serde(alias = "type", deserialize_with = "deserialize_iceberg_type")]
    pub field_type: IcebergType,
    pub doc: Option<String>,
}

/// Deserializes an IcebergType from either:
/// - a plain string: `"string"`, `"long"`, etc.  (Iceberg REST spec for primitives)
/// - a tagged object: `{"type": "string"}` (rusty-penguin internal format)
fn deserialize_iceberg_type<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<IcebergType, D::Error> {
    let v = Value::deserialize(d)?;
    match &v {
        Value::String(s) => match s.to_lowercase().as_str() {
            "boolean" => Ok(IcebergType::Boolean),
            "int" | "integer" => Ok(IcebergType::Int),
            "long" => Ok(IcebergType::Long),
            "float" => Ok(IcebergType::Float),
            "double" => Ok(IcebergType::Double),
            "date" => Ok(IcebergType::Date),
            "time" => Ok(IcebergType::Time),
            "timestamp" => Ok(IcebergType::Timestamp),
            "timestamptz" | "timestamp_tz" => Ok(IcebergType::Timestamptz),
            "string" | "varchar" => Ok(IcebergType::String),
            "uuid" => Ok(IcebergType::Uuid),
            "binary" | "bytes" => Ok(IcebergType::Binary),
            other => Err(serde::de::Error::custom(format!("unknown primitive Iceberg type: {}", other))),
        },
        Value::Object(_) => {
            // Tagged object format: {"type": "string"} or complex types
            serde_json::from_value(v).map_err(serde::de::Error::custom)
        }
        _ => Err(serde::de::Error::custom("expected string or object for IcebergType")),
    }
}

/// Iceberg data types
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum IcebergType {
    Boolean,
    Int,
    Long,
    Float,
    Double,
    Decimal {
        precision: u8,
        scale: u8,
    },
    Date,
    Time,
    Timestamp,
    Timestamptz,
    String,
    Uuid,
    Fixed {
        length: usize,
    },
    Binary,
    Struct {
        fields: Vec<SchemaField>,
    },
    List {
        element: Box<IcebergType>,
    },
    Map {
        key: Box<IcebergType>,
        value: Box<IcebergType>,
    },
}

impl Schema {
    /// Convert Iceberg schema to Arrow schema
    pub fn to_arrow_schema(&self) -> Result<ArrowSchema> {
        let fields: Result<Vec<Field>> = self.fields.iter().map(|f| f.to_arrow_field()).collect();
        Ok(ArrowSchema::new(fields?))
    }
}

impl SchemaField {
    /// Convert Iceberg field to Arrow field
    pub fn to_arrow_field(&self) -> Result<Field> {
        let data_type = self.field_type.to_arrow_type()?;
        Ok(Field::new(&self.name, data_type, !self.required))
    }
}

impl IcebergType {
    /// Convert Iceberg type to Arrow DataType
    pub fn to_arrow_type(&self) -> Result<DataType> {
        match self {
            IcebergType::Boolean => Ok(DataType::Boolean),
            IcebergType::Int => Ok(DataType::Int32),
            IcebergType::Long => Ok(DataType::Int64),
            IcebergType::Float => Ok(DataType::Float32),
            IcebergType::Double => Ok(DataType::Float64),
            IcebergType::Decimal { precision, scale } => {
                Ok(DataType::Decimal128(*precision, *scale as i8))
            }
            IcebergType::Date => Ok(DataType::Date32),
            IcebergType::Time => Ok(DataType::Time64(arrow_schema::TimeUnit::Microsecond)),
            IcebergType::Timestamp => Ok(DataType::Timestamp(
                arrow_schema::TimeUnit::Microsecond,
                None,
            )),
            IcebergType::Timestamptz => Ok(DataType::Timestamp(
                arrow_schema::TimeUnit::Microsecond,
                Some("UTC".into()),
            )),
            IcebergType::String => Ok(DataType::Utf8),
            IcebergType::Uuid => Ok(DataType::FixedSizeBinary(16)),
            IcebergType::Fixed { length } => Ok(DataType::FixedSizeBinary(*length as i32)),
            IcebergType::Binary => Ok(DataType::Binary),
            IcebergType::Struct { fields } => {
                let arrow_fields: Result<Vec<Field>> =
                    fields.iter().map(|f| f.to_arrow_field()).collect();
                Ok(DataType::Struct(arrow_fields?.into()))
            }
            IcebergType::List { element } => {
                let element_type = element.to_arrow_type()?;
                Ok(DataType::List(
                    Field::new("item", element_type, true).into(),
                ))
            }
            IcebergType::Map { key, value } => {
                let key_type = key.to_arrow_type()?;
                let value_type = value.to_arrow_type()?;
                Ok(DataType::Map(
                    Field::new(
                        "entries",
                        DataType::Struct(
                            vec![
                                Field::new("key", key_type, false),
                                Field::new("value", value_type, true),
                            ]
                            .into(),
                        ),
                        false,
                    )
                    .into(),
                    false,
                ))
            }
        }
    }
}

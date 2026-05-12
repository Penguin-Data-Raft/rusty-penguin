//! Core type definitions

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt;

/// Represents a namespace (similar to a database schema).
///
/// A namespace is a hierarchical identifier for organizing tables,
/// represented as a list of string components (e.g., `["catalog", "schema"]`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Namespace(pub Vec<String>);

impl Namespace {
    /// Creates a new namespace from a vector of parts.
    pub fn new(parts: Vec<String>) -> Self {
        Self(parts)
    }

    /// Parses a namespace from a dot-separated string.
    ///
    /// # Example
    ///
    /// ```
    /// use penguin_core::types::Namespace;
    /// let ns = Namespace::from_str("catalog.schema");
    /// assert_eq!(ns.0, vec!["catalog", "schema"]);
    /// ```
    pub fn from_str(s: &str) -> Self {
        Self(s.split('.').map(String::from).collect())
    }
}

impl fmt::Display for Namespace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0.join("."))
    }
}

/// Table identifier combining namespace and table name.
///
/// This uniquely identifies a table within a catalog.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TableIdentifier {
    pub namespace: Namespace,
    pub name: String,
}

impl TableIdentifier {
    /// Creates a new table identifier.
    pub fn new(namespace: Namespace, name: String) -> Self {
        Self { namespace, name }
    }

    /// Returns the fully qualified name (namespace.table).
    pub fn fully_qualified_name(&self) -> String {
        format!("{}.{}", self.namespace, self.name)
    }
}

impl fmt::Display for TableIdentifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.namespace, self.name)
    }
}

/// Properties map for configuration.
pub type Properties = HashMap<String, String>;

//! Garbage Collection for Catalog State
//!
//! This module provides garbage collection capabilities for managing
//! soft-deleted tables and cleaning up orphaned data in object storage.
//!
//! # Design
//!
//! Tables are **soft deleted** first - they remain in the state store but
//! are marked as deleted. An admin must explicitly trigger cleanup or
//! configure automatic purging after a retention period.
//!
//! ```text
//! ┌─────────────────────────────────────────────────────────────────┐
//! │                    Table Lifecycle                              │
//! └─────────────────────────────────────────────────────────────────┘
//!
//!   ACTIVE ──────► SOFT DELETED ──────► PURGED
//!            drop()           purge() / cleanup job
//!            (soft)            (hard delete)
//!
//! - Soft delete: Metadata marked, files untouched
//! - Purge: Metadata removed, files cleaned up (if configured)
//! ```

use penguin_core::{types::TableIdentifier, Result};
use serde::{Deserialize, Serialize};
use std::time::Duration;

// ============================================================================
// Garbage Collector Trait
// ============================================================================

/// Garbage collection operations for catalog cleanup.
///
/// Handles soft-deleted tables and orphaned data cleanup.
#[async_trait::async_trait]
pub trait GarbageCollector: Send + Sync {
    /// List all soft-deleted tables.
    async fn list_deleted_tables(&self) -> Result<Vec<DeletedTableInfo>>;

    /// List tables eligible for purge based on retention policy.
    async fn list_purgeable_tables(&self, retention: Duration) -> Result<Vec<DeletedTableInfo>>;

    /// Purge a specific soft-deleted table.
    ///
    /// This permanently removes the table metadata. If `cleanup_files` is true,
    /// also removes the data files from object storage.
    ///
    /// # Arguments
    /// * `identifier` - The table to purge
    /// * `cleanup_files` - Whether to also delete data files
    ///
    /// # Returns
    /// Summary of the purge operation
    async fn purge_table(
        &self,
        identifier: &TableIdentifier,
        cleanup_files: bool,
    ) -> Result<PurgeResult>;

    /// Restore a soft-deleted table.
    ///
    /// Only works if the table hasn't been purged yet.
    async fn restore_table(&self, identifier: &TableIdentifier) -> Result<()>;

    /// Run cleanup job for all eligible tables.
    ///
    /// Purges all tables that have exceeded the retention period.
    ///
    /// # Arguments
    /// * `retention` - Minimum age before a deleted table can be purged
    /// * `cleanup_files` - Whether to also delete data files
    /// * `dry_run` - If true, only report what would be purged
    ///
    /// # Returns
    /// Summary of the cleanup operation
    async fn run_cleanup(
        &self,
        retention: Duration,
        cleanup_files: bool,
        dry_run: bool,
    ) -> Result<CleanupResult>;

    /// Find orphaned files in object storage.
    ///
    /// Scans object storage for files not referenced by any active table.
    /// This is an expensive operation and should be run infrequently.
    async fn find_orphaned_files(&self, base_path: &str) -> Result<Vec<OrphanedFile>>;

    /// Delete orphaned files.
    ///
    /// # Arguments
    /// * `files` - List of orphaned files to delete
    /// * `dry_run` - If true, only report what would be deleted
    async fn delete_orphaned_files(
        &self,
        files: Vec<OrphanedFile>,
        dry_run: bool,
    ) -> Result<u64>;
}

// ============================================================================
// Supporting Types
// ============================================================================

/// Information about a soft-deleted table.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeletedTableInfo {
    /// Table identifier
    pub identifier: TableIdentifier,
    /// When the table was deleted
    pub deleted_at: i64,
    /// Who deleted the table (if tracked)
    pub deleted_by: Option<String>,
    /// Table location in object storage
    pub location: String,
    /// Estimated size of table data
    pub estimated_size_bytes: Option<u64>,
    /// Number of data files
    pub file_count: Option<u64>,
}

impl DeletedTableInfo {
    /// Check if this table has exceeded the retention period.
    pub fn is_expired(&self, retention: Duration) -> bool {
        let now = chrono::Utc::now().timestamp_millis();
        let age_ms = now - self.deleted_at;
        age_ms >= retention.as_millis() as i64
    }

    /// Get age of deletion in human-readable format.
    pub fn age_string(&self) -> String {
        let now = chrono::Utc::now().timestamp_millis();
        let age_ms = now - self.deleted_at;
        let duration = Duration::from_millis(age_ms as u64);

        if duration.as_secs() < 60 {
            format!("{}s", duration.as_secs())
        } else if duration.as_secs() < 3600 {
            format!("{}m", duration.as_secs() / 60)
        } else if duration.as_secs() < 86400 {
            format!("{}h", duration.as_secs() / 3600)
        } else {
            format!("{}d", duration.as_secs() / 86400)
        }
    }
}

/// Result of a table purge operation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PurgeResult {
    /// Whether the purge was successful
    pub success: bool,
    /// Table that was purged
    pub identifier: TableIdentifier,
    /// Number of metadata files removed
    pub metadata_files_removed: u64,
    /// Number of data files removed (if cleanup_files was true)
    pub data_files_removed: u64,
    /// Total bytes reclaimed
    pub bytes_reclaimed: u64,
    /// Error message if failed
    pub error: Option<String>,
}

/// Result of a cleanup job run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanupResult {
    /// Number of tables processed
    pub tables_processed: u64,
    /// Number of tables successfully purged
    pub tables_purged: u64,
    /// Number of tables that failed to purge
    pub tables_failed: u64,
    /// Total data files removed
    pub data_files_removed: u64,
    /// Total bytes reclaimed
    pub bytes_reclaimed: u64,
    /// Details for each table
    pub details: Vec<PurgeResult>,
    /// Whether this was a dry run
    pub dry_run: bool,
}

/// An orphaned file in object storage.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrphanedFile {
    /// Full path to the file
    pub path: String,
    /// File size in bytes
    pub size_bytes: u64,
    /// Last modified timestamp
    pub last_modified: i64,
    /// Reason why the file is considered orphaned
    pub reason: OrphanReason,
}

/// Reason a file is considered orphaned.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OrphanReason {
    /// File not referenced in any manifest
    NoManifestReference,
    /// Parent table was deleted
    TableDeleted,
    /// File from failed/aborted write
    AbortedWrite,
    /// File from expired snapshot
    ExpiredSnapshot,
}

// ============================================================================
// Garbage Collection Configuration
// ============================================================================

/// Configuration for garbage collection.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GarbageCollectionConfig {
    /// Whether GC is enabled
    #[serde(default = "default_true")]
    pub enabled: bool,

    /// Retention period before deleted tables can be purged
    #[serde(default = "default_retention")]
    pub retention_days: u32,

    /// Whether to automatically cleanup data files on purge
    #[serde(default)]
    pub cleanup_files_on_purge: bool,

    /// Schedule for automatic cleanup (cron expression)
    pub cleanup_schedule: Option<String>,

    /// Maximum tables to purge in a single run
    #[serde(default = "default_batch_size")]
    pub batch_size: u32,
}

fn default_true() -> bool {
    true
}

fn default_retention() -> u32 {
    7 // 7 days default retention
}

fn default_batch_size() -> u32 {
    100
}

impl Default for GarbageCollectionConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            retention_days: 7,
            cleanup_files_on_purge: false,
            cleanup_schedule: None,
            batch_size: 100,
        }
    }
}

//! Database module
//!
//! Provides PostgreSQL connection management and migrations.

pub mod migrations;

pub use migrations::{check_migrations, ensure_database, run_migrations, MigrationStatus};

//! Database module
//!
//! Provides PostgreSQL connection management and migrations.

pub mod migrations;

pub use migrations::{ensure_database, run_migrations, check_migrations, MigrationStatus};

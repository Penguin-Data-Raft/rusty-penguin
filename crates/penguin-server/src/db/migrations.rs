//! Database migrations module
//!
//! Uses sqlx migrations for safe, versioned database schema management.
//! Migrations are embedded in the binary and run automatically on startup.

use sqlx::PgPool;
use tracing::{info, warn};

/// Run all pending migrations
pub async fn run_migrations(pool: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    info!("Checking for pending database migrations...");
    
    // Path is relative to workspace root (where Cargo.toml is)
    let migrator = sqlx::migrate!("../../migrations");
    
    let applied = migrator.migrations.len();
    migrator.run(pool).await?;
    
    info!("Database migrations complete ({} migrations)", applied);
    Ok(())
}

/// Check migration status without running
pub async fn check_migrations(pool: &PgPool) -> Result<MigrationStatus, sqlx::Error> {
    let migrator = sqlx::migrate!("../../migrations");
    
    // Get applied migrations from database
    let applied: Vec<(i64,)> = sqlx::query_as(
        "SELECT version FROM _sqlx_migrations ORDER BY version"
    )
    .fetch_all(pool)
    .await
    .unwrap_or_default();
    
    let applied_versions: std::collections::HashSet<i64> = applied.into_iter().map(|r| r.0).collect();
    
    let mut pending = Vec::new();
    for migration in migrator.migrations.iter() {
        if !applied_versions.contains(&migration.version) {
            pending.push(migration.description.to_string());
        }
    }
    
    Ok(MigrationStatus {
        total: migrator.migrations.len(),
        applied: applied_versions.len(),
        pending,
    })
}

/// Migration status information
#[derive(Debug)]
pub struct MigrationStatus {
    pub total: usize,
    pub applied: usize,
    pub pending: Vec<String>,
}

impl MigrationStatus {
    pub fn is_up_to_date(&self) -> bool {
        self.pending.is_empty()
    }
}

/// Ensure database connection and run migrations
/// Call this at server startup
pub async fn ensure_database(database_url: &str) -> Result<PgPool, Box<dyn std::error::Error>> {
    info!("Connecting to PostgreSQL...");
    
    let pool = PgPool::connect(database_url).await?;
    
    // Test connection
    sqlx::query("SELECT 1")
        .execute(&pool)
        .await
        .map_err(|e| {
            warn!("Database connection test failed: {}", e);
            e
        })?;
    
    info!("Database connection established");
    
    // Run migrations
    run_migrations(&pool).await?;
    
    Ok(pool)
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[tokio::test]
    #[ignore] // Requires database
    async fn test_migration_status() {
        let pool = PgPool::connect("postgres://localhost/penguin_test")
            .await
            .expect("Failed to connect");
        
        let status = check_migrations(&pool).await.expect("Failed to check");
        println!("Migration status: {:?}", status);
    }
}

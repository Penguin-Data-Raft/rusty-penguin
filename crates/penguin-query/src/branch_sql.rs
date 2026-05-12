//! SQL parsing for Iceberg branch and time-travel operations
//!
//! This module provides SQL preprocessing to support Iceberg-specific syntax:
//!
//! ## Time Travel Queries
//!
//! ```sql
//! -- Query a specific branch
//! SELECT * FROM table VERSION AS OF 'staging'
//!
//! -- Query a specific snapshot ID
//! SELECT * FROM table VERSION AS OF 1234567890
//!
//! -- Query at a specific timestamp (not yet supported)
//! SELECT * FROM table FOR SYSTEM_TIME AS OF '2024-01-01T00:00:00Z'
//! ```
//!
//! ## Branch DDL (executed via REST API)
//!
//! ```sql
//! -- Create a branch from main (default)
//! CREATE BRANCH staging ON namespace.table
//!
//! -- Create a branch from another branch
//! CREATE BRANCH dev ON namespace.table FROM staging
//!
//! -- Create a branch from a specific snapshot
//! CREATE BRANCH staging ON namespace.table AS OF 1234567890
//!
//! -- Drop a branch
//! DROP BRANCH staging ON namespace.table
//!
//! -- List branches
//! SHOW BRANCHES ON namespace.table
//! ```

use std::sync::LazyLock;

use regex::Regex;

/// Result of parsing a SQL statement for branch operations.
#[derive(Debug, Clone, PartialEq)]
pub enum BranchSqlResult {
    /// Regular SQL query (no branch operations detected).
    RegularQuery(String),

    /// Query with VERSION AS OF clause.
    VersionAsOf {
        /// The modified SQL with the table replaced.
        sql: String,
        /// The original table name.
        table: String,
        /// The branch/tag name or snapshot ID.
        version: VersionRef,
    },

    /// CREATE BRANCH statement.
    CreateBranch {
        branch_name: String,
        namespace: String,
        table: String,
        /// Source for the branch - None means from main, Some(ref_name) from
        /// another branch, or snapshot_id
        source: BranchSource,
    },

    /// DROP BRANCH statement.
    DropBranch {
        branch_name: String,
        namespace: String,
        table: String,
    },

    /// SHOW BRANCHES statement.
    ShowBranches { namespace: String, table: String },

    /// SHOW SNAPSHOTS statement.
    ShowSnapshots { namespace: String, table: String },

    /// MERGE BRANCH statement.
    MergeBranch {
        source_branch: String,
        target_branch: String,
        namespace: String,
        table: String,
    },

    /// FAST-FORWARD BRANCH statement.
    FastForward {
        branch_name: String,
        to_branch: String,
        namespace: String,
        table: String,
    },

    /// CHERRY-PICK statement.
    CherryPick {
        snapshot_id: i64,
        to_branch: String,
        namespace: String,
        table: String,
    },
}

/// Source for creating a branch.
#[derive(Debug, Clone, PartialEq)]
pub enum BranchSource {
    /// Create from the main branch's current snapshot (default).
    Main,
    /// Create from another branch's current snapshot.
    FromBranch(String),
    /// Create from a specific snapshot ID.
    FromSnapshot(i64),
}

/// Reference to a version (branch, tag, or snapshot ID).
#[derive(Debug, Clone, PartialEq)]
pub enum VersionRef {
    /// Branch or tag name.
    RefName(String),
    /// Snapshot ID.
    SnapshotId(i64),
}

// Regex patterns for parsing
static VERSION_AS_OF_PATTERN: LazyLock<Regex> = LazyLock::new(|| {
    // Matches: table_name VERSION AS OF 'branch_name' or VERSION AS OF 12345
    Regex::new(r"(?i)\b(\w+(?:\.\w+)?)\s+VERSION\s+AS\s+OF\s+(?:'([^']+)'|(\d+))").unwrap()
});

// CREATE BRANCH branch_name ON namespace.table AS OF snapshot_id
static CREATE_BRANCH_AS_OF_PATTERN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\s*CREATE\s+BRANCH\s+(\w+)\s+ON\s+(\w+)\.(\w+)\s+AS\s+OF\s+(\d+)\s*;?\s*$")
        .unwrap()
});

// CREATE BRANCH branch_name ON namespace.table FROM [BRANCH] source_branch
// Supports both "FROM main" and "FROM BRANCH main"
static CREATE_BRANCH_FROM_PATTERN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^\s*CREATE\s+BRANCH\s+(\w+)\s+ON\s+(\w+)\.(\w+)\s+FROM\s+(?:BRANCH\s+)?(\w+)\s*;?\s*$"
    ).unwrap()
});

// CREATE BRANCH branch_name ON namespace.table (defaults to main)
static CREATE_BRANCH_SIMPLE_PATTERN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\s*CREATE\s+BRANCH\s+(\w+)\s+ON\s+(\w+)\.(\w+)\s*;?\s*$").unwrap()
});

static DROP_BRANCH_PATTERN: LazyLock<Regex> = LazyLock::new(|| {
    // Matches: DROP BRANCH branch_name ON namespace.table
    Regex::new(r"(?i)^\s*DROP\s+BRANCH\s+(\w+)\s+ON\s+(\w+)\.(\w+)\s*;?\s*$").unwrap()
});

static SHOW_BRANCHES_PATTERN: LazyLock<Regex> = LazyLock::new(|| {
    // Matches: SHOW BRANCHES ON namespace.table or SHOW BRANCHES FOR
    // namespace.table
    Regex::new(r"(?i)^\s*SHOW\s+BRANCHES\s+(?:ON|FOR)\s+(\w+)\.(\w+)\s*;?\s*$").unwrap()
});

static SHOW_SNAPSHOTS_PATTERN: LazyLock<Regex> = LazyLock::new(|| {
    // Matches: SHOW SNAPSHOTS ON namespace.table or SHOW SNAPSHOTS FOR
    // namespace.table
    Regex::new(r"(?i)^\s*SHOW\s+SNAPSHOTS\s+(?:ON|FOR)\s+(\w+)\.(\w+)\s*;?\s*$").unwrap()
});

// MERGE BRANCH source INTO target FOR namespace.table
static MERGE_BRANCH_PATTERN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^\s*MERGE\s+BRANCH\s+(\w+)\s+INTO\s+(\w+)\s+(?:FOR|ON)\s+(\w+)\.(\w+)\s*;?\s*$",
    )
    .unwrap()
});

// FAST-FORWARD branch TO target_branch FOR namespace.table
static FAST_FORWARD_PATTERN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^\s*FAST[- ]?FORWARD\s+(\w+)\s+TO\s+(\w+)\s+(?:FOR|ON)\s+(\w+)\.(\w+)\s*;?\s*$",
    )
    .unwrap()
});

// CHERRY-PICK snapshot_id TO branch FOR namespace.table
static CHERRY_PICK_PATTERN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\s*CHERRY[- ]?PICK\s+(\d+)\s+TO\s+(\w+)\s+(?:FOR|ON)\s+(\w+)\.(\w+)\s*;?\s*$")
        .unwrap()
});

/// Parse a SQL statement for branch operations.
///
/// Returns a `BranchSqlResult` indicating what kind of statement was detected.
pub fn parse_branch_sql(sql: &str) -> BranchSqlResult {
    let sql = sql.trim();

    // Check for DDL statements first (they take precedence)
    // Check most specific patterns first (AS OF, FROM) before simple pattern
    if let Some(caps) = CREATE_BRANCH_AS_OF_PATTERN.captures(sql) {
        return BranchSqlResult::CreateBranch {
            branch_name: caps[1].to_string(),
            namespace: caps[2].to_string(),
            table: caps[3].to_string(),
            source: BranchSource::FromSnapshot(caps[4].parse().unwrap()),
        };
    }

    if let Some(caps) = CREATE_BRANCH_FROM_PATTERN.captures(sql) {
        return BranchSqlResult::CreateBranch {
            branch_name: caps[1].to_string(),
            namespace: caps[2].to_string(),
            table: caps[3].to_string(),
            source: BranchSource::FromBranch(caps[4].to_string()),
        };
    }

    if let Some(caps) = CREATE_BRANCH_SIMPLE_PATTERN.captures(sql) {
        return BranchSqlResult::CreateBranch {
            branch_name: caps[1].to_string(),
            namespace: caps[2].to_string(),
            table: caps[3].to_string(),
            source: BranchSource::Main,
        };
    }

    if let Some(caps) = DROP_BRANCH_PATTERN.captures(sql) {
        return BranchSqlResult::DropBranch {
            branch_name: caps[1].to_string(),
            namespace: caps[2].to_string(),
            table: caps[3].to_string(),
        };
    }

    if let Some(caps) = SHOW_BRANCHES_PATTERN.captures(sql) {
        return BranchSqlResult::ShowBranches {
            namespace: caps[1].to_string(),
            table: caps[2].to_string(),
        };
    }

    if let Some(caps) = SHOW_SNAPSHOTS_PATTERN.captures(sql) {
        return BranchSqlResult::ShowSnapshots {
            namespace: caps[1].to_string(),
            table: caps[2].to_string(),
        };
    }

    // MERGE BRANCH source INTO target FOR namespace.table
    if let Some(caps) = MERGE_BRANCH_PATTERN.captures(sql) {
        return BranchSqlResult::MergeBranch {
            source_branch: caps[1].to_string(),
            target_branch: caps[2].to_string(),
            namespace: caps[3].to_string(),
            table: caps[4].to_string(),
        };
    }

    // FAST-FORWARD branch TO target FOR namespace.table
    if let Some(caps) = FAST_FORWARD_PATTERN.captures(sql) {
        return BranchSqlResult::FastForward {
            branch_name: caps[1].to_string(),
            to_branch: caps[2].to_string(),
            namespace: caps[3].to_string(),
            table: caps[4].to_string(),
        };
    }

    // CHERRY-PICK snapshot_id TO branch FOR namespace.table
    if let Some(caps) = CHERRY_PICK_PATTERN.captures(sql) {
        return BranchSqlResult::CherryPick {
            snapshot_id: caps[1].parse().unwrap(),
            to_branch: caps[2].to_string(),
            namespace: caps[3].to_string(),
            table: caps[4].to_string(),
        };
    }

    // Check for VERSION AS OF in queries
    if let Some(caps) = VERSION_AS_OF_PATTERN.captures(sql) {
        let table = caps[1].to_string();
        let version = if let Some(ref_name) = caps.get(2) {
            VersionRef::RefName(ref_name.as_str().to_string())
        } else if let Some(snapshot_id) = caps.get(3) {
            VersionRef::SnapshotId(snapshot_id.as_str().parse().unwrap())
        } else {
            // Should not happen with our regex
            return BranchSqlResult::RegularQuery(sql.to_string());
        };

        // Remove the VERSION AS OF clause from the SQL
        let modified_sql = VERSION_AS_OF_PATTERN.replace(sql, &table).to_string();

        return BranchSqlResult::VersionAsOf {
            sql: modified_sql,
            table,
            version,
        };
    }

    // No special syntax detected
    BranchSqlResult::RegularQuery(sql.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_regular_query() {
        let result = parse_branch_sql("SELECT * FROM my_table");
        assert_eq!(
            result,
            BranchSqlResult::RegularQuery("SELECT * FROM my_table".to_string())
        );
    }

    #[test]
    fn test_version_as_of_branch() {
        let result = parse_branch_sql("SELECT * FROM orders VERSION AS OF 'staging'");
        match result {
            BranchSqlResult::VersionAsOf {
                sql,
                table,
                version,
            } => {
                assert_eq!(sql, "SELECT * FROM orders");
                assert_eq!(table, "orders");
                assert_eq!(version, VersionRef::RefName("staging".to_string()));
            }
            _ => panic!("Expected VersionAsOf"),
        }
    }

    #[test]
    fn test_version_as_of_snapshot() {
        let result = parse_branch_sql("SELECT * FROM orders VERSION AS OF 1234567890");
        match result {
            BranchSqlResult::VersionAsOf {
                sql,
                table,
                version,
            } => {
                assert_eq!(sql, "SELECT * FROM orders");
                assert_eq!(table, "orders");
                assert_eq!(version, VersionRef::SnapshotId(1234567890));
            }
            _ => panic!("Expected VersionAsOf"),
        }
    }

    #[test]
    fn test_version_as_of_qualified_table() {
        let result = parse_branch_sql("SELECT * FROM prod.orders VERSION AS OF 'main'");
        match result {
            BranchSqlResult::VersionAsOf {
                sql,
                table,
                version,
            } => {
                assert_eq!(sql, "SELECT * FROM prod.orders");
                assert_eq!(table, "prod.orders");
                assert_eq!(version, VersionRef::RefName("main".to_string()));
            }
            _ => panic!("Expected VersionAsOf"),
        }
    }

    #[test]
    fn test_create_branch() {
        // Test AS OF syntax
        let result = parse_branch_sql("CREATE BRANCH staging ON prod.orders AS OF 1234567890");
        match result {
            BranchSqlResult::CreateBranch {
                branch_name,
                namespace,
                table,
                source,
            } => {
                assert_eq!(branch_name, "staging");
                assert_eq!(namespace, "prod");
                assert_eq!(table, "orders");
                assert_eq!(source, BranchSource::FromSnapshot(1234567890));
            }
            _ => panic!("Expected CreateBranch"),
        }

        // Test FROM syntax (without BRANCH keyword)
        let result = parse_branch_sql("CREATE BRANCH dev ON prod.orders FROM staging");
        match result {
            BranchSqlResult::CreateBranch {
                branch_name,
                namespace,
                table,
                source,
            } => {
                assert_eq!(branch_name, "dev");
                assert_eq!(namespace, "prod");
                assert_eq!(table, "orders");
                assert_eq!(source, BranchSource::FromBranch("staging".to_string()));
            }
            _ => panic!("Expected CreateBranch"),
        }

        // Test FROM BRANCH syntax (with BRANCH keyword)
        let result = parse_branch_sql("CREATE BRANCH hotfix ON prod.orders FROM BRANCH main");
        match result {
            BranchSqlResult::CreateBranch {
                branch_name,
                namespace,
                table,
                source,
            } => {
                assert_eq!(branch_name, "hotfix");
                assert_eq!(namespace, "prod");
                assert_eq!(table, "orders");
                assert_eq!(source, BranchSource::FromBranch("main".to_string()));
            }
            _ => panic!("Expected CreateBranch"),
        }

        // Test simple syntax (defaults to main)
        let result = parse_branch_sql("CREATE BRANCH feature ON prod.orders");
        match result {
            BranchSqlResult::CreateBranch {
                branch_name,
                namespace,
                table,
                source,
            } => {
                assert_eq!(branch_name, "feature");
                assert_eq!(namespace, "prod");
                assert_eq!(table, "orders");
                assert_eq!(source, BranchSource::Main);
            }
            _ => panic!("Expected CreateBranch"),
        }
    }

    #[test]
    fn test_drop_branch() {
        let result = parse_branch_sql("DROP BRANCH staging ON prod.orders");
        match result {
            BranchSqlResult::DropBranch {
                branch_name,
                namespace,
                table,
            } => {
                assert_eq!(branch_name, "staging");
                assert_eq!(namespace, "prod");
                assert_eq!(table, "orders");
            }
            _ => panic!("Expected DropBranch"),
        }
    }

    #[test]
    fn test_show_branches() {
        let result = parse_branch_sql("SHOW BRANCHES ON prod.orders");
        match result {
            BranchSqlResult::ShowBranches { namespace, table } => {
                assert_eq!(namespace, "prod");
                assert_eq!(table, "orders");
            }
            _ => panic!("Expected ShowBranches"),
        }
    }

    #[test]
    fn test_show_snapshots() {
        let result = parse_branch_sql("SHOW SNAPSHOTS ON prod.orders");
        match result {
            BranchSqlResult::ShowSnapshots { namespace, table } => {
                assert_eq!(namespace, "prod");
                assert_eq!(table, "orders");
            }
            _ => panic!("Expected ShowSnapshots"),
        }
    }

    #[test]
    fn test_case_insensitive() {
        let result = parse_branch_sql("select * from orders version as of 'staging'");
        assert!(matches!(result, BranchSqlResult::VersionAsOf { .. }));

        let result = parse_branch_sql("create branch test on ns.tbl as of 123");
        assert!(matches!(result, BranchSqlResult::CreateBranch { .. }));
    }

    #[test]
    fn test_with_semicolon() {
        let result = parse_branch_sql("DROP BRANCH staging ON prod.orders;");
        assert!(matches!(result, BranchSqlResult::DropBranch { .. }));
    }
}

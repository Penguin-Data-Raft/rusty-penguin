//! AWS IAM authentication for cross-account access
//!
//! Validates AWS credentials and maps IAM ARNs to catalog permissions.
//! Supports cross-account trust relationships similar to S3 bucket policies.

use aws_credential_types::Credentials;
use aws_sdk_sts::Client as StsClient;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;

/// AWS IAM authentication configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AwsIamConfig {
    /// Enable AWS IAM authentication
    #[serde(default)]
    pub enabled: bool,

    /// AWS region for STS calls
    #[serde(default = "default_region")]
    pub region: String,

    /// Role/ARN to permission mappings
    #[serde(default)]
    pub role_permissions: Vec<RolePermissionMapping>,

    /// Default permissions for authenticated but unmapped ARNs
    #[serde(default)]
    pub default_permissions: Vec<Permission>,

    /// Deny all unmapped ARNs (stricter security)
    #[serde(default)]
    pub deny_unmapped: bool,
}

fn default_region() -> String {
    "us-east-1".to_string()
}

impl Default for AwsIamConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            region: default_region(),
            role_permissions: vec![],
            default_permissions: vec![],
            deny_unmapped: true,
        }
    }
}

/// Maps an IAM ARN pattern to a set of permissions
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RolePermissionMapping {
    /// Name for this mapping (for logging/audit)
    pub name: String,

    /// ARN patterns to match (supports wildcards)
    /// Examples:
    /// - "arn:aws:iam::123456789012:role/DataEngineers"
    /// - "arn:aws:iam::123456789012:role/Analytics*"
    /// - "arn:aws:sts::*:assumed-role/PartnerAccess/*"
    pub arn_patterns: Vec<String>,

    /// Permissions granted to matching ARNs
    pub permissions: Vec<Permission>,

    /// Optional: restrict to specific namespaces
    #[serde(default)]
    pub allowed_namespaces: Vec<String>,

    /// Optional: restrict to specific tables
    #[serde(default)]
    pub allowed_tables: Vec<String>,
}

/// Catalog permissions - what actions a user can perform
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    // Read operations
    ListNamespaces,
    ListTables,
    GetTableMetadata,
    QueryTable,

    // Branch operations (WAP - Write-Audit-Publish)
    CreateBranch,
    DeleteBranch,
    ListBranches,
    QueryBranch,

    // Write operations (restricted)
    MergeToMain,
    FastForward,
    CherryPick,

    // Admin operations
    CreateTable,
    DropTable,
    CreateNamespace,
    DropNamespace,

    // Full access
    Admin,
}

impl Permission {
    /// Check if this permission grants access to an action
    pub fn allows(&self, action: &Permission) -> bool {
        match self {
            Permission::Admin => true, // Admin can do everything
            p => p == action,
        }
    }
}

/// Predefined permission sets for common roles
impl Permission {
    /// Read-only access: query tables and branches
    pub fn reader_permissions() -> Vec<Permission> {
        vec![
            Permission::ListNamespaces,
            Permission::ListTables,
            Permission::GetTableMetadata,
            Permission::QueryTable,
            Permission::ListBranches,
            Permission::QueryBranch,
        ]
    }

    /// Analyst access: read + create branches for experimentation
    pub fn analyst_permissions() -> Vec<Permission> {
        let mut perms = Self::reader_permissions();
        perms.extend(vec![
            Permission::CreateBranch,
            Permission::DeleteBranch, // Can delete their own branches
        ]);
        perms
    }

    /// Data engineer access: full branch workflow + merge
    pub fn engineer_permissions() -> Vec<Permission> {
        let mut perms = Self::analyst_permissions();
        perms.extend(vec![
            Permission::MergeToMain,
            Permission::FastForward,
            Permission::CherryPick,
        ]);
        perms
    }

    /// Full admin access
    pub fn admin_permissions() -> Vec<Permission> {
        vec![Permission::Admin]
    }
}

/// Authenticated AWS identity with resolved permissions
#[derive(Debug, Clone)]
pub struct AwsIdentity {
    /// The caller's ARN
    pub arn: String,

    /// AWS Account ID
    pub account_id: String,

    /// User ID (role session name for assumed roles)
    pub user_id: String,

    /// Resolved permissions based on role mappings
    pub permissions: Vec<Permission>,

    /// Allowed namespaces (empty = all allowed)
    pub allowed_namespaces: Vec<String>,

    /// Allowed tables (empty = all allowed)
    pub allowed_tables: Vec<String>,
}

impl AwsIdentity {
    /// Check if this identity has a specific permission
    pub fn has_permission(&self, action: &Permission) -> bool {
        self.permissions.iter().any(|p| p.allows(action))
    }

    /// Check if this identity can access a specific namespace
    pub fn can_access_namespace(&self, namespace: &str) -> bool {
        self.allowed_namespaces.is_empty()
            || self.allowed_namespaces.iter().any(|n| {
                n == "*" || n == namespace || (n.ends_with('*') && namespace.starts_with(&n[..n.len()-1]))
            })
    }

    /// Check if this identity can access a specific table
    pub fn can_access_table(&self, namespace: &str, table: &str) -> bool {
        if !self.can_access_namespace(namespace) {
            return false;
        }

        let full_table = format!("{}.{}", namespace, table);
        self.allowed_tables.is_empty()
            || self.allowed_tables.iter().any(|t| {
                t == "*" || t == &full_table || t == table
                    || (t.ends_with('*') && full_table.starts_with(&t[..t.len()-1]))
            })
    }
}

/// AWS IAM authenticator
pub struct AwsIamAuthenticator {
    config: AwsIamConfig,
    sts_client: StsClient,
}

impl AwsIamAuthenticator {
    /// Create a new authenticator
    pub async fn new(config: AwsIamConfig) -> anyhow::Result<Self> {
        let aws_config = aws_config::defaults(aws_config::BehaviorVersion::latest())
            .region(aws_config::Region::new(config.region.clone()))
            .load()
            .await;

        let sts_client = StsClient::new(&aws_config);

        Ok(Self { config, sts_client })
    }

    /// Validate AWS credentials and return the caller identity with permissions
    pub async fn validate_credentials(
        &self,
        access_key_id: &str,
        secret_access_key: &str,
        session_token: Option<&str>,
    ) -> Result<AwsIdentity, String> {
        // Create credentials from provided values
        let credentials = Credentials::new(
            access_key_id,
            secret_access_key,
            session_token.map(String::from),
            None,
            "penguin-auth",
        );

        // Create a new STS client with the provided credentials
        let aws_config = aws_config::defaults(aws_config::BehaviorVersion::latest())
            .region(aws_config::Region::new(self.config.region.clone()))
            .credentials_provider(credentials)
            .load()
            .await;

        let sts_client = StsClient::new(&aws_config);

        // Call GetCallerIdentity to validate credentials
        let identity = sts_client
            .get_caller_identity()
            .send()
            .await
            .map_err(|e| format!("STS GetCallerIdentity failed: {}", e))?;

        let arn = identity.arn().ok_or("No ARN in response")?.to_string();
        let account_id = identity.account().ok_or("No account in response")?.to_string();
        let user_id = identity.user_id().ok_or("No user_id in response")?.to_string();

        tracing::info!(
            arn = %arn,
            account = %account_id,
            "AWS identity validated"
        );

        // Resolve permissions based on ARN
        let (permissions, allowed_namespaces, allowed_tables) = self.resolve_permissions(&arn)?;

        Ok(AwsIdentity {
            arn,
            account_id,
            user_id,
            permissions,
            allowed_namespaces,
            allowed_tables,
        })
    }

    /// Resolve permissions for an ARN based on role mappings
    fn resolve_permissions(&self, arn: &str) -> Result<(Vec<Permission>, Vec<String>, Vec<String>), String> {
        for mapping in &self.config.role_permissions {
            if self.arn_matches_patterns(arn, &mapping.arn_patterns) {
                tracing::debug!(
                    arn = %arn,
                    mapping = %mapping.name,
                    "ARN matched permission mapping"
                );
                return Ok((
                    mapping.permissions.clone(),
                    mapping.allowed_namespaces.clone(),
                    mapping.allowed_tables.clone(),
                ));
            }
        }

        // No mapping found
        if self.config.deny_unmapped {
            tracing::warn!(arn = %arn, "Unmapped ARN denied access");
            Err(format!("ARN {} is not authorized", arn))
        } else {
            tracing::info!(arn = %arn, "Using default permissions for unmapped ARN");
            Ok((self.config.default_permissions.clone(), vec![], vec![]))
        }
    }

    /// Check if an ARN matches any of the patterns
    fn arn_matches_patterns(&self, arn: &str, patterns: &[String]) -> bool {
        patterns.iter().any(|pattern| self.arn_matches(arn, pattern))
    }

    /// Check if an ARN matches a pattern (supports wildcards)
    fn arn_matches(&self, arn: &str, pattern: &str) -> bool {
        if pattern == "*" {
            return true;
        }

        // Simple wildcard matching
        if pattern.contains('*') {
            let parts: Vec<&str> = pattern.split('*').collect();
            if parts.len() == 2 {
                let prefix = parts[0];
                let suffix = parts[1];
                return arn.starts_with(prefix) && arn.ends_with(suffix);
            }
            // Handle trailing wildcard
            if pattern.ends_with('*') {
                return arn.starts_with(&pattern[..pattern.len()-1]);
            }
        }

        arn == pattern
    }
}

/// Example configuration for common use cases
impl AwsIamConfig {
    /// Create a config for internal data engineering team
    pub fn internal_team_example(account_id: &str) -> Self {
        Self {
            enabled: true,
            region: "us-east-1".to_string(),
            role_permissions: vec![
                RolePermissionMapping {
                    name: "data-engineers".to_string(),
                    arn_patterns: vec![
                        format!("arn:aws:iam::{}:role/DataEngineer*", account_id),
                        format!("arn:aws:sts::{}:assumed-role/DataEngineer*/*", account_id),
                    ],
                    permissions: Permission::engineer_permissions(),
                    allowed_namespaces: vec![],
                    allowed_tables: vec![],
                },
                RolePermissionMapping {
                    name: "analysts".to_string(),
                    arn_patterns: vec![
                        format!("arn:aws:iam::{}:role/Analyst*", account_id),
                        format!("arn:aws:sts::{}:assumed-role/Analyst*/*", account_id),
                    ],
                    permissions: Permission::analyst_permissions(),
                    allowed_namespaces: vec![],
                    allowed_tables: vec![],
                },
            ],
            default_permissions: Permission::reader_permissions(),
            deny_unmapped: false,
        }
    }

    /// Create a config for external partner access
    pub fn partner_access_example(partner_account_id: &str, partner_name: &str) -> RolePermissionMapping {
        RolePermissionMapping {
            name: format!("partner-{}", partner_name),
            arn_patterns: vec![
                format!("arn:aws:iam::{}:role/PenguinAccess", partner_account_id),
                format!("arn:aws:sts::{}:assumed-role/PenguinAccess/*", partner_account_id),
            ],
            // Partners can query and branch, but NOT merge
            permissions: vec![
                Permission::ListNamespaces,
                Permission::ListTables,
                Permission::GetTableMetadata,
                Permission::QueryTable,
                Permission::ListBranches,
                Permission::QueryBranch,
                Permission::CreateBranch,
                // Note: NO MergeToMain, FastForward, or CherryPick
            ],
            // Restrict to specific namespaces
            allowed_namespaces: vec![
                format!("shared_{}", partner_name),
                "public".to_string(),
            ],
            allowed_tables: vec![],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_arn_matching() {
        let config = AwsIamConfig::default();
        let auth = AwsIamAuthenticator {
            config,
            sts_client: todo!(), // Would need mock
        };

        // Exact match
        assert!(auth.arn_matches(
            "arn:aws:iam::123456789012:role/DataEngineer",
            "arn:aws:iam::123456789012:role/DataEngineer"
        ));

        // Wildcard suffix
        assert!(auth.arn_matches(
            "arn:aws:iam::123456789012:role/DataEngineerProd",
            "arn:aws:iam::123456789012:role/DataEngineer*"
        ));

        // Wildcard in middle
        assert!(auth.arn_matches(
            "arn:aws:sts::123456789012:assumed-role/DataEngineer/session123",
            "arn:aws:sts::123456789012:assumed-role/DataEngineer/*"
        ));
    }

    #[test]
    fn test_permission_hierarchy() {
        let admin = Permission::Admin;
        assert!(admin.allows(&Permission::QueryTable));
        assert!(admin.allows(&Permission::MergeToMain));
        assert!(admin.allows(&Permission::CreateTable));

        let query = Permission::QueryTable;
        assert!(query.allows(&Permission::QueryTable));
        assert!(!query.allows(&Permission::MergeToMain));
    }

    #[test]
    fn test_namespace_access() {
        let identity = AwsIdentity {
            arn: "arn:aws:iam::123:role/Test".to_string(),
            account_id: "123".to_string(),
            user_id: "test".to_string(),
            permissions: vec![Permission::QueryTable],
            allowed_namespaces: vec!["shared_partner".to_string(), "public".to_string()],
            allowed_tables: vec![],
        };

        assert!(identity.can_access_namespace("shared_partner"));
        assert!(identity.can_access_namespace("public"));
        assert!(!identity.can_access_namespace("internal"));
    }

    #[test]
    fn test_predefined_permission_sets() {
        let reader = Permission::reader_permissions();
        assert!(reader.contains(&Permission::QueryTable));
        assert!(!reader.contains(&Permission::MergeToMain));

        let analyst = Permission::analyst_permissions();
        assert!(analyst.contains(&Permission::CreateBranch));
        assert!(!analyst.contains(&Permission::MergeToMain));

        let engineer = Permission::engineer_permissions();
        assert!(engineer.contains(&Permission::MergeToMain));
        assert!(engineer.contains(&Permission::CreateBranch));
    }
}

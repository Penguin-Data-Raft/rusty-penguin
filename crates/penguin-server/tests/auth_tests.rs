//! Integration tests for authentication middleware
//!
//! These tests verify the public API of AuthBuilder and auth providers.

use penguin_server::middleware::{
    AuthBuilder, Credentials, Permission, RoleTemplate, UserMapping,
};

// ============================================================================
// AuthBuilder Integration Tests
// ============================================================================

#[test]
fn test_auth_builder_defaults() {
    let auth = AuthBuilder::new().build();
    
    // By default, auth is enabled
    assert!(auth.is_enabled());
}

#[test]
fn test_auth_builder_disabled() {
    let auth = AuthBuilder::new()
        .enabled(false)
        .build();
    
    assert!(!auth.is_enabled());
}

#[test]
fn test_auth_builder_with_api_key() {
    let auth = AuthBuilder::new()
        .with_api_key("test-key-123", Some("test-key"))
        .with_admin("test-key")
        .build();
    
    assert!(auth.is_enabled());
}

#[test]
fn test_auth_builder_with_multiple_api_keys() {
    let auth = AuthBuilder::new()
        .with_api_key("admin-key", Some("admin"))
        .with_api_key("viewer-key", Some("viewer"))
        .with_admin("admin")
        .with_viewer("viewer", vec!["public".to_string()])
        .build();
    
    assert!(auth.is_enabled());
}

#[test]
fn test_auth_builder_role_mappings() {
    let auth = AuthBuilder::new()
        .with_api_key("key1", Some("admin"))
        .with_api_key("key2", Some("engineer"))
        .with_api_key("key3", Some("analyst"))
        .with_api_key("key4", Some("viewer"))
        .with_admin("admin")
        .with_engineer("engineer", vec![])
        .with_analyst("analyst", vec!["analytics".to_string()])
        .with_viewer("viewer", vec!["public".to_string()])
        .deny_unmapped(true)
        .build();
    
    assert!(auth.is_enabled());
}

#[test]
fn test_auth_builder_default_role() {
    let auth = AuthBuilder::new()
        .with_api_key("admin-key", Some("admin"))
        .with_admin("admin")
        .with_default_role(RoleTemplate::Viewer)
        .deny_unmapped(false)
        .build();
    
    assert!(auth.is_enabled());
}

#[test]
fn test_auth_builder_fluent_api() {
    // Verify the fluent API compiles and works
    let _auth = AuthBuilder::new()
        .enabled(true)
        .with_api_key("key1", Some("admin"))
        .with_api_key("key2", Some("viewer"))
        .with_admin("admin")
        .with_viewer("viewer", vec!["public".to_string()])
        .with_analyst("analyst-*", vec![])
        .with_engineer("engineer-*", vec![])
        .deny_unmapped(false)
        .with_default_role(RoleTemplate::Viewer)
        .build();
}

// ============================================================================
// Permission Tests
// ============================================================================

#[test]
fn test_permission_allows_self() {
    assert!(Permission::QueryTable.allows(&Permission::QueryTable));
    assert!(Permission::CreateBranch.allows(&Permission::CreateBranch));
    assert!(Permission::MergeToMain.allows(&Permission::MergeToMain));
}

#[test]
fn test_permission_admin_allows_all() {
    let admin = Permission::Admin;
    
    assert!(admin.allows(&Permission::ListNamespaces));
    assert!(admin.allows(&Permission::ListTables));
    assert!(admin.allows(&Permission::GetTableMetadata));
    assert!(admin.allows(&Permission::QueryTable));
    assert!(admin.allows(&Permission::CreateBranch));
    assert!(admin.allows(&Permission::DeleteBranch));
    assert!(admin.allows(&Permission::MergeToMain));
    assert!(admin.allows(&Permission::FastForward));
    assert!(admin.allows(&Permission::CherryPick));
    assert!(admin.allows(&Permission::CreateTable));
    assert!(admin.allows(&Permission::DropTable));
    assert!(admin.allows(&Permission::Admin));
}

#[test]
fn test_permission_non_admin_denies_others() {
    let query = Permission::QueryTable;
    
    assert!(query.allows(&Permission::QueryTable));
    assert!(!query.allows(&Permission::CreateBranch));
    assert!(!query.allows(&Permission::MergeToMain));
    assert!(!query.allows(&Permission::Admin));
}

// ============================================================================
// RoleTemplate Tests
// ============================================================================

#[test]
fn test_role_template_viewer_permissions() {
    let perms = RoleTemplate::Viewer.permissions();
    
    assert!(perms.contains(&Permission::ListNamespaces));
    assert!(perms.contains(&Permission::ListTables));
    assert!(perms.contains(&Permission::GetTableMetadata));
    assert!(perms.contains(&Permission::QueryTable));
    assert!(perms.contains(&Permission::ListBranches));
    assert!(perms.contains(&Permission::QueryBranch));
    
    // Viewer should NOT have write permissions
    assert!(!perms.contains(&Permission::CreateBranch));
    assert!(!perms.contains(&Permission::MergeToMain));
    assert!(!perms.contains(&Permission::CreateTable));
}

#[test]
fn test_role_template_analyst_permissions() {
    let perms = RoleTemplate::Analyst.permissions();
    
    // Analyst has viewer permissions
    assert!(perms.contains(&Permission::QueryTable));
    
    // Analyst can create/delete branches
    assert!(perms.contains(&Permission::CreateBranch));
    assert!(perms.contains(&Permission::DeleteBranch));
    
    // Analyst should NOT have merge permissions
    assert!(!perms.contains(&Permission::MergeToMain));
    assert!(!perms.contains(&Permission::FastForward));
}

#[test]
fn test_role_template_engineer_permissions() {
    let perms = RoleTemplate::Engineer.permissions();
    
    // Engineer has analyst permissions
    assert!(perms.contains(&Permission::QueryTable));
    assert!(perms.contains(&Permission::CreateBranch));
    
    // Engineer can merge
    assert!(perms.contains(&Permission::MergeToMain));
    assert!(perms.contains(&Permission::FastForward));
    assert!(perms.contains(&Permission::CherryPick));
    
    // Engineer should NOT have admin permissions
    assert!(!perms.contains(&Permission::CreateTable));
    assert!(!perms.contains(&Permission::DropTable));
}

#[test]
fn test_role_template_admin_permissions() {
    let perms = RoleTemplate::Admin.permissions();
    
    // Admin just gets the Admin permission which grants everything
    assert!(perms.contains(&Permission::Admin));
}

#[test]
fn test_role_template_custom() {
    let custom_perms = vec![
        Permission::ListNamespaces,
        Permission::QueryTable,
        Permission::CreateBranch,
    ];
    
    let perms = RoleTemplate::Custom(custom_perms.clone()).permissions();
    
    assert_eq!(perms, custom_perms);
}

// ============================================================================
// UserMapping Tests
// ============================================================================

#[test]
fn test_user_mapping_creation() {
    let mapping = UserMapping {
        identity_pattern: "admin@example.com".to_string(),
        role: RoleTemplate::Admin,
        allowed_namespaces: vec![],
        allowed_tables: vec![],
        description: Some("Admin user".to_string()),
    };
    
    assert_eq!(mapping.identity_pattern, "admin@example.com");
    assert!(matches!(mapping.role, RoleTemplate::Admin));
}

#[test]
fn test_user_mapping_with_namespace_restrictions() {
    let mapping = UserMapping {
        identity_pattern: "*@partner.com".to_string(),
        role: RoleTemplate::Viewer,
        allowed_namespaces: vec!["shared".to_string(), "public".to_string()],
        allowed_tables: vec![],
        description: Some("Partner access".to_string()),
    };
    
    assert_eq!(mapping.allowed_namespaces.len(), 2);
    assert!(mapping.allowed_namespaces.contains(&"shared".to_string()));
    assert!(mapping.allowed_namespaces.contains(&"public".to_string()));
}

// ============================================================================
// API Key Authentication Tests
// ============================================================================

#[tokio::test]
async fn test_api_key_authentication_success() {
    let auth = AuthBuilder::new()
        .with_api_key("secret-key-123", Some("test-user"))
        .with_admin("test-user")
        .build();
    
    let result = auth
        .authenticate_and_authorize("apikey", Credentials::ApiKey("secret-key-123".to_string()))
        .await;
    
    assert!(result.is_ok());
    let user = result.unwrap();
    assert_eq!(user.identity.id, "test-user");
    assert!(user.has_permission(&Permission::Admin));
}

#[tokio::test]
async fn test_api_key_authentication_failure() {
    let auth = AuthBuilder::new()
        .with_api_key("secret-key-123", Some("test-user"))
        .with_admin("test-user")
        .build();
    
    let result = auth
        .authenticate_and_authorize("apikey", Credentials::ApiKey("wrong-key".to_string()))
        .await;
    
    assert!(result.is_err());
}

#[tokio::test]
async fn test_api_key_with_viewer_role() {
    let auth = AuthBuilder::new()
        .with_api_key("viewer-key", Some("viewer-user"))
        .with_viewer("viewer-user", vec!["public".to_string()])
        .build();
    
    let result = auth
        .authenticate_and_authorize("apikey", Credentials::ApiKey("viewer-key".to_string()))
        .await;
    
    assert!(result.is_ok());
    let user = result.unwrap();
    
    // Viewer should have read permissions
    assert!(user.has_permission(&Permission::QueryTable));
    assert!(user.has_permission(&Permission::ListNamespaces));
    
    // Viewer should NOT have write permissions
    assert!(!user.has_permission(&Permission::CreateBranch));
    assert!(!user.has_permission(&Permission::MergeToMain));
}

#[tokio::test]
async fn test_api_key_with_analyst_role() {
    let auth = AuthBuilder::new()
        .with_api_key("analyst-key", Some("analyst-user"))
        .with_analyst("analyst-user", vec![])
        .build();
    
    let result = auth
        .authenticate_and_authorize("apikey", Credentials::ApiKey("analyst-key".to_string()))
        .await;
    
    assert!(result.is_ok());
    let user = result.unwrap();
    
    // Analyst can create branches
    assert!(user.has_permission(&Permission::CreateBranch));
    assert!(user.has_permission(&Permission::DeleteBranch));
    
    // Analyst cannot merge
    assert!(!user.has_permission(&Permission::MergeToMain));
}

#[tokio::test]
async fn test_api_key_with_engineer_role() {
    let auth = AuthBuilder::new()
        .with_api_key("engineer-key", Some("engineer-user"))
        .with_engineer("engineer-user", vec![])
        .build();
    
    let result = auth
        .authenticate_and_authorize("apikey", Credentials::ApiKey("engineer-key".to_string()))
        .await;
    
    assert!(result.is_ok());
    let user = result.unwrap();
    
    // Engineer can do everything except admin
    assert!(user.has_permission(&Permission::CreateBranch));
    assert!(user.has_permission(&Permission::MergeToMain));
    assert!(user.has_permission(&Permission::FastForward));
    
    // Engineer cannot create tables
    assert!(!user.has_permission(&Permission::CreateTable));
}

// ============================================================================
// Namespace Access Tests
// ============================================================================

#[tokio::test]
async fn test_namespace_access_unrestricted() {
    let auth = AuthBuilder::new()
        .with_api_key("admin-key", Some("admin"))
        .with_admin("admin")
        .build();
    
    let result = auth
        .authenticate_and_authorize("apikey", Credentials::ApiKey("admin-key".to_string()))
        .await;
    
    let user = result.unwrap();
    
    // Admin has unrestricted access
    assert!(user.can_access_namespace("any_namespace"));
    assert!(user.can_access_namespace("internal"));
    assert!(user.can_access_namespace("production"));
}

#[tokio::test]
async fn test_namespace_access_restricted() {
    let auth = AuthBuilder::new()
        .with_api_key("partner-key", Some("partner"))
        .with_viewer("partner", vec!["shared".to_string(), "public".to_string()])
        .build();
    
    let result = auth
        .authenticate_and_authorize("apikey", Credentials::ApiKey("partner-key".to_string()))
        .await;
    
    let user = result.unwrap();
    
    // Partner can access allowed namespaces
    assert!(user.can_access_namespace("shared"));
    assert!(user.can_access_namespace("public"));
    
    // Partner cannot access internal namespaces
    assert!(!user.can_access_namespace("internal"));
    assert!(!user.can_access_namespace("production"));
}

// ============================================================================
// Unmapped User Tests
// ============================================================================

#[tokio::test]
async fn test_unmapped_user_denied() {
    let auth = AuthBuilder::new()
        .with_api_key("known-key", Some("known-user"))
        .with_api_key("unknown-key", Some("unknown-user"))
        .with_admin("known-user")
        .deny_unmapped(true)
        .build();
    
    // Known user succeeds
    let result = auth
        .authenticate_and_authorize("apikey", Credentials::ApiKey("known-key".to_string()))
        .await;
    assert!(result.is_ok());
    
    // Unknown user (authenticated but not authorized) fails
    let result = auth
        .authenticate_and_authorize("apikey", Credentials::ApiKey("unknown-key".to_string()))
        .await;
    assert!(result.is_err());
}

#[tokio::test]
async fn test_unmapped_user_with_default_role() {
    let auth = AuthBuilder::new()
        .with_api_key("admin-key", Some("admin"))
        .with_api_key("random-key", Some("random-user"))
        .with_admin("admin")
        .with_default_role(RoleTemplate::Viewer)
        .deny_unmapped(false)
        .build();
    
    // Admin gets admin role
    let result = auth
        .authenticate_and_authorize("apikey", Credentials::ApiKey("admin-key".to_string()))
        .await;
    assert!(result.is_ok());
    assert!(result.unwrap().has_permission(&Permission::Admin));
    
    // Unmapped user gets default viewer role
    let result = auth
        .authenticate_and_authorize("apikey", Credentials::ApiKey("random-key".to_string()))
        .await;
    assert!(result.is_ok());
    let user = result.unwrap();
    assert!(user.has_permission(&Permission::QueryTable));
    assert!(!user.has_permission(&Permission::CreateBranch));
}

// ============================================================================
// Anonymous User Tests
// ============================================================================

#[test]
fn test_anonymous_user_when_disabled() {
    let auth = AuthBuilder::new()
        .enabled(false)
        .build();
    
    let anon = auth.anonymous_user();
    
    // Anonymous user gets full access when auth is disabled
    assert!(anon.has_permission(&Permission::Admin));
}

// ============================================================================
// Auth Type Handling Tests
// ============================================================================

#[tokio::test]
async fn test_auth_type_apikey_variations() {
    let auth = AuthBuilder::new()
        .with_api_key("test-key", Some("test-user"))
        .with_admin("test-user")
        .build();
    
    // All these should work
    let variations = vec!["apikey", "api-key", "x-api-key"];
    
    for auth_type in variations {
        let result = auth
            .authenticate_and_authorize(auth_type, Credentials::ApiKey("test-key".to_string()))
            .await;
        assert!(result.is_ok(), "Auth type '{}' should work", auth_type);
    }
}

#[tokio::test]
async fn test_unsupported_auth_type() {
    let auth = AuthBuilder::new()
        .with_api_key("test-key", Some("test-user"))
        .with_admin("test-user")
        .build();
    
    // Unsupported auth type should fail
    let result = auth
        .authenticate_and_authorize("unknown-type", Credentials::ApiKey("test-key".to_string()))
        .await;
    
    assert!(result.is_err());
}

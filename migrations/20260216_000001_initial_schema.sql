-- Initial Penguin schema
-- Roles table for RBAC
CREATE TABLE IF NOT EXISTS penguin_roles (
    id UUID PRIMARY KEY,
    name VARCHAR(255) UNIQUE NOT NULL,
    description TEXT,
    permissions TEXT[] NOT NULL DEFAULT '{}',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- Role assignments (user -> role with optional scope)
CREATE TABLE IF NOT EXISTS penguin_role_assignments (
    id UUID PRIMARY KEY,
    user_id VARCHAR(255) NOT NULL,
    role_id UUID NOT NULL REFERENCES penguin_roles(id) ON DELETE CASCADE,
    scope VARCHAR(512) NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    created_by VARCHAR(255),
    expires_at TIMESTAMPTZ,
    UNIQUE(user_id, role_id, scope)
);

-- Indexes for role assignments
CREATE INDEX IF NOT EXISTS idx_role_assignments_user 
ON penguin_role_assignments(user_id);

CREATE INDEX IF NOT EXISTS idx_role_assignments_expires 
ON penguin_role_assignments(expires_at) 
WHERE expires_at IS NOT NULL;

-- API keys table
CREATE TABLE IF NOT EXISTS penguin_api_keys (
    id UUID PRIMARY KEY,
    name VARCHAR(255) NOT NULL,
    description TEXT,
    
    -- Key (stored as hash, prefix stored for lookup)
    key_prefix VARCHAR(12) NOT NULL,
    key_hash VARCHAR(255) NOT NULL,
    
    -- Owner (who created this key)
    owner_id VARCHAR(255) NOT NULL,
    service_account BOOLEAN DEFAULT false,
    
    -- Scope (optional namespace/table restriction)
    scope VARCHAR(512),
    
    -- Metadata
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    last_used_at TIMESTAMPTZ,
    expires_at TIMESTAMPTZ,
    revoked_at TIMESTAMPTZ,
    revoked_by VARCHAR(255),
    
    -- Usage tracking
    use_count BIGINT DEFAULT 0
);

-- API key to roles junction table (many-to-many)
CREATE TABLE IF NOT EXISTS penguin_api_key_roles (
    api_key_id UUID NOT NULL REFERENCES penguin_api_keys(id) ON DELETE CASCADE,
    role_id UUID NOT NULL REFERENCES penguin_roles(id) ON DELETE CASCADE,
    PRIMARY KEY (api_key_id, role_id)
);

-- Indexes for API keys
CREATE INDEX IF NOT EXISTS idx_api_keys_prefix 
ON penguin_api_keys(key_prefix);

CREATE INDEX IF NOT EXISTS idx_api_keys_owner 
ON penguin_api_keys(owner_id);

CREATE INDEX IF NOT EXISTS idx_api_key_roles_key
ON penguin_api_key_roles(api_key_id);

-- Audit log table
CREATE TABLE IF NOT EXISTS penguin_audit_log (
    id UUID PRIMARY KEY,
    timestamp TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    
    -- Who
    user_id VARCHAR(255),
    user_name VARCHAR(255),
    source_ip VARCHAR(45),
    user_agent TEXT,
    
    -- What
    action VARCHAR(100) NOT NULL,
    resource_type VARCHAR(50),
    resource_id VARCHAR(255),
    
    -- Details
    details JSONB,
    
    -- Outcome
    success BOOLEAN NOT NULL DEFAULT true,
    error_message TEXT,
    
    -- Request context
    request_id VARCHAR(64),
    duration_ms INTEGER
);

-- Indexes for audit log
CREATE INDEX IF NOT EXISTS idx_audit_log_timestamp 
ON penguin_audit_log(timestamp DESC);

CREATE INDEX IF NOT EXISTS idx_audit_log_user 
ON penguin_audit_log(user_id);

CREATE INDEX IF NOT EXISTS idx_audit_log_action 
ON penguin_audit_log(action);

CREATE INDEX IF NOT EXISTS idx_audit_log_resource 
ON penguin_audit_log(resource_type, resource_id);

-- Seed built-in roles (3 roles with hierarchical branch deletion)
-- Admin: Full access - can delete any branch including main
-- Data Engineer: Can delete any branch except main, can merge to main
-- Analyst: Can only delete their OWN branches (ownership enforced in code)
INSERT INTO penguin_roles (id, name, description, permissions) VALUES
    (gen_random_uuid(), 'admin', 'Full system administrator - can delete any branch including main', 
     ARRAY['admin', 'merge_to_main', 'create_branch', 'delete_branch', 'query', 
           'list_namespaces', 'list_tables', 'get_table_metadata', 'query_table',
           'list_branches', 'query_branch', 'fast_forward', 'cherry_pick',
           'create_table', 'drop_table', 'create_namespace', 'drop_namespace']),
    (gen_random_uuid(), 'data_engineer', 'Data engineer - can delete analyst branches, merge to main',
     ARRAY['merge_to_main', 'create_branch', 'delete_branch', 'query',
           'list_namespaces', 'list_tables', 'get_table_metadata', 'query_table',
           'list_branches', 'query_branch', 'fast_forward', 'cherry_pick']),
    (gen_random_uuid(), 'analyst', 'Analyst - read access, can create branches, can only delete own branches',
     ARRAY['create_branch', 'delete_branch', 'query',
           'list_namespaces', 'list_tables', 'get_table_metadata', 'query_table',
           'list_branches', 'query_branch'])
ON CONFLICT (name) DO UPDATE SET
    description = EXCLUDED.description,
    permissions = EXCLUDED.permissions,
    updated_at = NOW();

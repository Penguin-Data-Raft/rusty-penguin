// API Types for Penguin Admin UI

export interface Namespace {
  namespace: string[];
}

export interface Table {
  namespace: string[];
  name: string;
}

export interface Branch {
  name: string;
  ref_type: 'branch';
  snapshot_id: number | null;
  created_at?: string;
  parent_ref?: string;
}

export interface Tag {
  name: string;
  ref_type: 'tag';
  snapshot_id: number;
  created_at?: string;
}

export type Ref = Branch | Tag;

export interface ApiKey {
  key: string;
  name: string;
  role?: string;
}

export interface User {
  pattern: string;
  role: 'admin' | 'engineer' | 'analyst' | 'reader';
}

export interface ServerHealth {
  service: string;
  status: string;
  version: string;
}

export interface CatalogStats {
  namespaces: number;
  tables: number;
  branches: number;
  tags: number;
}

// ============================================================================
// Admin API Types - Users, Roles, API Keys
// ============================================================================

/** Admin dashboard statistics */
export interface AdminStats {
  total_users: number;
  total_roles: number;
  total_api_keys: number;
  active_api_keys: number;
}

/** Permission information */
export interface PermissionInfo {
  name: string;
  category: string;
  description: string;
}

/** Role definition */
export interface Role {
  id: string;
  name: string;
  description: string | null;
  permissions: string[];
  created_at: string;
  updated_at: string;
  is_builtin: boolean;
}

/** User's role assignment */
export interface UserRoleAssignment {
  id: string;
  role_name: string;
  role_id: string;
  scope: string | null;
  created_at: string;
  created_by: string | null;
  expires_at: string | null;
}

/** User with their role assignments */
export interface UserWithRoles {
  user_id: string;
  roles: UserRoleAssignment[];
}

/** API key in list (no secret) */
export interface ApiKeyListItem {
  id: string;
  name: string;
  description: string | null;
  key_prefix: string;
  owner_id: string;
  role_ids: string[];
  role_names: string[];
  scope: string | null;
  created_at: string;
  last_used_at: string | null;
  expires_at: string | null;
  is_revoked: boolean;
  use_count: number;
}

/** Response after creating an API key (includes secret) */
export interface CreateApiKeyResponse {
  id: string;
  name: string;
  key: string;
  key_prefix: string;
  expires_at: string | null;
}

/** Response after rotating an API key */
export interface RotateApiKeyResponse {
  id: string;
  key: string;
  key_prefix: string;
  old_key_expires_at: string | null;
}

// Request types

export interface AssignRoleRequest {
  user_id: string;
  role_name: string;
  scope?: string;
  expires_in_days?: number;
}

export interface RevokeRoleRequest {
  user_id: string;
  role_name: string;
  scope?: string;
}

export interface CreateRoleRequest {
  name: string;
  description?: string;
  permissions: string[];
}

export interface CreateApiKeyRequest {
  name: string;
  description?: string;
  role_ids: string[];
  scope?: string;
  expires_in_days?: number;
}

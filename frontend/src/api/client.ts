import axios, { type AxiosInstance } from 'axios';
import type { 
  Namespace, Table, Branch, Tag, ServerHealth,
  Role, UserWithRoles, UserRoleAssignment, ApiKeyListItem,
  CreateApiKeyResponse, RotateApiKeyResponse, AdminStats, PermissionInfo,
  AssignRoleRequest, RevokeRoleRequest, CreateRoleRequest, CreateApiKeyRequest
} from '@/types';

class PenguinApi {
  private client: AxiosInstance;

  constructor() {
    this.client = axios.create({
      baseURL: import.meta.env.VITE_API_URL || 'http://localhost:8080',
      headers: {
        'Content-Type': 'application/json',
      },
    });
  }

  setApiKey(apiKey: string) {
    this.client.defaults.headers.common['Authorization'] = `ApiKey ${apiKey}`;
  }

  clearApiKey() {
    delete this.client.defaults.headers.common['Authorization'];
  }

  // Health
  async getHealth(): Promise<ServerHealth> {
    const { data } = await this.client.get('/health');
    return data;
  }

  // Namespaces
  async listNamespaces(): Promise<string[][]> {
    const { data } = await this.client.get('/api/v1/namespaces');
    return data.namespaces || [];
  }

  async createNamespace(namespace: string[]): Promise<Namespace> {
    const { data } = await this.client.post('/api/v1/namespaces', { namespace });
    return data;
  }

  async deleteNamespace(namespace: string[]): Promise<void> {
    const ns = namespace.join('%1F');
    await this.client.delete(`/api/v1/namespaces/${ns}`);
  }

  // Tables
  async listTables(namespace: string[]): Promise<Table[]> {
    const ns = namespace.join('%1F');
    const { data } = await this.client.get(`/api/v1/namespaces/${ns}/tables`);
    return data.identifiers || [];
  }

  async getTable(namespace: string[], table: string): Promise<any> {
    const ns = namespace.join('%1F');
    const { data } = await this.client.get(`/api/v1/namespaces/${ns}/tables/${table}`);
    return data;
  }

  // Branches & Tags (via refs endpoint)
  async listRefs(namespace: string[], table: string): Promise<{ branches: Branch[], tags: Tag[] }> {
    const ns = namespace.join('%1F');
    const { data } = await this.client.get(`/api/v1/namespaces/${ns}/tables/${table}/refs`);
    const refs = data.refs || [];
    return {
      branches: refs.filter((r: any) => r.type === 'branch'),
      tags: refs.filter((r: any) => r.type === 'tag'),
    };
  }

  async listBranches(namespace: string[], table: string): Promise<Branch[]> {
    const { branches } = await this.listRefs(namespace, table);
    return branches;
  }

  async createBranch(namespace: string[], table: string, branchName: string, fromRef?: string): Promise<Branch> {
    const ns = namespace.join('%1F');
    const body = fromRef ? { from_ref: fromRef } : {};
    const { data } = await this.client.post(
      `/api/v1/namespaces/${ns}/tables/${table}/branches/${branchName}`,
      body
    );
    return data;
  }

  async deleteBranch(namespace: string[], table: string, branchName: string): Promise<void> {
    const ns = namespace.join('%1F');
    await this.client.delete(`/api/v1/namespaces/${ns}/tables/${table}/branches/${branchName}`);
  }

  async mergeBranch(namespace: string[], table: string, branchName: string, into: string = 'main'): Promise<any> {
    const ns = namespace.join('%1F');
    const { data } = await this.client.post(
      `/api/v1/namespaces/${ns}/tables/${table}/branches/${branchName}/merge`,
      { into }
    );
    return data;
  }

  // Tags
  async listTags(namespace: string[], table: string): Promise<Tag[]> {
    const { tags } = await this.listRefs(namespace, table);
    return tags;
  }

  async createTag(namespace: string[], table: string, tagName: string, snapshotId?: number): Promise<Tag> {
    const ns = namespace.join('%1F');
    const body = snapshotId ? { snapshot_id: snapshotId } : {};
    const { data } = await this.client.post(
      `/api/v1/namespaces/${ns}/tables/${table}/tags/${tagName}`,
      body
    );
    return data;
  }

  async deleteTag(namespace: string[], table: string, tagName: string): Promise<void> {
    const ns = namespace.join('%1F');
    await this.client.delete(`/api/v1/namespaces/${ns}/tables/${table}/tags/${tagName}`);
  }

  // ============================================================================
  // Admin API - Users, Roles, API Keys
  // ============================================================================

  // Stats
  async getAdminStats(): Promise<AdminStats> {
    const { data } = await this.client.get('/api/v1/admin/stats');
    return data;
  }

  // Permissions
  async listPermissions(): Promise<PermissionInfo[]> {
    const { data } = await this.client.get('/api/v1/admin/permissions');
    return data;
  }

  // Roles
  async listRoles(): Promise<Role[]> {
    const { data } = await this.client.get('/api/v1/admin/roles');
    return data;
  }

  async getRole(roleId: string): Promise<Role> {
    const { data } = await this.client.get(`/api/v1/admin/roles/${roleId}`);
    return data;
  }

  async createRole(request: CreateRoleRequest): Promise<Role> {
    const { data } = await this.client.post('/api/v1/admin/roles', request);
    return data;
  }

  async updateRole(roleId: string, request: Partial<CreateRoleRequest>): Promise<Role> {
    const { data } = await this.client.put(`/api/v1/admin/roles/${roleId}`, request);
    return data;
  }

  async deleteRole(roleId: string): Promise<void> {
    await this.client.delete(`/api/v1/admin/roles/${roleId}`);
  }

  // Users & Role Assignments
  async listUsers(params?: { role?: string; page?: number; page_size?: number }): Promise<UserWithRoles[]> {
    const { data } = await this.client.get('/api/v1/admin/users', { params });
    return data;
  }

  async getUser(userId: string): Promise<UserWithRoles> {
    const { data } = await this.client.get(`/api/v1/admin/users/${encodeURIComponent(userId)}`);
    return data;
  }

  async assignRole(request: AssignRoleRequest): Promise<UserRoleAssignment> {
    const { data } = await this.client.post('/api/v1/admin/users/assign', request);
    return data;
  }

  async revokeRole(request: RevokeRoleRequest): Promise<void> {
    await this.client.post('/api/v1/admin/users/revoke', request);
  }

  // API Keys
  async listApiKeys(): Promise<ApiKeyListItem[]> {
    const { data } = await this.client.get('/api/v1/admin/api-keys');
    return data;
  }

  async getApiKey(keyId: string): Promise<ApiKeyListItem> {
    const { data } = await this.client.get(`/api/v1/admin/api-keys/${keyId}`);
    return data;
  }

  async createApiKey(request: CreateApiKeyRequest): Promise<CreateApiKeyResponse> {
    const { data } = await this.client.post('/api/v1/admin/api-keys', request);
    return data;
  }

  async revokeApiKey(keyId: string): Promise<void> {
    await this.client.delete(`/api/v1/admin/api-keys/${keyId}`);
  }

  async rotateApiKey(keyId: string, gracePeriodHours?: number): Promise<RotateApiKeyResponse> {
    const { data } = await this.client.post(`/api/v1/admin/api-keys/${keyId}/rotate`, {
      grace_period_hours: gracePeriodHours,
    });
    return data;
  }
}

export const api = new PenguinApi();
export default api;

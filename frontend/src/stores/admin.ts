import { defineStore } from 'pinia';
import { ref, computed } from 'vue';
import api from '@/api/client';
import type {
  Role,
  UserWithRoles,
  ApiKeyListItem,
  AdminStats,
  PermissionInfo,
  CreateApiKeyResponse,
  AssignRoleRequest,
  CreateRoleRequest,
  CreateApiKeyRequest,
} from '@/types';

export const useAdminStore = defineStore('admin', () => {
  // State
  const roles = ref<Role[]>([]);
  const users = ref<UserWithRoles[]>([]);
  const apiKeys = ref<ApiKeyListItem[]>([]);
  const permissions = ref<PermissionInfo[]>([]);
  const stats = ref<AdminStats | null>(null);
  
  const loading = ref({
    roles: false,
    users: false,
    apiKeys: false,
    permissions: false,
    stats: false,
  });

  const error = ref<string | null>(null);

  // Computed
  const builtinRoles = computed(() => roles.value.filter(r => r.is_builtin));
  const customRoles = computed(() => roles.value.filter(r => !r.is_builtin));
  const activeApiKeys = computed(() => apiKeys.value.filter(k => !k.is_revoked));
  
  const permissionsByCategory = computed(() => {
    const grouped: Record<string, PermissionInfo[]> = {};
    for (const perm of permissions.value) {
      if (!grouped[perm.category]) {
        grouped[perm.category] = [];
      }
      grouped[perm.category]!.push(perm);
    }
    return grouped;
  });

  // Actions - Fetch
  async function fetchStats() {
    loading.value.stats = true;
    error.value = null;
    try {
      stats.value = await api.getAdminStats();
    } catch (e: any) {
      error.value = e.response?.data?.error || e.message;
    } finally {
      loading.value.stats = false;
    }
  }

  async function fetchPermissions() {
    loading.value.permissions = true;
    error.value = null;
    try {
      permissions.value = await api.listPermissions();
    } catch (e: any) {
      error.value = e.response?.data?.error || e.message;
    } finally {
      loading.value.permissions = false;
    }
  }

  async function fetchRoles() {
    loading.value.roles = true;
    error.value = null;
    try {
      roles.value = await api.listRoles();
    } catch (e: any) {
      error.value = e.response?.data?.error || e.message;
    } finally {
      loading.value.roles = false;
    }
  }

  async function fetchUsers(params?: { role?: string }) {
    loading.value.users = true;
    error.value = null;
    try {
      users.value = await api.listUsers(params);
    } catch (e: any) {
      error.value = e.response?.data?.error || e.message;
    } finally {
      loading.value.users = false;
    }
  }

  async function fetchApiKeys() {
    loading.value.apiKeys = true;
    error.value = null;
    try {
      apiKeys.value = await api.listApiKeys();
    } catch (e: any) {
      error.value = e.response?.data?.error || e.message;
    } finally {
      loading.value.apiKeys = false;
    }
  }

  // Actions - Roles
  async function createRole(request: CreateRoleRequest): Promise<Role | null> {
    error.value = null;
    try {
      const role = await api.createRole(request);
      roles.value.push(role);
      return role;
    } catch (e: any) {
      error.value = e.response?.data?.error || e.message;
      return null;
    }
  }

  async function deleteRole(roleId: string): Promise<boolean> {
    error.value = null;
    try {
      await api.deleteRole(roleId);
      roles.value = roles.value.filter(r => r.id !== roleId);
      return true;
    } catch (e: any) {
      error.value = e.response?.data?.error || e.message;
      return false;
    }
  }

  // Actions - User Role Assignments
  async function assignRole(request: AssignRoleRequest): Promise<boolean> {
    error.value = null;
    try {
      await api.assignRole(request);
      // Refresh users to get updated assignments
      await fetchUsers();
      return true;
    } catch (e: any) {
      error.value = e.response?.data?.error || e.message;
      return false;
    }
  }

  async function revokeRole(userId: string, roleName: string, scope?: string): Promise<boolean> {
    error.value = null;
    try {
      await api.revokeRole({ user_id: userId, role_name: roleName, scope });
      // Refresh users to get updated assignments
      await fetchUsers();
      return true;
    } catch (e: any) {
      error.value = e.response?.data?.error || e.message;
      return false;
    }
  }

  // Actions - API Keys
  async function createApiKey(request: CreateApiKeyRequest): Promise<CreateApiKeyResponse | null> {
    error.value = null;
    try {
      const response = await api.createApiKey(request);
      // Refresh to get the new key in the list
      await fetchApiKeys();
      return response;
    } catch (e: any) {
      error.value = e.response?.data?.error || e.message;
      return null;
    }
  }

  async function revokeApiKey(keyId: string): Promise<boolean> {
    error.value = null;
    try {
      await api.revokeApiKey(keyId);
      // Refresh to update status
      await fetchApiKeys();
      return true;
    } catch (e: any) {
      error.value = e.response?.data?.error || e.message;
      return false;
    }
  }

  async function rotateApiKey(keyId: string, gracePeriodHours?: number): Promise<string | null> {
    error.value = null;
    try {
      const response = await api.rotateApiKey(keyId, gracePeriodHours);
      // Refresh to update the key info
      await fetchApiKeys();
      return response.key;
    } catch (e: any) {
      error.value = e.response?.data?.error || e.message;
      return null;
    }
  }

  // Initialize
  async function initialize() {
    await Promise.all([
      fetchStats(),
      fetchPermissions(),
      fetchRoles(),
      fetchUsers(),
      fetchApiKeys(),
    ]);
  }

  return {
    // State
    roles,
    users,
    apiKeys,
    permissions,
    stats,
    loading,
    error,
    
    // Computed
    builtinRoles,
    customRoles,
    activeApiKeys,
    permissionsByCategory,
    
    // Actions
    fetchStats,
    fetchPermissions,
    fetchRoles,
    fetchUsers,
    fetchApiKeys,
    createRole,
    deleteRole,
    assignRole,
    revokeRole,
    createApiKey,
    revokeApiKey,
    rotateApiKey,
    initialize,
  };
});

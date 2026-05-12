<template>
  <div>
    <h1 class="text-2xl font-bold text-gray-800 mb-6">Users & Access Management</h1>

    <!-- Stats Cards -->
    <div class="grid grid-cols-1 md:grid-cols-4 gap-4 mb-6">
      <div class="bg-white rounded-lg shadow p-4">
        <div class="text-sm text-gray-500">Total Roles</div>
        <div class="text-2xl font-bold text-gray-800">{{ adminStore.stats?.total_roles ?? '-' }}</div>
      </div>
      <div class="bg-white rounded-lg shadow p-4">
        <div class="text-sm text-gray-500">Users with Roles</div>
        <div class="text-2xl font-bold text-gray-800">{{ adminStore.stats?.total_users ?? '-' }}</div>
      </div>
      <div class="bg-white rounded-lg shadow p-4">
        <div class="text-sm text-gray-500">API Keys</div>
        <div class="text-2xl font-bold text-gray-800">{{ adminStore.stats?.total_api_keys ?? '-' }}</div>
      </div>
      <div class="bg-white rounded-lg shadow p-4">
        <div class="text-sm text-gray-500">Active Keys</div>
        <div class="text-2xl font-bold text-green-600">{{ adminStore.stats?.active_api_keys ?? '-' }}</div>
      </div>
    </div>

    <!-- Tabs -->
    <div class="bg-white rounded-lg shadow mb-6">
      <div class="border-b">
        <nav class="flex -mb-px">
          <button
            v-for="tab in tabs"
            :key="tab.id"
            @click="activeTab = tab.id"
            :class="[
              'px-6 py-3 text-sm font-medium border-b-2 transition-colors',
              activeTab === tab.id
                ? 'border-blue-500 text-blue-600'
                : 'border-transparent text-gray-500 hover:text-gray-700 hover:border-gray-300'
            ]"
          >
            {{ tab.icon }} {{ tab.label }}
          </button>
        </nav>
      </div>

      <!-- Roles Tab -->
      <div v-if="activeTab === 'roles'" class="p-6">
        <div class="flex justify-between items-center mb-4">
          <h2 class="text-lg font-semibold text-gray-800">Roles</h2>
          <button
            @click="showCreateRoleModal = true"
            class="px-4 py-2 bg-blue-600 text-white rounded-lg hover:bg-blue-700 text-sm"
          >
            + Create Role
          </button>
        </div>

        <div v-if="adminStore.loading.roles" class="text-center py-8 text-gray-500">
          Loading roles...
        </div>
        <div v-else class="space-y-3">
          <div
            v-for="role in adminStore.roles"
            :key="role.id"
            class="border rounded-lg p-4 hover:bg-gray-50"
          >
            <div class="flex items-center justify-between mb-2">
              <div class="flex items-center gap-2">
                <span class="font-medium text-gray-800">{{ role.name }}</span>
                <span
                  v-if="role.is_builtin"
                  class="px-2 py-0.5 bg-gray-100 text-gray-600 text-xs rounded"
                >
                  Built-in
                </span>
              </div>
              <div class="flex items-center gap-2">
                <span class="text-sm text-gray-500">
                  {{ role.permissions.length }} permissions
                </span>
                <button
                  v-if="!role.is_builtin"
                  @click="handleDeleteRole(role.id)"
                  class="text-red-500 hover:text-red-700 text-sm"
                >
                  Delete
                </button>
              </div>
            </div>
            <p class="text-sm text-gray-500 mb-2">{{ role.description }}</p>
            <div class="flex flex-wrap gap-1">
              <span
                v-for="perm in role.permissions.slice(0, 8)"
                :key="perm"
                class="px-2 py-0.5 bg-blue-50 text-blue-700 text-xs rounded"
              >
                {{ perm }}
              </span>
              <span
                v-if="role.permissions.length > 8"
                class="px-2 py-0.5 bg-gray-100 text-gray-600 text-xs rounded"
              >
                +{{ role.permissions.length - 8 }} more
              </span>
            </div>
          </div>
        </div>
      </div>

      <!-- Users Tab -->
      <div v-if="activeTab === 'users'" class="p-6">
        <div class="flex justify-between items-center mb-4">
          <h2 class="text-lg font-semibold text-gray-800">User Role Assignments</h2>
          <button
            @click="showAssignRoleModal = true"
            class="px-4 py-2 bg-blue-600 text-white rounded-lg hover:bg-blue-700 text-sm"
          >
            + Assign Role
          </button>
        </div>

        <div v-if="adminStore.loading.users" class="text-center py-8 text-gray-500">
          Loading users...
        </div>
        <div v-else-if="adminStore.users.length === 0" class="text-center py-8">
          <p class="text-gray-500 mb-4">No user role assignments yet.</p>
          <button
            @click="showAssignRoleModal = true"
            class="px-4 py-2 bg-blue-600 text-white rounded-lg hover:bg-blue-700 text-sm"
          >
            Assign First Role
          </button>
        </div>
        <div v-else class="space-y-3">
          <div
            v-for="user in adminStore.users"
            :key="user.user_id"
            class="border rounded-lg p-4"
          >
            <div class="font-medium text-gray-800 mb-2">{{ user.user_id }}</div>
            <div class="space-y-2">
              <div
                v-for="assignment in user.roles"
                :key="assignment.id"
                class="flex items-center justify-between bg-gray-50 rounded p-2"
              >
                <div class="flex items-center gap-2">
                  <span class="px-2 py-1 bg-blue-100 text-blue-700 text-sm rounded">
                    {{ assignment.role_name }}
                  </span>
                  <span v-if="assignment.scope" class="text-xs text-gray-500">
                    Scope: {{ assignment.scope }}
                  </span>
                  <span v-if="assignment.expires_at" class="text-xs text-orange-500">
                    Expires: {{ formatDate(assignment.expires_at) }}
                  </span>
                </div>
                <button
                  @click="handleRevokeRole(user.user_id, assignment.role_name, assignment.scope)"
                  class="text-red-500 hover:text-red-700 text-sm"
                >
                  Revoke
                </button>
              </div>
            </div>
          </div>
        </div>
      </div>

      <!-- API Keys Tab -->
      <div v-if="activeTab === 'api-keys'" class="p-6">
        <div class="flex justify-between items-center mb-4">
          <h2 class="text-lg font-semibold text-gray-800">API Keys</h2>
          <button
            @click="showCreateKeyModal = true"
            class="px-4 py-2 bg-blue-600 text-white rounded-lg hover:bg-blue-700 text-sm"
          >
            + Create API Key
          </button>
        </div>

        <div v-if="adminStore.loading.apiKeys" class="text-center py-8 text-gray-500">
          Loading API keys...
        </div>
        <div v-else-if="adminStore.apiKeys.length === 0" class="text-center py-8">
          <p class="text-gray-500 mb-4">No API keys created yet.</p>
          <button
            @click="showCreateKeyModal = true"
            class="px-4 py-2 bg-blue-600 text-white rounded-lg hover:bg-blue-700 text-sm"
          >
            Create First API Key
          </button>
        </div>
        <div v-else class="overflow-x-auto">
          <table class="w-full text-sm">
            <thead class="bg-gray-50">
              <tr>
                <th class="px-4 py-3 text-left font-medium text-gray-600">Name</th>
                <th class="px-4 py-3 text-left font-medium text-gray-600">Key Prefix</th>
                <th class="px-4 py-3 text-left font-medium text-gray-600">Role</th>
                <th class="px-4 py-3 text-left font-medium text-gray-600">Owner</th>
                <th class="px-4 py-3 text-left font-medium text-gray-600">Status</th>
                <th class="px-4 py-3 text-left font-medium text-gray-600">Last Used</th>
                <th class="px-4 py-3 text-left font-medium text-gray-600">Actions</th>
              </tr>
            </thead>
            <tbody class="divide-y">
              <tr v-for="key in adminStore.apiKeys" :key="key.id" class="hover:bg-gray-50">
                <td class="px-4 py-3">
                  <div class="font-medium text-gray-800">{{ key.name }}</div>
                  <div v-if="key.description" class="text-xs text-gray-500">{{ key.description }}</div>
                </td>
                <td class="px-4 py-3 font-mono text-gray-600">{{ key.key_prefix }}...</td>
                <td class="px-4 py-3">
                  <div v-if="key.role_names && key.role_names.length > 0" class="flex flex-wrap gap-1">
                    <span 
                      v-for="roleName in key.role_names" 
                      :key="roleName"
                      class="px-2 py-1 bg-blue-100 text-blue-700 text-xs rounded"
                    >
                      {{ roleName }}
                    </span>
                  </div>
                  <span v-else class="text-gray-400">—</span>
                </td>
                <td class="px-4 py-3 text-gray-600">{{ key.owner_id }}</td>
                <td class="px-4 py-3">
                  <span
                    :class="[
                      'px-2 py-1 text-xs rounded',
                      key.is_revoked
                        ? 'bg-red-100 text-red-700'
                        : 'bg-green-100 text-green-700'
                    ]"
                  >
                    {{ key.is_revoked ? 'Revoked' : 'Active' }}
                  </span>
                </td>
                <td class="px-4 py-3 text-gray-500">
                  {{ key.last_used_at ? formatDate(key.last_used_at) : 'Never' }}
                </td>
                <td class="px-4 py-3">
                  <div v-if="!key.is_revoked" class="flex gap-2">
                    <button
                      @click="handleRotateKey(key.id)"
                      class="text-blue-500 hover:text-blue-700"
                    >
                      Rotate
                    </button>
                    <button
                      @click="handleRevokeKey(key.id)"
                      class="text-red-500 hover:text-red-700"
                    >
                      Revoke
                    </button>
                  </div>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </div>

      <!-- Current Session Tab -->
      <div v-if="activeTab === 'session'" class="p-6">
        <h2 class="text-lg font-semibold text-gray-800 mb-4">Current Session</h2>
        <div class="grid grid-cols-2 gap-4">
          <div>
            <label class="text-sm text-gray-500">User Name</label>
            <p class="font-medium text-gray-800">{{ authStore.userName || 'Anonymous' }}</p>
          </div>
          <div>
            <label class="text-sm text-gray-500">API Key</label>
            <p class="font-medium text-gray-800 font-mono">{{ maskedKey }}</p>
          </div>
        </div>
      </div>
    </div>

    <!-- Error Alert -->
    <div
      v-if="adminStore.error"
      class="fixed bottom-4 right-4 bg-red-100 border border-red-300 text-red-700 px-4 py-3 rounded-lg shadow-lg"
    >
      <div class="flex items-center gap-2">
        <span>⚠️</span>
        <span>{{ adminStore.error }}</span>
        <button @click="adminStore.error = null" class="ml-2 text-red-500 hover:text-red-700">
          ✕
        </button>
      </div>
    </div>

    <!-- Create Role Modal -->
    <div
      v-if="showCreateRoleModal"
      class="fixed inset-0 bg-black bg-opacity-50 flex items-center justify-center z-50"
      @click.self="showCreateRoleModal = false"
    >
      <div class="bg-white rounded-lg shadow-xl w-full max-w-lg p-6">
        <h3 class="text-lg font-semibold text-gray-800 mb-4">Create Custom Role</h3>
        <form @submit.prevent="handleCreateRole">
          <div class="space-y-4">
            <div>
              <label class="block text-sm font-medium text-gray-700 mb-1">Role Name</label>
              <input
                v-model="newRole.name"
                type="text"
                required
                class="w-full px-3 py-2 border rounded-lg focus:ring-2 focus:ring-blue-500 focus:border-blue-500"
                placeholder="e.g., data_scientist"
              />
            </div>
            <div>
              <label class="block text-sm font-medium text-gray-700 mb-1">Description</label>
              <input
                v-model="newRole.description"
                type="text"
                class="w-full px-3 py-2 border rounded-lg focus:ring-2 focus:ring-blue-500 focus:border-blue-500"
                placeholder="What this role is for"
              />
            </div>
            <div>
              <label class="block text-sm font-medium text-gray-700 mb-2">Permissions</label>
              <div class="max-h-48 overflow-y-auto border rounded-lg p-3 space-y-2">
                <div v-for="(perms, category) in adminStore.permissionsByCategory" :key="category">
                  <div class="text-xs font-medium text-gray-500 mb-1">{{ category }}</div>
                  <div class="flex flex-wrap gap-1">
                    <label
                      v-for="perm in perms"
                      :key="perm.name"
                      class="inline-flex items-center gap-1 px-2 py-1 bg-gray-50 rounded cursor-pointer hover:bg-blue-50"
                    >
                      <input
                        type="checkbox"
                        :value="perm.name"
                        v-model="newRole.permissions"
                        class="rounded text-blue-600"
                      />
                      <span class="text-xs">{{ perm.name.split(':')[1] }}</span>
                    </label>
                  </div>
                </div>
              </div>
            </div>
          </div>
          <div class="flex justify-end gap-3 mt-6">
            <button
              type="button"
              @click="showCreateRoleModal = false"
              class="px-4 py-2 text-gray-600 hover:text-gray-800"
            >
              Cancel
            </button>
            <button
              type="submit"
              class="px-4 py-2 bg-blue-600 text-white rounded-lg hover:bg-blue-700"
            >
              Create Role
            </button>
          </div>
        </form>
      </div>
    </div>

    <!-- Assign Role Modal -->
    <div
      v-if="showAssignRoleModal"
      class="fixed inset-0 bg-black bg-opacity-50 flex items-center justify-center z-50"
      @click.self="showAssignRoleModal = false"
    >
      <div class="bg-white rounded-lg shadow-xl w-full max-w-lg p-6">
        <h3 class="text-lg font-semibold text-gray-800 mb-4">Assign Role to User</h3>
        <form @submit.prevent="handleAssignRole">
          <div class="space-y-4">
            <div>
              <label class="block text-sm font-medium text-gray-700 mb-1">User ID</label>
              <input
                v-model="roleAssignment.user_id"
                type="text"
                required
                class="w-full px-3 py-2 border rounded-lg focus:ring-2 focus:ring-blue-500 focus:border-blue-500"
                placeholder="user@example.com or OIDC sub claim"
              />
            </div>
            <div>
              <label class="block text-sm font-medium text-gray-700 mb-1">Role</label>
              <select
                v-model="roleAssignment.role_name"
                required
                class="w-full px-3 py-2 border rounded-lg focus:ring-2 focus:ring-blue-500 focus:border-blue-500"
              >
                <option value="">Select a role</option>
                <option v-for="role in adminStore.roles" :key="role.id" :value="role.name">
                  {{ role.name }}
                </option>
              </select>
            </div>
            <div>
              <label class="block text-sm font-medium text-gray-700 mb-1">
                Scope (optional)
              </label>
              <input
                v-model="roleAssignment.scope"
                type="text"
                class="w-full px-3 py-2 border rounded-lg focus:ring-2 focus:ring-blue-500 focus:border-blue-500"
                placeholder="e.g., namespace:analytics/*"
              />
              <p class="text-xs text-gray-500 mt-1">
                Restrict this role to specific resources using glob patterns
              </p>
            </div>
            <div>
              <label class="block text-sm font-medium text-gray-700 mb-1">
                Expires in (days, optional)
              </label>
              <input
                v-model.number="roleAssignment.expires_in_days"
                type="number"
                min="1"
                class="w-full px-3 py-2 border rounded-lg focus:ring-2 focus:ring-blue-500 focus:border-blue-500"
                placeholder="Leave empty for no expiration"
              />
            </div>
          </div>
          <div class="flex justify-end gap-3 mt-6">
            <button
              type="button"
              @click="showAssignRoleModal = false"
              class="px-4 py-2 text-gray-600 hover:text-gray-800"
            >
              Cancel
            </button>
            <button
              type="submit"
              class="px-4 py-2 bg-blue-600 text-white rounded-lg hover:bg-blue-700"
            >
              Assign Role
            </button>
          </div>
        </form>
      </div>
    </div>

    <!-- Create API Key Modal -->
    <div
      v-if="showCreateKeyModal"
      class="fixed inset-0 bg-black bg-opacity-50 flex items-center justify-center z-50"
      @click.self="showCreateKeyModal = false"
    >
      <div class="bg-white rounded-lg shadow-xl w-full max-w-lg p-6">
        <h3 class="text-lg font-semibold text-gray-800 mb-4">Create API Key</h3>
        <form @submit.prevent="handleCreateApiKey">
          <div class="space-y-4">
            <div>
              <label class="block text-sm font-medium text-gray-700 mb-1">Name</label>
              <input
                v-model="newApiKey.name"
                type="text"
                required
                class="w-full px-3 py-2 border rounded-lg focus:ring-2 focus:ring-blue-500 focus:border-blue-500"
                placeholder="e.g., CI Pipeline Key"
              />
            </div>
            <div>
              <label class="block text-sm font-medium text-gray-700 mb-1">Description</label>
              <input
                v-model="newApiKey.description"
                type="text"
                class="w-full px-3 py-2 border rounded-lg focus:ring-2 focus:ring-blue-500 focus:border-blue-500"
                placeholder="What this key is used for"
              />
            </div>
            <div>
              <label class="block text-sm font-medium text-gray-700 mb-1">Roles (select multiple)</label>
              <div class="space-y-2 max-h-48 overflow-y-auto border rounded-lg p-3">
                <label
                  v-for="role in adminStore.roles"
                  :key="role.id"
                  class="flex items-center gap-2 cursor-pointer hover:bg-gray-50 p-1 rounded"
                >
                  <input
                    type="checkbox"
                    :value="role.id"
                    v-model="newApiKey.role_ids"
                    class="rounded border-gray-300 text-blue-600 focus:ring-blue-500"
                  />
                  <span class="font-medium">{{ role.name }}</span>
                  <span class="text-xs text-gray-500">{{ role.description }}</span>
                </label>
              </div>
              <p class="text-xs text-gray-500 mt-1">
                The API key will have permissions from all selected roles combined.
              </p>
            </div>
            <div>
              <label class="block text-sm font-medium text-gray-700 mb-1">
                Expires in (days)
              </label>
              <input
                v-model.number="newApiKey.expires_in_days"
                type="number"
                min="1"
                class="w-full px-3 py-2 border rounded-lg focus:ring-2 focus:ring-blue-500 focus:border-blue-500"
                placeholder="Leave empty for no expiration"
              />
            </div>
          </div>
          <div class="flex justify-end gap-3 mt-6">
            <button
              type="button"
              @click="showCreateKeyModal = false"
              class="px-4 py-2 text-gray-600 hover:text-gray-800"
            >
              Cancel
            </button>
            <button
              type="submit"
              class="px-4 py-2 bg-blue-600 text-white rounded-lg hover:bg-blue-700"
            >
              Create Key
            </button>
          </div>
        </form>
      </div>
    </div>

    <!-- New Key Display Modal -->
    <div
      v-if="newKeySecret"
      class="fixed inset-0 bg-black bg-opacity-50 flex items-center justify-center z-50"
    >
      <div class="bg-white rounded-lg shadow-xl w-full max-w-lg p-6">
        <h3 class="text-lg font-semibold text-gray-800 mb-2">🔑 API Key Created</h3>
        <p class="text-sm text-red-600 mb-4">
          Copy this key now. You won't be able to see it again!
        </p>
        <div class="bg-gray-100 rounded-lg p-4 font-mono text-sm break-all mb-4">
          {{ newKeySecret }}
        </div>
        <div class="flex justify-between items-center">
          <button
            @click="copyToClipboard(newKeySecret)"
            class="px-4 py-2 bg-gray-200 text-gray-700 rounded-lg hover:bg-gray-300"
          >
            📋 Copy to Clipboard
          </button>
          <button
            @click="newKeySecret = null"
            class="px-4 py-2 bg-blue-600 text-white rounded-lg hover:bg-blue-700"
          >
            Done
          </button>
        </div>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { ref, computed, onMounted } from 'vue';
import { useAuthStore } from '@/stores/auth';
import { useAdminStore } from '@/stores/admin';

const authStore = useAuthStore();
const adminStore = useAdminStore();

// Tabs
const tabs = [
  { id: 'roles', label: 'Roles', icon: '🛡️' },
  { id: 'users', label: 'Users', icon: '👥' },
  { id: 'api-keys', label: 'API Keys', icon: '🔑' },
  { id: 'session', label: 'Session', icon: '🔐' },
];
const activeTab = ref('roles');

// Modals
const showCreateRoleModal = ref(false);
const showAssignRoleModal = ref(false);
const showCreateKeyModal = ref(false);
const newKeySecret = ref<string | null>(null);

// Form state
const newRole = ref({
  name: '',
  description: '',
  permissions: [] as string[],
});

const roleAssignment = ref({
  user_id: '',
  role_name: '',
  scope: '',
  expires_in_days: undefined as number | undefined,
});

const newApiKey = ref({
  name: '',
  description: '',
  role_ids: [] as string[],
  expires_in_days: undefined as number | undefined,
});

// Computed
const maskedKey = computed(() => {
  const key = authStore.apiKey;
  if (!key) return '***';
  if (key.length <= 8) return '***';
  return key.slice(0, 4) + '...' + key.slice(-4);
});

// Handlers
async function handleCreateRole() {
  const result = await adminStore.createRole({
    name: newRole.value.name,
    description: newRole.value.description || undefined,
    permissions: newRole.value.permissions,
  });
  if (result) {
    showCreateRoleModal.value = false;
    newRole.value = { name: '', description: '', permissions: [] };
  }
}

async function handleDeleteRole(roleId: string) {
  if (confirm('Are you sure you want to delete this role?')) {
    await adminStore.deleteRole(roleId);
  }
}

async function handleAssignRole() {
  const result = await adminStore.assignRole({
    user_id: roleAssignment.value.user_id,
    role_name: roleAssignment.value.role_name,
    scope: roleAssignment.value.scope || undefined,
    expires_in_days: roleAssignment.value.expires_in_days,
  });
  if (result) {
    showAssignRoleModal.value = false;
    roleAssignment.value = { user_id: '', role_name: '', scope: '', expires_in_days: undefined };
  }
}

async function handleRevokeRole(userId: string, roleName: string, scope: string | null) {
  if (confirm(`Revoke role "${roleName}" from user "${userId}"?`)) {
    await adminStore.revokeRole(userId, roleName, scope ?? undefined);
  }
}

async function handleCreateApiKey() {
  const result = await adminStore.createApiKey({
    name: newApiKey.value.name,
    description: newApiKey.value.description || undefined,
    role_ids: newApiKey.value.role_ids,
    expires_in_days: newApiKey.value.expires_in_days,
  });
  if (result) {
    newKeySecret.value = result.key;
    showCreateKeyModal.value = false;
    newApiKey.value = { name: '', description: '', role_ids: [], expires_in_days: undefined };
  }
}

async function handleRevokeKey(keyId: string) {
  if (confirm('Are you sure you want to revoke this API key? This cannot be undone.')) {
    await adminStore.revokeApiKey(keyId);
  }
}

async function handleRotateKey(keyId: string) {
  if (confirm('Rotate this API key? The old key will be immediately invalidated.')) {
    const newKey = await adminStore.rotateApiKey(keyId);
    if (newKey) {
      newKeySecret.value = newKey;
    }
  }
}

function formatDate(dateStr: string): string {
  return new Date(dateStr).toLocaleDateString('en-US', {
    month: 'short',
    day: 'numeric',
    year: 'numeric',
  });
}

function copyToClipboard(text: string) {
  navigator.clipboard.writeText(text);
}

// Initialize
onMounted(() => {
  adminStore.initialize();
});
</script>

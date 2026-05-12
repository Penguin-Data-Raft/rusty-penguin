<template>
  <div>
    <div class="flex items-center justify-between mb-6">
      <h1 class="text-2xl font-bold text-gray-800">Namespaces</h1>
      <button
        @click="showCreateModal = true"
        class="px-4 py-2 bg-penguin-600 text-white rounded-md hover:bg-penguin-700 transition-colors"
      >
        + Create Namespace
      </button>
    </div>

    <!-- Error Alert -->
    <div v-if="error" class="bg-red-50 border border-red-200 text-red-700 px-4 py-3 rounded mb-4">
      {{ error }}
    </div>

    <!-- Namespaces Table -->
    <div class="bg-white rounded-lg shadow overflow-hidden">
      <table class="min-w-full divide-y divide-gray-200">
        <thead class="bg-gray-50">
          <tr>
            <th class="px-6 py-3 text-left text-xs font-medium text-gray-500 uppercase tracking-wider">
              Namespace
            </th>
            <th class="px-6 py-3 text-right text-xs font-medium text-gray-500 uppercase tracking-wider">
              Actions
            </th>
          </tr>
        </thead>
        <tbody class="bg-white divide-y divide-gray-200">
          <tr v-if="loading">
            <td colspan="2" class="px-6 py-4 text-center text-gray-500">Loading...</td>
          </tr>
          <tr v-else-if="namespaces.length === 0">
            <td colspan="2" class="px-6 py-4 text-center text-gray-500">No namespaces found</td>
          </tr>
          <tr v-for="ns in namespaces" :key="ns.join('.')" class="hover:bg-gray-50">
            <td class="px-6 py-4 whitespace-nowrap">
              <router-link
                :to="`/namespaces/${ns.join('.')}/tables`"
                class="text-penguin-600 hover:text-penguin-800 font-medium"
              >
                {{ ns.join('.') }}
              </router-link>
            </td>
            <td class="px-6 py-4 whitespace-nowrap text-right">
              <button
                @click="handleDelete(ns)"
                class="text-red-600 hover:text-red-800"
              >
                Delete
              </button>
            </td>
          </tr>
        </tbody>
      </table>
    </div>

    <!-- Create Modal -->
    <div v-if="showCreateModal" class="fixed inset-0 bg-black bg-opacity-50 flex items-center justify-center z-50">
      <div class="bg-white rounded-lg shadow-xl p-6 w-full max-w-md">
        <h2 class="text-xl font-bold text-gray-800 mb-4">Create Namespace</h2>
        <form @submit.prevent="handleCreate">
          <div class="mb-4">
            <label class="block text-sm font-medium text-gray-700 mb-1">Namespace Name</label>
            <input
              v-model="newNamespace"
              type="text"
              required
              class="w-full px-3 py-2 border border-gray-300 rounded-md focus:outline-none focus:ring-penguin-500 focus:border-penguin-500"
              placeholder="my_namespace"
            />
            <p class="mt-1 text-sm text-gray-500">Use dots for nested namespaces: parent.child</p>
          </div>
          <div class="flex justify-end space-x-3">
            <button
              type="button"
              @click="showCreateModal = false"
              class="px-4 py-2 border border-gray-300 rounded-md hover:bg-gray-50"
            >
              Cancel
            </button>
            <button
              type="submit"
              class="px-4 py-2 bg-penguin-600 text-white rounded-md hover:bg-penguin-700"
            >
              Create
            </button>
          </div>
        </form>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { ref, onMounted } from 'vue';
import { useCatalogStore } from '@/stores/catalog';
import { storeToRefs } from 'pinia';

const catalogStore = useCatalogStore();
const { namespaces, loading, error } = storeToRefs(catalogStore);

const showCreateModal = ref(false);
const newNamespace = ref('');

onMounted(() => {
  catalogStore.fetchNamespaces();
});

async function handleCreate() {
  const parts = newNamespace.value.split('.');
  try {
    await catalogStore.createNamespace(parts);
    showCreateModal.value = false;
    newNamespace.value = '';
  } catch (e) {
    // Error is handled in store
  }
}

async function handleDelete(ns: string[]) {
  if (confirm(`Delete namespace "${ns.join('.')}"?`)) {
    await catalogStore.deleteNamespace(ns);
  }
}
</script>

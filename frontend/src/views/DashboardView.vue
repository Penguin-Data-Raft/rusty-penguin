<template>
  <div>
    <h1 class="text-2xl font-bold text-gray-800 mb-6">Dashboard</h1>

    <!-- Health Status -->
    <div class="grid grid-cols-1 md:grid-cols-4 gap-4 mb-8">
      <div class="bg-white rounded-lg shadow p-6">
        <div class="flex items-center">
          <div class="p-3 rounded-full bg-green-100 text-green-600">
            <svg class="w-6 h-6" fill="none" stroke="currentColor" viewBox="0 0 24 24">
              <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M5 13l4 4L19 7" />
            </svg>
          </div>
          <div class="ml-4">
            <p class="text-sm text-gray-500">Status</p>
            <p class="text-lg font-semibold text-gray-800">{{ health?.status || 'Loading...' }}</p>
          </div>
        </div>
      </div>

      <div class="bg-white rounded-lg shadow p-6">
        <div class="flex items-center">
          <div class="p-3 rounded-full bg-penguin-100 text-penguin-600">
            <svg class="w-6 h-6" fill="none" stroke="currentColor" viewBox="0 0 24 24">
              <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M19 11H5m14 0a2 2 0 012 2v6a2 2 0 01-2 2H5a2 2 0 01-2-2v-6a2 2 0 012-2m14 0V9a2 2 0 00-2-2M5 11V9a2 2 0 012-2m0 0V5a2 2 0 012-2h6a2 2 0 012 2v2M7 7h10" />
            </svg>
          </div>
          <div class="ml-4">
            <p class="text-sm text-gray-500">Namespaces</p>
            <p class="text-lg font-semibold text-gray-800">{{ namespaces.length }}</p>
          </div>
        </div>
      </div>

      <div class="bg-white rounded-lg shadow p-6">
        <div class="flex items-center">
          <div class="p-3 rounded-full bg-purple-100 text-purple-600">
            <svg class="w-6 h-6" fill="none" stroke="currentColor" viewBox="0 0 24 24">
              <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M4 7v10c0 2.21 3.582 4 8 4s8-1.79 8-4V7M4 7c0 2.21 3.582 4 8 4s8-1.79 8-4M4 7c0-2.21 3.582-4 8-4s8 1.79 8 4" />
            </svg>
          </div>
          <div class="ml-4">
            <p class="text-sm text-gray-500">Version</p>
            <p class="text-lg font-semibold text-gray-800">{{ health?.version || '...' }}</p>
          </div>
        </div>
      </div>

      <div class="bg-white rounded-lg shadow p-6">
        <div class="flex items-center">
          <div class="p-3 rounded-full bg-yellow-100 text-yellow-600">
            <svg class="w-6 h-6" fill="none" stroke="currentColor" viewBox="0 0 24 24">
              <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M12 8v4l3 3m6-3a9 9 0 11-18 0 9 9 0 0118 0z" />
            </svg>
          </div>
          <div class="ml-4">
            <p class="text-sm text-gray-500">Service</p>
            <p class="text-lg font-semibold text-gray-800">{{ health?.service || '...' }}</p>
          </div>
        </div>
      </div>
    </div>

    <!-- Quick Actions -->
    <div class="bg-white rounded-lg shadow p-6 mb-8">
      <h2 class="text-lg font-semibold text-gray-800 mb-4">Quick Actions</h2>
      <div class="flex flex-wrap gap-3">
        <router-link
          to="/namespaces"
          class="px-4 py-2 bg-penguin-600 text-white rounded-md hover:bg-penguin-700 transition-colors"
        >
          Manage Namespaces
        </router-link>
        <router-link
          to="/users"
          class="px-4 py-2 bg-gray-600 text-white rounded-md hover:bg-gray-700 transition-colors"
        >
          Manage Users
        </router-link>
      </div>
    </div>

    <!-- Namespaces List -->
    <div class="bg-white rounded-lg shadow">
      <div class="p-6 border-b">
        <h2 class="text-lg font-semibold text-gray-800">Namespaces</h2>
      </div>
      <div class="divide-y">
        <div v-if="loading" class="p-6 text-center text-gray-500">
          Loading...
        </div>
        <div v-else-if="namespaces.length === 0" class="p-6 text-center text-gray-500">
          No namespaces found. Create one to get started.
        </div>
        <router-link
          v-for="ns in namespaces"
          :key="ns.join('.')"
          :to="`/namespaces/${ns.join('.')}/tables`"
          class="block p-4 hover:bg-gray-50 transition-colors"
        >
          <div class="flex items-center justify-between">
            <span class="font-medium text-gray-800">{{ ns.join('.') }}</span>
            <svg class="w-5 h-5 text-gray-400" fill="none" stroke="currentColor" viewBox="0 0 24 24">
              <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M9 5l7 7-7 7" />
            </svg>
          </div>
        </router-link>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { onMounted } from 'vue';
import { useCatalogStore } from '@/stores/catalog';
import { storeToRefs } from 'pinia';

const catalogStore = useCatalogStore();
const { health, namespaces, loading } = storeToRefs(catalogStore);

onMounted(() => {
  catalogStore.fetchHealth();
  catalogStore.fetchNamespaces();
});
</script>

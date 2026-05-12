<template>
  <div class="min-h-screen flex flex-col">
    <!-- Header -->
    <header class="bg-penguin-700 text-white shadow-lg">
      <div class="max-w-7xl mx-auto px-4 py-4 flex items-center justify-between">
        <div class="flex items-center space-x-4">
          <h1 class="text-xl font-bold">🐧 Penguin Admin</h1>
          <nav class="hidden md:flex space-x-4">
            <router-link 
              to="/" 
              class="px-3 py-2 rounded-md hover:bg-penguin-600 transition-colors"
              :class="{ 'bg-penguin-800': $route.name === 'dashboard' }"
            >
              Dashboard
            </router-link>
            <router-link 
              to="/namespaces" 
              class="px-3 py-2 rounded-md hover:bg-penguin-600 transition-colors"
              :class="{ 'bg-penguin-800': $route.path.startsWith('/namespaces') }"
            >
              Namespaces
            </router-link>
            <router-link 
              to="/users" 
              class="px-3 py-2 rounded-md hover:bg-penguin-600 transition-colors"
              :class="{ 'bg-penguin-800': $route.name === 'users' }"
            >
              Users
            </router-link>
          </nav>
        </div>
        <div class="flex items-center space-x-4">
          <span class="text-sm text-penguin-200">{{ authStore.userName }}</span>
          <button 
            @click="logout" 
            class="px-3 py-1 bg-penguin-600 hover:bg-penguin-500 rounded text-sm transition-colors"
          >
            Logout
          </button>
        </div>
      </div>
    </header>

    <!-- Main Content -->
    <main class="flex-1 max-w-7xl mx-auto w-full px-4 py-6">
      <router-view />
    </main>

    <!-- Footer -->
    <footer class="bg-gray-100 border-t py-4 text-center text-sm text-gray-500">
      Penguin Iceberg Catalog v{{ health?.version || '...' }}
    </footer>
  </div>
</template>

<script setup lang="ts">
import { onMounted } from 'vue';
import { useRouter } from 'vue-router';
import { useAuthStore } from '@/stores/auth';
import { useCatalogStore } from '@/stores/catalog';
import { storeToRefs } from 'pinia';

const router = useRouter();
const authStore = useAuthStore();
const catalogStore = useCatalogStore();
const { health } = storeToRefs(catalogStore);

onMounted(() => {
  catalogStore.fetchHealth();
});

function logout() {
  authStore.logout();
  router.push('/login');
}
</script>

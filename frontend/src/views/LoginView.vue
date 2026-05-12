<template>
  <div class="min-h-screen flex items-center justify-center bg-gradient-to-br from-penguin-600 to-penguin-900">
    <div class="bg-white p-8 rounded-lg shadow-xl w-full max-w-md">
      <div class="text-center mb-8">
        <h1 class="text-3xl font-bold text-gray-800">🐧 Penguin Admin</h1>
        <p class="text-gray-500 mt-2">Sign in with your API key</p>
      </div>

      <form @submit.prevent="handleLogin" class="space-y-6">
        <div>
          <label for="name" class="block text-sm font-medium text-gray-700">Name</label>
          <input
            id="name"
            v-model="name"
            type="text"
            required
            class="mt-1 block w-full px-3 py-2 border border-gray-300 rounded-md shadow-sm focus:outline-none focus:ring-penguin-500 focus:border-penguin-500"
            placeholder="Your name"
          />
        </div>

        <div>
          <label for="apiKey" class="block text-sm font-medium text-gray-700">API Key</label>
          <input
            id="apiKey"
            v-model="apiKey"
            type="password"
            required
            class="mt-1 block w-full px-3 py-2 border border-gray-300 rounded-md shadow-sm focus:outline-none focus:ring-penguin-500 focus:border-penguin-500"
            placeholder="dev-admin-key"
          />
        </div>

        <div v-if="error" class="text-red-600 text-sm bg-red-50 p-3 rounded">
          {{ error }}
        </div>

        <button
          type="submit"
          :disabled="loading"
          class="w-full py-2 px-4 bg-penguin-600 hover:bg-penguin-700 text-white font-medium rounded-md transition-colors disabled:opacity-50"
        >
          {{ loading ? 'Signing in...' : 'Sign In' }}
        </button>
      </form>

      <div class="mt-6 text-center text-sm text-gray-500">
        <p>Demo keys: <code class="bg-gray-100 px-1 rounded">dev-admin-key</code></p>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { ref } from 'vue';
import { useRouter } from 'vue-router';
import { useAuthStore } from '@/stores/auth';
import api from '@/api/client';

const router = useRouter();
const authStore = useAuthStore();

const name = ref('');
const apiKey = ref('');
const loading = ref(false);
const error = ref('');

async function handleLogin() {
  loading.value = true;
  error.value = '';
  
  try {
    // Test the API key by making a request
    api.setApiKey(apiKey.value);
    await api.getHealth();
    
    // If successful, save credentials
    authStore.login(apiKey.value, name.value);
    router.push('/');
  } catch (e: any) {
    error.value = e.response?.data?.error || 'Invalid API key';
    api.clearApiKey();
  } finally {
    loading.value = false;
  }
}
</script>

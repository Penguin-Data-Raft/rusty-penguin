import { defineStore } from 'pinia';
import { ref, computed } from 'vue';
import api from '@/api/client';

export const useAuthStore = defineStore('auth', () => {
  const apiKey = ref<string | null>(localStorage.getItem('penguin_api_key'));
  const userName = ref<string | null>(localStorage.getItem('penguin_user_name'));

  const isAuthenticated = computed(() => !!apiKey.value);

  function login(key: string, name: string) {
    apiKey.value = key;
    userName.value = name;
    localStorage.setItem('penguin_api_key', key);
    localStorage.setItem('penguin_user_name', name);
    api.setApiKey(key);
  }

  function logout() {
    apiKey.value = null;
    userName.value = null;
    localStorage.removeItem('penguin_api_key');
    localStorage.removeItem('penguin_user_name');
    api.clearApiKey();
  }

  // Initialize API client with stored key
  if (apiKey.value) {
    api.setApiKey(apiKey.value);
  }

  return {
    apiKey,
    userName,
    isAuthenticated,
    login,
    logout,
  };
});

<template>
  <div>
    <!-- Breadcrumb -->
    <nav class="mb-4 text-sm">
      <router-link to="/namespaces" class="text-penguin-600 hover:text-penguin-800">Namespaces</router-link>
      <span class="mx-2 text-gray-400">/</span>
      <span class="text-gray-600">{{ namespace }}</span>
    </nav>

    <div class="flex items-center justify-between mb-6">
      <h1 class="text-2xl font-bold text-gray-800">Tables in {{ namespace }}</h1>
    </div>

    <!-- Tables List -->
    <div class="bg-white rounded-lg shadow overflow-hidden">
      <table class="min-w-full divide-y divide-gray-200">
        <thead class="bg-gray-50">
          <tr>
            <th class="px-6 py-3 text-left text-xs font-medium text-gray-500 uppercase tracking-wider">
              Table Name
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
          <tr v-else-if="tableList.length === 0">
            <td colspan="2" class="px-6 py-4 text-center text-gray-500">
              No tables found in this namespace
            </td>
          </tr>
          <tr v-for="table in tableList" :key="table.name" class="hover:bg-gray-50">
            <td class="px-6 py-4 whitespace-nowrap">
              <span class="font-medium text-gray-800">{{ table.name }}</span>
            </td>
            <td class="px-6 py-4 whitespace-nowrap text-right">
              <router-link
                :to="`/namespaces/${namespace}/tables/${table.name}/branches`"
                class="text-penguin-600 hover:text-penguin-800 mr-4"
              >
                Branches
              </router-link>
            </td>
          </tr>
        </tbody>
      </table>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted } from 'vue';
import { useRoute } from 'vue-router';
import { useCatalogStore } from '@/stores/catalog';
import { storeToRefs } from 'pinia';

const route = useRoute();
const catalogStore = useCatalogStore();
const { tables, loading } = storeToRefs(catalogStore);

const namespace = computed(() => route.params.namespace as string);
const namespaceArray = computed(() => namespace.value.split('.'));

const tableList = computed(() => {
  return tables.value.get(namespace.value) || [];
});

onMounted(() => {
  catalogStore.fetchTables(namespaceArray.value);
});
</script>

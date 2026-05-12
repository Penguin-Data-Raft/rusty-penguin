<template>
  <div>
    <!-- Breadcrumb -->
    <nav class="mb-4 text-sm">
      <router-link to="/namespaces" class="text-penguin-600 hover:text-penguin-800">Namespaces</router-link>
      <span class="mx-2 text-gray-400">/</span>
      <router-link :to="`/namespaces/${namespace}/tables`" class="text-penguin-600 hover:text-penguin-800">{{ namespace }}</router-link>
      <span class="mx-2 text-gray-400">/</span>
      <span class="text-gray-600">{{ table }}</span>
    </nav>

    <div class="flex items-center justify-between mb-6">
      <h1 class="text-2xl font-bold text-gray-800">Branches & Tags</h1>
      <div class="flex space-x-2">
        <button
          @click="showCreateBranchModal = true"
          class="px-4 py-2 bg-penguin-600 text-white rounded-md hover:bg-penguin-700 transition-colors"
        >
          + Branch
        </button>
        <button
          @click="showCreateTagModal = true"
          class="px-4 py-2 bg-purple-600 text-white rounded-md hover:bg-purple-700 transition-colors"
        >
          + Tag
        </button>
      </div>
    </div>

    <!-- Error Alert -->
    <div v-if="error" class="bg-red-50 border border-red-200 text-red-700 px-4 py-3 rounded mb-4">
      {{ error }}
    </div>

    <div class="grid grid-cols-1 lg:grid-cols-2 gap-6">
      <!-- Branches -->
      <div class="bg-white rounded-lg shadow">
        <div class="p-4 border-b bg-gray-50">
          <h2 class="text-lg font-semibold text-gray-800">🌿 Branches</h2>
        </div>
        <div class="divide-y">
          <div v-if="branchList.length === 0" class="p-4 text-gray-500 text-center">
            No branches found
          </div>
          <div v-for="branch in branchList" :key="branch.name" class="p-4 hover:bg-gray-50">
            <div class="flex items-center justify-between">
              <div>
                <span class="font-medium text-gray-800">{{ branch.name }}</span>
                <span v-if="branch.name === 'main'" class="ml-2 px-2 py-0.5 bg-green-100 text-green-700 text-xs rounded">
                  default
                </span>
              </div>
              <div class="flex space-x-2">
                <button
                  v-if="branch.name !== 'main'"
                  @click="handleMerge(branch.name)"
                  class="text-sm text-penguin-600 hover:text-penguin-800"
                >
                  Merge
                </button>
                <button
                  v-if="branch.name !== 'main'"
                  @click="handleDeleteBranch(branch.name)"
                  class="text-sm text-red-600 hover:text-red-800"
                >
                  Delete
                </button>
              </div>
            </div>
            <div v-if="branch.snapshot_id" class="mt-1 text-xs text-gray-500">
              Snapshot: {{ branch.snapshot_id }}
            </div>
          </div>
        </div>
      </div>

      <!-- Tags -->
      <div class="bg-white rounded-lg shadow">
        <div class="p-4 border-b bg-gray-50">
          <h2 class="text-lg font-semibold text-gray-800">🏷️ Tags</h2>
        </div>
        <div class="divide-y">
          <div v-if="tagList.length === 0" class="p-4 text-gray-500 text-center">
            No tags found
          </div>
          <div v-for="tag in tagList" :key="tag.name" class="p-4 hover:bg-gray-50">
            <div class="flex items-center justify-between">
              <div>
                <span class="font-medium text-gray-800">{{ tag.name }}</span>
              </div>
              <button
                @click="handleDeleteTag(tag.name)"
                class="text-sm text-red-600 hover:text-red-800"
              >
                Delete
              </button>
            </div>
            <div class="mt-1 text-xs text-gray-500">
              Snapshot: {{ tag.snapshot_id }}
            </div>
          </div>
        </div>
      </div>
    </div>

    <!-- Create Branch Modal -->
    <div v-if="showCreateBranchModal" class="fixed inset-0 bg-black bg-opacity-50 flex items-center justify-center z-50">
      <div class="bg-white rounded-lg shadow-xl p-6 w-full max-w-md">
        <h2 class="text-xl font-bold text-gray-800 mb-4">Create Branch</h2>
        <form @submit.prevent="handleCreateBranch">
          <div class="mb-4">
            <label class="block text-sm font-medium text-gray-700 mb-1">Branch Name</label>
            <input
              v-model="newBranchName"
              type="text"
              required
              class="w-full px-3 py-2 border border-gray-300 rounded-md focus:outline-none focus:ring-penguin-500 focus:border-penguin-500"
              placeholder="feature-branch"
            />
          </div>
          <div class="mb-4">
            <label class="block text-sm font-medium text-gray-700 mb-1">From Ref (optional)</label>
            <input
              v-model="fromRef"
              type="text"
              class="w-full px-3 py-2 border border-gray-300 rounded-md focus:outline-none focus:ring-penguin-500 focus:border-penguin-500"
              placeholder="main"
            />
          </div>
          <div class="flex justify-end space-x-3">
            <button
              type="button"
              @click="showCreateBranchModal = false"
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

    <!-- Create Tag Modal -->
    <div v-if="showCreateTagModal" class="fixed inset-0 bg-black bg-opacity-50 flex items-center justify-center z-50">
      <div class="bg-white rounded-lg shadow-xl p-6 w-full max-w-md">
        <h2 class="text-xl font-bold text-gray-800 mb-4">Create Tag</h2>
        <form @submit.prevent="handleCreateTag">
          <div class="mb-4">
            <label class="block text-sm font-medium text-gray-700 mb-1">Tag Name</label>
            <input
              v-model="newTagName"
              type="text"
              required
              class="w-full px-3 py-2 border border-gray-300 rounded-md focus:outline-none focus:ring-penguin-500 focus:border-penguin-500"
              placeholder="v1.0.0"
            />
          </div>
          <div class="flex justify-end space-x-3">
            <button
              type="button"
              @click="showCreateTagModal = false"
              class="px-4 py-2 border border-gray-300 rounded-md hover:bg-gray-50"
            >
              Cancel
            </button>
            <button
              type="submit"
              class="px-4 py-2 bg-purple-600 text-white rounded-md hover:bg-purple-700"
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
import { ref, computed, onMounted } from 'vue';
import { useRoute } from 'vue-router';
import { useCatalogStore } from '@/stores/catalog';
import { storeToRefs } from 'pinia';

const route = useRoute();
const catalogStore = useCatalogStore();
const { branches, tags, error } = storeToRefs(catalogStore);

const namespace = computed(() => route.params.namespace as string);
const table = computed(() => route.params.table as string);
const namespaceArray = computed(() => namespace.value.split('.'));
const tableKey = computed(() => `${namespace.value}.${table.value}`);

const branchList = computed(() => branches.value.get(tableKey.value) || []);
const tagList = computed(() => tags.value.get(tableKey.value) || []);

const showCreateBranchModal = ref(false);
const showCreateTagModal = ref(false);
const newBranchName = ref('');
const newTagName = ref('');
const fromRef = ref('');

onMounted(() => {
  catalogStore.fetchBranches(namespaceArray.value, table.value);
  catalogStore.fetchTags(namespaceArray.value, table.value);
});

async function handleCreateBranch() {
  try {
    await catalogStore.createBranch(namespaceArray.value, table.value, newBranchName.value, fromRef.value || undefined);
    showCreateBranchModal.value = false;
    newBranchName.value = '';
    fromRef.value = '';
  } catch (e) {
    // Error handled in store
  }
}

async function handleCreateTag() {
  try {
    await catalogStore.createTag(namespaceArray.value, table.value, newTagName.value);
    showCreateTagModal.value = false;
    newTagName.value = '';
  } catch (e) {
    // Error handled in store
  }
}

async function handleDeleteBranch(name: string) {
  if (confirm(`Delete branch "${name}"?`)) {
    await catalogStore.deleteBranch(namespaceArray.value, table.value, name);
  }
}

async function handleDeleteTag(name: string) {
  if (confirm(`Delete tag "${name}"?`)) {
    await catalogStore.deleteTag(namespaceArray.value, table.value, name);
  }
}

async function handleMerge(name: string) {
  if (confirm(`Merge branch "${name}" into main?`)) {
    await catalogStore.mergeBranch(namespaceArray.value, table.value, name, 'main');
  }
}
</script>

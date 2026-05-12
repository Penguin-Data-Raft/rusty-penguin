import { defineStore } from 'pinia';
import { ref } from 'vue';
import api from '@/api/client';
import type { Branch, Tag, ServerHealth } from '@/types';

export const useCatalogStore = defineStore('catalog', () => {
  const health = ref<ServerHealth | null>(null);
  const namespaces = ref<string[][]>([]);
  const tables = ref<Map<string, { namespace: string[]; name: string }[]>>(new Map());
  const branches = ref<Map<string, Branch[]>>(new Map());
  const tags = ref<Map<string, Tag[]>>(new Map());
  const loading = ref(false);
  const error = ref<string | null>(null);

  async function fetchHealth() {
    try {
      health.value = await api.getHealth();
    } catch (e: any) {
      error.value = e.message;
    }
  }

  async function fetchNamespaces() {
    loading.value = true;
    error.value = null;
    try {
      namespaces.value = await api.listNamespaces();
    } catch (e: any) {
      error.value = e.response?.data?.error || e.message;
    } finally {
      loading.value = false;
    }
  }

  async function createNamespace(ns: string[]) {
    loading.value = true;
    error.value = null;
    try {
      await api.createNamespace(ns);
      await fetchNamespaces();
    } catch (e: any) {
      error.value = e.response?.data?.error || e.message;
      throw e;
    } finally {
      loading.value = false;
    }
  }

  async function deleteNamespace(ns: string[]) {
    loading.value = true;
    error.value = null;
    try {
      await api.deleteNamespace(ns);
      await fetchNamespaces();
    } catch (e: any) {
      error.value = e.response?.data?.error || e.message;
      throw e;
    } finally {
      loading.value = false;
    }
  }

  async function fetchTables(namespace: string[]) {
    const key = namespace.join('.');
    loading.value = true;
    try {
      const result = await api.listTables(namespace);
      tables.value.set(key, result);
    } catch (e: any) {
      error.value = e.response?.data?.error || e.message;
    } finally {
      loading.value = false;
    }
  }

  async function fetchBranches(namespace: string[], table: string) {
    const key = `${namespace.join('.')}.${table}`;
    try {
      const result = await api.listBranches(namespace, table);
      branches.value.set(key, result);
    } catch (e: any) {
      error.value = e.response?.data?.error || e.message;
    }
  }

  async function createBranch(namespace: string[], table: string, branchName: string, fromRef?: string) {
    try {
      await api.createBranch(namespace, table, branchName, fromRef);
      await fetchBranches(namespace, table);
    } catch (e: any) {
      error.value = e.response?.data?.error || e.message;
      throw e;
    }
  }

  async function deleteBranch(namespace: string[], table: string, branchName: string) {
    try {
      await api.deleteBranch(namespace, table, branchName);
      await fetchBranches(namespace, table);
    } catch (e: any) {
      error.value = e.response?.data?.error || e.message;
      throw e;
    }
  }

  async function mergeBranch(namespace: string[], table: string, branchName: string, into?: string) {
    try {
      await api.mergeBranch(namespace, table, branchName, into);
      await fetchBranches(namespace, table);
    } catch (e: any) {
      error.value = e.response?.data?.error || e.message;
      throw e;
    }
  }

  async function fetchTags(namespace: string[], table: string) {
    const key = `${namespace.join('.')}.${table}`;
    try {
      const result = await api.listTags(namespace, table);
      tags.value.set(key, result);
    } catch (e: any) {
      error.value = e.response?.data?.error || e.message;
    }
  }

  async function createTag(namespace: string[], table: string, tagName: string, snapshotId?: number) {
    try {
      await api.createTag(namespace, table, tagName, snapshotId);
      await fetchTags(namespace, table);
    } catch (e: any) {
      error.value = e.response?.data?.error || e.message;
      throw e;
    }
  }

  async function deleteTag(namespace: string[], table: string, tagName: string) {
    try {
      await api.deleteTag(namespace, table, tagName);
      await fetchTags(namespace, table);
    } catch (e: any) {
      error.value = e.response?.data?.error || e.message;
      throw e;
    }
  }

  return {
    health,
    namespaces,
    tables,
    branches,
    tags,
    loading,
    error,
    fetchHealth,
    fetchNamespaces,
    createNamespace,
    deleteNamespace,
    fetchTables,
    fetchBranches,
    createBranch,
    deleteBranch,
    mergeBranch,
    fetchTags,
    createTag,
    deleteTag,
  };
});

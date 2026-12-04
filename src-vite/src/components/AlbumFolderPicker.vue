<template>
  <div>
    <div class="flex flex-wrap items-center gap-2 mt-2 mb-2">
      <button type="button" class="btn btn-xs btn-ghost" @click="emit('update:modelValue', [{ path: '', included: true }])">{{ $t('album.edit.include_all') }}</button>
      <button type="button" class="btn btn-xs btn-ghost" @click="emit('update:modelValue', [{ path: '', included: false }])">{{ $t('album.edit.clear_selection') }}</button>
    </div>
    <input v-if="rows.length > 8 || search" v-model="search" type="search"
      class="input input-sm w-full mb-2" :placeholder="$t('album.edit.filter_expanded_folders')"
      :aria-label="$t('album.edit.filter_expanded_folders')" @keydown.esc.stop="search = ''" />
    <div class="max-h-64 overflow-auto rounded-box border border-base-content/10 p-1" :aria-label="$t('album.edit.included_folders')">
      <div v-for="node in visibleRows" :key="node.path" :style="{ paddingLeft: `${node.depth * 16}px` }">
        <div class="flex items-center gap-1 min-h-8 pr-1">
          <button v-if="canExpand(node.path)" type="button" class="btn btn-ghost btn-xs shrink-0 p-0 w-6"
            :aria-expanded="expanded.has(node.path)"
            :aria-label="$t(expanded.has(node.path) ? 'album.edit.collapse_folder' : 'album.edit.expand_folder', { path: node.name })"
            @click="toggleExpanded(node.path)">
            <span v-if="loading.has(node.path)" class="loading loading-spinner loading-xs" />
            <span v-else aria-hidden="true">{{ expanded.has(node.path) ? '▾' : '▸' }}</span>
          </button>
          <span v-else class="w-6 shrink-0" />
          <label class="flex items-center gap-2 min-w-0 cursor-pointer py-1" :title="node.path || rootPath">
            <input type="checkbox" class="checkbox checkbox-primary checkbox-xs shrink-0"
              :checked="folderState(modelValue, node.path) === 'included'"
              :indeterminate="folderState(modelValue, node.path) === 'partial'"
              :aria-checked="folderState(modelValue, node.path) === 'partial' ? 'mixed' : folderState(modelValue, node.path) === 'included'"
              :aria-label="$t('album.edit.include_folder', { path: node.path || node.name })"
              @change="setIncluded(node.path, ($event.target as HTMLInputElement).checked)" />
            <IconFolder class="size-4 shrink-0 text-base-content/60" />
            <span class="break-words min-w-0">{{ node.name }}</span>
          </label>
        </div>
        <div v-if="errors.has(node.path)" class="text-warning text-xs ml-7 mb-1">
          {{ $t('album.edit.folder_selection_unavailable') }}
          <button type="button" class="underline ml-1" @click="loadChildren(node.path)">{{ $t('album.edit.retry_folders') }}</button>
        </div>
      </div>
      <p v-if="visibleRows.length === 1 && search" class="text-base-content/50 p-2">{{ $t('album.edit.no_matching_folders') }}</p>
      <p v-else-if="children['']?.length === 0 && !loading.has('') && !errors.has('')" class="text-base-content/50 p-2">{{ $t('album.edit.no_nested_subfolders') }}</p>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onUnmounted, ref, watch } from 'vue';
import { listAlbumSubfolders } from '@/common/api';
import { IconFolder } from '@/common/icons';
import { folderState, setFolderIncluded, type FolderRule } from '@/common/folderSelection';

const props = defineProps<{ rootPath: string; modelValue: FolderRule[] }>();
const emit = defineEmits<{ 'update:modelValue': [rules: FolderRule[]] }>();
const children = ref<Record<string, string[]>>({});
const expanded = ref(new Set<string>(['']));
const loading = ref(new Set<string>());
const errors = ref(new Set<string>());
const search = ref('');
let generation = 0;

function childPaths(path: string): string[] {
  const result = new Set(children.value[path] || []);
  const prefix = path ? path + '/' : '';
  // Saved choices remain visible even if a drive or individual folder is offline.
  for (const rule of props.modelValue) {
    if (rule.path.startsWith(prefix) && rule.path !== path) result.add(prefix + rule.path.slice(prefix.length).split('/')[0]);
  }
  return [...result].sort((a, b) => a.localeCompare(b));
}

const rows = computed(() => {
  const result: { path: string; name: string; depth: number }[] = [];
  function visit(path: string, depth: number) {
    result.push({ path, depth, name: path ? path.split('/').pop()! : props.rootPath.split(/[\\/]/).filter(Boolean).pop() || props.rootPath });
    if (expanded.value.has(path)) for (const child of childPaths(path)) visit(child, depth + 1);
  }
  visit('', 0);
  return result;
});

const visibleRows = computed(() => {
  const needle = search.value.trim().toLowerCase();
  if (!needle) return rows.value;
  const matches = rows.value.filter(row => row.path.toLowerCase().includes(needle));
  return rows.value.filter(row => !row.path || matches.some(match => match.path === row.path || match.path.startsWith(row.path + '/')));
});

function canExpand(path: string): boolean { return !(path in children.value) || childPaths(path).length > 0; }
function setIncluded(path: string, included: boolean) { emit('update:modelValue', setFolderIncluded(props.modelValue, path, included)); }

async function loadChildren(path: string) {
  if (loading.value.has(path) || !props.rootPath) return;
  const request = generation;
  loading.value.add(path);
  errors.value.delete(path);
  try {
    const names: string[] = await listAlbumSubfolders(props.rootPath, path);
    if (request !== generation) return;
    children.value[path] = names.map(name => path ? path + '/' + name : name);
  } catch {
    if (request === generation) errors.value.add(path);
  } finally {
    if (request === generation) loading.value.delete(path);
  }
}

function toggleExpanded(path: string) {
  if (expanded.value.has(path)) expanded.value.delete(path);
  else {
    expanded.value.add(path);
    if (!(path in children.value)) void loadChildren(path);
  }
}

watch(() => props.rootPath, () => {
  ++generation;
  children.value = {};
  expanded.value = new Set(['']);
  loading.value = new Set();
  errors.value = new Set();
  search.value = '';
  void loadChildren('');
}, { immediate: true });
onUnmounted(() => { ++generation; });
</script>

<template>
  <ModalDialog class="w-[480px] h-[min(620px,90dvh)]" :title="$t('person_assignment.title', { person: source.name || $t('menu.person.unnamed') })"
    :hideClose="saving" @cancel="close">
    <p class="mb-3 text-sm">{{ $t('person_assignment.hint') }}</p>
    <input ref="input" v-model="search" class="input w-full mb-3" maxlength="255" :disabled="saving || !!confirmTarget"
      :aria-label="$t('person_assignment.find_person')" :placeholder="$t('person_assignment.find_person')" @keydown.enter.prevent="onEnter" />
    <p v-if="loading" class="py-3 text-center">{{ $t('tooltip.loading') }}</p>
    <p v-else-if="!targets.length" class="py-3 text-center opacity-60">{{ $t('person_assignment.no_targets') }}</p>
    <div class="flex-1 min-h-0 overflow-y-auto space-y-1" :aria-label="$t('face_review.choose_person')" :aria-busy="loading">
      <button v-for="person in targets" :key="person.id" type="button"
        class="w-full flex items-center gap-3 p-2 rounded-box text-left hover:bg-base-100"
        :class="selectedId === person.id ? 'bg-primary/15 ring-1 ring-primary' : ''" :aria-pressed="selectedId === person.id"
        :disabled="saving || loading || !!confirmTarget" @click="selectedId = person.id">
        <img v-if="person.thumbnail" :src="'data:image/jpeg;base64,' + person.thumbnail" alt="" class="w-9 h-9 rounded-full object-cover" />
        <IconPerson v-else class="w-9 h-9 text-base-content/30" />
        <span class="grow">{{ person.name || $t('menu.person.unnamed') }}</span>
        <span class="text-xs opacity-50">#{{ person.id }} · {{ person.count || 0 }}</span>
      </button>
    </div>
    <p v-if="error" role="alert" class="mt-3 text-error">{{ error }}</p>
    <p v-if="indexing" class="mt-3 text-sm">{{ $t('person_assignment.wait_indexing') }}</p>
    <div class="mt-4 flex justify-end gap-2">
      <button type="button" class="t-button-default" :disabled="saving" @click="close">{{ $t('msgbox.cancel') }}</button>
      <button type="button" class="t-button-primary" :disabled="saving || loading || indexing || !selectedTarget || !!confirmTarget"
        @click="requestAssign">{{ $t('person_assignment.choose') }}</button>
    </div>
  </ModalDialog>
  <MessageBox v-if="confirmTarget" :title="$t('person_assignment.confirm_title')"
    :message="$t('person_assignment.confirm_message', { source: source.name || $t('menu.person.unnamed'), target: confirmTarget.name || $t('menu.person.unnamed') })"
    :OkText="$t('person_assignment.assign')" :cancelText="$t('msgbox.cancel')" :focusCancel="true" :isLoading="saving" :okDisabled="indexing"
    @ok="assign" @cancel="!saving && (confirmTarget = null)" />
</template>
<script setup lang="ts">
import { ref, computed, watch, onMounted, onUnmounted, nextTick } from 'vue';
import { useI18n } from 'vue-i18n';
import { libConfig } from '@/common/config';
import { assignPersonGroup, getFacePersonTargets } from '@/common/api';
import { type PersonGroup } from '@/common/personRename';
import { useUIStore } from '@/stores/uiStore';
import { IconPerson } from '@/common/icons';
import ModalDialog from '@/components/ModalDialog.vue';
import MessageBox from '@/components/MessageBox.vue';
const props = defineProps<{ source: PersonGroup; libraryId: string; indexing?: boolean }>();
const emit = defineEmits(['close', 'assigned']);
const { t } = useI18n();
const ui = useUIStore();
const source = { ...props.source };
const libraryId = props.libraryId;
const search = ref('');
const targets = ref<PersonGroup[]>([]);
const selectedId = ref<number | null>(null);
const selectedTarget = computed(() => targets.value.find(person => person.id === selectedId.value));
const confirmTarget = ref<PersonGroup | null>(null);
const loading = ref(false), saving = ref(false), error = ref('');
const input = ref<HTMLInputElement | null>(null);
let request = 0, disposed = false;
let timer: ReturnType<typeof setTimeout> | undefined;
const current = () => !disposed && libConfig._libraryId === libraryId;
async function load() {
  const seq = ++request;
  loading.value = true; error.value = '';
  try {
    const rows = await getFacePersonTargets(libraryId, search.value);
    if (current() && seq === request) targets.value = rows.filter(person => person.id !== source.id && !person.is_ignored);
  } catch (e) { if (current() && seq === request) { targets.value = []; error.value = String(e); } }
  finally { if (current() && seq === request) loading.value = false; }
}
watch(search, () => {
  selectedId.value = null; targets.value = []; error.value = ''; request++;
  loading.value = true; clearTimeout(timer); timer = setTimeout(load, 180);
});
watch(() => libConfig._libraryId, () => { request++; clearTimeout(timer); emit('close'); });
function requestAssign() {
  if (current() && !loading.value && !saving.value && !props.indexing && selectedTarget.value) {
    confirmTarget.value = { ...selectedTarget.value };
  }
}
async function assign() {
  const target = confirmTarget.value;
  if (!current() || saving.value || loading.value || props.indexing || !target || target.id === source.id) return;
  saving.value = true; error.value = '';
  try {
    const result = await assignPersonGroup(libraryId, source, target);
    if (current()) emit('assigned', { ...result, _libraryId: libraryId });
  } catch (e) { if (current()) { confirmTarget.value = null; error.value = String(e); } }
  finally { saving.value = false; }
}
function close() { if (!saving.value && !confirmTarget.value) emit('close'); }
function onEnter(event: KeyboardEvent) { if (!event.isComposing) requestAssign(); }
function key(event: KeyboardEvent) {
  if (event.key === 'Escape' && ui.isInputActive('AssignPerson')) { event.preventDefault(); close(); }
}
onMounted(() => { ui.pushInputHandler('AssignPerson'); window.addEventListener('keydown', key); void load(); void nextTick(() => input.value?.focus()); });
onUnmounted(() => { disposed = true; request++; clearTimeout(timer); ui.removeInputHandler('AssignPerson'); window.removeEventListener('keydown', key); });
</script>

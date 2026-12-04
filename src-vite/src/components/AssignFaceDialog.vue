<template>
  <ModalDialog class="w-[460px] h-[min(580px,90dvh)]" :title="$t('face_review.correct_title')" :hideClose="saving" @cancel="close">
    <p class="mb-3 text-sm">{{ $t('face_review.correct_hint') }}</p>
    <input ref="input" v-model="search" class="input w-full mb-3" maxlength="255"
      :placeholder="$t('face_review.find_person')" :disabled="saving" @keydown.enter.prevent="onEnter" />
    <p v-if="loading" class="py-3 text-center">{{ $t('tooltip.loading') }}</p>
    <div class="flex-1 min-h-0 overflow-y-auto space-y-1" :aria-label="$t('face_review.choose_person')">
      <button v-for="person in targets" :key="person.id" type="button" :disabled="saving"
        class="w-full flex items-center gap-3 p-2 rounded-box text-left hover:bg-base-100"
        :class="selectedId === person.id ? 'bg-primary/15 ring-1 ring-primary' : ''"
        @click="selectedId = person.id; createNew = false">
        <img v-if="person.thumbnail" :src="'data:image/jpeg;base64,' + person.thumbnail" alt="" class="w-9 h-9 rounded-full object-cover" />
        <IconPerson v-else class="w-9 h-9 text-base-content/30" />
        <span class="grow">{{ person.name || $t('menu.person.unnamed') }}</span>
        <span class="text-xs opacity-50">#{{ person.id }} · {{ person.count || 0 }}</span>
      </button>
      <button v-if="canCreate" type="button" :disabled="saving" class="w-full p-3 rounded-box text-left hover:bg-base-100"
        :class="createNew ? 'bg-primary/15 ring-1 ring-primary' : ''" @click="createNew = true; selectedId = null">
        {{ $t('face_review.create_person', { name: search.trim() }) }}
      </button>
    </div>
    <p v-if="error" role="alert" class="mt-3 text-error">{{ error }}</p>
    <div class="mt-4 flex flex-wrap justify-end gap-2">
      <button type="button" class="t-button-default" :disabled="saving" @click="unassign">{{ $t('face_review.leave_unassigned') }}</button>
      <button type="button" class="t-button-default" :disabled="saving" @click="close">{{ $t('msgbox.cancel') }}</button>
      <button type="button" class="t-button-primary" :disabled="saving || (!selectedId && !createNew)" @click="save">{{ $t('face_review.assign') }}</button>
    </div>
  </ModalDialog>
</template>
<script setup lang="ts">
import { ref, computed, watch, onMounted, onUnmounted, nextTick } from 'vue';
import { useI18n } from 'vue-i18n';
import ModalDialog from '@/components/ModalDialog.vue';
import { IconPerson } from '@/common/icons';
import { libConfig } from '@/common/config';
import { getFacePersonTargets, editFaces } from '@/common/api';
import { faceEdit, type ReviewFace } from '@/common/faceReview';
import { useUIStore } from '@/stores/uiStore';
const props = defineProps<{ face: ReviewFace; libraryId: string }>();
const emit = defineEmits(['close', 'saved']);
const { t } = useI18n();
const ui = useUIStore();
const search = ref('');
const targets = ref<any[]>([]);
const selectedId = ref<number | null>(null);
const createNew = ref(false);
const loading = ref(false);
const saving = ref(false);
const error = ref('');
const input = ref<HTMLInputElement | null>(null);
let request = 0;
let disposed = false;
let timer: ReturnType<typeof setTimeout> | undefined;
const current = () => !disposed && libConfig._libraryId === props.libraryId;
const canCreate = computed(() => !!search.value.trim() && !loading.value && !search.value.trim().startsWith('#')
  && !targets.value.some(person => (person.name || '').trim().toLowerCase() === search.value.trim().toLowerCase()));
async function load() {
  const seq = ++request;
  loading.value = true;
  try {
    const result = await getFacePersonTargets(props.libraryId, search.value);
    if (current() && seq === request) targets.value = result;
  } catch (e) { if (current() && seq === request) error.value = String(e); }
  finally { if (current() && seq === request) loading.value = false; }
}
watch(search, () => {
  selectedId.value = null; createNew.value = false; error.value = ''; request++;
  loading.value = true;
  clearTimeout(timer); timer = setTimeout(load, 180);
});
watch(() => libConfig._libraryId, () => emit('close'));
function close() { if (!saving.value) emit('close'); }
async function apply(edit: any) {
  if (saving.value || !current()) return;
  saving.value = true; error.value = '';
  try { await editFaces(props.libraryId, [edit]); if (current()) emit('saved'); }
  catch (e) { if (current()) error.value = String(e); }
  finally { saving.value = false; }
}
async function save() {
  const target = targets.value.find(person => person.id === selectedId.value);
  if (!target && !createNew.value) return;
  await apply(faceEdit(props.face, 'assign', target, createNew.value ? search.value : undefined));
}
function unassign() { void apply(faceEdit(props.face, 'unassign')); }
function onEnter(event: KeyboardEvent) { if (!event.isComposing) void save(); }
function key(event: KeyboardEvent) {
  if (event.key === 'Escape' && ui.isInputActive('AssignFace')) { event.preventDefault(); close(); }
}
onMounted(() => { ui.pushInputHandler('AssignFace'); window.addEventListener('keydown', key); void load(); void nextTick(() => input.value?.focus()); });
onUnmounted(() => { disposed = true; request++; clearTimeout(timer); ui.removeInputHandler('AssignFace'); window.removeEventListener('keydown', key); });
</script>

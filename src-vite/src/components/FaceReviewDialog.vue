<template>
  <ModalDialog class="w-[920px] h-[min(700px,90dvh)]" :title="title" :hideClose="saving" @cancel="close">
    <p class="mb-3 text-sm">{{ notFaces ? $t('people_control.not_faces_hint') : suggestions ? $t('face_review.suggestions_hint', { person: person?.name }) : $t('face_review.faces_hint') }}</p>
    <p class="mb-3 text-xs opacity-70">{{ $t('face_review.batch_hint') }}</p>
    <label v-if="suggestions" class="mb-3 flex items-center gap-2 text-sm">
      <input v-model="tentative" type="checkbox" class="checkbox checkbox-sm" :disabled="saving || loading" />{{ $t('face_review.tentative') }}
    </label>
    <div class="flex items-center justify-between mb-3 gap-2">
      <span>{{ $t('face_review.count', { count: total }) }}</span>
      <button v-if="suggestions && faces.length" class="t-button-default" :disabled="saving || loading" @click="selectShown">
        {{ $t('face_review.select_shown') }}
      </button>
    </div>
    <p v-if="error" role="alert" class="mb-3 text-error">{{ error }}</p>
    <p v-if="loading && !faces.length" class="flex-1 flex items-center justify-center py-12 text-center">{{ $t('tooltip.loading') }}</p>
    <p v-else-if="!faces.length" class="flex-1 flex items-center justify-center py-12 text-center text-base-content/50">{{ suggestions ? $t('face_review.no_suggestions') : $t('face_review.no_faces') }}</p>
    <div v-else ref="grid" :aria-busy="loading" class="grid grid-cols-2 md:grid-cols-4 auto-rows-max gap-3 overflow-y-auto flex-1 min-h-0 p-1">
      <article v-for="face in faces" :key="face.id" class="p-3 rounded-box bg-base-100/50 flex flex-col gap-2" :class="pending[face.id] ? 'ring-1 ring-primary' : ''">
        <button type="button" class="w-full h-32 rounded-box bg-base-300/50 flex items-center justify-center cursor-zoom-in focus-visible:outline-2 focus-visible:outline-primary"
          :title="$t('face_review.view_photo')" :aria-label="$t('face_review.view_photo_for', { file: face.file_name })"
          :disabled="saving" @click="viewingPhoto = face">
          <img v-if="thumbnails[face.id]" :src="'data:image/jpeg;base64,' + thumbnails[face.id]" alt=""
            class="w-full h-full object-contain rounded-box" />
          <IconPerson v-else class="w-12 h-12 opacity-30" />
        </button>
        <div class="text-sm font-semibold truncate">{{ face.person_name || $t('face_review.unassigned') }}</div>
        <div class="text-xs opacity-50 truncate" :title="face.file_name">{{ face.file_name }}</div>
        <div class="text-xs" :class="face.confirmed ? 'text-success' : 'text-base-content/50'">
          {{ !face.person_id ? $t('face_review.unassigned') : face.confirmed ? $t('face_review.confirmed') : $t('face_review.automatic') }}
        </div>
        <div class="flex flex-col gap-2 mt-auto" role="group" :aria-label="$t('face_review.actions_for', { file: face.file_name })">
          <label v-if="suggestions || (!notFaces && face.person_id)" class="flex items-center gap-2 cursor-pointer">
            <input type="checkbox" class="checkbox checkbox-sm" :checked="isSelected(face, 'confirm')" :disabled="saving || loading"
              @change="selectAction($event, face, 'confirm')" />{{ $t(suggestions ? 'face_review.yes' : 'face_review.confirm') }}
          </label>
          <label v-if="suggestions" class="flex items-center gap-2 cursor-pointer">
            <input type="checkbox" class="checkbox checkbox-sm" :checked="isSelected(face, 'reject')" :disabled="saving || loading"
              @change="selectAction($event, face, 'reject')" />{{ $t('face_review.no') }}
          </label>
          <label v-if="notFaces" class="flex items-center gap-2 cursor-pointer">
            <input type="checkbox" class="checkbox checkbox-sm" :checked="isSelected(face, 'restore_face')" :disabled="saving || loading"
              @change="selectAction($event, face, 'restore_face')" />{{ $t('people_control.restore_face') }}
          </label>
          <template v-else>
            <label class="flex items-center gap-2 cursor-pointer">
              <input type="checkbox" class="checkbox checkbox-sm" :checked="isSelected(face, 'correct')" :disabled="saving || loading"
                @change="selectAction($event, face, 'correct')" />{{ $t('face_review.correct') }}
            </label>
            <span v-if="isSelected(face, 'correct')" class="text-xs text-primary break-words">{{ correctionLabel(face) }}</span>
            <label class="flex items-center gap-2 cursor-pointer">
              <input type="checkbox" class="checkbox checkbox-sm" :checked="isSelected(face, 'not_face')" :disabled="saving || loading"
                @change="selectAction($event, face, 'not_face')" />{{ $t('people_control.not_face') }}
            </label>
          </template>
        </div>
      </article>
    </div>
    <div class="mt-4 flex flex-wrap items-center gap-2 shrink-0">
      <button class="t-button-default" :disabled="saving || loading || offset === 0" @click="changePage(-1)">{{ $t('face_review.previous') }}</button>
      <span class="text-xs opacity-60">{{ $t('face_review.page', { page: Math.floor(offset / PAGE_SIZE) + 1, pages: Math.max(1, Math.ceil(total / PAGE_SIZE)) }) }}</span>
      <button class="t-button-default" :disabled="saving || loading || !hasMore" @click="changePage(1)">{{ $t('face_review.next') }}</button>
      <span class="text-xs ml-auto" role="status">{{ $t('face_review.pending_count', { count: pendingCount }) }}</span>
      <button class="t-button-default" :disabled="saving" @click="close">{{ $t('msgbox.cancel') }}</button>
      <button class="t-button-primary" :disabled="saving || loading || !pendingCount" @click="apply">{{ $t('face_review.apply', { count: pendingCount }) }}</button>
    </div>
  </ModalDialog>
  <AssignFaceDialog v-if="editing" :face="editing" :libraryId="libraryId" @close="editing = null" @selected="corrected" />
  <FacePhotoDialog v-if="viewingPhoto" :face="viewingPhoto" :libraryId="libraryId" @close="viewingPhoto = null" />
</template>
<script setup lang="ts">
import { ref, computed, watch, onMounted, onUnmounted, nextTick } from 'vue';
import { listen } from '@tauri-apps/api/event';
import { useI18n } from 'vue-i18n';
import { config, libConfig } from '@/common/config';
import { getFaceReview, getFaceReviewThumbnail, editFaces } from '@/common/api';
import { faceEdit, loadFaceThumbnails, MAX_FACE_REVIEW_EDITS, type ReviewFace, type FaceReviewEdit } from '@/common/faceReview';
import { useUIStore } from '@/stores/uiStore';
import { IconPerson } from '@/common/icons';
import ModalDialog from '@/components/ModalDialog.vue';
import AssignFaceDialog from '@/components/AssignFaceDialog.vue';
import FacePhotoDialog from '@/components/FacePhotoDialog.vue';
const props = defineProps<{ person?: { id: number; name: string }; fileId?: number; suggestions?: boolean; notFaces?: boolean }>();
const emit = defineEmits(['close', 'changed']);
const { t } = useI18n();
const ui = useUIStore();
const libraryId = libConfig._libraryId;
const title = computed(() => props.notFaces ? t('people_control.review_not_faces') : props.suggestions ? t('face_review.suggestions_title', { person: props.person?.name })
  : props.person ? t('face_review.person_title', { person: props.person.name }) : t('face_review.file_title'));
const PAGE_SIZE = 36;
const faces = ref<ReviewFace[]>([]);
const thumbnails = ref<Record<number, string>>({});
const total = ref(0);
const offset = ref(0);
const hasMore = ref(false);
const loading = ref(false);
const saving = ref(false);
const tentative = ref(false);
const error = ref('');
const editing = ref<ReviewFace | null>(null);
const viewingPhoto = ref<ReviewFace | null>(null);
const grid = ref<HTMLElement | null>(null);
const pending = ref<Record<number, FaceReviewEdit>>({});
const pendingCount = computed(() => Object.keys(pending.value).length);
let request = 0;
let disposed = false;
let stop: (() => void) | undefined;
const current = () => !disposed && libraryId === libConfig._libraryId;
async function load(resetScroll = false) {
  const seq = ++request;
  const scrollTop = resetScroll ? 0 : grid.value?.scrollTop ?? 0;
  loading.value = true; error.value = '';
  try {
    const thresholds = config.faceClusterThresholds || [0.35, 0.45, 0.55, 0.65];
    const distance = Number(thresholds[config.settings.face?.clusterThresholdIndex ?? 2] ?? 0.55);
    const result = await getFaceReview(libraryId, { personId: props.person?.id ?? null, fileId: props.fileId ?? null,
      suggestions: !!props.suggestions, notFaces: !!props.notFaces, offset: offset.value, limit: PAGE_SIZE,
      maxDistance: tentative.value ? 0.8 : Math.min(0.75, distance + 0.1) });
    if (!current() || seq !== request) return;
    total.value = result.total; hasMore.value = result.has_more;
    if (!result.faces.length && offset.value > 0) { offset.value = Math.max(0, offset.value - PAGE_SIZE); await load(true); return; }
    faces.value = result.faces;
    thumbnails.value = Object.fromEntries(faces.value.filter(face => thumbnails.value[face.id]).map(face => [face.id, thumbnails.value[face.id]]));
    await nextTick();
    if (!current() || seq !== request) return;
    if (grid.value) grid.value.scrollTop = scrollTop;
    void loadFaceThumbnails(faces.value.filter(face => !thumbnails.value[face.id]), id => getFaceReviewThumbnail(libraryId, id),
      () => current() && seq === request, (id, data) => { thumbnails.value[id] = data; });
  } catch (e) { if (current() && seq === request) error.value = String(e); }
  finally { if (current() && seq === request) loading.value = false; }
}
function isSelected(face: ReviewFace, action: string) {
  const edit = pending.value[face.id];
  return !!edit && (action === 'correct' ? ['assign', 'unassign'].includes(edit.action) : edit.action === action);
}
function canSelect(face: ReviewFace) {
  if (saving.value || loading.value || !current()) return false;
  if (!pending.value[face.id] && pendingCount.value >= MAX_FACE_REVIEW_EDITS) {
    error.value = t('face_review.batch_limit'); return false;
  }
  return true;
}
function toggle(face: ReviewFace, action: string) {
  if (!canSelect(face)) return;
  error.value = '';
  if (isSelected(face, action)) { delete pending.value[face.id]; return; }
  if (action === 'correct') { editing.value = face; return; }
  const target = props.suggestions ? props.person : face.person_id ? { id: face.person_id, name: face.person_name } : undefined;
  pending.value[face.id] = faceEdit(face, action, ['confirm', 'reject'].includes(action) ? target : undefined);
}
function selectAction(event: Event, face: ReviewFace, action: string) {
  toggle(face, action);
  // Correct can open a picker without choosing anything. Keep the native
  // checkbox in sync even when the pending value has not changed yet.
  (event.target as HTMLInputElement).checked = isSelected(face, action);
}
function corrected(edit: FaceReviewEdit) {
  if (!editing.value || editing.value.id !== edit.faceId || !canSelect(editing.value)) return;
  pending.value[edit.faceId] = edit; editing.value = null;
}
function correctionLabel(face: ReviewFace) {
  const edit = pending.value[face.id];
  return edit?.action === 'unassign' ? t('face_review.leave_unassigned')
    : t('face_review.assign_to', { person: edit?.newName || edit?.expectedName || t('menu.person.unnamed') });
}
function selectShown() {
  for (const face of faces.value) {
    if (!pending.value[face.id]) toggle(face, 'confirm');
  }
}
function changePage(direction: number) {
  if (saving.value || loading.value || !current() || (direction < 0 ? offset.value === 0 : !hasMore.value)) return;
  offset.value = Math.max(0, offset.value + direction * PAGE_SIZE); void load(true);
}
async function apply() {
  if (saving.value || loading.value || !current() || !pendingCount.value || editing.value || viewingPhoto.value) return;
  saving.value = true; error.value = '';
  try {
    await editFaces(libraryId, Object.values(pending.value));
    if (current()) { pending.value = {}; await load(); emit('changed'); }
  } catch (e) { if (current()) error.value = String(e); }
  finally { saving.value = false; }
}
function close() {
  if (!saving.value && !editing.value && !viewingPhoto.value) { pending.value = {}; emit('close'); }
}
watch(tentative, () => { offset.value = 0; void load(true); });
watch(() => libConfig._libraryId, () => emit('close'));
function key(event: KeyboardEvent) {
  if (event.key === 'Escape' && ui.isInputActive('FaceReview')) { event.preventDefault(); close(); }
}
onMounted(async () => {
  ui.pushInputHandler('FaceReview'); window.addEventListener('keydown', key); void load();
  const unlisten = await listen<any>('faces-changed', event => {
    if (event.payload?.library_id === libraryId && current() && !saving.value && !editing.value && !viewingPhoto.value && !pendingCount.value) void load();
  });
  if (disposed) unlisten(); else stop = unlisten;
});
onUnmounted(() => { disposed = true; request++; stop?.(); ui.removeInputHandler('FaceReview'); window.removeEventListener('keydown', key); });
</script>

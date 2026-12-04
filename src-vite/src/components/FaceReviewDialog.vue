<template>
  <ModalDialog class="w-[920px] h-[min(700px,90dvh)]" :title="title" :hideClose="saving" @cancel="close">
    <p class="mb-3 text-sm">{{ notFaces ? $t('people_control.not_faces_hint') : suggestions ? $t('face_review.suggestions_hint', { person: person?.name }) : $t('face_review.faces_hint') }}</p>
    <label v-if="suggestions" class="mb-3 flex items-center gap-2 text-sm">
      <input v-model="tentative" type="checkbox" class="checkbox checkbox-sm" :disabled="saving" />{{ $t('face_review.tentative') }}
    </label>
    <div class="flex items-center justify-between mb-3 gap-2">
      <span>{{ $t('face_review.count', { count: total }) }}</span>
      <button v-if="suggestions && faces.length" class="t-button-default" :disabled="saving || loading" @click="confirmAll = true">
        {{ $t('face_review.confirm_shown', { count: faces.length }) }}
      </button>
    </div>
    <p v-if="error" role="alert" class="mb-3 text-error">{{ error }}</p>
    <p v-if="loading" class="flex-1 flex items-center justify-center py-12 text-center">{{ $t('tooltip.loading') }}</p>
    <p v-else-if="!faces.length" class="flex-1 flex items-center justify-center py-12 text-center text-base-content/50">{{ suggestions ? $t('face_review.no_suggestions') : $t('face_review.no_faces') }}</p>
    <div v-else class="grid grid-cols-2 md:grid-cols-4 auto-rows-max gap-3 overflow-y-auto flex-1 min-h-0 p-1">
      <article v-for="face in faces" :key="face.id" class="p-3 rounded-box bg-base-100/50 flex flex-col gap-2">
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
        <div class="flex flex-wrap gap-2 mt-auto">
          <button v-if="suggestions" class="t-button-primary" :disabled="saving" @click="decide([face], 'confirm', person)">{{ $t('face_review.yes') }}</button>
          <button v-else-if="!notFaces && face.person_id && !face.confirmed" class="t-button-primary" :disabled="saving"
            @click="decide([face], 'confirm', { id: face.person_id, name: face.person_name })">{{ $t('face_review.confirm') }}</button>
          <button v-if="suggestions" class="t-button-default" :disabled="saving" @click="decide([face], 'reject', person)">{{ $t('face_review.no') }}</button>
          <button v-if="notFaces" class="t-button-default" :disabled="saving" @click="decide([face], 'restore_face')">{{ $t('people_control.restore_face') }}</button>
          <template v-else>
            <button class="t-button-default" :disabled="saving" @click="editing = face">{{ $t('face_review.correct') }}</button>
            <button class="t-button-default" :disabled="saving" @click="decide([face], 'not_face')">{{ $t('people_control.not_face') }}</button>
          </template>
        </div>
      </article>
    </div>
    <div class="mt-4 flex items-center justify-between gap-2">
      <button class="t-button-default" :disabled="saving || loading || offset === 0" @click="offset -= PAGE_SIZE; load()">{{ $t('face_review.previous') }}</button>
      <span class="text-xs opacity-60">{{ $t('face_review.page', { page: Math.floor(offset / PAGE_SIZE) + 1, pages: Math.max(1, Math.ceil(total / PAGE_SIZE)) }) }}</span>
      <button class="t-button-default" :disabled="saving || loading || !hasMore" @click="offset += PAGE_SIZE; load()">{{ $t('face_review.next') }}</button>
      <button class="t-button-primary ml-auto" :disabled="saving" @click="close">{{ $t('face_review.done') }}</button>
    </div>
  </ModalDialog>
  <AssignFaceDialog v-if="editing" :face="editing" :libraryId="libraryId" @close="editing = null" @saved="corrected" />
  <FacePhotoDialog v-if="viewingPhoto" :face="viewingPhoto" :libraryId="libraryId" @close="viewingPhoto = null" />
  <MessageBox v-if="confirmAll" :title="$t('face_review.confirm_all_title')"
    :message="$t('face_review.confirm_all_message', { count: faces.length, person: person?.name })"
    :OkText="$t('face_review.confirm')" :cancelText="$t('msgbox.cancel')" :focusCancel="true" :isLoading="saving"
    @cancel="confirmAll = false" @ok="decide(faces, 'confirm', person)" />
</template>
<script setup lang="ts">
import { ref, computed, watch, onMounted, onUnmounted } from 'vue';
import { listen } from '@tauri-apps/api/event';
import { useI18n } from 'vue-i18n';
import { config, libConfig } from '@/common/config';
import { getFaceReview, getFaceReviewThumbnail, editFaces } from '@/common/api';
import { faceEdit, loadFaceThumbnails, type ReviewFace } from '@/common/faceReview';
import { useUIStore } from '@/stores/uiStore';
import { IconPerson } from '@/common/icons';
import ModalDialog from '@/components/ModalDialog.vue';
import MessageBox from '@/components/MessageBox.vue';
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
const confirmAll = ref(false);
let request = 0;
let disposed = false;
let stop: (() => void) | undefined;
const current = () => !disposed && libraryId === libConfig._libraryId;
async function load() {
  const seq = ++request;
  loading.value = true; error.value = '';
  try {
    const thresholds = config.faceClusterThresholds || [0.35, 0.45, 0.55, 0.65];
    const distance = Number(thresholds[config.settings.face?.clusterThresholdIndex ?? 2] ?? 0.55);
    const result = await getFaceReview(libraryId, { personId: props.person?.id ?? null, fileId: props.fileId ?? null,
      suggestions: !!props.suggestions, notFaces: !!props.notFaces, offset: offset.value, limit: PAGE_SIZE,
      maxDistance: tentative.value ? 0.8 : Math.min(0.75, distance + 0.1) });
    if (!current() || seq !== request) return;
    total.value = result.total; hasMore.value = result.has_more;
    if (!result.faces.length && offset.value > 0) { offset.value = Math.max(0, offset.value - PAGE_SIZE); void load(); return; }
    faces.value = result.faces; thumbnails.value = {};
    void loadFaceThumbnails(faces.value, id => getFaceReviewThumbnail(libraryId, id),
      () => current() && seq === request, (id, data) => { thumbnails.value[id] = data; });
  } catch (e) { if (current() && seq === request) error.value = String(e); }
  finally { if (current() && seq === request) loading.value = false; }
}
async function decide(rows: ReviewFace[], action: string, target?: { id: number; name?: string | null }) {
  if (saving.value || !current()) return;
  saving.value = true; error.value = '';
  try {
    await editFaces(libraryId, rows.map(face => faceEdit(face, action, target)));
    if (current()) { confirmAll.value = false; await load(); emit('changed'); }
  } catch (e) { if (current()) error.value = String(e); }
  finally { saving.value = false; }
}
function corrected() { editing.value = null; void load(); emit('changed'); }
function close() { if (!saving.value && !editing.value && !viewingPhoto.value) emit('close'); }
watch(tentative, () => { offset.value = 0; void load(); });
watch(() => libConfig._libraryId, () => emit('close'));
function key(event: KeyboardEvent) {
  if (event.key === 'Escape' && ui.isInputActive('FaceReview')) { event.preventDefault(); close(); }
}
onMounted(async () => {
  ui.pushInputHandler('FaceReview'); window.addEventListener('keydown', key); void load();
  const unlisten = await listen<any>('faces-changed', event => {
    if (event.payload?.library_id === libraryId && current() && !saving.value && !editing.value) void load();
  });
  if (disposed) unlisten(); else stop = unlisten;
});
onUnmounted(() => { disposed = true; request++; stop?.(); ui.removeInputHandler('FaceReview'); window.removeEventListener('keydown', key); });
</script>

<template>
  <ModalDialog class="w-[960px] h-[min(780px,92dvh)]" :title="title" :hideClose="saving" @cancel="close">
    <div v-if="person && !notFaces" class="mb-3 flex flex-wrap items-center gap-2 shrink-0">
      <button class="t-button-default" :disabled="!canMove || !previousPerson" @click="movePerson(-1)">{{ $t('face_review.previous_person') }}</button>
      <span v-if="personIndex >= 0" class="text-xs opacity-60">{{ $t('face_review.person_position', { position: personIndex + 1, total: people.length }) }}</span>
      <button class="t-button-default" :disabled="!canMove || !nextPerson" @click="movePerson(1)">{{ $t('face_review.next_person') }}</button>
      <button v-if="!suggestions && peopleView.filter !== 'needs_review'" class="t-button-default"
        :disabled="!canMove || !nextNeedingReview" @click="moveToNextReview">{{ $t('face_review.next_needing_review') }}</button>
      <span v-if="peopleReady" class="text-xs opacity-60">{{ $t('face_review.people_needing_review', { count: peopleNeedingReview }) }}</span>
      <span v-if="person.is_ignored" class="text-xs">{{ $t('people_control.ignored') }}</span>
      <button v-if="navigationError" class="t-button-default" :disabled="busy" @click="refreshNavigation">{{ $t('face_review.retry_people') }}</button>
    </div>
    <p v-if="person && !notFaces && suggestions" class="mb-2 text-xs opacity-70">{{ $t('face_review.suggestion_navigation_hint') }}</p>
    <p v-if="person && !notFaces && peopleReady && peopleView.filter === 'needs_review' && !people.length" class="mb-2 text-sm text-success">{{ $t('people_control.none_needing_review') }}</p>
    <p v-if="person && !notFaces && pendingCount" class="mb-2 text-xs opacity-70">{{ $t('face_review.apply_before_person') }}</p>
    <div v-if="person && !notFaces" class="tabs tabs-box mb-3 shrink-0" role="tablist" :aria-label="$t('face_review.review_mode')">
      <button type="button" role="tab" class="tab" :class="{ 'tab-active': !suggestions }" :aria-selected="!suggestions"
        :disabled="controlsLocked" @click="changeMode('assigned')">{{ $t('face_review.assigned_tab') }}</button>
      <button type="button" role="tab" class="tab" :class="{ 'tab-active': suggestions }" :aria-selected="suggestions"
        :disabled="controlsLocked || person.is_ignored" @click="changeMode('suggestions')">{{ $t('face_review.suggested_tab') }}</button>
    </div>
    <p class="mb-2 text-sm">{{ notFaces ? $t('people_control.not_faces_hint') : suggestions ? $t('face_review.suggestions_hint', { person: person?.name }) : $t('face_review.faces_hint') }}</p>
    <p class="mb-3 text-xs opacity-70">{{ $t('face_review.batch_hint') }}</p>
    <FaceReviewChoice v-if="!suggestions && !notFaces" class="mb-3 text-sm self-start" :checked="showConfirmed"
      :disabled="controlsLocked" :label="$t('face_review.show_confirmed')" @toggle="showConfirmed = !showConfirmed" />
    <FaceReviewChoice v-if="suggestions" class="mb-3 text-sm self-start" :checked="tentative"
      :disabled="controlsLocked" :label="$t('face_review.tentative')" @toggle="tentative = !tentative" />
    <div class="flex flex-wrap items-center justify-between mb-3 gap-2 shrink-0">
      <span>{{ $t('face_review.count', { count: total }) }}</span>
      <div v-if="!notFaces && faces.length" class="flex flex-wrap gap-2">
        <button class="t-button-default" :disabled="controlsLocked || !confirmableFaces.length" @click="stagePage('confirm')">{{ $t('face_review.confirm_page') }}</button>
        <button class="t-button-default" :disabled="controlsLocked" @click="stagePage('not_face')">{{ $t('face_review.not_face_page') }}</button>
      </div>
    </div>
    <p v-if="error" role="alert" class="mb-3 text-error">{{ error }}</p>
    <p v-if="loading && !faces.length" class="flex-1 flex items-center justify-center py-12 text-center">{{ $t('tooltip.loading') }}</p>
    <p v-else-if="!faces.length" class="flex-1 flex items-center justify-center py-12 text-center text-base-content/50">{{ suggestions ? $t('face_review.no_suggestions') : !notFaces && !showConfirmed ? $t('face_review.no_unconfirmed') : $t('face_review.no_faces') }}</p>
    <div v-else ref="grid" :aria-busy="loading" class="grid grid-cols-2 md:grid-cols-4 auto-rows-max gap-3 overflow-y-auto flex-1 min-h-0 p-1">
      <article v-for="face in faces" :key="face.id" class="p-3 rounded-box bg-base-100/50 flex flex-col gap-2" :class="pending[face.id] ? 'ring-1 ring-primary' : ''">
        <button type="button" class="w-full h-32 rounded-box bg-base-300/50 flex items-center justify-center cursor-zoom-in focus-visible:outline-2 focus-visible:outline-primary"
          :title="$t('face_review.view_photo')" :aria-label="$t('face_review.view_photo_for', { file: face.file_name })"
          :disabled="controlsLocked" @click="viewingPhoto = face">
          <img v-if="thumbnails[face.id]" :src="'data:image/jpeg;base64,' + thumbnails[face.id]" alt="" class="w-full h-full object-contain rounded-box" />
          <IconPerson v-else class="w-12 h-12 opacity-30" />
        </button>
        <div class="text-sm font-semibold truncate">{{ face.person_name || $t('face_review.unassigned') }}</div>
        <div class="text-xs opacity-50 truncate" :title="face.file_name">{{ face.file_name }}</div>
        <div class="text-xs" :class="face.confirmed ? 'text-success' : 'text-base-content/50'">
          {{ !face.person_id ? $t('face_review.unassigned') : face.confirmed ? $t('face_review.confirmed') : $t('face_review.automatic') }}
        </div>
        <div class="flex flex-col gap-2 mt-auto" role="group" :aria-label="$t('face_review.actions_for', { file: face.file_name })">
          <FaceReviewChoice v-if="canConfirm(face)" :checked="isSelected(face, 'confirm')" :disabled="controlsLocked"
            :label="$t(suggestions ? 'face_review.yes' : 'face_review.confirm')" @toggle="toggle(face, 'confirm')" />
          <FaceReviewChoice v-if="suggestions" :checked="isSelected(face, 'reject')" :disabled="controlsLocked"
            :label="$t('face_review.no')" @toggle="toggle(face, 'reject')" />
          <FaceReviewChoice v-if="notFaces" :checked="isSelected(face, 'restore_face')" :disabled="controlsLocked"
            :label="$t('people_control.restore_face')" @toggle="toggle(face, 'restore_face')" />
          <template v-else>
            <FaceReviewChoice :checked="isSelected(face, 'correct')" :disabled="controlsLocked"
              :label="$t('face_review.correct')" @toggle="toggle(face, 'correct')" />
            <span v-if="isSelected(face, 'correct')" class="text-xs text-primary break-words">{{ correctionLabel(face) }}</span>
            <FaceReviewChoice :checked="isSelected(face, 'not_face')" :disabled="controlsLocked"
              :label="$t('people_control.not_face')" @toggle="toggle(face, 'not_face')" />
            <div v-if="!suggestions && isSelected(face, 'reject')" class="text-xs text-primary">
              {{ $t('face_review.pending_rejection') }}
              <button type="button" class="underline ml-1" :disabled="controlsLocked" @click="clearChoice(face)">{{ $t('face_review.clear_choice') }}</button>
            </div>
          </template>
        </div>
      </article>
    </div>
    <div class="mt-4 flex flex-wrap items-center gap-2 shrink-0">
      <button class="t-button-default" :disabled="controlsLocked || offset === 0" @click="changePage(-1)">{{ $t('face_review.previous_page') }}</button>
      <span class="text-xs opacity-60">{{ $t('face_review.page', { page: Math.floor(offset / PAGE_SIZE) + 1, pages: Math.max(1, Math.ceil(total / PAGE_SIZE)) }) }}</span>
      <button class="t-button-default" :disabled="controlsLocked || !hasMore" @click="changePage(1)">{{ $t('face_review.next_page') }}</button>
      <span class="text-xs ml-auto" role="status">{{ $t('face_review.pending_count', { count: pendingCount }) }}</span>
      <button class="t-button-default" :disabled="saving" @click="close">{{ $t(pendingCount ? 'msgbox.cancel' : 'msgbox.ok') }}</button>
      <button v-if="person && !notFaces && !person.is_ignored" class="t-button-default"
        :title="pendingCount ? $t('face_review.apply_before_person') : ''" :disabled="!canIgnore" @click="requestIgnore">{{ $t('people_control.ignore') }}</button>
      <button class="t-button-primary" :disabled="controlsLocked || !pendingCount" @click="apply">{{ $t('face_review.apply', { count: pendingCount }) }}</button>
    </div>
  </ModalDialog>
  <AssignFaceDialog v-if="editing" :face="editing" :libraryId="libraryId" @close="editing = null" @selected="corrected" />
  <FacePhotoDialog v-if="viewingPhoto" :face="viewingPhoto" :libraryId="libraryId" @close="viewingPhoto = null" />
  <MessageBox v-if="confirmIgnoring" :title="$t('people_control.ignore')"
    :message="$t('people_control.ignore_message', { person: person?.name || $t('menu.person.unnamed') })"
    :OkText="$t('people_control.ignore')" :cancelText="$t('msgbox.cancel')" :focusCancel="true" :isLoading="saving"
    @ok="confirmIgnore" @cancel="!saving && (confirmIgnoring = false)" />
</template>
<script setup lang="ts">
import { ref, computed, watch, onMounted, onUnmounted, nextTick } from 'vue';
import { listen } from '@tauri-apps/api/event';
import { useI18n } from 'vue-i18n';
import { config, libConfig } from '@/common/config';
import { getFaceReview, getFaceReviewThumbnail, editFaces, getReviewPeople, setPersonIgnored } from '@/common/api';
import { faceEdit, loadFaceThumbnails, personAfterIgnore, MAX_FACE_REVIEW_EDITS, type ReviewFace, type FaceReviewEdit, type ReviewPerson, type ReviewPeopleView } from '@/common/faceReview';
import { useUIStore } from '@/stores/uiStore';
import { IconPerson } from '@/common/icons';
import ModalDialog from '@/components/ModalDialog.vue';
import AssignFaceDialog from '@/components/AssignFaceDialog.vue';
import FacePhotoDialog from '@/components/FacePhotoDialog.vue';
import FaceReviewChoice from '@/components/FaceReviewChoice.vue';
import MessageBox from '@/components/MessageBox.vue';
const props = defineProps<{ person?: ReviewPerson; peopleView?: ReviewPeopleView; fileId?: number; suggestions?: boolean; notFaces?: boolean; indexing?: boolean }>();
const emit = defineEmits(['close', 'changed', 'person-changed']);
const { t } = useI18n();
const ui = useUIStore();
const libraryId = libConfig._libraryId;
const activePerson = ref<ReviewPerson | undefined>(props.person ? { ...props.person } : undefined);
const person = computed(() => activePerson.value);
const reviewMode = ref<'assigned' | 'suggestions'>(props.suggestions && !props.person?.is_ignored ? 'suggestions' : 'assigned');
const suggestions = computed(() => reviewMode.value === 'suggestions');
const peopleView = { sort: 3, filter: 'all', search: '', ...props.peopleView };
const title = computed(() => props.notFaces ? t('people_control.review_not_faces') : person.value
  ? t('face_review.person_title', { person: person.value.name || t('menu.person.unnamed') }) : t('face_review.file_title'));
const PAGE_SIZE = 36;
const faces = ref<ReviewFace[]>([]);
const thumbnails = ref<Record<number, string>>({});
const total = ref(0);
const offset = ref(0);
const hasMore = ref(false);
const loading = ref(false);
const saving = ref(false);
const tentative = ref(false);
const showConfirmed = ref(false);
const error = ref('');
const editing = ref<ReviewFace | null>(null);
const viewingPhoto = ref<ReviewFace | null>(null);
const grid = ref<HTMLElement | null>(null);
const pending = ref<Record<number, FaceReviewEdit>>({});
const pendingCount = computed(() => Object.keys(pending.value).length);
const people = ref<ReviewPerson[]>([]);
const peopleLoading = ref(false);
const peopleReady = ref(false);
const navigationError = ref('');
const confirmIgnoring = ref(false);
const ignoredAdvance = ref<{ before: ReviewPerson[]; id: number } | null>(null);
const anchorIndex = ref(0);
const personIndex = computed(() => people.value.findIndex(row => row.id === person.value?.id));
const previousPerson = computed(() => people.value[(personIndex.value >= 0 ? personIndex.value : anchorIndex.value) - 1]);
const nextPerson = computed(() => people.value[personIndex.value >= 0 ? personIndex.value + 1 : anchorIndex.value]);
const peopleNeedingReview = computed(() => people.value.filter(row => !row.is_ignored && (row.unconfirmed_count || 0) > 0).length);
const nextNeedingReview = computed(() => people.value.slice(personIndex.value >= 0 ? personIndex.value + 1 : anchorIndex.value)
  .find(row => !row.is_ignored && (row.unconfirmed_count || 0) > 0));
const busy = computed(() => saving.value || loading.value || peopleLoading.value || !!props.indexing);
const controlsLocked = computed(() => busy.value || !!ignoredAdvance.value);
const canMove = computed(() => !!person.value && peopleReady.value && !controlsLocked.value && !pendingCount.value && !editing.value && !viewingPhoto.value && !confirmIgnoring.value);
const canIgnore = computed(() => canMove.value && !person.value?.is_ignored && !props.notFaces);
const confirmableFaces = computed(() => faces.value.filter(canConfirm));
let request = 0;
let peopleRequest = 0;
let disposed = false;
let stop: (() => void) | undefined;
const current = () => !disposed && libraryId === libConfig._libraryId;
async function load(resetScroll = false) {
  const seq = ++request;
  const personId = person.value?.id ?? null;
  const scrollTop = resetScroll ? 0 : grid.value?.scrollTop ?? 0;
  loading.value = true; error.value = '';
  try {
    const thresholds = config.faceClusterThresholds || [0.35, 0.45, 0.55, 0.65];
    const distance = Number(thresholds[config.settings.face?.clusterThresholdIndex ?? 2] ?? 0.55);
    const result = await getFaceReview(libraryId, { personId, fileId: props.fileId ?? null,
      suggestions: suggestions.value, notFaces: !!props.notFaces, showConfirmed: showConfirmed.value, offset: offset.value, limit: PAGE_SIZE,
      maxDistance: tentative.value ? 0.8 : Math.min(0.75, distance + 0.1) });
    if (!current() || seq !== request || personId !== (person.value?.id ?? null)) return;
    total.value = result.total; hasMore.value = result.has_more;
    const lastOffset = Math.max(0, (Math.ceil(result.total / PAGE_SIZE) - 1) * PAGE_SIZE);
    if (offset.value > lastOffset) { offset.value = lastOffset; await load(true); return; }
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
async function loadPeople() {
  if (!person.value || props.notFaces) return null;
  const seq = ++peopleRequest;
  peopleLoading.value = true; navigationError.value = '';
  try {
    const rows = await getReviewPeople(libraryId, peopleView);
    if (!current() || seq !== peopleRequest) return null;
    const oldIndex = personIndex.value;
    people.value = rows; peopleReady.value = true;
    const index = rows.findIndex(row => row.id === person.value?.id);
    if (index >= 0) {
      anchorIndex.value = index;
      if (!pendingCount.value) activePerson.value = { ...rows[index] };
    } else anchorIndex.value = Math.min(oldIndex >= 0 ? oldIndex : anchorIndex.value, rows.length);
    return rows;
  } catch (e) {
    if (current() && seq === peopleRequest) {
      peopleReady.value = false; navigationError.value = String(e); error.value = String(e);
    }
    return null;
  } finally { if (current() && seq === peopleRequest) peopleLoading.value = false; }
}
async function showPerson(target: ReviewPerson) {
  if (!current() || pendingCount.value) return;
  activePerson.value = { ...target };
  offset.value = 0; faces.value = []; thumbnails.value = {}; request++;
  editing.value = null; viewingPhoto.value = null;
  emit('person-changed', { ...target, _libraryId: libraryId });
  await load(true);
}
async function movePerson(direction: number) {
  if (!canMove.value || !current()) return;
  const target = direction < 0 ? previousPerson.value : nextPerson.value;
  if (target) await showPerson(target);
}
async function moveToNextReview() {
  if (!canMove.value || !current() || suggestions.value || !nextNeedingReview.value) return;
  await showPerson(nextNeedingReview.value);
}
function changeMode(mode: 'assigned' | 'suggestions') {
  if (controlsLocked.value || editing.value || viewingPhoto.value || confirmIgnoring.value || !current() || (mode === 'suggestions' && person.value?.is_ignored)) return;
  reviewMode.value = mode;
}
function canConfirm(face: ReviewFace) {
  return !props.notFaces && (suggestions.value ? !!person.value && !person.value.is_ignored
    : !!face.person_id && !(person.value?.is_ignored && face.person_id === person.value.id));
}
function isSelected(face: ReviewFace, action: string) {
  const edit = pending.value[face.id];
  return !!edit && (action === 'correct' ? ['assign', 'unassign'].includes(edit.action) : edit.action === action);
}
function canSelect(face: ReviewFace) {
  if (controlsLocked.value || !current()) return false;
  if (!pending.value[face.id] && pendingCount.value >= MAX_FACE_REVIEW_EDITS) {
    error.value = t('face_review.batch_limit'); return false;
  }
  return true;
}
function decision(face: ReviewFace, action: string) {
  const target = suggestions.value ? person.value : face.person_id ? { id: face.person_id, name: face.person_name } : undefined;
  return faceEdit(face, action, ['confirm', 'reject'].includes(action) ? target : undefined);
}
function toggle(face: ReviewFace, action: string) {
  if (editing.value || viewingPhoto.value || confirmIgnoring.value || !canSelect(face) || (action === 'confirm' && !canConfirm(face))) return;
  error.value = '';
  if (isSelected(face, action)) { delete pending.value[face.id]; return; }
  if (action === 'correct') { editing.value = face; return; }
  pending.value[face.id] = decision(face, action);
}
function clearChoice(face: ReviewFace) { if (!controlsLocked.value && current()) delete pending.value[face.id]; }
function corrected(edit: FaceReviewEdit) {
  if (!editing.value || editing.value.id !== edit.faceId || !canSelect(editing.value)) return;
  pending.value[edit.faceId] = edit; editing.value = null;
}
function correctionLabel(face: ReviewFace) {
  const edit = pending.value[face.id];
  return edit?.action === 'unassign' ? t('face_review.leave_unassigned')
    : t('face_review.assign_to', { person: edit?.newName || edit?.expectedName || t('menu.person.unnamed') });
}
function stagePage(action: 'confirm' | 'not_face') {
  if (controlsLocked.value || editing.value || viewingPhoto.value || confirmIgnoring.value || !current() || props.notFaces) return;
  const rows = action === 'confirm' ? confirmableFaces.value : faces.value;
  const extra = rows.filter(face => !pending.value[face.id]).length;
  if (pendingCount.value + extra > MAX_FACE_REVIEW_EDITS) { error.value = t('face_review.batch_limit'); return; }
  error.value = '';
  for (const face of rows) pending.value[face.id] = decision(face, action);
}
function changePage(direction: number) {
  if (controlsLocked.value || !current() || (direction < 0 ? offset.value === 0 : !hasMore.value)) return;
  offset.value = Math.max(0, offset.value + direction * PAGE_SIZE); void load(true);
}
async function apply() {
  if (controlsLocked.value || !current() || !pendingCount.value || editing.value || viewingPhoto.value || confirmIgnoring.value) return;
  saving.value = true; error.value = '';
  try {
    await editFaces(libraryId, Object.values(pending.value));
    if (current()) { pending.value = {}; await load(); await loadPeople(); emit('changed'); }
  } catch (e) { if (current()) error.value = String(e); }
  finally { saving.value = false; }
}
function requestIgnore() { if (canIgnore.value && current()) confirmIgnoring.value = true; }
async function refreshNavigation() {
  const rows = await loadPeople();
  if (!rows || !current() || !ignoredAdvance.value) return;
  const advance = ignoredAdvance.value;
  const target = personAfterIgnore(advance.before, rows, advance.id);
  ignoredAdvance.value = null;
  if (target) await showPerson(target); else emit('close');
}
async function confirmIgnore() {
  if (!confirmIgnoring.value || !current() || busy.value || pendingCount.value || !person.value || person.value.is_ignored) return;
  const target = { ...person.value };
  const before = [...people.value];
  saving.value = true; error.value = '';
  try {
    await setPersonIgnored(libraryId, target, true);
    if (!current()) return;
    confirmIgnoring.value = false;
    activePerson.value = { ...target, is_ignored: true };
    ignoredAdvance.value = { before, id: target.id };
    await refreshNavigation();
    if (current()) emit('changed');
  } catch (e) {
    if (current()) { confirmIgnoring.value = false; error.value = String(e); }
  } finally { saving.value = false; }
}
function close() {
  if (!saving.value && !editing.value && !viewingPhoto.value && !confirmIgnoring.value) { pending.value = {}; emit('close'); }
}
watch(tentative, () => { offset.value = 0; void load(true); });
watch(showConfirmed, () => { offset.value = 0; void load(true); });
watch(reviewMode, () => { offset.value = 0; void load(true); });
watch(() => libConfig._libraryId, () => emit('close'));
function key(event: KeyboardEvent) {
  if (event.key === 'Escape' && ui.isInputActive('FaceReview')) { event.preventDefault(); close(); }
}
onMounted(async () => {
  ui.pushInputHandler('FaceReview'); window.addEventListener('keydown', key); void load(); void loadPeople();
  const unlisten = await listen<any>('faces-changed', event => {
    if (event.payload?.library_id === libraryId && current() && !saving.value && !editing.value && !viewingPhoto.value && !pendingCount.value && !confirmIgnoring.value) {
      void load(); void loadPeople();
    }
  });
  if (disposed) unlisten(); else stop = unlisten;
});
onUnmounted(() => { disposed = true; request++; peopleRequest++; stop?.(); ui.removeInputHandler('FaceReview'); window.removeEventListener('keydown', key); });
</script>
